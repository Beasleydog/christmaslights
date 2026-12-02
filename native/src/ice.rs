//! Frost accumulates between sockets and takes its tint from both lamps.
use crate::{
    anim::hash,
    artwork::{Art, Ink},
};
use std::time::Instant;

pub struct Crystal {
    pub born: Instant,
    pub event: Option<(Instant, bool, f32)>, // falling drop or snapped crystal, original length
}
pub fn fraction(i: usize) -> f32 {
    0.23 + 0.54 * hash(i as u32, 32)
}
pub fn length(i: usize, maximum: f32) -> f32 {
    maximum * (0.22 + 0.78 * hash(i as u32, 41).powf(1.4))
}
pub fn light(a: ([f32; 3], f32), b: ([f32; 3], f32), f: f32, brightness: f32) -> Ink {
    let mut c = [0.; 4];
    for j in 0..3 {
        c[j] = (0.12 + brightness * (a.0[j] * a.1 * (1. - f) + b.0[j] * b.1 * f) * 0.88).min(1.);
    }
    c[3] = 0.72;
    c
}
pub fn draw(a: &Art, i: usize, h: f32, c: Ink, lean: f32) {
    if h < 0.5 {
        return;
    }
    let w = (0.84 * h.sqrt()).min(5.6);
    let tip = (lean + (hash(i as u32, 37) - 0.5) * w, h);
    a.tri((-w, 0.), (w, 0.), tip, [0.18, 0.35, 0.43, 0.66]);
    // A frozen bead where runoff wraps the wire, then a broken shoulder of ice.
    a.oval((0., 0.4), w * 1.06, (w * 0.38).min(1.6), [0.47,0.71,0.78,0.65]);
    a.tri((-w, 0.), (0.4 * w, 0.), tip, c);
    a.tri((-w, 0.), (-w * 0.87, h * 0.22), tip, [c[0], c[1], c[2], 0.56]);
    a.tri((0.25 * w, 0.), (0.82 * w, 0.), tip, [0.79, 0.95, 1., 0.76]);
    for f in [0.14, 0.31, 0.56] {
        let axis = tip.0 * f;
        a.line(
            (axis - w * (1. - f), h * f),
            (axis + w * 0.45 * (1. - f), h * f + 0.5),
            0.65,
            [0.88, 0.98, 1., 0.7],
        );
    }
}
