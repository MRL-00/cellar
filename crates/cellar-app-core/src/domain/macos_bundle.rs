//! macOS app-bundle staging: when Cellar is launched as a bare executable (for
//! example via `cargo run`), stage a minimal `Cellar.app` next to it and
//! relaunch from there so macOS treats it as a proper app (dock icon, file
//! associations). Also decodes `file://` URLs from open-file events.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static PUBLISH_SEQ: AtomicU64 = AtomicU64::new(0);

/// Where the running executable lives relative to an app bundle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchLocation {
    AppBundle,
    Unbundled,
}

/// Re-executes the current binary from a staged `Cellar.app` unless it is
/// already running inside one. `info_plist` and `icon_icns` are the bundle's
/// resources, supplied by the front end. Never returns when a relaunch occurs.
#[cfg(target_os = "macos")]
pub fn relaunch_from_app_bundle(info_plist: &[u8], icon_icns: &[u8]) {
    use std::os::unix::process::CommandExt;

    let exe = std::env::current_exe().expect("current executable");
    if launch_location(&exe) == LaunchLocation::AppBundle {
        return;
    }
    let bundled = stage_app_bundle(&exe, info_plist, icon_icns).expect("stage Cellar.app");
    let err = std::process::Command::new(&bundled)
        .args(std::env::args().skip(1))
        .exec();
    panic!("relaunch Cellar.app: {err}");
}

/// No-op off macOS.
#[cfg(not(target_os = "macos"))]
pub fn relaunch_from_app_bundle(_info_plist: &[u8], _icon_icns: &[u8]) {}

/// Converts the `file://` URLs from an open-files event into paths, skipping
/// anything that is not a local file URL.
pub fn file_urls_to_paths<I, S>(urls: I) -> Vec<PathBuf>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    urls.into_iter()
        .filter_map(|url| file_url_to_path(url.as_ref()))
        .collect()
}

/// Decodes a single `file://` URL into a path.
pub fn file_url_to_path(value: &str) -> Option<PathBuf> {
    url::Url::parse(value).ok()?.to_file_path().ok()
}

/// Classifies whether `exe` sits at `X.app/Contents/MacOS/<exe>`.
pub fn launch_location(exe: &Path) -> LaunchLocation {
    let macos = exe.parent();
    let contents = macos.and_then(Path::parent);
    let app = contents.and_then(Path::parent);
    match (macos, contents, app) {
        (Some(macos), Some(contents), Some(app))
            if macos.file_name().is_some_and(|name| name == "MacOS")
                && contents.file_name().is_some_and(|name| name == "Contents")
                && app.extension().is_some_and(|ext| ext == "app") =>
        {
            LaunchLocation::AppBundle
        }
        _ => LaunchLocation::Unbundled,
    }
}

/// Writes `Cellar.app` beside `exe` and copies the binary in when stale.
pub fn stage_app_bundle(exe: &Path, plist: &[u8], icns: &[u8]) -> std::io::Result<PathBuf> {
    let app_dir = exe
        .parent()
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "executable has no parent")
        })?
        .join("Cellar.app");
    let contents = app_dir.join("Contents");
    let macos = contents.join("MacOS");
    let resources = contents.join("Resources");
    std::fs::create_dir_all(&macos)?;
    std::fs::create_dir_all(&resources)?;
    std::fs::write(contents.join("Info.plist"), plist)?;
    std::fs::write(resources.join("icon.icns"), icns)?;
    let dest = macos.join("Cellar");
    if needs_copy(exe, &dest) {
        publish_file(exe, &dest)?;
    }
    Ok(dest)
}

/// Atomically replaces `dest` with a copy of `src`.
pub fn publish_file(src: &Path, dest: &Path) -> std::io::Result<()> {
    let file_name = dest.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "destination has no file name",
        )
    })?;
    let seq = PUBLISH_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dest.with_file_name(format!(
        ".{}.tmp.{}-{}",
        file_name.to_string_lossy(),
        std::process::id(),
        seq
    ));
    std::fs::copy(src, &tmp)?;
    if cfg!(windows) {
        let _ = std::fs::remove_file(dest);
    }
    std::fs::rename(&tmp, dest).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Whether `dest` is missing, a different size, or older than `src`.
pub fn needs_copy(src: &Path, dest: &Path) -> bool {
    let Ok(dest_meta) = dest.metadata() else {
        return true;
    };
    let Ok(src_meta) = src.metadata() else {
        return true;
    };
    dest_meta.len() != src_meta.len() || src_meta.modified().ok() > dest_meta.modified().ok()
}

#[cfg(test)]
mod tests {
    use super::{
        file_url_to_path, file_urls_to_paths, launch_location, publish_file, stage_app_bundle,
        LaunchLocation,
    };
    use std::fs;
    use std::path::Path;

    /// The shipping front end's plist, so this test keeps guarding the real
    /// bundle metadata after the legacy desktop app is removed.
    const INFO_PLIST: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../apps/desktop-rune/macos/Info.plist"
    ));

    #[test]
    fn unbundled_exe_is_unbundled() {
        assert!(matches!(
            launch_location(Path::new("/tmp/debug/cellar-desktop")),
            LaunchLocation::Unbundled
        ));
    }

    #[test]
    fn bundled_exe_is_app_bundle() {
        assert!(matches!(
            launch_location(Path::new("/tmp/debug/Cellar.app/Contents/MacOS/Cellar")),
            LaunchLocation::AppBundle
        ));
    }

    #[test]
    fn decodes_file_urls_without_losing_spaces() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("customer data.sqlite");
        let url = url::Url::from_file_path(&path).unwrap();

        assert_eq!(file_url_to_path(url.as_str()), Some(path.clone()));
        assert_eq!(
            file_urls_to_paths([url.as_str(), "https://example.com/x"]),
            vec![path]
        );
    }

    #[test]
    fn stages_plist_icon_and_binary() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("cellar-desktop");
        fs::write(&exe, b"fake-binary").unwrap();
        let dest = stage_app_bundle(&exe, INFO_PLIST, b"icns").unwrap();
        assert_eq!(dest, dir.path().join("Cellar.app/Contents/MacOS/Cellar"));
        assert_eq!(fs::read(&dest).unwrap(), b"fake-binary");
        let plist = fs::read_to_string(dir.path().join("Cellar.app/Contents/Info.plist")).unwrap();
        assert!(plist.contains("<key>CFBundleName</key>"));
        assert!(plist.contains("<key>CFBundleDisplayName</key>"));
        assert!(plist.contains("<string>Cellar</string>"));
        assert!(plist.contains("<key>CFBundleDocumentTypes</key>"));
        assert!(plist.contains("<string>sqlite3</string>"));
        assert_eq!(
            fs::read(dir.path().join("Cellar.app/Contents/Resources/icon.icns")).unwrap(),
            b"icns"
        );
    }

    #[test]
    fn skips_copy_when_dest_is_current() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("cellar-desktop");
        fs::write(&exe, b"v1").unwrap();
        let dest = stage_app_bundle(&exe, b"plist", b"icns").unwrap();
        let first = fs::metadata(&dest).unwrap().modified().unwrap();
        let dest_again = stage_app_bundle(&exe, b"plist", b"icns").unwrap();
        assert_eq!(dest, dest_again);
        assert_eq!(fs::read(&dest).unwrap(), b"v1");
        assert_eq!(fs::metadata(&dest).unwrap().modified().unwrap(), first);
    }

    #[test]
    fn concurrent_publish_leaves_a_complete_payload() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("Cellar");
        fs::write(&dest, b"old").unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let payload_a = vec![b'A'; 256 * 1024];
        let payload_b = vec![b'B'; 256 * 1024];
        fs::write(&a, &payload_a).unwrap();
        fs::write(&b, &payload_b).unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| publish_file(&a, &dest).unwrap());
            scope.spawn(|| publish_file(&b, &dest).unwrap());
        });
        let got = fs::read(&dest).unwrap();
        assert!(
            got == payload_a || got == payload_b,
            "dest was a partial or mixed write ({} bytes)",
            got.len()
        );
    }
}
