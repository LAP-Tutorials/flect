use crate::AppState;
use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    io,
    net::SocketAddr,
    path::PathBuf,
    process::Stdio,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{process::Child, sync::Mutex};

#[derive(Default)]
pub struct Mirror {
    session: Mutex<Option<Session>>,
}

struct Session {
    child: Child,
    device: Option<String>,
    recording: Option<PathBuf>,
    control_target: Option<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/start-scrcpy", post(start))
        .route("/api/stop-scrcpy", post(stop))
        .route("/api/preview", get(preview))
        .route("/api/live/turn-screen", post(turn_screen))
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Settings {
    serial: Option<String>,
    max_size: Option<Value>,
    bit_rate: Option<Value>,
    fps: Option<Value>,
    select_tcp_ip: bool,
    select_usb: bool,
    stay_awake: bool,
    always_on_top: bool,
    no_audio: bool,
    turn_screen_off: bool,
    show_touches: bool,
    record: bool,
}

fn valid_serial(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 256
        && !s.starts_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":._-[]%".contains(&b))
}

fn numeric(input: &Option<Value>, max: u32) -> Result<Option<u32>, &'static str> {
    match input {
        None => Ok(None),
        Some(v) => {
            let number = v
                .as_str()
                .map(str::parse::<u32>)
                .and_then(Result::ok)
                .or_else(|| v.as_u64().and_then(|x| u32::try_from(x).ok()));
            match number {
                Some(0) => Ok(None),
                Some(x) if x <= max => Ok(Some(x)),
                _ => Err("Invalid mirroring setting."),
            }
        }
    }
}

fn failure(code: StatusCode, message: impl AsRef<str>) -> Response {
    (
        code,
        Json(json!({"success":false,"error":message.as_ref()})),
    )
        .into_response()
}

fn success(message: impl AsRef<str>) -> Response {
    Json(json!({"success":true,"message":message.as_ref()})).into_response()
}

fn ended(s: &AppState, session: &Session, code: Option<i32>) {
    s.emit(
        "mirroring-ended",
        json!({"deviceId":session.device,"code":code}),
    );
}

pub async fn status(s: &AppState) -> Value {
    let mut slot = s.mirror.session.lock().await;
    if let Some(session) = slot.as_mut() {
        if let Ok(Some(code)) = session.child.try_wait() {
            ended(s, session, code.code());
            *slot = None;
        }
    }
    json!({
        "mirroringActive": slot.is_some(),
        "mirroredDeviceId": slot.as_ref().and_then(|x|x.device.as_ref()),
        "recordingActive": slot.as_ref().is_some_and(|x|x.recording.is_some()),
    })
}

fn mdns_endpoint(output: &str, instance: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let name = fields.next()?;
        let service = fields.next()?;
        let endpoint = fields.next()?;
        if name == instance
            && service.trim_end_matches('.') == "_adb-tls-connect._tcp"
            && endpoint.parse::<SocketAddr>().is_ok()
        {
            Some(endpoint.to_owned())
        } else {
            None
        }
    })
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

async fn start(State(s): State<AppState>, Json(settings): Json<Settings>) -> Response {
    let mut target = settings.serial.filter(|x| !x.is_empty());
    if target.as_deref().is_some_and(|x| !valid_serial(x)) {
        return failure(StatusCode::BAD_REQUEST, "Invalid device serial.");
    }
    let (Ok(max_size), Ok(bitrate), Ok(fps)) = (
        numeric(&settings.max_size, 8192),
        numeric(&settings.bit_rate, 200),
        numeric(&settings.fps, 240),
    ) else {
        return failure(
            StatusCode::BAD_REQUEST,
            "Invalid resolution, bitrate, or FPS.",
        );
    };
    if !s.scrcpy.is_file() || !s.adb.is_file() {
        return failure(StatusCode::BAD_REQUEST, "Scrcpy or ADB is missing.");
    }
    // Scrcpy is more reliable with a concrete TCP endpoint. Resolve it only
    // when the mDNS instance matches the selected device, never by picking
    // the first unrelated phone on the network.
    let logical_target = target.clone();
    if let Some(tls) = target
        .as_deref()
        .and_then(|x| x.strip_suffix("._adb-tls-connect._tcp"))
    {
        if let Ok(output) = s.adb_output(&["mdns", "services"]).await {
            if let Some(endpoint) = mdns_endpoint(&String::from_utf8_lossy(&output.stdout), tls) {
                if let Ok(list) = s.adb_output(&["devices"]).await {
                    let list = String::from_utf8_lossy(&list.stdout);
                    let connected = list.lines().any(|line| {
                        let mut fields = line.split_whitespace();
                        fields.next() == Some(endpoint.as_str()) && fields.next() == Some("device")
                    });
                    if connected {
                        target = Some(endpoint);
                    }
                }
            }
        }
    }
    let mut slot = s.mirror.session.lock().await;
    if s.is_closing() {
        return failure(StatusCode::CONFLICT, "Flect is turning off.");
    }
    if crate::update::in_progress() {
        return failure(StatusCode::CONFLICT, "Wait for the Flect update to finish.");
    }
    if let Some(session) = slot.as_mut() {
        match session.child.try_wait() {
            Ok(Some(code)) => ended(&s, session, code.code()),
            Ok(None) => return success("Mirroring is already active."),
            Err(e) => return failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        }
        *slot = None;
    }
    let mut command = tokio::process::Command::new(&s.scrcpy);
    // The viewer is an SDL window, not a console. Avoid flashing a console
    // when the packaged dashboard launches its child.
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    if let Some(dir) = s.scrcpy.parent() {
        command.current_dir(dir);
    }
    command.env("ADB", &s.adb).stdin(Stdio::null());
    if let Some(target) = target.as_ref() {
        command.arg("-s").arg(target);
    } else if settings.select_tcp_ip {
        command.arg("-e");
    } else if settings.select_usb {
        command.arg("-d");
    }
    for (option, value) in [
        ("--max-size", max_size.map(|v| v.to_string())),
        ("--video-bit-rate", bitrate.map(|v| format!("{v}M"))),
        ("--max-fps", fps.map(|v| v.to_string())),
    ] {
        if let Some(value) = value {
            command.arg(option).arg(value);
        }
    }
    for (enabled, flag) in [
        (settings.stay_awake, "--stay-awake"),
        (settings.always_on_top, "--always-on-top"),
        (settings.no_audio, "--no-audio"),
        (settings.turn_screen_off, "--turn-screen-off"),
        (settings.show_touches, "--show-touches"),
    ] {
        if enabled {
            command.arg(flag);
        }
    }
    let recording = if settings.record {
        let path = match crate::recording::destination(&s.root, &s.data, now_ms()) {
            Ok(path) => path,
            Err(e) => return failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Could not locate the Videos folder: {e} Turn off Record Screen Session to mirror without recording."),
            ),
        };
        if let Err(e) =
            tokio::fs::create_dir_all(path.parent().expect("recording has a folder")).await
        {
            return failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Could not open the recording folder: {e}. Turn off Record Screen Session to mirror without recording."),
            );
        }
        command.arg("--record").arg(&path);
        Some(path)
    } else {
        None
    };
    let log = match std::fs::File::create(s.data.join("_flect_scrcpy.log")) {
        Ok(file) => file,
        Err(e) => return failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let err_log = match log.try_clone() {
        Ok(file) => file,
        Err(e) => return failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    command
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err_log));
    let adb = match s.adb_session().await {
        Ok(adb) => adb,
        Err(e) => return failure(StatusCode::SERVICE_UNAVAILABLE, e.to_string()),
    };
    let mut child = match adb.spawn(&mut command) {
        Ok(child) => child,
        Err(e) => return failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    drop(adb);
    tokio::time::sleep(Duration::from_millis(350)).await;
    match child.try_wait() {
        Ok(Some(code)) => {
            return failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Scrcpy closed ({code}). See _flect_scrcpy.log."),
            )
        }
        Ok(None) => {}
        Err(e) => {
            let _ = child.start_kill();
            return failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
        }
    }
    if let Some(path) = &recording {
        s.log(format!("Recording to {}", path.display()));
    }
    *slot = Some(Session {
        child,
        device: logical_target.clone(),
        recording,
        control_target: target,
    });
    s.log("Started scrcpy.");
    s.emit(
        "mirroring-started",
        json!({"deviceId":logical_target,"recordingEnabled":settings.record}),
    );
    success("Mirroring launched successfully.")
}

#[cfg(windows)]
fn close_owned_windows(pid: u32) -> bool {
    use windows_sys::Win32::{
        Foundation::{BOOL, HWND, LPARAM},
        UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
    };
    struct Owner {
        pid: u32,
        posted: bool,
    }
    unsafe extern "system" fn visit(window: HWND, payload: LPARAM) -> BOOL {
        let owner = unsafe { &mut *(payload as *mut Owner) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        if pid == owner.pid && unsafe { PostMessageW(window, WM_CLOSE, 0, 0) } != 0 {
            owner.posted = true;
        }
        1
    }
    let mut owner = Owner { pid, posted: false };
    unsafe { EnumWindows(Some(visit), (&mut owner as *mut Owner) as LPARAM) };
    owner.posted
}

#[cfg(not(windows))]
fn close_owned_windows(_: u32) -> bool {
    false
}

async fn stop(State(s): State<AppState>) -> Response {
    stop_owned(&s).await
}

pub async fn stop_owned(s: &AppState) -> Response {
    let mut slot = s.mirror.session.lock().await;
    let Some(session) = slot.as_mut() else {
        return success("No mirroring session is running.");
    };
    let result =
        match session.child.try_wait() {
            Ok(Some(status)) => Ok(status),
            Ok(None) => {
                let graceful = session.child.id().is_some_and(close_owned_windows);
                if graceful {
                    match tokio::time::timeout(Duration::from_secs(8), session.child.wait()).await {
                        Ok(result) => result,
                        Err(_) if session.recording.is_some() => return failure(
                            StatusCode::CONFLICT,
                            "Close the scrcpy window to finalize the recording, then try again.",
                        ),
                        Err(_) => {
                            let _ = session.child.start_kill();
                            session.child.wait().await
                        }
                    }
                } else if session.recording.is_some() {
                    return failure(
                        StatusCode::CONFLICT,
                        "Close the scrcpy window to finalize the recording.",
                    );
                } else {
                    if let Err(e) = session.child.start_kill() {
                        return failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
                    }
                    session.child.wait().await
                }
            }
            Err(e) => Err(e),
        };
    let code = match result {
        Ok(status) => status,
        Err(e) => return failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let saved = session.recording.take();
    ended(s, session, code.code());
    *slot = None;
    if let Some(path) = saved {
        if tokio::fs::metadata(&path).await.is_ok_and(|m| m.len() > 0) {
            return success(format!("Recording saved to {}", path.display()));
        }
        return failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Mirroring stopped, but the recording could not be verified.",
        );
    }
    success("Mirroring stopped successfully.")
}

pub async fn restart_adb(s: &AppState) -> io::Result<()> {
    let mut slot = s.mirror.session.lock().await;
    if s.is_closing() {
        return Err(io::Error::other("Flect is turning off."));
    }
    if let Some(session) = slot.as_mut() {
        if let Some(status) = session.child.try_wait()? {
            ended(s, session, status.code());
            *slot = None;
        } else {
            return Err(io::Error::other("Stop mirroring before restarting ADB."));
        }
    }
    s.adb_owner.restart(&s.adb, &s.data).await
}

#[derive(Deserialize)]
struct Preview {
    serial: String,
}

async fn preview(State(s): State<AppState>, Query(input): Query<Preview>) -> Response {
    if !valid_serial(&input.serial) {
        return failure(
            StatusCode::BAD_REQUEST,
            "A valid device serial is required.",
        );
    }
    let output = match s
        .adb_output(&["-s", &input.serial, "exec-out", "screencap", "-p"])
        .await
    {
        Ok(o)
            if o.status.success()
                && o.stdout.starts_with(b"\x89PNG\r\n\x1a\n")
                && o.stdout.len() <= 30 * 1024 * 1024 =>
        {
            o
        }
        _ => {
            return failure(
                StatusCode::BAD_GATEWAY,
                "Could not capture a PNG from the device.",
            )
        }
    };
    let directory = s.data.join("screenshots");
    if tokio::fs::create_dir_all(&directory).await.is_ok() {
        let name: String = input
            .serial
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let path = directory.join(format!("screenshot_{name}_{}.png", now_ms()));
        if let Err(e) = tokio::fs::write(path, &output.stdout).await {
            s.log(format!("Could not save screenshot: {e}"));
        }
    }
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        output.stdout,
    )
        .into_response()
}

#[derive(Deserialize)]
struct Screen {
    enabled: bool,
}

async fn turn_screen(State(s): State<AppState>, Json(screen): Json<Screen>) -> Response {
    let _ = status(&s).await;
    let serial = s
        .mirror
        .session
        .lock()
        .await
        .as_ref()
        .and_then(|session| session.control_target.clone());
    let Some(serial) = serial else {
        return failure(StatusCode::BAD_REQUEST, "No active mirrored device found.");
    };
    let key = if screen.enabled { "223" } else { "224" };
    match s
        .adb_output(&["-s", &serial, "shell", "input", "keyevent", key])
        .await
    {
        Ok(output) if output.status.success() => success(if screen.enabled {
            "Phone screen turned off (live)."
        } else {
            "Phone screen awakened (live)."
        }),
        _ => failure(
            StatusCode::BAD_GATEWAY,
            "Could not change the device screen state.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_only_the_selected_tls_instance() {
        let rows =
            "other _adb-tls-connect._tcp 1.2.3.4:5555\nchosen _adb-tls-connect._tcp. 1.2.3.5:5555";
        assert_eq!(
            mdns_endpoint(rows, "chosen").as_deref(),
            Some("1.2.3.5:5555")
        );
        assert_eq!(mdns_endpoint(rows, "missing"), None);
    }

    #[test]
    fn validates_settings_and_serials() {
        assert_eq!(numeric(&Some(json!("60")), 240), Ok(Some(60)));
        assert_eq!(numeric(&Some(json!(0)), 240), Ok(None));
        assert!(numeric(&Some(json!("-1")), 240).is_err());
        assert!(numeric(&Some(json!(241)), 240).is_err());
        assert!(valid_serial("adb-test._adb-tls-connect._tcp"));
        assert!(valid_serial("127.0.0.1:5555"));
        assert!(!valid_serial("--help"));
        assert!(!valid_serial("a b"));
    }
}
