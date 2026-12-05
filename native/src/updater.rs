//! Self-update from GitHub Releases.
//!
//! A background thread asks the GitHub API for the latest release. If its tag
//! is newer than this build, it downloads the `HolidayLights.exe` asset,
//! checks the SHA-256 digest GitHub publishes for it, then swaps it in:
//! Windows lets a running exe be *renamed*, so we move ourselves aside to
//! `*.old`, drop the new exe into place and tell the main thread to restart.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::Urlmon::URLDownloadToFileW;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const OWNER: &str = "Beasleydog";
pub const REPO: &str = "christmaslights";
pub const ASSET: &str = "HolidayLights.exe";
pub const WM_APP_UPDATE_READY: u32 = WM_APP + 3;

pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let mut it = s.split(|c: char| c == '.' || c == '-' || c == '+').map(|p| p.parse::<u32>().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0)))
}

fn current() -> (u32, u32, u32) {
    parse_version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0))
}

fn work_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("HolidayLights").join("update")
}

fn download(url: &str, to: &Path) -> bool {
    let _ = std::fs::remove_file(to);
    unsafe {
        URLDownloadToFileW(None, &HSTRING::from(url), &HSTRING::from(to.as_os_str()), 0, None).is_ok()
    }
}

/// Remove the previous exe left behind by an update (it may still be locked
/// for a moment while the old process exits).
pub fn cleanup_old() {
    {
        let exe = crate::platform::exe_path();
        let old = exe.with_extension("exe.old");
        if old.exists() {
            std::thread::spawn(move || {
                for _ in 0..40 {
                    if std::fs::remove_file(&old).is_ok() || !old.exists() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
            });
        }
    }
}

/// What one look at the latest release came to.
enum Found {
    /// nothing newer than this build
    Current,
    /// the newer exe is in place (this one is now `*.old`); restart to run it
    Swapped(String),
    /// couldn't reach GitHub, or the download didn't check out
    Failed,
}

/// Check once; on success the new exe is already in place and the controller
/// window has been told to restart. Returns the new version string if applied.
fn check_and_apply(controller: isize) -> Option<String> {
    match fetch_latest() {
        Found::Swapped(tag) => {
            unsafe {
                let _ = PostMessageW(HWND(controller as *mut _), WM_APP_UPDATE_READY, WPARAM(0), LPARAM(0));
            }
            Some(tag)
        }
        _ => None,
    }
}

fn fetch_latest() -> Found {
    fetch_latest_inner().unwrap_or(Found::Failed)
}

fn fetch_latest_inner() -> Option<Found> {
    let dir = work_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    // cache-buster so WinINet never hands us a stale answer
    let api = format!("https://api.github.com/repos/{OWNER}/{REPO}/releases/latest?t={stamp}");
    let json_path = dir.join("latest.json");
    if !download(&api, &json_path) {
        return None;
    }
    let text = std::fs::read_to_string(&json_path).ok()?;
    let _ = std::fs::remove_file(&json_path);
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    if v["draft"].as_bool() == Some(true) || v["prerelease"].as_bool() == Some(true) {
        return Some(Found::Current);
    }
    let tag = v["tag_name"].as_str()?.to_string();
    if parse_version(&tag)? <= current() {
        return Some(Found::Current);
    }
    let asset = v["assets"].as_array()?.iter().find(|a| a["name"].as_str() == Some(ASSET))?;
    let url = asset["browser_download_url"].as_str()?;
    let want_size = asset["size"].as_u64();
    let digest = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(|s| s.to_ascii_lowercase());

    let new_exe = dir.join(ASSET);
    if !download(&format!("{url}?t={stamp}"), &new_exe) {
        return None;
    }
    let bytes = std::fs::read(&new_exe).ok()?;
    // sanity: a Windows executable of the advertised size and hash
    let ok_pe = bytes.len() > 512 * 1024 && bytes.starts_with(b"MZ");
    let ok_size = want_size.map(|s| s == bytes.len() as u64).unwrap_or(true);
    let ok_hash = match &digest {
        Some(d) => {
            let h = Sha256::digest(&bytes);
            let hex: String = h.iter().map(|b| format!("{b:02x}")).collect();
            &hex == d
        }
        None => true,
    };
    if !(ok_pe && ok_size && ok_hash) {
        let _ = std::fs::remove_file(&new_exe);
        return None;
    }

    // swap ourselves out
    let exe = crate::platform::exe_path();
    let old = exe.with_extension("exe.old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).ok()?;
    if std::fs::copy(&new_exe, &exe).is_err() {
        let _ = std::fs::rename(&old, &exe); // put things back
        return None;
    }
    let _ = std::fs::remove_file(&new_exe);
    Some(Found::Swapped(tag))
}

/// Where a "Check for updates" click has got to (shown in settings).
#[derive(Clone, PartialEq, Default)]
pub enum Manual {
    #[default]
    Idle,
    Checking,
    UpToDate,
    /// the new exe is in place; the app is restarting into it
    Updating(String),
    Failed,
}

/// Check right now, from the settings window, ignoring the "Update
/// automatically" setting. Runs on its own thread; `state` follows along and
/// `wake` is called each time it changes. Once a newer exe is swapped in, the
/// caller tells the app to restart (see `platform::COPY_UPDATED`).
pub fn check_now(state: std::sync::Arc<std::sync::Mutex<Manual>>, wake: impl Fn() + Send + 'static) {
    *state.lock().unwrap() = Manual::Checking;
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let started = std::time::Instant::now();
        let found = if dev_build() { Found::Current } else { fetch_latest() };
        // long enough to see that it looked
        if let Some(rest) = std::time::Duration::from_millis(700).checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
        *state.lock().unwrap() = match found {
            Found::Current => Manual::UpToDate,
            Found::Swapped(tag) => Manual::Updating(tag.trim_start_matches(['v', 'V']).to_string()),
            Found::Failed => Manual::Failed,
        };
        wake();
    });
}

/// The version named by the latest release's `version.txt` asset. This goes
/// through the plain download URL, which (unlike the API) has no per-IP rate
/// limit, so it is cheap to poll often. None if unreachable or missing.
fn latest_hint() -> Option<(u32, u32, u32)> {
    let dir = work_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let url = format!("https://github.com/{OWNER}/{REPO}/releases/latest/download/version.txt?t={stamp}");
    let path = dir.join("version.txt");
    if !download(&url, &path) {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok();
    let _ = std::fs::remove_file(&path);
    let text = text?;
    // a 404 page or anything else that isn't a short version string
    if text.len() > 32 {
        return None;
    }
    parse_version(&text)
}

/// Spawn the background checker. Every 10 minutes it polls `version.txt`;
/// only when that names a newer version does it ask the API and update.
/// If `version.txt` can't be read it falls back to the API every 6 hours.
/// A copy run straight out of cargo's `target` folder is a developer build: it must
/// never replace itself with the published release (set HOLIDAYLIGHTS_QUICKUPDATE to
/// test updating anyway).
pub(crate) fn dev_build() -> bool {
    let exe = crate::platform::exe_path();
    exe.components().any(|c| c.as_os_str().eq_ignore_ascii_case("target")) && std::env::var_os("HOLIDAYLIGHTS_QUICKUPDATE").is_none()
}

pub fn start(controller: HWND, enabled: impl Fn() -> bool + Send + 'static) {
    use std::time::{Duration, Instant};
    if dev_build() {
        return;
    }
    let ctl = controller.0 as isize;
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let quick = std::env::var_os("HOLIDAYLIGHTS_QUICKUPDATE").is_some();
        std::thread::sleep(Duration::from_secs(if quick { 3 } else { 45 }));
        let mut last_api: Option<Instant> = None;
        loop {
            if enabled() {
                let api_due = last_api.map_or(true, |t| t.elapsed() >= Duration::from_secs(6 * 3600));
                let go = match latest_hint() {
                    Some(v) => v > current(),
                    None => api_due,
                };
                if go {
                    last_api = Some(Instant::now());
                    if check_and_apply(ctl).is_some() {
                        return;
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(if quick { 20 } else { 600 }));
        }
    });
}
