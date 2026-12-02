//! Pictures for the settings window's Yard page: snowmen, what they can wear and the
//! animals, drawn with the yard's own art (Direct2D, offscreen) and handed over as
//! plain pixels. Anything not found yet gets a soft grey, blurred shadow instead.

use crate::critter::{self, Breed};
use crate::gfx::{self, Gpu};
use crate::ink::{hex, Ink, Rgba, Xf};
use crate::snowman::{self, Parts};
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

    /// A snowman `r` (ball radii, DIPs) wearing `parts`, fitted into the square.
    pub fn snowman(&mut self, size: u32, r: [f32; 3], parts: &Parts) -> Option<Pic> {
        let tall = snowman::height(r, parts) + r[0] * 0.2;
        let wide = r[0] * 2.0 + r[1] * 2.4;
        let view = (tall * 0.5 / 0.86).max(wide * 0.5 / 0.9);
        self.snowman_at(size, r, parts, -snowman::height(r, parts) * 0.5, view)
    }

    /// A snowman with the point `cy` above its feet (negative is up) in the middle of
    /// the square, and `view` either side of it in sight.
    fn snowman_at(&mut self, size: u32, r: [f32; 3], parts: &Parts, cy: f32, view: f32) -> Option<Pic> {
        let px = size as f32;
        let k = px * 0.5 / view;
        let rr = [r[0] * k, r[1] * k, r[2] * k];
        let foot = px * 0.5 - cy * k;
        let pal = self.palette.clone();
        let line = 1.2 * (k / 1.5).max(1.0);
        self.draw(size, |ink, gpu| {
            snowman::draw_still(ink, gpu, px * 0.5, foot, rr, parts, &pal, line, 1.0, 0.0);
        })
    }

    /// One of `snowman::COSMETICS`, on a plain little snowman, close up on where it's
    /// worn: the head for a hat, the middle for a scarf or mittens.
    pub fn cosmetic(&mut self, size: u32, i: usize) -> Option<Pic> {
        let r = [16.0, 11.8, 9.0];
        let parts = snowman::model(i);
        let (_, hat, extra) = snowman::COSMETICS[i];
        let cs = snowman::centres(r, &parts, 0.0);
        if hat != 0 {
            self.snowman_at(size, r, &parts, cs[2].1 - r[2] * 0.55, r[2] * 1.75)
        } else if extra == 1 || extra == 2 {
            self.snowman_at(size, r, &parts, (cs[1].1 + cs[2].1) * 0.5, r[1] * 2.1)
        } else {
            self.snowman(size, r, &parts)
        }
    }

    /// An animal standing side-on, fitted into the square.
    pub fn animal(&mut self, size: u32, breed: Breed) -> Option<Pic> {
        let px = size as f32;
        // the head (and the pup's cone) reach well past the body, the antlers above it
        let (len, tall) = if breed.is_dog() { (breed.half_len() * 2.0 + 20.0, breed.height() * 1.1) } else { (breed.half_len() * 2.0 + 30.0, breed.height() * 1.25) };
        let k = (px * 0.92 / len).min(px * 0.86 / tall);
        let pose = critter::Pose { blink: false, seed: 11, look: -0.05, ..Default::default() };
        self.draw(size, |ink, gpu| {
            let root = Xf { x: px * 0.44, y: px * 0.5 + tall * k * 0.42, ..Xf::ID }.then(&Xf { a: k, d: k, ..Xf::ID });
            ink.begin(root, hex(0x24170f), 1.1 * k.max(1.0), 1.0);
            critter::draw(ink, gpu, breed, &pose, false);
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

/// The same picture as a soft grey shadow: just its shape, blurred.
pub fn shadow(p: &Pic, grey: u8, strength: f32) -> Pic {
    let n = p.size as usize;
    let mut a: Vec<f32> = (0..n * n).map(|i| p.rgba[i * 4 + 3] as f32 / 255.0).collect();
    // a few box blurs make a smooth, soft edge
    let rad = (n / 28).max(2);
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
    Pic { size: p.size, rgba }
}

fn blur_rows(a: &[f32], n: usize, r: usize) -> Vec<f32> {
    let mut out = vec![0.0; n * n];
    let w = (2 * r + 1) as f32;
    for y in 0..n {
        let row = &a[y * n..y * n + n];
        let mut acc: f32 = (0..=r).map(|x| row[x.min(n - 1)]).sum::<f32>() + row[0] * r as f32;
        for x in 0..n {
            out[y * n + x] = acc / w;
            let add = row[(x + r + 1).min(n - 1)];
            let sub = row[x.saturating_sub(r)];
            acc += add - sub;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_everything_in_the_collection() {
        let mut p = Painter::new(&[[255, 60, 60], [80, 200, 255]]).expect("a Direct2D device");
        let ink = |pic: &Pic| pic.rgba.chunks(4).filter(|c| c[3] > 0).count();
        for i in 0..snowman::COSMETICS.len() {
            let pic = p.cosmetic(96, i).expect("drawn");
            assert!(ink(&pic) > 400, "cosmetic {i} came out empty");
            let sh = shadow(&pic, 120, 0.55);
            assert!(ink(&sh) > 400);
        }
        for (_, b) in crate::yard::FRIENDS {
            let pic = p.animal(96, b).expect("drawn");
            assert!(ink(&pic) > 300, "animal came out empty");
        }
        // HL_ALBUM_SHEET=path: write every picture and its shadow side by side (raw RGBA)
        if let Some(path) = std::env::var_os("HL_ALBUM_SHEET") {
            let mut pics: Vec<Pic> = (0..snowman::COSMETICS.len()).map(|i| p.cosmetic(96, i).unwrap()).collect();
            pics.extend(crate::yard::FRIENDS.iter().map(|f| p.animal(96, f.1).unwrap()));
            pics.push(p.snowman(96, [16.0, 12.0, 9.0], &Parts::bare(42)).unwrap());
            let mut out = Vec::new();
            for row in [false, true] {
                for y in 0..96usize {
                    for pic in &pics {
                        let src = if row { shadow(pic, 120, 0.55) } else { Pic { size: pic.size, rgba: pic.rgba.clone() } };
                        out.extend_from_slice(&src.rgba[y * 96 * 4..(y + 1) * 96 * 4]);
                    }
                }
            }
            std::fs::write(path, format!("{} {}
", pics.len() * 96, 192).into_bytes().into_iter().chain(out).collect::<Vec<u8>>()).unwrap();
        }
    }
}
