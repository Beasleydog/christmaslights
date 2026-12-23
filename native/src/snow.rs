//! Snow: one transparent, click-through window per monitor that flakes fall
//! across. Flakes are soft dots or procedurally generated crystals, drift in a
//! gusty wind, can be nudged by the cursor, settle on the top edges of windows,
//! and build up into a pile along the bottom of the screen.
//!
//! The pile can leave the taskbar's buttons, search box, tray icons and clock
//! uncovered. Their exact rectangles come from UI Automation (the same tree
//! screen readers use), polled on a background thread. If icons are unavailable,
//! snow and yard items can rest on the visible taskbar itself.

use crate::anim::hash;
use crate::config::Snow;
use crate::flakes;
use crate::gfx::{self, Gpu, GpuImg, Surface};
use crate::sprites::Img;
use crate::yard;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Crystal sprite radii (px). A flake uses the smallest bucket at least ~85% of its size.
const CRYSTAL_BUCKETS: [f32; 7] = [5.0, 8.0, 12.0, 17.0, 24.0, 34.0, 48.0];
const DOT_BUCKETS: [f32; 4] = [2.5, 5.0, 9.0, 16.0];
const MAX_FLAKES: usize = 3000;
const MAX_RESTING: usize = 400;

// ---- monitors -----------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct Monitor {
    pub rect: RECT,
    pub dpi: u32,
}

// ---- flakes ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Flake {
    x: f32,
    y: f32,
    /// radius, px
    r: f32,
    /// 0 far .. ~1.35 near
    dz: f32,
    vy: f32,
    alpha: f32,
    /// None = soft dot, Some(design)
    crystal: Option<u8>,
    rot: f32,
    spin: f32,
    sway_f: f32,
    sway_a: f32,
    phase: f32,
    kx: f32,
    ky: f32,
    /// 0..1 fade in after spawning mid-screen
    fade: f32,
    /// seconds left resting on a window ledge (< 0 = falling)
    rest: f32,
    rest_total: f32,
    /// kicked up out of the pile by the cursor: never respawns
    transient: bool,
}

pub(crate) struct Rng(pub u32);
impl Rng {
    pub fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / 16_777_216.0
    }
}

fn spawn(rng: &mut Rng, s: &Snow, w: f32, h: f32, scale: f32, at_top: bool) -> Flake {
    let z = rng.next();
    let dz = 1.0 + (0.35 + 1.0 * z - 1.0) * s.depth;
    let crystal = rng.next() < s.crystals;
    let r_dip = if crystal {
        s.size * s.crystal_size * (3.2 + 3.6 * rng.next()) * dz
    } else {
        s.size * (0.9 + 1.7 * rng.next()) * dz
    };
    let r = (r_dip * scale).max(0.8);
    let base = if crystal { 24.0 } else { 30.0 };
    let vy = scale * s.speed * (base + 30.0 * dz) * (0.85 + 0.3 * rng.next());
    let alpha = s.opacity * (1.0 + (0.35 + 0.65 * z - 1.0) * s.depth) * (0.75 + 0.25 * rng.next());
    let design = (rng.next() * s.variety as f32) as u8;
    let y = if at_top { -r * 2.0 - rng.next() * h * 0.08 } else { rng.next() * h };
    Flake {
        x: rng.next() * w,
        y,
        r,
        dz,
        vy,
        alpha: alpha.clamp(0.05, 1.0),
        crystal: if crystal { Some(design) } else { None },
        rot: rng.next() * TAU,
        spin: if s.spin { (rng.next() - 0.5) * 1.6 } else { 0.0 },
        sway_f: 0.5 + rng.next() * 1.2,
        sway_a: s.sway * scale * (8.0 + 16.0 * rng.next()) * dz,
        phase: rng.next() * TAU,
        kx: 0.0,
        ky: 0.0,
        fade: if at_top { 1.0 } else { 0.0 },
        rest: -1.0,
        rest_total: 1.0,
        transient: false,
    }
}

// ---- pile -----------------------------------------------------------------------------

/// A horizontal surface snow can land on: x range and the y of its top, local coords.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Cut {
    x0: f32,
    x1: f32,
    top: f32,
}

pub(crate) struct Pile {
    col_w: f32,
    /// y where snow sits in each column (bottom of the screen, or the top of a taskbar item)
    ground: Vec<f32>,
    /// 0 = open ground, n = on top of cut n-1; snow only slides between equal ids
    seg: Vec<u16>,
    h: Vec<f32>,
    cuts: Vec<Cut>,
    dirty: bool,
    fill: Vec<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry>,
    edge: Vec<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry>,
    /// the pile drawn once into a strip bitmap, reused every frame until it changes
    cache: Option<ID2D1Bitmap1>,
    cache_top: f32,
    cache_h: u32,
    built: Option<Instant>,
    /// heights as last drawn; tiny changes (slow melting, settling) wait until they add up
    drawn: Vec<f32>,
    drawn_tint: [f32; 3],
}

impl Pile {
    #[cfg(test)]
    pub fn for_test(w: f32, h: f32, scale: f32) -> Pile {
        Pile::new(w, h, scale)
    }

    fn new(w: f32, h: f32, scale: f32) -> Pile {
        let col_w = (2.0 * scale).max(1.0);
        let n = (w / col_w).ceil() as usize + 1;
        Pile { col_w, ground: vec![h; n], seg: vec![0; n], h: vec![0.0; n], cuts: vec![], dirty: true, fill: vec![], edge: vec![], cache: None, cache_top: 0.0, cache_h: 0, built: None, drawn: vec![], drawn_tint: [0.0; 3] }
    }

    fn set_cuts(&mut self, cuts: Vec<Cut>, screen_h: f32) {
        if cuts == self.cuts {
            return;
        }
        let n = self.h.len();
        let mut ground = vec![screen_h; n];
        let mut seg = vec![0u16; n];
        for (k, c) in cuts.iter().enumerate() {
            let a = ((c.x0 / self.col_w).floor().max(0.0) as usize).min(n);
            let b = ((c.x1 / self.col_w).ceil().max(0.0) as usize).min(n);
            for i in a..b {
                ground[i] = c.top;
                seg[i] = k as u16 + 1;
            }
        }
        for i in 0..n {
            if ground[i] != self.ground[i] || seg[i] != self.seg[i] {
                self.h[i] = 0.0;
            }
        }
        self.ground = ground;
        self.seg = seg;
        self.drawn.clear();
        self.cuts = cuts;
        self.dirty = true;
    }

    fn col(&self, x: f32) -> Option<usize> {
        if x < 0.0 {
            return None;
        }
        let c = (x / self.col_w) as usize;
        (c < self.h.len()).then_some(c)
    }

    fn surface(&self, c: usize) -> f32 {
        self.ground[c] - self.h[c]
    }

    fn cap(&self, c: usize, depth: f32, scale: f32) -> f32 {
        if self.seg[c] == 0 {
            // a little natural unevenness in how deep it gets
            depth * (0.86 + 0.14 * hash(c as u32, 99))
        } else {
            (5.0 * scale).min(depth)
        }
    }

    fn deposit(&mut self, x: f32, amount: f32, depth: f32, scale: f32) {
        let Some(c) = self.col(x) else { return };
        let sg = self.seg[c];
        const W: [f32; 5] = [0.12, 0.22, 0.32, 0.22, 0.12];
        for (k, wt) in W.iter().enumerate() {
            let i = c as isize + k as isize - 2;
            if i < 0 || i as usize >= self.h.len() || self.seg[i as usize] != sg {
                continue;
            }
            let i = i as usize;
            let cap = self.cap(i, depth, scale);
            self.h[i] = (self.h[i] + amount * wt).min(cap);
        }
        self.dirty = true;
    }

    /// Let steep slopes slump, melt a little, and spill snow off the edges of icon caps.
    fn settle(&mut self, dt: f32, melt_px: f32) {
        let n = self.h.len();
        if n < 2 {
            return;
        }
        let repose = self.col_w * 0.8;
        let mut any = false;
        for pass in 0..2 {
            let range: Box<dyn Iterator<Item = usize>> = if pass == 0 { Box::new(0..n - 1) } else { Box::new((0..n - 1).rev()) };
            for i in range {
                let j = i + 1;
                if self.seg[i] != self.seg[j] {
                    continue;
                }
                let d = self.h[i] - self.h[j];
                if d.abs() > repose {
                    let m = (d.abs() - repose) * 0.25;
                    if d > 0.0 {
                        self.h[i] -= m;
                        self.h[j] += m;
                    } else {
                        self.h[i] += m;
                        self.h[j] -= m;
                    }
                    any = true;
                }
            }
        }
        // icon caps lose snow over their edges
        for i in 0..n {
            if self.seg[i] == 0 {
                continue;
            }
            let edge = (i == 0 || self.seg[i - 1] != self.seg[i]) || (i + 1 == n || self.seg[i + 1] != self.seg[i]);
            if edge && self.h[i] > repose * 0.6 {
                self.h[i] = repose * 0.6;
                any = true;
            }
        }
        if melt_px > 0.0 {
            let m = melt_px * dt;
            for h in &mut self.h {
                if *h > 0.0 {
                    *h = (*h - m).max(0.0);
                    any = true;
                }
            }
        }
        if any {
            self.dirty = true;
        }
    }

    /// The real surface under x0..x1: the highest of the drift and the snow-capped taskbar
    /// icons, with nothing bridged, so things over a gap in the taskbar drop into it.
    pub(crate) fn support_y(&self, x0: f32, x1: f32) -> f32 {
        let n = self.h.len();
        if n == 0 {
            return 0.0;
        }
        let a = ((x0 / self.col_w).floor().max(0.0) as usize).min(n - 1);
        let b = ((x1 / self.col_w).floor().max(0.0) as usize).min(n - 1);
        (a..=b).map(|c| self.surface(c)).fold(f32::MAX, f32::min)
    }

    /// Snow depth on open ground at `x` (0 over icon caps).
    pub(crate) fn depth_at(&self, x: f32) -> f32 {
        match self.col(x) {
            Some(c) if self.seg[c] == 0 => self.h[c],
            _ => 0.0,
        }
    }

    /// Dig into open ground between x0 and x1, at most `depth(x)` deep at each column.
    /// Returns the snow removed as an area (px^2).
    pub(crate) fn carve(&mut self, x0: f32, x1: f32, depth: impl Fn(f32) -> f32) -> f32 {
        let n = self.h.len();
        let a = ((x0 / self.col_w).floor().max(0.0) as usize).min(n);
        let b = ((x1 / self.col_w).ceil().max(0.0) as usize).min(n);
        let mut got = 0.0;
        for c in a..b {
            if self.seg[c] != 0 {
                continue;
            }
            let x = (c as f32 + 0.5) * self.col_w;
            let d = depth(x).min(self.h[c]);
            if d > 0.0 {
                self.h[c] -= d;
                got += d;
            }
        }
        if got > 0.0 {
            self.dirty = true;
        }
        got * self.col_w
    }

    /// Heap `area` (px^2) of snow onto open ground around `x`, `spread` either side,
    /// no column taller than `cap`. Returns what didn't fit.
    pub(crate) fn heap(&mut self, x: f32, area: f32, spread: f32, cap: f32) -> f32 {
        let n = self.h.len();
        if n == 0 || area <= 0.0 {
            return area;
        }
        let spread = spread.max(self.col_w);
        let a = (((x - spread) / self.col_w).floor().max(0.0) as usize).min(n);
        let b = (((x + spread) / self.col_w).ceil().max(0.0) as usize).min(n);
        let mut wsum = 0.0;
        for c in a..b {
            if self.seg[c] == 0 {
                let d = ((c as f32 + 0.5) * self.col_w - x).abs() / spread;
                wsum += (1.0 - d).max(0.0);
            }
        }
        if wsum <= 0.0 {
            return area;
        }
        let total = area / self.col_w;
        let mut left = 0.0;
        for c in a..b {
            if self.seg[c] != 0 {
                continue;
            }
            let d = ((c as f32 + 0.5) * self.col_w - x).abs() / spread;
            let add = total * (1.0 - d).max(0.0) / wsum;
            let room = (cap - self.h[c]).max(0.0);
            let put = add.min(room);
            self.h[c] += put;
            left += add - put;
        }
        self.dirty = true;
        left * self.col_w
    }

    fn clear(&mut self) {
        for h in &mut self.h {
            *h = 0.0;
        }
        self.dirty = true;
    }

    /// Redraw the cached pile bitmap if the pile changed, at most ~8 times a second.
    /// Filling an antialiased path means CPU tessellation, so doing it once per change
    /// instead of every frame is most of what keeps the pile cheap.
    fn refresh_cache(&mut self, gpu: &Gpu, tint: [f32; 3], scale: f32, w: f32) -> Result<(), ()> {
        let same_tint = self.drawn_tint == tint;
        if !self.dirty && self.cache.is_some() && same_tint {
            return Ok(());
        }
        if same_tint && self.cache.is_some() && self.drawn.len() == self.h.len() {
            let moved = self.h.iter().zip(&self.drawn).any(|(a, b)| (a - b).abs() > 0.4 * scale);
            if !moved {
                self.dirty = false;
                return Ok(());
            }
        }
        if let Some(b) = self.built {
            if same_tint && self.cache.is_some() && b.elapsed() < Duration::from_millis(120) {
                return Ok(());
            }
        }
        self.built = Some(Instant::now());
        self.rebuild_geometry(gpu);
        self.drawn.clone_from(&self.h);
        self.drawn_tint = tint;
        // the band the pile can occupy: from the highest surface (plus the stroke) to the bottom
        let bottom = self.ground.iter().cloned().fold(0.0f32, f32::max);
        let mut top = bottom;
        for i in 0..self.h.len() {
            top = top.min(self.ground[i] - self.h[i]);
        }
        let top = (top - 6.0 * scale).floor().max(0.0);
        let need = (bottom - top).ceil().max(1.0) as u32;
        if self.cache.is_none() || need > self.cache_h || top < self.cache_top {
            // grow with headroom so the bitmap isn't reallocated as the pile deepens
            let h = need + (48.0 * scale) as u32;
            self.cache_top = (bottom - h as f32).max(0.0);
            self.cache_h = (bottom - self.cache_top).ceil() as u32;
            self.cache = gpu.target_bitmap(w.ceil() as u32, self.cache_h).ok();
        }
        let Some(bmp) = self.cache.as_ref() else { return Err(()) };
        let dc = &gpu.dc;
        let brush = &gpu.brush;
        unsafe {
            dc.SetTarget(bmp);
            dc.BeginDraw();
            dc.Clear(Some(&gfx::color(0.0, 0.0, 0.0, 0.0)));
            dc.SetTransform(&Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: -self.cache_top });
            dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            // soft blue-grey body, bright crust on top
            let shade = |c: f32, k: f32| c * (0.86 + 0.06 * k) + 0.02;
            brush.SetColor(&gfx::color(shade(tint[0], 0.0), shade(tint[1], 0.4), shade(tint[2], 1.0), 0.97));
            for g in &self.fill {
                dc.FillGeometry(g, brush, None);
            }
            brush.SetColor(&gfx::color(tint[0], tint[1], tint[2], 1.0));
            for g in &self.edge {
                dc.DrawGeometry(g, brush, 2.4 * scale, &gpu.round);
            }
            dc.SetTransform(&gfx::identity());
            let r = dc.EndDraw(None, None);
            dc.SetTarget(None);
            r.map_err(|_| ())
        }
    }

    fn rebuild_geometry(&mut self, gpu: &Gpu) {
        self.fill.clear();
        self.edge.clear();
        self.dirty = false;
        let n = self.h.len();
        let mut i = 0;
        while i < n {
            let sg = self.seg[i];
            let g = self.ground[i];
            let mut j = i;
            while j < n && self.seg[j] == sg && self.ground[j] == g {
                j += 1;
            }
            // light 3-tap smoothing for drawing
            let hs: Vec<f32> = (i..j)
                .map(|k| {
                    let a = self.h[k.saturating_sub(1).max(i)];
                    let b = self.h[k];
                    let c = self.h[(k + 1).min(j - 1)];
                    (a + 2.0 * b + c) * 0.25
                })
                .collect();
            if hs.iter().any(|h| *h > 0.4) {
                let x0 = i as f32 * self.col_w;
                let x1 = j as f32 * self.col_w;
                let mut top: Vec<(f32, f32)> = Vec::with_capacity(hs.len() + 2);
                top.push((x0, g - hs[0] * 0.6));
                for (k, h) in hs.iter().enumerate() {
                    top.push(((i + k) as f32 * self.col_w + self.col_w * 0.5, g - h));
                }
                top.push((x1, g - hs[hs.len() - 1] * 0.6));
                let mut poly = top.clone();
                poly.push((x1, g));
                poly.push((x0, g));
                if let Ok(geo) = gpu.polygon(&poly) {
                    self.fill.push(geo);
                }
                if let Ok(geo) = gpu.polyline(&top) {
                    self.edge.push(geo);
                }
            }
            i = j;
        }
    }
}

// ---- per-monitor window ------------------------------------------------------------------

struct SnowWin {
    hwnd: HWND,
    surface: Option<Surface>,
    rect: RECT,
    dpi: u32,
    flakes: Vec<Flake>,
    pile: Pile,
    /// (y, x0, x1) local
    ledges: Vec<(f32, f32, f32)>,
    /// fractional new flakes owed (see `step`)
    spawn_acc: f32,
    /// snowballs, snowmen, presents and animals living in this monitor's drift
    yard: yard::Win,
}

impl SnowWin {
    fn w(&self) -> f32 {
        (self.rect.right - self.rect.left) as f32
    }
    fn h(&self) -> f32 {
        (self.rect.bottom - self.rect.top) as f32
    }
    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }
    fn target(&self, s: &Snow) -> usize {
        let sc = self.scale();
        let mp = self.w() * self.h() / (sc * sc) / 1_000_000.0;
        // none at all when the snow is off (the layer may still be up for the yard)
        if s.yard_only || s.amount <= 0.0 {
            return 0;
        }
        ((s.amount * mp) as usize).clamp(1, MAX_FLAKES)
    }
}

impl Drop for SnowWin {
    fn drop(&mut self) {
        yard::release(&mut self.yard, self.hwnd.0 as isize);
        self.surface = None;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

// ---- the layer ------------------------------------------------------------------------------

pub struct SnowLayer {
    wins: Vec<SnowWin>,
    rng: Rng,
    t: f32,
    designs: Vec<Vec<flakes::Seg>>,
    crystal_imgs: HashMap<(u8, u8), GpuImg>,
    dot_imgs: HashMap<u8, GpuImg>,
    sprite_tint: [u8; 3],
    sprite_edge: u8,
    /// un-rimmed small dots for additive glints, keyed like `dot_imgs`
    glint_imgs: HashMap<u8, GpuImg>,
    taskbar: Arc<Mutex<Vec<(RECT, Vec<RECT>)>>>,
    taskbar_want: Arc<AtomicBool>,
    taskbar_thread: Option<std::thread::Thread>,
    next_ledges: Instant,
    last_cursor: Option<(f32, f32)>,
    prev: Option<Snow>,
    /// sprite lists keyed by image, reused every frame for batched drawing:
    /// (0, design, bucket) crystals, (1, 0, bucket) dots, (2, 0, 0) glints, (3, 0, 0) pile glints
    lists: HashMap<(u8, u8, u8), gfx::SpriteList>,
    pub yard: yard::Shared,
    /// the yard is switched on (its contents are kept in yard.json while it's off)
    yard_on: bool,
    yard_pointer: Option<POINT>,
    box_drag: Option<yard::BoxDrag>,
    puffs: Vec<yard::Puff>,
}

impl SnowLayer {
    pub fn new() -> SnowLayer {
        SnowLayer {
            wins: Vec::new(),
            rng: Rng(0x2468_ACE1),
            t: 0.0,
            designs: (0..24).map(|i| flakes::crystal(i * 31 + 7)).collect(),
            crystal_imgs: HashMap::new(),
            dot_imgs: HashMap::new(),
            sprite_tint: [0, 0, 0],
            sprite_edge: 0,
            glint_imgs: HashMap::new(),
            taskbar: Arc::new(Mutex::new(Vec::new())),
            taskbar_want: Arc::new(AtomicBool::new(false)),
            taskbar_thread: None,
            next_ledges: Instant::now(),
            last_cursor: None,
            prev: None,
            lists: HashMap::new(),
            yard: yard::Shared::new(),
            yard_on: false,
            yard_pointer: None,
            box_drag: None,
            puffs: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.wins.is_empty()
    }

    /// Forget every GPU resource (device lost or snow turned off).
    pub fn clear(&mut self) {
        self.keep_yard();
        self.wins.clear();
        self.crystal_imgs.clear();
        self.dot_imgs.clear();
        self.glint_imgs.clear();
        self.lists.clear();
    }

    pub fn set_visible(&self, vis: bool) {
        for w in &self.wins {
            unsafe {
                let _ = ShowWindow(w.hwnd, if vis { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    }

    pub fn keep_on_top(&self) {
        for w in &self.wins {
            unsafe {
                let _ = SetWindowPos(w.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    /// (Re)create one window per monitor. Keeps existing windows (and their snow) when
    /// the monitor layout hasn't changed.
    pub fn rebuild(&mut self, gpu: &Gpu, s: &Snow, mons: &[Monitor], hinst: HINSTANCE, class: PCWSTR, visible: bool) -> bool {
        self.ensure_taskbar_thread(s);
        let same = mons.len() == self.wins.len()
            && mons.iter().zip(&self.wins).all(|(m, w)| m.rect == w.rect && m.dpi == w.dpi && w.surface.is_some());
        if same {
            return true;
        }
        self.keep_yard();
        self.wins.clear();
        let mut ok = true;
        for m in mons {
            let (w, h) = (m.rect.right - m.rect.left, m.rect.bottom - m.rect.top);
            if w <= 0 || h <= 0 {
                continue;
            }
            let hwnd = unsafe {
                let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
                match CreateWindowExW(ex, class, w!("Holiday Lights Snow"), WS_POPUP, m.rect.left, m.rect.top, w, h, None, None, hinst, None) {
                    Ok(h) => h,
                    Err(_) => continue,
                }
            };
            unsafe {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            }
            let surface = match gpu.create_surface(hwnd, w as u32, h as u32) {
                Ok(sf) => Some(sf),
                Err(_) => {
                    ok = false;
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                    continue;
                }
            };
            let scale = m.dpi as f32 / 96.0;
            let mut win = SnowWin { hwnd, surface, rect: m.rect, dpi: m.dpi, flakes: Vec::new(), pile: Pile::new(w as f32, h as f32, scale), ledges: vec![], spawn_acc: 0.0, yard: yard::Win::new() };
            let n = win.target(s);
            for _ in 0..n {
                let f = spawn(&mut self.rng, s, w as f32, h as f32, scale, false);
                win.flakes.push(f);
            }
            if visible {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
            }
            self.wins.push(win);
        }
        // the snowmen, presents and animals come back where they were
        if self.yard_on {
            self.restore_yard();
        }
        self.prev = Some(s.clone());
        ok
    }

    fn restore_yard(&mut self) {
        let dims = self.yard_dims();
        let primary = self.wins.iter().position(|w| w.rect.left <= 0 && w.rect.right > 0 && w.rect.top <= 0 && w.rect.bottom > 0).unwrap_or(0);
        let mut yards: Vec<&mut yard::Win> = self.wins.iter_mut().map(|w| &mut w.yard).collect();
        yard::restore(&mut self.yard, &mut yards, &dims, primary);
    }

    /// Turn the yard on or off. Off, everything in it is saved and put away (nothing
    /// runs or draws); on, it all comes back where it was.
    pub fn set_yard(&mut self, on: bool) {
        if on == self.yard_on {
            return;
        }
        if on {
            self.yard_on = true;
            if !self.wins.is_empty() {
                self.restore_yard();
            }
        } else {
            self.save_yard();
            for w in &mut self.wins {
                yard::release(&mut w.yard, w.hwnd.0 as isize);
                w.yard = yard::Win::new();
            }
            self.box_drag = None;
            self.yard_on = false;
        }
    }

    /// Write the yard to disk now.
    pub fn save_yard(&mut self) {
        if !self.yard_on || self.wins.is_empty() {
            return;
        }
        let dims = self.yard_dims();
        let yards: Vec<&yard::Win> = self.wins.iter().map(|w| &w.yard).collect();
        yard::save_now(&mut self.yard, &yards, &dims);
    }

    /// The final save as the app closes, given a little longer to get through.
    pub fn save_yard_on_exit(&mut self) {
        if !self.yard_on || self.wins.is_empty() {
            return;
        }
        let dims = self.yard_dims();
        let yards: Vec<&yard::Win> = self.wins.iter().map(|w| &w.yard).collect();
        yard::save_on_exit(&mut self.yard, &yards, &dims);
    }

    /// Empty the yard (the collection of finds stays).
    pub fn clear_yard(&mut self) {
        let hwnds: Vec<isize> = self.wins.iter().map(|w| w.hwnd.0 as isize).collect();
        let mut yards: Vec<&mut yard::Win> = self.wins.iter_mut().map(|w| &mut w.yard).collect();
        yard::clear_all(&mut self.yard, &mut yards, &hwnds);
    }

    /// Returns true when Settings needs to render the feedback because no snow window covers the drop.
    pub fn drop_on_trash(&mut self, hwnd: HWND, point: POINT, trash: crate::platform::YardTrash) -> bool {
        let Some((source, screen)) = self.land_on(hwnd, point, trash) else { return false };
        let w = &mut self.wins[source];
        let local = ((point.x - w.rect.left) as f32, (point.y - w.rect.top) as f32);
        let scale = w.scale();
        if !yard::trash_dragged(&mut self.yard, &mut w.yard, local, scale, trash.slot(point)) {
            return false;
        }
        if let Some(index) = screen {
            let w = &mut self.wins[index];
            let local = ((point.x - w.rect.left) as f32, (point.y - w.rect.top) as f32);
            let scale = w.scale();
            yard::poof(&mut self.yard, &mut w.yard, local, scale);
        }
        self.save_yard();
        screen.is_none()
    }

    /// Dropped on the gym: in they go, if it's someone who can.
    pub fn drop_on_gym(&mut self, hwnd: HWND, point: POINT, gym: crate::platform::YardTrash) {
        let Some((source, screen)) = self.land_on(hwnd, point, gym) else { return };
        let mon = screen.unwrap_or(source);
        let r = self.wins[mon].rect;
        let part = |v: i32, a: i32, b: i32| ((v - a) as f32 / (b - a).max(1) as f32).clamp(0.05, 0.95);
        let at = (part(point.x, r.left, r.right), part(point.y, r.top, r.bottom));
        let w = &mut self.wins[source];
        let local = ((point.x - w.rect.left) as f32, (point.y - w.rect.top) as f32);
        let scale = w.scale();
        if yard::send_to_gym(&mut self.yard, &mut w.yard, local, scale, gym.machine(point), mon, at) {
            self.save_yard();
        }
    }

    pub fn gym_answer(&self) -> Option<yard::GymAnswer> {
        self.wins.iter().find(|w| w.yard.has_moved_drag()).and_then(|w| yard::gym_answer(&self.yard, &w.yard))
    }

    /// Whoever's finished their workout hops out of the gym (or falls in from where it
    /// was, if it's not on the screen now).
    pub fn step_gym(&mut self, gym: Option<crate::platform::YardTrash>) {
        if !self.yard_on || self.wins.is_empty() {
            return;
        }
        let Some((work, mon, at)) = yard::gym_done(&self.yard) else { return };
        let shown = gym.and_then(|g| g.center(work)).and_then(|p| {
            let i = self.wins.iter().position(|w| p.x >= w.rect.left && p.x < w.rect.right && p.y >= w.rect.top && p.y < w.rect.bottom)?;
            Some((i, ((p.x - self.wins[i].rect.left) as f32, (p.y - self.wins[i].rect.top) as f32)))
        });
        let (i, point) = shown.unwrap_or_else(|| {
            let i = mon.min(self.wins.len() - 1);
            let r = self.wins[i].rect;
            (i, (at.0 * (r.right - r.left) as f32, at.1 * (r.bottom - r.top) as f32))
        });
        let w = &mut self.wins[i];
        let (width, scale) = (w.w(), w.scale());
        yard::leave_gym(&mut self.yard, &mut w.yard, width, scale, point);
        self.save_yard();
    }

    /// Let go of what `hwnd`'s dragging over `area`: the windows it was dragged from and
    /// dropped on, if `area` really is what's under it.
    fn land_on(&mut self, hwnd: HWND, point: POINT, area: crate::platform::YardTrash) -> Option<(usize, Option<usize>)> {
        let source = self.wins.iter().position(|w| w.hwnd == hwnd)?;
        let screen = self.wins.iter().position(|w| {
            let r = w.rect;
            point.x >= r.left && point.x < r.right && point.y >= r.top && point.y < r.bottom
        });
        // Hit-test the surface beneath the capturing overlay after making it transparent.
        if let Some(index) = screen.filter(|&index| index != source) {
            let w = &mut self.wins[index];
            yard::release(&mut w.yard, w.hwnd.0 as isize);
        }
        yard::release(&mut self.wins[source].yard, hwnd.0 as isize);
        area.accepts(point).then_some((source, screen))
    }

    pub fn trash_is_armed(&self, trash: crate::platform::YardTrash, point: POINT) -> bool {
        if !self.wins.iter().any(|w| w.yard.has_moved_drag()) || !trash.contains_screen_point(point) {
            return false;
        }
        let screen = self.wins.iter().find(|w| {
            let r = w.rect;
            point.x >= r.left && point.x < r.right && point.y >= r.top && point.y < r.bottom
        });
        match screen {
            Some(w) => yard::hit_behind(&w.yard, w.hwnd.0 as isize, || trash.accepts(point)),
            None => trash.accepts(point),
        }
    }

    pub fn dragging(&self) -> bool {
        self.box_drag.is_some() || yard::HELD.load(Ordering::Relaxed)
    }

    pub fn move_in_box(&mut self, id: u32, target: u32) {
        if self.yard_on {
            self.box_drag = None;
            self.yard.move_in_box(id, target);
        }
    }

    pub fn begin_box_drag(&mut self, id: u32) {
        if self.yard_on {
            self.box_drag = yard::BoxDrag::start(&self.yard, id, 1.0);
        }
    }

    /// The settings window keeps mouse capture. Follow the physical pointer here
    /// even after it has left that window, without sending per-frame messages.
    pub fn track_box_drag(&mut self, target: Option<crate::platform::YardTrash>, cursor: Option<POINT>, dt: f32) {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON};
        let Some(mut drag) = self.box_drag.take() else { return };
        let (Some(target), Some(point)) = (target, cursor) else { return };
        let window = HWND(target.window as *mut _);
        let held = unsafe {
            if !IsWindow(window).as_bool() || IsIconic(window).as_bool() || GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0 {
                return;
            }
            let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
            GetAsyncKeyState(button.0 as i32) < 0
        };
        let win = self.wins.iter_mut().find(|w| {
            let r = w.rect;
            point.x >= r.left && point.x < r.right && point.y >= r.top && point.y < r.bottom
        });
        if let Some(w) = &win {
            drag.rescale(w.scale());
        }
        if held {
            drag.follow(point.x as f32, dt);
            self.box_drag = Some(drag);
        } else if let Some(w) = win {
            if target.contains_screen_point(point) { return }
            let pointer = ((point.x - w.rect.left) as f32, (point.y - w.rect.top) as f32);
            let width = w.w();
            if drag.release(&mut self.yard, &mut w.yard, width, pointer) {
                self.save_yard();
            }
        }
    }

    pub fn begin_yard_drag(&mut self, hwnd: HWND, point: POINT) {
        if let Some(w) = self.wins.iter_mut().find(|w| w.hwnd == hwnd) {
            let scale = w.scale();
            let local = ((point.x - w.rect.left) as f32, (point.y - w.rect.top) as f32);
            yard::begin_drag(&mut w.yard, local, scale);
        }
    }

    /// A command from a dev build's admin panel.
    pub fn yard_admin(&mut self, cmd: &str) {
        self.yard.admin(cmd);
    }

    /// The snow itself was turned off (the yard may stay): clear the drift and flakes.
    pub fn clear_snow(&mut self) {
        for w in &mut self.wins {
            w.pile.clear();
            w.flakes.clear();
        }
    }

    fn yard_dims(&self) -> Vec<(f32, f32)> {
        self.wins.iter().map(|w| (w.w(), w.scale())).collect()
    }

    /// Remember the yard before its windows go away.
    fn keep_yard(&mut self) {
        if self.wins.is_empty() || !self.yard_on {
            return;
        }
        let dims = self.yard_dims();
        let yards: Vec<&yard::Win> = self.wins.iter().map(|w| &w.yard).collect();
        yard::snapshot(&mut self.yard, &yards, &dims);
    }

    /// Something in the yard is moving, so frames should come at full rate.
    pub fn refresh_taskbar(&self) {
        if let Some(thread) = &self.taskbar_thread {
            thread.unpark();
        }
    }

    fn ensure_taskbar_thread(&mut self, s: &Snow) {
        let want = s.enabled && s.cutouts && (s.pile || self.yard_on);
        let was_wanted = self.taskbar_want.swap(want, Ordering::Relaxed);
        if want && self.taskbar_thread.is_none() {
            let out = self.taskbar.clone();
            let want = self.taskbar_want.clone();
            self.taskbar_thread = Some(std::thread::spawn(move || taskbar_watcher(out, want)).thread().clone());
        } else if want && !was_wanted {
            self.refresh_taskbar();
        }
    }

    /// Settings changed while running: refresh looks of existing flakes so the change is visible at once.
    pub fn apply(&mut self, s: &Snow) {
        self.ensure_taskbar_thread(s);
        let Some(prev) = self.prev.replace(s.clone()) else { return };
        let looks = prev.size != s.size
            || prev.crystals != s.crystals
            || prev.crystal_size != s.crystal_size
            || prev.variety != s.variety
            || prev.depth != s.depth
            || prev.opacity != s.opacity
            || prev.speed != s.speed
            || prev.sway != s.sway
            || prev.spin != s.spin;
        if looks {
            for win in &mut self.wins {
                let (w, h, sc) = (win.w(), win.h(), win.scale());
                for f in &mut win.flakes {
                    if f.transient {
                        continue;
                    }
                    let mut n = spawn(&mut self.rng, s, w, h, sc, true);
                    n.x = f.x;
                    n.y = f.y;
                    n.rest = f.rest;
                    n.rest_total = f.rest_total;
                    n.fade = f.fade;
                    *f = n;
                }
            }
        }
        if !s.pile {
            for win in &mut self.wins {
                win.pile.clear();
            }
        }
        if !s.settle_on_windows {
            for win in &mut self.wins {
                win.ledges.clear();
                for f in &mut win.flakes {
                    f.rest = -1.0;
                }
            }
        }
    }

    fn wind(&self, s: &Snow, y01: f32, scale: f32) -> f32 {
        let t = self.t;
        let g = 0.6 * (t * 0.23 + y01 * 1.7).sin() + 0.4 * (t * 0.61 + 1.3 + y01 * 3.1).sin() + 0.3 * (t * 0.07).sin();
        let surge = 1.0 + s.gusts * 0.6 * (t * 0.13 + 0.5).sin();
        scale * (s.wind * 120.0 * (0.6 + 0.4 * s.speed) * surge + s.gusts * 60.0 * g)
    }

    /// Advance the simulation by `dt` seconds.
    pub fn step(&mut self, s: &Snow, dt: f32, cursor: Option<POINT>) {
        self.t += dt;
        let now = Instant::now();
        if s.settle_on_windows && now >= self.next_ledges {
            self.next_ledges = now + Duration::from_millis(250);
            self.update_ledges();
        }
        // taskbar cut-outs
        if s.pile || self.yard_on {
            let tb = if s.cutouts { self.taskbar.lock().map(|g| g.clone()).unwrap_or_default() } else { Vec::new() };
            for win in &mut self.wins {
                let cuts = cuts_for(win.rect, win.scale(), &tb);
                let h = win.h();
                win.pile.set_cuts(cuts, h);
            }
        }

        let cursor_f = cursor.map(|p| (p.x as f32, p.y as f32));
        let cursor_v = match (cursor_f, self.last_cursor) {
            (Some(a), Some(b)) if dt > 0.0 => ((a.0 - b.0) / dt, (a.1 - b.1) / dt),
            _ => (0.0, 0.0),
        };
        self.last_cursor = cursor_f;

        let t = self.t;
        let mut rng = Rng(self.rng.0);
        for wi in 0..self.wins.len() {
            let (w, h, scale) = { let win = &self.wins[wi]; (win.w(), win.h(), win.scale()) };
            let target = self.wins[wi].target(s);
            let winds: Vec<f32> = (0..8).map(|k| self.wind(s, k as f32 / 7.0, scale)).collect();
            let win = &mut self.wins[wi];
            let local = cursor_f.map(|(x, y)| (x - win.rect.left as f32, y - win.rect.top as f32));
            let push_r = 80.0 * scale;
            let depth = s.pile_depth * scale;
            let deposit_k = s.pile_rate * 6.0 * scale;
            let mut resting = win.flakes.iter().filter(|f| f.rest >= 0.0).count();
            let mut live = win.flakes.iter().filter(|f| !f.transient).count();
            let mut remove: Vec<usize> = Vec::new();

            for (idx, f) in win.flakes.iter_mut().enumerate() {
                if f.fade < 1.0 {
                    f.fade = (f.fade + dt * 0.8).min(1.0);
                }
                if f.rest >= 0.0 {
                    f.rest -= dt;
                    if f.rest < 0.0 {
                        resting -= 1;
                        remove.push(idx);
                        if !f.transient {
                            live -= 1;
                        }
                    }
                    continue;
                }
                // wind sampled by height, sway, cursor kick
                let y01 = (f.y / h).clamp(0.0, 1.0) * 7.0;
                let k = y01.floor() as usize;
                let fr = y01 - k as f32;
                let wind = winds[k.min(7)] + (winds[(k + 1).min(7)] - winds[k.min(7)]) * fr;
                let mut vx = wind * (0.55 + 0.45 * f.dz) + f.sway_a * f.sway_f * (t * f.sway_f + f.phase).cos();
                let mut vy = f.vy;
                if s.cursor_push {
                    if let Some((cx, cy)) = local {
                        let (dx, dy) = (f.x - cx, f.y - cy);
                        let d2 = dx * dx + dy * dy;
                        if d2 < push_r * push_r && d2 > 1.0 {
                            let d = d2.sqrt();
                            let fall = 1.0 - d / push_r;
                            f.kx += (dx / d * 900.0 * scale * fall + cursor_v.0 * 2.5 * fall) * dt;
                            f.ky += (dy / d * 900.0 * scale * fall + cursor_v.1 * 2.5 * fall) * dt;
                        }
                    }
                }
                let decay = (-2.2 * dt).exp();
                f.kx *= decay;
                f.ky *= decay;
                vx += f.kx;
                vy += f.ky;
                if f.transient {
                    // puffs thrown out of the pile arc back down
                    f.ky += 420.0 * scale * dt;
                }
                let prev_bottom = f.y + f.r * 0.4;
                f.x += vx * dt;
                f.y += vy * dt;
                f.rot += f.spin * dt;
                if f.x < -60.0 {
                    f.x += w + 120.0;
                } else if f.x > w + 60.0 {
                    f.x -= w + 120.0;
                }
                let bottom = f.y + f.r * 0.4;

                // come to rest on a window's top edge
                if s.settle_on_windows && resting < MAX_RESTING && vy > 0.0 {
                    if let Some(&(ly, _, _)) = win.ledges.iter().find(|&&(ly, x0, x1)| prev_bottom <= ly && bottom >= ly && f.x >= x0 && f.x <= x1) {
                        f.y = ly - f.r * 0.4;
                        f.rest_total = s.settle_time * (0.6 + 0.8 * rng.next());
                        f.rest = f.rest_total;
                        f.kx = 0.0;
                        f.ky = 0.0;
                        resting += 1;
                        continue;
                    }
                }

                // land on the pile / the bottom of the screen
                let mut gone = f.y - f.r > h + 4.0;
                if s.pile && vy > 0.0 {
                    if let Some(c) = win.pile.col(f.x) {
                        if bottom >= win.pile.surface(c) {
                            let amt = deposit_k * (f.r / scale).min(3.0);
                            win.pile.deposit(f.x, amt, depth, scale);
                            gone = true;
                        }
                    }
                }
                if gone {
                    remove.push(idx);
                    if !f.transient {
                        live -= 1;
                    }
                }
            }
            for idx in remove.into_iter().rev() {
                win.flakes.swap_remove(idx);
            }
            // New flakes arrive one at a time at a steady average rate (target flakes per
            // trip down the screen), each at a random moment, so the snow stays evenly
            // spread. Recycling a landed flake straight back to the top would keep any
            // group that started together falling together forever: at low amounts that
            // shows up as lines of flakes in waves.
            if live * 2 < target {
                // big shortfall (just switched on, amount raised a lot): fill in across
                // the whole screen, fading in, rather than dropping a wall from the top
                for _ in live..target {
                    if win.flakes.len() >= MAX_FLAKES {
                        break;
                    }
                    win.flakes.push(spawn(&mut rng, s, w, h, scale, false));
                }
                win.spawn_acc = 0.0;
            } else {
                let trip = (h + 40.0 * scale) / (scale * s.speed.max(0.1) * 56.0);
                // (dt capped so a long pause doesn't release a burst all at once)
                win.spawn_acc += dt.min(0.1) * target as f32 / trip;
                while win.spawn_acc >= 1.0 {
                    win.spawn_acc -= 1.0;
                    if live * 10 < target * 13 && win.flakes.len() < MAX_FLAKES {
                        win.flakes.push(spawn(&mut rng, s, w, h, scale, true));
                        live += 1;
                    }
                }
            }

            // pile: slump, melt, cursor sweeping
            if s.pile {
                let melt_px = s.melt * 0.05 * scale;
                win.pile.settle(dt, melt_px);
                if s.cursor_sweep {
                    if let Some((cx, cy)) = local {
                        sweep(win, cx, cy, cursor_v, scale, depth, &mut rng);
                    }
                }
            }
        }
        self.rng = rng;
        if self.yard_on {
            self.step_yard(s, dt, cursor);
        }
    }

    fn step_yard(&mut self, s: &Snow, dt: f32, cursor: Option<POINT>) {
        let _t = crate::timing::span("snow.step.yard");
        self.yard_pointer = cursor;
        let widths: Vec<f32> = self.wins.iter().map(|w| w.w()).collect();
        let busy = self.wins.iter().any(|w| w.yard.has_sleigh());
        let sleigh = self.yard.tick(dt, &widths, busy);
        self.yard.check_trees(self.wins.iter().map(|w| &w.yard));
        for wi in 0..self.wins.len() {
            let wind = self.wind(s, 1.0, self.wins[wi].scale());
            let win = &mut self.wins[wi];
            let ctx = yard::Ctx {
                s,
                dt,
                w: win.w(),
                h: win.h(),
                sc: win.scale(),
                cursor: cursor.map(|p| ((p.x - win.rect.left) as f32, (p.y - win.rect.top) as f32)),
                hwnd: win.hwnd.0 as isize,
                origin: (win.rect.left, win.rect.top),
                wind,
            };
            self.puffs.clear();
            yard::step(&mut self.yard, &mut win.yard, &mut win.pile, &mut self.puffs, &ctx, sleigh == Some(wi));
            // with the snow off, nothing the yard kicks up may turn into falling snow
            if s.yard_only {
                self.puffs.clear();
            }
            for p in &self.puffs {
                if win.flakes.len() >= MAX_FLAKES {
                    break;
                }
                win.flakes.push(puff_flake(p.x, p.y, p.r, p.vx, p.vy));
            }
        }
        let dims = self.yard_dims();
        let yards: Vec<&yard::Win> = self.wins.iter().map(|w| &w.yard).collect();
        yard::save_if_due(&mut self.yard, &yards, &dims, dt);
    }

    fn update_ledges(&mut self) {
        let all = window_ledges();
        for win in &mut self.wins {
            let r = win.rect;
            win.ledges = all
                .iter()
                .filter(|&&(y, x0, x1)| y > r.top + 4 && y < r.bottom - 4 && x1 > r.left && x0 < r.right)
                .map(|&(y, x0, x1)| ((y - r.top) as f32, (x0.max(r.left) - r.left) as f32, (x1.min(r.right) - r.left) as f32))
                .collect();
            // anything resting on a ledge that moved or vanished falls again
            for f in &mut win.flakes {
                if f.rest >= 0.0 {
                    let fy = f.y + f.r * 0.4;
                    let held = win.ledges.iter().any(|&(ly, x0, x1)| (ly - fy).abs() < 1.5 && f.x >= x0 && f.x <= x1);
                    if !held {
                        f.rest = -1.0;
                    }
                }
            }
        }
    }

    fn ensure_sprites(&mut self, gpu: &Gpu, s: &Snow) {
        let tint8 = s.tint.rgb8(s.custom_tint);
        let edge = if s.edge { (s.edge_strength * 100.0).round() as u8 } else { 0 };
        if tint8 != self.sprite_tint || edge != self.sprite_edge {
            self.crystal_imgs.clear();
            self.dot_imgs.clear();
            self.glint_imgs.clear();
            self.sprite_tint = tint8;
            self.sprite_edge = edge;
        }
        let edge = edge as f32 / 100.0;
        let tint = s.tint.rgb(s.custom_tint);
        let mut need_c: Vec<(u8, u8)> = Vec::new();
        let mut need_d: Vec<u8> = Vec::new();
        for win in &self.wins {
            for f in &win.flakes {
                match f.crystal {
                    Some(d) => {
                        let k = (d, crystal_bucket(f.r));
                        if !self.crystal_imgs.contains_key(&k) && !need_c.contains(&k) {
                            need_c.push(k);
                        }
                    }
                    None => {
                        let k = dot_bucket(f.r);
                        if !self.dot_imgs.contains_key(&k) && !need_d.contains(&k) {
                            need_d.push(k);
                        }
                    }
                }
            }
        }
        for k in 0..DOT_BUCKETS.len() as u8 {
            // glints and the pile sparkle use the small dots
            if k <= 1 && !self.dot_imgs.contains_key(&k) && !need_d.contains(&k) {
                need_d.push(k);
            }
        }
        for (d, b) in need_c {
            let rad = CRYSTAL_BUCKETS[b as usize];
            let segs = &self.designs[d as usize % self.designs.len()];
            let (mut px, side) = flakes::rasterize(segs, rad, tint);
            if edge > 0.0 {
                flakes::add_edge(&mut px, side, edge);
            }
            if let Ok(img) = upload_centered(gpu, px, side) {
                self.crystal_imgs.insert((d, b), img);
            }
        }
        for b in need_d {
            let (mut px, side) = flakes::dot(DOT_BUCKETS[b as usize], tint);
            // glints are added light, so they keep plain copies without the dark rim
            if b <= 1 {
                if let Ok(img) = upload_centered(gpu, px.clone(), side) {
                    self.glint_imgs.insert(b, img);
                }
            }
            if edge > 0.0 {
                flakes::add_edge(&mut px, side, edge);
            }
            if let Ok(img) = upload_centered(gpu, px, side) {
                self.dot_imgs.insert(b, img);
            }
        }
    }

    /// Draw every window. Returns false if the device was lost.
    pub fn render(&mut self, gpu: &Gpu, s: &Snow) -> bool {
        if self.wins.is_empty() {
            return true;
        }
        self.ensure_sprites(gpu, s);
        let mut ok = true;
        let tint = s.tint.rgb(s.custom_tint);
        let t = self.t;
        let dc = &gpu.dc;
        let carried = self.yard_pointer.and_then(|point| {
            let source = self.wins.iter().position(|w| w.yard.has_moved_drag())?;
            let destination = self.wins.iter().position(|w| {
                let r = w.rect;
                point.x >= r.left && point.x < r.right && point.y >= r.top && point.y < r.bottom
            })?;
            (source != destination).then_some((source, destination, point))
        });
        let mut lists = std::mem::take(&mut self.lists);
        for wi in 0..self.wins.len() {
            if s.pile {
                let (scale, w) = (self.wins[wi].scale(), self.wins[wi].w());
                let _t = crate::timing::span("snow.render.pile_cache");
                if self.wins[wi].pile.refresh_cache(gpu, tint, scale, w).is_err() {
                    ok = false;
                }
            }
            let win = &self.wins[wi];
            let Some(surf) = win.surface.as_ref() else { continue };
            let scale = win.scale();
            unsafe {
                dc.SetTarget(&surf.bitmap);
                dc.BeginDraw();
                dc.Clear(Some(&gfx::color(0.0, 0.0, 0.0, 0.0)));
                dc.SetTransform(&gfx::identity());
                dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);

                // Queue every sprite by the image it uses, then draw each image's sprites in
                // one batched call (or one by one where sprite batches aren't available).
                for l in lists.values_mut() {
                    l.clear();
                }
                let scale_m = |k: f32, x: f32, y: f32| Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x, M32: y };
                let white = |a: f32| gfx::color(1.0, 1.0, 1.0, a);

                let yctx = yard::Ctx { s, dt: 0.0, w: win.w(), h: win.h(), sc: scale, cursor: None, hwnd: 0, origin: (0, 0), wind: 0.0 };
                // the yard stands in the drift: drawn first so the snow covers its feet
                {
                    let _t = crate::timing::span("snow.render.yard_back");
                    yard::draw_back(&mut self.yard, &win.yard, gpu, &yctx, carried.is_some_and(|(source, _, _)| source == wi));
                }
                let flakes_t = crate::timing::span("snow.render.flakes");
                dc.SetTransform(&gfx::identity());
                dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);

                // the pile: pre-drawn body and crust, plus a few glints along the top
                if s.pile {
                    if let Some(bmp) = win.pile.cache.as_ref() {
                        let sz = bmp.GetSize();
                        let dst = windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F { left: 0.0, top: win.pile.cache_top, right: sz.width, bottom: win.pile.cache_top + sz.height };
                        dc.DrawBitmap(bmp, Some(&dst), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
                    }
                    if let Some(img) = self.glint_imgs.get(&0) {
                        let step = 23usize;
                        let mut c = 0;
                        while c < win.pile.h.len() {
                            let i = c + (hash(c as u32, 3) * step as f32) as usize;
                            c += step;
                            if i >= win.pile.h.len() || win.pile.h[i] < 3.0 * scale {
                                continue;
                            }
                            let ph = (t * (0.4 + hash(i as u32, 5)) + hash(i as u32, 6) * 40.0).sin();
                            let g = ph.max(0.0).powi(12);
                            if g < 0.05 {
                                continue;
                            }
                            let x = (i as f32 + 0.5) * win.pile.col_w;
                            let y = win.pile.surface(i) + 1.5 * scale;
                            let k = scale * 0.7 / DOT_BUCKETS[0] * 2.0;
                            lists.entry((3, 0, 0)).or_default().push(img.rect, white(g), scale_m(k, x, y));
                        }
                    }
                }

                for f in &win.flakes {
                    let mut a = f.alpha * f.fade;
                    if f.rest >= 0.0 {
                        // melt away over the last stretch of the rest
                        a *= (f.rest / (f.rest_total * 0.35)).clamp(0.0, 1.0);
                    }
                    if a < 0.02 {
                        continue;
                    }
                    let (key, img, k) = match f.crystal {
                        Some(d) => {
                            let b = crystal_bucket(f.r);
                            ((0, d, b), self.crystal_imgs.get(&(d, b)), f.r / CRYSTAL_BUCKETS[b as usize])
                        }
                        None => {
                            let b = dot_bucket(f.r);
                            ((1, 0, b), self.dot_imgs.get(&b), f.r / DOT_BUCKETS[b as usize])
                        }
                    };
                    let Some(img) = img else { continue };
                    let (sn, cs) = if f.crystal.is_some() { f.rot.sin_cos() } else { (0.0, 1.0) };
                    let m = Matrix3x2 { M11: cs * k, M12: sn * k, M21: -sn * k, M22: cs * k, M31: f.x, M32: f.y };
                    lists.entry(key).or_default().push(img.rect, white(a), m);
                    // crystals occasionally catch the light
                    if s.glint && f.crystal.is_some() {
                        let g = (t * 0.8 + f.phase * 3.0).sin().max(0.0).powi(24);
                        if g > 0.05 {
                            if let Some(dimg) = self.glint_imgs.get(&1) {
                                let kk = f.r * 0.5 / DOT_BUCKETS[1];
                                lists.entry((2, 0, 0)).or_default().push(dimg.rect, white((g * a).min(1.0)), scale_m(kk, f.x, f.y));
                            }
                        }
                    }
                }

                // draw: pile glints, flakes, then glints added on top
                let mut keys: Vec<(u8, u8, u8)> = lists.iter().filter(|(_, l)| l.len() > 0).map(|(k, _)| *k).collect();
                keys.sort_by_key(|k| match k.0 { 3 => 0, 2 => 2, _ => 1 });
                for key in keys {
                    let img = match key.0 {
                        0 => self.crystal_imgs.get(&(key.1, key.2)),
                        1 => self.dot_imgs.get(&key.2),
                        2 => self.glint_imgs.get(&1),
                        _ => self.glint_imgs.get(&0),
                    };
                    let Some(img) = img else { continue };
                    let list = &lists[&key];
                    dc.SetPrimitiveBlend(if key.0 == 2 { D2D1_PRIMITIVE_BLEND_ADD } else { D2D1_PRIMITIVE_BLEND_SOURCE_OVER });
                    if gpu.can_batch() {
                        if gpu.draw_batch(&img.bmp, list).is_err() {
                            ok = false;
                        }
                    } else {
                        for (dst, col, m) in list.iter() {
                            dc.SetTransform(m);
                            dc.DrawBitmap(&img.bmp, Some(dst), col.a, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
                        }
                    }
                }
                dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
                dc.SetTransform(&gfx::identity());
                drop(flakes_t);
                // anything in the air goes over the snow
                {
                    let _t = crate::timing::span("snow.render.yard_front");
                    yard::draw_front(&mut self.yard, &win.yard, gpu, &yctx);
                    if let Some((source, destination, point)) = carried.filter(|&(_, target, _)| target == wi) {
                        let origin = self.wins[destination].rect;
                        let pointer = ((point.x - origin.left) as f32, (point.y - origin.top) as f32);
                        let from = &self.wins[source];
                        yard::draw_carried(&mut self.yard, &from.yard, gpu, from.scale(), pointer);
                    }
                    // Draw on both sides of a monitor seam. Each surface clips its own half.
                    if let (Some(drag), Some(point)) = (&self.box_drag, self.yard_pointer) {
                        let pointer = ((point.x - win.rect.left) as f32, (point.y - win.rect.top) as f32);
                        drag.draw(&mut self.yard, gpu, t, pointer);
                    }
                }
                // the GPU's share mostly lands here, when the frame is flushed
                let _t = crate::timing::span("snow.render.end_present");
                dc.SetTransform(&gfx::identity());
                dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                if dc.EndDraw(None, None).is_err() {
                    ok = false;
                }
                if surf.swap.Present(0, DXGI_PRESENT(0)).is_err() {
                    ok = false;
                }
            }
        }
        self.lists = lists;
        unsafe { dc.SetTarget(None) };
        ok
    }
}

fn crystal_bucket(r: f32) -> u8 {
    CRYSTAL_BUCKETS.iter().position(|b| *b >= r * 0.85).unwrap_or(CRYSTAL_BUCKETS.len() - 1) as u8
}

fn dot_bucket(r: f32) -> u8 {
    DOT_BUCKETS.iter().position(|b| *b >= r * 0.85).unwrap_or(DOT_BUCKETS.len() - 1) as u8
}

fn upload_centered(gpu: &Gpu, px: Vec<u8>, side: u32) -> windows::core::Result<GpuImg> {
    let o = -(side as f32) * 0.5;
    gpu.upload(&Img { w: side, h: side, ox: o, oy: o, px })
}

/// A short-lived flake of powder thrown up out of the pile.
fn puff_flake(x: f32, y: f32, r: f32, kx: f32, ky: f32) -> Flake {
    Flake {
        x,
        y,
        r,
        dz: 1.0,
        vy: 0.0,
        alpha: 0.9,
        crystal: None,
        rot: 0.0,
        spin: 0.0,
        sway_f: 1.0,
        sway_a: 0.0,
        phase: 0.0,
        kx,
        ky,
        fade: 1.0,
        rest: -1.0,
        rest_total: 1.0,
        transient: true,
    }
}

/// The cursor ploughing through the pile: snow it moves through is shoved ahead of it
/// into a bank (and a little thrown up as powder) instead of just vanishing.
fn sweep(win: &mut SnowWin, cx: f32, cy: f32, cv: (f32, f32), scale: f32, depth: f32, rng: &mut Rng) {
    let r = 22.0 * scale;
    let p = &mut win.pile;
    let Some(c0) = p.col(cx - r).or(Some(0)) else { return };
    let c1 = p.col(cx + r).unwrap_or(p.h.len() - 1);
    let mut removed = 0.0;
    let mut at = Vec::new();
    for c in c0..=c1.min(p.h.len() - 1) {
        let x = (c as f32 + 0.5) * p.col_w;
        let dx = x - cx;
        if dx.abs() >= r || p.h[c] <= 0.0 {
            continue;
        }
        let hh = (r * r - dx * dx).sqrt();
        let g = p.ground[c];
        if cy - hh > g || cy + hh < p.surface(c) {
            continue;
        }
        let new_surface = (cy + hh).min(g);
        let new_h = g - new_surface;
        if new_h < p.h[c] {
            removed += p.h[c] - new_h;
            at.push((x, p.surface(c)));
            p.h[c] = new_h.max(0.0);
            p.dirty = true;
        }
    }
    if removed <= 0.0 || at.is_empty() {
        return;
    }
    // most of it piles up ahead of the cursor, the way a hand pushes snow
    let area = removed * p.col_w;
    let along = cv.0.abs() > 40.0 * scale && cv.0.abs() > cv.1.abs() * 0.6;
    let kept = if along {
        let dir = cv.0.signum();
        let left = p.heap(cx + dir * (r + 5.0 * scale), area * 0.7, 7.0 * scale, depth * 1.35);
        area * 0.7 - left
    } else {
        // pressing straight down squeezes it out to both sides
        let mut k = 0.0;
        for side in [-1.0f32, 1.0] {
            let left = p.heap(cx + side * (r + 4.0 * scale), area * 0.3, 6.0 * scale, depth * 1.35);
            k += area * 0.3 - left;
        }
        k
    };
    let removed = (area - kept) / p.col_w;
    if removed <= 0.0 {
        return;
    }
    let puffs = ((removed / (6.0 * scale)) as usize).clamp(1, 6);
    for _ in 0..puffs {
        if win.flakes.len() >= MAX_FLAKES {
            break;
        }
        let (x, y) = at[(rng.next() * at.len() as f32) as usize % at.len()];
        let rr = scale * (1.0 + rng.next() * 1.6);
        win.flakes.push(Flake {
            x,
            y: y - rr,
            r: rr,
            dz: 1.0,
            vy: 0.0,
            alpha: 0.9,
            crystal: None,
            rot: 0.0,
            spin: 0.0,
            sway_f: 1.0,
            sway_a: 0.0,
            phase: 0.0,
            kx: cv.0 * 0.35 + (rng.next() - 0.5) * 160.0 * scale,
            ky: -(140.0 + rng.next() * 160.0) * scale + cv.1.min(0.0) * 0.2,
            fade: 1.0,
            rest: -1.0,
            rest_total: 1.0,
            transient: true,
        });
    }
}

/// Taskbar items on this monitor, as surfaces snow sits on top of instead of covering.
fn cuts_for(r: RECT, scale: f32, tb: &[(RECT, Vec<RECT>)]) -> Vec<Cut> {
    let pad = 3.0 * scale;
    let mut out: Vec<Cut> = Vec::new();
    for (bar, items) in tb {
        // only a visible taskbar along the bottom of this monitor matters
        let bw = bar.right - bar.left;
        let bh = bar.bottom - bar.top;
        if bw <= bh || bar.left >= r.right || bar.right <= r.left {
            continue;
        }
        if bar.bottom < r.bottom - 2 || bar.top > r.bottom - 8 || bar.top < r.top + (r.bottom - r.top) / 2 {
            continue;
        }
        let surfaces = if items.is_empty() { std::slice::from_ref(bar) } else { items.as_slice() };
        for it in surfaces {
            out.push(Cut {
                x0: (it.left - r.left) as f32 - pad,
                x1: (it.right - r.left) as f32 + pad,
                top: (it.top - r.top) as f32 - 1.0,
            });
        }
    }
    out.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal));
    // merge overlapping items into one cut with the highest top
    let mut merged: Vec<Cut> = Vec::new();
    for c in out {
        match merged.last_mut() {
            Some(m) if c.x0 <= m.x1 => {
                m.x1 = m.x1.max(c.x1);
                m.top = m.top.min(c.top);
            }
            _ => merged.push(c),
        }
    }
    merged
}

#[cfg(test)]
mod taskbar_tests {
    use super::*;

    #[test]
    fn visible_taskbar_supports_the_yard_when_icon_rectangles_are_unavailable() {
        let monitor = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let bar = RECT { top: 1032, ..monitor };
        let mut pile = Pile::new(1920.0, 1080.0, 1.0);
        pile.set_cuts(cuts_for(monitor, 1.0, &[(bar, vec![])]), 1080.0);
        assert_eq!(pile.support_y(500.0, 520.0), 1031.0);

        let icon = RECT { left: 400, top: 1040, right: 430, bottom: 1070 };
        pile.set_cuts(cuts_for(monitor, 1.0, &[(bar, vec![icon])]), 1080.0);
        assert_eq!(pile.support_y(405.0, 425.0), 1039.0);
        assert_eq!(pile.support_y(500.0, 520.0), 1080.0);

        let hidden_bar = RECT { top: 1078, ..bar };
        assert!(cuts_for(monitor, 1.0, &[(hidden_bar, vec![])]).is_empty());
    }
}

// ---- taskbar items via UI Automation --------------------------------------------------------

fn taskbar_watcher(out: Arc<Mutex<Vec<(RECT, Vec<RECT>)>>>, want: Arc<AtomicBool>) {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Accessibility::*;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut uia: Option<IUIAutomation> = None;
        loop {
            if !want.load(Ordering::Relaxed) {
                std::thread::park();
                continue;
            }
            if uia.is_none() {
                uia = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();
            }
            let mut found = Vec::new();
            // a fullscreen window hides the taskbar under it: no ledges there
            let covered = crate::overlay::fullscreen_monitor();
            for bar in taskbar_windows() {
                let mut br = RECT::default();
                if GetWindowRect(bar, &mut br).is_err() || !IsWindowVisible(bar).as_bool() {
                    continue;
                }
                if covered.is_some_and(|m| windows::Win32::Graphics::Gdi::MonitorFromWindow(bar, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST) == m) {
                    continue;
                }
                let items = uia.as_ref().and_then(|a| (|| -> windows::core::Result<Vec<RECT>> {
                    let cache = a.CreateCacheRequest()?;
                    cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
                    let root = a.ElementFromHandle(bar)?;
                    let cond = a.ControlViewCondition()?;
                    let arr = root.FindAllBuildCache(TreeScope_Descendants, &cond, &cache)?;
                    let mut v = Vec::new();
                    let (bw, bh) = (br.right - br.left, br.bottom - br.top);
                    for i in 0..arr.Length()? {
                        let Ok(e) = arr.GetElement(i) else { continue };
                        let Ok(r) = e.CachedBoundingRectangle() else { continue };
                        let (w, h) = (r.right - r.left, r.bottom - r.top);
                        // individual things on the bar, not the bar itself or big panes
                        if w < 4 || h < 4 || w > bw / 2 || h > bh + 4 {
                            continue;
                        }
                        if r.right <= br.left || r.left >= br.right || r.bottom <= br.top || r.top >= br.bottom {
                            continue;
                        }
                        v.push(r);
                    }
                    Ok(v)
                })().ok());
                found.push((br, items.unwrap_or_default()));
            }
            if let Ok(mut g) = out.lock() {
                *g = found;
            }
            // the taskbar rarely changes; a few seconds of lag on new icons is invisible
            std::thread::park_timeout(Duration::from_secs(4));
        }
    }
}

fn taskbar_windows() -> Vec<HWND> {
    let mut v = Vec::new();
    unsafe {
        if let Ok(h) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
            if !h.is_invalid() {
                v.push(h);
            }
        }
        let mut after = HWND::default();
        for _ in 0..16 {
            match FindWindowExW(None, after, w!("Shell_SecondaryTrayWnd"), PCWSTR::null()) {
                Ok(h) if !h.is_invalid() => {
                    v.push(h);
                    after = h;
                }
                _ => break,
            }
        }
    }
    v
}

// ---- window ledges ------------------------------------------------------------------------------

/// Visible, uncovered stretches of top-level window top edges, in screen coordinates (y, x0, x1).
fn window_ledges() -> Vec<(i32, i32, i32)> {
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        let v = &mut *(lp.0 as *mut Vec<HWND>);
        v.push(h);
        (v.len() < 400).into()
    }
    let mut hwnds: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut hwnds as *mut _ as isize));
    }
    let me = std::process::id();
    let mut above: Vec<RECT> = Vec::new();
    let mut out = Vec::new();
    for h in hwnds {
        unsafe {
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
                continue;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == me {
                continue;
            }
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            if ex & WS_EX_TRANSPARENT.0 != 0 {
                continue;
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4);
            if cloaked != 0 {
                continue;
            }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as *mut _, std::mem::size_of::<RECT>() as u32).is_err()
                && GetWindowRect(h, &mut r).is_err()
            {
                continue;
            }
            let mut cls = [0u16; 64];
            let n = GetClassNameW(h, &mut cls) as usize;
            let cls = String::from_utf16_lossy(&cls[..n]);
            if cls == "Progman" || cls == "WorkerW" {
                continue;
            }
            let is_bar = cls == "Shell_TrayWnd" || cls == "Shell_SecondaryTrayWnd";
            let (w, hh) = (r.right - r.left, r.bottom - r.top);
            if w < 100 || hh < 40 {
                continue;
            }
            if !is_bar && ex & WS_EX_TOOLWINDOW.0 == 0 {
                // the part of this window's top edge that nothing above it covers
                let mut spans = vec![(r.left, r.right)];
                for a in &above {
                    if a.top <= r.top - 1 && a.bottom > r.top - 1 {
                        spans = subtract(spans, a.left, a.right);
                        if spans.is_empty() {
                            break;
                        }
                    }
                }
                for (x0, x1) in spans {
                    if x1 - x0 >= 12 {
                        out.push((r.top, x0, x1));
                    }
                }
            }
            above.push(r);
        }
        if above.len() > 64 {
            break;
        }
    }
    out
}

fn subtract(spans: Vec<(i32, i32)>, a: i32, b: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::with_capacity(spans.len() + 1);
    for (x0, x1) in spans {
        if b <= x0 || a >= x1 {
            out.push((x0, x1));
            continue;
        }
        if a > x0 {
            out.push((x0, a));
        }
        if b < x1 {
            out.push((b, x1));
        }
    }
    out
}
