//! Small Win32 helpers shared by the overlay and settings processes.

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, BOOL, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, POINT, WIN32_ERROR, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::{CreateMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetAncestor, GetPropW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, PostMessageW,
    RemovePropW, SendMessageTimeoutW, SetForegroundWindow, SetPropW, ShowWindow, WindowFromPoint,
    GA_ROOT, SMTO_ABORTIFHUNG, SW_RESTORE, WM_APP, WM_CLOSE, WM_COPYDATA,
};

pub const MSG_CLASS: PCWSTR = w!("HolidayLights.Controller");
pub const SETTINGS_TITLE: &str = "Holiday Lights";
pub const WM_APP_SHOW_SETTINGS: u32 = WM_APP + 2;

pub const COPY_BOX_DRAG: usize = 11;
pub const COPY_BOX_MOVE: usize = 12;
pub const COPY_SETTINGS_EDITS: usize = 10;
pub const COPY_QUIT: usize = 2;
/// Empty the yard (from the settings window).
pub const COPY_CLEAR_YARD: usize = 3;
/// A dev build's admin command for the yard, as text (see `yard::Shared::admin`).
pub const COPY_ADMIN: usize = 4;
/// the settings window swapped in a newer exe: restart into it and reopen settings
pub const COPY_UPDATED: usize = 6;
/// Update the visible drop target from Settings, in physical client pixels.
pub const COPY_YARD_TRASH: usize = 9;
/// Where the gym is on the Yard page (as `YardTrash`), for dropping someone in it.
pub const COPY_GYM: usize = 13;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct YardTrash {
    pub window: isize,
    pub process: u32,
    pub rect: [i32; 4],
    // Unclipped grid in physical client pixels, even when scrolled.
    pub grid: BoxGrid,
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BoxGrid {
    pub origin: [i32; 2],
    pub width: u32,
    pub cols: u32,
}

impl BoxGrid {
    pub fn slot(self, x: i32, y: i32) -> usize {
        let cols = self.cols.max(1) as usize;
        let cell = |v: i32, start| v.saturating_sub(start).max(0) as usize * cols / self.width.max(1) as usize;
        cell(y, self.origin[1]) * cols + cell(x, self.origin[0]).min(cols - 1)
    }
}

#[test]
fn box_slot_keeps_scrolled_rows_and_clamps_padding() {
    let grid = BoxGrid { origin: [400, -60], width: 450, cols: 4 };
    assert_eq!(grid.slot(398, 10), 0);
    assert_eq!(grid.slot(515, 10), 1);
    assert_eq!(grid.slot(860, 10), 3);
    assert_eq!(grid.slot(420, 60), 4);
}

impl YardTrash {
    /// Of the gym: the machine at `point` (they're in a row, sharing the room equally).
    pub fn machine(self, point: POINT) -> crate::gym::Workout {
        crate::gym::Workout::from_u8((self.slot(point) % self.grid.cols.max(1) as usize) as u8)
    }

    /// The middle of it on the screen, or of `machine`'s share of it, if its window's still up.
    pub fn center(self, machine: crate::gym::Workout) -> Option<POINT> {
        let hwnd = HWND(self.window as *mut _);
        let [l, t, r, b] = self.rect;
        let mut p = POINT { x: (self.grid.origin[0] + (self.grid.width as f32 * (machine as u8 as f32 + 0.5) / self.grid.cols.max(1) as f32) as i32).clamp(l, r), y: (t + b) / 2 };
        unsafe { (IsWindow(hwnd).as_bool() && !IsIconic(hwnd).as_bool() && ClientToScreen(hwnd, &mut p).as_bool()).then_some(p) }
    }

    pub fn slot(self, mut point: POINT) -> usize {
        if unsafe { ScreenToClient(HWND(self.window as *mut _), &mut point).as_bool() } {
            self.grid.slot(point.x, point.y)
        } else {
            usize::MAX
        }
    }

    pub fn accepts(self, point: POINT) -> bool {
        let hwnd = HWND(self.window as *mut _);
        self.contains_screen_point(point)
            && unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) == hwnd }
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

/// Low 16 bits hold the insertion slot plus one (zero when outside). Upper bits count poofs.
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

const GYM_FEEDBACK: PCWSTR = w!("HolidayLights.GymFeedback");

/// What dropping what's held over the gym would do (`yard::GymAnswer`; 0: nothing's held
/// there), and in the next byte, the machine it's over.
pub fn gym_feedback(controller: HWND) -> usize {
    unsafe { GetPropW(controller, GYM_FEEDBACK).0 as usize }
}

pub fn set_gym_feedback(controller: HWND, answer: usize) {
    unsafe {
        if answer == 0 {
            let _ = RemovePropW(controller, GYM_FEEDBACK);
        } else {
            let _ = SetPropW(controller, GYM_FEEDBACK, HANDLE(answer as *mut _));
        }
    }
}

const SAVE_TROUBLE: PCWSTR = w!("HolidayLights.SaveTrouble");

/// The overlay has been unable to save the yard for a while (Settings shows a warning).
pub fn set_save_trouble(controller: HWND, trouble: bool) {
    unsafe {
        if trouble {
            let _ = SetPropW(controller, SAVE_TROUBLE, HANDLE(1 as *mut _));
        } else {
            let _ = RemovePropW(controller, SAVE_TROUBLE);
        }
    }
}

pub fn save_trouble(controller: HWND) -> bool {
    unsafe { !GetPropW(controller, SAVE_TROUBLE).0.is_null() }
}

const ACTIVE_EFFECTS: PCWSTR = w!("HolidayLights.ActiveEffects");
const SETTINGS_WINDOW: PCWSTR = w!("HolidayLights.SettingsWindow");

/// The named object stays alive until the owning process drops its handle.
pub struct SingleInstance(HANDLE);

impl SingleInstance {
    pub fn acquire(name: PCWSTR) -> Option<Self> {
        unsafe {
            SetLastError(WIN32_ERROR(0));
            let mutex = CreateMutexW(None, false, name).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(mutex);
                return None;
            }
            Some(Self(mutex))
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe { let _ = CloseHandle(self.0); }
    }
}

#[test]
fn named_instance_is_exclusive_until_its_handle_is_dropped() {
    let name = windows::core::HSTRING::from(format!("Local\\HolidayLights.Test.{}", std::process::id()));
    let name = PCWSTR(name.as_ptr());
    let instance = SingleInstance::acquire(name).unwrap();
    assert!(SingleInstance::acquire(name).is_none());
    drop(instance);
    assert!(SingleInstance::acquire(name).is_some());
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct EffectState {
    pub on: bool,
    revision: u8,
}

pub fn set_active_effects(controller: HWND, enabled: [bool; 3]) {
    let previous = active_effects(controller).unwrap_or_default();
    let mut flags = 1 << 24; // a nonzero marker, including when all effects are off
    for (index, (enabled, previous)) in enabled.into_iter().zip(previous).enumerate() {
        let revision = previous.revision.wrapping_add(u8::from(enabled != previous.on)) & 0x7f;
        let state = (usize::from(revision) << 1) | usize::from(enabled);
        flags |= state << (index * 8);
    }
    unsafe { let _ = SetPropW(controller, ACTIVE_EFFECTS, HANDLE(flags as *mut _)); }
}

pub fn active_effects(controller: HWND) -> Option<[EffectState; 3]> {
    let flags = unsafe { GetPropW(controller, ACTIVE_EFFECTS) }.0 as usize;
    (flags & (1 << 24) != 0).then(|| {
        std::array::from_fn(|index| {
            let state = (flags >> (index * 8)) as u8;
            EffectState { on: state & 1 != 0, revision: state >> 1 }
        })
    })
}

pub fn mark_settings_window(hwnd: HWND) {
    unsafe { let _ = SetPropW(hwnd, SETTINGS_WINDOW, HANDLE(1usize as *mut _)); }
}

pub fn close_settings_window() -> bool {
    settings_hwnd().is_some_and(|hwnd| unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() })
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
    unsafe extern "system" fn find(hwnd: HWND, result: LPARAM) -> BOOL {
        if GetPropW(hwnd, SETTINGS_WINDOW).is_invalid() && !legacy_settings_window(hwnd) {
            return BOOL(1);
        }
        *(result.0 as *mut Option<HWND>) = Some(hwnd);
        BOOL(0)
    }
    let mut hwnd: Option<HWND> = None;
    unsafe { let _ = EnumWindows(Some(find), LPARAM(&mut hwnd as *mut _ as isize)); }
    hwnd
}

/// Older versions did not mark their Settings window. Identify it by executable
/// as well as title so an upgrade can close it without touching Explorer.
unsafe fn legacy_settings_window(hwnd: HWND) -> bool {
    let mut title = [0u16; 32];
    let len = GetWindowTextW(hwnd, &mut title) as usize;
    if !title[..len].iter().copied().eq(SETTINGS_TITLE.encode_utf16()) {
        return false;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let queried = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len).is_ok();
    let _ = CloseHandle(process);
    if !queried {
        return false;
    }
    let path = String::from_utf16_lossy(&path[..len as usize]);
    [exe_path(), crate::install::installed_exe()].into_iter().any(|exe| {
        path.eq_ignore_ascii_case(&exe.to_string_lossy())
            || path.eq_ignore_ascii_case(&exe.with_extension("exe.old").to_string_lossy())
    })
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
