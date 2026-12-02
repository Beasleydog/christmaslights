//! The storybook sleigh: a red sleigh on curled gold runners, its driver, a sack
//! of presents, and a team of four reindeer galloping through the air on reins.

use crate::critter::{self, Breed};
use crate::gfx::Gpu;
use crate::ink::{alpha, hex, shade, Ink, Rgba, Xf};

const BODY: [(f32, f32); 19] = [
    (-40.0, -6.0),
    (28.0, -6.0),
    (36.0, -9.0),
    (40.0, -16.0),
    (40.0, -24.0),
    (37.0, -30.0),
    (33.0, -32.0),
    (29.5, -30.0),
    (30.5, -25.5),
    (24.0, -20.0),
    (-20.0, -21.0),
    (-28.0, -26.0),
    (-34.0, -36.0),
    (-37.0, -44.0),
    (-42.0, -47.5),
    (-47.0, -44.5),
    (-46.0, -38.0),
    (-43.0, -30.0),
    (-42.0, -16.0),
];

/// Where the team's two pairs run, relative to the sleigh (local units).
const PAIRS: [(f32, f32); 2] = [(92.0, 2.0), (150.0, -3.0)];
const DEER_SCALE: f32 = 0.82;

/// Draw the whole sleigh. `root` places it (facing +x, one unit per DIP scaled).
/// `phase` is the team's gallop cycle, `wave` raises the driver's free arm.
pub fn draw(ink: &mut Ink, gpu: &Gpu, root: Xf, line: f32, t: f32, phase: f32, wave: f32, palette: &[Rgba]) {
    let col = |i: usize| if palette.is_empty() { hex(0xc23a2f) } else { palette[i % palette.len()] };

    // deer roots in sleigh space, far one of each pair first
    let mut deer: Vec<(Xf, bool, f32)> = Vec::new();
    for (pi, &(px, py)) in PAIRS.iter().enumerate() {
        for far in [true, false] {
            let off = if far { (7.0, -6.0) } else { (0.0, 0.0) };
            let bob = (phase * std::f32::consts::TAU + pi as f32 * 1.3 + if far { 0.7 } else { 0.0 }).sin() * 1.5;
            let xf = root.then(&Xf { x: px + off.0, y: py + off.1 + bob, ..Xf::ID }).then(&Xf { a: DEER_SCALE, d: DEER_SCALE, ..Xf::ID });
            deer.push((xf, far, pi as f32 * 0.17 + if far { 0.09 } else { 0.0 }));
        }
    }
    // the far deer go behind the reins and sleigh, the near ones in front
    let draw_deer = |ink: &mut Ink, xf: Xf, far: bool, off: f32| {
        let p = critter::Pose { phase: phase + off, run: 1.0, amp: 1.0, air: true, look: -0.08, tail: 0.3 * (t * 5.0).sin(), ear: 0.25 * (t * 7.0 + off * 9.0).sin(), t, seed: 7 + (off * 100.0) as u32, ..Default::default() };
        ink.begin(xf, hex(0x24170f), line, 1.0);
        critter::draw(ink, gpu, Breed::Reindeer, &p, far);
    };
    for &(xf, far, off) in &deer {
        if far {
            draw_deer(ink, xf, far, off);
        }
    }

    // traces: sleigh to the first pair, first pair to the second
    ink.begin(root, hex(0x24170f), line * 0.6, 1.0);
    ink.details(true);
    let trace = hex(0x4a2c1a);
    let chest = |px: f32, py: f32| (px + 9.0 * DEER_SCALE, py - 21.0 * DEER_SCALE);
    let rump = |px: f32, py: f32| (px - 12.0 * DEER_SCALE, py - 19.0 * DEER_SCALE);
    let a = chest(PAIRS[0].0, PAIRS[0].1);
    let b = rump(PAIRS[1].0, PAIRS[1].1);
    let r0 = rump(PAIRS[0].0, PAIRS[0].1);
    sag(ink, (38.0, -14.0), r0, 3.0, 1.4, trace);
    sag(ink, a, b, 2.0, 1.4, trace);
    for k in 0..3 {
        let u = (k as f32 + 0.5) / 3.0;
        let x = 38.0 + (r0.0 - 38.0) * u;
        let y = -14.0 + (r0.1 + 14.0) * u + 2.0;
        ink.circle(x, y + 1.5 + 0.6 * (t * 9.0 + k as f32).sin(), 1.5, hex(0xe3b34c));
    }
    ink.details(false);
    ink.flush(gpu);

    // the sleigh, its driver and the sack
    ink.begin(root, hex(0x24170f), line, 1.0);
    // sack of presents behind the seat
    ink.rect(-39.0, -47.0, 8.0, 8.0, 1.0, col(0));
    ink.rect(-31.0, -50.0, 9.0, 9.0, 1.0, col(1));
    ink.rect(-35.0, -42.0, 6.0, 6.0, 1.0, col(2));
    ink.ell(-31.0, -33.0, 11.0, 11.5, hex(0xa0784e));
    ink.details(true);
    ink.line(-35.0, -47.0, -35.0, -39.0, 1.3, hex(0xfff3c4));
    ink.line(-26.5, -50.0, -26.5, -41.0, 1.4, hex(0xfff3c4));
    ink.ell(-28.0, -30.0, 6.0, 7.0, shade(hex(0xa0784e), 1.1));
    ink.path(&[(-40.0, -40.0), (-31.0, -42.5), (-22.0, -40.0)], 1.3, hex(0x6b4a2c));
    ink.details(false);

    // driver
    let red = hex(0xc23a2f);
    let white = hex(0xf6f4ef);
    // free arm, waving when asked
    let (wx, wy) = (-9.0 + 3.0 * wave * (t * 10.0).sin(), -38.0 - 18.0 * wave);
    ink.line(-6.0, -37.0, wx, wy + 8.0 * (1.0 - wave), 4.6, red);
    ink.circle(wx, wy + 8.0 * (1.0 - wave), 2.5, hex(0x2f6e52));
    ink.ell(-6.0, -30.0, 11.0, 12.0, red);
    ink.circle(-2.0, -46.0, 6.0, hex(0xf1c9a5));
    let flap = 1.5 * (t * 6.0).sin();
    ink.poly(&[(-8.5, -49.0), (4.0, -51.0), (-5.0, -60.0), (-16.0 + flap, -58.5)], red);
    ink.circle(-16.5 + flap, -57.5, 2.7, white);
    ink.ell(1.5, -41.5, 5.8, 6.0, white);
    ink.details(true);
    ink.rect(-9.5, -53.0, 14.5, 3.8, 1.8, white);
    ink.line(-1.0, -40.0, 1.0, -22.0, 2.4, white);
    ink.ell(3.2, -45.0, 2.6, 1.3, white);
    ink.circle(5.2, -46.6, 1.4, hex(0xe08a7a));
    ink.circle(2.6, -48.3, 0.9, hex(0x1a120d));
    ink.details(false);
    // reins hand
    ink.line(-2.0, -37.0, 12.0, -31.0, 4.4, red);
    ink.circle(13.0, -31.0, 2.5, hex(0x2f6e52));

    // runners and struts behind the body
    let gold = hex(0xe3b34c);
    ink.path(&[(-48.0, 2.0), (30.0, 2.0), (40.0, 0.5), (46.0, -4.5), (46.5, -10.5), (42.0, -13.0), (38.5, -10.0)], 2.6, gold);
    for (x0, x1) in [(-30.0, -32.0), (0.0, 0.0), (24.0, 26.0)] {
        ink.line(x0, -7.0, x1, 1.5, 1.9, gold);
    }
    ink.poly(&BODY, red);
    ink.details(true);
    ink.poly(&[(-40.5, -6.0), (28.0, -6.0), (34.5, -9.5), (-41.0, -11.5)], hex(0x9e2a22));
    ink.path(&[(-42.0, -46.5), (-36.0, -42.0), (-31.0, -32.0), (-26.0, -24.5), (-19.0, -20.0), (24.0, -19.0), (30.5, -25.0)], 1.7, gold);
    ink.circle(-30.0, -14.5, 4.5, gold);
    ink.circle(-30.0, -14.5, 3.0, red);
    ink.circle(-28.6, -15.6, 1.2, gold);
    ink.path(&[(-22.0, -12.0), (6.0, -12.5), (22.0, -12.0)], 1.0, alpha(gold, 0.8));
    ink.ell(14.0, -27.0, 3.0, 1.2, alpha(hex(0xffffff), 0.25));
    ink.details(false);
    ink.flush(gpu);

    // reins from the driver's hand to each near deer's collar
    ink.begin(root, hex(0x24170f), line * 0.6, 1.0);
    ink.details(true);
    for &(px, py) in PAIRS.iter() {
        let collar = (px + 14.5 * DEER_SCALE, py - 31.0 * DEER_SCALE);
        sag(ink, (13.0, -31.0), collar, 6.0, 1.0, hex(0x2a1a12));
    }
    ink.details(false);
    ink.flush(gpu);

    for &(xf, far, off) in &deer {
        if !far {
            draw_deer(ink, xf, far, off);
        }
    }
}

/// A rope between two points, sagging by `drop`.
fn sag(ink: &mut Ink, a: (f32, f32), b: (f32, f32), drop: f32, w: f32, col: Rgba) {
    let n = 8;
    let pts: Vec<(f32, f32)> = (0..=n)
        .map(|i| {
            let u = i as f32 / n as f32;
            (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u + drop * 4.0 * u * (1.0 - u))
        })
        .collect();
    ink.path(&pts, w, col);
}

/// Where presents leave the sack, in sleigh space.
pub const SACK: (f32, f32) = (-31.0, -30.0);
/// Back of the runners, where the trail of sparkles comes off.
pub const TAIL: (f32, f32) = (-46.0, 2.0);
/// Rough extent, for keeping it on screen.
pub const LEFT: f32 = -50.0;
pub const RIGHT: f32 = 190.0;
