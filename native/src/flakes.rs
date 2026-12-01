//! Procedural snowflake crystals. Each design is built from a seed as a set of
//! line segments in a unit circle with six-fold symmetry (one arm, mirrored,
//! rotated six times). The overlay rasterizes them into small sprites; the
//! settings preview draws the same segments directly.

use crate::anim::hash;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub a: (f32, f32),
    pub b: (f32, f32),
    /// Stroke width in unit-radius space.
    pub w: f32,
}

fn rot((x, y): (f32, f32), ang: f32) -> (f32, f32) {
    let (s, c) = ang.sin_cos();
    (x * c - y * s, x * s + y * c)
}

/// One crystal design, unit radius, centred at the origin.
pub fn crystal(seed: u32) -> Vec<Seg> {
    let r = |k: u32| hash(seed.wrapping_mul(7919).wrapping_add(13), k);
    // one arm along +x; `half` holds segments on the arm and its upper side
    let mut half: Vec<Seg> = Vec::new();
    let kind = (r(0) * 5.0) as u32; // 0 dendrite, 1 fern, 2 plate, 3 star, 4 needle-tipped
    let spine_w = 0.055 + r(1) * 0.04;
    let tip = 0.92 + r(2) * 0.08;
    half.push(Seg { a: (0.0, 0.0), b: (tip, 0.0), w: spine_w });

    let ang = PI / 3.0 * (0.85 + r(3) * 0.3); // branch angle, near 60 degrees
    let (ca, sa) = (ang.cos(), ang.sin());
    let branch = |half: &mut Vec<Seg>, at: f32, len: f32, w: f32| {
        half.push(Seg { a: (at, 0.0), b: (at + ca * len, sa * len), w });
    };

    match kind {
        0 => {
            // stellar dendrite: a few long side branches, sometimes with twigs
            let n = 2 + (r(4) * 3.0) as u32;
            for j in 0..n {
                let at = 0.25 + (j as f32 + r(10 + j) * 0.4) / n as f32 * 0.62;
                let len = (0.18 + r(20 + j) * 0.26) * (1.0 - at * 0.55);
                branch(&mut half, at, len, spine_w * 0.8);
                if r(30 + j) < 0.5 {
                    // twig off the branch, parallel to the spine
                    let bx = at + ca * len * 0.55;
                    let by = sa * len * 0.55;
                    half.push(Seg { a: (bx, by), b: (bx + len * 0.35, by), w: spine_w * 0.6 });
                }
            }
        }
        1 => {
            // fern: many short, closely packed branches
            let n = 6 + (r(4) * 5.0) as u32;
            for j in 0..n {
                let at = 0.2 + j as f32 / n as f32 * 0.72;
                let len = 0.08 + 0.14 * (1.0 - (at - 0.5).abs() * 1.6).max(0.2) * (0.8 + r(20 + j) * 0.4);
                branch(&mut half, at, len, spine_w * 0.55);
            }
        }
        2 => {
            // sectored plate: a hexagonal plate with ridges, small arms beyond it
            let p = 0.38 + r(4) * 0.2;
            let edge_a = (p, 0.0);
            let edge_b = rot((p, 0.0), PI / 3.0);
            half.push(Seg { a: edge_a, b: ((edge_a.0 + edge_b.0) * 0.5, (edge_a.1 + edge_b.1) * 0.5), w: spine_w * 0.9 });
            // ridge lines parallel to the plate edge
            for k in 1..3 {
                let q = p * k as f32 / 3.0;
                let ea = (q, 0.0);
                let eb = rot((q, 0.0), PI / 3.0);
                half.push(Seg { a: ea, b: ((ea.0 + eb.0) * 0.5, (ea.1 + eb.1) * 0.5), w: spine_w * 0.45 });
            }
            branch(&mut half, p + (tip - p) * 0.5, 0.12 + r(5) * 0.1, spine_w * 0.7);
        }
        3 => {
            // simple star with little plates at the tips
            let ts = 0.12 + r(4) * 0.08;
            let c = (tip - ts, 0.0);
            for k in 0..3 {
                let a0 = rot((ts, 0.0), k as f32 * PI / 3.0);
                let a1 = rot((ts, 0.0), (k + 1) as f32 * PI / 3.0);
                half.push(Seg { a: (c.0 + a0.0, a0.1), b: (c.0 + a1.0, a1.1), w: spine_w * 0.6 });
            }
            branch(&mut half, 0.45, 0.14 + r(5) * 0.08, spine_w * 0.7);
        }
        _ => {
            // needle-tipped: arrow heads along the arm
            let n = 2 + (r(4) * 2.0) as u32;
            for j in 0..n {
                let at = 0.4 + j as f32 / n as f32 * 0.5;
                let len = 0.1 + r(20 + j) * 0.1;
                let back = ang + PI / 3.0 * 0.5;
                half.push(Seg { a: (at, 0.0), b: (at - back.cos().abs() * len, back.sin() * len), w: spine_w * 0.7 });
            }
        }
    }
    // inner hexagon on some designs
    if r(6) < 0.45 && kind != 2 {
        let p = 0.14 + r(7) * 0.14;
        let a = (p, 0.0);
        let b = rot((p, 0.0), PI / 3.0);
        half.push(Seg { a, b: ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5), w: spine_w * 0.55 });
    }

    // mirror across the arm and rotate around six times
    let mut out = Vec::with_capacity(half.len() * 12);
    for k in 0..6 {
        let ang = k as f32 * TAU / 6.0;
        for s in &half {
            out.push(Seg { a: rot(s.a, ang), b: rot(s.b, ang), w: s.w });
            if s.a.1.abs() > 1e-4 || s.b.1.abs() > 1e-4 {
                let m = |p: (f32, f32)| (p.0, -p.1);
                out.push(Seg { a: rot(m(s.a), ang), b: rot(m(s.b), ang), w: s.w });
            }
        }
    }
    out
}

fn dist_to_seg(px: f32, py: f32, s: &Seg) -> f32 {
    let (ax, ay) = s.a;
    let (bx, by) = s.b;
    let (dx, dy) = (bx - ax, by - ay);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let (qx, qy) = (ax + dx * t - px, ay + dy * t - py);
    (qx * qx + qy * qy).sqrt()
}

/// Square premultiplied BGRA sprite of a crystal with radius `rad` px, tinted.
/// Returns (pixels, side length).
pub fn rasterize(segs: &[Seg], rad: f32, tint: [f32; 3]) -> (Vec<u8>, u32) {
    let side = (rad * 2.0 + 4.0).ceil() as u32;
    let c = side as f32 * 0.5;
    let mut px = vec![0u8; (side * side * 4) as usize];
    // lines thinner than ~1px get faded instead of drawn too thin
    let min_w = 1.0;
    for y in 0..side {
        for x in 0..side {
            let ux = (x as f32 + 0.5 - c) / rad;
            let uy = (y as f32 + 0.5 - c) / rad;
            if ux * ux + uy * uy > 1.25 {
                continue;
            }
            let mut a = 0.0f32;
            for s in segs {
                let wpx = s.w * rad;
                let (hw, fade) = if wpx < min_w { (min_w * 0.5, wpx / min_w) } else { (wpx * 0.5, 1.0) };
                let d = dist_to_seg(ux, uy, s) * rad;
                let cov = (hw + 0.5 - d).clamp(0.0, 1.0) * fade;
                a = a.max(cov);
                if a >= 1.0 {
                    break;
                }
            }
            // a faint glow around the arms so small flakes read well on any background
            let core = (1.0 - (ux * ux + uy * uy).sqrt()).clamp(0.0, 1.0);
            a = (a + core * core * 0.12).min(1.0);
            let i = ((y * side + x) * 4) as usize;
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            px[i] = q(tint[2] * a);
            px[i + 1] = q(tint[1] * a);
            px[i + 2] = q(tint[0] * a);
            px[i + 3] = q(a);
        }
    }
    (px, side)
}

/// Put a soft dark rim behind a sprite (premultiplied BGRA, square `side`) so it
/// reads on white. On dark backgrounds the rim all but vanishes. The sprite's
/// 2px padding leaves room for the 1px spread plus 1px blur.
pub fn add_edge(px: &mut [u8], side: u32, strength: f32) {
    let n = side as usize;
    let a: Vec<f32> = (0..n * n).map(|i| px[i * 4 + 3] as f32 / 255.0).collect();
    let at = |x: isize, y: isize| -> f32 {
        if x < 0 || y < 0 || x >= n as isize || y >= n as isize { 0.0 } else { a[y as usize * n + x as usize] }
    };
    // spread by 1px, then soften with a 3x3 blur
    let mut grow = vec![0f32; n * n];
    for y in 0..n as isize {
        for x in 0..n as isize {
            let mut m = 0f32;
            for (dx, dy, w) in [(0, 0, 1.0), (1, 0, 1.0), (-1, 0, 1.0), (0, 1, 1.0), (0, -1, 1.0), (1, 1, 0.7), (-1, 1, 0.7), (1, -1, 0.7), (-1, -1, 0.7)] {
                m = m.max(at(x + dx, y + dy) * w);
            }
            grow[y as usize * n + x as usize] = m;
        }
    }
    let k = [[1.0, 2.0, 1.0], [2.0, 4.0, 2.0], [1.0, 2.0, 1.0f32]];
    let (dr, dg, db) = (0.06f32, 0.08, 0.13); // deep blue-grey, reads as shade not a black line
    for y in 0..n {
        for x in 0..n {
            let mut s = 0f32;
            for j in 0..3 {
                for i in 0..3 {
                    let (xx, yy) = (x as isize + i as isize - 1, y as isize + j as isize - 1);
                    if xx >= 0 && yy >= 0 && xx < n as isize && yy < n as isize {
                        s += grow[yy as usize * n + xx as usize] * k[j][i];
                    }
                }
            }
            let sa = (s / 16.0 * strength * 1.5).min(0.9);
            if sa <= 0.0 {
                continue;
            }
            // flake over shadow (premultiplied): out = F + S * (1 - Fa)
            let i = (y * n + x) * 4;
            let fa = px[i + 3] as f32 / 255.0;
            let keep = sa * (1.0 - fa);
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            px[i] = q(px[i] as f32 / 255.0 + db * keep);
            px[i + 1] = q(px[i + 1] as f32 / 255.0 + dg * keep);
            px[i + 2] = q(px[i + 2] as f32 / 255.0 + dr * keep);
            px[i + 3] = q(fa + keep);
        }
    }
}

/// Soft round snow particle of radius `rad`.
pub fn dot(rad: f32, tint: [f32; 3]) -> (Vec<u8>, u32) {
    let side = (rad * 2.0 + 4.0).ceil() as u32;
    let c = side as f32 * 0.5;
    let mut px = vec![0u8; (side * side * 4) as usize];
    for y in 0..side {
        for x in 0..side {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let d = (dx * dx + dy * dy).sqrt() / rad;
            // solid-ish centre with a soft rim
            let a = if d >= 1.0 { 0.0 } else { (1.0 - d * d).powf(1.6) };
            let i = ((y * side + x) * 4) as usize;
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            px[i] = q(tint[2] * a);
            px[i + 1] = q(tint[1] * a);
            px[i + 2] = q(tint[0] * a);
            px[i + 3] = q(a);
        }
    }
    (px, side)
}
