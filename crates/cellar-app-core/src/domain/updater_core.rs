//! Update checking, signed download, and install.
//!
//! The updater is opt-in and offline by default: nothing here runs unless a
//! front end calls [`check`]. Packages are verified with the minisign public key
//! compiled into the binary before anything is written to disk.

use std::{collections::HashMap, path::PathBuf, time::Duration};

use base64::Engine as _;
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;

/// Release manifest published with every GitHub release.
pub const ENDPOINT: &str = "https://github.com/MRL-00/cellar/releases/latest/download/latest.json";
pub const MAX_MANIFEST_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_UPDATE_BYTES: usize = 1024 * 1024 * 1024;

/// Minisign public key the release workflow signs packages with.
pub const PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEU1QjRGMjE3RTI1ODYwOEQKUldTTllGamlGL0swNWRCNnE5enNpTUZycE5wZU9CWDlpbm9EcEFxQzFYN3BBZ3pCQ0hvMWV5SHQK";

/// A newer release the app can download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub url: String,
    pub signature: String,
}

/// Where the updater is in its lifecycle.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    Available(UpdateInfo),
    UpToDate,
    Downloading(f32),
    Installing,
    Error(String),
}

impl UpdateStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Idle => "Ready".into(),
            Self::Checking => "Checking…".into(),
            Self::Available(update) => format!("Update available: v{}", update.version),
            Self::UpToDate => "Up to date".into(),
            Self::Downloading(fraction) => format!("Downloading… {:.0}%", fraction * 100.),
            Self::Installing => "Installing…".into(),
            Self::Error(error) => format!("Error: {error}"),
        }
    }

    /// Whether a check may start now.
    pub fn can_check(&self) -> bool {
        !matches!(
            self,
            Self::Checking | Self::Available(_) | Self::Downloading(_) | Self::Installing
        )
    }

    /// Installing only makes sense for a packaged app.
    pub fn can_install(&self) -> bool {
        matches!(self, Self::Available(_)) && packaged_app_path().is_ok()
    }

    /// Whether the "update available" toast should be on screen.
    pub fn shows_toast(&self, dismissed_version: Option<&str>) -> bool {
        matches!(self, Self::Available(update)
            if dismissed_version != Some(update.version.as_str()))
    }
}

/// Progress a running install reports to the UI.
#[derive(Clone, Debug, PartialEq)]
pub enum UpdateEvent {
    Downloading(f32),
    Installing,
}

#[derive(Deserialize)]
struct Manifest {
    version: String,
    notes: Option<String>,
    platforms: HashMap<String, Platform>,
}

#[derive(Deserialize)]
struct Platform {
    url: String,
    signature: String,
}

/// Fetches the release manifest and returns the update, if one is newer.
pub async fn check(current_version: &str) -> Result<Option<UpdateInfo>, String> {
    let response = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("Cellar/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| error.to_string())?
        .get(ENDPOINT)
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?;
    if response
        .content_length()
        .is_some_and(|length| length > MAX_MANIFEST_BYTES as u64)
    {
        return Err("update manifest is unexpectedly large".into());
    }
    let bytes = response.bytes().await.map_err(|error| error.to_string())?;
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err("update manifest is unexpectedly large".into());
    }
    select_update(&bytes, current_version, platform_target())
}

/// Picks this platform's package out of the manifest when it is newer than
/// `current`, and rejects anything that is not HTTPS-signed.
pub fn select_update(
    bytes: &[u8],
    current: &str,
    target: &str,
) -> Result<Option<UpdateInfo>, String> {
    let mut manifest: Manifest =
        serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let remote = Version::parse(manifest.version.trim_start_matches('v'))
        .map_err(|error| format!("invalid update version: {error}"))?;
    let current = Version::parse(current.trim_start_matches('v'))
        .map_err(|error| format!("invalid app version: {error}"))?;
    if remote <= current {
        return Ok(None);
    }
    let platform = manifest
        .platforms
        .remove(target)
        .ok_or_else(|| format!("release does not support {target}"))?;
    if !platform.url.starts_with("https://") {
        return Err("update URL must use HTTPS".into());
    }
    if platform.signature.trim().is_empty() {
        return Err("update signature is missing".into());
    }
    Ok(Some(UpdateInfo {
        version: remote.to_string(),
        notes: manifest.notes,
        url: platform.url,
        signature: platform.signature,
    }))
}

/// Downloads, verifies, and installs `update`, reporting progress as it goes.
pub async fn download_and_install(
    update: &UpdateInfo,
    report: impl Fn(UpdateEvent),
) -> Result<PathBuf, String> {
    let bytes = download(&update.url, &report).await?;
    verify_signature(&bytes, &update.signature)?;
    report(UpdateEvent::Installing);
    install(&bytes)
}

async fn download(url: &str, report: &impl Fn(UpdateEvent)) -> Result<Vec<u8>, String> {
    let response = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .user_agent(concat!("Cellar/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| error.to_string())?
        .get(url)
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?;
    let total = response.content_length().filter(|total| *total > 0);
    if total.is_some_and(|length| length > MAX_UPDATE_BYTES as u64) {
        return Err("update package is unexpectedly large".into());
    }
    let mut response = response;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        if bytes.len().saturating_add(chunk.len()) > MAX_UPDATE_BYTES {
            return Err("update package is unexpectedly large".into());
        }
        bytes.extend_from_slice(&chunk);
        if let Some(total) = total {
            report(UpdateEvent::Downloading(bytes.len() as f32 / total as f32));
        }
    }
    Ok(bytes)
}

/// Checks the package against the compiled-in minisign key.
pub fn verify_signature(bytes: &[u8], signature: &str) -> Result<(), String> {
    let public_key = base64::engine::general_purpose::STANDARD
        .decode(PUBLIC_KEY)
        .map_err(|error| error.to_string())?;
    let public_key = std::str::from_utf8(&public_key).map_err(|error| error.to_string())?;
    let public_key = PublicKey::decode(public_key).map_err(|error| error.to_string())?;
    let signature = base64::engine::general_purpose::STANDARD
        .decode(signature)
        .map_err(|error| error.to_string())?;
    let signature = std::str::from_utf8(&signature).map_err(|error| error.to_string())?;
    let signature = Signature::decode(signature).map_err(|error| error.to_string())?;
    public_key
        .verify(bytes, &signature, true)
        .map_err(|error| format!("update signature verification failed: {error}"))
}

#[cfg(target_os = "macos")]
fn install(bytes: &[u8]) -> Result<PathBuf, String> {
    use flate2::read::GzDecoder;

    let current_app = packaged_app_path()?;
    let parent = current_app
        .parent()
        .ok_or_else(|| "Cellar.app has no parent directory".to_string())?;
    let extraction = tempfile::Builder::new()
        .prefix(".cellar-update-")
        .tempdir_in(parent)
        .map_err(|error| error.to_string())?;
    tar::Archive::new(GzDecoder::new(bytes))
        .unpack(extraction.path())
        .map_err(|error| error.to_string())?;
    let new_app = extraction.path().join("Cellar.app");
    let new_executable = new_app.join("Contents/MacOS/Cellar");
    if !new_executable.is_file() {
        return Err("update archive does not contain Cellar.app".into());
    }
    let verified = std::process::Command::new("codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(&new_app)
        .status()
        .map_err(|error| error.to_string())?;
    if !verified.success() {
        return Err("downloaded Cellar.app failed code-signature verification".into());
    }
    let backup_root = tempfile::Builder::new()
        .prefix(".cellar-backup-")
        .tempdir_in(parent)
        .map_err(|error| error.to_string())?;
    let backup = backup_root.path().join("Cellar.app");
    std::fs::rename(&current_app, &backup).map_err(|error| error.to_string())?;
    if let Err(error) = std::fs::rename(&new_app, &current_app) {
        std::fs::rename(&backup, &current_app).map_err(|rollback| {
            format!("install failed: {error}; rollback also failed: {rollback}")
        })?;
        return Err(format!("install failed: {error}"));
    }
    Ok(current_app.join("Contents/MacOS/Cellar"))
}

#[cfg(not(target_os = "macos"))]
fn install(_: &[u8]) -> Result<PathBuf, String> {
    Err("the signed updater is currently available for macOS only".into())
}

/// The `Cellar.app` bundle the running executable lives in.
pub fn packaged_app_path() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|error| error.to_string())?
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .map(PathBuf::from)
        .ok_or_else(|| "updates can only be installed from a packaged Cellar.app".into())
}

/// The manifest key this build should download.
pub fn platform_target() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "darwin-aarch64",
        ("macos", "x86_64") => "darwin-x86_64",
        ("windows", "x86_64") => "windows-x86_64",
        ("linux", "x86_64") => "linux-x86_64",
        _ => "unsupported",
    }
}

#[cfg(test)]
mod tests {
    use super::{platform_target, select_update, verify_signature, UpdateStatus};

    #[test]
    fn selects_only_newer_https_platform_updates() {
        let json = br#"{
          "version":"2.0.0",
          "notes":"new",
          "platforms":{"darwin-aarch64":{"url":"https://example.com/app.tar.gz","signature":"sig"}}
        }"#;
        let update = select_update(json, "1.0.0", "darwin-aarch64")
            .unwrap()
            .unwrap();
        assert_eq!(update.version, "2.0.0");
        assert_eq!(update.notes.as_deref(), Some("new"));
        assert!(select_update(json, "2.0.0", "darwin-aarch64")
            .unwrap()
            .is_none());
        assert!(select_update(json, "1.0.0", "linux-x86_64").is_err());
    }

    #[test]
    fn rejects_insecure_or_unsigned_manifests() {
        let plain = br#"{"version":"2.0.0","platforms":{"t":{"url":"http://x","signature":"s"}}}"#;
        assert!(select_update(plain, "1.0.0", "t").is_err());
        let unsigned =
            br#"{"version":"2.0.0","platforms":{"t":{"url":"https://x","signature":" "}}}"#;
        assert!(select_update(unsigned, "1.0.0", "t").is_err());
        assert!(select_update(b"{}", "1.0.0", "t").is_err());
        assert!(select_update(plain, "nope", "t").is_err());
    }

    #[test]
    fn signature_verification_needs_a_real_minisign_signature() {
        assert!(verify_signature(b"payload", "not-base64!!").is_err());
        assert!(verify_signature(b"payload", "").is_err());
    }

    #[test]
    fn status_labels_and_gates_match_the_settings_page() {
        assert_eq!(UpdateStatus::Idle.label(), "Ready");
        assert_eq!(UpdateStatus::Checking.label(), "Checking…");
        assert_eq!(UpdateStatus::UpToDate.label(), "Up to date");
        assert_eq!(UpdateStatus::Installing.label(), "Installing…");
        assert_eq!(UpdateStatus::Downloading(0.5).label(), "Downloading… 50%");
        assert_eq!(UpdateStatus::Error("x".into()).label(), "Error: x");
        assert!(UpdateStatus::Idle.can_check());
        assert!(!UpdateStatus::Checking.can_check());
        assert!(!UpdateStatus::UpToDate.can_install());
        assert!(!UpdateStatus::Idle.shows_toast(None));
        assert!(!platform_target().is_empty());
    }
}
