//! Self-install: the downloaded exe copies itself to
//! %LOCALAPPDATA%\Programs\Holiday Lights, adds a Start menu shortcut and an
//! entry in Settings > Apps (with a proper uninstaller), then launches the
//! installed copy. No admin rights needed; everything is per-user.

use crate::platform;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
    REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO,
};

const UNINSTALL_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\HolidayLights");

fn env_path(var: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}
pub fn install_dir() -> PathBuf {
    env_path("LOCALAPPDATA").join("Programs").join("Holiday Lights")
}
pub(crate) fn installed_exe() -> PathBuf {
    install_dir().join("HolidayLights.exe")
}
fn shortcut_path() -> PathBuf {
    env_path("APPDATA").join("Microsoft\\Windows\\Start Menu\\Programs\\Holiday Lights.lnk")
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().to_lowercase().replace('/', "\\");
    norm(a) == norm(b)
}

/// Dev builds (cargo's target folder) and explicit opt-outs run in place.
fn portable() -> bool {
    let exe = platform::exe_path().to_string_lossy().to_lowercase();
    exe.contains("\\target\\") || std::env::var_os("HOLIDAYLIGHTS_PORTABLE").is_some()
}

/// Ask any running copy (lights + settings window) to close so its exe can be replaced.
fn stop_running_copies() {
    platform::send_copydata(platform::COPY_QUIT, &[]);
    platform::close_settings_window();
    let start = Instant::now();
    while platform::controller_hwnd().is_some() && start.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(400));
    // anything still holding our exe open (e.g. a second settings window) gets closed for good
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("taskkill")
        .raw_arg(format!("/F /IM HolidayLights.exe /FI \"PID ne {}\"", std::process::id()))
        .creation_flags(CREATE_NO_WINDOW.0)
        .status();
    std::thread::sleep(Duration::from_millis(300));
}

fn reg_set_sz(key: HKEY, name: &str, value: &str) {
    let wide: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
        let _ = RegSetValueExW(key, &HSTRING::from(name), 0, REG_SZ, Some(bytes));
    }
}
fn reg_set_dword(key: HKEY, name: &str, value: u32) {
    unsafe {
        let _ = RegSetValueExW(key, &HSTRING::from(name), 0, REG_DWORD, Some(&value.to_le_bytes()));
    }
}

fn write_uninstall_entry(exe: &Path) {
    unsafe {
        let mut key = HKEY::default();
        if RegCreateKeyExW(HKEY_CURRENT_USER, UNINSTALL_KEY, 0, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut key, None).is_err() {
            return;
        }
        let exe_s = exe.display().to_string();
        reg_set_sz(key, "DisplayName", "Holiday Lights");
        reg_set_sz(key, "DisplayVersion", env!("CARGO_PKG_VERSION"));
        reg_set_sz(key, "Publisher", "Sam Schneider");
        reg_set_sz(key, "DisplayIcon", &exe_s);
        reg_set_sz(key, "InstallLocation", &install_dir().display().to_string());
        reg_set_sz(key, "UninstallString", &format!("\"{exe_s}\" --uninstall"));
        reg_set_sz(key, "URLInfoAbout", "https://lights.samschneider.dev/");
        reg_set_dword(key, "NoModify", 1);
        reg_set_dword(key, "NoRepair", 1);
        let kb = std::fs::metadata(exe).map(|m| (m.len() / 1024) as u32).unwrap_or(6000);
        reg_set_dword(key, "EstimatedSize", kb);
        let _ = RegCloseKey(key);
    }
}

fn create_shortcut(exe: &Path) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe.as_os_str()))?;
        link.SetWorkingDirectory(&HSTRING::from(install_dir().as_os_str()))?;
        link.SetDescription(w!("Cozy string lights for the edges of your screen"))?;
        link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)?;
        let file: IPersistFile = link.cast()?;
        if let Some(parent) = shortcut_path().parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        file.Save(&HSTRING::from(shortcut_path().as_os_str()), true)?;
        Ok(())
    }
}

/// Called at startup in lights mode. Returns true if this process should exit
/// (because it installed itself and launched the installed copy).
pub fn ensure_installed() -> bool {
    let me = platform::exe_path();
    let target = installed_exe();
    if portable() || same_path(&me, &target) {
        // already the installed copy: keep the Start menu entry and Apps entry fresh
        if same_path(&me, &target) {
            if !shortcut_path().exists() {
                let _ = create_shortcut(&target);
            }
            write_uninstall_entry(&target);
        }
        return false;
    }
    // installing (or upgrading) from a downloaded copy
    stop_running_copies();
    let _ = std::fs::create_dir_all(install_dir());
    let staged = target.with_extension(format!("{}.install", std::process::id()));
    let old = target.with_extension("exe.old");
    let installed = (|| -> std::io::Result<()> {
        std::fs::copy(&me, &staged)?;
        if std::fs::rename(&staged, &target).is_ok() {
            return Ok(());
        }
        // Windows can rename an executable that it cannot replace in place.
        std::fs::rename(&target, &old)?;
        if let Err(err) = std::fs::rename(&staged, &target) {
            let _ = std::fs::rename(&old, &target);
            return Err(err);
        }
        Ok(())
    })();
    if installed.is_err() {
        let _ = std::fs::remove_file(&staged);
        return false; // couldn't install; just run from where we are
    }
    let _ = create_shortcut(&target);
    write_uninstall_entry(&target);
    // keep "Start with Windows" pointing at the installed copy
    let (s, _) = crate::config::load();
    if s.start_with_windows {
        crate::platform::set_autostart_path(&target, true);
    }
    let _ = std::process::Command::new(&target).arg("--installed").spawn();
    true
}

/// `HolidayLights.exe --uninstall` (what Settings > Apps runs).
pub fn uninstall() {
    unsafe {
        let ok = MessageBoxW(
            None,
            w!("Remove Holiday Lights from this computer?\n\nThe lights will turn off and your settings will be removed."),
            w!("Uninstall Holiday Lights"),
            MB_YESNO | MB_ICONQUESTION,
        );
        if ok != IDYES {
            return;
        }
    }
    stop_running_copies();
    platform::set_autostart(false);
    let _ = std::fs::remove_file(shortcut_path());
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, UNINSTALL_KEY);
    }
    let _ = std::fs::remove_dir_all(crate::config::config_dir());
    let _ = std::fs::remove_dir_all(env_path("LOCALAPPDATA").join("HolidayLights"));
    unsafe {
        let _ = MessageBoxW(None, w!("Holiday Lights has been removed. Thanks for the cozy times!"), w!("Holiday Lights"), MB_OK | MB_ICONINFORMATION);
    }
    // we can't delete our own exe while running: hand it to a short-lived cmd
    let dir = install_dir();
    let me = platform::exe_path();
    if me.starts_with(&dir) {
        use std::os::windows::process::CommandExt;
        let script = format!("ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{}\"", dir.display());
        // raw_arg: cmd.exe has its own quoting rules that std's argument escaping breaks
        let _ = std::process::Command::new("cmd")
            .raw_arg(format!("/c {script}"))
            .current_dir(std::env::temp_dir())
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn();
    }
}
