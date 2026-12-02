//! Snowmen: three stacked snowballs that come alive. Every one is put together
//! from parts (how the snow was packed, a hat, a face, a nose, something extra)
//! in the lights' colours, so no two are alike.

use crate::anim::hash;
use crate::gfx::Gpu;
use crate::ink::{alpha, hex, pop, shade, Ink, Rgba};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Parts {
    /// 0 hand-packed (chunky), 1 kid-built (lumpy), 2 tidy (round)
    pub body: u8,
    /// 0 none, 1 top hat, 2 pail, 3 bobble hat, 4 earmuffs, 5 cooking pot, 6 crown
    pub hat: u8,
    /// 0 coal, 1 pebbles, 2 buttons
    pub face: u8,
    /// 0 carrot, 1 crooked carrot
    pub nose: u8,
    /// 0 nothing, 1 scarf, 2 mittens, 3 broom, 4 string of lights
    pub extra: u8,
    /// palette slots for the colourful bits
    pub c0: u8,
    pub c1: u8,
    pub seed: u32,
}

pub const HATS: u8 = 7;
pub const EXTRAS: u8 = 5;

/// Everything a snowman can wear, as (name, hat, extra), in the order the collection
/// shows them. Presents hold these; once found they can go on any snowman.
pub const COSMETICS: [(&str, u8, u8); 10] = [
    ("hat1", 1, 0),
    ("hat2", 2, 0),
    ("hat3", 3, 0),
    ("hat4", 4, 0),
    ("hat5", 5, 0),
    ("hat6", 6, 0),
    ("scarf", 0, 1),
    ("mittens", 0, 2),
    ("broom", 0, 3),
    ("lights", 0, 4),
];

/// The collection name of a hat (1..) or an extra (1..).
pub fn hat_name(hat: u8) -> Option<&'static str> {
    COSMETICS.iter().find(|c| c.1 == hat && hat != 0).map(|c| c.0)
}
pub fn extra_name(extra: u8) -> Option<&'static str> {
    COSMETICS.iter().find(|c| c.2 == extra && extra != 0).map(|c| c.0)
}

impl Parts {
    /// A new snowman: its own build, face and nose, but nothing to wear yet.
    pub fn bare(seed: u32) -> Parts {
        Parts { hat: 0, extra: 0, ..Parts::random(seed) }
    }

    pub fn random(seed: u32) -> Parts {
        let h = |k: u32| hash(seed, k);
        let pick = |v: f32, n: u8| ((v * n as f32) as u8).min(n - 1);
        let hat = {
            // most snowmen get a hat
            let v = h(2);
            if v < 0.12 {
                0
            } else {
                1 + pick((v - 0.12) / 0.88, HATS - 1)
            }
        };
        Parts {
            body: pick(h(1), 3),
            hat,
            face: pick(h(3), 3),
            nose: if h(4) < 0.7 { 0 } else { 1 },
            extra: pick(h(5), EXTRAS),
            c0: (h(6) * 16.0) as u8,
            c1: (h(7) * 16.0) as u8,
            seed,
        }
    }
}

/// Everything that moves on a snowman this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pose {
    pub t: f32,
    /// whole-body tilt around its base (radians)
    pub lean: f32,
    pub head_tilt: f32,
    /// head popping up off the body (px)
    pub head_pop: f32,
    /// where the eyes look, -1..1 each way
    pub look: (f32, f32),
    pub blink: bool,
    pub cross: f32,
    /// right arm waving, 0..1
    pub wave: f32,
    pub hat_lift: f32,
    pub hat_tilt: f32,
    /// mouth an "o" (sneezing, surprised), 0..1
    pub oh: f32,
    pub scarf: f32,
    /// parts popping on as it comes alive, 0..1 (1 = complete)
    pub born: f32,
    /// melting away, 0..1
    pub melt: f32,
    /// glow of the string of lights
    pub twinkle: f32,
}

const SNOW: u32 = 0xf4f7fb;
const SHADE: u32 = 0xd6e0ec;
const SEAM: u32 = 0xa9b9cc;
pub const INK: u32 = 0x2a3140;
const COAL: u32 = 0x1d1e24;
const TWIG: u32 = 0x5b3a24;
const CARROT: u32 = 0xee7d2a;

/// Ball centres (relative to the base) for radii `r`, bottom to top.
pub fn centres(r: [f32; 3], parts: &Parts, melt: f32) -> [(f32, f32); 3] {
    let squash = 1.0 - 0.45 * melt;
    let j = |k: u32, rr: f32| if parts.body == 1 { (hash(parts.seed, 40 + k) - 0.5) * 0.14 * rr } else { 0.0 };
    let y0 = -r[0] * 0.9 * squash;
    let y1 = y0 - (r[0] * 0.78 + r[1] * 0.8) * squash;
    let y2 = y1 - (r[1] * 0.8 + r[2] * 0.84) * squash;
    [(0.0, y0), (j(1, r[1]), y1), (j(1, r[1]) + j(2, r[2]), y2)]
}

/// Top of the snowman's head above its base (px, positive).
pub fn height(r: [f32; 3], parts: &Parts) -> f32 {
    let c = centres(r, parts, 0.0);
    -c[2].1 + r[2] * 1.9
}

fn ball(ink: &mut Ink, x: f32, y: f32, r: f32, style: u8, seed: u32, k: u32) {
    let snow = hex(SNOW);
    let h = |n: u32| hash(seed, k * 10 + n);
    match style {
        1 => {
            // kid-built: a few lumps pressed together
            ink.ell(x, y, r, r * 0.97, snow);
            ink.ell(x + (h(1) - 0.5) * 0.16 * r, y - 0.08 * r, r * (0.9 + 0.08 * h(2)), r * 0.92, snow);
            ink.ell(x + (h(3) - 0.5) * 0.2 * r, y + 0.06 * r, r * (0.94 + 0.08 * h(4)), r * 0.9, snow);
        }
        0 => {
            // hand-packed: round, with a couple of chunks stuck on
            ink.circle(x, y, r, snow);
            for n in 0..3 {
                let a = PI * (1.05 + 0.9 * h(n + 5)) + n as f32 * 0.6;
                let d = r * 0.86;
                ink.circle(x + a.cos() * d, y + a.sin() * d, r * (0.16 + 0.08 * h(n + 8)), snow);
            }
        }
        _ => ink.circle(x, y, r, snow),
    }
    ink.details(true);
    ink.ell(x + 0.17 * r, y + 0.2 * r, 0.76 * r, 0.72 * r, alpha(hex(SHADE), 0.75));
    ink.ell(x - 0.12 * r, y - 0.1 * r, 0.66 * r, 0.62 * r, hex(SNOW));
    ink.ell(x - 0.38 * r, y - 0.42 * r, 0.14 * r, 0.09 * r, hex(0xffffff));
    ink.details(false);
}

fn seam(ink: &mut Ink, x: f32, y: f32, r: f32) {
    // the soft crease where one ball sits on another
    let pts: Vec<(f32, f32)> = (0..7)
        .map(|i| {
            let a = PI * (0.2 + 0.6 * i as f32 / 6.0);
            (x + a.cos() * r * 0.98, y + a.sin() * r * 0.98)
        })
        .collect();
    ink.details(true);
    ink.path(&pts, (r * 0.07).max(1.0), alpha(hex(SEAM), 0.8));
    ink.details(false);
}

/// Draw a snowman. `ink`'s transform places its base (ground under its middle), in px.
pub fn draw(ink: &mut Ink, gpu: &Gpu, r: [f32; 3], parts: &Parts, p: &Pose, palette: &[Rgba]) {
    let col = |i: u8| if palette.is_empty() { hex(0xc23a2f) } else { palette[i as usize % palette.len()] };
    let (c0, c1) = (col(parts.c0), col(if parts.c1 == parts.c0 { parts.c1 + 1 } else { parts.c1 }));
    let m = p.melt;
    let shrink = 1.0 - 0.3 * m;
    let r = [r[0] * shrink, r[1] * shrink, r[2] * shrink];
    let cs = centres(r, parts, m);
    let s = r[1] / 14.0;
    // parts appear one after another as it comes alive, and fall off as it melts
    let at = |start: f32| pop(((p.born * 1.7) - start) / 0.32) * (1.0 - crate::ink::smoothstep(0.15, 0.6, m));
    ink.rotate(p.lean);

    let (b1x, b1y) = cs[1];
    let (hx, hy) = (cs[2].0, cs[2].1 - p.head_pop);

    // arms behind the body
    let arm_k = at(0.55);
    let arm = |ink: &mut Ink, side: f32, ang: f32, len: f32| -> (f32, f32) {
        let bx = b1x + side * r[1] * 0.8;
        let by = b1y - r[1] * 0.12;
        let (sa, ca) = ang.sin_cos();
        let ex = bx + side * ca * len;
        let ey = by - sa * len;
        let w = (1.6 * s).max(1.2);
        let twig = hex(TWIG);
        ink.line(bx, by, ex, ey, w, twig);
        // a couple of twiggy fingers
        let f = len * 0.28;
        let (s1, c1) = (ang + 0.55).sin_cos();
        let (s2, c2) = (ang - 0.5).sin_cos();
        let mx = bx + side * ca * len * 0.62;
        let my = by - sa * len * 0.62;
        ink.line(mx, my, mx + side * c1 * f, my - s1 * f, w * 0.8, twig);
        ink.line(ex, ey, ex + side * c2 * f * 0.8, ey - s2 * f * 0.8, w * 0.75, twig);
        (ex, ey)
    };
    let mut hands = [(0.0, 0.0); 2];
    if arm_k > 0.01 {
        let len = r[1] * 1.25 * arm_k;
        let left_ang = 0.42 + 0.06 * (p.t * 0.7 + parts.seed as f32).sin();
        hands[0] = arm(ink, -1.0, left_ang, len);
        let wave_ang = 0.35 + p.wave * (0.75 + 0.32 * (p.t * 9.0).sin());
        hands[1] = arm(ink, 1.0, wave_ang, len);
    }

    // broom leaning on the left hand
    if parts.extra == 3 {
        let k = at(1.15);
        if k > 0.01 {
            let (ex, ey) = hands[0];
            let top = (ex + 2.0 * s, ey - r[1] * 0.9 * k);
            let bot = (ex - 6.0 * s, -r[0] * 0.15);
            ink.line(top.0, top.1, bot.0, bot.1, 1.8 * s, hex(0x7a5232));
            let bw = r[0] * 0.32 * k;
            ink.poly(&[(bot.0 - bw * 0.35, bot.1 - bw * 0.7), (bot.0 + bw * 0.35, bot.1 - bw * 0.7), (bot.0 + bw * 0.8, bot.1 + bw * 0.25), (bot.0 - bw * 0.9, bot.1 + bw * 0.25)], hex(0xd8b46a));
            ink.details(true);
            ink.line(bot.0 - bw * 0.32, bot.1 - bw * 0.45, bot.0 + bw * 0.32, bot.1 - bw * 0.45, 1.2 * s, hex(0xa03a2c));
            ink.details(false);
        }
    }

    // the three balls, bottom up
    ball(ink, cs[0].0, cs[0].1, r[0], parts.body, parts.seed, 0);
    ball(ink, b1x, b1y, r[1], parts.body, parts.seed, 1);
    seam(ink, b1x, b1y, r[1]);
    ball(ink, hx, hy, r[2], parts.body, parts.seed, 2);
    seam(ink, hx, hy, r[2]);

    // coal buttons down the front
    ink.details(true);
    let bk = at(0.85);
    if bk > 0.01 {
        for i in 0..3 {
            let y = b1y - r[1] * 0.42 + i as f32 * r[1] * 0.4;
            let x = b1x + (i as f32 - 1.0) * r[1] * 0.03;
            ink.circle(x, y, r[1] * 0.085 * bk, hex(COAL));
        }
    }
    ink.details(false);

    // string of lights wrapped round the body
    if parts.extra == 4 {
        let k = at(1.15);
        if k > 0.01 {
            let wire = hex(0x1e3a2a);
            let mut bulbs: Vec<(f32, f32)> = Vec::new();
            for (bi, (cx, cy, rr)) in [(cs[0].0, cs[0].1, r[0]), (b1x, b1y, r[1])].into_iter().enumerate() {
                let pts: Vec<(f32, f32)> = (0..9)
                    .map(|i| {
                        let u = i as f32 / 8.0;
                        let x = cx + (u * 2.0 - 1.0) * rr * 0.92;
                        let y = cy - rr * 0.35 + u * rr * 0.55 + (u * PI).sin() * rr * 0.22 + bi as f32 * 0.0;
                        (x, y)
                    })
                    .collect();
                ink.details(true);
                ink.path(&pts, (0.9 * s).max(0.8), wire);
                ink.details(false);
                for i in (1..8).step_by(2) {
                    bulbs.push(pts[i]);
                }
            }
            ink.details(true);
            for (i, (x, y)) in bulbs.iter().enumerate() {
                let c = col(parts.c0.wrapping_add(i as u8));
                ink.ell(*x, *y + 1.3 * s, 1.1 * s * k, 1.6 * s * k, c);
            }
            ink.details(false);
            for (i, (x, y)) in bulbs.iter().enumerate() {
                let c = col(parts.c0.wrapping_add(i as u8));
                let tw = 0.55 + 0.45 * (p.t * (1.3 + 0.37 * i as f32) + i as f32 * 2.1).sin();
                ink.glow(*x, *y + 1.3 * s, 7.0 * s, c, k * tw * p.twinkle);
            }
        }
    }

    // mittens
    if parts.extra == 2 && arm_k > 0.3 {
        for (x, y) in hands {
            ink.circle(x, y, r[1] * 0.16, c0);
            ink.details(true);
            ink.rect(x - r[1] * 0.14, y + r[1] * 0.08, r[1] * 0.28, r[1] * 0.08, 1.0, shade(c0, 1.25));
            ink.details(false);
        }
    }

    // scarf
    let neck = hy + r[2] * 0.8;
    if parts.extra == 1 {
        let k = at(1.15);
        if k > 0.01 {
            let w = r[2] * 1.95 * k;
            ink.rect(hx - w * 0.5, neck - r[2] * 0.18, w, r[2] * 0.34, r[2] * 0.12, c0);
            ink.details(true);
            for i in 0..3 {
                let x = hx - w * 0.3 + i as f32 * w * 0.3;
                ink.line(x, neck - r[2] * 0.14, x, neck + r[2] * 0.12, r[2] * 0.08, c1);
            }
            ink.details(false);
            ink.save();
            ink.translate(hx + r[2] * 0.45, neck + r[2] * 0.06);
            ink.rotate(0.12 + p.scarf);
            let len = r[2] * 1.05 * k;
            ink.rect(-r[2] * 0.15, 0.0, r[2] * 0.3, len, r[2] * 0.08, c0);
            ink.details(true);
            ink.line(-r[2] * 0.12, len * 0.45, r[2] * 0.12, len * 0.45, r[2] * 0.07, c1);
            for i in 0..3 {
                let x = -r[2] * 0.1 + i as f32 * r[2] * 0.1;
                ink.line(x, len, x, len + r[2] * 0.16, r[2] * 0.05, c0);
            }
            ink.details(false);
            ink.restore();
        }
    }

    // face
    ink.save();
    ink.translate(hx, hy);
    ink.rotate(p.head_tilt);
    let rh = r[2];
    let (lx, ly) = (p.look.0 * rh * 0.09, p.look.1 * rh * 0.07);
    ink.details(true);
    let ek = at(0.15);
    if ek > 0.01 {
        for side in [-1.0f32, 1.0] {
            let x = side * rh * 0.3 + lx - side * p.cross * rh * 0.07;
            let y = -rh * 0.16 + ly;
            let er = rh * 0.105 * ek;
            if p.blink {
                ink.line(x - er, y, x + er, y, er * 0.55, hex(COAL));
                continue;
            }
            match parts.face {
                1 => {
                    let rot = hash(parts.seed, 60 + side as i32 as u32) * 2.0;
                    ink.ell_rot(x, y, er * 1.1, er * 0.85, rot, hex(0x4b4c54));
                    ink.circle(x - er * 0.3, y - er * 0.35, er * 0.25, hex(0x7b7d86));
                }
                2 => {
                    ink.circle(x, y, er * 1.05, shade(c1, 0.7));
                    ink.circle(x - er * 0.3, y, er * 0.18, shade(c1, 0.4));
                    ink.circle(x + er * 0.3, y, er * 0.18, shade(c1, 0.4));
                }
                _ => {
                    ink.circle(x, y, er, hex(COAL));
                    ink.circle(x + er * 0.35, y - er * 0.4, er * 0.3, hex(0xffffff));
                }
            }
        }
    }
    // mouth: a smile of coal, or an "o"
    let mk = at(0.4);
    if mk > 0.01 {
        if p.oh > 0.05 {
            ink.ell(lx * 0.5, rh * 0.42 + ly, rh * 0.13 * p.oh, rh * 0.16 * p.oh, hex(COAL));
        }
        let smile = 1.0 - p.oh;
        if smile > 0.05 {
            for i in 0..5 {
                let u = i as f32 / 4.0 * 2.0 - 1.0;
                let x = u * rh * 0.34 + lx * 0.5;
                // corners up, middle down: always a smile, never a frown
                let y = rh * 0.31 + rh * 0.15 * (1.0 - u * u) * smile + ly;
                ink.circle(x, y, rh * 0.055 * mk * smile.max(0.4), hex(COAL));
            }
        }
    }
    ink.details(false);
    // carrot nose
    let nk = at(0.3);
    if nk > 0.01 {
        let dir = if hash(parts.seed, 70) < 0.5 { -1.0 } else { 1.0 };
        let len = rh * 0.75 * nk;
        let (nx, ny) = (lx * 0.6, rh * 0.06 + ly);
        let w = rh * 0.09;
        if parts.nose == 1 {
            let mid = (nx + dir * len * 0.5, ny + w * 0.1);
            let tip = (nx + dir * len, ny + len * 0.35);
            ink.poly(&[(nx, ny - w), (mid.0, mid.1 - w * 0.6), (tip.0, tip.1), (mid.0, mid.1 + w * 0.6), (nx, ny + w)], hex(CARROT));
        } else {
            ink.poly(&[(nx, ny - w), (nx + dir * len, ny + w * 0.2), (nx, ny + w)], hex(CARROT));
        }
        ink.details(true);
        for i in 1..3 {
            let x = nx + dir * len * 0.25 * i as f32;
            ink.line(x, ny - w * 0.55, x + dir * w * 0.3, ny - w * 0.1, (rh * 0.035).max(0.7), shade(hex(CARROT), 0.75));
        }
        ink.details(false);
    }

    // hat
    let hk = at(0.95);
    if parts.hat != 0 && hk > 0.01 {
        let drop = (1.0 - hk) * rh * 2.5;
        ink.save();
        let base_tilt = (hash(parts.seed, 80) - 0.5) * 0.3;
        if parts.hat == 4 {
            ink.rotate(p.hat_tilt * 0.3);
        } else {
            ink.translate(0.0, -rh * 0.8 - p.hat_lift - drop);
            ink.rotate(base_tilt + p.hat_tilt);
        }
        hat(ink, parts.hat, rh, c0, c1);
        ink.restore();
    }
    ink.restore();
    ink.flush(gpu);
}

fn hat(ink: &mut Ink, kind: u8, r: f32, c0: Rgba, c1: Rgba) {
    match kind {
        1 => {
            let dark = hex(0x25252d);
            ink.rect(-0.8 * r, -0.12 * r, 1.6 * r, 0.18 * r, 0.06 * r, dark);
            ink.rect(-0.5 * r, -1.02 * r, 1.0 * r, 0.96 * r, 0.06 * r, dark);
            ink.details(true);
            ink.rect(-0.5 * r, -0.34 * r, 1.0 * r, 0.18 * r, 0.0, c0);
            ink.ell(0.3 * r, -0.38 * r, 0.12 * r, 0.06 * r, hex(0x2f6e52));
            ink.ell(0.42 * r, -0.33 * r, 0.12 * r, 0.06 * r, hex(0x2f6e52));
            ink.circle(0.35 * r, -0.3 * r, 0.06 * r, hex(0xc23a2f));
            ink.rect(-0.42 * r, -0.95 * r, 0.12 * r, 0.5 * r, 0.05 * r, alpha(hex(0xffffff), 0.12));
            ink.details(false);
        }
        2 => {
            ink.path(&[(-0.5 * r, -0.55 * r), (-0.25 * r, -0.98 * r), (0.25 * r, -0.98 * r), (0.5 * r, -0.55 * r)], 0.06 * r, hex(0x8a8f98));
            ink.poly(&[(-0.66 * r, 0.02 * r), (0.66 * r, 0.02 * r), (0.5 * r, -0.76 * r), (-0.5 * r, -0.76 * r)], c0);
            ink.details(true);
            ink.line(-0.52 * r, -0.72 * r, 0.52 * r, -0.72 * r, 0.1 * r, shade(c0, 1.3));
            ink.line(-0.6 * r, -0.12 * r, 0.6 * r, -0.12 * r, 0.08 * r, shade(c0, 0.75));
            ink.details(false);
        }
        3 => {
            let dome: Vec<(f32, f32)> = (0..=12)
                .map(|i| {
                    let a = PI + PI * i as f32 / 12.0;
                    (a.cos() * 0.82 * r, -0.12 * r + a.sin() * 0.78 * r)
                })
                .collect();
            ink.circle(0.0, -0.98 * r, 0.21 * r, hex(0xf6f4ef));
            ink.poly(&dome, c0);
            ink.rect(-0.88 * r, -0.2 * r, 1.76 * r, 0.3 * r, 0.12 * r, c1);
            ink.details(true);
            for k in 0..2 {
                let y = -0.45 * r - k as f32 * 0.25 * r;
                let w = 0.74 * r - k as f32 * 0.16 * r;
                ink.line(-w, y, w, y, 0.08 * r, shade(c0, 1.3));
            }
            for k in 0..6 {
                let x = -0.75 * r + k as f32 * 0.3 * r;
                ink.line(x, -0.16 * r, x, 0.06 * r, 0.04 * r, shade(c1, 0.8));
            }
            ink.circle(-0.06 * r, -1.03 * r, 0.08 * r, hex(0xffffff));
            ink.details(false);
        }
        4 => {
            // earmuffs: a band over the top, fluffy muffs at the sides
            let band: Vec<(f32, f32)> = (0..=10)
                .map(|i| {
                    let a = PI * (1.12 + 0.76 * i as f32 / 10.0);
                    (a.cos() * 1.0 * r, a.sin() * 1.0 * r)
                })
                .collect();
            ink.path(&band, 0.1 * r, shade(c1, 0.8));
            for side in [-1.0f32, 1.0] {
                let x = side * 0.93 * r;
                ink.circle(x, -0.12 * r, 0.27 * r, c0);
                ink.circle(x + side * 0.05 * r, 0.04 * r, 0.22 * r, c0);
                ink.details(true);
                ink.circle(x - side * 0.05 * r, -0.16 * r, 0.1 * r, shade(c0, 1.3));
                ink.details(false);
            }
        }
        5 => {
            let pot = hex(0x8f96a1);
            ink.line(0.55 * r, -0.42 * r, 1.25 * r, -0.62 * r, 0.13 * r, hex(0x3b3f46));
            ink.rect(-0.62 * r, -0.62 * r, 1.24 * r, 0.66 * r, 0.12 * r, pot);
            ink.rect(-0.7 * r, -0.68 * r, 1.4 * r, 0.14 * r, 0.06 * r, shade(pot, 1.1));
            ink.details(true);
            ink.rect(-0.45 * r, -0.5 * r, 0.14 * r, 0.42 * r, 0.06 * r, alpha(hex(0xffffff), 0.3));
            ink.details(false);
        }
        6 => {
            let gold = hex(0xe3b34c);
            ink.poly(
                &[
                    (-0.6 * r, 0.02 * r),
                    (0.6 * r, 0.02 * r),
                    (0.66 * r, -0.62 * r),
                    (0.33 * r, -0.3 * r),
                    (0.0, -0.72 * r),
                    (-0.33 * r, -0.3 * r),
                    (-0.66 * r, -0.62 * r),
                ],
                gold,
            );
            ink.details(true);
            ink.line(-0.56 * r, -0.12 * r, 0.56 * r, -0.12 * r, 0.08 * r, shade(gold, 0.8));
            ink.circle(0.0, -0.22 * r, 0.1 * r, c0);
            ink.circle(-0.36 * r, -0.2 * r, 0.07 * r, c1);
            ink.circle(0.36 * r, -0.2 * r, 0.07 * r, c1);
            ink.details(false);
        }
        _ => {}
    }
}

/// A hat on its own (flying out of a present onto a snowman). Origin at the brim.
/// A snowman standing still, smiling, feet at (x, y): for showing something off.
#[allow(clippy::too_many_arguments)]
pub fn draw_still(ink: &mut Ink, gpu: &Gpu, x: f32, y: f32, r: [f32; 3], parts: &Parts, palette: &[Rgba], line: f32, fade: f32, t: f32) {
    let pose = Pose { t, born: 1.0, twinkle: 1.0, ..Default::default() };
    ink.begin(crate::ink::Xf { x, y, ..crate::ink::Xf::ID }, hex(INK), line, fade);
    draw(ink, gpu, r, parts, &pose, palette);
}

/// A plain little snowman wearing one thing from `COSMETICS`.
pub fn model(i: usize) -> Parts {
    let (_, hat, extra) = COSMETICS[i.min(COSMETICS.len() - 1)];
    Parts { body: 0, hat, face: 0, nose: 0, extra, c0: 0, c1: 1, seed: 7 }
}

