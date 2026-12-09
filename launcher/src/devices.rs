use crate::AppState;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use rand::{distributions::Alphanumeric, Rng};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    net::{IpAddr, SocketAddr},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Mutex;

#[derive(Default)]
pub struct Devices {
    qr: Mutex<Option<Session>>,
    discovery: Mutex<Option<Value>>,
    scan_lock: Mutex<()>,
}
struct Session {
    id: String,
    status: &'static str,
    message: String,
    image: String,
    started: u64,
    endpoint: Option<String>,
}
impl Session {
    fn value(&self, include_image: bool) -> Value {
        let mut v = json!({"id":self.id,"status":self.status,"message":self.message,"startedAt":self.started,"expiresAt":self.started+120000,"endpoint":self.endpoint});
        if include_image {
            v["qrDataUrl"] = json!(self.image);
        }
        v
    }
}
#[derive(Deserialize)]
struct Endpoint {
    ip: String,
    port: Value,
    code: Option<Value>,
}
#[derive(Deserialize)]
struct SessionRequest {
    id: Option<String>,
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn fail(status: StatusCode, msg: &str) -> Response {
    (status, Json(json!({"success":false,"error":msg}))).into_response()
}
fn ok(msg: String) -> Response {
    Json(json!({"success":true,"message":msg})).into_response()
}
fn endpoint(r: &Endpoint) -> Option<String> {
    let ip = r.ip.trim().parse::<IpAddr>().ok()?;
    let port = r
        .port
        .as_u64()
        .and_then(|n| u16::try_from(n).ok())
        .or_else(|| r.port.as_str()?.trim().parse::<u16>().ok())?;
    if port == 0 {
        return None;
    }
    Some(SocketAddr::new(ip, port).to_string())
}
async fn run(s: &AppState, args: &[&str]) -> Result<String, String> {
    let result = s.adb_output(args).await.map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&result.stdout);
    let stderr = String::from_utf8_lossy(&result.stderr);
    if result.status.success() {
        Ok(stdout.trim().to_owned())
    } else {
        Err(format!("{stdout} {stderr}").trim().to_owned())
    }
}
fn pair_confirmed(output: &str) -> bool {
    let output = output.to_ascii_lowercase();
    output.contains("successfully paired")
        && !output.contains("failed to pair")
        && !output.contains("not paired")
}
async fn pair_device(s: &AppState, host: &str, code: &str) -> Result<String, String> {
    match run(s, &["pair", host, code]).await {
        Ok(text) if pair_confirmed(&text) => Ok(text),
        _ => Err(
            "Pairing could not be confirmed. Check the pairing port and fresh pairing code.".into(),
        ),
    }
}
async fn pair(State(s): State<AppState>, Json(r): Json<Endpoint>) -> Response {
    let Some(host) = endpoint(&r) else {
        return fail(StatusCode::BAD_REQUEST, "Valid IP and port required.");
    };
    let code = r.code.as_ref().and_then(Value::as_str).unwrap_or("").trim();
    if code.len() != 6 || !code.bytes().all(|c| c.is_ascii_digit()) {
        return fail(StatusCode::BAD_REQUEST, "A six-digit code is required.");
    }
    match pair_device(&s, &host, code).await {
        Ok(msg) => {
            if let Ok(peer) = host.parse::<SocketAddr>() {
                tokio::spawn(connect_paired_host(s, peer.ip()));
            }
            ok(msg)
        }
        Err(e) => fail(StatusCode::BAD_GATEWAY, &e),
    }
}
async fn connect(State(s): State<AppState>, Json(r): Json<Endpoint>) -> Response {
    let Some(host) = endpoint(&r) else {
        return fail(StatusCode::BAD_REQUEST, "Valid IP and port required.");
    };
    match run(&s, &["connect", &host]).await {
        Ok(t) if t.starts_with("connected to ") || t.starts_with("already connected to ") => ok(t),
        _ => fail(
            StatusCode::BAD_GATEWAY,
            "ADB could not connect to the selected device.",
        ),
    }
}
async fn simple(s: AppState, args: &[&str]) -> Response {
    match run(&s, args).await {
        Ok(msg) => ok(msg),
        Err(e) => fail(StatusCode::BAD_GATEWAY, &e),
    }
}
async fn kill(State(s): State<AppState>) -> Response {
    match crate::mirror::restart_adb(&s).await {
        Ok(()) => ok("Flect's ADB server restarted.".to_owned()),
        Err(e) => fail(StatusCode::CONFLICT, &e.to_string()),
    }
}
async fn disconnect(State(s): State<AppState>) -> Response {
    simple(s, &["disconnect"]).await
}
async fn tcpip(State(s): State<AppState>) -> Response {
    simple(s, &["tcpip", "5555"]).await
}
fn parse_devices(out: &str) -> Vec<Value> {
    out.lines()
        .skip_while(|l| !l.starts_with("List of devices attached"))
        .skip(1)
        .filter_map(|l| {
            let mut p = l.split_whitespace();
            let id = p.next()?;
            let status = p.next()?;
            if id.starts_with('*') || id.contains("._adb-tls-connect._tcp") {
                return None;
            }
            let name = p
                .find_map(|part| part.strip_prefix("model:"))
                .map(|s| s.replace('_', " "));
            Some(json!({"id":id,"status":status,"name":name,"displayName":name}))
        })
        .collect()
}
fn services(out: &str) -> impl Iterator<Item = (&str, &str, SocketAddr)> {
    out.lines().filter_map(|line| {
        let parts: Vec<_> = line.split_whitespace().collect();
        let kind = if line.contains("_adb-tls-pairing._tcp") {
            "pairing"
        } else if line.contains("_adb-tls-connect._tcp") {
            "connect"
        } else {
            return None;
        };
        Some((
            *parts.first()?,
            kind,
            parts.iter().find_map(|p| p.parse::<SocketAddr>().ok())?,
        ))
    })
}
fn empty_discovery() -> Value {
    json!({"lastScanAt":null,"devices":[],"needsPairingCount":0,"scanning":false,"lastError":null,"lastHint":""})
}
pub async fn status(s: &AppState) -> Value {
    let adb = run(s, &["devices", "-l"]).await;
    let devices = adb.as_deref().map(parse_devices).unwrap_or_default();
    let mut discovery = s
        .devices
        .discovery
        .lock()
        .await
        .clone()
        .unwrap_or_else(empty_discovery);
    discovery["scanning"] = json!(s.devices.scan_lock.try_lock().is_err());
    json!({"adbRunning":adb.is_ok(),"devices":devices,"autoDiscovery":discovery})
}

async fn scan(State(s): State<AppState>) -> Response {
    let Ok(_guard) = s.devices.scan_lock.try_lock() else {
        return fail(StatusCode::CONFLICT, "Discovery is already running.");
    };
    let mut discovery = empty_discovery();
    discovery["lastScanAt"] = json!(now());
    match run(&s, &["mdns", "services"]).await {
        Ok(out) => {
            let mut hosts: BTreeMap<IpAddr, (Option<String>, Option<String>)> = BTreeMap::new();
            for (_, kind, addr) in services(&out).take(64) {
                if !addr.is_ipv4() {
                    continue;
                }
                let entry = hosts.entry(addr.ip()).or_default();
                if kind == "pairing" {
                    entry.0 = Some(addr.to_string());
                } else {
                    entry.1 = Some(addr.to_string());
                }
            }
            let devices = run(&s, &["devices"])
                .await
                .map(|v| parse_devices(&v))
                .unwrap_or_default();
            let entries:Vec<_>=hosts.into_iter().map(|(host,(pairing,connect))|{
                let ready=connect.as_ref().is_some_and(|endpoint|devices.iter().any(|d|d["id"].as_str()==Some(endpoint.as_str())&&d["status"]=="device"));
                let (status,detail)=if ready{("paired_connected","Already connected.")}
                    else if pairing.is_some(){("needs_pairing","Use the pairing code shown on your phone, or select Connect if already paired.")}
                    else{("discovered_not_connected","Select this device to connect, or pair first if needed.")};
                json!({"host":host.to_string(),"name":"Android device","connectEndpoint":connect,"pairingEndpoint":pairing,"status":status,"detail":detail})
            }).collect();
            discovery["needsPairingCount"] = json!(entries
                .iter()
                .filter(|v| v["status"] == "needs_pairing")
                .count());
            discovery["devices"] = json!(entries);
        }
        Err(_) => {
            discovery["lastError"] =
                json!("ADB discovery is unavailable. Try the address shown on your phone.")
        }
    }
    *s.devices.discovery.lock().await = Some(discovery.clone());
    Json(json!({"success":true,"message":"Discovery scan completed.","autoDiscovery":discovery}))
        .into_response()
}
fn qr_png(payload: &str) -> Result<String, String> {
    let qr = qrcode::QrCode::with_error_correction_level(payload.as_bytes(), qrcode::EcLevel::M)
        .map_err(|e| e.to_string())?;
    let size = qr.width();
    let scale = 6;
    let margin = 4;
    let pixels = (size + margin * 2) * scale;
    let mut raw = vec![255; pixels * pixels];
    for y in 0..size {
        for x in 0..size {
            if qr[(x, y)] == qrcode::Color::Dark {
                for row in (y + margin) * scale..(y + margin + 1) * scale {
                    let start = row * pixels + (x + margin) * scale;
                    raw[start..start + scale].fill(0);
                }
            }
        }
    }
    let mut buf = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut buf, pixels as u32, pixels as u32);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .and_then(|mut writer| writer.write_image_data(&raw))
            .map_err(|e| e.to_string())?;
    }
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(buf)))
}
async fn qr_start(State(s): State<AppState>) -> Response {
    if !s.adb.is_file() {
        return fail(StatusCode::BAD_REQUEST, "Bundled ADB is missing.");
    }
    let id = uuid::Uuid::new_v4().to_string();
    let service = format!(
        "studio-{}",
        rand::thread_rng()
            .sample_iter(Alphanumeric)
            .take(10)
            .map(char::from)
            .collect::<String>()
    );
    let password = rand::thread_rng()
        .sample_iter(Alphanumeric)
        .take(12)
        .map(char::from)
        .collect::<String>();
    let Ok(image) = qr_png(&format!("WIFI:T:ADB;S:{service};P:{password};;")) else {
        return fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not create the pairing QR code.",
        );
    };
    let session = Session {
        id: id.clone(),
        status: "waiting",
        message: "Waiting for your phone to scan the code…".into(),
        image,
        started: now(),
        endpoint: None,
    };
    let value = session.value(true);
    *s.devices.qr.lock().await = Some(session);
    tokio::spawn(qr_poll(s, id, service, password));
    Json(json!({"success":true,"session":value})).into_response()
}
fn qr_endpoint(out: &str, service: &str) -> Option<SocketAddr> {
    services(out).find_map(|(name, kind, addr)| {
        let name = name
            .trim_end_matches('.')
            .strip_suffix(".local")
            .unwrap_or(name.trim_end_matches('.'));
        let name = name.strip_suffix("._adb-tls-pairing._tcp").unwrap_or(name);
        (kind == "pairing" && name == service).then_some(addr)
    })
}
// Pairing intent covers connecting to this phone, not every device visible
// on the network. If discovery is ambiguous, let the user choose in Scan.
fn connect_endpoint_for_host(output: &str, host: IpAddr) -> Option<SocketAddr> {
    let mut endpoints = services(output)
        .filter(|(_, kind, address)| *kind == "connect" && address.ip() == host)
        .map(|(_, _, address)| address);
    let first = endpoints.next()?;
    endpoints.all(|other| other == first).then_some(first)
}

async fn connect_paired_host(s: AppState, host: IpAddr) {
    let _ = tokio::time::timeout(Duration::from_secs(12), async {
        for _ in 0..4 {
            if let Ok(out) = run(&s, &["mdns", "services"]).await {
                if let Some(endpoint) = connect_endpoint_for_host(&out, host) {
                    let address = endpoint.to_string();
                    if run(&s, &["connect", &address]).await.is_ok_and(|reply| {
                        reply.starts_with("connected to ")
                            || reply.starts_with("already connected to ")
                    }) {
                        s.log("Connected to the newly paired device.");
                        return;
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
    .await;
}

async fn qr_poll(s: AppState, id: String, service: String, password: String) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
    loop {
        {
            let mut q = s.devices.qr.lock().await;
            let Some(v) = q.as_mut().filter(|v| v.id == id && v.status == "waiting") else {
                return;
            };
            if tokio::time::Instant::now() >= deadline {
                v.status = "expired";
                v.message = "QR code expired. Generate a new one, or try manual pairing.".into();
                return;
            }
        }
        if let Ok(out) = run(&s, &["mdns", "services"]).await {
            if let Some(peer) = qr_endpoint(&out, &service) {
                let host = peer.ip();
                let peer = peer.to_string();
                {
                    let mut q = s.devices.qr.lock().await;
                    let Some(v) = q.as_mut().filter(|v| v.id == id && v.status == "waiting") else {
                        return;
                    };
                    v.endpoint = Some(peer.clone());
                    v.status = "pairing";
                    v.message = "Phone found, completing pairing…".into();
                }
                let result = pair_device(&s, &peer, &password).await;
                if let Some(v) = s
                    .devices
                    .qr
                    .lock()
                    .await
                    .as_mut()
                    .filter(|v| v.id == id && v.status == "pairing")
                {
                    match result {
                        Ok(msg) => {
                            v.status = "paired";
                            v.message = msg;
                            tokio::spawn(connect_paired_host(s.clone(), host));
                        }
                        Err(msg) => {
                            v.status = "failed";
                            v.message = msg;
                        }
                    }
                }
                return;
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}
async fn qr_status(State(s): State<AppState>, Query(r): Query<SessionRequest>) -> Response {
    let q = s.devices.qr.lock().await;
    match q
        .as_ref()
        .filter(|v| r.id.as_deref() == Some(v.id.as_str()))
    {
        Some(v) => Json(json!({"success":true,"session":v.value(false)})).into_response(),
        None => fail(StatusCode::NOT_FOUND, "QR pairing session not found."),
    }
}
async fn qr_cancel(State(s): State<AppState>, Json(r): Json<SessionRequest>) -> Response {
    if let Some(v) = s.devices.qr.lock().await.as_mut().filter(|v| {
        r.id.as_deref().is_none_or(|id| id == v.id.as_str())
            && matches!(v.status, "waiting" | "pairing")
    }) {
        v.status = "cancelled";
        v.message = "QR pairing cancelled.".into();
    }
    Json(json!({"success":true})).into_response()
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/kill-server", post(kill))
        .route("/api/pair", post(pair))
        .route("/api/pair/qr/start", post(qr_start))
        .route("/api/pair/qr/status", get(qr_status))
        .route("/api/pair/qr/cancel", post(qr_cancel))
        .route("/api/connect", post(connect))
        .route("/api/disconnect", post(disconnect))
        .route("/api/tcpip", post(tcpip))
        .route("/api/discovery/scan", post(scan))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_and_ip_are_not_flags_or_shell_text() {
        let host = |ip: &str, port: Value| {
            endpoint(&Endpoint {
                ip: ip.to_owned(),
                port,
                code: None,
            })
        };
        assert_eq!(
            host("192.168.1.2", json!("30301")).as_deref(),
            Some("192.168.1.2:30301")
        );
        assert_eq!(host("::1", json!(30301)).as_deref(), Some("[::1]:30301"));
        assert_eq!(host("-a", json!(30301)), None);
        assert_eq!(host("127.0.0.1", json!(0)), None);
        assert_eq!(host("127.0.0.1", json!(65536)), None);
        assert_eq!(host("127.0.0.1", json!("123;false")), None);
    }

    #[test]
    fn adb_output_requires_positive_confirmation() {
        assert!(pair_confirmed("Successfully paired to 192.168.1.2:30301"));
        assert!(!pair_confirmed("Failed to pair: wrong code"));
        assert!(!pair_confirmed("device not paired"));
    }

    #[test]
    fn recognizes_wireless_and_usb_device_listing() {
        let entries=parse_devices("List of devices attached\r\nABC123 device product:a model:Pixel_8\r\n192.168.1.2:30301 offline\r\n");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["id"], "ABC123");
        assert_eq!(entries[0]["name"], "Pixel 8");
        assert_eq!(entries[1]["status"], "offline");
    }
}
