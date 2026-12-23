//! Pictures for the settings window's Yard page: each of the advent finds, drawn with
//! the yard's own art (Direct2D, offscreen) and handed over as plain pixels. Anything
//! not found yet gets a soft grey, blurred shadow instead.

use crate::advent::Find;
use crate::critter;
use crate::decor;
#[cfg(test)]
use crate::{critter::Breed, decor::Deco};
use crate::gfx::{self, Gpu};
use crate::gym;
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

#[derive(Clone, Copy, Default)]
pub struct Look {
    pub seed: Option<u32>,
    pub snowman: Option<([f32; 3], crate::snowman::Parts)>,
    /// Time into the item's existing click reaction.
    pub reaction: Option<f32>,
    /// bits of food pulled off it
    pub taken: u16,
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
        self.look_bounds(find, Look::default())
    }

    pub fn look_bounds(&mut self, find: Find, look: Look) -> Option<[f32; 4]> {
        const PROBE: u32 = 256;
        let (px0, k0) = (PROBE as f32, PROBE as f32 / 240.0);
        let (ox, oy) = (px0 * 0.5, px0 * 0.75);
        let pal = self.palette.clone();
        let probe = self.draw(PROBE, |ink, gpu| paint_look(ink, gpu, find, 0.0, &pal, Xf { x: ox, y: oy, a: k0, d: k0, ..Xf::ID }, look))?;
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
        self.look_in(size, find, t, b, fill, Look::default())
    }

    pub fn look_in(&mut self, size: u32, find: Find, t: f32, b: [f32; 4], fill: f32, look: Look) -> Option<Pic> {
        let px = size as f32;
        let k = (px * fill / (b[2] - b[0])).min(px * fill / (b[3] - b[1]));
        let root = Xf { x: px * 0.5 - (b[0] + b[2]) * 0.5 * k, y: px * 0.5 - (b[1] + b[3]) * 0.5 * k, a: k, d: k, ..Xf::ID };
        let pal = self.palette.clone();
        self.draw(size, |ink, gpu| paint_look(ink, gpu, find, t, &pal, root, look))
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

    /// The gym's room, `w` pixels wide, without what's being used in it. Comes with its height.
    pub fn gym_room(&mut self, w: u32, busy: Option<gym::Workout>, tilt: Option<(gym::Workout, f32)>) -> Option<(u32, Vec<u8>)> {
        let k = w as f32 / gym::ROOM.0;
        let h = gym_height(w);
        let pal = self.palette.clone();
        let root = Xf { x: w as f32 * 0.5, y: h as f32 - gym::FLOOR * k, a: k, d: k, ..Xf::ID };
        self.draw_in(w, h, |ink, gpu| gym::room(ink, gpu, root, busy, tilt, &pal)).map(|p| (h, p))
    }

    /// Whoever's in it, `t` seconds in: a picture the room's height and `gym_stage`
    /// wide, to go over the room about the workout's place.
    pub fn gym_stage(&mut self, w: u32, guest: &crate::yard::GymGuest, t: f32) -> Option<([u32; 2], Vec<u8>)> {
        let k = w as f32 / gym::ROOM.0;
        let (sw, h) = ((gym::STAGE * k).round() as u32, gym_height(w));
        let pal = std::mem::take(&mut self.palette);
        let root = Xf { x: sw as f32 * 0.5, y: h as f32 - gym::FLOOR * k, a: k, d: k, ..Xf::ID };
        let out = self.draw_in(sw, h, |ink, gpu| gym::stage(ink, gpu, root, &guest.who, guest.work, t, guest.from, guest.to, &pal));
        self.palette = pal;
        out.map(|p| ([sw, h], p))
    }

    fn draw(&mut self, size: u32, f: impl FnOnce(&mut Ink, &Gpu)) -> Option<Pic> {
        self.draw_in(size, size, f).map(|rgba| Pic { size, rgba })
    }

    fn draw_in(&mut self, w: u32, h: u32, f: impl FnOnce(&mut Ink, &Gpu)) -> Option<Vec<u8>> {
        let gpu = &self.gpu;
        let target = gpu.target_bitmap(w, h).ok()?;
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
            let read = gpu.dc.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &props).ok()?;
            read.CopyFromBitmap(None, &target, None).ok()?;
            let map = read.Map(D2D1_MAP_OPTIONS_READ).ok()?;
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            for (y, out) in rgba.chunks_exact_mut(w as usize * 4).enumerate() {
                let row = std::slice::from_raw_parts(map.bits.add(y * map.pitch as usize), w as usize * 4);
                for (o, i) in out.chunks_exact_mut(4).zip(row.chunks_exact(4)) {
                    o.copy_from_slice(&[i[2], i[1], i[0], i[3]]);
                }
            }
            let _ = read.Unmap();
            Some(rgba)
        }
    }
}

fn gym_height(w: u32) -> u32 {
    (w as f32 * gym::ROOM.1 / gym::ROOM.0).round() as u32
}

/// A find drawn with its feet at `root`'s origin, `k` px to the sketch unit.
#[cfg(test)]
fn paint_find(ink: &mut Ink, gpu: &Gpu, find: Find, t: f32, pal: &[Rgba], root: Xf) {
    paint_look(ink, gpu, find, t, pal, root, Look::default());
}

fn paint_look(ink: &mut Ink, gpu: &Gpu, find: Find, t: f32, pal: &[Rgba], root: Xf, look: Look) {
    // outlines grow with the picture, but slower, so big ones don't look chunky
    let line = 0.95 * root.a.sqrt();
    match find {
        Find::Thing(d) => {
            ink.begin(root, hex(0x24170f), line, 1.0);
            let mut pose = decor::Pose::still(look.seed.unwrap_or(17));
            pose.t = t;
            pose.taken = look.taken;
            if let Some(reaction) = look.reaction {
                pose.poked = reaction;
                pose.wave = crate::ink::smoothstep(0.0, 0.25, reaction)
                    * (1.0 - crate::ink::smoothstep(1.8, 2.5, reaction));
            }
            decor::draw(ink, gpu, d, &pose, pal);
        }
        Find::Pet(b) => {
            ink.begin(root, hex(0x24170f), line, 1.0);
            let blink = (t * 0.6).fract() < 0.04;
            let mut pose = critter::Pose { blink, seed: look.seed.unwrap_or(11), look: -0.05, t, ..Default::default() };
            if let Some(reaction) = look.reaction {
                let lift = crate::ink::smoothstep(0.0, 0.4, reaction)
                    * (1.0 - crate::ink::smoothstep(1.4, 2.2, reaction));
                pose.look -= 0.25 * lift;
                pose.tail = 0.35 * lift * (reaction * 16.0).sin();
            }
            critter::draw(ink, gpu, b, &pose, false);
        }
        Find::Snowman => {
            let (r, parts) = look.snowman.unwrap_or_else(|| crate::snowman::from_gift(7));
            ink.begin(root, hex(crate::snowman::INK), line, 1.0);
            let blink = (t * 0.5).fract() < 0.04;
            crate::snowman::draw(ink, gpu, r, &parts, &crate::snowman::Pose { t, born: 1.0, twinkle: 1.0, blink, ..Default::default() }, pal);
        }
    }
}

/// How the Yard page hides what isn't found yet, as (blur reach, grey, strength):
/// a soft smudge with no telling shape, fainter still when its day hasn't come.
pub const UNFOUND: (f32, u8, f32) = (0.14, 100, 1.15);
#[cfg(test)]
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
        let found: Vec<(usize, &crate::advent::Item)> = crate::advent::days(2026).iter().enumerate().flat_map(|(d, items)| items.iter().map(move |it| (d, *it))).collect();
        for (day, item) in found {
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

    /// HL_SHEET=path: every find as found, on a grid (raw straight-alpha RGBA, with
    /// `path.txt` giving the width, height and the keys in order), to look them over.
    #[test]
    fn render_a_contact_sheet() {
        let Some(path) = std::env::var_os("HL_SHEET") else { return };
        let mut p = Painter::new(&[[230, 60, 60], [60, 180, 90], [240, 190, 70], [70, 120, 230]]).expect("a Direct2D device");
        let only = std::env::var("HL_SHEET_ONLY").unwrap_or_default();
        let picked: Vec<_> = crate::advent::all().filter(|i| only.is_empty() || only.split(',').any(|k| k == i.key)).collect();
        let t: f32 = std::env::var("HL_SHEET_T").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        // HL_SHEET_COLOURS=1: every colour option of each, side by side
        let colours = std::env::var_os("HL_SHEET_COLOURS").is_some();
        let mut items: Vec<(&crate::advent::Item, Option<u32>)> = Vec::new();
        for it in picked {
            match it.find {
                Find::Thing(d) if colours && d.colors() > 1 => items.extend((0..d.colors()).map(|v| (it, Some(17 - 17 % d.colors() + v)))),
                _ => items.push((it, None)),
            }
        }
        let (px, cols) = (160usize, 8usize);
        let rows = items.len().div_ceil(cols);
        let (w, h) = (px * cols, px * rows);
        let mut out = vec![0u8; w * h * 4];
        for (i, (item, seed)) in items.iter().enumerate() {
            let pic = match (item.find, seed) {
                (Find::Thing(d), Some(seed)) => p.thing(px as u32, d, &decor::Pose { t, ..decor::Pose::still(*seed) }, 0.0, false),
                _ => clip(px as u32, &mut p, item.find, t),
            }
            .expect("drawn");
            let (ox, oy) = ((i % cols) * px, (i / cols) * px);
            let n = pic.size as usize;
            for y in 0..px.min(n) {
                for x in 0..px.min(n) {
                    let c = &pic.rgba[(y * n + x) * 4..(y * n + x) * 4 + 4];
                    let a = c[3] as f32 / 255.0;
                    let un = |v: u8| if a > 0.0 { ((v as f32 / a).min(255.0)) as u8 } else { 0 };
                    let o = ((oy + y) * w + ox + x) * 4;
                    out[o..o + 4].copy_from_slice(&[un(c[0]), un(c[1]), un(c[2]), c[3]]);
                }
            }
        }
        std::fs::write(&path, out).unwrap();
        let keys: Vec<&str> = items.iter().map(|(i, _)| i.key).collect();
        let mut txt = std::path::PathBuf::from(&path).into_os_string();
        txt.push(".txt");
        std::fs::write(txt, format!("{w} {h}
{}", keys.join(" "))).unwrap();
    }

    /// HL_GYM=path: everyone at the gym, a row each. `HL_GYM_WORK` picks the workout (by
    /// its place in `Workout::ALL`), `HL_GYM_ONLY` who (from,to), `HL_GYM_SIZE` how big.
    #[test]
    fn render_the_gym() {
        let Some(path) = std::env::var_os("HL_GYM") else { return };
        let num = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        let mut p = Painter::new(&[[230, 60, 60], [60, 180, 90], [240, 190, 70], [70, 120, 230]]).expect("a Direct2D device");
        let mut all: Vec<gym::Who> = crate::feast::EATERS.into_iter().map(|d| gym::Who::Thing(d, 17, 0, 0)).collect();
        all.extend([Breed::Reindeer, Breed::Rudolph, Breed::Moose, Breed::BlackDog, Breed::ConePup].map(|b| gym::Who::Pet(b, 11)));
        let (r, parts) = crate::snowman::from_gift(7);
        all.push(gym::Who::Man(r, parts));
        let w = num("HL_GYM_W", 720.0) as u32;
        let work = num("HL_GYM_WORK", 0.0) as usize;
        let from = num("HL_GYM_SIZE", 1.5);
        let times: Vec<f32> = std::env::var("HL_GYM_T").ok().map_or(vec![0.3, 1.0, 1.55, 2.0, 2.5, 3.7, 4.95, 5.5, 6.1, 6.45], |v| v.split(',').map(|t| t.parse().unwrap()).collect());
        let (a, b) = (num("HL_GYM_A", 0.0) as usize, num("HL_GYM_B", 27.0) as usize);
        let mut rows: Vec<Vec<(Vec<u8>, Vec<u8>, usize, usize)>> = Vec::new();
        for who in all.into_iter().skip(a).take(b - a) {
            let work = gym::Workout::ALL[work];
            let (h, room) = p.gym_room(w, Some(work), None).unwrap();
            let guest = crate::yard::GymGuest { id: 1, name: "", who, work, since: 0, from, to: gym::slimmer(from) };
            rows.push(times.iter().map(|&t| {
                let ([sw, _], s) = p.gym_stage(w, &guest, t).unwrap();
                let x0 = ((gym::ROOM.0 * 0.5 + work.x() - gym::STAGE * 0.5) * w as f32 / gym::ROOM.0).round() as i32;
                let mut back = Vec::new();
                for y in 0..h as usize {
                    for x in x0..x0 + sw as i32 {
                        let i = (y * w as usize + x.max(0) as usize) * 4;
                        back.extend_from_slice(if x < 0 || x >= w as i32 { &[40, 40, 40, 255] } else { &room[i..i + 4] });
                    }
                }
                (back, s, sw as usize, h as usize)
            }).collect());
        }
        let (cw, ch) = (rows[0][0].2, rows[0][0].3);
        let (ow, oh) = (cw * times.len(), ch * rows.len());
        let mut out = vec![0u8; ow * oh * 4];
        for (r, row) in rows.iter().enumerate() {
            for (c, (back, s, ..)) in row.iter().enumerate() {
                for y in 0..ch {
                    for x in 0..cw {
                        let i = (y * cw + x) * 4;
                        let o = ((r * ch + y) * ow + c * cw + x) * 4;
                        for q in 0..3 {
                            out[o + q] = (s[i + q] as u32 + back[i + q] as u32 * (255 - s[i + 3] as u32) / 255).min(255) as u8;
                        }
                        out[o + 3] = 255;
                    }
                }
            }
        }
        std::fs::write(&path, &out).unwrap();
        std::fs::write(std::path::Path::new(&path).with_extension("txt"), format!("{ow} {oh}")).unwrap();
        let (h, room) = p.gym_room(1080, None, None).unwrap();
        std::fs::write(std::path::Path::new(&path).with_extension("room"), &room).unwrap();
        std::fs::write(std::path::Path::new(&path).with_extension("room.txt"), format!("1080 {h}")).unwrap();
        let who = gym::Who::Thing(Deco::Teddy, 17, 0, 0);
        let guest = crate::yard::GymGuest { id: 1, name: "", who, work: gym::Workout::Squats, since: 0, from, to: 1.0 };
        let n = 200;
        let t0 = std::time::Instant::now();
        for i in 0..n {
            p.gym_stage(w, &guest, i as f32 / n as f32 * gym::LEN).unwrap();
        }
        println!("a frame {:.2} ms", t0.elapsed().as_secs_f32() * 1000.0 / n as f32);
    }

    /// HL_FEAST=path: everyone eating, a row each, `HL_FEAST_ONLY` (kinds by name) to
    /// see some closer (raw RGBA over grey-blue, `path.txt` its width and height).
    #[test]
    fn render_everyone_eating() {
        let Some(path) = std::env::var_os("HL_FEAST") else { return };
        use crate::feast::{self, Meal};
        let mut p = Painter::new(&[[230, 60, 60], [60, 180, 90], [240, 190, 70], [70, 120, 230]]).expect("a Direct2D device");
        let only = std::env::var("HL_FEAST_ONLY").unwrap_or_default();
        let wanted = |n: String| only.is_empty() || only.split(',').any(|o| o == n);
        let times = [0.25f32, 0.6, 0.9, 1.25, 1.65, 1.9, 2.15, 2.4, 2.7, 3.0, 3.35, 3.7];
        let px = std::env::var("HL_FEAST_PX").ok().and_then(|v| v.parse().ok()).unwrap_or(150usize);
        let mut rows: Vec<Vec<Pic>> = Vec::new();
        let pal = p.palette.clone();
        // HL_FEAST_PREY: 1 a bunny, 2 a moose, 3 a snowman, 4 a partridge
        let prey = std::env::var("HL_FEAST_PREY").unwrap_or_default();
        let (food, prey) = match prey.as_str() {
            "1" => (Deco::Bunny, Some(feast::Prey { who: feast::Flesh::Thing, bulk: 0.6 })),
            "2" => (Deco::Bunny, Some(feast::Prey { who: feast::Flesh::Pet(Breed::Moose), bulk: 1.8 })),
            "3" => (Deco::Bunny, Some(feast::Prey { who: feast::Flesh::Man(crate::snowman::from_gift(7).0, crate::snowman::from_gift(7).1), bulk: 1.0 })),
            "4" => (Deco::Partridge, Some(feast::Prey { who: feast::Flesh::Thing, bulk: 0.6 })),
            _ => (Deco::Cookie, None),
        };
        let meal = |t: f32| Meal { t, food, seed: 0, taken: 0, prey };
        for d in feast::EATERS.into_iter().filter(|d| wanted(format!("{d:?}"))) {
            rows.push(times.iter().map(|&t| {
                let (hw, h) = d.size();
                let k = px as f32 * 0.52 / (hw * 1.8).max(h);
                let m = meal(t);
                let mut pose = decor::Pose { t: 40.0 + t, ..decor::Pose::still(17) };
                feast::perform(d, Some(&m), 0.0, &mut pose);
                p.draw(px as u32, |ink, gpu| {
                    let root = Xf { x: px as f32 * 0.42, y: px as f32 * 0.9, a: k, d: k, ..Xf::ID }.then(&pose.act.root());
                    ink.begin(root, hex(0x24170f), 1.3, 1.0);
                    decor::draw(ink, gpu, d, &pose, &pal);
                }).unwrap()
            }).collect());
        }
        for b in [Breed::Reindeer, Breed::Rudolph, Breed::Moose, Breed::BlackDog, Breed::ConePup].into_iter().filter(|b| wanted(format!("{b:?}"))) {
            rows.push(times.iter().map(|&t| {
                let k = px as f32 * 0.52 / b.height();
                let mut pose = critter::Pose { seed: 11, t: 40.0 + t, ..Default::default() };
                feast::perform_pet(b, &meal(t), &mut pose);
                p.draw(px as u32, |ink, gpu| {
                    let root = Xf { x: px as f32 * 0.42, y: px as f32 * 0.9, a: k, d: k, ..Xf::ID }.then(&pose.act.root());
                    ink.begin(root, hex(0x24170f), 1.3, 1.0);
                    critter::draw(ink, gpu, b, &pose, false);
                }).unwrap()
            }).collect());
        }
        if wanted("Snowman".into()) {
            rows.push(times.iter().map(|&t| {
                let k = px as f32 * 0.52 / 80.0;
                let (r, parts) = crate::snowman::from_gift(7);
                let mut pose = crate::snowman::Pose { t: 40.0 + t, born: 1.0, twinkle: 1.0, ..Default::default() };
                feast::perform_man(&meal(t), &mut pose, r[2]);
                p.draw(px as u32, |ink, gpu| {
                    ink.begin(Xf { x: px as f32 * 0.5, y: px as f32 * 0.9, a: k, d: k, ..Xf::ID }, hex(crate::snowman::INK), 1.3, 1.0);
                    crate::snowman::draw(ink, gpu, r, &parts, &pose, &pal);
                }).unwrap()
            }).collect());
        }
        let (w, h) = (px * times.len(), px * rows.len());
        let mut out = vec![0u8; w * h * 4];
        for (r, row) in rows.iter().enumerate() {
            for (c, pic) in row.iter().enumerate() {
                for y in 0..px {
                    for x in 0..px {
                        let s = &pic.rgba[(y * px + x) * 4..(y * px + x) * 4 + 4];
                        let bg = if y as f32 > px as f32 * 0.9 { [226u8, 234, 243] } else { [96, 122, 150] };
                        let o = ((r * px + y) * w + c * px + x) * 4;
                        for i in 0..3 {
                            out[o + i] = (s[i] as u32 + bg[i] as u32 * (255 - s[3] as u32) / 255).min(255) as u8;
                        }
                        out[o + 3] = 255;
                    }
                }
            }
        }
        std::fs::write(&path, out).unwrap();
        let mut txt = path.clone();
        txt.push(".txt");
        std::fs::write(txt, format!("{w} {h}")).unwrap();
    }

    /// HL_PARTS=path: everything with food on it, whole, with some gone and with all of
    /// it gone, then the loose bits.
    #[test]
    fn render_the_food() {
        let Some(path) = std::env::var_os("HL_PARTS") else { return };
        let mut p = Painter::new(&[[230, 60, 60], [60, 180, 90], [240, 190, 70], [70, 120, 230]]).expect("a Direct2D device");
        use Deco::*;
        let mut cells: Vec<(Deco, u16, u32)> = Vec::new();
        for d in [Partridge, Stocking, GiftSack, Cocoa, CookiePlate, Gumdrops, GingerHouse, Holly, Candle, Mistletoe, Wreath] {
            cells.extend([(d, 0, 17), (d, 0b1, 17), (d, 0b0110, 17), (d, if d == Gumdrops { 0b11111 } else { u16::MAX }, 17)]);
        }
        cells.extend([Marshmallow, Cookie, Carrot, Milk].map(|d| (d, 0, 17)));
        cells.extend([0, 1, 2, 3].map(|s| (Gumdrop, 0, s)).into_iter().chain([0, 1].map(|s| (Sweet, 0, s))).chain([0, 1].map(|s| (Berry, 0, s))));
        let (px, cols) = (150usize, 12usize);
        let (w, h) = (px * cols, px * cells.len().div_ceil(cols));
        let mut out = vec![255u8; w * h * 4];
        for (i, &(d, taken, seed)) in cells.iter().enumerate() {
            let pic = p.thing(px as u32, d, &decor::Pose { taken, ..decor::Pose::still(seed) }, 0.0, false).unwrap();
            for y in 0..px {
                for x in 0..px {
                    let s = &pic.rgba[(y * px + x) * 4..(y * px + x) * 4 + 4];
                    let o = (((i / cols) * px + y) * w + (i % cols) * px + x) * 4;
                    for c in 0..3 {
                        out[o + c] = (s[c] as u32 + [96u32, 122, 150][c] * (255 - s[3] as u32) / 255).min(255) as u8;
                    }
                }
            }
        }
        std::fs::write(&path, out).unwrap();
        let mut txt = path.clone();
        txt.push(".txt");
        std::fs::write(txt, format!("{w} {h}")).unwrap();
    }

    /// HL_GROWN=path: the ones that grow by themselves, at 1, 1.6 and 2.4 times: at rest,
    /// chewing, and pleased.
    #[test]
    fn render_the_grown() {
        let Some(path) = std::env::var_os("HL_GROWN") else { return };
        use crate::feast::{self, Meal};
        let mut p = Painter::new(&[[230, 60, 60], [60, 180, 90], [240, 190, 70], [70, 120, 230]]).expect("a Direct2D device");
        let pal = p.palette.clone();
        let px = 200usize;
        let kinds = [Deco::Partridge, Deco::Owl, Deco::JackInBox, Deco::Goose];
        let (w, h) = (px * 9, px * kinds.len());
        let mut out = vec![255u8; w * h * 4];
        for (r, d) in kinds.into_iter().enumerate() {
            for c in 0..9 {
                let mut pose = decor::Pose { t: 40.0, big: [1.0, 1.6, 2.4][c % 3], ..decor::Pose::still(17) };
                let m = Meal { t: [0.0, 0.8, 2.5][c / 3], food: Deco::Cookie, seed: 0, taken: 0, prey: None };
                feast::perform(d, (c > 2).then_some(&m), 0.0, &mut pose);
                let pic = p.draw(px as u32, |ink, gpu| {
                    let root = Xf { x: px as f32 * 0.55, y: px as f32 * 0.95, a: 2.2, d: 2.2, ..Xf::ID }.then(&pose.act.root());
                    ink.begin(root, hex(0x24170f), 1.3, 1.0);
                    decor::draw(ink, gpu, d, &pose, &pal);
                }).unwrap();
                for y in 0..px {
                    for x in 0..px {
                        let s = &pic.rgba[(y * px + x) * 4..(y * px + x) * 4 + 4];
                        let o = ((r * px + y) * w + c * px + x) * 4;
                        for i in 0..3 {
                            out[o + i] = (s[i] as u32 + [96u32, 122, 150][i] * (255 - s[3] as u32) / 255).min(255) as u8;
                        }
                    }
                }
            }
        }
        std::fs::write(&path, out).unwrap();
        let mut txt = path.clone();
        txt.push(".txt");
        std::fs::write(txt, format!("{w} {h}")).unwrap();
    }

    /// HL_BENCH=1: how long one find takes to draw, and where the time goes.
    #[test]
    fn bench_drawing_a_find() {
        if std::env::var_os("HL_BENCH").is_none() {
            return;
        }
        let mut p = Painter::new(&[[255, 60, 60], [80, 200, 255]]).expect("a Direct2D device");
        let size = 160u32;
        let target = p.gpu.target_bitmap(size, size).unwrap();
        // HL_BENCH=all: every find; HL_BENCH=a,b: just those
        let which = std::env::var("HL_BENCH").unwrap_or_default();
        let keys: Vec<&str> = match which.as_str() {
            "all" => crate::advent::all().map(|i| i.key).collect(),
            "1" | "" => vec!["gingerhouse", "reindeer", "santa", "bunny", "tree"],
            list => list.split(',').collect(),
        };
        for key in keys {
            let item = crate::advent::by_key(key).unwrap();
            let b = p.find_bounds(item.find).unwrap();
            let k = (size as f32 * 0.8 / (b[2] - b[0])).min(size as f32 * 0.8 / (b[3] - b[1]));
            let root = Xf { x: 80.0 - (b[0] + b[2]) * 0.5 * k, y: 80.0 - (b[1] + b[3]) * 0.5 * k, a: k, d: k, ..Xf::ID };
            let mut line = format!("{key:<12}");
            {
                crate::ink::BENCH.store(5, std::sync::atomic::Ordering::Relaxed);
                *crate::ink::COUNTS.lock().unwrap() = [0; 7];
                let pal = p.palette.clone();
                paint_find(&mut p.ink, &p.gpu, item.find, 0.0, &pal, root);
                let c = *crate::ink::COUNTS.lock().unwrap();
                println!("{key:<12} shapes: ell {} line {} poly {} rect {} glow {} outlined {} flushes {}", c[0], c[1], c[2], c[3], c[4], c[5], c[6]);
            }
            for (mode, name) in [(0u8, "full"), (2, "no outline"), (3, "no polys"), (4, "no glows")] {
                crate::ink::BENCH.store(mode, std::sync::atomic::Ordering::Relaxed);
                let n = 300;
                let pal = p.palette.clone();
                unsafe {
                    p.gpu.dc.SetTarget(&target);
                    p.gpu.dc.BeginDraw();
                }
                // a first pass warms any caches, as a few seconds of running would
                for i in 0..n {
                    paint_find(&mut p.ink, &p.gpu, item.find, i as f32 * 0.033, &pal, root);
                }
                let start = std::time::Instant::now();
                for i in 0..n {
                    paint_find(&mut p.ink, &p.gpu, item.find, i as f32 * 0.033, &pal, root);
                }
                unsafe {
                    let _ = p.gpu.dc.EndDraw(None, None);
                    p.gpu.dc.SetTarget(None);
                }
                line.push_str(&format!("  {name} {:>4.0}us", start.elapsed().as_secs_f64() * 1e6 / n as f64));
            }
            crate::ink::BENCH.store(0, std::sync::atomic::Ordering::Relaxed);
            println!("{line}");
        }
    }

    /// HL_BENCH=1: every find drawn with disc sprites against drawn the plain way,
    /// pixel by pixel. HL_DIFF=path also writes them side by side (raw RGBA, 3 across:
    /// sprites, plain, difference x4).
    #[test]
    fn sprites_draw_what_plain_drawing_does() {
        if std::env::var_os("HL_BENCH").is_none() {
            return;
        }
        let pals = [[255, 60, 60], [80, 200, 255]];
        let mut with = Painter::new(&pals).unwrap();
        std::env::set_var("HL_NO_DISCS", "1");
        let mut without = Painter::new(&pals).unwrap();
        std::env::remove_var("HL_NO_DISCS");
        let px = 200u32;
        let mut out = Vec::new();
        let items: Vec<_> = crate::advent::all().chain([&crate::advent::SNOWMAN]).collect();
        for item in &items {
            let b = with.find_bounds(item.find).unwrap();
            let a = with.find_in(px, item.find, 0.4, b, 0.9).unwrap();
            let c = without.find_in(px, item.find, 0.4, b, 0.9).unwrap();
            let (mut sum, mut worst, mut off) = (0u64, 0u8, 0usize);
            let mut d = vec![0u8; a.rgba.len()];
            for i in 0..a.rgba.len() {
                let e = a.rgba[i].abs_diff(c.rgba[i]);
                sum += e as u64;
                worst = worst.max(e);
                if e > 40 {
                    off += 1;
                }
                d[i] = if i % 4 == 3 { 255 } else { e.saturating_mul(4) };
            }
            println!("{:<14} mean {:>5.2}  worst {:>3}  off by >40: {}", item.key, sum as f64 / a.rgba.len() as f64, worst, off);
            for y in 0..px as usize {
                for pic in [&a.rgba, &c.rgba, &d] {
                    out.extend_from_slice(&pic[y * px as usize * 4..(y + 1) * px as usize * 4]);
                }
            }
        }
        if let Some(path) = std::env::var_os("HL_DIFF") {
            std::fs::write(path, out).unwrap();
            println!("{} x {}", px * 3, px as usize * items.len());
        }
    }

    /// HL_BENCH=1: plain anti-aliased ellipses against pre-built realizations.
    #[test]
    fn bench_ellipse_vs_realization() {
        if std::env::var_os("HL_BENCH").is_none() {
            return;
        }
        use windows::core::Interface;
        let p = Painter::new(&[[255, 60, 60]]).expect("a Direct2D device");
        let target = p.gpu.target_bitmap(256, 256).unwrap();
        let dc1: ID2D1DeviceContext1 = p.gpu.dc.cast().expect("DeviceContext1");
        let n = 4000;
        let k = 3.0f32;
        let xf = |i: usize| {
            let a = i as f32 * 0.37;
            let (s, c) = a.sin_cos();
            windows::Foundation::Numerics::Matrix3x2 { M11: c * k, M12: s * k, M21: -s * k, M22: c * k, M31: 128.0 + (i % 7) as f32, M32: 128.0 }
        };
        unsafe {
            let ell = D2D1_ELLIPSE { point: D2D_POINT_2F { x: 0.0, y: 0.0 }, radiusX: 9.0, radiusY: 6.0 };
            let geo = p.gpu.factory.CreateEllipseGeometry(&ell).unwrap();
            let real = dc1.CreateFilledGeometryRealization(&geo, 0.25 / k).unwrap();
            let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: -1.0, top: -1.0, right: 12.0, bottom: 1.0 }, radiusX: 1.0, radiusY: 1.0 };
            let rgeo = p.gpu.factory.CreateRoundedRectangleGeometry(&rr).unwrap();
            let rreal = dc1.CreateFilledGeometryRealization(&rgeo, 0.25 / k).unwrap();
            for (name, f) in [
                ("FillEllipse", 0),
                ("ellipse realization", 1),
                ("FillRoundedRectangle", 2),
                ("rounded realization", 3),
                ("DrawLine round", 4),
                ("ellipse as rounded rect", 5),
            ] {
                p.gpu.dc.SetTarget(&target);
                p.gpu.dc.BeginDraw();
                let start = std::time::Instant::now();
                for i in 0..n {
                    let m = xf(i);
                    match f {
                        0 => {
                            p.gpu.dc.SetTransform(&m);
                            p.gpu.dc.FillEllipse(&ell, &p.gpu.brush);
                        }
                        1 => {
                            p.gpu.dc.SetTransform(&m);
                            dc1.DrawGeometryRealization(&real, &p.gpu.brush);
                        }
                        2 => {
                            p.gpu.dc.SetTransform(&m);
                            p.gpu.dc.FillRoundedRectangle(&rr, &p.gpu.brush);
                        }
                        3 => {
                            p.gpu.dc.SetTransform(&m);
                            dc1.DrawGeometryRealization(&rreal, &p.gpu.brush);
                        }
                        5 => {
                            p.gpu.dc.SetTransform(&m);
                            let e = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: -9.0, top: -6.0, right: 9.0, bottom: 6.0 }, radiusX: 9.0, radiusY: 6.0 };
                            p.gpu.dc.FillRoundedRectangle(&e, &p.gpu.brush);
                        }
                        _ => {
                            p.gpu.dc.SetTransform(&crate::gfx::identity());
                            let a = D2D_POINT_2F { x: m.M31, y: m.M32 };
                            let b = D2D_POINT_2F { x: m.M31 + m.M11 * 12.0, y: m.M32 + m.M12 * 12.0 };
                            p.gpu.dc.DrawLine(a, b, &p.gpu.brush, 2.0 * k, &p.gpu.round);
                        }
                    }
                }
                let _ = p.gpu.dc.EndDraw(None, None);
                p.gpu.dc.SetTarget(None);
                println!("{name:<22} {:>6.2}us each", start.elapsed().as_secs_f64() * 1e6 / n as f64);
            }
            // the same ellipses as one sprite batch of a pre-drawn disc
            let dc3: ID2D1DeviceContext3 = p.gpu.dc.cast().expect("DeviceContext3");
            let disc = p.gpu.target_bitmap(128, 128).unwrap();
            p.gpu.dc.SetTarget(&disc);
            p.gpu.dc.BeginDraw();
            p.gpu.dc.Clear(None);
            p.gpu.dc.SetTransform(&crate::gfx::identity());
            p.gpu.brush.SetColor(&crate::gfx::color(1.0, 1.0, 1.0, 1.0));
            p.gpu.dc.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: 64.0, y: 64.0 }, radiusX: 62.0, radiusY: 62.0 }, &p.gpu.brush);
            let _ = p.gpu.dc.EndDraw(None, None);
            let batch = dc3.CreateSpriteBatch().unwrap();
            let rects: Vec<D2D_RECT_F> = (0..n).map(|_| D2D_RECT_F { left: -9.0 * 64.0 / 62.0, top: -6.0 * 64.0 / 62.0, right: 9.0 * 64.0 / 62.0, bottom: 6.0 * 64.0 / 62.0 }).collect();
            let cols: Vec<D2D1_COLOR_F> = (0..n).map(|i| crate::gfx::color(1.0, (i % 5) as f32 * 0.2, 0.3, 0.9)).collect();
            for round in 0..2 {
                p.gpu.dc.SetTarget(&target);
                p.gpu.dc.BeginDraw();
                let start = std::time::Instant::now();
                let xfs: Vec<_> = (0..n).map(xf).collect();
                batch.Clear();
                batch.AddSprites(n as u32, rects.as_ptr(), None, Some(cols.as_ptr()), Some(xfs.as_ptr()), 16, 0, 16, 24).unwrap();
                p.gpu.dc.SetTransform(&crate::gfx::identity());
                p.gpu.dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                dc3.DrawSpriteBatch(&batch, 0, n as u32, &disc, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_SPRITE_OPTIONS_NONE);
                p.gpu.dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                let _ = p.gpu.dc.EndDraw(None, None);
                p.gpu.dc.SetTarget(None);
                println!("sprite batch {round}         {:>6.2}us each", start.elapsed().as_secs_f64() * 1e6 / n as f64);
            }
            // many small batches, alone and between other drawing
            for (label, mix) in [("10-sprite batches alone", 0), ("10-sprite + a rect", 1), ("10-sprite + DrawBitmap", 2), ("add 10, draw, rect", 3), ("add 10, draw, alone", 4)] {
                batch.Clear();
                let xfs: Vec<_> = (0..n).map(xf).collect();
                batch.AddSprites(n as u32, rects.as_ptr(), None, Some(cols.as_ptr()), Some(xfs.as_ptr()), 16, 0, 16, 24).unwrap();
                p.gpu.dc.SetTarget(&target);
                p.gpu.dc.BeginDraw();
                let start = std::time::Instant::now();
                for j in 0..n / 10 {
                    p.gpu.dc.SetTransform(&crate::gfx::identity());
                    p.gpu.dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                    if mix >= 3 {
                        if j == 0 {
                            batch.Clear();
                        }
                        batch.AddSprites(10, rects.as_ptr(), None, Some(cols.as_ptr()), Some(xfs.as_ptr()), 16, 0, 16, 24).unwrap();
                    }
                    dc3.DrawSpriteBatch(&batch, (j * 10) as u32, 10, &disc, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_SPRITE_OPTIONS_NONE);
                    p.gpu.dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    if mix == 1 || mix == 3 {
                        p.gpu.dc.FillRoundedRectangle(&rr, &p.gpu.brush);
                    } else if mix == 2 {
                        p.gpu.dc.DrawBitmap(&disc, Some(&rects[0]), 0.9, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
                    }
                }
                let _ = p.gpu.dc.EndDraw(None, None);
                p.gpu.dc.SetTarget(None);
                println!("{label:<24} {:>6.2}us a batch", start.elapsed().as_secs_f64() * 1e6 / (n / 10) as f64);
            }
            // and one DrawBitmap per ellipse
            p.gpu.dc.SetTarget(&target);
            p.gpu.dc.BeginDraw();
            let start = std::time::Instant::now();
            for i in 0..n {
                p.gpu.dc.SetTransform(&xf(i));
                p.gpu.dc.DrawBitmap(&disc, Some(&rects[0]), 0.9, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            }
            let _ = p.gpu.dc.EndDraw(None, None);
            p.gpu.dc.SetTarget(None);
            println!("DrawBitmap each        {:>6.2}us each", start.elapsed().as_secs_f64() * 1e6 / n as f64);
        }
    }

    #[test]
    fn large_tree_draws_on_first_frame_and_after_resize() {
        let mut p = Painter::new(&[[255, 60, 60]]).unwrap();
        let mut tree = decor::Thing::new(1, decor::Deco::Tree, 1, 320.0);
        for height in [0.9, 0.55] {
            tree.grow_tree(Some(height), 960.0, 640.0, 1.0, 3.0);
            let pic = p.draw(640, |ink, gpu| {
                tree.draw(ink, gpu, 1.0, 1.25, &[], 0.0, 8, (320.0, 610.0));
            }).unwrap();
            let pixel = |x: usize, y: usize| &pic.rgba[(y * 640 + x) * 4..][..4];
            let middle = pixel(320, 610 - (height * 320.0) as usize);
            assert!(middle[1] > middle[0] && middle[3] == 255);
            assert_eq!(pixel(10, 10)[3], 0);
            assert_eq!(pixel(320, 150)[3] > 0, height > 0.8);
            if height > 0.8 {
                if let Some(path) = std::env::var_os("HL_TREE_PREVIEW") {
                    std::fs::write(path, &pic.rgba).unwrap();
                }
            }
        }
    }

    #[test]
    fn countdown_is_ornament_sized_in_the_yard() {
        let mut p = Painter::new(&[[255, 60, 60], [80, 200, 255]]).unwrap();
        let mut size = |key| {
            let [l, t, r, b] = p.find_bounds(crate::advent::by_key(key).unwrap().find).unwrap();
            (r - l, b - t)
        };
        let clock = size("countdown");
        let star = size("starornament");
        let bell = size("jinglebell");
        assert!(clock.0 <= star.0 + 1.0 && clock.1 <= bell.1 + 1.0, "clock {clock:?}, star {star:?}, bell {bell:?}");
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
