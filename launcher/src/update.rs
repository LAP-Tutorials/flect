use crate::AppState;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use reqwest::{Client, Url};
use semver::Version;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{Duration, Instant},
};
use tokio::{io::AsyncWriteExt, sync::Mutex};

const RELEASE_API: &str = "https://api.github.com/repos/LAP-Tutorials/flect/releases/latest";
const RELEASES: &str = "https://github.com/LAP-Tutorials/flect/releases";
const MAX_ASSET: u64 = 128 * 1024 * 1024;
const MAX_RELEASE: usize = 512 * 1024;
const INSTALL_MARKER: &str = "installed-preview.flag";
static CACHE: OnceLock<Mutex<Option<(Instant, StatusCode, Value)>>> = OnceLock::new();
static INSTALL: Mutex<()> = Mutex::const_new(());

#[derive(Debug, Clone)]
struct Asset {
    name: String,
    url: String,
    digest: String,
    size: u64,
}
struct Release {
    latest: Version,
    tag: String,
    asset: Option<Asset>,
}

fn stable_version(tag: &str) -> Option<Version> {
    let v = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
    (v.pre.is_empty() && v.build.is_empty()).then_some(v)
}
fn installed_version() -> Option<Version> {
    let package: Value = serde_json::from_str(include_str!("../../package.json")).ok()?;
    Version::parse(package["version"].as_str()?).ok()
}
fn package_name(installed: bool, arch: &str) -> Option<String> {
    let arch = match arch {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        _ => return None,
    };
    Some(if installed {
        format!("flect-installer-windows-{arch}.msi")
    } else {
        format!("flect-portable-windows-{arch}.zip")
    })
}
async fn installed(s: &AppState) -> bool {
    tokio::fs::metadata(s.root.join(INSTALL_MARKER))
        .await
        .is_ok_and(|m| m.is_file())
}
fn describe_release(release: &Value, expected: Option<&str>) -> Option<Release> {
    if release["draft"].as_bool()? || release["prerelease"].as_bool()? {
        return None;
    }
    let tag = release["tag_name"].as_str()?.to_string();
    let latest = stable_version(&tag)?;
    let asset = expected.and_then(|name| {
        let mut matching = release["assets"]
            .as_array()?
            .iter()
            .filter(|a| a["name"].as_str() == Some(name));
        let row = matching.next()?;
        if matching.next().is_some() || row["state"].as_str() != Some("uploaded") {
            return None;
        }
        let digest = row["digest"].as_str()?.strip_prefix("sha256:")?;
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let size = row["size"].as_u64()?;
        if size == 0 || size >= MAX_ASSET {
            return None;
        }
        let url = format!("{RELEASES}/download/{tag}/{name}");
        // Ignore external or mutated asset URLs instead of accepting them.
        if row["browser_download_url"].as_str()? != url {
            return None;
        }
        Some(Asset {
            name: name.into(),
            url,
            digest: digest.to_ascii_lowercase(),
            size,
        })
    });
    Some(Release { latest, tag, asset })
}
fn api_client(timeout: Duration) -> Result<Client, reqwest::Error> {
    Client::builder()
        .user_agent("Flect-updater")
        .connect_timeout(Duration::from_secs(5))
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
}
async fn latest(expected: Option<&str>) -> Option<Release> {
    let mut response = api_client(Duration::from_secs(8))
        .ok()?
        .get(RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if chunk.len() > MAX_RELEASE.saturating_sub(bytes.len()) {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    describe_release(&serde_json::from_slice(&bytes).ok()?, expected)
}
pub async fn check(State(s): State<AppState>) -> Response {
    let mut cache = CACHE.get_or_init(|| Mutex::new(None)).lock().await;
    if let Some((at, code, value)) = &*cache {
        if at.elapsed() < Duration::from_secs(if code.is_success() { 300 } else { 30 }) {
            return (*code, Json(value.clone())).into_response();
        }
    }
    let is_installed = installed(&s).await;
    let name = package_name(is_installed, std::env::consts::ARCH);
    let kind = if is_installed {
        "installer"
    } else {
        "portable"
    };
    let current = installed_version();
    let (code, value) = match (&current, latest(name.as_deref()).await) {
        (Some(current), Some(release)) => {
            let newer = release.latest.cmp_precedence(current).is_gt();
            (
                StatusCode::OK,
                json!({
                    "status": if newer {"available"} else {"current"},
                    "currentVersion":current.to_string(),"latestVersion":release.latest.to_string(),
                    "releaseUrl":format!("{RELEASES}/tag/{}",release.tag),
                    "installAvailable": cfg!(windows) && newer && release.asset.is_some(),
                    "packageKind":kind
                }),
            )
        }
        _ => (
            StatusCode::SERVICE_UNAVAILABLE,
            json!({
                "status":"unavailable","currentVersion":current.map(|v| v.to_string()),
                "releaseUrl":RELEASES,"installAvailable":false,"packageKind":kind
            }),
        ),
    };
    *cache = Some((Instant::now(), code, value.clone()));
    (code, Json(value)).into_response()
}

fn allow_asset_redirect(url: &Url) -> bool {
    url.scheme() == "https"
        && matches!(
            url.host_str(),
            Some(
                "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            )
        )
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.fragment().is_none()
        && !url.path().is_empty()
        && url.path() != "/"
}
async fn download(asset: &Asset, path: &Path) -> Result<(), &'static str> {
    let failure = "Could not download the update from GitHub.";
    let verification = "The update failed download verification. Nothing was installed.";
    let client = api_client(Duration::from_secs(60)).map_err(|_| failure)?;
    let mut url = Url::parse(&asset.url).map_err(|_| failure)?;
    // Build from the authenticated official release metadata, then follow only known
    // GitHub public release-asset hosts. Do not forward any credentials.
    let mut response = client.get(url.clone()).send().await.map_err(|_| failure)?;
    for _ in 0..3 {
        if !response.status().is_redirection() {
            break;
        }
        let target = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| url.join(v).ok())
            .ok_or(failure)?;
        if !allow_asset_redirect(&target) {
            return Err("GitHub returned an unrecognized update download location.");
        }
        url = target;
        response = client.get(url.clone()).send().await.map_err(|_| failure)?;
    }
    if response.status() != reqwest::StatusCode::OK {
        return Err(failure);
    }
    if response
        .content_length()
        .is_some_and(|size| size != asset.size)
    {
        return Err(verification);
    }
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .await
        .map_err(|_| "Could not save the update package.")?;
    let mut written = 0u64;
    let mut digest = Sha256::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| failure)? {
        written = written
            .checked_add(chunk.len() as u64)
            .filter(|n| *n <= asset.size && *n < MAX_ASSET)
            .ok_or(verification)?;
        digest.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|_| "Could not save the update package.")?;
    }
    if written != asset.size || format!("{:x}", digest.finalize()) != asset.digest {
        return Err(verification);
    }
    file.sync_all()
        .await
        .map_err(|_| "Could not finish writing the update package.")
}
fn fail(code: StatusCode, message: &str) -> Response {
    (code, Json(json!({"success":false,"error":message}))).into_response()
}
async fn active(s: &AppState) -> bool {
    crate::mirror::status(s).await["mirroringActive"]
        .as_bool()
        .unwrap_or(false)
}
async fn stage_dir() -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("flect-verified-update-{}", uuid::Uuid::new_v4()));
    tokio::fs::create_dir(&dir).await?;
    Ok(dir)
}
static QUEUED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn in_progress() -> bool {
    QUEUED.load(std::sync::atomic::Ordering::SeqCst) || INSTALL.try_lock().is_err()
}

pub async fn install(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if headers
        .get("x-flect-update")
        .and_then(|value| value.to_str().ok())
        != Some("install")
    {
        return fail(
            StatusCode::FORBIDDEN,
            "Start the update from Flect's dashboard.",
        );
    }
    if !cfg!(windows) {
        return fail(
            StatusCode::BAD_REQUEST,
            "Automatic Flect updates are only available on Windows.",
        );
    }
    let Ok(_lock) = INSTALL.try_lock() else {
        return fail(StatusCode::CONFLICT, "An update is already being prepared.");
    };
    let ordering = std::sync::atomic::Ordering::SeqCst;
    if s.is_closing() {
        return fail(StatusCode::CONFLICT, "Flect is turning off.");
    }
    if QUEUED.load(ordering) {
        return fail(StatusCode::CONFLICT, "An update is already closing Flect.");
    }
    let stop_first = "Stop mirroring before installing an update.";
    if active(&s).await {
        return fail(StatusCode::CONFLICT, stop_first);
    }
    let is_installed = installed(&s).await;
    let Some(name) = package_name(is_installed, std::env::consts::ARCH) else {
        return fail(
            StatusCode::BAD_REQUEST,
            "No update package matches this version of Flect.",
        );
    };
    let Some(current) = installed_version() else {
        return fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Flect could not determine its current version.",
        );
    };
    let Some(release) = latest(Some(&name)).await else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "Could not verify the latest official Flect release.",
        );
    };
    if !release.latest.cmp_precedence(&current).is_gt() {
        return fail(
            StatusCode::CONFLICT,
            "You're already running the latest stable version.",
        );
    }
    let Some(asset) = release.asset else {
        return fail(StatusCode::CONFLICT,"This release has no verified package for your Flect installation. Open the release page for manual options.");
    };
    let Ok(dir) = stage_dir().await else {
        return fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not create a temporary update folder.",
        );
    };
    let package = dir.join(&asset.name);
    let result = tokio::time::timeout(Duration::from_secs(90), download(&asset, &package))
        .await
        .unwrap_or(Err("The download timed out. Nothing was installed."));
    if let Err(e) = result {
        let _ = tokio::fs::remove_dir_all(&dir).await;
        return fail(StatusCode::BAD_GATEWAY, e);
    }
    if active(&s).await {
        let _ = tokio::fs::remove_dir_all(&dir).await;
        return fail(StatusCode::CONFLICT, stop_first);
    }
    let version = release.latest.to_string();
    if crate::apply_update::queue(&s.root, &package, &version, is_installed).is_err() {
        let _ = tokio::fs::remove_dir_all(&dir).await;
        return fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            "The verified update could not start. Nothing was installed.",
        );
    }
    QUEUED.store(true, ordering);
    let _ = tokio::fs::remove_dir_all(&dir).await;
    let notify = s.shutdown.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(350)).await;
        notify.notify_one();
    });
    (
        StatusCode::ACCEPTED,
        Json(json!({
            "success":true,"status":"installing","latestVersion":version,
            "message":"The update was verified. Flect is closing to install it."
        })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Value {
        json!({"draft":false,"prerelease":false,"tag_name":"v1.2.0","assets":[{
            "name":"flect-portable-windows-arm64.zip","state":"uploaded","size":1024,
            "browser_download_url":format!("{RELEASES}/download/v1.2.0/flect-portable-windows-arm64.zip"),
            "digest":format!("sha256:{}","ab".repeat(32))
        }]})
    }
    #[test]
    fn exact_verified_package_and_architecture_are_required() {
        let arm = package_name(false, "aarch64").unwrap();
        let x64 = package_name(true, "x86_64").unwrap();
        assert_eq!(x64, "flect-installer-windows-x64.msi");
        let release = describe_release(&fixture(), Some(&arm)).unwrap();
        assert_eq!(release.latest, Version::new(1, 2, 0));
        assert_eq!(release.asset.unwrap().size, 1024);
        assert!(describe_release(&fixture(), Some(&x64))
            .unwrap()
            .asset
            .is_none());
        let mut malicious = fixture();
        malicious["assets"][0]["browser_download_url"] =
            json!("https://example.org/flect-portable-windows-arm64.zip");
        assert!(describe_release(&malicious, Some(&arm))
            .unwrap()
            .asset
            .is_none());
        let mut unsigned = fixture();
        unsigned["assets"][0]["digest"] = Value::Null;
        assert!(describe_release(&unsigned, Some(&arm))
            .unwrap()
            .asset
            .is_none());
        let mut oversized = fixture();
        oversized["assets"][0]["size"] = json!(MAX_ASSET);
        assert!(describe_release(&oversized, Some(&arm))
            .unwrap()
            .asset
            .is_none());
    }
    #[test]
    fn no_preview_tags_or_non_github_redirects() {
        assert!(installed_version().is_some());
        assert!(stable_version("v1.2.0-rc.2").is_none());
        assert!(stable_version("v1.2.0/other").is_none());
        for (url, allowed) in [
            (
                "https://release-assets.githubusercontent.com/example?sig=test",
                true,
            ),
            ("http://release-assets.githubusercontent.com/example", false),
            (
                "https://release-assets.githubusercontent.com.evil.example/example",
                false,
            ),
            (
                "https://release-assets.githubusercontent.com:8080/example",
                false,
            ),
            (
                "https://user@release-assets.githubusercontent.com/example",
                false,
            ),
            (
                "https://github.com/SomeOtherProject/releases/download/file",
                false,
            ),
        ] {
            assert_eq!(
                allow_asset_redirect(&Url::parse(url).unwrap()),
                allowed,
                "{url}"
            );
        }
    }
}
