//! A tiny vector painter for the snow yard's characters. Shapes are queued in
//! window pixels through a transform stack, then drawn as one figure: every
//! shape's dark outline first, then every fill on top. Overlapping parts merge
//! into a single hand-inked silhouette that reads on white pages and dark
//! wallpapers alike, at any DPI (it's all vector, nothing is rasterised ahead).

use crate::gfx::{self, Gpu};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;

pub type Rgba = [f32; 4];

#[cfg(test)]
pub static BENCH: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
#[cfg(test)]
pub static COUNTS: std::sync::Mutex<[u32; 7]> = std::sync::Mutex::new([0; 7]);

pub fn hex(c: u32) -> Rgba {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, 1.0]
}

pub fn rgb8(c: [u8; 3]) -> Rgba {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0]
}

pub fn alpha(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], c[3] * a]
}

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}

pub fn shade(c: Rgba, k: f32) -> Rgba {
    [(c[0] * k).min(1.0), (c[1] * k).min(1.0), (c[2] * k).min(1.0), c[3]]
}

/// 2D affine transform: x' = a x + c y + x0, y' = b x + d y + y0.
#[derive(Clone, Copy, Debug)]
pub struct Xf {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub x: f32,
    pub y: f32,
}

impl Xf {
    pub const ID: Xf = Xf { a: 1.0, b: 0.0, c: 0.0, d: 1.0, x: 0.0, y: 0.0 };

    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (self.a * x + self.c * y + self.x, self.b * x + self.d * y + self.y)
    }

    /// `self` after `o` (o is applied first).
    pub fn then(&self, o: &Xf) -> Xf {
        Xf {
            a: self.a * o.a + self.c * o.b,
            b: self.b * o.a + self.d * o.b,
            c: self.a * o.c + self.c * o.d,
            d: self.b * o.c + self.d * o.d,
            x: self.a * o.x + self.c * o.y + self.x,
            y: self.b * o.x + self.d * o.y + self.y,
        }
    }

    /// How many window pixels one local unit is (geometric mean of the axes).
    pub fn unit(&self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt().max(1e-4)
    }

    pub(crate) fn m(&self) -> Matrix3x2 {
        Matrix3x2 { M11: self.a, M12: self.b, M21: self.c, M22: self.d, M31: self.x, M32: self.y }
    }
}

enum Kind {
    Ell { m: Matrix3x2, rx: f32, ry: f32, k: f32 },
    Line { a: (f32, f32), b: (f32, f32), w: f32 },
    Poly(Vec<(f32, f32)>),
    Rect { m: Matrix3x2, x: f32, y: f32, w: f32, h: f32, r: f32, k: f32 },
}

struct Shape {
    kind: Kind,
    col: Rgba,
    /// gets an outline in the silhouette pass
    ol: bool,
    /// added light (glows), drawn last
    add: bool,
}

pub struct Ink {
    /// Optional transform shared by every drawing pass of one yard figure.
    pub figure_transform: Option<Xf>,
    shapes: Vec<Shape>,
    stack: Vec<Xf>,
    pub xf: Xf,
    /// outline width in window pixels
    pub line: f32,
    pub ink: Rgba,
    /// multiplies every alpha (fading whole figures in and out)
    pub fade: f32,
    detail: bool,
    geos: Vec<Option<ID2D1PathGeometry>>,
    /// draw only a silhouette this much wider than the outline, in this colour (a
    /// highlight drawn under a figure); kept across `begin`
    pub halo: Option<(Rgba, f32)>,
}

impl Ink {
    pub fn new() -> Ink {
        Ink { figure_transform: None, shapes: Vec::new(), stack: Vec::new(), xf: Xf::ID, line: 1.0, ink: hex(0x24170f), fade: 1.0, detail: false, geos: Vec::new(), halo: None }
    }

    /// Start a new figure.
    pub fn begin(&mut self, xf: Xf, ink: Rgba, line: f32, fade: f32) {
        self.shapes.clear();
        self.stack.clear();
        self.xf = self.figure_transform.map_or(xf, |outer| outer.then(&xf));
        self.ink = ink;
        self.line = line;
        self.fade = fade;
        self.detail = false;
    }

    pub fn save(&mut self) {
        self.stack.push(self.xf);
    }
    pub fn restore(&mut self) {
        if let Some(x) = self.stack.pop() {
            self.xf = x;
        }
    }
    pub fn translate(&mut self, x: f32, y: f32) {
        self.xf = self.xf.then(&Xf { x, y, ..Xf::ID });
    }
    pub fn rotate(&mut self, a: f32) {
        let (s, c) = a.sin_cos();
        self.xf = self.xf.then(&Xf { a: c, b: s, c: -s, d: c, x: 0.0, y: 0.0 });
    }
    pub fn scale(&mut self, sx: f32, sy: f32) {
        self.xf = self.xf.then(&Xf { a: sx, b: 0.0, c: 0.0, d: sy, x: 0.0, y: 0.0 });
    }
    /// Shapes from here on are details: no outline of their own.
    pub fn details(&mut self, on: bool) {
        self.detail = on;
    }

    fn push(&mut self, kind: Kind, col: Rgba) {
        let col = [col[0], col[1], col[2], col[3] * self.fade];
        if col[3] <= 0.004 {
            return;
        }
        self.shapes.push(Shape { kind, col, ol: !self.detail, add: false });
    }

    pub fn ell(&mut self, x: f32, y: f32, rx: f32, ry: f32, col: Rgba) {
        let xf = self.xf.then(&Xf { x, y, ..Xf::ID });
        let k = 1.0 / xf.unit();
        self.push(Kind::Ell { m: xf.m(), rx: rx.max(0.0), ry: ry.max(0.0), k }, col);
    }
    pub fn ell_rot(&mut self, x: f32, y: f32, rx: f32, ry: f32, rot: f32, col: Rgba) {
        self.save();
        self.translate(x, y);
        self.rotate(rot);
        self.ell(0.0, 0.0, rx, ry, col);
        self.restore();
    }
    pub fn circle(&mut self, x: f32, y: f32, r: f32, col: Rgba) {
        self.ell(x, y, r, r, col);
    }
    /// A round-capped stroke `w` local units wide.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, col: Rgba) {
        let a = self.xf.apply(x0, y0);
        let b = self.xf.apply(x1, y1);
        let w = w * self.xf.unit();
        self.push(Kind::Line { a, b, w }, col);
    }
    /// A connected round-capped stroke through `pts`.
    pub fn path(&mut self, pts: &[(f32, f32)], w: f32, col: Rgba) {
        for p in pts.windows(2) {
            self.line(p[0].0, p[0].1, p[1].0, p[1].1, w, col);
        }
    }
    pub fn poly(&mut self, pts: &[(f32, f32)], col: Rgba) {
        if pts.len() < 3 {
            return;
        }
        let v: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| self.xf.apply(x, y)).collect();
        self.push(Kind::Poly(v), col);
    }
    /// Rounded rectangle with its top-left at (x, y).
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Rgba) {
        let k = 1.0 / self.xf.unit();
        self.push(Kind::Rect { m: self.xf.m(), x, y, w, h, r, k }, col);
    }
    /// Soft added light: a few stacked translucent discs.
    pub fn glow(&mut self, x: f32, y: f32, r: f32, col: Rgba, strength: f32) {
        let xf = self.xf.then(&Xf { x, y, ..Xf::ID });
        let k = 1.0 / xf.unit();
        for (f, a) in [(1.0f32, 0.10f32), (0.62, 0.16), (0.34, 0.32)] {
            let c = [col[0], col[1], col[2], a * strength * self.fade];
            if c[3] > 0.004 {
                self.shapes.push(Shape { kind: Kind::Ell { m: xf.m(), rx: r * f, ry: r * f, k }, col: c, ol: false, add: true });
            }
        }
    }

    /// Draw the queued figure. The caller has begun drawing on `gpu.dc`.
    pub fn flush(&mut self, gpu: &Gpu) {
        #[cfg(test)]
        {
            // benchmarks: 1 = build geometry only, 2 = skip outlines, 3 = skip polygons
            let m = BENCH.load(std::sync::atomic::Ordering::Relaxed);
            if m == 1 {
                for s in &self.shapes {
                    if let Kind::Poly(p) = &s.kind {
                        let _ = gpu.polygon(p);
                    }
                }
                self.shapes.clear();
                return;
            }
            if m == 2 {
                for s in &mut self.shapes {
                    s.ol = false;
                }
            }
            if m == 3 {
                self.shapes.retain(|s| !matches!(s.kind, Kind::Poly(_)));
            }
            if m == 4 {
                self.shapes.retain(|s| !s.add);
            }
            if m == 5 {
                // count: ellipses, lines, polys, rects, glows, outlined
                let mut c = COUNTS.lock().unwrap();
                for s in &self.shapes {
                    let i = if s.add { 4 } else { match s.kind { Kind::Ell { .. } => 0, Kind::Line { .. } => 1, Kind::Poly(_) => 2, Kind::Rect { .. } => 3 } };
                    c[i] += 1;
                    if s.ol && !s.add {
                        c[5] += 1;
                    }
                }
                c[6] += 1;
                self.shapes.clear();
                return;
            }
        }
        if self.shapes.is_empty() {
            return;
        }
        let dc = &gpu.dc;
        let br = &gpu.brush;
        self.geos.clear();
        for s in &self.shapes {
            self.geos.push(match &s.kind {
                Kind::Poly(p) => gpu.polygon(p).ok(),
                _ => None,
            });
        }
        let (o, ink) = match self.halo {
            Some((col, w)) => (self.line + w, col),
            None => (self.line, self.ink),
        };
        let halo = self.halo.is_some();
        unsafe {
            dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            #[cfg(test)]
            if BENCH.load(std::sync::atomic::Ordering::Relaxed) == 6 {
                dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            }
            // Ellipses and lines go out as sprites (see `Gpu::queue_ellipse`): the whole
            // figure's handed over at once, then drawn in as few runs as its order allows.
            // Outlines are all one colour, so their order doesn't matter and anything
            // that isn't a sprite can go first.
            let mut slow_outline = Vec::new();
            for (i, s) in self.shapes.iter().enumerate() {
                if !s.ol || s.add {
                    continue;
                }
                let c = gfx::color(ink[0], ink[1], ink[2], ink[3] * s.col[3].min(1.0).max(if halo { 1.0 } else { 0.0 }));
                let queued = match &s.kind {
                    Kind::Ell { m, rx, ry, k } => gpu.queue_ellipse(m, *rx + o * k, *ry + o * k, c),
                    Kind::Line { a, b, w } => gpu.queue_line(*a, *b, w + 2.0 * o, c),
                    Kind::Rect { m, x, y, w, h, r, k } => {
                        let e = o * k;
                        let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
                        gpu.queue_rect(m, x - e, y - e, w + 2.0 * e, h + 2.0 * e, r + e, c)
                    }
                    _ => false,
                };
                if !queued {
                    slow_outline.push((i, c));
                }
            }
            // fills keep their order: anything that isn't a sprite splits the run
            let mut slow_fill = Vec::new();
            for (i, s) in self.shapes.iter().enumerate() {
                if s.add || halo {
                    continue;
                }
                let c = gfx::color(s.col[0], s.col[1], s.col[2], s.col[3]);
                if !queue(gpu, &s.kind, c) {
                    slow_fill.push((i, c, gpu.queued()));
                }
            }
            // brush colours are straight alpha (Direct2D premultiplies them itself),
            // so the light adds its colour times its strength (kept soft: it also lays a
            // little cover over what's behind). Added light is the same in any order.
            let lit = gpu.queued();
            let mut slow_glow = Vec::new();
            for (i, s) in self.shapes.iter().enumerate() {
                if s.add && !halo {
                    let c = gfx::color(s.col[0], s.col[1], s.col[2], s.col[3] * 0.55);
                    if !queue(gpu, &s.kind, c) {
                        slow_glow.push((i, c));
                    }
                }
            }
            let end = gpu.queued();
            gpu.send_queued();

            for &(i, c) in &slow_outline {
                br.SetColor(&c);
                match &self.shapes[i].kind {
                    Kind::Ell { m, rx, ry, k } => gpu.fill_ellipse(m, *rx + o * k, *ry + o * k, 8.0, br),
                    Kind::Line { a, b, w } => gpu.draw_line(*a, *b, w + 2.0 * o, br),
                    Kind::Poly(_) => {
                        if let Some(g) = &self.geos[i] {
                            dc.SetTransform(&gfx::identity());
                            dc.DrawGeometry(g, br, 2.0 * o, &gpu.round);
                        }
                    }
                    Kind::Rect { m, x, y, w, h, r, k } => {
                        dc.SetTransform(m);
                        let e = o * k;
                        dc.FillRoundedRectangle(&rrect(x - e, y - e, w + 2.0 * e, h + 2.0 * e, r + e), br);
                    }
                }
            }
            let mut from = 0;
            for &(i, c, at) in &slow_fill {
                gpu.draw_queued(from, at);
                from = at;
                br.SetColor(&c);
                fill(dc, br, gpu, &self.shapes[i].kind, self.geos[i].as_ref(), 8.0);
            }
            gpu.draw_queued(from, lit);
            if lit < end || !slow_glow.is_empty() {
                dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
                gpu.draw_queued(lit, end);
                for &(i, c) in &slow_glow {
                    br.SetColor(&c);
                    // glows pulse through endless sizes: never worth tessellating ahead
                    fill(dc, br, gpu, &self.shapes[i].kind, self.geos[i].as_ref(), 0.0);
                }
                dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            }
            gpu.clear_queued();
            dc.SetTransform(&gfx::identity());
        }
        self.shapes.clear();
    }
}

/// Queue an ellipse or line as a sprite; false if it has to be drawn another way.
fn queue(gpu: &Gpu, k: &Kind, c: D2D1_COLOR_F) -> bool {
    match k {
        Kind::Ell { m, rx, ry, .. } => gpu.queue_ellipse(m, *rx, *ry, c),
        Kind::Line { a, b, w } => gpu.queue_line(*a, *b, *w, c),
        Kind::Rect { m, x, y, w, h, r, .. } => gpu.queue_rect(m, *x, *y, *w, *h, *r, c),
        _ => false,
    }
}

unsafe fn fill(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, gpu: &Gpu, k: &Kind, geo: Option<&ID2D1PathGeometry>, steps: f32) {
    match k {
        Kind::Ell { m, rx, ry, .. } => gpu.fill_ellipse(m, *rx, *ry, steps, br),
        Kind::Line { a, b, w } => gpu.draw_line(*a, *b, *w, br),
        Kind::Poly(_) => {
            if let Some(g) = geo {
                dc.SetTransform(&gfx::identity());
                dc.FillGeometry(g, br, None);
            }
        }
        Kind::Rect { m, x, y, w, h, r, .. } => {
            dc.SetTransform(m);
            dc.FillRoundedRectangle(&rrect(*x, *y, *w, *h, *r), br);
        }
    }
}

fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> D2D1_ROUNDED_RECT {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, radiusX: r, radiusY: r }
}

/// A critically damped spring toward a moving target; frame-rate independent.
#[derive(Clone, Copy, Default, Debug)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
}

impl Spring {
    pub fn new(x: f32) -> Spring {
        Spring { x, v: 0.0 }
    }
    /// `w` is stiffness (rad/s), `z` damping ratio (1 = no overshoot, < 1 bouncy).
    pub fn step(&mut self, target: f32, w: f32, z: f32, dt: f32) -> f32 {
        // substeps keep stiff springs stable at low frame rates
        let n = ((dt * w / 0.25).ceil() as usize).clamp(1, 16);
        let h = dt / n as f32;
        for _ in 0..n {
            let a = w * w * (target - self.x) - 2.0 * z * w * self.v;
            self.v += a * h;
            self.x += self.v * h;
        }
        self.x
    }
    pub fn kick(&mut self, v: f32) {
        self.v += v;
    }
}

pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Overshooting ease for things popping into place (0 -> 1, peaks a little above 1).
pub fn pop(t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let c = 2.2;
    let u = t - 1.0;
    1.0 + (c + 1.0) * u * u * u + c * u * u
}
