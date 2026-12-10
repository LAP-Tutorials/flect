mod apply_update;
mod devices;
mod mirror;
mod owned;
mod recording;
mod update;

use axum::{
    extract::{DefaultBodyLimit, Request, State},
    http::{header, HeaderMap, Method, StatusCode},
    middleware::{self, Next},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    convert::Infallible,
    env, io,
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
    process::{self, Output, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    net::TcpListener,
    process::Command,
    sync::{broadcast, watch},
    time::timeout,
};
use tower_http::services::ServeDir;

const PORT: u16 = 3000;
const ADJACENT_PORTS: u16 = 10;

#[derive(Clone)]
struct AppEvent {
    kind: String,
    payload: Value,
}

#[derive(Clone)]
pub struct AppState {
    pub root: PathBuf,
    pub shutdown: Arc<tokio::sync::Notify>,
    pub adb: PathBuf,
    adb_owner: Arc<owned::Adb>,
    closing: Arc<AtomicBool>,
    draining: watch::Sender<bool>,
    pub scrcpy: PathBuf,
    pub data: PathBuf,
    pub devices: Arc<devices::Devices>,
    pub mirror: Arc<mirror::Mirror>,
    events: broadcast::Sender<AppEvent>,
    lines: Arc<Mutex<VecDeque<String>>>,
}

impl AppState {
    fn new(root: &Path, data: PathBuf) -> Self {
        let runtime = if root.join("scrcpy-runtime").is_dir() {
            root.join("scrcpy-runtime")
        } else {
            root.join("scrcpy-win64")
        };
        let (events, _) = broadcast::channel(128);
        Self {
            root: root.to_path_buf(),
            shutdown: Arc::new(tokio::sync::Notify::new()),
            adb: runtime.join("adb.exe"),
            adb_owner: Arc::new(owned::Adb::default()),
            closing: Arc::new(AtomicBool::new(false)),
            draining: watch::channel(false).0,
            scrcpy: runtime.join("scrcpy.exe"),
            data,
            devices: Arc::new(devices::Devices::default()),
            mirror: Arc::new(mirror::Mirror::default()),
            events,
            lines: Arc::new(Mutex::new(VecDeque::with_capacity(256))),
        }
    }

    pub fn emit(&self, event: &str, payload: Value) {
        let _ = self.events.send(AppEvent {
            kind: event.to_owned(),
            payload,
        });
    }

    pub fn log(&self, msg: impl AsRef<str>) {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            % 86400;
        let entry = format!(
            "[{:02}:{:02}:{:02} UTC] {}",
            secs / 3600,
            secs / 60 % 60,
            secs % 60,
            msg.as_ref()
        );
        println!("{entry}");
        if let Ok(mut lines) = self.lines.lock() {
            if lines.len() >= 256 {
                lines.pop_front();
            }
            lines.push_back(entry.clone());
        }
        self.emit("log", json!({ "message": entry }));
    }

    pub fn is_closing(&self) -> bool {
        self.closing.load(Ordering::SeqCst)
    }

    pub async fn adb_session(
        &self,
    ) -> io::Result<tokio::sync::RwLockReadGuard<'_, owned::Instance>> {
        if self.is_closing() {
            return Err(io::Error::other("Flect is turning off."));
        }
        self.adb_owner.ready(&self.adb, &self.data).await
    }

    pub async fn adb_output(&self, args: &[&str]) -> io::Result<Output> {
        let adb = self.adb_session().await?;
        let mut cmd = Command::new(&self.adb);
        cmd.args(args)
            .current_dir(&self.data)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW for the ADB client.
        timeout(
            Duration::from_secs(8),
            adb.spawn(&mut cmd)?.wait_with_output(),
        )
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "ADB did not respond in time"))?
    }
}

fn install_dir(executable: &Path) -> io::Result<&Path> {
    executable
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| io::Error::other("Could not locate the Flect preview folder."))
}

fn is_installed(root: &Path) -> bool {
    root.join("installed-preview.flag").is_file()
}

fn data_dir(root: &Path, local: Option<PathBuf>) -> io::Result<PathBuf> {
    if is_installed(root) {
        return local
            .filter(|p| p.is_absolute())
            .map(|p| p.join("Flect").join("Preview"))
            .ok_or_else(|| io::Error::other("Windows LOCALAPPDATA is unavailable."));
    }
    Ok(root.to_path_buf())
}

fn local_host(host: &str, bound_port: u16) -> bool {
    host.rsplit_once(':').is_some_and(|(name, port)| {
        (name.eq_ignore_ascii_case("localhost") || name == "127.0.0.1")
            && port.parse::<u16>().ok() == Some(bound_port)
    })
}

async fn bind_dashboard(preferred: u16) -> io::Result<TcpListener> {
    let local = std::net::Ipv4Addr::LOCALHOST;
    for port in preferred..=preferred.saturating_add(ADJACENT_PORTS) {
        match TcpListener::bind((local, port)).await {
            Ok(listener) => return Ok(listener),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied
                ) => {}
            Err(e) => return Err(e),
        }
    }
    // If the nearby ports are taken too, ask the OS to reserve a free one.
    TcpListener::bind((local, 0)).await
}

async fn guard(State(port): State<u16>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !local_host(host, port) {
        return (StatusCode::FORBIDDEN, "Flect is available only on this PC.").into_response();
    }
    if request.method() != Method::GET && request.method() != Method::HEAD {
        if let Some(origin) = headers.get(header::ORIGIN) {
            if origin.to_str().ok() != Some(format!("http://{host}").as_str()) {
                return (
                    StatusCode::FORBIDDEN,
                    "Request from another site was refused.",
                )
                    .into_response();
            }
        }
    }
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    // Don't let random websites embed the local device controls in a frame.
    response.headers_mut().insert(
        header::X_FRAME_OPTIONS,
        header::HeaderValue::from_static("DENY"),
    );
    response
}

async fn status(State(state): State<AppState>) -> Json<Value> {
    let mut result = json!({
        "canTurnOff": true,
        "scrcpyInstalled": state.scrcpy.is_file() && state.adb.is_file(),
        "downloadState": { "active": false, "progress": 0, "downloaded": 0, "total": 0 }
    });
    let (dev, mir) = tokio::join!(devices::status(&state), mirror::status(&state));
    if let Some(target) = result.as_object_mut() {
        for data in [dev, mir] {
            if let Value::Object(map) = data {
                target.extend(map);
            }
        }
    }
    Json(result)
}

async fn events(
    State(state): State<AppState>,
) -> Sse<impl futures_core::Stream<Item = Result<Event, Infallible>>> {
    let mut events = state.events.subscribe();
    let mut draining = state.draining.subscribe();
    let history: Vec<String> = state
        .lines
        .lock()
        .map(|lines| lines.iter().cloned().collect())
        .unwrap_or_default();
    let stream = async_stream::stream! {
        yield Ok::<Event, Infallible>(
            Event::default().event("log-history").data(json!({ "logs": history }).to_string())
        );
        while !*draining.borrow_and_update() {
            tokio::select! {
                biased;
                _ = draining.changed() => break,
                event = events.recv() => match event {
                    Ok(e) => yield Ok(Event::default().event(e.kind).data(e.payload.to_string())),
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                },
            }
        }
    };
    Sse::new(stream).keep_alive(KeepAlive::default())
}

fn shutdown_error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({"success": false, "error": message}))).into_response()
}

async fn prepare_shutdown(state: &AppState) -> Result<(), Response> {
    if state.closing.swap(true, Ordering::SeqCst) {
        return Err(shutdown_error(
            StatusCode::CONFLICT,
            "Flect is already turning off.",
        ));
    }
    if update::in_progress() {
        state.closing.store(false, Ordering::SeqCst);
        return Err(shutdown_error(
            StatusCode::CONFLICT,
            "Wait for the Flect update to finish.",
        ));
    }
    let stopped = mirror::stop_owned(state).await;
    if !stopped.status().is_success() {
        state.closing.store(false, Ordering::SeqCst);
        return Err(stopped);
    }
    if let Err(err) = state.adb_owner.close().await {
        state.log(format!(
            "Error while waiting for Flect's ADB server to exit: {err}"
        ));
    }
    state.log("Flect has stopped its background processes.");
    Ok(())
}

async fn turn_off(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if headers
        .get("x-flect-shutdown")
        .and_then(|v| v.to_str().ok())
        != Some("turn-off")
    {
        return shutdown_error(StatusCode::FORBIDDEN, "Turn off Flect from its dashboard.");
    }
    // Finish cleanup even if the browser closes this tab during shutdown.
    match tokio::spawn(async move {
        if let Err(response) = prepare_shutdown(&state).await {
            return response;
        }
        state.shutdown.notify_one();
        Json(json!({"success": true, "message": "Flect is off. You can close this tab."}))
            .into_response()
    })
    .await
    {
        Ok(response) => response,
        Err(_) => shutdown_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Flect could not turn off.",
        ),
    }
}

async fn download_managed() -> impl IntoResponse {
    (
        StatusCode::CONFLICT,
        Json(json!({
            "success": false,
            "error": "This build already includes scrcpy. Use Check for updates to get a newer Flect package."
        })),
    )
}

async fn run(no_browser: bool) -> io::Result<()> {
    let exe = env::current_exe()?;
    let root = install_dir(&exe)?;
    for path in ["public/index.html", "public/favicon.ico"] {
        if !root.join(path).is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Missing {path}. Reinstall or extract the entire preview archive."),
            ));
        }
    }
    let data = data_dir(root, env::var_os("LOCALAPPDATA").map(PathBuf::from))?;
    tokio::fs::create_dir_all(&data).await?;
    let state = AppState::new(root, data);
    for file in [&state.adb, &state.scrcpy] {
        if !file.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "Missing {}. Reinstall or extract the entire preview.",
                    file.display()
                ),
            ));
        }
    }

    let listener = bind_dashboard(PORT)
        .await
        .map_err(|e| io::Error::new(e.kind(), format!("Could not open a local Flect port: {e}")))?;
    let port = listener.local_addr()?.port();
    let dashboard_url = format!("http://127.0.0.1:{port}");
    if port != PORT {
        state.log(format!(
            "Port {PORT} was unavailable. Using local port {port} instead."
        ));
    }

    let routes = Router::new()
        .route("/api/status", get(status))
        .route("/api/events", get(events))
        .route("/api/shutdown", post(turn_off))
        .route("/api/download", post(download_managed))
        .route("/api/update/check", get(update::check))
        .route("/api/update/install", post(update::install))
        .merge(devices::routes())
        .merge(mirror::routes())
        .fallback_service(ServeDir::new(root.join("public")))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(middleware::from_fn_with_state(port, guard))
        .with_state(state.clone());

    state.log(format!("Flect is running at {dashboard_url}"));
    if !no_browser {
        #[cfg(windows)]
        if let Err(err) = std::process::Command::new("explorer.exe")
            .arg(&dashboard_url)
            .spawn()
        {
            state.log(format!("Open {dashboard_url} in your browser ({err})."));
        }
    }
    // Drain the shutdown response but close SSE connections so idle tabs
    // cannot keep the launcher alive. The updater also uses this path.
    axum::serve(listener, routes)
        .with_graceful_shutdown(async move {
            loop {
                tokio::select! {
                    _ = state.shutdown.notified() => break,
                    result = tokio::signal::ctrl_c() => {
                        if result.is_err() || prepare_shutdown(&state).await.is_ok() {
                            break;
                        }
                        state.log("Flect is still running. Close the mirroring window to save any recording, then use Turn off.");
                    }
                }
            }
            state.closing.store(true, Ordering::SeqCst);
            if let Err(err) = state.adb_owner.close().await {
                state.log(format!("Error while closing Flect's ADB server: {err}"));
            }
            state.draining.send_replace(true);
        })
        .await
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let Some(code) = apply_update::run_helper(&args) {
        process::exit(code);
    }
    let no_pause = args.iter().any(|arg| arg == "--no-pause");
    let no_browser = args.iter().any(|arg| arg == "--no-browser");
    if let Err(error) = run(no_browser).await {
        eprintln!("Could not start Flect: {error}");
        if !no_pause && io::stdin().is_terminal() {
            eprint!("Press Enter to close.");
            let _ = io::stderr().flush();
            let _ = io::stdin().read_line(&mut String::new());
        }
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accepts_the_local_dashboard_host() {
        assert!(local_host("localhost:3000", 3000));
        assert!(local_host("127.0.0.1:3001", 3001));
        assert!(!local_host("localhost:3000", 3001));
        assert!(!local_host("example.org:3000", 3000));
        assert!(!local_host("localhost.example.org:3000", 3000));
    }

    #[tokio::test]
    async fn keeps_an_occupied_port_intact_and_binds_another_loopback_port() {
        let busy = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = busy.local_addr().unwrap();
        let fallback = bind_dashboard(address.port()).await.unwrap();
        assert_ne!(fallback.local_addr().unwrap().port(), address.port());
        assert!(fallback.local_addr().unwrap().ip().is_loopback());
        assert!(TcpListener::bind(address).await.is_err());
    }

    #[test]
    fn resolves_install_directory_from_executable_not_cwd() {
        let temp = env::temp_dir().join("flect preview");
        assert_eq!(install_dir(&temp.join("flect-preview.exe")).unwrap(), temp);
    }

    #[test]
    fn installed_preview_uses_separate_data() {
        let base = env::temp_dir().join(format!("flect-native-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).unwrap();
        let local = base.join("local");
        let mode = base.join("installed-preview.flag");
        assert_eq!(data_dir(&base, Some(local.clone())).unwrap(), base);
        std::fs::write(&mode, []).unwrap();
        assert_eq!(
            data_dir(&base, Some(local.clone())).unwrap(),
            local.join("Flect").join("Preview")
        );
        assert!(data_dir(&base, None).is_err());
        std::fs::remove_dir_all(base).unwrap();
    }
}
