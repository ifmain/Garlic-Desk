use ring::{digest, signature};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

const ROOT: &str = "https://github.com/ifmain/Garlic-Desk/releases/download";
const INDEX: &str = "https://api.github.com/repos/ifmain/Garlic-Desk/releases?per_page=50";
const MAX_PACKAGE: u64 = 128 << 20;
const SIGNATURE_LEN: u64 = 384;
const PUBLIC_KEY: &[u8] = include_bytes!("../release-public.der");

#[derive(Clone, Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Clone, Serialize)]
pub struct Candidate {
    tag: String,
    version: String,
    size: u64,
    #[serde(skip)]
    sha256: String,
}

struct Download {
    path: PathBuf,
    signature: Vec<u8>,
}

#[derive(Default)]
pub struct Updates {
    selection: Mutex<Option<Candidate>>,
    download: Mutex<Option<Download>>,
}

fn artifact() -> &'static str {
    if cfg!(target_os = "android") { "Garlic-Desk-Android.apk" } else { "Garlic-Desk-Windows-x64.exe" }
}

fn version_parts(value: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = value.split('.').map(str::parse).collect::<Result<_, _>>().ok()?;
    let parts: [u32; 3] = parts.try_into().ok()?;
    (value == format!("{}.{}.{}", parts[0], parts[1], parts[2])).then_some(parts)
}

fn select(releases: Vec<Release>, previews: bool, current: [u32; 3], name: &str) -> Option<Candidate> {
    releases.into_iter().filter(|release| !release.draft && (previews || !release.prerelease))
        .filter_map(|release| {
            let version = release.tag_name.strip_prefix('v')?.to_owned();
            let parts = version_parts(&version)?;
            if parts <= current { return None; }
            let sig_name = format!("{name}.sig");
            if !release.assets.iter().any(|asset| asset.name == sig_name && asset.size == SIGNATURE_LEN) { return None; }
            let asset = release.assets.iter().find(|asset| asset.name == name && (1..=MAX_PACKAGE).contains(&asset.size))?;
            let hash = asset.digest.as_deref()?.strip_prefix("sha256:")?;
            if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) { return None; }
            Some((parts, Candidate { tag: release.tag_name, version, size: asset.size, sha256: hash.to_ascii_lowercase() }))
        }).max_by_key(|(parts, _)| *parts).map(|(_, candidate)| candidate)
}

fn client(timeout: Duration) -> Result<reqwest::Client, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder().https_only(true).user_agent("Garlic-Desk-Updater")
        .timeout(timeout).connect_timeout(Duration::from_secs(8)).build().map_err(|error| error.to_string())
}

async fn read_bounded(mut response: reqwest::Response, limit: u64, progress: impl Fn(u64)) -> Result<Vec<u8>, String> {
    if response.content_length().is_some_and(|size| size > limit) { return Err("Update response is too large".into()); }
    let mut buffer = Vec::new();
    while let Some(bytes) = response.chunk().await.map_err(|error| error.to_string())? {
        if (buffer.len() + bytes.len()) as u64 > limit { return Err("Update response is too large".into()); }
        buffer.extend_from_slice(&bytes);
        progress(buffer.len() as u64);
    }
    Ok(buffer)
}

fn verify_signature(package: &[u8], sig: &[u8]) -> Result<(), String> {
    if sig.len() as u64 != SIGNATURE_LEN { return Err("Invalid update signature length".into()); }
    signature::UnparsedPublicKey::new(&signature::RSA_PKCS1_2048_8192_SHA256, PUBLIC_KEY)
        .verify(package, sig).map_err(|_| "Garlic Desk update signature is invalid".into())
}

#[tauri::command]
pub async fn desk_check_updates(previews: bool, state: State<'_, Updates>) -> Result<Option<Candidate>, String> {
    let current = version_parts(env!("CARGO_PKG_VERSION")).ok_or("Invalid current version")?;
    let response = client(Duration::from_secs(12))?.get(INDEX).header("Accept", "application/vnd.github+json")
        .send().await.and_then(reqwest::Response::error_for_status).map_err(|error| error.to_string())?;
    let raw = read_bounded(response, 4 << 20, |_| {}).await?;
    let releases = serde_json::from_slice(&raw).map_err(|error| error.to_string())?;
    let candidate = select(releases, previews, current, artifact());
    *state.selection.lock().await = candidate.clone();
    Ok(candidate)
}

#[tauri::command]
pub async fn desk_download_update(app: AppHandle, state: State<'_, Updates>) -> Result<(), String> {
    let candidate = state.selection.lock().await.clone().ok_or("Check for updates first")?;
    let mut download = state.download.try_lock().map_err(|_| "An update is already downloading")?;
    let next = client(Duration::from_secs(180))?;
    let url = format!("{ROOT}/{}/{}", candidate.tag, artifact());
    let response = next.get(&url).send().await.and_then(reqwest::Response::error_for_status).map_err(|error| error.to_string())?;
    let package = read_bounded(response, candidate.size, |received| {
        let _ = app.emit("desk-update-progress", serde_json::json!({"received": received, "total": candidate.size}));
    }).await?;
    let calculated = digest::digest(&digest::SHA256, &package).as_ref().iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    if package.len() as u64 != candidate.size || calculated != candidate.sha256 { return Err("Update checksum differs from GitHub".into()); }
    let response = next.get(format!("{url}.sig")).send().await.and_then(reqwest::Response::error_for_status).map_err(|error| error.to_string())?;
    let sig = read_bounded(response, SIGNATURE_LEN, |_| {}).await?;
    verify_signature(&package, &sig)?;
    let cache = app.path().app_cache_dir().map_err(|error| error.to_string())?.join("updates");
    tokio::fs::create_dir_all(&cache).await.map_err(|error| error.to_string())?;
    let filename = format!("{}-{:016x}-{}", candidate.version, rand::random::<u64>(), artifact());
    let path = cache.join(filename);
    tokio::fs::write(&path, package).await.map_err(|error| error.to_string())?;
    if let Some(old) = download.replace(Download { path, signature: sig }) { let _ = tokio::fs::remove_file(old.path).await; }
    Ok(())
}

#[tauri::command]
pub async fn desk_install_update(app: AppHandle, state: State<'_, Updates>) -> Result<(), String> {
    let download = state.download.lock().await;
    let download = download.as_ref().ok_or("Download the verified update first")?;
    let package = tokio::fs::read(&download.path).await.map_err(|error| error.to_string())?;
    verify_signature(&package, &download.signature)?;
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new(&download.path).spawn().map_err(|error| error.to_string())?;
        app.exit(0);
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        Err("Automatic installation is not supported on this platform".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, prerelease: bool, signed: bool) -> Release {
        let name = "Garlic-Desk-Windows-x64.exe";
        let mut assets = vec![Asset { name: name.into(), size: 12, digest: Some(format!("sha256:{}", "0".repeat(64))) }];
        if signed { assets.push(Asset { name: format!("{name}.sig"), size: SIGNATURE_LEN, digest: None }); }
        Release { tag_name: tag.into(), draft: false, prerelease, assets }
    }

    #[test]
    fn matches_channel_and_requires_a_newer_signed_asset() {
        let available = || vec![release("v0.1.1", false, true), release("v0.1.2", true, true), release("v0.1.3", false, false)];
        assert_eq!(select(available(), false, [0, 1, 0], artifact()).unwrap().tag, "v0.1.1");
        assert_eq!(select(available(), true, [0, 1, 0], artifact()).unwrap().tag, "v0.1.2");
        assert!(select(available(), true, [0, 1, 2], artifact()).is_none());
        assert!(verify_signature(b"tampered", &[0; 384]).is_err());
    }
}
