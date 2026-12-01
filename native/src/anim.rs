//! Pure animation maths, shared by the overlay and the settings preview.

use crate::config::{Pattern, Settings, Sparkles, Twinkle};
use std::f32::consts::TAU;

pub fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h & 0x00FF_FFFF) as f32 / 16_777_216.0
}

fn smooth(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Per-bulb random personality.
#[derive(Clone, Copy)]
pub struct Quirks {
    pub p1: f32,
    pub p2: f32,
    pub p3: f32,
    pub f1: f32,
    pub f2: f32,
    /// Slight manufacturing variance in brightness.
    pub vary: f32,
    /// Palette slot when shuffling.
    pub shuffle: f32,
    /// Small random tilt (radians).
    pub tilt: f32,
}

impl Quirks {
    pub fn new(seed: u32) -> Quirks {
        Quirks {
            p1: hash(seed, 1) * TAU,
            p2: hash(seed, 2) * TAU,
            p3: hash(seed, 3) * 10.0,
            f1: 0.6 + hash(seed, 4) * 1.0,
            f2: 0.4 + hash(seed, 5) * 0.8,
            vary: 0.88 + hash(seed, 6) * 0.12,
            shuffle: hash(seed, 7),
            tilt: (hash(seed, 8) - 0.5) * 0.30,
        }
    }
}

/// Brightness of bulb `i` at time `t` (0 = dark, 1 = full).
pub fn intensity(pattern: Pattern, speed: f32, t: f32, i: u32, q: &Quirks) -> f32 {
    let s = speed;
    let fi = i as f32;
    let v = match pattern {
        Pattern::Steady | Pattern::ColorShift => 1.0,
        Pattern::Twinkle => {
            let base = 0.80
                + 0.20 * (0.6 * (t * s * q.f1 + q.p1).sin() + 0.4 * (t * s * q.f2 * 1.7 + q.p2).sin());
            let x = t * s * 0.32 + q.p3;
            let slot = x.floor();
            let fr = x - slot;
            let dip = if hash(i, slot as i64 as u32) < 0.16 {
                let b = (fr * std::f32::consts::PI).sin();
                1.0 - 0.80 * b * b
            } else {
                1.0
            };
            base * dip
        }
        Pattern::Sparkle => {
            let x = t * s * 1.1 + q.p3;
            let slot = x.floor();
            let fr = x - slot;
            let flash = if hash(i, slot as i64 as u32) < 0.20 {
                (fr * 18.0).min(1.0) * (-fr * 4.5).exp()
            } else {
                0.0
            };
            0.42 + 0.58 * flash
        }
        Pattern::Chase => {
            let ph = t * s * 0.9;
            let c = 0.5 + 0.5 * (TAU * (fi / 4.0 - ph)).cos();
            0.10 + 0.90 * c * c * c
        }
        Pattern::Alternate => {
            let ph = 0.5 + 0.5 * (t * s * 1.6).sin();
            let v = if i % 2 == 0 { ph } else { 1.0 - ph };
            0.08 + 0.92 * smooth(v * 1.15 - 0.075)
        }
        Pattern::Wave => {
            let w = 0.5 + 0.5 * (t * s * 2.2 - fi * 0.42).sin();
            0.14 + 0.86 * w * w
        }
        Pattern::Breathe => {
            let w = 0.5 + 0.5 * (t * s * 0.9 + fi * 0.06).sin();
            0.22 + 0.78 * w.powf(1.5)
        }
        Pattern::Blink => {
            let x = t * s * 0.9 + q.p3;
            let slot = x.floor();
            let fr = x - slot;
            let on = |k: f32| if hash(i, k as i64 as u32) < 0.62 { 1.0 } else { 0.06 };
            let now = on(slot);
            let prev = on(slot - 1.0);
            prev + (now - prev) * smooth(fr / 0.08)
        }
    };
    (v * q.vary).clamp(0.0, 1.0)
}

/// Colour of bulb `i` at time `t` as 0..1 sRGB.
pub fn color(s: &Settings, palette: &[[u8; 3]], t: f32, i: u32, q: &Quirks) -> [f32; 3] {
    let n = palette.len().max(1);
    let base_slot = if s.shuffle {
        // shuffled but never the same colour as the previous bulb
        let a = (q.shuffle * n as f32) as usize % n;
        let prev = (hash(i.wrapping_sub(1).wrapping_add(7_000), 7) * n as f32) as usize % n;
        if a == prev && n > 1 { (a + 1) % n } else { a }
    } else {
        i as usize % n
    };
    let to_f = |c: [u8; 3]| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0];
    if !(s.color_flow || s.pattern == Pattern::ColorShift) || n == 1 {
        return to_f(palette[base_slot]);
    }
    let pos = base_slot as f32 + t * s.speed * 0.30;
    let k = pos.floor();
    let f = pos - k;
    let a = to_f(palette[(k as i64).rem_euclid(n as i64) as usize]);
    let b = to_f(palette[((k as i64) + 1).rem_euclid(n as i64) as usize]);
    // hold each colour, then glide to the next
    let m = smooth((f - 0.55) / 0.45);
    [a[0] + (b[0] - a[0]) * m, a[1] + (b[1] - a[1]) * m, a[2] + (b[2] - a[2]) * m]
}

/// Random twinkle layered over the pattern: a multiplier around 1.0 (dips below
/// for a dimming twinkle, rises above for a sparkle).
pub fn twinkle(tw: &Twinkle, t: f32, i: u32, q: &Quirks) -> f32 {
    if !tw.enabled {
        return 1.0;
    }
    let d = tw.duration.max(0.1);
    // every bulb gets its own slot grid so twinkles never line up
    let x = t / d + q.p3 * 7.3;
    let slot = x.floor();
    let fr = x - slot;
    let key = slot as i64 as u32;
    let chance = (tw.rate / 60.0 * d).min(0.95);
    let mut m = 1.0;
    if hash(i.wrapping_add(0x5EED), key) < chance {
        let b = (fr * std::f32::consts::PI).sin();
        let b = b * b;
        m = if hash(i.wrapping_add(0xF1A5), key) < tw.sparkle { 1.0 + 0.45 * b } else { 1.0 - tw.depth * b };
    }
    if tw.shimmer > 0.0 {
        let n = 0.5 + 0.5 * (0.6 * (t * 9.0 * q.f1 + q.p1).sin() + 0.4 * (t * 15.3 * q.f2 + q.p2).sin());
        m *= 1.0 - tw.shimmer * 0.35 * n;
    }
    m
}

/// Final brightness of a bulb: pattern x twinkle. Can go a little above 1 during a sparkle.
pub fn level(s: &Settings, t: f32, i: u32, q: &Quirks) -> f32 {
    (intensity(s.pattern, s.speed, t, i, q) * twinkle(&s.twinkle, t, i, q)).clamp(0.0, 1.45)
}

/// One live sparkle. Position is in glass units: (0,0) is the middle of the glass,
/// +-1 its edges; `around` ones sit outside it, `dist` glass-radii from the middle.
#[derive(Clone, Copy)]
pub struct Glint {
    pub x: f32,
    pub y: f32,
    pub around: bool,
    pub a: f32,
    pub scale: f32,
    pub rot: f32,
}

/// The sparkles on bulb `i` at time `t`. Stateless: each bulb has two independent
/// channels whose time is cut into slots; a hash decides whether a slot sparkles.
pub fn glints(sp: &Sparkles, t: f32, i: u32, out: &mut Vec<Glint>) {
    if !sp.enabled {
        return;
    }
    let life = sp.duration;
    let p = (sp.rate / 60.0 * life * 0.5).min(1.0);
    for ch in 0..2u32 {
        let seed = i.wrapping_mul(2).wrapping_add(ch).wrapping_add(0x51A7);
        let x = t / life + hash(seed, 77) * 10.0;
        let slot = x.floor() as i64 as u32;
        let fr = x - x.floor();
        if hash(seed, slot.wrapping_mul(3).wrapping_add(1)) >= p {
            continue;
        }
        let h = |k: u32| hash(seed ^ slot.wrapping_mul(0x9E37_79B9), k);
        // pops in fast, fades slowly, with a little flicker on the way out
        let env = (fr * 9.0).min(1.0) * (1.0 - fr).powf(1.4) * (0.85 + 0.15 * (fr * 40.0 + h(6) * 6.0).sin());
        if env <= 0.01 {
            continue;
        }
        let around = h(1) < sp.spread;
        let (gx, gy) = if around {
            let ang = h(2) * std::f32::consts::TAU;
            let d = 1.3 + h(3) * 1.5;
            (ang.cos() * d, ang.sin() * d)
        } else {
            ((h(2) - 0.5) * 1.2, (h(3) - 0.5) * 1.3)
        };
        let scale = sp.size * (0.6 + 0.5 * h(4)) * (0.7 + 0.3 * env) * if around { 0.8 } else { 1.0 };
        let rot = (h(5) - 0.5) * 0.7 + fr * 0.6;
        out.push(Glint { x: gx, y: gy, around, a: env, scale, rot });
    }
}
