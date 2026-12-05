//! Small Win32 helpers shared by the overlay and settings processes.

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, PostMessageW, SendMessageTimeoutW, SetForegroundWindow, ShowWindow, SMTO_ABORTIFHUNG,
    SW_RESTORE, WM_APP, WM_COPYDATA,
};

pub const MSG_CLASS: PCWSTR = w!("HolidayLights.Controller");
pub const SETTINGS_TITLE: &str = "Holiday Lights";
pub const WM_APP_SHOW_SETTINGS: u32 = WM_APP + 2;

pub const COPY_SETTINGS: usize = 1;
pub const COPY_QUIT: usize = 2;
/// Empty the yard (from the settings window).
pub const COPY_CLEAR_YARD: usize = 3;
/// A dev build's admin command for the yard, as text (see `yard::Shared::admin`).
pub const COPY_ADMIN: usize = 4;
/// take one find (by its `advent` key) out of the yard
pub const COPY_YARD_REMOVE: usize = 5;
/// the settings window swapped in a newer exe: restart into it and reopen settings
pub const COPY_UPDATED: usize = 6;

pub fn controller_hwnd() -> Option<HWND> {
    unsafe { FindWindowW(MSG_CLASS, PCWSTR::null()).ok().filter(|h| !h.is_invalid()) }
}

pub fn send_copydata(kind: usize, bytes: &[u8]) -> bool {
    let Some(h) = controller_hwnd() else { return false };
    let cds = COPYDATASTRUCT {
        dwData: kind,
        cbData: bytes.len() as u32,
        lpData: bytes.as_ptr() as *mut _,
    };
    unsafe {
        let mut res = 0usize;
        SendMessageTimeoutW(
            h,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&cds as *const _ as isize),
            SMTO_ABORTIFHUNG,
            500,
            Some(&mut res),
        )
        .0 != 0
    }
}

pub fn ask_controller_to_show_settings() -> bool {
    match controller_hwnd() {
        Some(h) => unsafe { PostMessageW(h, WM_APP_SHOW_SETTINGS, WPARAM(0), LPARAM(0)).is_ok() },
        None => false,
    }
}

/// Bring an already-open settings window to the front. Returns true if found.
pub fn focus_settings_window() -> bool {
    unsafe {
        let title = HSTRING::from(SETTINGS_TITLE);
        match FindWindowW(PCWSTR::null(), &title) {
            Ok(h) if !h.is_invalid() => {
                if IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_RESTORE);
                }
                let _ = SetForegroundWindow(h);
                true
            }
            _ => false,
        }
    }
}

/// Whether the settings window is open (without touching it).
pub fn settings_window_open() -> bool {
    unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(SETTINGS_TITLE)).map_or(false, |h| !h.is_invalid()) }
}

static EXE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Our exe path, captured at startup. (After the updater renames the running
/// file to *.old, `current_exe()` would point at the old copy instead.)
pub fn exe_path() -> std::path::PathBuf {
    EXE.get_or_init(|| std::env::current_exe().unwrap_or_default()).clone()
}

pub fn spawn_self(args: &[&str]) {
    let _ = std::process::Command::new(exe_path()).args(args).spawn();
}

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("HolidayLights");

pub fn set_autostart(on: bool) {
    set_autostart_path(&exe_path(), on);
}

pub fn set_autostart_path(exe: &std::path::Path, on: bool) {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_SET_VALUE, &mut key).is_err() {
            return;
        }
        if on {
            {
                let cmd = format!("\"{}\"", exe.display());
                let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                let _ = RegSetValueExW(key, RUN_VALUE, 0, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(key, RUN_VALUE);
        }
        let _ = RegCloseKey(key);
    }
}
