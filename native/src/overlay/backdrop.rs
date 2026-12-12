//! One click-through black window per decorated monitor. Windows composites
//! the constant alpha, so a static backdrop needs no GPU drawing or presents.
use super::*;
use crate::config::Backdrop;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

const CLASS: PCWSTR = w!("HolidayLights.Backdrop");

pub(super) unsafe fn register(hinst: HINSTANCE) {
    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        DefWindowProcW(hwnd, msg, wp, lp)
    }
    RegisterClassExW(&WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(proc),
        hInstance: hinst,
        lpszClassName: CLASS,
        hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
        ..Default::default()
    });
}

#[derive(Default)]
struct Idle {
    last_input: Option<(u32, Instant)>,
    alpha: u8,
    clearing: Option<(Instant, u8)>,
}

impl Idle {
    // A missing timestamp also represents fullscreen or an inaccessible desktop.
    fn sample(&mut self, now: Instant, stamp: Option<u32>, cfg: &Backdrop) -> u8 {
        let Some(stamp) = stamp else {
            *self = Self::default();
            return 0;
        };
        let (last, since) = self.last_input.get_or_insert((stamp, now));
        if *last != stamp {
            *last = stamp;
            *since = now;
            if self.alpha > 0 {
                self.clearing.get_or_insert((now, self.alpha));
            }
        }
        let elapsed = now.duration_since(*since).as_secs_f32() - cfg.minutes as f32 * 60.0;
        if let Some((start, alpha)) = self.clearing {
            let remaining = 1.0 - now.duration_since(start).as_secs_f32() / 0.18;
            self.alpha = (alpha as f32 * remaining.max(0.0)).round() as u8;
            if self.alpha == 0 {
                self.clearing = None;
            }
        } else {
            let t = (elapsed / cfg.fade_seconds).clamp(0.0, 1.0);
            self.alpha = (255.0 * cfg.opacity * t * t * (3.0 - 2.0 * t)).round() as u8;
        }
        self.alpha
    }
}

#[derive(Default)]
pub(super) struct Layer {
    windows: Vec<HWND>,
    idle: Idle,
    next: Option<Instant>,
}

impl Layer {
    fn clear(&mut self) {
        for hwnd in self.windows.drain(..) {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    pub(super) fn raise(&self) {
        for &hwnd in &self.windows {
            unsafe {
                let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    pub(super) fn tick(&mut self, now: Instant, settings: &Settings, hinst: HINSTANCE) -> (Instant, bool) {
        if let Some(next) = self.next.filter(|&at| at > now) {
            return (next, false);
        }
        // Windows records keyboard and pointer activity even when the cursor
        // ends up back at the same pixel. Only compare stamps, so rollover is safe.
        let mut input = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let available = unsafe { GetLastInputInfo(&mut input).as_bool() } && !foreground_is_fullscreen();
        let old = self.idle.alpha;
        let alpha = self.idle.sample(now, available.then_some(input.dwTime), &settings.backdrop);
        let created = alpha > 0 && self.windows.is_empty();
        if alpha == 0 {
            self.clear();
        } else if created {
            for m in monitors().into_iter().filter(|m| settings.all_monitors || m.primary) {
                let r = m.full;
                unsafe {
                    let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
                    if let Ok(hwnd) = CreateWindowExW(
                        ex,
                        CLASS,
                        w!("Holiday Lights Backdrop"),
                        WS_POPUP,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        None,
                        None,
                        hinst,
                        None,
                    ) {
                        if SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA).is_ok() {
                            self.windows.push(hwnd);
                            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        } else {
                            let _ = DestroyWindow(hwnd);
                        }
                    }
                }
            }
        } else if old != alpha {
            for &hwnd in &self.windows {
                unsafe {
                    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
                }
            }
        }
        let next = now + Duration::from_millis(if alpha == 0 { 100 } else { 33 });
        self.next = Some(next);
        (next, created)
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_fade_and_continuous_input() {
        let mut idle = Idle::default();
        let cfg = Backdrop {
            enabled: true,
            minutes: 1,
            opacity: 0.8,
            fade_seconds: 2.0,
        };
        let start = Instant::now();
        let mut sample = |ms, x| idle.sample(start + Duration::from_millis(ms), Some(x), &cfg);
        assert_eq!(sample(0, 0), 0);
        assert_eq!(sample(59000, 1), 0);
        assert_eq!(sample(119000, 1), 0);
        assert_eq!(sample(120000, 1), 102);
        assert_eq!(sample(121000, 1), 204);
        assert_eq!(sample(122000, 2), 204);
        assert_eq!(sample(122090, 3), 102);
        assert_eq!(sample(122180, 4), 0);
    }

    #[test]
    fn fullscreen_clears_and_restarts_delay() {
        let mut idle = Idle::default();
        let cfg = Backdrop {
            enabled: true,
            ..Default::default()
        };
        let start = Instant::now();
        let pos = Some(12);
        let mut sample = |s, p| idle.sample(start + Duration::from_secs(s), p, &cfg);
        assert_eq!(sample(0, pos), 0);
        assert!(sample(304, pos) > 0);
        assert_eq!(sample(305, None), 0);
        assert_eq!(sample(900, None), 0);
        assert_eq!(sample(901, pos), 0);
        assert_eq!(sample(1200, pos), 0);
        assert!(sample(1205, pos) > 0);
    }

    #[test]
    fn legacy_settings_and_reset() {
        let mut s: Settings = serde_json::from_str(r#"{"hide_fullscreen":false}"#).unwrap();
        assert!(!s.backdrop.enabled);
        s.backdrop.enabled = true;
        s.backdrop.minutes = 7;
        s.reset_lights();
        let saved: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert!(saved.backdrop.enabled);
        assert_eq!(saved.backdrop.minutes, 7);
    }
}
