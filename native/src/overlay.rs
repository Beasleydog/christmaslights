//! The always-running lights process: transparent click-through strip windows
//! along the screen edges, a tray icon, and a tiny frame scheduler that sleeps
//! completely whenever nothing on screen is changing.

use crate::anim::{self, Quirks};
use crate::config::{self, Placement, Settings};
use crate::gfx::{self, Gpu, GpuSprites, Surface};
use crate::physics::{CursorSweep, Sim};
use crate::platform::{self, *};
use crate::snow::{self, SnowLayer};
use crate::sprites;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::core::{w, Result, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

mod backdrop;
pub(crate) const OVERLAY_CLASS: PCWSTR = w!("HolidayLights.Strip");
const WM_TRAY: u32 = WM_APP + 1;

enum Ev {
    Tray(u32),
    Copy(usize, Vec<u8>),
    Display,
    ShowSettings,
    TaskbarCreated,
    Quit,
    UpdateReady,
    YardPress(HWND, POINT),
    YardDrop(HWND, POINT),
}

thread_local! {
    static EVENTS: RefCell<VecDeque<Ev>> = RefCell::new(VecDeque::new());
}
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static AUTO_UPDATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn push(ev: Ev) {
    EVENTS.with(|q| q.borrow_mut().push_back(ev));
}

unsafe extern "system" fn controller_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            push(Ev::Tray((lp.0 as u32) & 0xFFFF));
            LRESULT(0)
        }
        WM_COPYDATA => {
            let cds = &*(lp.0 as *const COPYDATASTRUCT);
            let bytes = if cds.cbData > 0 && !cds.lpData.is_null() {
                std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize).to_vec()
            } else {
                Vec::new()
            };
            push(Ev::Copy(cds.dwData, bytes));
            LRESULT(1)
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            push(Ev::Display);
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if wp.0 as u32 == SPI_SETWORKAREA.0 {
                push(Ev::Display);
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        m if m == crate::updater::WM_APP_UPDATE_READY => {
            push(Ev::UpdateReady);
            LRESULT(0)
        }
        m if m == WM_APP_SHOW_SETTINGS => {
            push(Ev::ShowSettings);
            LRESULT(0)
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            push(Ev::TaskbarCreated);
            LRESULT(0)
        }
        // asked to close from outside (taskkill without /F, a task manager): quit the
        // whole app the normal way, yard saved, instead of losing just this window
        WM_CLOSE => {
            push(Ev::Quit);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn strip_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Snow windows answer the mouse only over something clickable in the yard (a present,
    // a snowman, an animal); everywhere else, and on the light strips, clicks fall through.
    let over = || {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        crate::yard::hit_test(hwnd.0 as isize, pt.x, pt.y)
    };
    let mouse_point = || {
        let mut point = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 };
        ClientToScreen(hwnd, &mut point).as_bool().then_some(point)
    };
    match msg {
        WM_NCHITTEST => {
            let (x, y) = ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32);
            if crate::yard::hit_test(hwnd.0 as isize, x, y) {
                LRESULT(HTCLIENT as isize)
            } else {
                LRESULT(HTTRANSPARENT as isize)
            }
        }
        WM_SETCURSOR if over() => {
            if let Ok(c) = LoadCursorW(None, IDC_HAND) {
                SetCursor(c);
            }
            LRESULT(1)
        }
        WM_LBUTTONDOWN => {
            if let Some(point) = mouse_point().filter(|point| crate::yard::hit_test(hwnd.0 as isize, point.x, point.y)) {
                // keep the mouse until the button comes up, so things can be dragged
                crate::yard::HELD.store(true, Ordering::Relaxed);
                windows::Win32::UI::Input::KeyboardAndMouse::SetCapture(hwnd);
                push(Ev::YardPress(hwnd, point));
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let held = crate::yard::HELD.swap(false, Ordering::Relaxed);
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
            if let Some(point) = mouse_point().filter(|_| held) {
                push(Ev::YardDrop(hwnd, point));
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            crate::yard::HELD.store(false, Ordering::Relaxed);
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // a light strip or snow window told to close: the whole app quits, as above
        WM_CLOSE => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Side {
    Top,
    Left,
    Right,
}

impl Side {
    fn to_win(self, w: f32, u: f32, v: f32) -> (f32, f32) {
        match self {
            Side::Top => (u, v),
            Side::Left => (v, u),
            Side::Right => (w - v, u),
        }
    }
    fn dir_win(self, du: f32, dv: f32) -> (f32, f32) {
        match self {
            Side::Top => (du, dv),
            Side::Left => (dv, du),
            Side::Right => (-dv, du),
        }
    }
    fn to_run(self, w: f32, x: f32, y: f32) -> (f32, f32) {
        match self {
            Side::Top => (x, y),
            Side::Left => (y, x),
            Side::Right => (y, w - x),
        }
    }
}

struct Bulb {
    idx: u32,
    q: Quirks,
}

struct Strip {
    hwnd: HWND,
    surface: Option<Surface>,
    side: Side,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    dpi: u32,
    len: f32,
    bulbs: Vec<Bulb>,
    sim: Option<Sim>,
    wire: Vec<ID2D1PathGeometry>,
    wire_stale: bool,
    wire_w: f32,
    /// the wire drawn once into a bitmap (with the colour it was drawn in), reused until it moves
    wire_cache: Option<(ID2D1Bitmap1, [f32; 3])>,
}

impl Drop for Strip {
    fn drop(&mut self) {
        crate::physics::forget_wire(self.hwnd.0 as isize);
        self.surface = None;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Planned geometry for one strip (computed before touching any windows).
struct Plan {
    side: Side,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    dpi: u32,
}

#[derive(Clone, Copy)]
struct MonitorInfo {
    work: RECT,
    full: RECT,
    dpi: u32,
    primary: bool,
}

fn monitors() -> Vec<MonitorInfo> {
    unsafe extern "system" fn cb(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let v = &mut *(data.0 as *mut Vec<MonitorInfo>);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(h, &mut mi).as_bool() {
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            v.push(MonitorInfo { work: mi.rcWork, full: mi.rcMonitor, dpi: dx.max(48), primary: (mi.dwFlags & MONITORINFOF_PRIMARY) != 0 });
        }
        true.into()
    }
    let mut v: Vec<MonitorInfo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(HDC::default(), None, Some(cb), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

/// Radius of the "get out of the way" circle, in physical pixels.
/// True when another app's window has focus and covers its whole monitor
/// (borderless games, fullscreen video). Ignores our own windows and the desktop.
fn foreground_is_fullscreen() -> bool {
    // QUNS_BUSY can be triggered by our own monitor-sized overlay. Check the
    // foreground window directly for borderless games and browser video.
    matches!(unsafe { SHQueryUserNotificationState() },
        Ok(QUNS_RUNNING_D3D_FULL_SCREEN) | Ok(QUNS_PRESENTATION_MODE))
        || fullscreen_monitor().is_some()
}

/// The monitor a fullscreen window (a video, a game, a slideshow) is covering, if the
/// window in front is one.
pub(crate) fn fullscreen_monitor() -> Option<HMONITOR> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return None;
        }
        // maximized isn't fullscreen (with an auto-hide taskbar it covers the monitor
        // too), but a maximized browser that goes fullscreen still says it's maximized:
        // what tells them apart is that fullscreen drops the title bar and frame
        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        if style & WS_CAPTION.0 == WS_CAPTION.0 {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, &mut cls) as usize;
        let cls = String::from_utf16_lossy(&cls[..n]);
        if matches!(cls.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return None;
        }
        let mut r = RECT::default();
        if GetWindowRect(fg, &mut r).is_err() {
            return None;
        }
        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return None;
        }
        let m = mi.rcMonitor;
        (r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom).then_some(mon)
    }
}

/// `a` then `b` (Direct2D row-vector convention).
fn mat_mul(a: &Matrix3x2, b: &Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

fn fade_radius(dpi: u32) -> f32 {
    120.0 * dpi as f32 / 96.0
}

/// Normalised catenary swag: 0 at the hang points, 1 at the lowest point.
fn swag(t: f32) -> f32 {
    let a = 1.25f32;
    (a.cosh() - (a * (2.0 * t - 1.0)).cosh()) / (a.cosh() - 1.0)
}

struct SpriteEntry {
    gpu: GpuSprites,
    reach: f32,
    /// glass centre along +y and its mean radius, for placing sparkles
    glass_c: f32,
    glass_rx: f32,
    glass_ry: f32,
}

pub struct App {
    hinst: HINSTANCE,
    controller: HWND,
    settings: Settings,
    save_settings_at: Option<Instant>,
    gpu: Option<Gpu>,
    gpu_lost: bool,
    strips: Vec<Strip>,
    sprites: HashMap<u32, SpriteEntry>,
    sprite_key: (config::BulbStyle, u32, config::WireColor),
    hidden_for_fullscreen: bool,
    backdrop: backdrop::Layer,
    dirty: bool,
    /// the yard's bulb marks (outlined, put in place of) as last drawn
    bulbs_drawn: u32,
    pending_rebuild: Option<Instant>,
    start: Instant,
    tray_icon: HICON,
    tray_added: bool,
    restart: bool,
    /// after the restart, open settings again (the update was started from there)
    reopen_settings: bool,
    hole_drawn: bool,
    /// bulb colour + level as last drawn, per strip; frames that would look the same are skipped
    last_state: Vec<Vec<([f32; 3], f32)>>,
    /// reusable sprite lists for batched drawing (halos, bodies, cores, tops)
    lists: Vec<gfx::SpriteList>,
    /// whether the last drawn frame had any sparkles (so they get cleared when they end)
    glints_drawn: bool,
    snow: SnowLayer,
    yard_trash: Option<YardTrash>,
    yard_trash_feedback: usize,
    gym: Option<YardTrash>,
    gym_feedback: usize,
    /// the "yard isn't being saved" notification is showing
    save_warned: bool,
}

impl App {
    fn time(&self) -> f32 {
        (self.start.elapsed().as_secs_f64() % 86_400.0) as f32
    }

    fn sprite_for(&mut self, dpi: u32) -> Option<&SpriteEntry> {
        let key = (self.settings.bulb_style, (self.settings.bulb_size * 1000.0) as u32, self.settings.wire_color);
        if key != self.sprite_key {
            self.sprites.clear();
            self.sprite_key = key;
        }
        if !self.sprites.contains_key(&dpi) {
            let u = self.settings.bulb_size * dpi as f32 / 96.0;
            let set = sprites::build(self.settings.bulb_style, u, self.settings.wire_color.rgb());
            let gpu = self.gpu.as_ref()?.upload_set(&set).ok()?;
            self.sprites.insert(dpi, SpriteEntry { gpu, reach: set.reach, glass_c: set.glass_c, glass_rx: set.glass_rx, glass_ry: set.glass_ry });
        }
        self.sprites.get(&dpi)
    }

    fn plan(&mut self) -> Vec<Plan> {
        let mut out = Vec::new();
        let mons = monitors();
        let all = self.settings.all_monitors;
        for m in mons.iter().filter(|m| all || m.primary) {
            let scale = m.dpi as f32 / 96.0;
            let reach = match self.sprite_for(m.dpi) {
                Some(s) => s.reach,
                None => continue,
            };
            let sag = if self.settings.placement == Placement::Top { self.settings.sag } else { self.settings.sag * 0.6 };
            let thick = (5.0 * scale + sag * scale + reach + 6.0 * scale).ceil() as i32;
            let wr = m.work;
            let (ww, wh) = (wr.right - wr.left, wr.bottom - wr.top);
            let top = matches!(self.settings.placement, Placement::Top | Placement::Frame);
            let sides = matches!(self.settings.placement, Placement::Sides | Placement::Frame);
            let top_thick = if top { (5.0 * scale + self.settings.sag * scale + reach + 6.0 * scale).ceil() as i32 } else { 0 };
            if top {
                out.push(Plan { side: Side::Top, x: wr.left, y: wr.top, w: ww as u32, h: top_thick.min(wh) as u32, dpi: m.dpi });
            }
            if sides {
                let off = if top { (top_thick as f32 * 0.55) as i32 } else { 0 };
                let h = (wh - off).max(1) as u32;
                let t = thick.min(ww / 2);
                out.push(Plan { side: Side::Left, x: wr.left, y: wr.top + off, w: t as u32, h, dpi: m.dpi });
                out.push(Plan { side: Side::Right, x: wr.right - t, y: wr.top + off, w: t as u32, h, dpi: m.dpi });
            }
        }
        out
    }

    fn create_strip_window(&self, p: &Plan) -> Result<HWND> {
        unsafe {
            let ex = WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(
                ex,
                OVERLAY_CLASS,
                w!("Holiday Lights Strip"),
                WS_POPUP,
                p.x,
                p.y,
                p.w as i32,
                p.h as i32,
                None,
                None,
                self.hinst,
                None,
            )?;
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            Ok(hwnd)
        }
    }

    /// Recompute layout. Reuses existing windows when the strip count matches so
    /// slider drags update live without flicker.
    fn rebuild_snow(&mut self) {
        let s = &self.settings;
        let Some(gpu) = self.gpu.as_ref() else {
            self.snow.clear();
            return;
        };
        if !s.snow.enabled && !s.yard.enabled {
            self.snow.clear();
            return;
        }
        let mons: Vec<snow::Monitor> = monitors()
            .iter()
            .filter(|m| s.all_monitors || m.primary)
            .map(|m| snow::Monitor { rect: m.full, dpi: m.dpi })
            .collect();
        let cfg = self.settings.snow_layer();
        if !self.snow.rebuild(gpu, &cfg, &mons, self.hinst, OVERLAY_CLASS, !self.hidden_for_fullscreen) {
            self.gpu_lost = true;
        }
        // lights stay in front of the snow
        for st in &self.strips {
            unsafe {
                let _ = SetWindowPos(st.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    fn rebuild(&mut self) {
        self.backdrop = backdrop::Layer::default();
        self.pending_rebuild = None;
        self.dirty = true;
        self.rebuild_snow();
        if !self.settings.enabled || self.gpu.is_none() {
            self.strips.clear();
            return;
        }
        let plans = self.plan();
        if plans.len() != self.strips.len() {
            self.strips.clear();
        }
        let reuse = !self.strips.is_empty();
        let mut new_strips: Vec<Strip> = Vec::new();
        let old: Vec<Strip> = std::mem::take(&mut self.strips);
        let mut old_iter = old.into_iter();
        for p in &plans {
            let mut strip = if reuse {
                let mut s = old_iter.next().unwrap();
                unsafe {
                    let _ = SetWindowPos(
                        s.hwnd,
                        HWND_TOPMOST,
                        p.x,
                        p.y,
                        p.w as i32,
                        p.h as i32,
                        SWP_NOACTIVATE,
                    );
                }
                if s.w != p.w || s.h != p.h {
                    // size changed: release the old swap chain + composition target
                    unsafe { self.gpu.as_ref().unwrap().dc.SetTarget(None) };
                    s.surface = None;
                    unsafe {
                        let _ = self.gpu.as_ref().unwrap().dcomp.Commit();
                    }
                }
                s.w = p.w;
                s.h = p.h;
                s.x = p.x;
                s.y = p.y;
                s.dpi = p.dpi;
                s
            } else {
                let hwnd = match self.create_strip_window(p) {
                    Ok(h) => h,
                    Err(_) => continue,
                };
                Strip { hwnd, surface: None, side: p.side, x: p.x, y: p.y, w: p.w, h: p.h, dpi: p.dpi, len: 0.0, bulbs: vec![], sim: None, wire: vec![], wire_stale: true, wire_w: 1.0, wire_cache: None }
            };
            if strip.surface.is_none() {
                let gpu = self.gpu.as_ref().unwrap();
                match gpu.create_surface(strip.hwnd, p.w, p.h) {
                    Ok(s) => strip.surface = Some(s),
                    Err(_) => {
                        self.gpu_lost = true;
                        continue;
                    }
                }
            }
            self.layout_strip(&mut strip, p.side);
            if !self.hidden_for_fullscreen {
                unsafe {
                    let _ = ShowWindow(strip.hwnd, SW_SHOWNOACTIVATE);
                }
            }
            new_strips.push(strip);
        }
        self.strips = new_strips;
    }

    fn layout_strip(&self, strip: &mut Strip, side: Side) {
        let s = &self.settings;
        let scale = strip.dpi as f32 / 96.0;
        let (w, h) = (strip.w as f32, strip.h as f32);
        let len = if side == Side::Top { w } else { h };
        let pin = 5.0 * scale;
        let sag = (if side == Side::Top { s.sag } else { s.sag * 0.6 }) * scale;
        let n_swags = ((len / (s.swag_width * scale)).round()).max(1.0);
        let sw = len / n_swags;
        let v_at = |u: f32| -> f32 {
            let t = (u.rem_euclid(sw)) / sw;
            pin + sag * swag(t)
        };
        strip.side = side;
        strip.len = len;
        strip.wire_w = 1.55 * scale;
        strip.wire_stale = true;

        let spacing = s.spacing * scale;
        let count = ((len / spacing).floor() as u32).max(1);
        let first = (len - (count as f32 - 1.0) * spacing) * 0.5;
        let side_seed = match side {
            Side::Top => 0u32,
            Side::Left => 10_000,
            Side::Right => 20_000,
        };
        let mut rest = Vec::new();
        strip.bulbs = (0..count)
            .map(|i| {
                let u = first + i as f32 * spacing;
                let dv = v_at(u + 0.5) - v_at(u - 0.5);
                let q = Quirks::new(side_seed + i);
                // mostly gravity, partly perpendicular to the wire, plus a quirk
                let nl = (1.0 + dv * dv).sqrt();
                let (pu, pv) = (-dv / nl, 1.0 / nl);
                let (mut du, mut dvv) = (pu * 0.45, 0.55 + pv * 0.45);
                let l = (du * du + dvv * dvv).sqrt();
                du /= l;
                dvv /= l;
                let (c, sn) = (q.tilt.cos(), q.tilt.sin());
                rest.push((u, du * c - dvv * sn, du * sn + dvv * c));
                Bulb { idx: i, q }
            })
            .collect();
        let size = s.bulb_size * scale;
        let contact = sprites::bulb_contact(s.bulb_style, size);
        strip.sim = Some(Sim::new(len, pin, sag, sw, scale, &rest, 15.0 * size, contact));
        let _ = (w, h);
    }

    fn rebuild_wire(&self, strip: &mut Strip) {
        let Some(sim) = strip.sim.as_ref() else { return };
        let scale = strip.dpi as f32 / 96.0;
        let w = strip.w as f32;
        let side = strip.side;
        let step = 2.0 * scale;
        let twist = 3.2 * scale;
        let amp = 0.9 * scale;
        let mut a = Vec::new();
        let mut b = Vec::new();
        let mut u = -4.0 * scale;
        while u <= strip.len + 4.0 * scale {
            let (pu, pv) = sim.wire_at(u);
            let (qu, qv) = sim.wire_at(u + 1.0);
            let (tu, tv) = (qu - pu, qv - pv);
            let tl = (tu * tu + tv * tv).sqrt().max(1e-3);
            let (nu, nv) = (-tv / tl, tu / tl);
            let o = amp * (u / twist).sin();
            a.push(side.to_win(w, pu + nu * o, pv + nv * o));
            b.push(side.to_win(w, pu - nu * o, pv - nv * o));
            u += step;
        }
        // the yard hangs things from the top string
        if side == Side::Top {
            let sample = 4.0 * scale;
            let n = (strip.len / sample).ceil() as usize + 1;
            let ys = (0..n).map(|i| sim.wire_at(i as f32 * sample).1).collect();
            crate::physics::publish_wire(strip.hwnd.0 as isize, strip.x as f32, strip.y as f32, sample, ys);
            let hinges = (0..sim.bulbs.len())
                .map(|i| {
                    let ((pu, pv), _) = sim.bulb_pose(i);
                    let (x, y) = side.to_win(w, pu, pv);
                    (strip.x as f32 + x, strip.y as f32 + y)
                })
                .collect();
            let len = self.sprites.get(&strip.dpi).map_or(14.0 * scale, |e| e.glass_c + e.glass_ry);
            crate::physics::publish_bulbs(strip.hwnd.0 as isize, hinges, len);
        }
        let gpu = self.gpu.as_ref().unwrap();
        strip.wire = [a, b].iter().filter_map(|pts| gpu.polyline(pts).ok()).collect();
        strip.wire_stale = false;
        strip.wire_cache = None;
    }

    /// Feed the cursor to every strip and advance physics. Returns true if anything moves.
    fn step_physics(&mut self, last_cursor: &mut Option<POINT>, dt: f32) -> bool {
        if !self.settings.physics {
            *last_cursor = None;
            return false;
        }
        let mut pt = POINT::default();
        let cursor = unsafe { GetCursorPos(&mut pt).is_ok() }.then_some(pt);
        let previous = std::mem::replace(last_cursor, cursor).unwrap_or(pt);
        let left = previous.x.min(pt.x);
        let top = previous.y.min(pt.y);
        let right = previous.x.max(pt.x);
        let bottom = previous.y.max(pt.y);
        let mut any = false;
        for st in &mut self.strips {
            let Some(sim) = st.sim.as_mut() else { continue };
            let margin = 40;
            // Keep a crossing even if both samples are outside the strip.
            let overlaps = right >= st.x - margin && left < st.x + st.w as i32 + margin
                && bottom >= st.y - margin && top < st.y + st.h as i32 + margin;
            let sweep = if cursor.is_some() && overlaps {
                let to_run = |p: POINT| st.side.to_run(st.w as f32, (p.x - st.x) as f32, (p.y - st.y) as f32);
                Some(CursorSweep::new(to_run(previous), to_run(pt)))
            } else {
                None
            };
            let poke_wire = left >= st.x - margin && right < st.x + st.w as i32 + margin
                && top >= st.y - margin && bottom < st.y + st.h as i32 + margin;
            let (moved, wire_moved) = sim.step(sweep, dt, poke_wire);
            st.wire_stale |= wire_moved;
            any |= moved;
        }
        any
    }

    fn physics_awake(&self) -> bool {
        self.strips.iter().any(|s| s.sim.as_ref().is_some_and(|m| m.is_awake()))
    }

    fn cursor_near(&self) -> bool {
        if !self.settings.physics && !self.settings.fade_near_cursor {
            return false;
        }
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt).is_err() } {
            return false;
        }
        self.strips.iter().any(|st| {
            let m = if self.settings.fade_near_cursor { (fade_radius(st.dpi) as i32) + 8 } else { 40 };
            pt.x >= st.x - m && pt.x < st.x + st.w as i32 + m && pt.y >= st.y - m && pt.y < st.y + st.h as i32 + m
        })
    }

    fn render(&mut self) {
        let _t = crate::timing::span("lights.render");
        if self.gpu.is_none() || self.strips.is_empty() || self.hidden_for_fullscreen {
            return;
        }
        let t = self.time();
        let s = self.settings.clone();
        let palette = s.palette.colors(&s.custom_colors);
        self.bulbs_drawn = crate::physics::bulb_gen();
        let (outlined, replaced) = crate::physics::bulb_marks();
        let wire = s.wire_color.rgb();
        let mut failed = false;
        // make sure sprites exist for all DPIs before borrowing immutably
        let dpis: Vec<u32> = self.strips.iter().map(|st| st.dpi).collect();
        for d in dpis {
            if self.sprite_for(d).is_none() {
                return;
            }
        }
        let mut strips = std::mem::take(&mut self.strips);
        for st in &mut strips {
            if st.wire_stale {
                self.rebuild_wire(st);
            }
        }
        let mut recached = false;
        // stroking long paths is CPU tessellation, so the wire is drawn once into a bitmap
        // and only redrawn when the string moves or changes colour
        {
            let gpu = self.gpu.as_ref().unwrap();
            for st in &mut strips {
                if st.wire_cache.as_ref().is_some_and(|(_, c)| *c == wire) {
                    continue;
                }
                st.wire_cache = None;
                let Ok(bmp) = gpu.target_bitmap(st.w, st.h) else {
                    failed = true;
                    continue;
                };
                unsafe {
                    let dc = &gpu.dc;
                    let brush = &gpu.brush;
                    dc.SetTarget(&bmp);
                    dc.BeginDraw();
                    dc.Clear(Some(&gfx::color(0.0, 0.0, 0.0, 0.0)));
                    dc.SetTransform(&gfx::identity());
                    dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
                    dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    // soft shadow, two strands, specular sheen
                    let sh = st.wire_w;
                    brush.SetColor(&gfx::color(0.0, 0.0, 0.0, 0.22));
                    for g in &st.wire {
                        dc.DrawGeometry(g, brush, sh * 2.2, &gpu.round);
                    }
                    for (k, g) in st.wire.iter().enumerate() {
                        let d = if k == 0 { 1.0 } else { 0.78 };
                        brush.SetColor(&gfx::color(wire[0] * d, wire[1] * d, wire[2] * d, 1.0));
                        dc.DrawGeometry(g, brush, sh, &gpu.round);
                    }
                    let hl = |c: f32| (c * 1.6 + 0.16).min(1.0);
                    brush.SetColor(&gfx::color(hl(wire[0]), hl(wire[1]), hl(wire[2]), 0.55));
                    if let Some(g) = st.wire.first() {
                        dc.DrawGeometry(g, brush, sh * 0.35, &gpu.round);
                    }
                    let ok = dc.EndDraw(None, None).is_ok();
                    dc.SetTarget(None);
                    if ok {
                        st.wire_cache = Some((bmp, wire));
                        recached = true;
                    } else {
                        failed = true;
                    }
                }
            }
        }
        self.strips = strips;

        // every bulb's colour and brightness this frame
        let states: Vec<Vec<([f32; 3], f32)>> = self
            .strips
            .iter()
            .map(|st| st.bulbs.iter().map(|b| (anim::color(&s, &palette, t, b.idx, &b.q), anim::level(&s, t, b.idx, &b.q))).collect())
            .collect();
        // Skip the frame when nothing would visibly change: no bulb moved more than a
        // couple of percent in colour or brightness since it was last drawn, nothing is
        // swinging, and the cursor isn't punching a hole.
        // sparkles alive this frame, per strip: (bulb, glint)
        let mut glints: Vec<Vec<(usize, anim::Glint)>> = Vec::with_capacity(self.strips.len());
        let mut tmp = Vec::new();
        for st in &self.strips {
            let mut v = Vec::new();
            if s.sparkles.enabled {
                for (bi, b) in st.bulbs.iter().enumerate() {
                    tmp.clear();
                    anim::glints(&s.sparkles, t, b.idx, &mut tmp);
                    v.extend(tmp.iter().map(|g| (bi, *g)));
                }
            }
            glints.push(v);
        }
        let any_glint = glints.iter().any(|v| !v.is_empty());
        let moving = self.physics_awake()
            || (s.fade_near_cursor && (self.hole_drawn || self.cursor_near()))
            || any_glint
            || self.glints_drawn;
        if !self.dirty && !recached && !moving && !failed && self.last_state.len() == states.len() {
            let same = states.iter().zip(&self.last_state).all(|(a, b)| {
                a.len() == b.len()
                    && a.iter().zip(b).all(|((c1, v1), (c2, v2))| {
                        (v1 - v2).abs() * s.brightness < 0.02
                            && (c1[0] - c2[0]).abs() < 0.02
                            && (c1[1] - c2[1]).abs() < 0.02
                            && (c1[2] - c2[2]).abs() < 0.02
                    })
            });
            if same {
                return;
            }
        }

        let mut lists = std::mem::take(&mut self.lists);
        lists.resize_with(5, Default::default);
        let gpu = self.gpu.as_ref().unwrap();
        let batched = gpu.can_batch();
        let dc = &gpu.dc;
        let brush = &gpu.brush;
        let mut cursor = POINT::default();
        let have_cursor = s.fade_near_cursor && unsafe { GetCursorPos(&mut cursor).is_ok() };
        let mut any_hole = false;
        unsafe {
            for (si, strip) in self.strips.iter().enumerate() {
                let Some(surf) = strip.surface.as_ref() else { continue };
                let sp = &self.sprites[&strip.dpi].gpu;
                dc.SetTarget(&surf.bitmap);
                dc.BeginDraw();
                dc.Clear(Some(&gfx::color(0.0, 0.0, 0.0, 0.0)));
                dc.SetTransform(&gfx::identity());
                // "get out of the way": everything near the cursor fades out in a soft circle
                let mut hole = false;
                if have_cursor {
                    let r = fade_radius(strip.dpi);
                    let (cx, cy) = ((cursor.x - strip.x) as f32, (cursor.y - strip.y) as f32);
                    let (w, h) = (strip.w as f32, strip.h as f32);
                    let dx = (cx.clamp(0.0, w) - cx).abs();
                    let dy = (cy.clamp(0.0, h) - cy).abs();
                    if dx * dx + dy * dy < r * r {
                        if let Some(mask) = gpu.hole_brush(cx, cy, r) {
                            let mut params = D2D1_LAYER_PARAMETERS1 {
                                contentBounds: windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F { left: -1e6, top: -1e6, right: 1e6, bottom: 1e6 },
                                geometricMask: std::mem::ManuallyDrop::new(None),
                                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                                maskTransform: gfx::identity(),
                                opacity: 1.0,
                                opacityBrush: std::mem::ManuallyDrop::new(Some(mask)),
                                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                            };
                            dc.PushLayer(&params, None);
                            std::mem::ManuallyDrop::drop(&mut params.opacityBrush);
                            hole = true;
                            any_hole = true;
                        }
                    }
                }
                dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
                dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

                // wire (pre-drawn)
                if let Some((bmp, _)) = strip.wire_cache.as_ref() {
                    dc.DrawBitmap(bmp, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
                }

                // per-bulb pose for this frame
                let sw_ = strip.w as f32;
                let mats: Vec<Matrix3x2> = (0..strip.bulbs.len())
                    .map(|i| {
                        let ((pu, pv), (du, dv)) = strip.sim.as_ref().unwrap().bulb_pose(i);
                        let (px, py) = strip.side.to_win(sw_, pu, pv);
                        let (dx, dy) = strip.side.dir_win(du, dv);
                        // something from the yard hangs in this one's place: draw nothing
                        let k = if replaced.contains(&(strip.hwnd.0 as isize, i)) { 0.0 } else { 1.0 };
                        Matrix3x2 { M11: dy * k, M12: -dx * k, M21: dx * k, M22: dy * k, M31: px, M32: py }
                    })
                    .collect();
                // the bulb the yard is about to put something in place of: a gold outline
                if let Some((_, i)) = outlined.filter(|o| o.0 == strip.hwnd.0 as isize && o.1 < mats.len()) {
                    let sp_ = &self.sprites[&strip.dpi];
                    let m = &mats[i];
                    let (k, c) = (1.32, sp_.glass_c);
                    let grow = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: 0.0, M32: c * (1.0 - k) };
                    dc.SetTransform(&mat_mul(&grow, m));
                    brush.SetColor(&gfx::color(1.0, 0.843, 0.37, 1.0));
                    dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                    dc.FillOpacityMask(&sp.body.bmp, brush, Some(&sp.body.rect), None);
                    dc.FillOpacityMask(&sp.top.bmp, brush, Some(&sp.top.rect), None);
                    dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    dc.SetTransform(&gfx::identity());
                }
                let state = &states[si];
                // world transform for each sparkle: scale + spin, placed in the bulb's frame
                let entry = &self.sprites[&strip.dpi];
                let ring = (entry.glass_rx + entry.glass_ry) * 0.5;
                let glint_xf: Vec<(Matrix3x2, windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F)> = glints[si]
                    .iter()
                    .map(|&(bi, g)| {
                        let (lx, ly) = if g.around {
                            (g.x * ring, entry.glass_c + g.y * ring)
                        } else {
                            (g.x * entry.glass_rx, entry.glass_c + g.y * entry.glass_ry)
                        };
                        let (sn, cs) = g.rot.sin_cos();
                        let l = Matrix3x2 { M11: g.scale * cs, M12: g.scale * sn, M21: -g.scale * sn, M22: g.scale * cs, M31: lx, M32: ly };
                        let c = state[bi].0;
                        let tn = s.sparkles.tint;
                        let mixc = |x: f32| (1.0 - tn) + tn * (x * 1.15 + 0.1).min(1.0);
                        (mat_mul(&l, &mats[bi]), gfx::color(mixc(c[0]), mixc(c[1]), mixc(c[2]), (g.a * 0.95).min(1.0)))
                    })
                    .collect();
                let lit = |x: f32| (x * 1.05 + 0.02).min(1.0);
                let off = |x: f32| x * 0.26 + 0.035;
                let core_of = |v: f32| (v * (0.70 + 0.30 * s.brightness.min(1.2))).min(1.0);

                if batched {
                    // four draw calls for the whole string: halos, glass, filaments, shading + sockets
                    for l in lists.iter_mut() {
                        l.clear();
                    }
                    let white = |a: f32| gfx::color(1.0, 1.0, 1.0, a);
                    for (m, &(c, v)) in mats.iter().zip(state) {
                        let mut k = v.powf(1.5) * s.brightness * 1.05;
                        // a sparkle can push past full: stack a second halo for the extra
                        while k > 0.01 {
                            lists[0].push(sp.glow.rect, gfx::color(c[0], c[1], c[2], k.min(1.0)), *m);
                            k -= 1.0;
                        }
                        let mix = |x: f32| (off(x) + (lit(x) - off(x)) * v).min(1.0);
                        lists[1].push(sp.body.rect, gfx::color(mix(c[0]), mix(c[1]), mix(c[2]), 0.94), *m);
                        let core = core_of(v);
                        if core > 0.01 {
                            lists[2].push(sp.core.rect, white(core), *m);
                        }
                        lists[3].push(sp.top.rect, white(1.0), *m);
                    }
                    for (m, col) in &glint_xf {
                        lists[4].push(sp.star.rect, *col, *m);
                    }
                    dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
                    failed |= gpu.draw_batch(&sp.glow.bmp, &lists[0]).is_err();
                    dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
                    failed |= gpu.draw_batch(&sp.body.bmp, &lists[1]).is_err();
                    failed |= gpu.draw_batch(&sp.core.bmp, &lists[2]).is_err();
                    failed |= gpu.draw_batch(&sp.top.bmp, &lists[3]).is_err();
                    if !lists[4].is_empty() {
                        dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
                        failed |= gpu.draw_batch(&sp.star.bmp, &lists[4]).is_err();
                        dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
                    }
                } else {
                    // halos (additive light)
                    dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                    dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
                    for (m, (c, v)) in mats.iter().zip(state) {
                        let mut k = v.powf(1.5) * s.brightness * 1.05;
                        if k < 0.01 {
                            continue;
                        }
                        dc.SetTransform(m);
                        while k > 0.01 {
                            brush.SetColor(&gfx::color(c[0], c[1], c[2], k.min(1.0)));
                            dc.FillOpacityMask(&sp.glow.bmp, brush, Some(&sp.glow.rect), None);
                            k -= 1.0;
                        }
                    }
                    dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
                    // glass, filament, shading + socket
                    for (m, &(c, v)) in mats.iter().zip(state) {
                        dc.SetTransform(m);
                        let mix = |x: f32| (off(x) + (lit(x) - off(x)) * v).min(1.0);
                        brush.SetColor(&gfx::color(mix(c[0]), mix(c[1]), mix(c[2]), 0.94));
                        dc.FillOpacityMask(&sp.body.bmp, brush, Some(&sp.body.rect), None);
                        let core = core_of(v);
                        if core > 0.01 {
                            dc.DrawBitmap(&sp.core.bmp, Some(&sp.core.rect), core, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
                        }
                        dc.DrawBitmap(&sp.top.bmp, Some(&sp.top.rect), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
                    }
                    // sparkles (additive light)
                    if !glint_xf.is_empty() {
                        dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                        dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
                        for (m, col) in &glint_xf {
                            dc.SetTransform(m);
                            brush.SetColor(col);
                            dc.FillOpacityMask(&sp.star.bmp, brush, Some(&sp.star.rect), None);
                        }
                        dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
                        dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    }
                }

                if hole {
                    dc.SetTransform(&gfx::identity());
                    dc.PopLayer();
                }
                if dc.EndDraw(None, None).is_err() {
                    failed = true;
                }
                if surf.swap.Present(0, DXGI_PRESENT(0)).is_err() {
                    failed = true;
                }
            }
            dc.SetTarget(None);
        }
        self.hole_drawn = any_hole;
        self.glints_drawn = any_glint;
        self.lists = lists;
        self.last_state = states;
        if failed {
            self.gpu_lost = true;
        }
    }

    fn set_visible(&mut self, vis: bool) {
        for s in &self.strips {
            unsafe {
                let _ = ShowWindow(s.hwnd, if vis { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
        self.snow.set_visible(vis);
    }

    fn render_snow(&mut self) {
        if self.hidden_for_fullscreen || self.snow.is_empty() {
            return;
        }
        let Some(gpu) = self.gpu.as_ref() else { return };
        let cfg = self.settings.snow_layer();
        let _t = crate::timing::span("snow.render");
        if !self.snow.render(gpu, &cfg) {
            self.gpu_lost = true;
        }
    }

    fn housekeeping(&mut self) {
        let busy = self.settings.hide_fullscreen && foreground_is_fullscreen();
        if busy != self.hidden_for_fullscreen {
            self.hidden_for_fullscreen = busy;
            self.set_visible(!busy);
            self.snow.refresh_taskbar();
            self.dirty = true;
        }
        self.raise_layers();
    }

    fn raise_layers(&self) {
        // stay above other topmost windows (e.g. after a toast or the taskbar pops),
        // snow first so the lights hang in front of it
        if !self.hidden_for_fullscreen {
            self.backdrop.raise();
            self.snow.keep_on_top();
            for s in &self.strips {
                unsafe {
                    let _ = SetWindowPos(s.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
    }

    fn apply(&mut self, new: Settings) {
        let old = std::mem::replace(&mut self.settings, new.clone());
        AUTO_UPDATE.store(new.auto_update, Ordering::Relaxed);
        if old.start_with_windows != new.start_with_windows {
            platform::set_autostart(new.start_with_windows);
        }
        let layout = old.enabled != new.enabled
            || old.placement != new.placement
            || old.all_monitors != new.all_monitors
            || old.bulb_style != new.bulb_style
            || old.bulb_size != new.bulb_size
            || old.spacing != new.spacing
            || old.sag != new.sag
            || old.swag_width != new.swag_width
            || old.wire_color != new.wire_color
            || old.physics != new.physics
            || old.snow.enabled != new.snow.enabled
            || old.yard.enabled != new.yard.enabled;
        if old.snow.enabled && !new.snow.enabled {
            self.snow.clear_snow();
        }
        self.snow.set_yard(new.yard.enabled);
        self.snow.apply(&new.snow_layer());
        self.snow.yard.set_limit(new.yard.limit);
        self.snow.yard.tree_height = new.yard.big_tree.then_some(new.yard.tree_height);
        self.snow.yard.set_sounds(new.yard.sounds);
        self.snow.yard.set_palette(&new.palette.colors(&new.custom_colors));
        if layout {
            self.rebuild();
        }
        self.dirty = true;
        self.update_tray();
    }

    fn change_settings(&mut self, settings: Settings) {
        let settings = settings.sanitized();
        if settings != self.settings {
            self.apply(settings);
            self.save_settings_at = Some(Instant::now() + Duration::from_millis(350));
        }
    }

    fn save_settings(&mut self) {
        if self.save_settings_at.is_some() {
            self.save_settings_at = if config::save(&self.settings) {
                None
            } else {
                Some(Instant::now() + Duration::from_secs(1))
            };
        }
    }

    // ---- tray ----------------------------------------------------------------

    fn nid(&self) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.controller,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: self.tray_icon,
            ..Default::default()
        };
        let active = [
            (self.settings.enabled, "lights"),
            (self.settings.snow.enabled, "snow"),
            (self.settings.yard.enabled, "yard"),
        ];
        let effects: Vec<_> = active.into_iter().filter_map(|(on, name)| on.then_some(name)).collect();
        let tip = if effects.is_empty() {
            "Holiday Lights - off".to_owned()
        } else {
            format!("Holiday Lights - {}", effects.join(", "))
        };
        for (i, c) in tip.encode_utf16().take(127).enumerate() {
            nid.szTip[i] = c;
        }
        nid
    }

    fn add_tray(&mut self) {
        let nid = self.nid();
        self.tray_added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
    }

    fn update_tray(&mut self) {
        self.publish_active_effects();
        if self.tray_added {
            let nid = self.nid();
            unsafe {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
        }
    }

    fn publish_active_effects(&self) {
        platform::set_active_effects(self.controller, [self.settings.enabled, self.settings.snow.enabled, self.settings.yard.enabled]);
    }

    fn balloon(&self, title: &str, text: &str) {
        let mut nid = self.nid();
        nid.uFlags = NIF_INFO;
        for (i, c) in title.encode_utf16().take(63).enumerate() {
            nid.szInfoTitle[i] = c;
        }
        for (i, c) in text.encode_utf16().take(255).enumerate() {
            nid.szInfo[i] = c;
        }
        nid.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn remove_tray(&mut self) {
        if self.tray_added {
            let nid = self.nid();
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.tray_added = false;
        }
    }

    fn show_settings(&mut self) {
        if !platform::focus_settings_window() {
            self.save_settings();
            platform::spawn_self(&["--settings"]);
        }
    }

    fn tray_menu(&mut self) {
        const ID_LIGHTS: usize = 1;
        const ID_SNOW: usize = 2;
        const ID_YARD: usize = 3;
        const ID_QUIT: usize = 4;
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            for (id, label, enabled) in [
                (ID_LIGHTS, w!("Lights"), self.settings.enabled),
                (ID_SNOW, w!("Snow"), self.settings.snow.enabled),
                (ID_YARD, w!("Yard"), self.settings.yard.enabled),
            ] {
                let flags = if enabled { MF_STRING | MF_CHECKED } else { MF_STRING };
                let _ = AppendMenuW(menu, flags, id, label);
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, ID_QUIT, w!("Quit"));
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.controller);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                self.controller,
                None,
            )
            .0 as usize;
            let _ = PostMessageW(self.controller, WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            self.raise_layers();
            let mut s = self.settings.clone();
            match cmd {
                ID_LIGHTS => s.enabled = !s.enabled,
                ID_SNOW => s.snow.enabled = !s.snow.enabled,
                ID_YARD => s.yard.enabled = !s.yard.enabled,
                ID_QUIT => {
                    push(Ev::Quit);
                    return;
                }
                _ => return,
            }
            self.change_settings(s);
        }
    }

    /// Returns false when the app should exit.
    fn handle(&mut self, ev: Ev) -> bool {
        match ev {
            Ev::Tray(m) => match m {
                WM_LBUTTONUP => self.show_settings(),
                WM_RBUTTONUP | WM_CONTEXTMENU => self.tray_menu(),
                _ => {}
            },
            Ev::Copy(COPY_SETTINGS_EDITS, bytes) => {
                if let Ok((before, after)) = serde_json::from_slice::<(Settings, Settings)>(&bytes) {
                    self.change_settings(config::merge_edits(&self.settings, &before, &after));
                }
            }
            Ev::Copy(COPY_QUIT, _) | Ev::Quit => {
                platform::close_settings_window();
                return false;
            }
            Ev::Copy(COPY_BOX_DRAG, bytes) => {
                if let Ok(id) = <[u8; 4]>::try_from(bytes.as_slice()) {
                    self.snow.begin_box_drag(u32::from_le_bytes(id));
                }
            }
            Ev::Copy(COPY_BOX_MOVE, bytes) => {
                if let Ok((id, target)) = serde_json::from_slice::<(u32, u32)>(&bytes) {
                    self.snow.move_in_box(id, target);
                }
            }
            Ev::Copy(COPY_CLEAR_YARD, _) => self.snow.clear_yard(),
            Ev::Copy(COPY_YARD_TRASH, bytes) => {
                if let Ok(trash) = serde_json::from_slice(&bytes) {
                    self.yard_trash = trash;
                }
            }
            Ev::Copy(COPY_GYM, bytes) => {
                if let Ok(gym) = serde_json::from_slice(&bytes) {
                    self.gym = gym;
                }
            }
            Ev::YardPress(hwnd, point) => self.snow.begin_yard_drag(hwnd, point),
            Ev::YardDrop(hwnd, point) => {
                if let Some(trash) = self.yard_trash {
                    if self.snow.drop_on_trash(hwnd, point, trash) {
                        self.update_trash_feedback(true);
                    }
                }
                if let Some(gym) = self.gym {
                    self.snow.drop_on_gym(hwnd, point, gym);
                }
            }
            Ev::Copy(COPY_ADMIN, bytes) => self.snow.yard_admin(&String::from_utf8_lossy(&bytes)),
            Ev::Copy(COPY_UPDATED, _) => {
                self.restart = true;
                self.reopen_settings = true;
                return false;
            }
            Ev::Copy(..) => {}
            Ev::Display => {
                self.snow.refresh_taskbar();
                self.pending_rebuild = Some(Instant::now() + Duration::from_millis(400));
            }
            Ev::ShowSettings => self.show_settings(),
            Ev::TaskbarCreated => {
                self.add_tray();
                self.snow.refresh_taskbar();
                self.raise_layers();
            }
            Ev::UpdateReady => {
                self.restart = true;
                self.reopen_settings = platform::close_settings_window();
                return false;
            }
        }
        true
    }

    fn update_trash_feedback(&mut self, fallback_poof: bool) {
        let slot = self.yard_trash.filter(|_| crate::yard::HELD.load(Ordering::Relaxed)).and_then(|trash| {
            let mut cursor = POINT::default();
            unsafe { GetCursorPos(&mut cursor).ok()? };
            self.snow.trash_is_armed(trash, cursor).then(|| trash.slot(cursor))
        });
        let sequence = (self.yard_trash_feedback >> 16).wrapping_add(usize::from(fallback_poof));
        let feedback = (sequence << 16) | slot.map_or(0, |i| i.min(65534) + 1);
        if feedback != self.yard_trash_feedback {
            self.yard_trash_feedback = feedback;
            platform::set_yard_trash_feedback(self.controller, feedback);
        }
        let over = self.gym.filter(|_| crate::yard::HELD.load(Ordering::Relaxed)).and_then(|gym| {
            let mut cursor = POINT::default();
            unsafe { GetCursorPos(&mut cursor).ok()? };
            self.snow.trash_is_armed(gym, cursor).then(|| gym.machine(cursor))
        });
        let answer = over.and_then(|m| Some(self.snow.gym_answer()? as usize | (m as usize) << 8)).unwrap_or(0);
        if answer != self.gym_feedback {
            self.gym_feedback = answer;
            platform::set_gym_feedback(self.controller, answer);
        }
    }
}

pub fn run() {
    unsafe {
        // ---- single instance --------------------------------------------------
        let updated = std::env::args().any(|a| a == "--updated");
        // During an update, the old copy may still be saving the yard and shutting down.
        let deadline = Instant::now() + Duration::from_secs(15);
        let instance = loop {
            if let Some(instance) = platform::SingleInstance::acquire(w!("Local\\HolidayLights.Overlay")) {
                if platform::controller_hwnd().is_none() {
                    break instance;
                }
            }
            if !updated {
                platform::ask_controller_to_show_settings();
                return;
            }
            if Instant::now() >= deadline {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        // An older Settings process can still be open after an automatic update.
        // Let it finish saving before this version reads the profile.
        let closed_old_settings = updated && platform::close_settings_window();
        if closed_old_settings {
            for _ in 0..50 {
                if !platform::settings_window_open() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        crate::updater::cleanup_old();
        crate::yard::clean_temp_files();
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(controller_proc),
            hInstance: hinst,
            lpszClassName: MSG_CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let wc2 = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(strip_proc),
            hInstance: hinst,
            lpszClassName: OVERLAY_CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassExW(&wc2);
        backdrop::register(hinst);
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);

        let controller = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            MSG_CLASS,
            w!("Holiday Lights Controller"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        )
        .expect("controller window");

        let tray_icon = LoadImageW(
            hinst,
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        )
        .map(|h| HICON(h.0))
        .unwrap_or_else(|_| LoadIconW(None, IDI_APPLICATION).unwrap_or_default());

        let (settings, existed) = config::load();
        if !existed {
            config::save(&settings);
        }

        let mut app = App {
            hinst,
            controller,
            settings,
            save_settings_at: None,
            gpu: Gpu::new().ok(),
            gpu_lost: false,
            strips: Vec::new(),
            sprites: HashMap::new(),
            sprite_key: (config::BulbStyle::Classic, 0, config::WireColor::Green),
            hidden_for_fullscreen: false,
            backdrop: backdrop::Layer::default(),
            dirty: true,
            bulbs_drawn: u32::MAX,
            pending_rebuild: None,
            start: Instant::now(),
            tray_icon,
            tray_added: false,
            restart: false,
            reopen_settings: false,
            hole_drawn: false,
            last_state: Vec::new(),
            lists: Vec::new(),
            glints_drawn: false,
            snow: SnowLayer::new(),
            yard_trash: None,
            yard_trash_feedback: 0,
            gym: None,
            gym_feedback: 0,
            save_warned: false,
        };
        AUTO_UPDATE.store(app.settings.auto_update, Ordering::Relaxed);
        let pal = app.settings.palette.colors(&app.settings.custom_colors);
        app.snow.yard.set_palette(&pal);
        app.snow.set_yard(app.settings.yard.enabled);
        app.snow.yard.set_limit(app.settings.yard.limit);
        app.snow.yard.tree_height = app.settings.yard.big_tree.then_some(app.settings.yard.tree_height);
        app.snow.yard.set_sounds(app.settings.yard.sounds);
        app.publish_active_effects();
        app.add_tray();
        app.housekeeping();
        app.rebuild();
        crate::updater::start(controller, || AUTO_UPDATE.load(Ordering::Relaxed));
        if std::env::args().any(|a| a == "--installed") {
            app.balloon("Holiday Lights is installed", "Find it any time in your Start menu. Click the bulb in your tray to change the look.");
            app.show_settings();
        } else if updated {
            app.balloon(
                "Holiday Lights updated",
                &format!("You're on version {} now. Same cozy glow, a little better.", env!("CARGO_PKG_VERSION")),
            );
            if closed_old_settings || std::env::args().any(|a| a == "--open-settings") {
                // the old settings window is closing itself; let it go before opening the new one
                for _ in 0..30 {
                    if !platform::settings_window_open() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                app.show_settings();
            }
        }
        if !existed && !std::env::args().any(|a| a == "--installed") {
            app.balloon(
                "Holiday Lights is glowing",
                "Click the bulb in your tray any time to change colors, patterns and placement.",
            );
            app.show_settings();
        }

        // ---- frame scheduler ---------------------------------------------------
        let timer = CreateWaitableTimerExW(
            None,
            PCWSTR::null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        )
        .or_else(|_| CreateWaitableTimerExW(None, PCWSTR::null(), 0, TIMER_ALL_ACCESS.0))
        .unwrap_or_default();

        let (mut next_lights, mut last_lights) = (Instant::now(), Instant::now());
        let (mut next_snow, mut last_snow) = (Instant::now(), Instant::now());
        // what a snow frame (step and draw) has been costing lately, s: on a machine
        // that can't keep up, a busy yard stays at the normal rate instead of 60 fps
        let mut snow_cost = 0.0f32;
        let mut next_house = Instant::now() + Duration::from_millis(1500);
        let mut next_gpu_retry = Instant::now() + Duration::from_secs(2);
        let mut msg = MSG::default();
        let mut last_physics_cursor = None;
        'main: loop {
            // drain the Windows message queue
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    app.snow.save_yard_on_exit();
                    break 'main;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            while let Some(ev) = EVENTS.with(|q| q.borrow_mut().pop_front()) {
                if !app.handle(ev) {
                    app.snow.save_yard_on_exit();
                    break 'main;
                }
            }
            if app.snow.yard.take_tree_help() {
                let _ = std::fs::create_dir_all(config::config_dir());
                if std::fs::write(config::tree_help_flag(), b"").is_ok() {
                    app.show_settings();
                }
            }
            // saving has kept failing: say so once, and clear it when a save gets through
            match (app.snow.yard.save_trouble().map(str::to_owned), app.save_warned) {
                (Some(error), false) => {
                    app.save_warned = true;
                    config::log_line(&format!("told the user the yard isn't being saved: {error}"));
                    platform::set_save_trouble(app.controller, true);
                    app.balloon("Your yard isn't being saved",
                        "Holiday Lights can't write its save file, so recent changes will be lost when it closes. Restarting your computer often clears this up.");
                }
                (None, true) => {
                    app.save_warned = false;
                    platform::set_save_trouble(app.controller, false);
                }
                _ => {}
            }
            if app.snow.yard.take_limit_help() {
                // a present was clicked in a full yard: settings explains, at the limit
                let _ = std::fs::create_dir_all(config::config_dir());
                let _ = std::fs::write(config::yard_full_flag(), b"");
                app.show_settings();
            }

            let now = Instant::now();
            if app.save_settings_at.is_some_and(|at| now >= at) {
                app.save_settings();
            }
            if app.gpu_lost {
                app.gpu_lost = false;
                app.strips.clear();
                app.sprites.clear();
                app.snow.clear();
                app.gpu = None;
            }
            if app.gpu.is_none() && app.settings.anything_on() && now >= next_gpu_retry {
                app.gpu = Gpu::new().ok();
                next_gpu_retry = now + Duration::from_secs(2);
                if app.gpu.is_some() {
                    app.rebuild();
                }
            }
            if let Some(at) = app.pending_rebuild {
                if now >= at {
                    app.rebuild();
                }
            }
            let snowing = (app.settings.snow.enabled || app.settings.yard.enabled) && !app.hidden_for_fullscreen && !app.snow.is_empty();
            if now >= next_house {
                app.housekeeping();
                // snow covers the taskbar, so reclaim the top spot more eagerly
                next_house = now + Duration::from_millis(if snowing { 700 } else { 1500 });
            }

            let next_backdrop = if app.settings.backdrop.enabled && !app.hidden_for_fullscreen
                && (!app.strips.is_empty() || !app.snow.is_empty()) {
                let (next, created) = app.backdrop.tick(now, &app.settings, app.hinst);
                if created {
                    app.raise_layers();
                }
                Some(next)
            } else {
                app.backdrop = backdrop::Layer::default();
                None
            };
            let showing = app.settings.enabled && !app.hidden_for_fullscreen && !app.strips.is_empty();
            let physics_live = showing && (app.physics_awake() || app.cursor_near() || app.hole_drawn);
            let lights_animating = showing && (!app.settings.is_static() || physics_live);
            let lights_ticking = lights_animating || (showing && app.settings.physics);
            // Lights and snow keep their own clocks. Slow light shows (steady, twinkle,
            // breathe, alternate, colour flow) look the same at 20 fps; fast patterns,
            // swinging and the cursor hole get the full rate.
            let full = if app.settings.smooth { 16_667 } else { 33_333 };
            let lights_us = if app.settings.smooth || physics_live || app.settings.needs_full_rate() {
                full
            } else if !lights_animating {
                33_333
            } else {
                50_000
            };
            let lights_interval = Duration::from_micros(lights_us);
            // the yard and snow follow the same setting: 30 fps, or 60 with "Extra smooth"
            // (dropping back to 30 on a machine that can't keep up)
            // Give the pointer a fast frame clock just while carrying a figure.
            let snow_interval = Duration::from_micros(if (app.settings.smooth || app.snow.dragging()) && snow_cost < 0.008 {
                16_667
            } else {
                33_333
            });
            if lights_ticking {
                if now >= next_lights {
                    let dt = now.saturating_duration_since(last_lights).as_secs_f32().min(0.05);
                    last_lights = now;
                    app.dirty |= app.step_physics(&mut last_physics_cursor, dt);
                    if lights_animating || app.dirty {
                        app.render();
                        app.dirty = false;
                    }
                    next_lights += lights_interval;
                    if next_lights <= now || next_lights > now + lights_interval {
                        next_lights = now + lights_interval;
                    }
                }
            } else {
                last_physics_cursor = None;
                last_lights = now;
                next_lights = now;
                if showing && app.dirty {
                    app.render();
                    app.dirty = false;
                }
            }
            if snowing {
                if now >= next_snow {
                    let dt = now.saturating_duration_since(last_snow).as_secs_f32().min(0.05);
                    last_snow = now;
                    let mut pt = POINT::default();
                    let cursor = if GetCursorPos(&mut pt).is_ok() { Some(pt) } else { None };
                    let snow_settings = app.settings.snow_layer();
                    let began = Instant::now();
                    {
                        let _t = crate::timing::span("snow.step");
                        app.snow.track_box_drag(app.yard_trash, cursor, dt);
                        app.snow.step_gym(app.gym);
                        app.snow.step(&snow_settings, dt, cursor);
                    }
                    app.render_snow();
                    snow_cost += (began.elapsed().as_secs_f32() - snow_cost) * 0.05;
                    next_snow += snow_interval;
                    if next_snow <= now || next_snow > now + snow_interval {
                        next_snow = now + snow_interval;
                    }
                }
            } else {
                last_snow = now;
                next_snow = now;
            }
            app.update_trash_feedback(false);
            // the yard outlined a bulb or put something in a bulb's place
            if crate::physics::bulb_gen() != app.bulbs_drawn {
                app.dirty = true;
            }
            // sleep until the next frame, housekeeping tick, or any message
            let mut wake = app.save_settings_at.map_or(next_house, |at| at.min(next_house));
            if let Some(next) = next_backdrop {
                wake = wake.min(next);
            }
            if app.gpu.is_none() && app.settings.anything_on() {
                wake = wake.min(next_gpu_retry);
            }
            if lights_ticking && next_lights < wake {
                wake = next_lights;
            }
            if snowing && next_snow < wake {
                wake = next_snow;
            }
            // watch for the cursor approaching the string a few times a second
            if showing && app.settings.fade_near_cursor && !lights_ticking {
                let soon = Instant::now() + Duration::from_millis(80);
                if soon < wake {
                    wake = soon;
                }
            }
            if let Some(at) = app.pending_rebuild {
                if at < wake {
                    wake = at;
                }
            }
            let dur = wake.saturating_duration_since(Instant::now());
            let due: i64 = -((dur.as_nanos() / 100) as i64).max(1);
            if !timer.is_invalid() && SetWaitableTimer(timer, &due, 0, None, None, false).is_ok() {
                MsgWaitForMultipleObjectsEx(Some(&[timer]), 2000, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            } else {
                MsgWaitForMultipleObjectsEx(None, dur.as_millis() as u32, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
        }

        app.save_settings();
        app.strips.clear();
        app.remove_tray();
        let _ = DestroyWindow(controller);
        if app.restart {
            drop(instance);
            platform::spawn_self(if app.reopen_settings { &["--updated", "--open-settings"] } else { &["--updated"] });
        }
    }
}
