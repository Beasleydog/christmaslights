//! CPU-side generation of the bulb artwork. Everything is computed once per
//! (style, size, DPI, wire colour) combination and uploaded to the GPU, so each
//! frame only blits a handful of tiny textures per bulb.
//!
//! Local sprite frame: origin = where the socket clips onto the wire,
//! +y points away from the wire (down the length of the bulb).

use crate::config::BulbStyle;

/// Premultiplied BGRA image positioned in local bulb space.
pub struct Img {
    pub w: u32,
    pub h: u32,
    /// Local coordinate of the image's top-left corner.
    pub ox: f32,
    pub oy: f32,
    pub px: Vec<u8>,
}

impl Img {
    fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Img {
        let ox = x0.floor() - 1.0;
        let oy = y0.floor() - 1.0;
        let w = ((x1.ceil() + 1.0) - ox).max(1.0) as u32;
        let h = ((y1.ceil() + 1.0) - oy).max(1.0) as u32;
        Img { w, h, ox, oy, px: vec![0; (w * h * 4) as usize] }
    }
    /// Store premultiplied rgba (each 0..1).
    fn put(&mut self, x: u32, y: u32, r: f32, g: f32, b: f32, a: f32) {
        let i = ((y * self.w + x) * 4) as usize;
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        self.px[i] = q(b);
        self.px[i + 1] = q(g);
        self.px[i + 2] = q(r);
        self.px[i + 3] = q(a);
    }
    fn each(&mut self, mut f: impl FnMut(f32, f32) -> [f32; 4]) {
        for y in 0..self.h {
            for x in 0..self.w {
                let lx = self.ox + x as f32 + 0.5;
                let ly = self.oy + y as f32 + 0.5;
                let [r, g, b, a] = f(lx, ly);
                self.put(x, y, r, g, b, a);
            }
        }
    }
}

pub struct SpriteSet {
    /// White alpha mask of the halo, tinted per bulb at draw time.
    pub glow: Img,
    /// White alpha mask of the glass, tinted per bulb.
    pub body: Img,
    /// Hot white filament core (opacity = intensity).
    pub core: Img,
    /// Glass shading: rim darkening + specular highlights.
    pub shade: Img,
    /// Plastic socket in the wire colour.
    pub socket: Img,
    /// Shading with the socket on top, pre-composited: both always draw at full opacity.
    pub top: Img,
    /// Furthest extent of the art (incl. glow) along +y, in px.
    pub reach: f32,
    /// Half-width of the glow, used for strip sizing.
    pub glow_radius: f32,
    /// Four-point star glint centred on (0,0), white alpha mask (additive).
    pub star: Img,
    /// Centre (along +y) and half extents of the glass, for placing sparkles.
    pub glass_c: f32,
    pub glass_rx: f32,
    pub glass_ry: f32,
}

#[derive(Clone, Copy)]
struct Shape {
    style: BulbStyle,
    u: f32,
    y0: f32,   // body start (tucked under the socket)
    ym: f32,   // widest point
    yt: f32,   // far tip
    r: f32,    // max half width
    neck: f32, // half width at the neck
    yc: f32,   // filament centre
}

impl Shape {
    fn new(style: BulbStyle, u: f32) -> (Shape, f32, f32) {
        // returns shape, socket half width, socket length
        match style {
            BulbStyle::Classic => {
                let sl = 10.0 * u;
                let y0 = sl - 1.6 * u;
                (
                    Shape { style, u, y0, ym: y0 + 7.4 * u, yt: y0 + 22.0 * u, r: 7.0 * u, neck: 3.3 * u, yc: y0 + 9.0 * u },
                    4.0 * u,
                    sl,
                )
            }
            BulbStyle::Mini => {
                let sl = 8.0 * u;
                let y0 = sl - 1.4 * u;
                (
                    Shape { style, u, y0, ym: y0 + 8.4 * u, yt: y0 + 17.5 * u, r: 4.1 * u, neck: 2.6 * u, yc: y0 + 8.0 * u },
                    3.0 * u,
                    sl,
                )
            }
            BulbStyle::Globe => {
                let sl = 9.0 * u;
                let y0 = sl - 1.5 * u;
                (
                    Shape { style, u, y0, ym: y0 + 8.2 * u, yt: y0 + 16.4 * u, r: 7.6 * u, neck: 3.0 * u, yc: y0 + 8.2 * u },
                    3.8 * u,
                    sl,
                )
            }
        }
    }

    /// Half width of the glass at local y (0 outside the bulb).
    fn hw(&self, y: f32) -> f32 {
        if y < self.y0 || y > self.yt {
            return 0.0;
        }
        match self.style {
            BulbStyle::Classic => {
                if y <= self.ym {
                    let dy = self.ym - y;
                    let w = (self.r * self.r - dy * dy).max(0.0).sqrt();
                    w.max(self.neck)
                } else {
                    // Rounded shoulder tapering to the classic C9 point.
                    let t = (y - self.ym) / (self.yt - self.ym);
                    self.r * (1.0 - t.powf(1.7)).max(0.0).powf(0.62) * (1.0 - 0.32 * t)
                }
            }
            BulbStyle::Mini => {
                let ry = (self.yt - self.y0) * 0.5;
                let c = self.y0 + ry;
                let t = ((y - c) / ry).clamp(-1.0, 1.0);
                let mut w = self.r * (1.0 - t * t).max(0.0).sqrt();
                if t > 0.0 {
                    w *= 1.0 - 0.22 * t;
                }
                if y < c {
                    w = w.max(self.neck);
                }
                w
            }
            BulbStyle::Globe => {
                let dy = y - self.ym;
                let w = (self.r * self.r - dy * dy).max(0.0).sqrt();
                if y < self.ym { w.max(self.neck) } else { w }
            }
        }
    }

    fn inside(&self, x: f32, y: f32) -> bool {
        x.abs() <= self.hw(y)
    }

    /// 4x4 supersampled coverage of the pixel centred at (x, y).
    fn coverage(&self, x: f32, y: f32) -> f32 {
        let mut n = 0;
        for j in 0..4 {
            for i in 0..4 {
                let sx = x - 0.5 + (i as f32 + 0.5) / 4.0;
                let sy = y - 0.5 + (j as f32 + 0.5) / 4.0;
                if self.inside(sx, sy) {
                    n += 1;
                }
            }
        }
        n as f32 / 16.0
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Overlapping circles along the bulb's axis, from the socket end of the glass to the tip.
pub fn bulb_contact(style: BulbStyle, u: f32) -> [(f32, f32); 3] {
    let (shape, _, _) = Shape::new(style, u);
    let tip_radius = shape.r * 0.55;
    [
        (shape.y0 + shape.neck, shape.neck),
        (shape.ym, shape.r),
        (shape.yt - tip_radius, tip_radius),
    ]
}

/// `u` = physical pixels per design unit (bulb_size * dpi_scale).
pub fn build(style: BulbStyle, u: f32, wire: [f32; 3]) -> SpriteSet {
    let (s, shw, sl) = Shape::new(style, u);

    // ---- glass body mask -------------------------------------------------
    let mut body = Img::new(-s.r, s.y0, s.r, s.yt);
    body.each(|x, y| {
        let c = s.coverage(x, y);
        [c, c, c, c]
    });

    // ---- filament core ---------------------------------------------------
    let core_rx = s.r * 0.78;
    let core_ry = (s.yt - s.y0) * 0.36;
    let mut core = Img::new(-s.r, s.y0, s.r, s.yt);
    core.each(|x, y| {
        let c = s.coverage(x, y);
        if c <= 0.0 {
            return [0.0; 4];
        }
        let dx = x / core_rx;
        let dy = (y - s.yc) / core_ry;
        let d2 = dx * dx + dy * dy;
        // Bright pinpoint + wide soft bloom inside the glass.
        let a = c * (0.55 * (-d2 * 1.4).exp() + 0.45 * (-d2 * 9.0).exp());
        [a, a, a, a]
    });

    // ---- glass shading (rim + specular) ------------------------------------
    let mut shade = Img::new(-s.r, s.y0, s.r, s.yt);
    let spec_x = -0.42 * s.r;
    let spec_y = s.ym - 0.25 * s.r;
    let glint_x = 0.40 * s.r;
    let glint_y = s.yc + 0.55 * s.r;
    shade.each(|x, y| {
        let c = s.coverage(x, y);
        if c <= 0.0 {
            return [0.0; 4];
        }
        let w = s.hw(y).max(0.001);
        let e = (x.abs() / w).min(1.0);
        // Darker towards the edge of the glass so it reads as a rounded volume.
        let tip = smoothstep(s.yt - 3.0 * u, s.yt, y);
        let rim = 0.30 * e.powi(4) + 0.18 * tip;
        // Long soft window reflection on the upper-left shoulder.
        let sx = (x - spec_x) / (0.17 * s.r);
        let sy = (y - spec_y) / (0.48 * s.r);
        let spec = 0.70 * (-(sx * sx + sy * sy) * 2.0).exp();
        // Little secondary glint lower right.
        let gx = (x - glint_x) / (0.10 * s.r);
        let gy = (y - glint_y) / (0.16 * s.r);
        let glint = 0.32 * (-(gx * gx + gy * gy) * 2.0).exp();
        let hl = (spec + glint).min(1.0);
        // white highlight over black rim (premultiplied "over")
        let a = hl + rim * (1.0 - hl);
        [hl * c, hl * c, hl * c, a * c]
    });

    // ---- socket ------------------------------------------------------------
    let top = -1.2 * u;
    let mut socket = Img::new(-shw - u, top, shw + u, sl);
    let corner = 1.4 * u;
    socket.each(|x, y| {
        // supersample the rounded, slightly tapered outline
        let mut cov = 0.0;
        for j in 0..4 {
            for i in 0..4 {
                let sx = x - 0.5 + (i as f32 + 0.5) / 4.0;
                let sy = y - 0.5 + (j as f32 + 0.5) / 4.0;
                if sy < top || sy > sl {
                    continue;
                }
                let t = ((sy - top) / (sl - top)).clamp(0.0, 1.0);
                let hw = shw * (0.80 + 0.20 * t);
                let mut inside = sx.abs() <= hw;
                // round the top corners
                if inside && sy < top + corner {
                    let cx = hw - corner;
                    if sx.abs() > cx {
                        let dx = sx.abs() - cx;
                        let dy = top + corner - sy;
                        inside = dx * dx + dy * dy <= corner * corner;
                    }
                }
                if inside {
                    cov += 1.0 / 16.0;
                }
            }
        }
        if cov <= 0.0 {
            return [0.0; 4];
        }
        let t = ((y - top) / (sl - top)).clamp(0.0, 1.0);
        let hw = shw * (0.80 + 0.20 * t);
        let nx = (x / hw).clamp(-1.0, 1.0);
        // cylindrical lighting from the upper left
        let cyl = (1.0 - nx * nx).max(0.0).sqrt();
        let mut l = 0.45 + 0.65 * cyl;
        l += 0.85 * (-((nx + 0.38) / 0.16).powi(2)).exp();
        // moulded ridges
        for &ry in &[0.34f32, 0.52, 0.70] {
            let d = (t - ry) / 0.025;
            l *= 1.0 - 0.28 * (-d * d).exp();
        }
        // dark lip where the glass meets the plastic
        l *= 1.0 - 0.35 * smoothstep(0.86, 1.0, t);
        let lift = 0.06; // so black wire still shows its highlights
        let r = (wire[0] * l + lift * l * 0.6).min(1.0);
        let g = (wire[1] * l + lift * l * 0.6).min(1.0);
        let b = (wire[2] * l + lift * l * 0.6).min(1.0);
        [r * cov, g * cov, b * cov, cov]
    });

    // ---- halo --------------------------------------------------------------
    let gr = match style {
        BulbStyle::Mini => 26.0 * u,
        _ => 36.0 * u,
    };
    let s1 = gr * 0.16;
    let s2 = gr * 0.42;
    let mut glow = Img::new(-gr, s.yc - gr, gr, s.yc + gr);
    glow.each(|x, y| {
        let dx = x;
        let dy = (y - s.yc) * 0.92;
        let r = (dx * dx + dy * dy).sqrt();
        if r >= gr {
            return [0.0; 4];
        }
        let fade = (1.0 - (r / gr).powi(2)).powi(2);
        let a = (0.75 * (-(r / s1).powi(2)).exp() + 0.45 * (-(r / s2).powi(2)).exp()).min(1.0) * fade;
        [a, a, a, a]
    });

    // ---- sparkle star -------------------------------------------------------
    let sr = match style {
        BulbStyle::Mini => 12.0 * u,
        _ => 15.0 * u,
    };
    let mut star = Img::new(-sr, -sr, sr, sr);
    let thick = (0.06 * sr).max(0.9);
    star.each(|x, y| {
        let r = (x * x + y * y).sqrt() / sr;
        if r >= 1.0 {
            return [0.0; 4];
        }
        // a ray along `a`, thinning toward its tip; `len` is its share of the radius
        let ray = |a: f32, b: f32, len: f32| {
            let t = (a.abs() / (sr * len)).min(1.0);
            let w = thick * (1.0 - t).max(0.12);
            (-(b / w).powi(2)).exp() * (1.0 - t).powi(2)
        };
        let cross = ray(x, y, 1.0).max(ray(y, x, 1.0));
        let (d1, d2) = ((x + y) * 0.7071, (x - y) * 0.7071);
        let diag = ray(d1, d2, 0.45).max(ray(d2, d1, 0.45));
        let core = (-(r / 0.13).powi(2)).exp();
        let bloom = 0.45 * (-(r / 0.32).powi(2)).exp();
        let a = ((core + 1.2 * cross + 0.6 * diag + bloom).min(1.0)) * (1.0 - r * r);
        [a, a, a, a]
    });

    SpriteSet {
        star,
        glass_c: (s.y0 + s.yt) * 0.5,
        glass_rx: s.r,
        glass_ry: (s.yt - s.y0) * 0.5,
        reach: (s.yc + gr * 0.75).max(s.yt + 2.0 * u),
        glow_radius: gr,
        glow,
        body,
        core,
        top: over(&shade, &socket),
        shade,
        socket,
    }
}

/// `b` composited over `a` (premultiplied), on the union of their frames.
fn over(a: &Img, b: &Img) -> Img {
    let x0 = a.ox.min(b.ox);
    let y0 = a.oy.min(b.oy);
    let x1 = (a.ox + a.w as f32).max(b.ox + b.w as f32);
    let y1 = (a.oy + a.h as f32).max(b.oy + b.h as f32);
    let (w, h) = ((x1 - x0).round() as u32, (y1 - y0).round() as u32);
    let mut out = Img { w, h, ox: x0, oy: y0, px: vec![0; (w * h * 4) as usize] };
    for src in [a, b] {
        let (dx, dy) = ((src.ox - x0).round() as u32, (src.oy - y0).round() as u32);
        for y in 0..src.h {
            for x in 0..src.w {
                let si = ((y * src.w + x) * 4) as usize;
                let di = (((y + dy) * w + x + dx) * 4) as usize;
                let sa = src.px[si + 3] as u32;
                for k in 0..4 {
                    let d = out.px[di + k] as u32;
                    out.px[di + k] = (src.px[si + k] as u32 + (d * (255 - sa) + 127) / 255).min(255) as u8;
                }
            }
        }
    }
    out
}

/// Small RGBA (straight alpha) render of a lit bulb, used for window icons.
pub fn icon_rgba(size: u32, color: [f32; 3]) -> Vec<u8> {
    // Design the bulb to fill the icon: classic bulb is ~32u tall incl. socket.
    let u = size as f32 / 34.0;
    let set = build(BulbStyle::Classic, u, [0.12, 0.25, 0.14]);
    let mut out = vec![0f32; (size * size * 4) as usize];
    // place local origin at the top centre, tilted a touch
    let cx = size as f32 * 0.5;
    let cy = size as f32 * 0.06;
    let comp = |out: &mut Vec<f32>, img: &Img, tint: Option<[f32; 4]>| {
        for y in 0..img.h {
            for x in 0..img.w {
                let i = ((y * img.w + x) * 4) as usize;
                let (b, g, r, a) = (
                    img.px[i] as f32 / 255.0,
                    img.px[i + 1] as f32 / 255.0,
                    img.px[i + 2] as f32 / 255.0,
                    img.px[i + 3] as f32 / 255.0,
                );
                let (r, g, b, a) = match tint {
                    Some(t) => (t[0] * a * t[3], t[1] * a * t[3], t[2] * a * t[3], a * t[3]),
                    None => (r, g, b, a),
                };
                let px = (img.ox + x as f32 + cx) as i32;
                let py = (img.oy + y as f32 + cy) as i32;
                if px < 0 || py < 0 || px >= size as i32 || py >= size as i32 {
                    continue;
                }
                let o = ((py as u32 * size + px as u32) * 4) as usize;
                out[o] = r + out[o] * (1.0 - a);
                out[o + 1] = g + out[o + 1] * (1.0 - a);
                out[o + 2] = b + out[o + 2] * (1.0 - a);
                out[o + 3] = a + out[o + 3] * (1.0 - a);
            }
        }
    };
    comp(&mut out, &set.body, Some([color[0], color[1], color[2], 1.0]));
    comp(&mut out, &set.core, Some([1.0, 1.0, 1.0, 0.8]));
    comp(&mut out, &set.shade, None);
    comp(&mut out, &set.socket, None);
    out.chunks(4)
        .flat_map(|p| {
            let a = p[3].clamp(0.0, 1.0);
            let un = |v: f32| if a > 0.0 { ((v / a).clamp(0.0, 1.0) * 255.0) as u8 } else { 0 };
            [un(p[0]), un(p[1]), un(p[2]), (a * 255.0) as u8]
        })
        .collect()
}
