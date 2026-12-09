// A separate ADB socket keeps this copy of Flect away from Android Studio,
// a manually started ADB server, and any other Flect instance.
use std::{
    io,
    net::Ipv4Addr,
    path::Path,
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::{
    net::{TcpListener, TcpStream},
    process::{Child, Command},
    sync::RwLock,
    time::{sleep, timeout},
};

#[derive(Default)]
pub struct Adb {
    instance: RwLock<Option<Instance>>,
    closed: AtomicBool,
}

pub struct Instance {
    child: Child,
    socket: String,
    job: Job,
}

impl Instance {
    pub fn command(&self, command: &mut Command) {
        command.env("ADB_SERVER_SOCKET", &self.socket);
    }

    pub fn spawn(&self, command: &mut Command) -> io::Result<Child> {
        self.command(command);
        self.job.spawn(command)
    }
}

impl Adb {
    pub async fn ready(
        &self,
        program: &Path,
        data: &Path,
    ) -> io::Result<tokio::sync::RwLockReadGuard<'_, Instance>> {
        let check_closed = || {
            if self.closed.load(Ordering::Acquire) {
                Err(io::Error::other("Flect is turning off."))
            } else {
                Ok(())
            }
        };
        check_closed()?;
        let read = self.instance.read().await;
        check_closed()?;
        if let Ok(read) = tokio::sync::RwLockReadGuard::try_map(read, Option::as_ref) {
            return Ok(read);
        }
        let mut write = self.instance.write().await;
        check_closed()?;
        if write.is_none() {
            *write = Some(start(program, data).await?);
        }
        Ok(tokio::sync::RwLockReadGuard::map(
            tokio::sync::RwLockWriteGuard::downgrade(write),
            |value| value.as_ref().expect("ADB instance initialized"),
        ))
    }

    // Caller prevents new mirror sessions while restarting the server.
    pub async fn restart(&self, program: &Path, data: &Path) -> io::Result<()> {
        let mut write = self.instance.write().await;
        if self.closed.load(Ordering::Acquire) {
            return Err(io::Error::other("Flect is turning off."));
        }
        stop(write.take()).await?;
        *write = Some(start(program, data).await?);
        Ok(())
    }

    pub async fn close(&self) -> io::Result<()> {
        self.closed.store(true, Ordering::Release);
        stop(self.instance.write().await.take()).await
    }
}

async fn start(program: &Path, data: &Path) -> io::Result<Instance> {
    let reservation = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let address = reservation.local_addr()?;
    let socket = format!("tcp:{address}");
    let job = Job::new()?;
    let mut cmd = Command::new(program);
    // ADB only supports a bare port when listening on the default loopback
    // address. Clients can use an explicit IPv4 address.
    let listener = format!("tcp:{}", address.port());
    cmd.env("ADB_SERVER_SOCKET", &socket)
        .args(["-L", &listener, "server", "nodaemon"])
        .current_dir(data)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    drop(reservation);
    let mut child = job.spawn(&mut cmd)?;
    for _ in 0..80 {
        if let Some(exit) = child.try_wait()? {
            return Err(io::Error::other(format!(
                "Flect's ADB server exited ({exit})."
            )));
        }
        if TcpStream::connect(address).await.is_ok() && child.try_wait()?.is_none() {
            println!("Flect-owned ADB listening at {address}");
            return Ok(Instance { child, socket, job });
        }
        sleep(Duration::from_millis(50)).await;
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "Flect's ADB server did not start.",
    ))
}

async fn stop(instance: Option<Instance>) -> io::Result<()> {
    if let Some(Instance { mut child, job, .. }) = instance {
        if child.try_wait()?.is_none() {
            child.start_kill()?;
        }
        // On Windows this also reaps any descendants, but not the browser,
        // the updater helper, or processes started by any other program.
        job.close();
        timeout(Duration::from_secs(3), child.wait()).await??;
    }
    Ok(())
}

#[cfg(windows)]
struct Job(std::os::windows::io::OwnedHandle);

#[cfg(windows)]
impl Job {
    fn new() -> io::Result<Self> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle};
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let owned = unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(handle.cast()) };
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if unsafe {
            SetInformationJobObject(
                owned.as_raw_handle().cast(),
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&limits) as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(owned))
    }

    fn spawn(&self, command: &mut Command) -> io::Result<Child> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        let mut child = command.kill_on_drop(true).spawn()?;
        if let Some(handle) = child.raw_handle() {
            if unsafe { AssignProcessToJobObject(self.0.as_raw_handle().cast(), handle.cast()) }
                != 0
                || child.try_wait()?.is_some()
            {
                return Ok(child);
            }
        }
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(windows))]
struct Job;
#[cfg(not(windows))]
impl Job {
    fn new() -> io::Result<Self> {
        Ok(Self)
    }
    fn spawn(&self, command: &mut Command) -> io::Result<Child> {
        command.kill_on_drop(true).spawn()
    }
}

impl Job {
    fn close(self) {
        // Dropping OwnedHandle on Windows closes the job and its remaining children.
    }
}
