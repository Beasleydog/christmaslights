//! The little gym on the Yard page: whoever's been fed can work a bit of it off.
//!
//! There are five machines, each a place to drop someone. They fall in from the yard, do
//! that workout their own way (`own`: everybody has their own moves on every machine, and
//! their own idea of a barbell), come out of it a step smaller with a puff, and hop back
//! out. A visit is `LEN` seconds by the clock from when they went in, so the settings
//! window (which draws it) and the yard (which lets them out at the end) agree without
//! talking about it.
//!
//! The room is drawn once and kept; only the stretch around whoever's working out is
//! drawn again each frame (`stage`). Units: the floor line is y = 0, up is negative,
//! x = 0 the middle of the room, `ROOM` wide and high.

use crate::critter::{self, Breed};
use crate::decor::{self, Deco};
use crate::feast::{self, Act};
use crate::gfx::Gpu;
use crate::ink::{alpha, hex, lerp, mix, shade, smoothstep, Ink, Rgba, Xf};
use crate::snowman;
use std::f32::consts::{PI, TAU};

/// The whole visit, s; the exercise itself; and when they've shrunk.
pub const LEN: f32 = 7.8;
const START: f32 = 1.15;
const STOP: f32 = 5.35;
const SLIM: f32 = 6.0;

/// The room's width and height, and how much of that is above the floor line.
pub const ROOM: (f32, f32) = (430.0, 124.0);
const WALL: f32 = 102.0;
pub const FLOOR: f32 = ROOM.1 - WALL;
/// How wide a stretch of it is drawn afresh around whoever's in.
pub const STAGE: f32 = 136.0;

/// How much smaller a visit makes anyone, times their usual size: a bit over what one
/// biscuit adds to begin with. The same on every machine.
const STEP: f32 = 0.18;

/// How big someone `size` times their usual size is after a visit. Nobody goes below
/// their usual size.
pub fn slimmer(size: f32) -> f32 {
    if size <= 1.0 { size } else { (size - STEP).max(1.0) }
}

/// How long turning someone away takes, and `t` seconds into it: how much the words are
/// pulsing (twice, 0 to 1), and how far over the machine's rocked.
pub const TURNED_AWAY: f32 = 0.9;
pub fn turned_away(t: f32) -> (f32, f32) {
    if !(0.0..TURNED_AWAY).contains(&t) {
        return (0.0, 0.0);
    }
    let left = 1.0 - t / TURNED_AWAY;
    ((t / TURNED_AWAY * TAU).sin().powi(2), 0.075 * left * left * (t * 24.0).sin())
}

/// Whether a visit would do anything for someone `size` times their usual size.
pub fn can_slim(size: f32) -> bool {
    size > 1.01
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Seconds since `since`; over with, if the clock's been put back.
pub fn elapsed(since: u64) -> f32 {
    now().checked_sub(since).map_or(LEN, |ms| (ms as f32 / 1000.0).min(LEN))
}

/// Who's working out, and how they look.
#[derive(Clone, Copy, Debug)]
pub enum Who {
    /// kind, seed, food taken off it, places among those filled again
    Thing(Deco, u32, u16, u16),
    Pet(Breed, u32),
    Man([f32; 3], snowman::Parts),
}

/// The machines, left to right: each has an equal share of the room.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Workout {
    Bench,
    Squats,
    Rope,
    Ball,
    Treadmill,
}

impl Workout {
    pub const ALL: [Workout; 5] = [Workout::Bench, Workout::Squats, Workout::Rope, Workout::Ball, Workout::Treadmill];

    pub fn from_u8(v: u8) -> Workout {
        Self::ALL[(v as usize).min(Self::ALL.len() - 1)]
    }
    pub fn name(self) -> &'static str {
        match self {
            Workout::Bench => "Bench press",
            Workout::Squats => "Squats",
            Workout::Rope => "Jump rope",
            Workout::Ball => "Bouncy ball",
            Workout::Treadmill => "Treadmill",
        }
    }
    /// The middle of its share of the room.
    pub fn x(self) -> f32 {
        let each = ROOM.0 / Self::ALL.len() as f32;
        // (the treadmill's screen sticks out to the right)
        (self as u8 as f32 + 0.5) * each - ROOM.0 * 0.5 - if self == Workout::Treadmill { 5.0 } else { 0.0 }
    }
}

fn bump(t: f32, a: f32, b: f32) -> f32 {
    if t > a && t < b { ((t - a) / (b - a) * PI).sin() } else { 0.0 }
}

fn during(t: f32, a0: f32, a1: f32, b0: f32, b1: f32) -> f32 {
    smoothstep(a0, a1, t) * (1.0 - smoothstep(b0, b1, t))
}

/// Settling after a knock at `a`: a quick wobble dying away.
fn boing(t: f32, a: f32) -> f32 {
    let u = t - a;
    if u < 0.0 { 0.0 } else { (u * 21.0).cos() * (-u * 7.0).exp() }
}

fn rot(a: f32) -> Xf {
    let (s, c) = a.sin_cos();
    Xf { a: c, b: s, c: -s, d: c, x: 0.0, y: 0.0 }
}

fn at(x: f32, y: f32) -> Xf {
    Xf { x, y, ..Xf::ID }
}

/// Everyone's drawn about the same height at their usual size, and grown ones bigger,
/// if not by quite as much: they have to fit in the room.
fn shown(size: f32) -> f32 {
    size.max(0.3).powf(0.78)
}

/// How someone takes to the bench.
#[derive(Clone, Copy, PartialEq)]
enum Lie {
    /// flat on their back, head to the left, pressing it off their chest
    Back,
    /// up on it, the weight in whatever they've got (`Grip`)
    Sat,
}

/// What they lift with, those who don't lie down to it.
#[derive(Clone, Copy, PartialEq)]
enum Grip {
    /// arms, paws or wings
    Hands,
    Mouth,
    /// on their antlers, or balanced on top
    Head,
    Claws,
}

/// Arms (or wings, or paws) to hold things with: the shoulders and so on, in the sketch
/// units of their body.
struct Limbs {
    l: (f32, f32),
    r: (f32, f32),
    len: f32,
    w: f32,
    col: Rgba,
    /// the hand
    hand: f32,
    skin: Rgba,
}

/// Those that come with a tree, a post or an egg: just them, as (where their feet are in
/// the sketch, half width, height).
pub fn just_them(kind: Deco) -> Option<((f32, f32), f32, f32)> {
    Who::Thing(kind, 0, 0, 0).apart().map(|a| (a.feet, a.hw, a.h))
}

impl Who {
    /// How big they're drawn at `size` (room units to the sketch unit), and how big that
    /// makes them: half width, height.
    fn fit(&self, size: f32) -> (f32, f32, f32) {
        let g = shown(size);
        let k0 = |hw: f32, h: f32| (33.0 / h).min(18.0 / hw);
        if let Some(a) = self.apart() {
            return (a.k * g, a.k * g * a.hw, a.k * g * a.h);
        }
        match *self {
            Who::Thing(d, ..) => {
                let (hw, h) = d.size();
                let k = k0(hw, h);
                match decor::perch(d) {
                    // (only what's on it grows)
                    Some((x, y, left, right)) => (k, k * hw.max(left * g - x).max(right * g + x), k * h.max(-y + (h + y) * g)),
                    None => (k * g, k * g * hw, k * g * h),
                }
            }
            Who::Pet(b, _) => {
                let (hw, h) = (b.half_len() * 1.1, b.height() * if b.is_dog() { 1.05 } else { 1.25 });
                // (antlers aren't to count against them, nor all that fluff for them)
                let k = if b.is_dog() { 25.0 / h } else { 35.0 / h } * g;
                (k, k * hw, k * h)
            }
            Who::Man(r, parts) => {
                let h = snowman::height(r, &parts);
                let k = k0(r[0] * 1.2, h) * g;
                (k, k * r[0], k * h)
            }
        }
    }

    fn lie(&self) -> Lie {
        if self.grip() == Grip::Hands && !matches!(self, Who::Thing(Deco::Bunny, ..)) { Lie::Back } else { Lie::Sat }
    }

    fn grip(&self) -> Grip {
        use Deco::*;
        match self {
            Who::Thing(Partridge | Goose | Swan | Fox | RockingHorse, ..) | Who::Pet(Breed::BlackDog, _) => Grip::Mouth,
            Who::Thing(JackInBox | Doves, ..) | Who::Pet(..) => Grip::Head,
            Who::Thing(Cardinal, ..) => Grip::Claws,
            _ => Grip::Hands,
        }
    }

    /// Seen from the side, and carries a weight on its back.
    fn saddled(&self) -> bool {
        use Deco::*;
        matches!(self, Who::Pet(..) | Who::Thing(Bunny | Fox | RockingHorse | Cardinal | Partridge | Goose | Swan, ..))
    }

    /// Those who come with something that isn't them, and leave it to one side.
    fn apart(&self) -> Option<Apart> {
        Some(match self {
            Who::Thing(Deco::Partridge, ..) => Apart { k: 1.5, hw: 9.5, h: 13.5, feet: (1.5, -34.2), beside: (-30.0, 0.0), size: 1.0 },
            Who::Thing(Deco::Owl, ..) => Apart { k: 1.12, hw: 7.0, h: 27.0, feet: (0.0, -28.2), beside: (-29.0, 0.0), size: 1.05 },
            Who::Thing(Deco::Goose, ..) => Apart { k: 1.25, hw: 13.0, h: 24.5, feet: (-4.0, 0.0), beside: (20.0, 8.0), size: 1.25 },
            _ => return None,
        })
    }

    fn limbs(&self) -> Option<Limbs> {
        use crate::trinkets as tr;
        use Deco::*;
        let skin = hex(0xf6d5b8);
        let two = |x: f32, y: f32, len: f32, w: f32, col: Rgba, hand: f32, skin: Rgba| Limbs { l: (-x, y), r: (x, y), len, w, col, hand, skin };
        Some(match *self {
            Who::Thing(kind, seed, ..) => {
                let q = decor::Pose::still(seed);
                match kind {
                    Bunny => { let c = hex(tr::pick(&q, &tr::BUNNY_FUR)); Limbs { l: (1.5, -7.0), r: (4.6, -6.4), len: 9.0, w: 2.6, col: c, hand: 1.7, skin: c } }
                    Teddy => { let c = hex(tr::pick(&q, &tr::TEDDY_FUR)); two(6.4, -16.0, 11.0, 4.8, c, 3.0, c) }
                    Penguin => { let c = hex(0x1d2129); Limbs { l: (-4.6, -13.6), r: (4.8, -13.0), len: 10.0, w: 3.0, col: c, hand: 0.0, skin: c } }
                    Owl => { let c = hex(0xe8e6e1); two(5.4, -41.0, 13.0, 4.2, c, 0.0, c) }
                    Elf => two(3.4, -19.5, 8.5, 2.4, hex(0x2f8f4e), 1.4, skin),
                    Yeti => { let c = hex(0xf1f5fb); two(9.0, -37.0, 22.0, 7.4, c, 4.4, c) }
                    Santa => two(7.0, -26.5, 13.0, 4.4, hex(0xc62828), 2.3, hex(0x17171c)),
                    Gingerbread => { let c = hex(0xb8743c); two(4.2, -13.0, 8.5, 4.2, c, 2.3, c) }
                    Angel => two(2.8, -18.4, 10.0, 2.4, hex(0xfbf8f1), 1.4, skin),
                    Nutcracker => two(6.0, -19.8, 10.0, 2.6, hex(tr::pick(&q, &tr::COAT)), 1.5, skin),
                    Drummer => two(5.0, -19.0, 10.0, 2.5, hex(0xc8322b), 1.4, skin),
                    Piper => two(4.6, -17.4, 10.0, 2.8, hex(tr::pick(&q, &tr::PIPER).0), 1.5, skin),
                    Grinch => { let c = hex(0x86b33c); two(3.2, -20.0, 11.0, 1.7, c, 1.6, c) }
                    _ => return None,
                }
            }
            Who::Man(r, parts) => {
                let c = snowman::centres(r, &parts, 0.0)[1];
                let col = hex(0x5b3a24);
                let (x, y) = (r[1] * 0.8, c.1 - r[1] * 0.12);
                Limbs { l: (c.0 - x, y), r: (c.0 + x, y), len: r[1] * 1.6, w: (r[1] * 0.12).max(1.2), col, hand: r[1] * 0.13, skin: col }
            }
            Who::Pet(..) => return None,
        })
    }

    /// Has legs to run on.
    fn runs(&self) -> bool {
        match self {
            Who::Pet(..) => true,
            Who::Thing(d, ..) => d.walks(),
            Who::Man(..) => false,
        }
    }

    /// How many times they go at it: the quick ones more, the ponderous ones fewer.
    fn goes(&self, w: Workout) -> f32 {
        use Deco::*;
        let quick: f32 = match self {
            Who::Thing(Bunny | Elf | Cardinal | Drummer, ..) | Who::Pet(Breed::BlackDog, _) => 1.0,
            Who::Thing(Yeti | Santa | Swan | Teddy, ..) | Who::Pet(Breed::Moose, _) => -1.0,
            _ => 0.0,
        };
        match w {
            Workout::Bench | Workout::Squats => 5.0 + quick,
            Workout::Rope => 8.0 + 2.0 * quick,
            Workout::Ball => 6.0 + quick,
            Workout::Treadmill => 0.0,
        }
    }

    /// How many they've done, `t` seconds in.
    pub fn count(&self, w: Workout, t: f32) -> u32 {
        (progress(t) * self.goes(w) + 0.35).floor() as u32
    }
}

fn progress(t: f32) -> f32 {
    ((t - START) / (STOP - START)).clamp(0.0, 1.0)
}

/// See `Who::apart`: how big they're drawn by themselves (room units to the sketch unit;
/// half width and height, sketch units) and where their feet are in the sketch; where the
/// rest of it waits, and how big.
struct Apart {
    k: f32,
    hw: f32,
    h: f32,
    feet: (f32, f32),
    beside: (f32, f32),
    size: f32,
}

/// How far they've got from it, 0..1: hopped off once it's landed, and back on to leave.
fn hopped_off(t: f32) -> f32 {
    during(t, 0.58, 0.92, 6.94, 7.22)
}

/// How someone's holding themselves this frame.
#[derive(Clone, Copy, Default)]
struct Hold {
    /// moved (room units), tipped about a point `pivot` of the way up, turned about on
    /// the spot
    x: f32,
    y: f32,
    rot: f32,
    pivot: f32,
    spin: f32,
    /// squashed: taller or shorter by this much
    sy: f32,
    /// arms or wings up, one waving, legs going, and how far through a stride
    up: f32,
    wave: f32,
    run: f32,
    phase: f32,
    air: bool,
    /// wings going, right off the ground
    fly: bool,
    crouch: f32,
    look: f32,
    /// the head raised and tipped
    hy: f32,
    hr: f32,
    joy: bool,
    strain: f32,
    /// a dog's sit and bow, a deer's head down
    sit: f32,
    bow: f32,
    graze: f32,
    belly: f32,
    /// its own special bit (`Act::ext`)
    ext: f32,
    /// a snowman's head, up off the rest of him
    pop: f32,
    /// what they're lifting: moved from where it'd be, and tipped
    bar: (f32, f32),
    tip: f32,
    /// thumps on the floor hard enough to shake the place
    quake: f32,
    /// their own little something floating off them, 0..1
    fx: f32,
}

const BENCH: f32 = 15.0;
const BELT: f32 = 8.0;
const BALL: f32 = 11.0;
const RACK: f32 = 38.0;

/// Where they've got to, for `own` to work from.
struct Beat {
    t: f32,
    /// 0..1 at it
    e: f32,
    /// how far through this go, and into it (down, up, or off the ground), 0..1
    f: f32,
    d: f32,
    /// which go it is, and which side that puts it on
    i: i32,
    side: f32,
    /// how far through the lot of them
    u: f32,
}

/// What they do. Everyone: in, ready, the workout, done, smaller, out. How they do
/// the workout is their own (`own`).
fn hold(who: &Who, w: Workout, t: f32, hw: f32, h: f32) -> Hold {
    let mut p = Hold { pivot: 0.5, ..Default::default() };
    let u = progress(t);
    let n = who.goes(w);
    let e = during(t, START - 0.25, START, STOP, STOP + 0.2);
    let on = (START..STOP).contains(&t);
    let turns = u * if n > 0.0 { n } else { 7.0 };
    let f = turns.fract();
    // up and down for lifting, round for the rope, off the ground for the ball
    let d = if !on { 0.0 } else {
        match w {
            Workout::Bench | Workout::Squats => 0.5 - 0.5 * (f * TAU).cos(),
            _ => (f * PI).sin(),
        }
    };
    let i = turns as i32;
    let b = Beat { t, e, f, d, i, side: if i % 2 == 0 { 1.0 } else { -1.0 }, u };
    // drops in with a spin and lands with a bounce
    let fall = (t / 0.55).clamp(0.0, 1.0);
    p.y = -(WALL + 14.0) * (1.0 - fall * fall);
    p.rot = -0.5 * (1.0 - fall);
    p.air = t < 0.55;
    p.up = 1.0 - smoothstep(0.5, 0.8, t);
    p.sy = -0.26 * boing(t, 0.55);
    p.strain = e * smoothstep(START, STOP, t);
    let hops = |a: f32, c: f32, high: f32| high * (bump(t, a, a + 0.34) + bump(t, c, c + 0.36));
    match w {
        Workout::Squats => {
            p.sy -= 0.25 * d;
            p.crouch = 0.8 * d;
            p.up = p.up.max(0.45 * e);
        }
        Workout::Bench => {
            let lie = during(t, 0.75, 1.05, STOP + 0.05, STOP + 0.35);
            p.y -= hops(0.72, STOP + 0.05, 9.0);
            match who.lie() {
                Lie::Back => {
                    p.rot -= PI * 0.5 * lie;
                    p.pivot *= 1.0 - lie;
                    p.x = h * 0.5 * lie;
                    p.y -= (BENCH + hw * 0.62) * lie;
                }
                Lie::Sat => {
                    p.y -= (BENCH + 0.5) * lie;
                    // down with it, and up with it
                    p.sy += e * (0.05 - 0.13 * d);
                    p.crouch = 0.5 * d * e;
                    if who.grip() == Grip::Mouth {
                        p.hy = e * (3.0 * d - 2.0);
                        p.hr = e * (0.25 * d - 0.3);
                        if matches!(who, Who::Pet(..)) {
                            p.look = p.hr;
                        }
                    }
                }
            }
        }
        Workout::Treadmill => {
            let go = during(t, START - 0.1, START + 0.5, STOP - 0.5, STOP);
            p.phase = t * 1.5 + 0.9 * (t - START).max(0.0) * smoothstep(START, 3.4, t);
            p.y -= BELT;
            p.rot += 0.06 * go;
            if who.runs() {
                p.run = go;
            } else {
                p.y -= 4.5 * go * (p.phase * TAU).sin().abs();
                p.sy += 0.1 * go * ((p.phase * TAU).sin().abs() - 0.5);
            }
        }
        Workout::Rope => {
            p.y -= 8.0 * d.powf(0.8);
            p.sy += e * (0.09 * d - 0.12 * (1.0 - d).powi(3));
            p.air |= d > 0.35;
            p.crouch = 0.5 * (1.0 - d) * e;
        }
        Workout::Ball => {
            // down onto it out of the air, and off to one side after
            let up = 1.0 - smoothstep(STOP, STOP + 0.34, t);
            let high = d * (0.55 + 0.45 * u);
            p.y -= (BALL * 2.0 - 1.5 - 4.0 * squish(&b)) * up + 9.0 * high + 10.0 * bump(t, STOP, STOP + 0.36);
            p.sy += (0.07 * high - 0.12 * squish(&b)) * e;
            p.pivot = 0.0;
            p.up = p.up.max(high * e);
            p.air |= high > 0.3;
        }
    }
    if e > 0.0 {
        own(who, w, &b, &mut p);
    }
    // done: a moment to puff, then a wiggle, and smaller. Then so proud of it.
    let wiggle = during(t, SLIM - 0.35, SLIM - 0.2, SLIM, SLIM + 0.12);
    p.x += 1.1 * (t * 52.0).sin() * wiggle;
    p.sy += 0.05 * (t * 9.0).sin() * during(t, STOP + 0.35, STOP + 0.4, SLIM - 0.3, SLIM - 0.2) + 0.2 * boing(t, SLIM + 0.05);
    let cheer = bump(t, 6.3, 6.62) + bump(t, 6.66, 6.98);
    p.y -= 6.5 * cheer;
    p.up = p.up.max(during(t, SLIM, SLIM + 0.15, 7.0, 7.2));
    p.wave = p.wave.max(during(t, SLIM, SLIM + 0.15, 7.0, 7.2));
    p.joy |= t > SLIM - 0.05;
    p.air |= cheer > 0.3;
    // and up and out, turning over once on the way
    let ready = during(t, 7.02, 7.2, 7.24, 7.32);
    p.sy -= 0.28 * ready;
    p.crouch = p.crouch.max(ready);
    let out = ((t - 7.24) / (LEN - 7.24)).clamp(0.0, 1.0);
    if out > 0.0 {
        p.y -= (WALL + 20.0) * (1.0 - (1.0 - out).powf(1.7));
        p.rot += TAU * smoothstep(0.1, 1.0, out);
        p.pivot = 0.5;
        p.sy += 0.12 * (1.0 - out);
        p.up = 1.0;
        p.air = true;
    }
    p
}

/// How flat the ball's squashed.
fn squish(b: &Beat) -> f32 {
    if b.e > 0.0 { (1.0 - 2.6 * b.d).max(0.0) * b.e } else { 0.6 * boing(b.t, 0.55).max(0.0) }
}

/// Everybody's own way of doing each workout, on top of what it takes. (Everything here
/// is times `e`, or 0 between goes, so it starts and ends with the exercise.)
fn own(who: &Who, w: Workout, b: &Beat, p: &mut Hold) {
    use Workout::*;
    let Beat { t, e, f, d, i, side, u } = *b;
    let s = |k: f32| (t * k).sin();
    let within = |a: f32, c: f32| during(t, a, a + 0.15, c - 0.15, c);
    let step = (p.phase * TAU).sin();
    // a whole turn, once a go, while it's at the top
    let round = TAU * smoothstep(0.2, 0.8, f);
    let go = during(t, START - 0.1, START + 0.5, STOP - 0.5, STOP);
    match *who {
        Who::Thing(kind, ..) => match (kind, w) {
            // all nerves and springs
            (Deco::Bunny, Bench) => { p.y -= 2.0 * s(26.0).abs() * e; p.bar.1 -= 5.0 * d; p.tip = 0.16 * s(13.0) * d; }
            (Deco::Bunny, Squats) => { p.y -= 9.0 * bump(f, 0.72, 1.0) * e; p.air |= f > 0.75 && e > 0.5; p.look = 0.1 * s(20.0) * e; }
            (Deco::Bunny, Rope) => { p.y -= 9.0 * d; p.rot += 0.3 * side * d; }
            (Deco::Bunny, Ball) => { p.y -= 12.0 * d * u; p.spin = if i % 2 == 1 { round } else { 0.0 }; }
            (Deco::Bunny, Treadmill) => { p.y -= 6.0 * go * step.abs(); p.rot += 0.18 * (p.phase * TAU).cos() * go; p.air = step.abs() > 0.4 && go > 0.3; }
            // far too small for it: it's all wings
            (Deco::Cardinal, Bench) => { p.fly = e > 0.4; p.sy = 0.0; p.y -= e * (12.0 + 13.0 * (1.0 - d)); p.rot = 0.09 * s(17.0) * e; p.tip = 0.12 * s(9.0) * e; p.fx = e; }
            (Deco::Cardinal, Squats) => { p.fly = d > 0.1; p.y -= 10.0 * (1.0 - d) * e * smoothstep(0.0, 0.2, u); p.tip = 0.12 * s(9.0) * e; p.fx = e; }
            (Deco::Cardinal, Rope) => { p.fly = d > 0.2; p.y -= 6.0 * d; p.rot = -0.25 * d; }
            (Deco::Cardinal, Ball) => { p.fly = d > 0.5; p.rot += 0.4 * side * d; p.look = 0.3 * side * e; }
            (Deco::Cardinal, Treadmill) => { p.fly = go > 0.3; p.y -= go * (9.0 + 3.0 * s(5.0)); p.x = 6.0 * s(2.1) * go; p.rot = 0.25 * go; p.fx = go; }
            // soft all through, and easily tired
            (Deco::Teddy, Bench) => { p.bar.1 += 5.0 * within(3.4, 4.3); p.tip = 0.07 * s(3.0) * e; p.belly = 0.12 * d; p.wave = within(3.5, 4.2); }
            (Deco::Teddy, Squats) => { let plop = within(3.0, 4.0); p.sy -= 0.16 * plop; p.rot += 0.16 * s(5.0) * plop; p.bar.1 += 2.0 * plop; p.belly = 0.1 * d; }
            (Deco::Teddy, Rope) => { let trip = within(3.1, 3.9); p.rot += 0.5 * trip * s(8.0); p.belly = 0.08 * (1.0 - d) * e; p.sy -= 0.08 * trip; }
            (Deco::Teddy, Ball) => { p.sy -= 0.1 * (1.0 - d) * e; p.belly = 0.18 * (1.0 - d) * e; p.rot += 0.12 * s(3.3) * e; p.joy = u > 0.4 && e > 0.5; }
            (Deco::Teddy, Treadmill) => { let sat = within(3.0, 4.2); p.x = -16.0 * sat; p.rot += (0.17 * step * (1.0 - sat) - 0.3 * sat) * go; p.sy -= 0.1 * sat; p.wave = sat; }
            // waddles into it; and why run when you can slide
            (Deco::Penguin, Bench) => { p.up = e * d; p.rot += 0.1 * s(7.0) * e; p.bar.1 -= 6.0 * bump(f, 0.4, 0.7) * e; }
            (Deco::Penguin, Squats) => { p.rot += 0.2 * side * (1.0 - d) * e; p.pivot = 0.0; p.tip = 0.14 * side * (1.0 - d) * e; }
            (Deco::Penguin, Rope) => { p.rot += 0.22 * side * d; p.pivot = 0.0; p.up = d; p.y += 2.5 * d; }
            (Deco::Penguin, Ball) => { p.rot = PI * 0.5 * during(t, START - 0.2, START + 0.15, STOP - 0.2, STOP); p.pivot = 0.35; p.x = 9.0 * (u * TAU * 3.0).sin() * e; p.y += 7.0 * d; p.up = 0.6 * e; }
            (Deco::Penguin, Treadmill) => { let slide = during(t, 2.3, 2.6, STOP - 0.5, STOP - 0.15); p.rot += 1.42 * slide; p.pivot = 0.22 * slide; p.run *= 1.0 - slide; p.x = 6.0 * s(3.0) * slide; p.up = slide; p.fx = slide; }
            // turns right round on the spot, and nods off
            (Deco::Owl, Bench) => { p.ext = e * d; p.look = 0.5 * side * e; }
            (Deco::Owl, Squats) => { p.ext = if i % 2 == 1 { round } else { 0.0 }; p.rot += 0.06 * side * d; }
            (Deco::Owl, Rope) => { p.ext = if i % 3 == 2 { round } else { 0.0 }; p.rot += 0.08 * side * d; }
            (Deco::Owl, Ball) => { p.ext = TAU * smoothstep(0.1, 0.9, u) * 2.0; p.up = 0.3 * e + 0.7 * d; }
            (Deco::Owl, Treadmill) => { let zz = within(2.6, 4.1); p.y += 3.0 * zz * step.abs(); p.x = -14.0 * zz; p.rot -= 0.2 * zz; p.joy = zz > 0.3; p.up = go * bump(t, 4.0, 4.7); }
            // shows off
            (Deco::Elf, Bench) => { p.bar.1 -= 11.0 * d * (i % 2) as f32; p.tip = TAU * smoothstep(0.2, 0.8, f) * (i % 2) as f32; }
            (Deco::Elf, Squats) => { p.y -= 7.0 * bump(f, 0.75, 1.0) * e; p.wave = e * (1.0 - d); p.rot += 0.12 * side * (1.0 - d) * e; }
            (Deco::Elf, Rope) => { p.run = e; p.phase = t * 2.4; p.y -= 4.0 * d; p.rot += 0.12 * s(6.0) * e; }
            (Deco::Elf, Ball) => { p.pivot = 0.5; p.rot += if i % 2 == 1 { round } else { 0.0 }; p.y -= 8.0 * d; p.wave = d; }
            (Deco::Elf, Treadmill) => { p.phase *= 1.7; p.y -= 11.0 * bump(t, 3.0, 3.5); p.rot += TAU * smoothstep(3.02, 3.48, t) * f32::from(t < 3.5); p.pivot = 0.5; p.wave = within(4.0, 4.8); }
            // doesn't know his own strength
            (Deco::Yeti, Bench) => { p.bar.1 -= 20.0 * bump(f, 0.3, 0.8) * e; p.quake = e * bump(f, 0.8, 1.0); p.wave = e * bump(f, 0.35, 0.75); }
            (Deco::Yeti, Squats) => { p.bar.1 -= 17.0 * bump(f, 0.65, 1.0) * e; p.wave = e * (1.0 - d); p.quake = e * bump(f, 0.0, 0.2); }
            (Deco::Yeti, Rope) => { p.quake = e * (1.0 - d).powi(4); p.y += 2.0 * d; p.wave = d; }
            (Deco::Yeti, Ball) => { p.y += 6.0 * (1.0 - d) * e; p.sy -= 0.06 * (1.0 - d) * e; p.quake = 0.5 * e * (1.0 - d).powi(4); p.wave = d; }
            (Deco::Yeti, Treadmill) => { p.phase *= 0.7; p.quake = go * (p.phase * TAU * 2.0).cos().max(0.0).powi(4); p.y -= 2.0 * step.abs() * go; p.wave = within(3.2, 4.2); }
            // ho, ho, ho
            (Deco::Santa, Bench) => { p.belly = 0.14 * d + 0.05 * s(16.0) * e; p.bar.1 += 1.4 * s(16.0) * e; }
            (Deco::Santa, Squats) => { p.belly = 0.1 * d + 0.06 * s(18.0) * bump(f, 0.6, 1.0) * e; p.rot += 0.05 * side * e; }
            (Deco::Santa, Rope) => { p.belly = e * 0.13 * (f * TAU * 2.0).sin(); p.y += 2.0 * d; p.wave = within(3.5, 4.5); }
            (Deco::Santa, Ball) => { p.belly = 0.16 * (1.0 - d) * e; p.wave = d; p.rot += 0.08 * side * d; p.quake = 0.3 * e * (1.0 - d).powi(5); }
            (Deco::Santa, Treadmill) => { p.belly = 0.09 * (p.phase * TAU * 2.0).sin() * go; p.x = -13.0 * within(3.1, 4.4); p.look = 0.2 * go; p.phase *= 0.85; }
            // stiff as a biscuit, and you can't catch him
            (Deco::Gingerbread, Bench) => { p.tip = 0.13 * side * d; p.up = e * d; p.fx = e; }
            (Deco::Gingerbread, Squats) => { p.sy += 0.2 * d; p.rot += 0.32 * side * d; p.pivot = 0.0; p.tip = 0.32 * side * d; p.fx = e; }
            (Deco::Gingerbread, Rope) => { p.rot += 0.35 * side * d; p.up = d; p.fx = e; }
            (Deco::Gingerbread, Ball) => { p.pivot = 0.5; p.rot = side * PI * 0.5 * d; p.up = e; p.fx = e; }
            (Deco::Gingerbread, Treadmill) => { p.phase *= 1.6; p.rot += 0.26 * (p.phase * TAU * 0.5).sin() * go; p.x = 10.0 * within(2.6, 4.4); p.look = -0.4 * go; p.up = within(2.8, 4.2); p.fx = go; }
            // hardly touches the ground
            (Deco::Angel, Bench) => { p.y -= 5.0 * e + 2.0 * s(2.6) * e; p.up = e * (0.4 + 0.5 * d); p.ext = 0.4 * d; p.fx = e; }
            (Deco::Angel, Squats) => { p.y -= 13.0 * (1.0 - d) * e * u.min(0.4) * 2.5; p.up = e; p.fx = e; }
            (Deco::Angel, Rope) => { p.y -= 5.0 * e; p.rot += 0.1 * s(3.0) * e; p.up = d; }
            (Deco::Angel, Ball) => { p.y -= 8.0 * e; p.rot += 0.18 * s(2.4) * e; p.up = e; p.fx = e; }
            (Deco::Angel, Treadmill) => { p.y -= 9.0 * go + 2.0 * s(3.0) * go; p.rot += 0.12 * go; p.up = 0.8 * go; p.x = 4.0 * s(1.7) * go; p.fx = go; }
            // by the left
            (Deco::Nutcracker, Bench) => { let q = (d * 3.0).round() / 3.0; p.bar.1 -= 9.0 * (q - d) * e; p.up = q * e; p.tip = 0.0; }
            (Deco::Nutcracker, Squats) => { p.run = 0.8 * e * bump(f, 0.6, 1.0); p.phase = t * 2.0; p.up = e; }
            (Deco::Nutcracker, Rope) => { p.sy *= 0.4; p.up = e * f32::from(i % 2 == 1); p.look = 0.4 * side * e; }
            (Deco::Nutcracker, Ball) => { p.run = e; p.phase = t * 1.6; p.sy *= 0.3; p.rot += 0.09 * s(6.0) * e; p.y += 5.0 * d; p.up = e * within(3.0, 5.0); }
            (Deco::Nutcracker, Treadmill) => { p.phase = t * 1.9; p.rot -= 0.06 * go; p.up = go * f32::from(((t * 1.9) as i32) % 4 < 2); p.y -= 1.5 * step.abs() * go; }
            // it's what the rockers are for
            (Deco::RockingHorse, Bench) => { p.ext = 0.26 * (d - 0.5) * e; p.sy = 0.0; p.tip = 0.1 * s(6.0) * e; }
            (Deco::RockingHorse, Squats) => { p.ext = 0.32 * (f * TAU).sin() * e; p.sy *= 0.6; p.tip = 0.28 * (f * TAU).sin() * e; }
            (Deco::RockingHorse, Rope) => { p.ext = 0.34 * (0.5 - d) * e * side; p.rot -= 0.18 * d; }
            (Deco::RockingHorse, Ball) => { p.ext = 0.3 * s(7.0) * e; p.rot += 0.16 * s(3.5) * e; }
            (Deco::RockingHorse, Treadmill) => { p.ext = 0.36 * (p.phase * TAU).sin() * go; p.y -= 3.0 * go * step.abs(); p.x = 5.0 * step * go; }
            // up it goes, off his head
            (Deco::JackInBox, Bench) => { p.ext = 8.0 * d; p.bar.1 -= 6.0 * d; p.tip = 0.1 * s(14.0) * d; p.sy *= 0.3; }
            (Deco::JackInBox, Squats) => { p.ext = e * (8.0 * bump(f, 0.6, 1.0) - 3.5 * d); p.bar.1 -= 15.0 * bump(f, 0.62, 1.0) * e; p.sy *= 0.5; }
            (Deco::JackInBox, Rope) => { p.ext = e * 7.0 * (f * TAU * 2.0).sin() * (1.0 - 0.4 * d); p.rot += 0.08 * side * d; }
            (Deco::JackInBox, Ball) => { p.ext = e * 9.0 * (0.5 - d); p.rot += 0.12 * s(4.0) * e; }
            (Deco::JackInBox, Treadmill) => { p.ext = go * 5.0 * (p.phase * TAU * 2.0).sin(); p.rot += 0.18 * step * go; p.x = -6.0 * within(3.2, 4.2); }
            // the whole tree
            (Deco::Partridge, Bench) => { p.up = e * d; p.rot += 0.07 * s(9.0) * d; p.bar.1 -= 3.0 * d; p.fx = e; }
            (Deco::Partridge, Squats) => { p.up = e * d; p.x += 0.8 * s(34.0) * d; p.fx = e; }
            (Deco::Partridge, Rope) => { p.up = d; p.rot += 0.09 * side * d; p.y += 2.0 * d; p.fx = 0.7 * e; }
            (Deco::Partridge, Ball) => { p.up = e; p.rot += 0.17 * s(3.7) * e; p.look = 0.4 * side * e; }
            (Deco::Partridge, Treadmill) => { p.rot += 0.14 * step * go; p.up = go * within(2.8, 4.6); p.fx = go; }
            // one, then the other; and they can't leave each other alone
            (Deco::Doves, Bench) => { p.tip = 0.12 * side * d; p.rot += 0.12 * side * d; p.up = e * d; p.fx = e; }
            (Deco::Doves, Squats) => { p.rot += 0.13 * side * d; p.tip = 0.0; p.look = 0.3 * side * e; p.fx = e * u; }
            (Deco::Doves, Rope) => { p.up = d; p.rot += 0.16 * side * d; p.fx = 0.6 * e; }
            (Deco::Doves, Ball) => { p.up = d; p.rot += 0.2 * s(4.4) * e; p.fx = e; }
            (Deco::Doves, Treadmill) => { p.up = go * step.abs(); p.y -= 5.0 * go; p.rot += 0.1 * step * go; p.fx = go; }
            // cross about all of it
            (Deco::Goose, Bench) => { p.up = e * d; p.look = 0.4 * s(12.0) * e; p.bar.1 -= 4.0 * bump(f, 0.4, 0.6) * e; }
            (Deco::Goose, Squats) => { p.rot += 0.13 * side * e; p.pivot = 0.0; p.up = e * bump(f, 0.6, 1.0); p.tip = 0.1 * s(11.0) * e; }
            (Deco::Goose, Rope) => { p.up = d; p.rot -= 0.16 * d; p.fx = d; }
            (Deco::Goose, Ball) => { p.up = 0.4 * e + 0.6 * d; p.x = 3.0 * s(5.0) * e; p.rot += 0.18 * s(5.0) * e; p.fx = d; }
            (Deco::Goose, Treadmill) => { p.phase *= 1.25; p.rot += 0.2 * go; p.up = within(2.4, 4.8); p.x = 8.0 * within(2.6, 4.6) * s(6.0).abs(); p.fx = p.up; }
            // a plie, naturally
            (Deco::Swan, Bench) => { p.up = e * d; p.sy += 0.05 * d; p.rot -= 0.08 * d; }
            (Deco::Swan, Squats) => { p.up = e * (1.0 - d); p.spin = if i == 2 { round } else { 0.0 }; p.sy *= 0.75; p.fx = e; }
            (Deco::Swan, Rope) => { p.up = d; p.sy *= 0.6; p.rot -= 0.12 * d; p.y -= 2.0 * d; }
            (Deco::Swan, Ball) => { p.up = e; p.spin = TAU * smoothstep(0.25, 0.75, u); p.rot += 0.08 * s(3.0) * e; p.y += 3.0 * d; }
            (Deco::Swan, Treadmill) => { p.y += 4.5 * go * step.abs(); p.sy = 0.0; p.x = 8.0 * s(1.8) * go; p.up = 0.5 * go + 0.5 * go * s(3.6); p.rot = -0.05 * go; p.fx = go; }
            // everything's a jig
            (Deco::Piper, Bench) => { p.bar.0 = 4.0 * s(8.0) * e; p.rot += 0.08 * s(8.0) * e; p.fx = e; }
            (Deco::Piper, Squats) => { p.run = 0.9 * e * (1.0 - d); p.phase = t * 1.9; p.y -= 4.0 * bump(f, 0.7, 1.0) * e; p.fx = e; }
            (Deco::Piper, Rope) => { p.run = e; p.phase = t * 1.7; p.rot += 0.1 * s(8.5) * e; p.fx = e; }
            (Deco::Piper, Ball) => { p.run = 0.8 * e; p.phase = t * 1.5; p.rot += 0.13 * s(5.5) * e; p.fx = e; }
            (Deco::Piper, Treadmill) => { p.y -= 5.0 * step.abs() * go; p.spin = TAU * smoothstep(3.0, 3.5, t) * f32::from(t < 3.5); p.fx = go; }
            // keeps time
            (Deco::Drummer, Bench) => { p.bar.1 -= 3.0 * (f * TAU * 2.0).sin() * e; p.tip = 0.12 * s(26.0) * d; p.fx = e; }
            (Deco::Drummer, Squats) => { p.sy -= 0.08 * (f * TAU * 2.0).sin() * e; p.look = 0.3 * side * e; p.fx = e; }
            (Deco::Drummer, Rope) => { p.ext = 0.7 * d; p.run = 0.6 * e; p.phase = t * 2.2; p.fx = e; }
            (Deco::Drummer, Ball) => { p.ext = d; p.rot += 0.1 * side * e; p.fx = e; }
            (Deco::Drummer, Treadmill) => { p.phase = t * 2.2; p.y -= 2.5 * step.abs() * go; p.ext = 0.7 * within(3.0, 4.2); p.fx = go; }
            // cuts corners when he thinks nobody's looking
            (Deco::Fox, Bench) => { let cheat = within(2.4, 4.2); p.bar.1 += 6.0 * d * cheat; p.look = 0.5 * cheat; p.ext = 0.6 * e * (1.0 - cheat); }
            (Deco::Fox, Squats) => { let cheat = within(2.0, 4.0); p.sy += 0.2 * d * cheat; p.look = -0.6 * cheat * s(4.0).signum(); p.crouch *= 1.0 - cheat; p.ext = 0.7 * e; }
            (Deco::Fox, Rope) => { p.rot -= 0.28 * d; p.ext = d; p.y -= 3.0 * d; }
            (Deco::Fox, Ball) => { p.run = e; p.phase = t * 1.8; p.y += 7.0 * d; p.rot += 0.14 * s(4.6) * e; p.ext = e; }
            (Deco::Fox, Treadmill) => { let sneak = 1.0 - smoothstep(2.7, 3.0, t); p.phase = if t < 3.0 { t * 0.9 } else { 2.7 + (t - 3.0) * 3.4 }; p.sy -= 0.14 * sneak * go; p.crouch = sneak * go; p.look = 0.4 * sneak * s(2.5) * go; p.x = 9.0 * (1.0 - sneak) * go; p.ext = go; }
            // hates it. Then his heart's in it
            (Deco::Grinch, Bench) => { p.look = 0.5 * s(3.0) * e; p.bar.1 += 2.0 * s(30.0) * (1.0 - u) * e; p.up = e * d; p.joy = u > 0.75; p.fx = e * smoothstep(0.7, 0.85, u); }
            (Deco::Grinch, Squats) => { p.x += 1.1 * s(38.0) * d * (1.0 - u); p.rot -= 0.1 * e * (1.0 - u); p.up = e * smoothstep(0.65, 0.8, u); p.joy = u > 0.75; p.fx = e * smoothstep(0.7, 0.85, u); }
            (Deco::Grinch, Rope) => { p.look = -0.4 * e * (1.0 - u); p.y += 5.0 * d * (1.0 - u); p.up = d * u; p.joy = u > 0.7; p.fx = e * smoothstep(0.7, 0.85, u); }
            (Deco::Grinch, Ball) => { p.rot += 0.24 * s(4.0) * (1.0 - u) * e; p.up = e * u; p.y += 4.0 * d * (1.0 - u); p.joy = u > 0.7; p.fx = e * smoothstep(0.7, 0.85, u); }
            (Deco::Grinch, Treadmill) => { let sneak = 1.0 - smoothstep(3.2, 3.6, t); p.run *= 1.0 - 0.35 * sneak; p.phase *= 1.0 - 0.2 * sneak; p.rot -= 0.14 * sneak * go; p.y -= 3.0 * step.abs() * go; p.up = go * (1.0 - sneak); p.joy = t > 3.8; p.fx = go * (1.0 - sneak); }
            _ => {}
        },
        Who::Pet(breed, _) => match (breed, w) {
            // so light on their feet they leave the ground
            (Breed::Reindeer, Bench) => { p.crouch = e * d; p.look = e * (0.12 * d - 0.05); p.y -= 5.0 * bump(f, 0.7, 1.0) * e; p.tip = 0.08 * s(9.0) * e; p.fx = e; }
            (Breed::Reindeer, Squats) => { p.y -= 13.0 * bump(f, 0.62, 1.0) * e; p.air |= f > 0.65 && e > 0.5; p.rot -= 0.1 * bump(f, 0.6, 0.9) * e; p.fx = e; }
            (Breed::Reindeer, Rope) => { p.y -= 5.0 * d; p.rot += 0.2 * (0.5 - f) * d * -2.0; p.fx = d; }
            (Breed::Reindeer, Ball) => { p.y -= 9.0 * d; p.rot += 0.2 * (f - 0.5) * d * 2.0; p.fx = d; }
            (Breed::Reindeer, Treadmill) => { let fly = during(t, 2.5, 3.1, 4.3, 4.8); p.y -= 17.0 * fly + 1.5 * s(5.0) * fly; p.air = fly > 0.2; p.rot -= 0.14 * bump(t, 2.5, 3.2) - 0.12 * bump(t, 4.2, 4.9); p.fx = fly; }
            // the nose says how hard it is
            (Breed::Rudolph, Bench) => { p.ext = d; p.crouch = 0.9 * e * d; p.tip = 0.12 * s(5.0) * e; p.look = 0.1 * s(5.0) * e; }
            (Breed::Rudolph, Squats) => { p.ext = d; p.look = -0.25 * (1.0 - d) * e; }
            (Breed::Rudolph, Rope) => { p.ext = f32::from(i % 2 == 0) * e; p.look = -0.2 * d; p.rot -= 0.12 * d; }
            (Breed::Rudolph, Ball) => { p.ext = 1.0 - d; p.rot += 0.13 * s(4.0) * e; p.look = 0.2 * s(6.0) * e; }
            (Breed::Rudolph, Treadmill) => { p.ext = go * (0.5 + 0.5 * s(8.0)); p.phase *= 1.2; p.x = 7.0 * within(3.2, 4.6); p.look = 0.1 * go; }
            // in no hurry whatever
            (Breed::Moose, Bench) => { p.crouch = 0.5 * e * d; p.graze = 0.22 * d; p.tip = 0.05 * s(2.5) * e; }
            (Breed::Moose, Squats) => { p.look = 0.14 * s(3.0) * e; p.rot += 0.03 * side * e; p.graze = 0.35 * d; p.quake = 0.4 * e * bump(f, 0.85, 1.0); }
            (Breed::Moose, Rope) => { p.pivot = 0.0; p.rot -= 0.26 * d; p.y += 5.0 * d; p.quake = 0.6 * e * (1.0 - d).powi(5); }
            (Breed::Moose, Ball) => { p.y += 4.0 * d; p.rot += 0.12 * s(2.6) * e; p.look = -0.16 * s(2.6) * e; p.sy -= 0.05 * e; }
            (Breed::Moose, Treadmill) => { p.phase = t * 0.95; p.graze = 0.8 * within(2.6, 4.2); p.rot = 0.0; p.x = -7.0 * within(2.8, 4.0); }
            // best day of his life
            (Breed::BlackDog, Bench) => { p.sit = 0.9 * e * d; p.crouch = 0.0; p.tip = 0.3 * s(15.0) * e * bump(f, 0.6, 1.0); p.y -= 4.0 * bump(f, 0.75, 1.0) * e; }
            (Breed::BlackDog, Squats) => { p.sit = d; p.sy *= 0.3; p.crouch = 0.0; p.y -= 5.0 * bump(f, 0.75, 1.0) * e; }
            (Breed::BlackDog, Rope) => { p.look = -0.4 * d; p.rot -= 0.22 * d; p.y -= 4.0 * d; }
            (Breed::BlackDog, Ball) => { p.run = e; p.phase = t * 2.6; p.y += 7.0 * d; p.air = false; p.x = 4.0 * s(3.6) * e; }
            (Breed::BlackDog, Treadmill) => { p.phase *= 1.6; p.x = 9.0 * within(1.9, 3.0) - 20.0 * bump(t, 3.0, 3.8) + 8.0 * within(3.8, 4.8); p.bow = bump(t, 3.0, 3.6); p.y -= 7.0 * bump(t, 3.5, 3.95); }
            // the cone comes too; and when it can't keep up, it rolls
            (Breed::ConePup, Bench) => { p.sit = e; p.crouch = 0.0; p.look = -0.1 * (1.0 - d) * e + 0.05 * s(8.0) * e; p.tip = 0.13 * s(5.0) * e; p.x += 1.5 * s(5.0) * e; p.fx = e * d; }
            (Breed::ConePup, Squats) => { p.sit = 0.7 * d; p.look = 0.35 * s(30.0) * bump(f, 0.6, 1.0) * e; p.x += 0.9 * s(34.0) * bump(f, 0.6, 1.0) * e; p.fx = e; }
            (Breed::ConePup, Rope) => { p.pivot = 0.5; p.rot += if i % 4 == 3 { round } else { 0.1 * side * d }; p.y -= if i % 4 == 3 { 9.0 * d } else { 0.0 }; }
            (Breed::ConePup, Ball) => { p.sit = 0.8 * e; p.look = 0.25 * s(9.0) * e; p.rot += 0.2 * s(3.8) * e; p.fx = d; }
            (Breed::ConePup, Treadmill) => { let roll = during(t, 2.8, 2.9, 4.2, 4.3); p.pivot = 0.42; p.rot += if t < 4.25 { -TAU * 2.0 * smoothstep(2.8, 4.25, t) } else { 0.0 }; p.x = -13.0 * during(t, 2.8, 3.2, 3.8, 4.4); p.y -= (2.0 * s(20.0).abs() + 9.0) * roll; p.phase *= 1.4; p.fx = roll; }
        },
        // three balls, and only friendship holding them together
        Who::Man(..) => match w {
            Bench => { p.pop = 0.25 * bump(f, 0.4, 0.8) * e; p.wave = 0.0; p.tip = 0.08 * s(4.0) * e; p.fx = e; }
            Squats => { p.pop = 0.75 * bump(f, 0.65, 1.0) * e; p.sy -= 0.05 * d; p.fx = e; }
            Rope => { p.pop = 1.0 * bump(f, 0.35, 1.0) * e; p.rot += 0.07 * side * d; p.wave = d; }
            Ball => { p.pop = 0.8 * bump(f, 0.45, 1.0) * e; p.rot += 0.14 * s(3.4) * e; p.fx = 1.0 - d; }
            Treadmill => { p.rot += 0.2 * step * go; p.pop = 0.5 * go * step.abs(); p.x = -10.0 * within(3.0, 4.2); p.fx = go; }
        },
    }
}

/// Someone at a workout, all but the still parts of the room: `root` puts the floor
/// under them at the origin, room units to pixels. `t` seconds in, `from` one size `to`
/// another.
#[allow(clippy::too_many_arguments)]
pub fn stage(ink: &mut Ink, gpu: &Gpu, root: Xf, who: &Who, w: Workout, t: f32, from: f32, to: f32, pal: &[Rgba]) {
    let k = smoothstep(SLIM - 0.02, SLIM + 0.16, t);
    let size = lerp(from, to, k);
    let (_, hw, h) = who.fit(size);
    let p = hold(who, w, t, hw, h);
    let line = root.unit() * 0.62;
    let mut root = root;
    // everything jumps when something heavy lands
    root = root.then(&at(0.0, -1.6 * p.quake * (t * 60.0).sin().abs()));
    let begin = |ink: &mut Ink| ink.begin(root, hex(decor::INK), line, 1.0);
    // their shadow
    begin(ink);
    ink.details(true);
    let floor = if w == Workout::Treadmill { -BELT } else { 0.0 };
    let near = (1.0 + (p.y - floor) / 90.0).clamp(0.25, 1.0);
    let off = who.apart().map_or(1.0, |_| hopped_off(t));
    if off > 0.5 && (w != Workout::Bench || !(0.8..STOP + 0.2).contains(&t)) {
        ink.ell(p.x, floor + 0.6, hw * 0.95 * near, 2.6 * near, alpha(hex(0x2a1b12), 0.26 * near));
    }
    ink.details(false);
    ink.flush(gpu);
    begin(ink);
    let (xf, look) = posed(who, w, size, &p, t);
    let kit = Kit { who, w, t, hw, h, d: go_now(who, w, t), xf, look: &look };
    let fore = who.apart().is_some_and(|a| a.beside.1 > 0.0);
    if !fore {
        rest_of(ink, gpu, root, who, t, line, pal);
        begin(ink);
    }
    behind(ink, &kit, &p);
    ink.flush(gpu);
    figure(ink, gpu, root, &kit, &p, line, pal);
    begin(ink);
    in_front(ink, &kit, &p);
    ink.flush(gpu);
    arms(ink, root, &kit, &p, line);
    ink.flush(gpu);
    if fore {
        rest_of(ink, gpu, root, who, t, line, pal);
    }
    begin(ink);
    extras(ink, &kit, &p, to < from - 0.001);
    ink.flush(gpu);
}

/// What drawing the things they use needs to know.
struct Kit<'a> {
    who: &'a Who,
    w: Workout,
    t: f32,
    hw: f32,
    h: f32,
    /// as `Beat::d`
    d: f32,
    /// where they are, from their sketch to the room, and how
    xf: Xf,
    look: &'a Look,
}

enum Look {
    Thing(decor::Pose),
    Pet(critter::Pose),
    Man(snowman::Pose),
}

fn go_now(who: &Who, w: Workout, t: f32) -> f32 {
    if !(START..STOP).contains(&t) {
        return 0.0;
    }
    let f = (progress(t) * who.goes(w)).fract();
    match w {
        Workout::Bench | Workout::Squats => 0.5 - 0.5 * (f * TAU).cos(),
        _ => (f * PI).sin(),
    }
}

/// How far they've taken hold of what they're using, 0..1.
fn held(t: f32) -> f32 {
    during(t, 0.84, START - 0.1, STOP + 0.04, STOP + 0.28)
}

/// Where someone is in the room (its floor at the origin), and how they stand.
fn posed(who: &Who, w: Workout, size: f32, p: &Hold, t: f32) -> (Xf, Look) {
    let (k, _, h) = who.fit(size);
    let c = p.spin.cos();
    let c = if c.abs() < 0.12 { 0.12f32.copysign(c) } else { c };
    let sy = p.sy.clamp(-0.5, 0.4);
    let lift = h * p.pivot;
    let blink = p.joy || (t * 0.7).fract() < 0.05 || (p.strain > 0.6 && (t * 1.9).fract() < 0.45);
    let arms = who.limbs().is_some() && match w {
        Workout::Bench => true,
        Workout::Squats => !who.saddled(),
        Workout::Rope => holds_rope(who),
        _ => false,
    };
    // squash-and-stretch and limbs go through the same knobs eating uses, but without
    // being `on`: there's no food about
    let act = Act {
        t,
        up: p.up.clamp(0.0, 1.0),
        joy: p.joy,
        cheek: 0.8 * p.strain,
        ext: p.ext,
        belly: p.belly,
        hy: p.hy,
        hr: if matches!(who, Who::Pet(..)) { 0.0 } else { p.hr },
        bare: (arms && held(t) > 0.0) || p.hr != 0.0,
        part: u8::from(who.apart().is_some()),
        ..Act::default()
    };
    let idle = 40.0 + t;
    let mut xf = at(p.x, p.y - lift)
        .then(&rot(p.rot))
        .then(&at(0.0, lift))
        .then(&Xf { a: k * c * (1.0 - sy * 0.55), d: k * (1.0 + sy), ..Xf::ID });
    if let Some(a) = who.apart() {
        // over from where the rest of it is, a bit nearer to us
        let m = hopped_off(t);
        let there = a.size * shown(size);
        let on = at(a.beside.0 + a.feet.0 * a.size, a.beside.1 + falling(t) + a.feet.1 * a.size).then(&Xf { a: there, d: there, ..Xf::ID });
        let hop = -13.0 * (m * PI).sin();
        let mix = |x: f32, y: f32| lerp(x, y, m);
        xf = Xf { a: mix(on.a, xf.a), b: mix(on.b, xf.b), c: mix(on.c, xf.c), d: mix(on.d, xf.d), x: mix(on.x, xf.x), y: mix(on.y, xf.y) + hop };
        xf = xf.then(&at(-a.feet.0, -a.feet.1));
    }
    let look = match *who {
        Who::Thing(d, seed, taken, filled) => {
            let mut q = decor::Pose { t: idle, seed, taken, filled, blink, look: p.look, air: p.air, crouch: p.crouch, moving: p.run, phase: p.phase, wave: p.wave.clamp(0.0, 1.0), act, ..decor::Pose::still(seed) };
            match d {
                // (that shuts his lid)
                Deco::JackInBox => q.act.up = 0.0,
                Deco::Santa | Deco::Elf | Deco::Yeti => q.wave = q.wave.max(p.up * f32::from(!(START..STOP).contains(&t))),
                Deco::Cardinal if p.air || p.fly => {
                    q.flying = true;
                    q.phase = t * 6.0;
                }
                _ => {}
            }
            if decor::perch(d).is_some() && who.apart().is_none() {
                q.big = shown(size);
            }
            Look::Thing(q)
        }
        Who::Pet(b, seed) => Look::Pet(critter::Pose {
            t: idle,
            seed,
            blink,
            look: p.look,
            phase: p.phase,
            run: if b == Breed::Moose { 0.0 } else { 0.8 * p.run },
            amp: p.run,
            sit: p.sit.clamp(0.0, 1.0),
            bow: p.bow.clamp(0.0, 1.0),
            graze: p.graze.clamp(0.0, 1.0),
            air: p.air,
            crouch: p.crouch,
            leap: if p.air { 0.8 } else { 0.0 },
            tail: 0.35 * (t * 15.0).sin() * if p.joy || b.is_dog() { 1.0 } else { 0.3 },
            ear: 0.3 * p.run * (t * 9.0).sin(),
            act,
            ..Default::default()
        }),
        Who::Man(r, _) => Look::Man(snowman::Pose { t: idle, born: 1.0, twinkle: 1.0, blink, wave: p.up.max(p.wave), head_pop: p.pop * r[2], oh: 0.7 * p.strain * (t * 6.0).sin().max(0.0), hat_lift: if p.air { r[2] * 0.25 } else { 0.0 }, scarf: 0.3 * p.run, act, ..Default::default() }),
    };
    (xf, look)
}

/// Coming in and going out, for what they bring with them.
fn falling(t: f32) -> f32 {
    let (a, b) = ((t / 0.55).clamp(0.0, 1.0), ((t - 7.24) / (LEN - 7.24)).clamp(0.0, 1.0));
    -(WALL + 14.0) * (1.0 - a * a) - (WALL + 20.0) * (1.0 - (1.0 - b).powf(1.7))
}

/// The tree, post or egg somebody's hopped off, waiting for them.
fn rest_of(ink: &mut Ink, gpu: &Gpu, root: Xf, who: &Who, t: f32, line: f32, pal: &[Rgba]) {
    let (Some(a), Who::Thing(d, seed, taken, filled)) = (who.apart(), *who) else { return };
    let q = decor::Pose { t: 40.0 + t, seed, taken, filled, act: Act { t, part: 2, ..Act::default() }, ..decor::Pose::still(seed) };
    let sy = -0.16 * boing(t, 0.55);
    let k = a.size;
    let foot = root.then(&at(a.beside.0, a.beside.1 + falling(t)));
    ink.begin(foot.then(&Xf { a: k * (1.0 - sy * 0.5), d: k * (1.0 + sy), ..Xf::ID }), hex(decor::INK), line, 1.0);
    decor::draw(ink, gpu, d, &q, pal);
    ink.flush(gpu);
}

fn figure(ink: &mut Ink, gpu: &Gpu, root: Xf, k: &Kit, p: &Hold, line: f32, pal: &[Rgba]) {
    let t = k.t;
    let xf = root.then(&k.xf);
    match (*k.who, k.look) {
        (Who::Thing(d, ..), Look::Thing(q)) => {
            ink.begin(xf, hex(decor::INK), line, 1.0);
            decor::draw(ink, gpu, d, q, pal);
            // (not on the back of its head)
            let away = d == Deco::Owl && q.act.ext.cos() < 0.12;
            if let Some((head, r)) = brow(d, q).filter(|_| !away) {
                ink.begin(xf.then(&head), hex(decor::INK), line * 0.8, 1.0);
                sweatband(ink, r, t, matches!(d, Deco::Fox | Deco::Bunny | Deco::Goose | Deco::Partridge | Deco::Penguin | Deco::Swan));
                ink.flush(gpu);
            }
        }
        (Who::Pet(b, _), Look::Pet(q)) => {
            ink.begin(xf, hex(decor::INK), line, 1.0);
            critter::draw(ink, gpu, b, q, false);
            ink.begin(xf.then(&critter::head_xf(b, q)), hex(decor::INK), line * 0.8, 1.0);
            if b == Breed::Rudolph && p.ext > 0.02 {
                ink.glow(8.4, 1.6, 13.0 * (0.5 + 0.5 * p.ext), hex(0xff5a48), 1.6 * p.ext);
            }
            sweatband(ink, if b.is_dog() { 5.4 } else { 4.9 }, t, true);
            ink.flush(gpu);
        }
        (Who::Man(r, parts), Look::Man(q)) => {
            ink.begin(xf, hex(snowman::INK), line, 1.0);
            snowman::draw(ink, gpu, r, &parts, q, pal);
            if parts.hat == 0 {
                let c = snowman::centres(r, &parts, 0.0)[2];
                ink.begin(xf.then(&at(c.0, c.1 - q.head_pop)), hex(snowman::INK), line * 0.8, 1.0);
                sweatband(ink, r[2], t, false);
                ink.flush(gpu);
            }
        }
        _ => {}
    }
}

/// The frame their shoulders and backs are in, in the room.
fn body(k: &Kit) -> Xf {
    match (k.who, k.look) {
        (Who::Thing(d, ..), Look::Thing(q)) => k.xf.then(&decor::body_xf(*d, q)),
        _ => k.xf,
    }
}

/// Where the weight is on somebody who lifts with their mouth, head or feet, in the room.
fn lifted(k: &Kit) -> (f32, f32) {
    let at_head = |x: f32, y: f32| match (k.who, k.look) {
        (Who::Pet(b, _), Look::Pet(q)) => critter::head_xf(*b, q).then(&at(x, y)),
        (Who::Thing(d, ..), Look::Thing(q)) => decor::head_xf(*d, q).unwrap_or(Xf::ID).then(&at(x, y)),
        _ => Xf::ID,
    };
    let m = match (k.who.grip(), k.who, k.look) {
        (Grip::Mouth, Who::Thing(d, ..), Look::Thing(q)) => feast::mouth_xf(*d, q).map_or(Xf::ID, |m| m.0),
        (Grip::Mouth, ..) => at_head(7.0, 3.4),
        (_, Who::Pet(Breed::Moose, _), _) => at_head(-5.0, -14.0),
        (_, Who::Pet(Breed::ConePup, _), _) => at_head(0.5, -7.2),
        (_, Who::Pet(..), _) => at_head(-7.0, -17.5),
        (_, Who::Thing(Deco::JackInBox, ..), _) => at_head(1.0, -12.6),
        (_, Who::Thing(Deco::Doves, ..), _) => at(0.0, -14.8),
        _ => at(0.2, 0.9),
    };
    k.xf.apply(m.x, m.y)
}

/// Where a weight sits on somebody's back or shoulders, in the room.
fn shouldered(k: &Kit) -> (f32, f32) {
    use Deco::*;
    if let (Who::Pet(b, _), Look::Pet(q)) = (k.who, k.look) {
        let m = critter::back_xf(*b, q);
        return k.xf.apply(m.x, m.y);
    }
    let at_body = |x: f32, y: f32| body(k).apply(x, y);
    match k.who {
        Who::Thing(Fox, ..) => at_body(0.0, -14.0),
        Who::Thing(Bunny, ..) => at_body(-2.4, -11.2),
        Who::Thing(RockingHorse, ..) => at_body(0.0, -18.0),
        Who::Thing(Cardinal, ..) => at_body(-1.4, -9.0),
        Who::Thing(Partridge, ..) => at_body(-0.4, -44.6),
        Who::Thing(Goose, ..) => at_body(-5.4, -13.4),
        Who::Thing(Swan, ..) => at_body(-3.4, -13.6),
        Who::Thing(Doves, ..) => at_body(0.0, -11.2),
        Who::Thing(JackInBox, ..) => match k.look {
            Look::Thing(q) => { let m = decor::head_xf(JackInBox, q).unwrap_or(Xf::ID); k.xf.apply(m.x, m.y + 5.0) }
            _ => (0.0, 0.0),
        },
        who => {
            let Some(l) = who.limbs() else { return (0.0, 0.0) };
            at_body((l.l.0 + l.r.0) * 0.5, (l.l.1 + l.r.1) * 0.5 - 0.6)
        }
    }
}

fn holds_rope(who: &Who) -> bool {
    who.limbs().is_some() && !who.saddled()
}

/// The barbell just now: its middle, tip and how much of the way it's off its stand.
fn barbell_at(k: &Kit, p: &Hold) -> (f32, f32, f32, f32) {
    let t = k.t;
    let on = during(t, 0.84, START - 0.05, STOP, STOP + 0.24);
    let (x, y) = match k.w {
        Workout::Squats => { let s = shouldered(k); (s.0, s.1 + p.bar.1) }
        _ => match (k.who.lie(), k.who.grip()) {
            (Lie::Back, _) => (chest(k), -BENCH - k.hw * 1.4 - 1.0 - 13.0 * (1.0 - k.d) + p.bar.1),
            (_, Grip::Hands) => {
                // up over their head and down to their chin
                let l = k.who.limbs().map_or((0.0, 0.0, 0.0), |l| ((l.l.0 + l.r.0) * 0.5, (l.l.1 + l.r.1) * 0.5, l.len));
                let s = body(k).apply(l.0, l.1);
                (s.0, s.1 - l.2 * k.xf.unit() * (0.55 + 0.45 * (1.0 - k.d)) + p.bar.1)
            }
            _ => lifted(k),
        },
    };
    let own = if k.w == Workout::Squats && k.who.saddled() { 0.0 } else { p.tip + if k.w == Workout::Squats { p.rot } else { 0.0 } };
    (lerp(0.0, x + p.bar.0, on), lerp(-RACK, y, on), own * on + 0.05 * (t * 41.0).sin() * p.strain * on, on)
}

/// Where along the bench their shoulders are, lying on it.
fn chest(k: &Kit) -> f32 {
    k.who.limbs().map_or(0.0, |l| body(k).apply(0.0, l.r.1).0)
}

/// Their arms on whatever they're holding.
fn arms(ink: &mut Ink, root: Xf, k: &Kit, p: &Hold, line: f32) {
    let (Some(l), hold) = (k.who.limbs(), held(k.t)) else { return };
    if hold <= 0.0 {
        return;
    }
    let bench = k.w == Workout::Bench;
    let hands = match k.w {
        Workout::Bench | Workout::Squats if bench || !k.who.saddled() => {
            let (x, y, tip, _) = barbell_at(k, p);
            let apart = if !bench { k.hw * 0.86 + 3.0 } else if k.who.lie() == Lie::Back { 6.5 } else { 7.5 };
            // (spun round, it's out of their hands)
            let tip = if tip.abs() < 0.6 { tip } else { 0.0 };
            [-1.0f32, 1.0].map(|s| (x + s * apart * tip.cos(), y + s * apart * tip.sin()))
        }
        Workout::Rope if holds_rope(k.who) => { let (hx, hy) = rope_ends(k, p); [-1.0f32, 1.0].map(|s| (p.x + s * hx, hy)) }
        _ => return,
    };
    let b = body(k);
    let back = feast::inverse(&b);
    // (on their back, both come up off their chest)
    let l = if bench && k.who.lie() == Lie::Back {
        let (x, y) = (l.r.0 * 0.4, l.r.1);
        Limbs { l: (x, y - l.len * 0.16), r: (x, y + l.len * 0.16), ..l }
    } else {
        l
    };
    ink.begin(root.then(&b), hex(decor::INK), line, 1.0);
    for (i, (s, from)) in [(-1.0f32, l.l), (1.0, l.r)].into_iter().enumerate() {
        let to = back.apply(hands[i].0, hands[i].1);
        // one of them free to wave
        let free = if i == 1 && k.w != Workout::Rope { p.wave.clamp(0.0, 1.0) } else { 0.0 };
        let wave = (from.0 + l.len * (0.62 + 0.2 * (k.t * 11.0).sin()), from.1 - l.len * 0.7);
        let to = (lerp(to.0, wave.0, free), lerp(to.1, wave.1, free));
        let rest = (from.0 + s * l.len * 0.25, from.1 + l.len * 0.9);
        let to = (lerp(rest.0, to.0, hold), lerp(rest.1, to.1, hold));
        // no further than they'll reach, and a bit
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let far = (dx * dx + dy * dy).sqrt().max(0.01);
        let g = (l.len * 1.3 / far).min(1.0);
        let to = (from.0 + dx * g, from.1 + dy * g);
        feast::bent(ink, from, to, l.len, s, l.w, l.col);
        if l.hand > 0.0 {
            ink.circle(to.0, to.1, l.hand, l.skin);
        }
    }
}

/// The head to put a sweatband on, for those without a hat in the way.
fn brow(d: Deco, p: &decor::Pose) -> Option<(Xf, f32)> {
    use Deco::*;
    if !matches!(d, Teddy | Penguin | Yeti | Gingerbread | Bunny | Fox | Owl | Goose | Swan | Angel | Partridge) {
        return None;
    }
    Some((decor::head_xf(d, p)?, decor::head_r(d)))
}

/// A red and white sweatband round a head of radius `r` about the origin; `side`: seen
/// from the side, facing +x.
fn sweatband(ink: &mut Ink, r: f32, t: f32, side: bool) {
    let (red, white) = (hex(0xd8453b), hex(0xfff6ea));
    let y = -r * 0.5;
    let w = r * 0.9;
    let th = r * 0.36;
    // the ends of the knot, flying about behind
    let flap = 0.25 * (t * 8.0).sin();
    let back = if side { -w } else { -w * 0.98 };
    ink.save();
    ink.translate(back, y);
    ink.rotate(0.5 + flap);
    ink.poly(&[(0.0, 0.0), (-r * 0.75, -r * 0.18), (-r * 0.7, r * 0.2)], shade(red, 0.85));
    ink.rotate(-0.75 - 0.3 * flap);
    ink.poly(&[(0.0, 0.0), (-r * 0.7, -r * 0.2), (-r * 0.75, r * 0.16)], red);
    ink.restore();
    let n = 7;
    let curve = |i: i32| {
        let u = i as f32 / n as f32 * 2.0 - 1.0;
        (u * w, y + r * 0.13 * (1.0 - u * u))
    };
    let pts: Vec<(f32, f32)> = (0..=n).map(curve).collect();
    ink.path(&pts, th, red);
    ink.details(true);
    ink.path(&pts, th * 0.3, white);
    ink.details(false);
}

// ---- the things they use ----------------------------------------------------------------------

/// A bar with something round about `r` across on each end, its middle at (x, y).
fn bar(ink: &mut Ink, x: f32, y: f32, half: f32, tip: f32, bend: f32, end: &mut dyn FnMut(&mut Ink, f32)) {
    ink.save();
    ink.translate(x, y);
    ink.rotate(tip);
    let pts: Vec<(f32, f32)> = (0..=8).map(|i| {
        let u = i as f32 / 4.0 - 1.0;
        (u * (half + 2.0), bend * u * u)
    }).collect();
    ink.path(&pts, 1.7, hex(0xb9c2cc));
    for s in [-1.0f32, 1.0] {
        ink.save();
        ink.translate(s * half, bend);
        end(ink, s);
        ink.restore();
    }
    ink.restore();
}

/// The gym's own, with weights like baubles.
fn barbell(ink: &mut Ink, x: f32, y: f32, half: f32, pal: &[Rgba]) {
    let col = |i: usize| if pal.is_empty() { hex(0xd8453b) } else { pal[i % pal.len()] };
    bar(ink, x, y, half, 0.0, 0.0, &mut |ink, s| {
        for (d, r, c) in [(0.0, 7.6, col(0)), (4.0, 5.4, col(1))] {
            let x = s * d;
            ink.rect(x - 1.8, -r, 3.6, r * 2.0, 1.7, c);
            ink.details(true);
            ink.rect(x - 1.1, -r + 1.2, 0.9, r * 1.1, 0.45, alpha(hex(0xffffff), 0.45));
            ink.details(false);
        }
    });
}

/// Everybody's own idea of a weight (and what they scatter when they're pleased), about
/// 1 across from the middle.
fn emblem(ink: &mut Ink, who: &Who) {
    use Deco::*;
    let shine = |ink: &mut Ink| {
        ink.details(true);
        ink.ell_rot(-0.36, -0.42, 0.26, 0.15, -0.6, alpha(hex(0xffffff), 0.6));
        ink.details(false);
    };
    let heart = |ink: &mut Ink, c: u32| {
        ink.circle(-0.42, -0.25, 0.5, hex(c));
        ink.circle(0.42, -0.25, 0.5, hex(c));
        ink.poly(&[(-0.86, -0.02), (0.0, 0.95), (0.86, -0.02), (0.0, -0.4)], hex(c));
        shine(ink);
    };
    match who {
        Who::Thing(kind, ..) => match kind {
            // a carrot
            Bunny => {
                for a in [-0.5f32, 0.0, 0.5] {
                    ink.line(0.0, -0.5, a * 0.8, -1.15, 0.26, hex(0x3f9a4c));
                }
                ink.poly(&[(-0.5, -0.5), (0.0, -0.68), (0.5, -0.5), (0.4, 0.2), (0.0, 1.05), (-0.4, 0.2)], hex(0xee7d2a));
                ink.details(true);
                ink.line(-0.4, -0.1, -0.1, -0.05, 0.1, hex(0xc65c14));
                ink.line(0.05, 0.35, 0.25, 0.32, 0.1, hex(0xc65c14));
                ink.details(false);
            }
            // berries
            Cardinal => {
                ink.poly(&[(0.0, -0.5), (-0.75, -1.0), (-0.3, -0.35)], hex(0x2f7a4a));
                ink.poly(&[(0.0, -0.5), (0.75, -1.0), (0.3, -0.35)], hex(0x2f7a4a));
                for (x, y) in [(-0.42, 0.25), (0.42, 0.25), (0.0, -0.25)] {
                    ink.circle(x, y, 0.45, hex(0xd8322f));
                }
                shine(ink);
            }
            // a pot of honey
            Teddy => {
                ink.ell(0.0, 0.1, 0.85, 0.85, hex(0xc77b3c));
                ink.rect(-0.72, -0.95, 1.44, 0.42, 0.18, hex(0xffc23d));
                ink.details(true);
                ink.ell(-0.35, -0.42, 0.17, 0.35, hex(0xffc23d));
                ink.ell(0.3, 0.2, 0.32, 0.26, hex(0xfff0cf));
                ink.details(false);
            }
            // a fish
            Penguin => {
                ink.poly(&[(0.45, 0.0), (1.15, -0.55), (1.15, 0.55)], hex(0x5aa7d6));
                ink.ell(-0.12, 0.0, 0.85, 0.52, hex(0x7cc4ea));
                ink.details(true);
                ink.circle(-0.55, -0.1, 0.1, hex(0x1d1e24));
                ink.ell(-0.1, 0.2, 0.45, 0.16, hex(0xd9f0fb));
                ink.details(false);
            }
            // the moon
            Owl => {
                ink.circle(0.0, 0.0, 0.95, hex(0xffe08a));
                ink.details(true);
                ink.circle(-0.3, -0.2, 0.2, hex(0xeac45e));
                ink.circle(0.35, 0.3, 0.26, hex(0xeac45e));
                ink.circle(0.3, -0.45, 0.12, hex(0xeac45e));
                ink.details(false);
            }
            // a jingle bell
            Elf => {
                ink.circle(0.0, -0.95, 0.2, hex(0xe3b34c));
                ink.circle(0.0, 0.0, 0.88, hex(0xf2c14e));
                ink.details(true);
                ink.line(-0.8, 0.05, 0.8, 0.05, 0.14, hex(0xb98423));
                ink.line(0.0, 0.3, 0.0, 0.7, 0.18, hex(0x4a3310));
                ink.details(false);
                shine(ink);
            }
            // a block of ice
            Yeti => {
                ink.rect(-0.85, -0.85, 1.7, 1.7, 0.28, hex(0xa9dcf2));
                ink.details(true);
                ink.poly(&[(-0.6, -0.1), (-0.1, -0.65), (0.15, -0.65), (-0.6, 0.2)], alpha(hex(0xffffff), 0.75));
                ink.line(0.55, 0.0, 0.1, 0.55, 0.12, alpha(hex(0xffffff), 0.75));
                ink.details(false);
            }
            // a present
            Santa => {
                ink.circle(-0.32, -0.85, 0.26, hex(0xe3b34c));
                ink.circle(0.32, -0.85, 0.26, hex(0xe3b34c));
                ink.rect(-0.85, -0.68, 1.7, 1.5, 0.12, hex(0x2f8f5b));
                ink.details(true);
                ink.rect(-0.16, -0.66, 0.32, 1.46, 0.0, hex(0xe3b34c));
                ink.rect(-0.83, -0.1, 1.66, 0.3, 0.0, hex(0xe3b34c));
                ink.details(false);
            }
            // a cookie
            Gingerbread => {
                ink.circle(0.0, 0.0, 0.92, hex(0xd9a05b));
                ink.details(true);
                for (x, y) in [(-0.4, -0.35), (0.3, -0.45), (0.5, 0.2), (-0.1, 0.1), (-0.5, 0.4), (0.15, 0.6)] {
                    ink.circle(x, y, 0.15, hex(0x5b3216));
                }
                ink.details(false);
            }
            // a star
            Angel => star(ink, 0.0, 0.0, 1.1, -PI * 0.5, hex(0xffd04a)),
            // a walnut
            Nutcracker => {
                ink.ell(0.0, 0.0, 0.8, 0.92, hex(0xb07a42));
                ink.details(true);
                ink.line(0.0, -0.85, 0.0, 0.85, 0.12, hex(0x6b4320));
                for s in [-1.0f32, 1.0] {
                    ink.path(&[(s * 0.3, -0.55), (s * 0.5, -0.1), (s * 0.28, 0.4)], 0.1, hex(0x855628));
                }
                ink.details(false);
            }
            // a horseshoe
            RockingHorse => {
                let pts: Vec<(f32, f32)> = (0..=10).map(|i| { let a = PI * 0.78 + i as f32 / 10.0 * PI * 1.44; (a.cos() * 0.72, a.sin() * 0.8) }).collect();
                ink.path(&pts, 0.42, hex(0xe3b34c));
            }
            // a juggling ball
            JackInBox => {
                ink.circle(0.0, 0.0, 0.92, hex(0xf2c14e));
                ink.details(true);
                for i in 0..3 {
                    let a = i as f32 / 3.0 * TAU;
                    ink.poly(&[(0.0, 0.0), (a.cos() * 0.88, a.sin() * 0.88), ((a + 0.55).cos() * 0.88, (a + 0.55).sin() * 0.88), ((a + 1.05).cos() * 0.88, (a + 1.05).sin() * 0.88)], hex(0xc8322b));
                }
                ink.details(false);
                shine(ink);
            }
            // a pear
            Partridge => {
                ink.line(0.0, -0.7, 0.18, -1.15, 0.18, hex(0x5b3a24));
                ink.circle(0.0, -0.4, 0.48, hex(0xb9c94a));
                ink.circle(0.0, 0.3, 0.72, hex(0xb9c94a));
                ink.details(true);
                ink.circle(0.0, -0.36, 0.46, hex(0xc9d657));
                ink.circle(0.0, 0.28, 0.68, hex(0xc9d657));
                ink.details(false);
                shine(ink);
            }
            Doves => heart(ink, 0xff8fa8),
            // a golden egg
            Goose => {
                ink.ell(0.0, 0.0, 0.74, 0.96, hex(0xf6c945));
                shine(ink);
            }
            // a water lily
            Swan => {
                ink.ell(0.0, 0.55, 1.0, 0.34, hex(0x4f9a5c));
                for (a, c) in [(-0.95f32, 0xf7b3cb), (0.95, 0xf7b3cb), (-0.45, 0xfccfe0), (0.45, 0xfccfe0), (0.0, 0xffe6ef)] {
                    ink.ell_rot(a.sin() * 0.5, 0.35 - a.cos() * 0.55, 0.27, 0.62, a, hex(c));
                }
            }
            // a note
            Piper => {
                ink.line(-0.35, 0.6, -0.35, -0.8, 0.22, hex(0x2f7a4a));
                ink.line(0.62, 0.35, 0.62, -0.95, 0.22, hex(0x2f7a4a));
                ink.line(-0.35, -0.8, 0.62, -0.95, 0.34, hex(0x2f7a4a));
                ink.ell_rot(-0.6, 0.62, 0.38, 0.28, -0.3, hex(0x2f7a4a));
                ink.ell_rot(0.36, 0.42, 0.38, 0.28, -0.3, hex(0x2f7a4a));
            }
            // a drum
            Drummer => {
                ink.rect(-0.85, -0.55, 1.7, 1.25, 0.2, hex(0xc8322b));
                ink.details(true);
                for i in 0..3 {
                    let x = -0.8 + i as f32 * 0.53;
                    ink.path(&[(x, -0.4), (x + 0.27, 0.5), (x + 0.53, -0.4)], 0.09, hex(0xf2c14e));
                }
                ink.details(false);
                ink.ell(0.0, -0.55, 0.85, 0.26, hex(0xfff6ea));
            }
            // an acorn
            Fox => {
                ink.ell(0.0, 0.22, 0.62, 0.78, hex(0xc98a3f));
                ink.line(0.0, -0.75, 0.12, -1.08, 0.2, hex(0x5b3a24));
                ink.ell(0.0, -0.42, 0.82, 0.42, hex(0x7a5230));
                shine(ink);
            }
            Grinch => heart(ink, 0xd8322f),
            _ => ink.circle(0.0, 0.0, 0.9, hex(0xd8453b)),
        },
        Who::Pet(breed, _) => match breed {
            // a snowflake
            Breed::Reindeer => {
                for i in 0..3 {
                    let a = i as f32 / 3.0 * PI + 0.26;
                    let (s, c) = a.sin_cos();
                    ink.line(-c, -s, c, s, 0.26, hex(0xbfe4f7));
                    for q in [-1.0f32, 1.0] {
                        for g in [-0.5f32, 0.5] {
                            ink.line(q * c * 0.55, q * s * 0.55, q * (c * 0.8 - g * s * 0.6), q * (s * 0.8 + g * c * 0.6), 0.2, hex(0xbfe4f7));
                        }
                    }
                }
            }
            // a red nose
            Breed::Rudolph => {
                ink.circle(0.0, 0.0, 0.88, hex(0xe8362f));
                shine(ink);
            }
            // a pine tree
            Breed::Moose => {
                ink.rect(-0.16, 0.5, 0.32, 0.5, 0.05, hex(0x7a5230));
                for (y, r) in [(0.6, 0.85), (0.15, 0.68), (-0.3, 0.5)] {
                    ink.poly(&[(-r, y), (r, y), (0.0, y - 0.8)], hex(0x2f8f5b));
                }
            }
            // a bone
            Breed::BlackDog => {
                for (x, y) in [(-0.7, -0.24), (-0.7, 0.24), (0.7, -0.24), (0.7, 0.24)] {
                    ink.circle(x, y, 0.33, hex(0xfff3dc));
                }
                ink.rect(-0.7, -0.24, 1.4, 0.48, 0.1, hex(0xfff3dc));
                ink.details(true);
                ink.rect(-0.8, -0.2, 1.6, 0.4, 0.1, hex(0xfff3dc));
                ink.details(false);
            }
            // a tennis ball
            Breed::ConePup => {
                ink.circle(0.0, 0.0, 0.9, hex(0xd3e84f));
                ink.details(true);
                for s in [-1.0f32, 1.0] {
                    ink.path(&[(s * 0.62, -0.6), (s * 0.3, -0.25), (s * 0.3, 0.25), (s * 0.62, 0.6)], 0.14, hex(0xffffff));
                }
                ink.details(false);
            }
        },
        // a snowball
        Who::Man(..) => {
            ink.circle(0.0, 0.0, 0.9, hex(0xf4f7fb));
            ink.details(true);
            ink.ell(0.2, 0.35, 0.55, 0.35, hex(0xd6e0ec));
            ink.details(false);
        }
    }
}

/// One of the weights, `r` across from the middle, on the `s` end.
fn weight(ink: &mut Ink, who: &Who, x: f32, y: f32, a: f32, r: f32, s: f32) {
    ink.save();
    ink.translate(x, y);
    ink.rotate(a);
    // (the fish go lengthways along the bar)
    ink.scale(if matches!(who, Who::Thing(Deco::Penguin, ..)) { s * r } else { r }, r);
    emblem(ink, who);
    ink.restore();
}

fn weights(ink: &mut Ink, who: &Who, x: f32, y: f32, half: f32, tip: f32, bend: f32) {
    bar(ink, x, y, half, tip, bend, &mut |ink, s| weight(ink, who, 0.0, 0.0, 0.0, 7.4, s));
}

/// The barbell for squatting with: along their shoulders, or end on across their back.
fn squat_bar(ink: &mut Ink, k: &Kit, p: &Hold, front: bool) {
    let (x, y, tip, on) = barbell_at(k, p);
    let side = k.who.saddled();
    if side {
        // turned end on: one weight this side of them and one beyond
        let half = lerp(24.0, 5.0, on);
        let (s, c) = (0.42 * on).sin_cos();
        let y = y - 1.0 * on;
        let near = |ink: &mut Ink| {
            let (nx, ny) = (x + half * c, y + half * s);
            weight(ink, k.who, nx, ny, 0.0, lerp(7.4, 6.8, on), 1.0);
            if on > 0.5 {
                ink.circle(nx, ny, 1.5, hex(0xb9c2cc));
            }
        };
        if !front {
            ink.line(x - half * c, y - half * s, x + half * c, y + half * s, 1.7, hex(0xb9c2cc));
            weight(ink, k.who, x - half * c, y - half * s, 0.0, lerp(7.4, 6.0, on), -1.0);
        }
        if front == (on > 0.5) {
            near(ink);
        }
    } else if front {
    } else {
        weights(ink, k.who, x, y, lerp(24.0, (k.hw + 11.0).max(24.0), on), tip, 1.6 * (1.0 - k.d) * on);
    }
}

fn behind(ink: &mut Ink, k: &Kit, p: &Hold) {
    let t = k.t;
    match k.w {
        Workout::Squats => {
            rack(ink);
            squat_bar(ink, k, p, false);
        }
        Workout::Rope => skipping_rope(ink, k, p, false),
        Workout::Ball => {
            let b = Beat { t, e: during(t, START - 0.25, START, STOP, STOP + 0.2), f: 0.0, d: k.d, i: 0, side: 0.0, u: progress(t) };
            let sq = squish(&b) * 0.2 * if matches!(k.who, Who::Thing(Deco::Yeti | Deco::Santa, ..)) { 1.9 } else { 1.0 };
            // rolls aside after, and back when they've gone
            let away = -34.0 * during(t, STOP, STOP + 0.4, 7.35, LEN);
            ball(ink, away, sq, away / BALL + p.x / BALL * 1.4 + if p.run > 0.3 { p.phase * 3.0 } else { 0.0 });
        }
        Workout::Treadmill => treadmill(ink, during(t, START - 0.1, START + 0.5, STOP - 0.5, STOP), if (START - 0.2..STOP).contains(&t) { t * 1.9 } else { 0.0 }, false),
        Workout::Bench => {
            bench(ink);
            if bar_behind(k) {
                bench_bar(ink, k, p);
            }
        }
    }
}

fn in_front(ink: &mut Ink, k: &Kit, p: &Hold) {
    match k.w {
        Workout::Bench if !bar_behind(k) => bench_bar(ink, k, p),
        Workout::Squats => squat_bar(ink, k, p, true),
        Workout::Rope => skipping_rope(ink, k, p, true),
        Workout::Treadmill => treadmill(ink, 0.0, 0.0, true),
        _ => {}
    }
}

/// On its rest it's behind them; in use, over them.
fn bar_behind(k: &Kit) -> bool {
    !(0.95..STOP + 0.12).contains(&k.t) || k.who.grip() != Grip::Hands
}

fn bench_bar(ink: &mut Ink, k: &Kit, p: &Hold) {
    let (x, y, tip, on) = barbell_at(k, p);
    weights(ink, k.who, x, y, 23.0, tip, 1.2 * on);
}

/// How far out the ends of the rope are, and where up the room.
fn rope_ends(k: &Kit, p: &Hold) -> (f32, f32) {
    if holds_rope(k.who) {
        (k.hw * 0.85 + 5.0, p.y - k.h * 0.42)
    } else {
        ((k.hw + 9.0).max(33.0), -(k.h * 0.5 + 6.0).clamp(20.0, 40.0) * during(k.t, 0.6, 0.9, STOP + 0.1, STOP + 0.4))
    }
}

fn skipping_rope(ink: &mut Ink, k: &Kit, p: &Hold, front: bool) {
    let (t, h) = (k.t, k.h);
    let have = during(t, 0.85, START, STOP + 0.02, STOP + 0.2);
    if have < 0.02 {
        return;
    }
    let (hx, hy) = rope_ends(k, p);
    let posts = !holds_rope(k.who);
    let mid = if posts { 0.0 } else { p.x };
    if posts && !front {
        // nothing to hold it with: it's turned for them
        for s in [-1.0f32, 1.0] {
            ink.line(s * hx - 5.0, 0.4, s * hx + 5.0, 0.4, 2.4, hex(0x6f7985));
            ink.line(s * hx, 0.0, s * hx, hy, 2.4, hex(0x8d97a3));
            ink.circle(s * hx, hy, 2.8, hex(0xe3b34c));
        }
    }
    // overhead between hops, underfoot at the top of them
    let a = progress(t) * k.who.goes(k.w) * TAU + PI;
    if (a.sin() > 0.0) != front {
        return;
    }
    let c = a.cos();
    // underfoot, or right over their ears
    let reach = if c > 0.0 { -hy + 0.4 } else { h + 20.0 + hy.max(-h - 12.0) };
    let pts: Vec<(f32, f32)> = (0..=16).map(|i| {
        let u = i as f32 / 8.0 - 1.0;
        let belly = (1.0 - u * u).max(0.0);
        (mid + u * hx * (1.0 + if posts { 0.0 } else { 0.3 } * belly), hy + c * reach * belly.powf(0.6) * have)
    }).collect();
    ink.path(&pts, 1.3, hex(0xd8453b));
    ink.details(true);
    for q in pts.chunks(2).filter(|q| q.len() == 2) {
        ink.line(q[0].0, q[0].1, q[1].0, q[1].1, 1.3, hex(0xfff6ea));
    }
    ink.details(false);
    if !posts {
        for s in [-1.0f32, 1.0] {
            ink.line(p.x + s * (hx + 1.6), hy, p.x + s * (hx - 2.0), hy + 0.8, 2.2, hex(0xe3b34c));
        }
    }
}

fn ball(ink: &mut Ink, x: f32, sq: f32, turn: f32) {
    let (rx, ry) = (BALL * (1.0 + sq * 0.8), BALL * (1.0 - sq));
    ink.ell(x, -ry, rx, ry, hex(0xe85d75));
    ink.details(true);
    // a star on it, so it can be seen to roll
    for i in 0..5 {
        let a = turn + i as f32 / 5.0 * TAU;
        let q = |a: f32, r: f32| (x + a.cos() * rx * r, -ry + a.sin() * ry * r);
        ink.poly(&[q(a, 0.62), q(a + 0.62, 0.26), (x, -ry), q(a - 0.62, 0.26)], hex(0xffe9b8));
    }
    ink.ell_rot(x - rx * 0.42, -ry - ry * 0.5, 2.8, 1.5, -0.6, alpha(hex(0xffffff), 0.6));
    ink.details(false);
}

/// What a barbell hangs on.
fn rack(ink: &mut Ink) {
    for x in [-15.0f32, 15.0] {
        ink.line(x - 5.0, 0.0, x + 5.0, 0.0, 2.4, hex(0x6f7985));
        ink.line(x, 0.0, x, -RACK - 6.0, 2.6, hex(0x8d97a3));
        ink.line(x, -RACK + 2.6, x + 3.0, -RACK + 2.6, 1.8, hex(0x6f7985));
    }
}

/// What the treadmill's like, about where they run: the belt going by `go` fast.
fn treadmill(ink: &mut Ink, go: f32, phase: f32, front: bool) {
    let (dark, body, red) = (hex(0x2b2f38), hex(0xe9edf2), hex(0xd8453b));
    if front {
        // the near rail
        ink.rect(-36.0, -BELT + 2.6, 74.0, 5.0, 2.2, body);
        ink.details(true);
        ink.rect(-33.0, -BELT + 4.4, 60.0, 1.3, 0.6, red);
        ink.details(false);
        return;
    }
    // the post and the screen
    ink.line(35.0, -BELT, 41.0, -46.0, 3.2, body);
    ink.line(40.4, -41.0, 28.0, -36.5, 2.2, dark);
    ink.save();
    ink.translate(42.0, -50.0);
    ink.rotate(0.28);
    ink.rect(-3.6, -8.0, 7.2, 15.0, 2.0, dark);
    ink.details(true);
    ink.rect(-2.4, -6.4, 4.8, 8.4, 1.0, mix(hex(0x35506b), hex(0x8df0b0), go));
    ink.circle(0.0, 4.6, 1.2, red);
    ink.details(false);
    ink.restore();
    // the belt
    ink.rect(-37.0, -BELT - 1.0, 76.0, 7.0, 3.5, dark);
    ink.details(true);
    for i in 0..8 {
        let x = 34.0 - ((phase * 34.0 + i as f32 * 9.0).rem_euclid(72.0));
        ink.line(x, -BELT - 0.2, x - 2.2, -BELT + 2.4, 0.9, hex(0x565d6b));
    }
    if go > 0.3 {
        // wind in their wake
        for i in 0..4 {
            let u = (phase * 1.3 + i as f32 * 0.27).fract();
            let (x, y) = (-24.0 - 26.0 * u, -14.0 - 9.0 * i as f32);
            ink.line(x, y, x - 9.0, y, 0.9, alpha(hex(0xffffff), 0.75 * go * (u * PI).sin()));
        }
    }
    ink.details(false);
    for x in [-32.0, 34.0] {
        ink.circle(x, -1.6, 2.0, dark);
    }
}

fn bench(ink: &mut Ink) {
    let (pad, leg) = (hex(0xd8453b), hex(0x8d97a3));
    for x in [-24.0f32, 24.0] {
        ink.line(x, -BENCH + 1.0, x - 2.5, 0.0, 2.2, leg);
        ink.line(x, -BENCH + 1.0, x + 2.5, 0.0, 2.2, leg);
    }
    ink.rect(-32.0, -BENCH - 0.6, 64.0, 5.0, 2.4, pad);
    ink.details(true);
    ink.rect(-29.0, -BENCH + 0.4, 40.0, 1.1, 0.5, alpha(hex(0xffffff), 0.4));
    ink.details(false);
}

/// Sweat, puffs, and the moment they shrink.
fn extras(ink: &mut Ink, k: &Kit, p: &Hold, shrank: bool) {
    let (t, hw, h) = (k.t, k.hw, k.h);
    let drop = hex(0x7cc8f2);
    let under = if k.w == Workout::Treadmill { -BELT } else { 0.0 };
    let hot = during(t, 2.0, 2.6, SLIM - 0.5, SLIM - 0.2);
    let lying = p.rot.abs() > 1.0 && t < SLIM;
    let top = if lying { p.y - hw * 1.2 } else { p.y - h * (1.0 + p.sy) * 0.93 };
    if hot > 0.05 {
        for i in 0..4 {
            let f = t * 1.25 + i as f32 * 0.25;
            let u = f.fract();
            let s = if i % 2 == 0 { -1.0 } else { 1.0 };
            let wild = crate::anim::hash(f as u32, 7 + i);
            let x = p.x + s * (hw * 0.5 + (6.0 + 9.0 * wild) * u);
            let y = top - 9.0 * u * (1.0 - u) * 4.0 * (0.5 + 0.5 * wild) + 14.0 * u * u;
            let r = 1.5 * (1.0 - u * 0.5) * hot;
            ink.circle(x, y, r, drop);
            ink.poly(&[(x - r * 0.8, y - r * 0.4), (x, y - r * 2.4), (x + r * 0.8, y - r * 0.4)], drop);
            ink.details(true);
            ink.circle(x, y, r, drop);
            ink.circle(x - r * 0.3, y, r * 0.35, hex(0xeefaff));
            ink.details(false);
        }
    }
    // bits of whatever they're about, drifting off
    if p.fx > 0.05 {
        for i in 0..3u32 {
            let f = t * 0.8 + i as f32 / 3.0;
            let u = f.fract();
            let wild = crate::anim::hash(f as u32, 31 + i);
            let s = if (f as u32 + i) % 2 == 0 { -1.0 } else { 1.0 };
            let r = 2.7 * p.fx.min(1.0) * (u * PI).sin().max(0.0).sqrt();
            if r > 0.3 {
                ink.save();
                ink.translate(p.x + s * (hw * 0.8 + 6.0 + 12.0 * wild * u), top + h * 0.35 - 20.0 * u);
                ink.rotate(0.5 * (t * 3.0 + i as f32 * 2.0).sin());
                ink.scale(r, r);
                emblem(ink, k.who);
                ink.restore();
            }
        }
    }
    ink.details(true);
    // out of breath
    let puffing = during(t, STOP + 0.15, STOP + 0.25, SLIM - 0.2, SLIM);
    if puffing > 0.0 {
        let u = ((t - STOP) * 2.6).fract();
        for (q, r) in [(0.0, 2.6), (2.8, 1.9), (-1.4, 1.7)] {
            ink.circle(p.x + hw * 0.7 + 9.0 * u + q, top + h * 0.3 - 3.0 * u + q * 0.3, r * (0.5 + u), alpha(hex(0xffffff), 0.8 * (1.0 - u) * puffing));
        }
    }
    let u = (t - SLIM) / 0.75;
    if (0.0..1.0).contains(&u) {
        // poof
        let mid = under - h * 0.5;
        let e = 1.0 - (1.0 - u).powi(3);
        for i in 0..11 {
            let a = i as f32 / 11.0 * TAU + 0.2;
            let far = (hw.max(h * 0.5) + 2.0) * (0.55 + 0.7 * e);
            let r = 5.2 * (1.0 - u).powf(0.7) * (0.8 + 0.4 * crate::anim::hash(i, 3));
            ink.circle(a.cos() * far, mid + a.sin() * far * 0.9, r, alpha(hex(0xffffff), 0.92 * (1.0 - u * u)));
        }
    }
    let u = (t - SLIM - 0.1) / 1.2;
    if (0.0..1.0).contains(&u) {
        // stars and their own things, and little arrows down for what came off
        let e = 1.0 - (1.0 - u).powi(2);
        for i in 0..8u32 {
            let a = i as f32 / 8.0 * TAU + 0.4;
            let far = 20.0 + 27.0 * e;
            let r = 3.4 * (1.0 - u) * if i % 2 == 0 { 1.0 } else { 0.7 };
            let (x, y) = (a.cos() * far, under - h * 0.55 + a.sin() * far * 0.72);
            if i % 2 == 0 {
                ink.save();
                ink.translate(x, y);
                ink.rotate((t * 2.0 + i as f32).sin() * 0.5);
                ink.scale(r * 1.35, r * 1.35);
                ink.details(false);
                emblem(ink, k.who);
                ink.details(true);
                ink.restore();
            } else {
                star(ink, x, y, r, a + t * 2.0, hex(0xffd04a));
            }
        }
        if shrank {
            for s in [-1.0f32, 1.0] {
                let (x, y) = (s * (hw + 13.0), under - h * 0.9 + 16.0 * e);
                let c = alpha(hex(0x35a06b), (1.0 - u) * 1.6);
                ink.line(x, y - 7.0, x, y, 2.4, c);
                ink.poly(&[(x - 4.0, y - 1.0), (x + 4.0, y - 1.0), (x, y + 4.4)], c);
            }
        }
    }
    ink.details(false);
}

fn star(ink: &mut Ink, x: f32, y: f32, r: f32, a: f32, col: Rgba) {
    let pts: Vec<(f32, f32)> = (0..10).map(|i| {
        let g = a + i as f32 / 10.0 * TAU;
        let r = if i % 2 == 0 { r } else { r * 0.45 };
        (x + g.cos() * r, y + g.sin() * r)
    }).collect();
    ink.poly(&pts, col);
}

// ---- the room ------------------------------------------------------------------------------------

/// The room itself, `root` as in `stage` but about the middle of it. `busy`: what's
/// being used, which `stage` draws.
/// `tilt`: a machine rocking on its feet, and how far over it is.
pub fn room(ink: &mut Ink, gpu: &Gpu, root: Xf, busy: Option<Workout>, tilt: Option<(Workout, f32)>, pal: &[Rgba]) {
    let line = root.unit() * 0.62;
    let (w, _) = ROOM;
    let half = w * 0.5;
    let col = |i: usize| if pal.is_empty() { hex(0xd8453b) } else { pal[i % pal.len()] };
    ink.begin(root, hex(decor::INK), line, 1.0);
    ink.details(true);
    // the wall, papered in soft stripes, and boards along the bottom
    ink.rect(-half - 2.0, -WALL - 2.0, w + 4.0, WALL + 4.0, 0.0, hex(0xf8e7cd));
    for i in 0..22 {
        ink.rect(-half + i as f32 * 20.0 + 1.0, -WALL - 2.0, 9.0, WALL, 0.0, hex(0xf4dcbb));
    }
    ink.rect(-half - 2.0, -25.0, w + 4.0, 26.0, 0.0, hex(0x9fc4a6));
    for i in 0..37 {
        ink.rect(-half + i as f32 * 12.0, -23.0, 0.8, 20.0, 0.0, hex(0x88b091));
    }
    ink.rect(-half - 2.0, -26.6, w + 4.0, 2.6, 0.0, hex(0xfff8ea));
    ink.rect(-half - 2.0, -3.0, w + 4.0, 3.2, 0.0, hex(0xfff8ea));
    // the floor
    ink.rect(-half - 2.0, 0.0, w + 4.0, 26.0, 0.0, hex(0xd99a62));
    for (y, k) in [(5.0, 0.0), (11.5, 30.0), (19.0, 12.0)] {
        ink.rect(-half - 2.0, y, w + 4.0, 0.7, 0.0, hex(0xc4864f));
        for i in 0..8 {
            ink.rect(-half + k + i as f32 * 58.0, y - 5.4, 0.7, 5.4, 0.0, hex(0xc4864f));
        }
    }
    ink.rect(-half - 2.0, 0.0, w + 4.0, 1.6, 0.0, alpha(hex(0x5b3a24), 0.22));
    ink.details(false);
    ink.flush(gpu);

    ink.begin(root, hex(decor::INK), line, 1.0);
    // over the bench: a window onto the snow, and a poster of a gingerbread arm
    let x = Workout::Bench.x();
    ink.rect(x - 35.0, -86.0, 36.0, 40.0, 3.0, hex(0xfff8ea));
    ink.details(true);
    ink.rect(x - 32.0, -83.0, 30.0, 34.0, 1.5, hex(0x7fb2d9));
    ink.poly(&[(x - 32.0, -49.0), (x - 32.0, -53.5), (x - 24.0, -55.0), (x - 14.0, -52.0), (x - 7.0, -53.6), (x - 2.0, -52.4), (x - 2.0, -49.0)], hex(0xf4f7fb));
    ink.rect(x - 35.0, -49.6, 36.0, 4.0, 1.0, hex(0xfff8ea));
    for (dx, y, r) in [(-26.0, -76.0, 1.2), (-19.5, -68.0, 1.0), (-7.0, -78.0, 1.3), (-12.0, -61.0, 1.1), (-28.0, -63.0, 0.9), (-5.5, -67.0, 0.9)] {
        ink.circle(x + dx, y, r, hex(0xffffff));
    }
    ink.rect(x - 18.0, -83.0, 1.8, 35.0, 0.0, hex(0xfff8ea));
    ink.rect(x - 32.0, -67.0, 30.0, 1.8, 0.0, hex(0xfff8ea));
    ink.details(false);
    let q = |dx: f32, y: f32| (x + 23.0 + dx, y);
    ink.rect(x + 9.0, -86.0, 28.0, 36.0, 2.0, hex(0xc8322b));
    ink.details(true);
    ink.circle(x + 23.0, -67.0, 11.0, hex(0xffd98a));
    ink.details(false);
    let arm = [q(-7.0, -60.0), q(3.5, -60.5), q(5.0, -71.5)];
    ink.path(&arm, 5.0, hex(0xb9713a));
    ink.circle(x + 22.0, -63.6, 3.6, hex(0xb9713a));
    ink.circle(x + 27.6, -74.0, 3.4, hex(0xb9713a));
    ink.details(true);
    ink.path(&arm, 4.4, hex(0xc98249));
    ink.circle(x + 22.0, -63.4, 3.0, hex(0xc98249));
    for dx in [-8.0, 0.0, 8.0] {
        ink.rect(x + 20.4 + dx, -54.6, 5.2, 1.6, 0.8, hex(0xfff6ea));
    }
    ink.details(false);
    // the mirror by the squat rack, reflecting nothing in particular
    let x = Workout::Squats.x();
    ink.rect(x - 34.0, -88.0, 68.0, 82.0, 5.0, hex(0xe3b34c));
    ink.details(true);
    ink.rect(x - 30.5, -84.5, 61.0, 75.0, 3.0, hex(0xcfe6ee));
    for (dx, wd) in [(-8.0, 9.0), (7.0, 4.0), (24.0, 5.0)] {
        ink.poly(&[(x + dx, -84.5), (x + dx + wd, -84.5), (x + dx + wd - 22.0, -9.5), (x + dx - 22.0, -9.5)], alpha(hex(0xffffff), 0.42));
    }
    ink.details(false);
    // over the mat, pennants
    let x = Workout::Rope.x();
    ink.path(&[(x - 38.0, -80.0), (x - 19.0, -74.0), (x, -72.0), (x + 19.0, -74.0), (x + 38.0, -80.0)], 0.9, hex(0x7a5230));
    for (i, (dx, y)) in [(-30.0, -77.6), (-15.0, -73.5), (0.0, -72.0), (15.0, -73.5), (30.0, -77.6)].into_iter().enumerate() {
        ink.poly(&[(x + dx - 5.5, y), (x + dx + 5.5, y), (x + dx, y + 13.0)], [hex(0xd8453b), hex(0xfff6ea), hex(0x2f8f5b), hex(0xfff6ea), hex(0xd8453b)][i]);
    }
    // by the ball, a clock and a shelf of towels
    let x = Workout::Ball.x();
    ink.circle(x - 20.0, -72.0, 9.5, hex(0x2f7a4a));
    ink.details(true);
    ink.circle(x - 20.0, -72.0, 7.6, hex(0xfffaf0));
    ink.line(x - 20.0, -72.0, x - 20.0, -77.0, 1.2, hex(0x2b2f38));
    ink.line(x - 20.0, -72.0, x - 16.4, -70.4, 1.2, hex(0x2b2f38));
    ink.circle(x - 20.0, -72.0, 1.0, hex(0xd8453b));
    ink.details(false);
    for (i, y) in [-68.0f32, -73.4, -78.8].into_iter().enumerate() {
        ink.rect(x + 4.0 + i as f32, y, 24.0 - 2.0 * i as f32, 5.4, 2.4, [hex(0xd8453b), hex(0xfff6ea), hex(0x7cc4ea)][i]);
    }
    ink.rect(x, -62.6, 32.0, 2.8, 1.0, hex(0xb9713a));
    // over the treadmill, a hill to run at
    let x = Workout::Treadmill.x() - 6.0;
    ink.rect(x - 26.0, -86.0, 46.0, 28.0, 2.0, hex(0xfff8ea));
    ink.details(true);
    ink.rect(x - 23.0, -83.0, 40.0, 22.0, 1.0, hex(0x8fc3e6));
    ink.circle(x + 9.0, -78.0, 2.8, hex(0xffe08a));
    ink.poly(&[(x - 23.0, -61.0), (x - 10.0, -76.0), (x + 4.0, -61.0)], hex(0xf4f7fb));
    ink.poly(&[(x - 7.0, -61.0), (x + 6.0, -71.0), (x + 17.0, -61.0)], hex(0xd6e0ec));
    ink.details(false);
    ink.flush(gpu);

    // the machines
    let place = |ink: &mut Ink, w: Workout| {
        let stood = root.then(&at(w.x(), 0.0));
        let xf = tilt.filter(|t| t.0 == w).map_or(stood, |(_, a)| stood.then(&rot(a)));
        ink.begin(xf, hex(decor::INK), line, 1.0);
    };
    place(ink, Workout::Bench);
    for x in [-16.0f32, 16.0] {
        ink.line(x, 1.0, x, -RACK + 3.0, 2.4, hex(0x8d97a3));
        ink.path(&[(x - 2.6, -RACK - 0.6), (x - 1.8, -RACK + 2.6), (x + 1.8, -RACK + 2.6), (x + 2.6, -RACK - 0.6)], 1.6, hex(0x8d97a3));
    }
    if busy != Some(Workout::Bench) {
        bench(ink);
        barbell(ink, 0.0, -RACK, 23.0, pal);
    }
    ink.flush(gpu);
    place(ink, Workout::Squats);
    if busy != Some(Workout::Squats) {
        rack(ink);
        barbell(ink, 0.0, -RACK, 24.0, pal);
    }
    ink.flush(gpu);
    place(ink, Workout::Rope);
    ink.ell(0.0, 6.0, 36.0, 5.6, hex(0x2f7a4a));
    ink.details(true);
    ink.ell(0.0, 5.6, 32.0, 4.2, hex(0x3c8f59));
    ink.details(false);
    if busy != Some(Workout::Rope) {
        // laid ready in a loop
        let pts: Vec<(f32, f32)> = (0..=22).map(|i| { let a = 0.35 + i as f32 / 22.0 * (TAU - 0.7); (17.0 * a.cos(), 5.0 + 3.4 * a.sin()) }).collect();
        ink.path(&pts, 1.4, hex(0xd8453b));
        ink.details(true);
        for q in pts.chunks(2).filter(|q| q.len() == 2) {
            ink.line(q[0].0, q[0].1, q[1].0, q[1].1, 1.4, hex(0xfff6ea));
        }
        ink.details(false);
        ink.line(pts[0].0, pts[0].1, 23.0, 7.6, 2.3, hex(0xe3b34c));
        ink.line(pts[22].0, pts[22].1, 23.0, 2.4, 2.3, hex(0xe3b34c));
    }
    ink.flush(gpu);
    place(ink, Workout::Ball);
    if busy != Some(Workout::Ball) {
        ink.details(true);
        ink.ell(0.0, 0.6, BALL, 2.0, alpha(hex(0x2a1b12), 0.25));
        ink.details(false);
        ball(ink, 0.0, 0.0, 0.3);
    }
    // kettlebells beside it
    for (x, r, c) in [(29.0, 5.2, 0), (-31.0, 4.2, 2)] {
        ink.path(&[(x - r * 0.55, -r * 1.5), (x - r * 0.5, -r * 2.5), (x + r * 0.5, -r * 2.5), (x + r * 0.55, -r * 1.5)], 1.6, hex(0x2b2f38));
        ink.circle(x, -r, r, col(c));
        ink.details(true);
        ink.ell_rot(x - r * 0.35, -r * 1.35, r * 0.3, r * 0.17, -0.6, alpha(hex(0xffffff), 0.6));
        ink.details(false);
    }
    ink.flush(gpu);
    place(ink, Workout::Treadmill);
    if busy != Some(Workout::Treadmill) {
        treadmill(ink, 0.0, 0.0, false);
        treadmill(ink, 0.0, 0.0, true);
    }
    ink.flush(gpu);

    // lights along the top
    ink.begin(root, hex(decor::INK), line, 1.0);
    let n = 14;
    let sag = |x: f32| {
        let u = ((x + half) / (w / 5.0)).fract();
        -WALL + 2.0 + 9.0 * 4.0 * u * (1.0 - u)
    };
    let pts: Vec<(f32, f32)> = (0..=60).map(|i| { let x = -half + w * i as f32 / 60.0; (x, sag(x)) }).collect();
    ink.path(&pts, 0.9, hex(0x2f5a3c));
    for i in 0..n * 2 {
        let x = -half + (i as f32 + 0.5) * w / (n * 2) as f32;
        let y = sag(x);
        let c = col(i);
        ink.glow(x, y + 3.4, 8.0, c, 0.7);
        ink.ell(x, y + 3.6, 1.9, 2.9, c);
        ink.details(true);
        ink.ell(x - 0.5, y + 2.8, 0.6, 1.0, alpha(hex(0xffffff), 0.8));
        ink.details(false);
    }
    ink.flush(gpu);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visit_takes_one_step_off_and_never_goes_below_usual() {
        let mut s = 2.4;
        let mut visits = 0;
        while s > 1.0 {
            let next = slimmer(s);
            assert!(next < s && s - next <= STEP + 1e-5);
            s = next;
            visits += 1;
        }
        assert_eq!((s, visits), (1.0, 8));
        assert_eq!(slimmer(1.0), 1.0);
        assert_eq!(slimmer(0.62), 0.62);
        // one biscuit is one visit
        assert_eq!(slimmer(crate::feast::fed_size(1.0, 1.0)), 1.0);
        // a clock put back can't keep anyone in
        assert_eq!(elapsed(now() + 60_000), LEN);
    }

    pub fn everyone() -> Vec<Who> {
        let mut all: Vec<Who> = crate::feast::EATERS.into_iter().map(|d| Who::Thing(d, 17, 0, 0)).collect();
        all.extend([Breed::Reindeer, Breed::Rudolph, Breed::Moose, Breed::BlackDog, Breed::ConePup].map(|b| Who::Pet(b, 11)));
        let (r, parts) = snowman::from_gift(7);
        all.push(Who::Man(r, parts));
        all
    }

    fn numbers(p: &Hold) -> [f32; 14] {
        [p.x, p.y, p.rot.sin(), p.spin.cos(), p.sy, p.up, p.look, p.ext, p.bar.0, p.bar.1, p.tip, p.belly, p.pop, p.phase * p.run]
    }

    /// Nobody does a workout the way anybody else does.
    #[test]
    fn everyone_has_their_own_way_on_every_machine() {
        let all = everyone();
        for w in Workout::ALL {
            let ways: Vec<Vec<f32>> = all.iter().map(|who| (0..80).flat_map(|i| numbers(&hold(who, w, START + 0.05 * i as f32, 14.0, 33.0))).collect()).collect();
            for a in 0..ways.len() {
                for b in 0..a {
                    let far: f32 = ways[a].iter().zip(&ways[b]).map(|(x, y)| (x - y).abs()).sum();
                    assert!(far > 4.0, "{w:?}: {:?} and {:?}", all[a], all[b]);
                }
            }
        }
    }

    /// Moving smoothly all through, in the room, and gone at the end.
    #[test]
    fn nobody_jumps_about_or_leaves_the_room() {
        for who in everyone() {
            for w in Workout::ALL {
                for size in [1.0, 2.4] {
                    let (_, hw, h) = who.fit(size);
                    assert!(h < 70.0 && hw < 45.0, "{who:?} {hw} {h}");
                    let mut last: Option<Hold> = None;
                    let n = 780;
                    for i in 0..n {
                        let t = i as f32 / n as f32 * LEN;
                        let p = hold(&who, w, t, hw, h);
                        assert!(numbers(&p).iter().all(|v| v.is_finite()));
                        if let Some(q) = last {
                            let turn = ((p.rot - q.rot + PI).rem_euclid(TAU) - PI).abs();
                            assert!((p.x - q.x).abs() < 6.0 && (p.y - q.y).abs() < 9.0 && turn < 0.5, "{who:?} {w:?} at {t}: {} {} {turn}", p.x - q.x, p.y - q.y);
                        }
                        if t > 0.6 && t < 7.2 {
                            assert!(p.y - h > -WALL - 6.0 || p.rot.abs() > 1.0, "{who:?} {w:?} at {t}: {}", p.y - h);
                        }
                        last = Some(p);
                    }
                    assert!(hold(&who, w, LEN, hw, h).y < -WALL);
                }
            }
        }
    }
}
