//! Pictures for the settings window's Yard page: each of the advent finds, drawn with
//! the yard's own art (Direct2D, offscreen) and handed over as plain pixels. Anything
//! not found yet gets a soft grey, blurred shadow instead.

use crate::advent::Find;
use crate::critter;
use crate::decor;
#[cfg(test)]
use crate::{critter::Breed, decor::Deco};
use crate::gfx::{self, Gpu};
use crate::ink::{hex, Ink, Rgba, Xf};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// A square picture, premultiplied RGBA, `size` x `size`.
pub struct Pic {
    pub size: u32,
    pub rgba: Vec<u8>,
}

pub struct Painter {
    gpu: Gpu,
    ink: Ink,
    palette: Vec<Rgba>,
}

impl Painter {
    pub fn new(palette: &[[u8; 3]]) -> Option<Painter> {
        let gpu = Gpu::new().ok()?;
        let mut palette: Vec<Rgba> = palette.iter().map(|&c| crate::ink::rgb8(c)).collect();
        if palette.is_empty() {
            palette = vec![hex(0xc23a2f), hex(0x2f8f5b), hex(0xe3b34c), hex(0x2446a8)];
        }
        Some(Painter { gpu, ink: Ink::new(), palette })
    }

    /// One of the advent finds standing still (with its idle motion at time `t`),
    /// fitted snugly into the square by where its ink actually lands.
    pub fn find(&mut self, size: u32, find: Find, t: f32) -> Option<Pic> {
        let bounds = self.find_bounds(find)?;
        self.find_in(size, find, t, bounds, 0.9)
    }

    /// Where a find's ink lands standing still, in sketch units around its feet:
    /// (left, top, right, bottom). Measure once, then draw any frame with `find_in`.
    pub fn find_bounds(&mut self, find: Find) -> Option<[f32; 4]> {
        const PROBE: u32 = 256;
        let (px0, k0) = (PROBE as f32, PROBE as f32 / 240.0);
        let (ox, oy) = (px0 * 0.5, px0 * 0.75);
        let pal = self.palette.clone();
        let probe = self.draw(PROBE, |ink, gpu| paint_find(ink, gpu, find, 0.0, &pal, Xf { x: ox, y: oy, a: k0, d: k0, ..Xf::ID }, k0))?;
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        let n = PROBE as usize;
        for y in 0..n {
            for x in 0..n {
                if probe.rgba[(y * n + x) * 4 + 3] > 10 {
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    y0 = y0.min(y);
                    y1 = y1.max(y);
                }
            }
        }
        if x0 > x1 {
            return None;
        }
        Some([(x0 as f32 - ox) / k0, (y0 as f32 - oy) / k0, (x1 as f32 + 1.0 - ox) / k0, (y1 as f32 + 1.0 - oy) / k0])
    }

    /// A find at time `t`, its `bounds` (from `find_bounds`) filling `fill` of the square.
    pub fn find_in(&mut self, size: u32, find: Find, t: f32, b: [f32; 4], fill: f32) -> Option<Pic> {
        let px = size as f32;
        let k = (px * fill / (b[2] - b[0])).min(px * fill / (b[3] - b[1]));
        let root = Xf { x: px * 0.5 - (b[0] + b[2]) * 0.5 * k, y: px * 0.5 - (b[1] + b[3]) * 0.5 * k, a: k, d: k, ..Xf::ID };
        let pal = self.palette.clone();
        self.draw(size, |ink, gpu| paint_find(ink, gpu, find, t, &pal, root, k))
    }

    /// A thing in pose `p`, lifted `up` sketch units off the ground; `room` leaves
    /// headroom for hopping.
    #[cfg(test)]
    pub fn thing(&mut self, size: u32, d: Deco, p: &decor::Pose, up: f32, room: bool) -> Option<Pic> {
        let px = size as f32;
        let (hw, h) = decor::fit(d);
        let h = if room { h * 1.4 } else { h };
        let k = (px * 0.9 / (hw * 2.0)).min(px * 0.88 / h);
        let pal = self.palette.clone();
        let p = *p;
        self.draw(size, |ink, gpu| {
            let root = Xf { x: px * 0.5, y: px * 0.5 + h * k * 0.5 - up * k, a: k, d: k, ..Xf::ID };
            ink.begin(root, hex(0x24170f), k * 0.9, 1.0);
            decor::draw(ink, gpu, d, &p, &pal);
        })
    }

    /// An animal in pose `p`, lifted `up` units.
    #[cfg(test)]
    pub fn pet(&mut self, size: u32, breed: Breed, p: &critter::Pose, up: f32) -> Option<Pic> {
        let px = size as f32;
        let (len, tall) = match breed {
            _ if breed.is_dog() => (breed.half_len() * 2.0 + 20.0, breed.height() * 1.1),
            Breed::Moose => (breed.half_len() * 2.0 + 36.0, breed.height() * 1.25),
            _ => (breed.half_len() * 2.0 + 30.0, breed.height() * 1.25),
        };
        let tall = tall * 1.2;
        let k = (px * 0.9 / len).min(px * 0.86 / tall);
        let p = *p;
        self.draw(size, |ink, gpu| {
            let root = Xf { x: px * 0.46, y: px * 0.5 + tall * k * 0.46 - up * k, a: k, d: k, ..Xf::ID };
            ink.begin(root, hex(0x24170f), k * 0.9, 1.0);
            critter::draw(ink, gpu, breed, &p, false);
        })
    }

    fn draw(&mut self, size: u32, f: impl FnOnce(&mut Ink, &Gpu)) -> Option<Pic> {
        let gpu = &self.gpu;
        let target = gpu.target_bitmap(size, size).ok()?;
        unsafe {
            gpu.dc.SetTarget(&target);
            gpu.dc.BeginDraw();
            gpu.dc.Clear(Some(&gfx::color(0.0, 0.0, 0.0, 0.0)));
            f(&mut self.ink, gpu);
            gpu.dc.SetTransform(&gfx::identity());
            gpu.dc.EndDraw(None, None).ok()?;
            gpu.dc.SetTarget(None);
            // copy into a bitmap the CPU can read
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let read = gpu.dc.CreateBitmap(D2D_SIZE_U { width: size, height: size }, None, 0, &props).ok()?;
            read.CopyFromBitmap(None, &target, None).ok()?;
            let map = read.Map(D2D1_MAP_OPTIONS_READ).ok()?;
            let mut rgba = vec![0u8; (size * size * 4) as usize];
            for y in 0..size as usize {
                let row = std::slice::from_raw_parts(map.bits.add(y * map.pitch as usize), size as usize * 4);
                for x in 0..size as usize {
                    let (b, g, r, a) = (row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]);
                    let o = (y * size as usize + x) * 4;
                    rgba[o..o + 4].copy_from_slice(&[r, g, b, a]);
                }
            }
            let _ = read.Unmap();
            Some(Pic { size, rgba })
        }
    }
}

/// A find drawn with its feet at `root`'s origin, `k` px to the sketch unit.
fn paint_find(ink: &mut Ink, gpu: &Gpu, find: Find, t: f32, pal: &[Rgba], root: Xf, k: f32) {
    // outlines grow with the picture, but slower, so big ones don't look chunky
    let line = 0.95 * k.sqrt();
    match find {
        Find::Thing(d) => {
            ink.begin(root, hex(0x24170f), line, 1.0);
            decor::draw(ink, gpu, d, &decor::Pose { t, ..decor::Pose::still(17) }, pal);
        }
        Find::Pet(b) => {
            ink.begin(root, hex(0x24170f), line, 1.0);
            let blink = (t * 0.6).fract() < 0.04;
            critter::draw(ink, gpu, b, &critter::Pose { blink, seed: 11, look: -0.05, t, ..Default::default() }, false);
        }
        Find::Snowman => {
            let (r, parts) = crate::snowman::from_gift(7);
            ink.begin(root, hex(crate::snowman::INK), line, 1.0);
            let blink = (t * 0.5).fract() < 0.04;
            crate::snowman::draw(ink, gpu, r, &parts, &crate::snowman::Pose { t, born: 1.0, twinkle: 1.0, blink, ..Default::default() }, pal);
        }
    }
}

/// How the Yard page hides what isn't found yet, as (blur reach, grey, strength):
/// a soft smudge with no telling shape, fainter still when its day hasn't come.
pub const UNFOUND: (f32, u8, f32) = (0.14, 100, 1.15);
pub const LOCKED: (f32, u8, f32) = (0.18, 118, 0.8);

/// A find drawn `px` across the way the Yard page shows it unfound (`UNFOUND` or
/// `LOCKED`): smaller, so it comes back about `px` with the blur's padding.
pub fn hidden(painter: &mut Painter, px: u32, find: Find, how: (f32, u8, f32)) -> Option<Pic> {
    let (soft, grey, strength) = how;
    let inner = (px as f32 / (1.0 + 5.0 * soft)).round() as u32;
    Some(shadow(&painter.find(inner, find, 0.0)?, grey, strength, soft))
}

/// How much room `shadow` adds round each side of a picture `size` across.
pub fn shadow_pad(size: u32, soft: f32) -> u32 {
    (blur_radius(size, soft) * 5 / 2) as u32
}

fn blur_radius(size: u32, soft: f32) -> usize {
    ((size as f32 * soft) as usize).max(1)
}

/// The same picture as a soft grey shadow: just its shape, blurred by `soft` (the
/// blur's reach as a share of the picture's width). It comes back `shadow_pad` bigger
/// on every side, so the blur fades out instead of running into the edges.
pub fn shadow(p: &Pic, grey: u8, strength: f32, soft: f32) -> Pic {
    let rad = blur_radius(p.size, soft);
    let pad = shadow_pad(p.size, soft) as usize;
    let m = p.size as usize;
    let n = m + 2 * pad;
    let mut a = vec![0.0f32; n * n];
    for y in 0..m {
        for x in 0..m {
            a[(y + pad) * n + x + pad] = p.rgba[(y * m + x) * 4 + 3] as f32 / 255.0;
        }
    }
    // a few box blurs make a smooth, soft (near Gaussian) edge
    for _ in 0..3 {
        a = blur_rows(&a, n, rad);
        a = transpose(&blur_rows(&transpose(&a, n), n, rad), n);
    }
    let mut rgba = vec![0u8; n * n * 4];
    for i in 0..n * n {
        let al = (a[i] * strength).clamp(0.0, 1.0);
        let v = (grey as f32 * al) as u8;
        rgba[i * 4..i * 4 + 4].copy_from_slice(&[v, v, v, (al * 255.0) as u8]);
    }
    Pic { size: n as u32, rgba }
}

fn blur_rows(a: &[f32], n: usize, r: usize) -> Vec<f32> {
    let mut out = vec![0.0; n * n];
    let w = (2 * r + 1) as f32;
    for y in 0..n {
        let row = &a[y * n..y * n + n];
        // nothing past the edges
        let mut acc: f32 = row[..=r.min(n - 1)].iter().sum();
        for x in 0..n {
            out[y * n + x] = acc / w;
            if x + r + 1 < n {
                acc += row[x + r + 1];
            }
            if x >= r {
                acc -= row[x - r];
            }
        }
    }
    out
}

fn transpose(a: &[f32], n: usize) -> Vec<f32> {
    let mut out = vec![0.0; n * n];
    for y in 0..n {
        for x in 0..n {
            out[x * n + y] = a[y * n + x];
        }
    }
    out
}

/// The viewer's script for one find at time `t` (of a six-second loop): standing
/// about, moving the way it moves, then being clicked.
#[cfg(test)]
pub fn clip(size: u32, painter: &mut Painter, find: Find, t: f32) -> Option<Pic> {
    use std::f32::consts::PI;
    let smooth = |a: f32, b: f32, x: f32| crate::ink::smoothstep(a, b, x);
    match find {
        Find::Snowman => painter.find(size, find, t),
        Find::Thing(d) => {
            let mut p = decor::Pose { t, ..decor::Pose::still(17) };
            p.blink = (t * 0.7).fract() < 0.04;
            let mut up = 0.0;
            if d.hops() {
                if (1.2..3.6).contains(&t) {
                    let s = ((t - 1.2) / 0.48).fract();
                    if s < 0.7 {
                        let u = s / 0.7;
                        up = (u * PI).sin() * if d == Deco::Cardinal { 6.0 } else { 9.0 };
                        p.air = true;
                        p.climb = (u * PI).cos();
                    }
                } else if d == Deco::Cardinal && (3.6..5.0).contains(&t) {
                    p.air = true;
                    p.flying = true;
                    p.phase = t * 7.0;
                    up = (((t - 3.6) / 1.4) * PI).sin() * 10.0;
                }
                if t >= 5.0 {
                    p.poked = t - 5.0;
                }
            } else if d.walks() {
                let walking = smooth(0.8, 1.3, t) * (1.0 - smooth(3.6, 4.1, t));
                p.moving = walking;
                p.phase = (t - 0.8).max(0.0) * 1.6;
                if t >= 4.2 {
                    p.poked = t - 4.2;
                    p.wave = smooth(4.2, 4.6, t) * (1.0 - smooth(5.6, 6.0, t));
                }
            } else {
                if d == Deco::Menorah {
                    p.candles = (1.0 + t / 0.6).min(8.0) as u8;
                }
                if t >= 2.6 {
                    p.poked = t - 2.6;
                }
            }
            painter.thing(size, d, &p, up, d.moves())
        }
        Find::Pet(b) => {
            let mut p = critter::Pose { seed: 11, t, ..Default::default() };
            p.blink = (t * 0.7).fract() < 0.04;
            let stride = |run: f32| b.stride(run);
            let mut up = 0.0;
            if (1.2..3.4).contains(&t) {
                p.amp = smooth(1.2, 1.6, t).min(1.0 - smooth(3.0, 3.4, t));
                p.phase = (t - 1.2) * b.walk_speed() / stride(0.0);
            } else if (3.4..4.6).contains(&t) {
                p.amp = 1.0;
                p.run = smooth(3.4, 3.8, t) * (1.0 - smooth(4.3, 4.6, t));
                p.phase = (t - 3.4) * b.run_speed() * 0.8 / stride(1.0);
            } else if (4.6..5.4).contains(&t) {
                let u = (t - 4.6) / 0.8;
                p.leap = 1.0;
                p.climb = (u * PI).cos();
                up = (u * PI).sin() * 14.0;
            } else if t >= 5.4 {
                let k = smooth(5.4, 5.7, t);
                if b.is_dog() {
                    p.sit = k;
                } else {
                    p.graze = k;
                }
            }
            p.tail = if b.is_dog() { 0.3 * (t * 14.0).sin() } else { 0.0 };
            painter.pet(size, b, &p, up)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HL_VIEWER=dir: render every advent find's clip, frame by frame, for the viewer.
    #[test]
    fn render_the_viewer_frames() {
        let Some(dir) = std::env::var_os("HL_VIEWER") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Painter::new(&[[230, 60, 60], [60, 180, 90], [240, 190, 70], [70, 120, 230]]).expect("a Direct2D device");
        let (size, fps, secs) = (160u32, 15.0f32, 6.0f32);
        let n = (fps * secs) as usize;
        let mut index = String::new();
        for (day, item) in crate::advent::calendar(2026).iter().enumerate() {
            let mut out = Vec::with_capacity((size * size * 4) as usize * n);
            for f in 0..n {
                let pic = clip(size, &mut p, item.find, f as f32 / fps).expect("drawn");
                // straight alpha for the PNG
                for c in pic.rgba.chunks(4) {
                    let a = c[3] as f32 / 255.0;
                    let un = |v: u8| if a > 0.0 { ((v as f32 / a).min(255.0)) as u8 } else { 0 };
                    out.extend_from_slice(&[un(c[0]), un(c[1]), un(c[2]), c[3]]);
                }
            }
            std::fs::write(dir.join(format!("{}.rgba", item.key)), &out).unwrap();
            index.push_str(&format!("{}\t{}\t{}\n", day + 1, item.key, item.name));
        }
        std::fs::write(dir.join("index.tsv"), format!("{size}\t{n}\t{fps}\n{index}")).unwrap();
    }

    #[test]
    fn draws_every_find_and_its_shadow() {
        let mut p = Painter::new(&[[255, 60, 60], [80, 200, 255]]).expect("a Direct2D device");
        let ink = |pic: &Pic| pic.rgba.chunks(4).filter(|c| c[3] > 0).count();
        for item in crate::advent::all().chain(std::iter::once(&crate::advent::SNOWMAN)) {
            let pic = p.find(72, item.find, 0.0).expect("drawn");
            assert!(ink(&pic) > 200, "{} came out empty", item.key);
            assert!(ink(&shadow(&pic, 120, 0.5, 0.08)) > 200);
        }
        // HL_TILES=path: every find as the Yard page shows it, found / not yet / locked,
        // side by side (raw RGBA, premultiplied; 3 tiles across, one row per find)
        if let Some(path) = std::env::var_os("HL_TILES") {
            let px = 144u32;
            let mut out = Vec::new();
            for item in crate::advent::all() {
                let mut row: Vec<Pic> = vec![p.find(px, item.find, 0.0).unwrap()];
                for how in [UNFOUND, LOCKED] {
                    row.push(hidden(&mut p, px, item.find, how).unwrap());
                }
                for y in 0..px as usize {
                    for pic in &row {
                        let n = pic.size as usize;
                        for x in 0..px as usize {
                            // nearest sample, so every tile fills the same square
                            let (sx, sy) = (x * n / px as usize, y * n / px as usize);
                            out.extend_from_slice(&pic.rgba[(sy * n + sx) * 4..(sy * n + sx) * 4 + 4]);
                        }
                    }
                }
            }
            std::fs::write(path, out).unwrap();
        }
    }
}
