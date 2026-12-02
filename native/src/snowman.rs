//! Packed snowballs rise in sequence from a common foot in the drift.
use crate::{
    anim::hash,
    artwork::{Art, Ink},
};
pub fn draw(a: &Art, seed: u32, build: f32, head_age: Option<f32>, blink: bool, scarf: Ink) {
    let lean = hash(seed, 4) * 3. - 1.5;
    let size = 0.9 + hash(seed, 2) * 0.18;
    let stage = |start: f32| ((build - start) / 0.36).clamp(0., 1.);
    let (base, middle, head) = (stage(0.), stage(0.30), stage(0.64));
    let coal = [0.11, 0.14, 0.16, 1.];
    let wood = [0.32, 0.22, 0.16, 1.];
    let ball = |x: f32, y: f32, r: f32, k: f32| {
        if k < 0.01 {
            return;
        }
        a.oval((x, y), r * k, r * k * 0.94, [0.33, 0.46, 0.53, 1.]);
        a.oval(
            (x - 0.3 * k, y - 0.55 * k),
            (r - 0.45) * k,
            (r - 0.7) * k * 0.94,
            [0.79, 0.88, 0.93, 1.],
        );
        a.oval(
            (x - r * k * 0.17, y - r * k * 0.18),
            r * k * 0.77,
            r * k * 0.67,
            [0.97, 0.98, 1., 1.],
        );
    };
    let body = -8.8 * base * size;
    let chest = body - 11.4 * middle * size;
    if middle > 0.1 {
        for sign in [-1., 1.] {
            let elbow = (lean + sign * 11. * middle, chest - 2. * middle);
            let hand = (
                lean + sign * 15. * middle,
                chest - (5. + hash(seed, 13 + ((sign + 1.) as u32)) * 5.) * middle,
            );
            a.line((lean, chest + 2.), elbow, 1.55, wood);
            a.line(elbow, hand, 1.15, wood);
            a.line(
                elbow,
                (elbow.0 + sign * 1.6, elbow.1 - 3.8 * middle),
                0.9,
                wood,
            );
        }
    }
    ball(-(1. - base) * 8., body, 10.6 * size, base);
    ball(lean + (1. - middle) * 5., chest, 7.7 * size, middle);
    if middle > 0.86 {
        a.oval((lean + 1., chest + 1.), 1.05, 1., coal);
        a.oval((lean + 1.4, chest + 4.), 0.8, 0.8, coal);
        a.line(
            (lean - 4., chest - 4.),
            (lean + 4.6, chest - 4.7),
            2.9,
            scarf,
        );
        a.line(
            (lean - 3., chest - 4.),
            (lean - 5.6, chest + 2.3),
            2.4,
            scarf,
        );
    }
    if head < 0.01 {
        return;
    }
    let flight = head_age.unwrap_or(0.);
    if flight > 1.05 {
        return;
    }
    let hx = lean * 1.6 + 11. * flight;
    let hy = chest - 8.5 * head * size + (43. * flight * flight - 8. * flight);
    ball(hx, hy, 5.9 * size, head);
    if head > 0.8 {
        let eye = if blink { 0.32 } else { 0.83 };
        for x in [-1.9, 1.45] {
            a.oval((hx + x, hy - 1.3), 0.83, eye, coal);
        }
        a.tri(
            (hx, hy - 0.35),
            (hx + 5.1, hy + 0.65),
            (hx, hy + 1.45),
            [0.91, 0.43, 0.12, 1.],
        );
        for (x, y) in [(-2.3, 1.5), (-1.1, 2.35), (0.25, 2.6), (1.65, 2.15)] {
            a.oval((hx + x, hy + y), 0.49, 0.49, coal);
        }
    }
}
