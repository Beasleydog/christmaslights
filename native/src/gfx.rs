//! GPU plumbing: D3D11 -> Direct2D device context, and one DirectComposition
//! swap chain per overlay window. Composition swap chains give true per-pixel
//! alpha with zero GDI involvement, which keeps the overlay nearly free.

use crate::sprites::{Img, SpriteSet};
use windows::core::{Interface, Result};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

pub struct Gpu {
    pub d3d: ID3D11Device,
    pub factory: ID2D1Factory1,
    pub dc: ID2D1DeviceContext,
    pub dxgi_factory: IDXGIFactory2,
    pub dcomp: IDCompositionDevice,
    pub brush: ID2D1SolidColorBrush,
    pub round: ID2D1StrokeStyle,
    /// Sprite batches (Windows 10 1703+): many bitmaps in one draw call. None on older systems.
    pub dc3: Option<ID2D1DeviceContext3>,
    batch: Option<ID2D1SpriteBatch>,
    /// Geometry realizations (Windows 8.1+): shapes tessellated once and kept on the
    /// GPU. An anti-aliased ellipse drawn the plain way is tessellated on the CPU
    /// every time, several times slower. None on older systems.
    dc1: Option<ID2D1DeviceContext1>,
    /// shapes already tessellated, by what they are and their size in pixels
    shapes: std::cell::RefCell<Shapes>,
    /// ellipses and round-capped lines drawn as sprites of pre-drawn discs
    discs: Option<Discs>,
    queue: std::cell::RefCell<Queue>,
    /// One reusable raster of the bare tree per device, allocated only for big trees.
    tree: std::cell::RefCell<Option<ID2D1Bitmap1>>,
    /// DirectWrite, made the first time a caption is drawn (dev builds' scene stage)
    text: std::cell::RefCell<Option<(windows::Win32::Graphics::DirectWrite::IDWriteFactory, Vec<(u32, windows::Win32::Graphics::DirectWrite::IDWriteTextFormat)>)>>,
}

/// Anti-aliased white ellipses drawn once: radii a factor of √2 apart, each as a
/// circle and squashed to narrower shapes (again √2 apart), plus a strip of each
/// circle's middle (a disc stretched sideways, for the body of a line). An ellipse is
/// the next one up, shrunk to size by no more than a factor of √2 either way, so its
/// edge stays as crisp as a drawn one; a line is the two halves of a circle with its
/// middle strip stretched between them. Drawing them is a sprite batch instead of a
/// draw call a shape, which is most of what a shape used to cost.
struct Discs {
    bmp: ID2D1Bitmap1,
    batch: ID2D1SpriteBatch,
    levels: Vec<Level>,
}

#[derive(Clone, Copy)]
struct Level {
    /// radius of the circle (and long radius of the squashed ones)
    r: f32,
    /// half the cell across: radius plus room for the soft edge
    e: u32,
    /// left of the cells, and of the middle strip
    x: u32,
    bar: u32,
    /// top of each squashed cell and its half height, circle first
    rows: [(u32, u32); ASPECTS],
}

/// The smallest disc, and how many sizes and shapes there are.
const DISC_MIN: f32 = 0.5;
const DISC_LEVELS: i32 = 17;
const ASPECTS: usize = 7;
/// Sprites a batch holds before it starts over.
const BATCH_KEEP: u32 = 1 << 16;

fn aspect(j: usize) -> f32 {
    2f32.powf(-(j as f32) * 0.5)
}

impl Discs {
    fn new(dc: &ID2D1DeviceContext, dc3: &ID2D1DeviceContext3, brush: &ID2D1SolidColorBrush) -> Option<Discs> {
        let mut levels = Vec::new();
        let (mut x, mut h) = (1u32, 0u32);
        for i in 0..DISC_LEVELS {
            let r = DISC_MIN * 2f32.powf(i as f32 * 0.5);
            let e = r.ceil() as u32 + 2;
            let mut rows = [(0, 0); ASPECTS];
            let mut y = 1;
            for (j, row) in rows.iter_mut().enumerate() {
                let ey = (r * aspect(j)).ceil() as u32 + 2;
                *row = (y, ey);
                y += 2 * ey + 2;
            }
            h = h.max(y);
            levels.push(Level { r, e, x, bar: x + 2 * e + 2, rows });
            x += 2 * e + 2 + 6 + 2;
        }
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bmp = dc.CreateBitmap(D2D_SIZE_U { width: x, height: h }, None, 0, &props).ok()?;
            dc.SetTarget(&bmp);
            dc.BeginDraw();
            dc.Clear(None);
            dc.SetTransform(&identity());
            dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            brush.SetColor(&color(1.0, 1.0, 1.0, 1.0));
            for l in &levels {
                let cx = (l.x + l.e) as f32;
                for (j, &(y, ey)) in l.rows.iter().enumerate() {
                    let cy = (y + ey) as f32;
                    dc.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: l.r, radiusY: l.r * aspect(j) }, brush);
                }
                let cy = (l.rows[0].0 + l.e) as f32;
                dc.FillRectangle(&D2D_RECT_F { left: l.bar as f32, top: cy - l.r, right: l.bar as f32 + 6.0, bottom: cy + l.r }, brush);
            }
            let done = dc.EndDraw(None, None);
            dc.SetTarget(None);
            done.ok()?;
            let batch = dc3.CreateSpriteBatch().ok()?;
            Some(Discs { bmp, batch, levels })
        }
    }

    /// The smallest circle at least `r` pixels across, if there's one.
    fn pick(&self, r: f32) -> Option<Level> {
        let i = ((r / DISC_MIN).log2() * 2.0 - 1e-4).ceil().max(0.0);
        if !(i < DISC_LEVELS as f32) {
            return None;
        }
        self.levels.get(i as usize).copied()
    }
}

/// Sprites waiting to be drawn, in order.
#[derive(Default)]
struct Queue {
    dest: Vec<D2D_RECT_F>,
    src: Vec<D2D_RECT_U>,
    col: Vec<D2D1_COLOR_F>,
    xf: Vec<Matrix3x2>,
    /// where in the batch the queue went, once sent
    base: u32,
}

impl Queue {
    fn push(&mut self, dest: D2D_RECT_F, src: D2D_RECT_U, col: D2D1_COLOR_F, xf: Matrix3x2) {
        self.dest.push(dest);
        self.src.push(src);
        self.col.push(col);
        self.xf.push(xf);
    }
}


/// Tessellated shapes kept for reuse: an ellipse by its radii, a round-capped line by
/// its length and width, all in pixels to a fraction of a pixel. Sizes come and go
/// (things breathe, glows pulse, legs swing), so it keeps two generations: when the
/// newer fills up it becomes the older, and anything still in use moves back up.
/// A size is only worth tessellating once it turns up again: one seen just once is
/// drawn the plain way, so a shape that never repeats costs no more than before.
#[derive(Default)]
struct Shapes {
    new: std::collections::HashMap<(u8, u32, u32), ID2D1GeometryRealization>,
    old: std::collections::HashMap<(u8, u32, u32), ID2D1GeometryRealization>,
    seen: std::collections::HashSet<(u8, u32, u32)>,
}

const SHAPES_PER_GENERATION: usize = 4000;

impl Shapes {
    fn get(&mut self, key: (u8, u32, u32), make: impl FnOnce() -> Option<ID2D1GeometryRealization>) -> Option<ID2D1GeometryRealization> {
        if let Some(r) = self.new.get(&key) {
            return Some(r.clone());
        }
        let r = match self.old.remove(&key) {
            Some(r) => r,
            None => {
                if self.seen.len() >= SHAPES_PER_GENERATION * 4 {
                    self.seen.clear();
                }
                if self.seen.insert(key) {
                    return None;
                }
                make()?
            }
        };
        if self.new.len() >= SHAPES_PER_GENERATION {
            self.old = std::mem::take(&mut self.new);
        }
        self.new.insert(key, r.clone());
        Some(r)
    }
}

impl Gpu {
    pub fn new() -> Result<Gpu> {
        unsafe {
            let mut d3d: Option<ID3D11Device> = None;
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
            let hw = if force_cpu() { Err(windows::core::Error::empty()) } else { D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                flags,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            ) };
            if hw.is_err() {
                d3d = None;
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    flags,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d),
                    None,
                    None,
                )?;
            }
            let d3d = d3d.unwrap();
            let dxgi_device: IDXGIDevice = d3d.cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let device = factory.CreateDevice(&dxgi_device)?;
            let dc = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)?;
            let brush = dc.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                    transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
                },
                None,
            )?
            .cast()?;
            let dc3: Option<ID2D1DeviceContext3> = if std::env::var_os("HL_NO_BATCH").is_some() { None } else { dc.cast().ok() };
            let batch = dc3.as_ref().and_then(|d| d.CreateSpriteBatch().ok());
            let dc3 = if batch.is_some() { dc3 } else { None };
            let dc1: Option<ID2D1DeviceContext1> = if std::env::var_os("HL_NO_REALIZE").is_some() { None } else { dc.cast().ok() };
            let discs = match &dc3 {
                Some(d3) if std::env::var_os("HL_NO_DISCS").is_none() => Discs::new(&dc, d3, &brush),
                _ => None,
            };
            Ok(Gpu { d3d, factory, dc, dxgi_factory, dcomp, brush, round, dc3, batch, dc1, shapes: Default::default(), discs, queue: Default::default(), tree: Default::default(), text: Default::default() })
        }
    }

    /// A caption centred on `x` with its top at `y` (px), on a dark rounded backing so
    /// it reads on any wallpaper. Only the dev builds' scene stage uses this.
    pub fn caption(&self, x: f32, y: f32, s: &str, size: f32) {
        use windows::Win32::Graphics::DirectWrite::*;
        unsafe {
            let mut t = self.text.borrow_mut();
            if t.is_none() {
                let Ok(f) = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) else { return };
                *t = Some((f, Vec::new()));
            }
            let Some((factory, formats)) = t.as_mut() else { return };
            let key = size.round() as u32;
            let fmt = match formats.iter().find(|(k, _)| *k == key) {
                Some((_, f)) => f.clone(),
                None => {
                    let Ok(f) = factory.CreateTextFormat(windows::core::w!("Segoe UI"), None, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, key as f32, windows::core::w!("en-us")) else { return };
                    formats.push((key, f.clone()));
                    f
                }
            };
            let wide: Vec<u16> = s.encode_utf16().collect();
            let Ok(layout) = factory.CreateTextLayout(&wide, &fmt, 4000.0, 400.0) else { return };
            let mut m = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut m).is_err() {
                return;
            }
            let (w, h) = (m.width, m.height);
            let pad = size * 0.55;
            self.dc.SetTransform(&Matrix3x2::identity());
            self.brush.SetColor(&D2D1_COLOR_F { r: 0.08, g: 0.09, b: 0.13, a: 0.82 });
            let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x - w * 0.5 - pad, top: y, right: x + w * 0.5 + pad, bottom: y + h + pad * 0.8 }, radiusX: h * 0.5, radiusY: h * 0.5 };
            self.dc.FillRoundedRectangle(&rr, &self.brush);
            self.brush.SetColor(&D2D1_COLOR_F { r: 1.0, g: 0.97, b: 0.9, a: 1.0 });
            self.dc.DrawTextLayout(D2D_POINT_2F { x: x - w * 0.5, y: y + pad * 0.4 }, &layout, &self.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
    }

    /// Queue an ellipse of radii (rx, ry) at the origin of `m`, in colour `col`, for
    /// `send_queued` and `draw_queued`. False when it can't be a sprite (far too big or
    /// too thin, or no sprite batches here): draw it some other way.
    pub fn queue_ellipse(&self, m: &Matrix3x2, rx: f32, ry: f32, col: D2D1_COLOR_F) -> bool {
        let Some(d) = &self.discs else { return false };
        let (sx, sy) = ((m.M11 * m.M11 + m.M12 * m.M12).sqrt(), (m.M21 * m.M21 + m.M22 * m.M22).sqrt());
        let (mut rx, mut ry, mut col) = (rx, ry, col);
        let (px, py) = (rx * sx, ry * sy);
        let (big, small) = (px.max(py), px.min(py));
        if !(small > 0.0) || !(small * 16.0 >= big) {
            return false;
        }
        // smaller than the smallest disc: the smallest, fainter by as much as it's
        // smaller (it covers a pixel just as little)
        let tiny = DISC_MIN * 0.75;
        if big < tiny {
            let f = tiny / big;
            rx *= f;
            ry *= f;
            col.a /= f * f;
        }
        let (px, py) = (rx * sx, ry * sy);
        let (big, small) = (px.max(py), px.min(py));
        let Some(l) = d.pick(big) else { return false };
        let j = ((l.r / small).log2() * 2.0 + 1e-4).floor().clamp(0.0, (ASPECTS - 1) as f32) as usize;
        let (y, ey) = l.rows[j];
        let (ra, rb) = (l.r, l.r * aspect(j));
        let src = D2D_RECT_U { left: l.x, top: y, right: l.x + 2 * l.e, bottom: y + 2 * ey };
        let mut q = self.queue.borrow_mut();
        if px >= py {
            let (hx, hy) = (l.e as f32 * rx / ra, ey as f32 * ry / rb);
            q.push(D2D_RECT_F { left: -hx, top: -hy, right: hx, bottom: hy }, src, col, *m);
        } else {
            // the long way round is up: turn the sprite a quarter
            let (hx, hy) = (l.e as f32 * ry / ra, ey as f32 * rx / rb);
            let t = Matrix3x2 { M11: m.M21, M12: m.M22, M21: -m.M11, M22: -m.M12, M31: m.M31, M32: m.M32 };
            q.push(D2D_RECT_F { left: -hx, top: -hy, right: hx, bottom: hy }, src, col, t);
        }
        true
    }

    /// Queue a round-capped line `w` wide from `a` to `b`, in pixels. False when it
    /// can't be a sprite.
    pub fn queue_line(&self, a: (f32, f32), b: (f32, f32), w: f32, col: D2D1_COLOR_F) -> bool {
        let Some(d) = &self.discs else { return false };
        let (mut h, mut col) = (w * 0.5, col);
        if !(h > 0.0) {
            return false;
        }
        // thinner than the thinnest: the thinnest, as much fainter
        let tiny = DISC_MIN * 0.75;
        if h < tiny {
            col.a *= h / tiny;
            h = tiny;
        }
        let Some(l) = d.pick(h) else { return false };
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        let (c, s) = if len > 1e-5 { (dx / len, dy / len) } else { (1.0, 0.0) };
        // the three pieces share one transform, so their edges meet exactly
        let xf = Matrix3x2 { M11: c, M12: s, M21: -s, M22: c, M31: a.0, M32: a.1 };
        let t = l.e as f32 * h / l.r;
        let (top, e2) = (l.rows[0].0, 2 * l.e);
        let mut q = self.queue.borrow_mut();
        q.push(D2D_RECT_F { left: -t, top: -t, right: 0.0, bottom: t }, D2D_RECT_U { left: l.x, top, right: l.x + l.e, bottom: top + e2 }, col, xf);
        if len > 1e-5 {
            q.push(D2D_RECT_F { left: 0.0, top: -t, right: len, bottom: t }, D2D_RECT_U { left: l.bar + 2, top, right: l.bar + 4, bottom: top + e2 }, col, xf);
        }
        q.push(D2D_RECT_F { left: len, top: -t, right: len + t, bottom: t }, D2D_RECT_U { left: l.x + l.e, top, right: l.x + e2, bottom: top + e2 }, col, xf);
        true
    }

    /// Queue a rounded rectangle (`r` clamped to fit) in the space of `m`. It's nine
    /// sprites: the corners are quarters of a circle, the sides that circle's middle
    /// strip, the inside a patch of solid white. False when it can't be sprites.
    pub fn queue_rect(&self, m: &Matrix3x2, x: f32, y: f32, w: f32, h: f32, r: f32, col: D2D1_COLOR_F) -> bool {
        let Some(d) = &self.discs else { return false };
        let (sx, sy) = ((m.M11 * m.M11 + m.M12 * m.M12).sqrt(), (m.M21 * m.M21 + m.M22 * m.M22).sqrt());
        if !(w > 0.0 && h > 0.0 && sx > 0.0 && sy > 0.0) || sx.min(sy) < sx.max(sy) * 0.5 {
            return false;
        }
        // square corners are drawn a hair rounded: a third of a pixel doesn't show
        let tiny = DISC_MIN * 0.75;
        let r = r.min(w * 0.5).min(h * 0.5).max(tiny / sx.min(sy)).min(w * 0.5).min(h * 0.5);
        let big = r * sx.max(sy);
        if big < tiny * 0.99 {
            return false;
        }
        let Some(l) = d.pick(big) else { return false };
        let top = d.levels[DISC_LEVELS as usize - 1];
        let (row, e) = (l.rows[0].0, l.e);
        let (cx, cy) = (l.x + e, row + e);
        let f = e as f32 * r / l.r;
        let (x0, x1, y0, y1) = (x + r, x + w - r, y + r, y + h - r);
        let mut q = self.queue.borrow_mut();
        let mut put = |dl: f32, dt: f32, dr: f32, db: f32, src: D2D_RECT_U, xf: Matrix3x2| {
            if dr > dl && db > dt {
                q.push(D2D_RECT_F { left: dl, top: dt, right: dr, bottom: db }, src, col, xf);
            }
        };
        let u = |l: u32, t: u32, r: u32, b: u32| D2D_RECT_U { left: l, top: t, right: r, bottom: b };
        // corners
        put(x0 - f, y0 - f, x0, y0, u(l.x, row, cx, cy), *m);
        put(x1, y0 - f, x1 + f, y0, u(cx, row, cx + e, cy), *m);
        put(x0 - f, y1, x0, y1 + f, u(l.x, cy, cx, cy + e), *m);
        put(x1, y1, x1 + f, y1 + f, u(cx, cy, cx + e, cy + e), *m);
        // top and bottom sides, and the inside
        put(x0, y0 - f, x1, y0, u(l.bar + 2, row, l.bar + 4, cy), *m);
        put(x0, y1, x1, y1 + f, u(l.bar + 2, cy, l.bar + 4, cy + e), *m);
        let (tc, tr) = (top.x + top.e, top.rows[0].0 + top.e);
        put(x0, y0, x1, y1, u(tc - 2, tr - 2, tc + 2, tr + 2), *m);
        // left and right sides: the strip turned a quarter, (u, v) -> (-v, u)
        let t = Matrix3x2 { M11: m.M21, M12: m.M22, M21: -m.M11, M22: -m.M12, M31: m.M31, M32: m.M32 };
        put(y0, -x0, y1, -x0 + f, u(l.bar + 2, cy, l.bar + 4, cy + e), t);
        put(y0, -x1 - f, y1, -x1, u(l.bar + 2, row, l.bar + 4, cy), t);
        true
    }

    /// How many sprites are queued: a place to draw from or to.
    pub fn queued(&self) -> u32 {
        self.queue.borrow().dest.len() as u32
    }

    /// Hand everything queued to the batch in one go, ready for `draw_queued`.
    /// (Adding to a batch costs about as much as drawing it, so once a figure.)
    pub fn send_queued(&self) {
        let mut q = self.queue.borrow_mut();
        let n = q.dest.len() as u32;
        let Some(d) = &self.discs else { return };
        if n == 0 {
            return;
        }
        unsafe {
            // Clearing a batch that pending drawing still uses makes Direct2D finish
            // that drawing first. So sprites pile up, each figure in its own range,
            // and the pile only starts over once it's large.
            let mut at = d.batch.GetSpriteCount();
            if at + n > BATCH_KEEP {
                d.batch.Clear();
                at = 0;
            }
            let added = d.batch.AddSprites(
                n,
                q.dest.as_ptr(),
                Some(q.src.as_ptr()),
                Some(q.col.as_ptr()),
                Some(q.xf.as_ptr()),
                std::mem::size_of::<D2D_RECT_F>() as u32,
                std::mem::size_of::<D2D_RECT_U>() as u32,
                std::mem::size_of::<D2D1_COLOR_F>() as u32,
                std::mem::size_of::<Matrix3x2>() as u32,
            );
            q.base = if added.is_ok() { at } else { u32::MAX };
        }
    }

    /// Draw queued sprites `from..to` (as counted by `queued`), under the current blend.
    pub fn draw_queued(&self, from: u32, to: u32) {
        let q = self.queue.borrow();
        if to <= from || q.base == u32::MAX {
            return;
        }
        if let (Some(d), Some(dc3)) = (&self.discs, &self.dc3) {
            unsafe {
                self.dc.SetTransform(&identity());
                let aa = self.dc.GetAntialiasMode();
                self.dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                dc3.DrawSpriteBatch(&d.batch, q.base + from, to - from, &d.bmp, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_SPRITE_OPTIONS_NONE);
                self.dc.SetAntialiasMode(aa);
            }
        }
    }

    /// Forget the queue once it's drawn.
    pub fn clear_queued(&self) {
        let mut q = self.queue.borrow_mut();
        q.dest.clear();
        q.src.clear();
        q.col.clear();
        q.xf.clear();
    }

    /// Fill an ellipse of radii (rx, ry) at the origin of transform `m` with `brush`.
    /// Exactly what `FillEllipse` would draw, but from a cached realization whenever
    /// `m` is just a rotation (or flip) and scale: its size in pixels, in steps of
    /// 1/`steps` of a pixel, picks the realization, and it's placed with what's left
    /// of `m`. (Plain anti-aliased ellipses are tessellated on the CPU every time,
    /// several times slower.)
    pub fn fill_ellipse(&self, m: &Matrix3x2, rx: f32, ry: f32, steps: f32, brush: &ID2D1SolidColorBrush) {
        unsafe {
            if let (Some(dc1), true) = (&self.dc1, steps > 0.0) {
                let (sx, sy) = ((m.M11 * m.M11 + m.M12 * m.M12).sqrt(), (m.M21 * m.M21 + m.M22 * m.M22).sqrt());
                let skew = (m.M11 * m.M21 + m.M12 * m.M22).abs();
                let (px, py) = (rx * sx, ry * sy);
                if sx > 1e-4 && sy > 1e-4 && skew < 1e-3 * sx * sy && px > 0.0 && py > 0.0 && px < 2048.0 && py < 2048.0 {
                    let (qx, qy) = ((px * steps).round().max(1.0), (py * steps).round().max(1.0));
                    let key = (0u8, qx as u32 | ((steps as u32) << 24), qy as u32);
                    let made = self.shapes.borrow_mut().get(key, || {
                        let e = D2D1_ELLIPSE { point: D2D_POINT_2F { x: 0.0, y: 0.0 }, radiusX: qx / steps, radiusY: qy / steps };
                        self.factory.CreateEllipseGeometry(&e).ok().and_then(|g| dc1.CreateFilledGeometryRealization(&g, D2D1_DEFAULT_FLATTENING_TOLERANCE).ok())
                    });
                    if let Some(r) = made {
                        // the rotation (and any flip) without the scale, which is baked in
                        let unit = Matrix3x2 { M11: m.M11 / sx, M12: m.M12 / sx, M21: m.M21 / sy, M22: m.M22 / sy, M31: m.M31, M32: m.M32 };
                        self.dc.SetTransform(&unit);
                        dc1.DrawGeometryRealization(&r, brush);
                        return;
                    }
                }
            }
            self.dc.SetTransform(m);
            self.dc.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: 0.0, y: 0.0 }, radiusX: rx, radiusY: ry }, brush);
        }
    }

    /// A round-capped line `w` wide from `a` to `b`, in pixels. Exactly what
    /// `DrawLine` with round caps draws (a capsule), from a cached realization picked
    /// by its length and width to an eighth of a pixel, turned into place.
    pub fn draw_line(&self, a: (f32, f32), b: (f32, f32), w: f32, brush: &ID2D1SolidColorBrush) {
        unsafe {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt();
            if let Some(dc1) = &self.dc1 {
                if w > 0.0 && w < 512.0 && len < 4096.0 {
                    let (ql, qw) = ((len * 8.0).round(), (w * 8.0).round().max(1.0));
                    let made = self.shapes.borrow_mut().get((1, ql as u32, qw as u32), || {
                        let (l, h) = (ql / 8.0, qw / 16.0);
                        let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: -h, top: -h, right: l + h, bottom: h }, radiusX: h, radiusY: h };
                        self.factory.CreateRoundedRectangleGeometry(&rr).ok().and_then(|g| dc1.CreateFilledGeometryRealization(&g, D2D1_DEFAULT_FLATTENING_TOLERANCE).ok())
                    });
                    if let Some(r) = made {
                        let (c, s) = if len > 1e-5 { (dx / len, dy / len) } else { (1.0, 0.0) };
                        self.dc.SetTransform(&Matrix3x2 { M11: c, M12: s, M21: -s, M22: c, M31: a.0, M32: a.1 });
                        dc1.DrawGeometryRealization(&r, brush);
                        return;
                    }
                }
            }
            self.dc.SetTransform(&identity());
            self.dc.DrawLine(D2D_POINT_2F { x: a.0, y: a.1 }, D2D_POINT_2F { x: b.0, y: b.1 }, brush, w, &self.round);
        }
    }

    pub fn upload(&self, img: &Img) -> Result<GpuImg> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bmp = self.dc.CreateBitmap(
                D2D_SIZE_U { width: img.w, height: img.h },
                Some(img.px.as_ptr() as *const _),
                img.w * 4,
                &props,
            )?;
            Ok(GpuImg {
                bmp: bmp.cast()?,
                rect: D2D_RECT_F {
                    left: img.ox,
                    top: img.oy,
                    right: img.ox + img.w as f32,
                    bottom: img.oy + img.h as f32,
                },
            })
        }
    }

    pub fn upload_set(&self, s: &SpriteSet) -> Result<GpuSprites> {
        Ok(GpuSprites {
            glow: self.upload(&s.glow)?,
            body: self.upload(&s.body)?,
            core: self.upload(&s.core)?,
            top: self.upload(&s.top)?,
            star: self.upload(&s.star)?,
        })
    }

    pub fn create_surface(&self, hwnd: HWND, w: u32, h: u32) -> Result<Surface> {
        unsafe {
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w.max(1),
                Height: h.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };
            let swap = self.dxgi_factory.CreateSwapChainForComposition(&self.d3d, &desc, None)?;
            let target = self.dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = self.dcomp.CreateVisual()?;
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            self.dcomp.Commit()?;
            let surface: IDXGISurface = swap.GetBuffer(0)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bitmap = self.dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
            Ok(Surface { swap, _target: target, _visual: visual, bitmap })
        }
    }

    /// Keep the raster size independent of the animation and slider so a resize
    /// never reallocates it. The caller draws the normal vector art on a miss.
    pub fn draw_tree(&self, transform: Matrix3x2, paint: impl FnOnce(f32)) -> Result<()> {
        const SCALE: u32 = 12;
        let mut tree = self.tree.borrow_mut();
        unsafe {
            if tree.is_none() {
                let bmp = self.target_bitmap(58 * SCALE, 78 * SCALE)?;
                let previous = self.dc.GetTarget()?;
                self.dc.SetTarget(&bmp);
                self.dc.Clear(Some(&color(0.0, 0.0, 0.0, 0.0)));
                paint(SCALE as f32);
                self.dc.SetTarget(&previous);
                *tree = Some(bmp);
            }
            let dst = D2D_RECT_F { left: -29.0, top: -76.0, right: 29.0, bottom: 2.0 };
            self.dc.SetTransform(&transform);
            self.dc.DrawBitmap(tree.as_ref().unwrap(), Some(&dst), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            self.dc.SetTransform(&identity());
        }
        Ok(())
    }

    /// An offscreen premultiplied bitmap that can be drawn into and then drawn from.
    pub fn target_bitmap(&self, w: u32, h: u32) -> Result<ID2D1Bitmap1> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            self.dc.CreateBitmap(
                D2D_SIZE_U { width: w.max(1), height: h.max(1) },
                None,
                0,
                &props,
            )
        }
    }

    /// Opacity mask for the cursor hole: clear in the middle, opaque outside.
    pub fn hole_brush(&self, cx: f32, cy: f32, r: f32) -> Option<ID2D1Brush> {
        unsafe {
            let rt: ID2D1RenderTarget = self.dc.cast().ok()?;
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: color(1.0, 1.0, 1.0, 0.0) },
                D2D1_GRADIENT_STOP { position: 0.55, color: color(1.0, 1.0, 1.0, 0.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: color(1.0, 1.0, 1.0, 1.0) },
            ];
            let coll = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F { x: cx, y: cy },
                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                radiusX: r,
                radiusY: r,
            };
            let b = rt.CreateRadialGradientBrush(&props, None, &coll).ok()?;
            b.cast().ok()
        }
    }

    pub fn polyline(&self, pts: &[(f32, f32)]) -> Result<ID2D1PathGeometry> {
        unsafe {
            let geo = self.factory.CreatePathGeometry()?;
            let sink = geo.Open()?;
            if let Some(&(x, y)) = pts.first() {
                sink.BeginFigure(D2D_POINT_2F { x, y }, D2D1_FIGURE_BEGIN_HOLLOW);
                let rest: Vec<D2D_POINT_2F> = pts[1..].iter().map(|&(x, y)| D2D_POINT_2F { x, y }).collect();
                sink.AddLines(&rest);
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            Ok(geo.cast()?)
        }
    }
}

pub struct GpuImg {
    pub bmp: ID2D1Bitmap,
    pub rect: D2D_RECT_F,
}

pub struct GpuSprites {
    pub glow: GpuImg,
    pub body: GpuImg,
    pub core: GpuImg,
    /// shading + socket, pre-composited
    pub top: GpuImg,
    /// sparkle glint
    pub star: GpuImg,
}

pub struct Surface {
    pub swap: IDXGISwapChain1,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    pub bitmap: ID2D1Bitmap1,
}

/// `HOLIDAYLIGHTS_CPU=1` forces software rendering (WARP) for testing.
pub fn force_cpu() -> bool {
    std::env::var_os("HOLIDAYLIGHTS_CPU").is_some_and(|v| v != "0")
}

pub fn color(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

pub fn identity() -> Matrix3x2 {
    Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 }
}

impl Gpu {
    /// Closed, filled polygon.
    pub fn polygon(&self, pts: &[(f32, f32)]) -> Result<ID2D1PathGeometry> {
        unsafe {
            let geo = self.factory.CreatePathGeometry()?;
            let sink = geo.Open()?;
            if let Some(&(x, y)) = pts.first() {
                sink.BeginFigure(D2D_POINT_2F { x, y }, D2D1_FIGURE_BEGIN_FILLED);
                let rest: Vec<D2D_POINT_2F> = pts[1..].iter().map(|&(x, y)| D2D_POINT_2F { x, y }).collect();
                sink.AddLines(&rest);
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
            sink.Close()?;
            Ok(geo.cast()?)
        }
    }
}

/// Sprites queued for one sprite-batch draw: where each goes (in its own local frame),
/// a colour to multiply it by, and the transform that places it.
#[derive(Default)]
pub struct SpriteList {
    dst: Vec<D2D_RECT_F>,
    col: Vec<D2D1_COLOR_F>,
    xf: Vec<Matrix3x2>,
}

impl SpriteList {
    pub fn clear(&mut self) {
        self.dst.clear();
        self.col.clear();
        self.xf.clear();
    }
    pub fn is_empty(&self) -> bool {
        self.dst.is_empty()
    }
    pub fn len(&self) -> usize {
        self.dst.len()
    }
    pub fn push(&mut self, dst: D2D_RECT_F, col: D2D1_COLOR_F, xf: Matrix3x2) {
        self.dst.push(dst);
        self.col.push(col);
        self.xf.push(xf);
    }
    pub fn iter(&self) -> impl Iterator<Item = (&D2D_RECT_F, &D2D1_COLOR_F, &Matrix3x2)> {
        self.dst.iter().zip(&self.col).zip(&self.xf).map(|((d, c), x)| (d, c, x))
    }
}

impl Gpu {
    pub fn can_batch(&self) -> bool {
        self.dc3.is_some()
    }

    /// Draw every sprite in `list` from `bmp` in one call. The caller must have begun drawing
    /// on `dc`; the current primitive blend applies. Leaves the transform at identity.
    pub fn draw_batch(&self, bmp: &ID2D1Bitmap, list: &SpriteList) -> Result<()> {
        let (Some(dc3), Some(batch)) = (self.dc3.as_ref(), self.batch.as_ref()) else {
            return Err(windows::core::Error::empty());
        };
        let n = list.len() as u32;
        if n == 0 {
            return Ok(());
        }
        unsafe {
            batch.Clear();
            batch.AddSprites(
                n,
                list.dst.as_ptr(),
                None,
                Some(list.col.as_ptr()),
                Some(list.xf.as_ptr()),
                std::mem::size_of::<D2D_RECT_F>() as u32,
                0,
                std::mem::size_of::<D2D1_COLOR_F>() as u32,
                std::mem::size_of::<Matrix3x2>() as u32,
            )?;
            // sprite batches need aliased mode; the bitmaps carry their own soft edges
            let aa = self.dc.GetAntialiasMode();
            self.dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            self.dc.SetTransform(&identity());
            dc3.DrawSpriteBatch(batch, 0, n, bmp, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_SPRITE_OPTIONS_NONE);
            self.dc.SetAntialiasMode(aa);
        }
        Ok(())
    }
}
