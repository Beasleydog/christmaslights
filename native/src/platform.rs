//! Small Win32 helpers shared by the overlay and settings processes.

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetAncestor, GetCursorPos, GetPropW, GetWindowThreadProcessId, IsIconic, PostMessageW,
    RemovePropW, SendMessageTimeoutW, SetForegroundWindow, SetPropW, ShowWindow, WindowFromPoint,
    GA_ROOT, SMTO_ABORTIFHUNG, SW_RESTORE, WM_APP, WM_COPYDATA,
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
/// the settings window swapped in a newer exe: restart into it and reopen settings
pub const COPY_UPDATED: usize = 6;
/// Update the visible drop target from Settings, in physical client pixels.
pub const COPY_YARD_TRASH: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct YardTrash {
    pub window: isize,
    pub process: u32,
    pub rect: [i32; 4],
}

impl YardTrash {
    pub fn accepts(self, point: POINT) -> bool {
        let hwnd = HWND(self.window as *mut _);
        self.contains_screen_point(point)
            && unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) == hwnd }
    }

    /// Guard against a stale feedback bit if the pointer or the clipped rect has moved.
    pub fn contains_cursor(self) -> bool {
        let mut point = POINT::default();
        (unsafe { GetCursorPos(&mut point).is_ok() }) && self.contains_screen_point(point)
    }

    pub fn contains_screen_point(self, mut point: POINT) -> bool {
        let hwnd = HWND(self.window as *mut _);
        if hwnd.is_invalid() {
            return false;
        }
        let mut process = 0;
        unsafe {
            if GetWindowThreadProcessId(hwnd, Some(&mut process)) == 0 || process != self.process
                || !ScreenToClient(hwnd, &mut point).as_bool()
            {
                return false;
            }
        }
        let [l, t, r, b] = self.rect;
        point.x >= l && point.x < r && point.y >= t && point.y < b
    }
}

const YARD_TRASH_FEEDBACK: PCWSTR = w!("HolidayLights.YardTrashFeedback");

/// Low bit: the current drag is over an eligible Trash target. Other bits: poof sequence.
pub fn yard_trash_feedback(controller: HWND) -> usize {
    unsafe { GetPropW(controller, YARD_TRASH_FEEDBACK).0 as usize }
}

pub fn set_yard_trash_feedback(controller: HWND, feedback: usize) {
    unsafe {
        if feedback == 0 {
            let _ = RemovePropW(controller, YARD_TRASH_FEEDBACK);
        } else {
            let _ = SetPropW(controller, YARD_TRASH_FEEDBACK, HANDLE(feedback as *mut _));
        }
    }
}

pub fn controller_hwnd() -> Option<HWND> {
    unsafe { FindWindowW(MSG_CLASS, PCWSTR::null()).ok().filter(|h| !h.is_invalid()) }
}

pub fn send_copydata(kind: usize, bytes: &[u8]) -> bool {
    let Some(h) = controller_hwnd() else { return false };
    send_copydata_to(h, kind, bytes, 500)
}

pub fn send_copydata_to(h: HWND, kind: usize, bytes: &[u8], timeout_ms: u32) -> bool {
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
            timeout_ms,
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

pub fn settings_hwnd() -> Option<HWND> {
    unsafe {
        FindWindowW(PCWSTR::null(), &HSTRING::from(SETTINGS_TITLE)).ok().filter(|h| !h.is_invalid())
    }
}

/// Bring an already-open settings window to the front. Returns true if found.
pub fn focus_settings_window() -> bool {
    let Some(hwnd) = settings_hwnd() else { return false };
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
        true
    }
}

/// Whether the settings window is open (without touching it).
pub fn settings_window_open() -> bool {
    settings_hwnd().is_some()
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
