//! Feeding: what's food, which bits of food can be pulled off bigger things, who eats,
//! and how each of them eats it.
//!
//! Everyone has their own way of eating and of being pleased about it: the bunny
//! nibbles and does a binky, the owl swallows it whole and its head goes right round,
//! the penguin catches it in the air and spins on its belly. A meal runs `LEN` seconds;
//! `act` says how the eater is `t` seconds in (moved, turned, mouth open, cheeks full,
//! how much food is left) and its drawing follows, so hats and anything held keep up.
//! `garnish` adds what goes over the top: the food itself, crumbs, notes, hearts.

use crate::anim::hash;
use crate::critter::{self, Breed};
use crate::gfx::Gpu;
use crate::snowman;
use crate::decor::{self, pc, Deco, Pose};
use crate::ink::{alpha, hex, lerp, mix, shade, smoothstep, Ink, Rgba, Xf};
use std::f32::consts::{PI, TAU};

/// When it's swallowed (and the eater grows), and when the whole thing is over, s.
pub const GULP: f32 = 1.6;
pub const LEN: f32 = 4.2;

/// Something being eaten, and for how long so far.
#[derive(Clone, Copy, Debug)]
pub struct Meal {
    pub t: f32,
    pub food: Deco,
    pub seed: u32,
    pub taken: u16,
    /// it's one of the others being eaten, not food
    pub prey: Option<Prey>,
}

/// Someone being eaten.
#[derive(Clone, Copy, Debug)]
pub struct Prey {
    pub who: Flesh,
    /// how big they are next to whoever's eating them (across)
    pub bulk: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Flesh {
    /// the meal's `food`
    Thing,
    Pet(Breed),
    Man([f32; 3], snowman::Parts),
}

/// How much of someone there is: their bulk at `size` times their usual one, in square
/// sketch units of the yard's things. Only the creature itself: not its tree or its post.
pub fn bulk(kind: Deco, size: f32) -> f32 {
    let (hw, h) = crate::gym::just_them(kind).map_or(kind.size(), |(_, hw, h)| (hw, h));
    2.0 * hw * h * (decor::UNIT * size).powi(2)
}

pub fn bulk_pet(b: Breed, size: f32) -> f32 {
    // (a good part of the height is legs and antlers)
    2.0 * b.half_len() * b.height() * 0.65 * size * size
}

/// `r` in pixels at a scale of 1.
pub fn bulk_man(r: [f32; 3]) -> f32 {
    r.iter().map(|r| 3.2 * r * r).sum()
}

/// How filling someone is, by how big they are next to whoever eats them (`bulk`s): a
/// bunny's hardly a snack to a yeti, but a yeti's a feast for a bunny.
pub fn portion_of(prey: f32, eater: f32) -> f32 {
    (3.5 * prey / eater.max(1.0)).clamp(0.3, 22.0)
}

impl Meal {
    /// (a gingerbread man's still a biscuit)
    fn bleeds(&self) -> bool {
        self.prey.is_some_and(|p| !matches!(p.who, Flesh::Thing) || self.food != Deco::Gingerbread)
    }
}

impl Meal {
    /// `dt` later: whether this was the moment it was swallowed.
    pub fn step(&mut self, dt: f32) -> bool {
        let before = self.t;
        self.t += dt;
        before < GULP && self.t >= GULP
    }
}

// ---- food -------------------------------------------------------------------------------

/// How filling something is, or `None` if it isn't food (or it's all been taken).
pub fn portion(kind: Deco, taken: u16) -> Option<f32> {
    use Deco::*;
    Some(match kind {
        Gumdrops => (drops(taken).len() as f32 * 0.7).min(1.8),
        Berry | Sweet => 0.5,
        Marshmallow | Gumdrop => 0.7,
        CandyCane | Lollipop | WrappedCandy | Peppermint | Cookie | Carrot | Pear | Milk | Gingerbread | GingerStar => 1.0,
        GingerTree | YuleLog | Cocoa => 1.8,
        CookiePlate if taken & 0b111 != 0b111 => 1.8,
        _ => return None,
    })
}

/// Drunk rather than bitten.
fn drink(kind: Deco) -> bool {
    matches!(kind, Deco::Cocoa | Deco::Milk)
}

/// Would `eater` eat `food`? (No gingerbread man eats plain gingerbread.)
pub fn likes(eater: Deco, food: Deco) -> bool {
    eats(eater) && !(eater == Deco::Gingerbread && matches!(food, Deco::GingerStar | Deco::GingerTree))
}

/// The ones that eat.
pub fn eats(kind: Deco) -> bool {
    EATERS.contains(&kind)
}

pub const EATERS: [Deco; 21] = [
    Deco::Bunny, Deco::Cardinal, Deco::Teddy, Deco::Penguin, Deco::Owl, Deco::Elf, Deco::Yeti, Deco::Santa,
    Deco::Gingerbread, Deco::Angel, Deco::Nutcracker, Deco::RockingHorse, Deco::JackInBox, Deco::Partridge,
    Deco::Doves, Deco::Goose, Deco::Swan, Deco::Piper, Deco::Drummer, Deco::Fox, Deco::Grinch,
];

/// The biggest anyone gets, times their usual size.
pub const BIGGEST: f32 = 2.4;

/// How big something `size` times its usual size is after eating `portion`: a clear
/// step the first few times, then less and less as it nears `BIGGEST`.
pub fn fed_size(size: f32, portion: f32) -> f32 {
    size + (BIGGEST - size).max(0.0) * (1.0 - 0.9f32.powf(portion))
}

/// A bit of food on a bigger thing.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// which bit of `taken` it is
    pub bit: u8,
    /// its middle, and how close to that counts as on it (sketch units)
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub food: Deco,
    pub seed: u32,
    /// its size on there, and once it's off (times the food's own size)
    pub from: f32,
    pub to: f32,
}

/// The food that can be pulled off `kind`, the ones in front first.
/// `filled`: the places among those taken that have something else put in them.
pub fn parts(kind: Deco, seed: u32, taken: u16, filled: u16) -> Vec<Part> {
    let mk = |bit: u8, x: f32, y: f32, r: f32, food: Deco, seed: u32, from: f32, to: f32| Part { bit, x, y, r, food, seed, from, to };
    let mut v = match kind {
        Deco::Partridge => PEARS.iter().enumerate().map(|(k, &(x, y, s))| mk(k as u8, x, y + 6.5 * s, 4.6 * s, Deco::Pear, 0, s / 2.15, 0.62)).collect(),
        Deco::Stocking => vec![mk(0, 4.0, -32.4, 3.6, Deco::CandyCane, 0, 0.4, 0.62)],
        Deco::GiftSack => vec![mk(0, -1.4, -26.4, 3.8, Deco::CandyCane, 0, 0.38, 0.62)],
        Deco::Cocoa => MALLOWS.iter().enumerate().map(|(k, &x)| mk(k as u8, x, -19.4, 1.9, Deco::Marshmallow, 0, 0.5, 1.25)).collect(),
        Deco::CookiePlate => vec![
            mk(1, 3.0, -7.6, 4.2, Deco::Cookie, 1, 1.0, 1.5),
            mk(3, 12.2, -9.4, 4.0, Deco::Milk, 0, 1.0, 1.35),
            mk(2, -9.6, -3.6, 2.4, Deco::Cookie, 2, 0.8, 1.5),
            mk(0, -5.0, -11.0, 4.2, Deco::Cookie, 0, 1.14, 1.5),
        ],
        Deco::Gumdrops => drops(taken & !filled).into_iter().rev().map(|(x, y, k)| mk(k as u8, x, y - 3.2, 2.4, Deco::Gumdrop, k as u32, 1.0, 1.2)).collect(),
        Deco::GingerHouse => (0..6u8)
            .map(|k| {
                let (x, y) = roof_sweet(k as u32);
                mk(k, x, y, 2.0, Deco::Sweet, seed.wrapping_add(k as u32), 0.47, 1.2)
            })
            .chain(BASE_SWEETS.iter().enumerate().map(|(k, &x)| mk(6 + k as u8, x, -1.8, 2.5, Deco::Sweet, k as u32 + 1, 0.7, 1.2)))
            .collect(),
        Deco::Holly => berry_spots(0.0, -7.6, 2.0).iter().enumerate().map(|(k, &(x, y))| mk(k as u8, x, y, 1.9, Deco::Berry, 0, 0.77, 1.3)).collect(),
        Deco::Candle => berry_spots(0.0, -2.0, 1.1).iter().enumerate().map(|(k, &(x, y))| mk(k as u8, x, y, 1.3, Deco::Berry, 0, 0.42, 1.3)).collect(),
        Deco::Mistletoe => PEARLS.iter().enumerate().map(|(k, &(x, y))| mk(k as u8, x, y, 1.6, Deco::Berry, 1, 0.56, 1.3)).collect(),
        Deco::Wreath => (0..5u8)
            .map(|k| {
                let (x, y) = wreath_berries(k as u32);
                mk(k, x + 0.4, y + 0.6, 2.0, Deco::Berry, 0, 0.5, 1.3)
            })
            .collect(),
        _ => vec![],
    };
    v.retain(|p| !gone(taken, p.bit as usize));
    if kind == Deco::Gumdrops && v.len() < 2 {
        // the last of the pile is just picked up
        v.clear();
    }
    v
}

/// The empty places in `kind` where food has been pulled off, as the food was.
pub fn empty(kind: Deco, seed: u32, taken: u16, filled: u16) -> Vec<Part> {
    (0..16u8).filter(|&b| gone(taken, b as usize)).filter_map(|b| parts(kind, seed, taken & !(1 << b), filled & !(1 << b)).into_iter().find(|p| p.bit == b)).collect()
}

impl Part {
    /// How big `food` is drawn in this place (times its own sketch size): as big as
    /// what was there.
    pub fn scale(&self, food: Deco) -> f32 {
        let across = |d: Deco| {
            let (hw, h) = d.size();
            (hw * 2.0).max(h)
        };
        let k = self.from * across(self.food) / across(food);
        // something else is never made bigger to fill the place
        if food == self.food { k } else { k.min(0.8) }
    }
    /// Is `food` just what was here before?
    pub fn is(&self, food: Deco, seed: u32) -> bool {
        self.food == food && if food == Deco::Sweet { self.seed == seed } else { seed % food.colors() == self.seed % food.colors() }
    }
}

/// The part of `kind` at (x, y), sketch units, if there's one there: the nearest.
/// `least`: the smallest anything counts as, to be possible to point at.
#[allow(clippy::too_many_arguments)]
pub fn part_at(kind: Deco, seed: u32, taken: u16, filled: u16, x: f32, y: f32, least: f32) -> Option<Part> {
    let near = |p: &Part| (p.x - x).hypot(p.y - y) / p.r.max(least);
    parts(kind, seed, taken, filled).into_iter().filter(|p| near(p) <= 1.0).min_by(|a, b| near(a).total_cmp(&near(b)))
}

/// Has bit `k` been taken?
pub fn gone(taken: u16, k: usize) -> bool {
    taken & (1 << k) != 0
}

/// Where the pears hang in the partridge's tree, and how big: (x, y, scale).
pub const PEARS: [(f32, f32, f32); 3] = [(-7.2, -21.0, 1.05), (7.4, -21.6, 1.1), (-0.6, -20.6, 0.9)];
pub const MALLOWS: [f32; 3] = [-3.6, 0.3, 3.6];
pub const PEARLS: [(f32, f32); 5] = [(-1.6, -10.8), (1.6, -11.2), (0.0, -9.0), (-3.2, -8.8), (3.0, -9.0)];
pub const BASE_SWEETS: [f32; 4] = [-15.5, -9.5, 9.5, 15.5];

pub fn roof_sweet(k: u32) -> (f32, f32) {
    let x = if k % 2 == 0 { -1.0 } else { 1.0 } * (3.0 + (k as f32 + 0.5) / 6.0 * 15.0);
    (x, -24.0 - (1.0 - (x.abs() / 22.5)) * 18.0)
}

pub fn wreath_berries(k: u32) -> (f32, f32) {
    let a = TAU * k as f32 / 5.0 - 0.9;
    (a.cos() * 11.5, -23.0 + a.sin() * 11.5)
}

pub fn berry_spots(x: f32, y: f32, r: f32) -> [(f32, f32); 3] {
    [(-1.0f32, 0.0f32), (1.0, 0.15), (0.05, -1.1)].map(|(dx, dy)| (x + dx * r * 0.85, y + dy * r * 0.85))
}

/// The gumdrops left in a pile, piled up again without the ones taken: (x, y, which).
pub fn drops(taken: u16) -> Vec<(f32, f32, usize)> {
    let left: Vec<usize> = (0..6).filter(|&k| !gone(taken, k)).collect();
    let spots: &[(f32, f32)] = match left.len() {
        0 => &[],
        1 => &[(0.0, 0.0)],
        2 => &[(-3.6, 0.0), (3.6, 0.0)],
        3 => &[(-7.0, 0.0), (0.0, 0.0), (7.0, 0.0)],
        4 => &[(-7.0, 0.0), (0.0, 0.0), (7.0, 0.0), (-3.5, -5.4)],
        5 => &[(-7.0, 0.0), (0.0, 0.0), (7.0, 0.0), (-3.5, -5.4), (3.5, -5.4)],
        _ => &[(-7.0, 0.0), (0.0, 0.0), (7.0, 0.0), (-3.5, -5.4), (3.5, -5.4), (0.0, -10.8)],
    };
    spots.iter().zip(left).map(|(&(x, y), k)| (x, y, k)).collect()
}

// ---- how each of them eats -----------------------------------------------------------------

/// How an eater is this frame. All zero is not eating at all.
#[derive(Clone, Copy, Default, Debug)]
pub struct Act {
    pub on: bool,
    pub t: f32,
    pub meal: Option<(Deco, u32, u16)>,
    pub prey: Option<Prey>,
    pub bleeds: bool,
    /// how much of the food is left, 0..1
    pub left: f32,
    /// where the food is, from the mouth; or from its feet as it stood, if `loose`
    pub at: (f32, f32),
    pub loose: bool,
    pub tilt: f32,
    /// the whole figure: moved, tipped about a point `pivot` up, turned about on the
    /// spot (radians, seen from the side) and stretched
    pub x: f32,
    pub y: f32,
    pub rot: f32,
    pub pivot: f32,
    pub spin: f32,
    pub sx: f32,
    pub sy: f32,
    /// the head: moved and turned
    pub hx: f32,
    pub hy: f32,
    pub hr: f32,
    /// mouth open, cheeks full, 0..1
    pub open: f32,
    pub cheek: f32,
    /// eyes shut with pleasure
    pub joy: bool,
    /// hands to the mouth, and thrown up (or wings), 0..1
    pub arm: f32,
    pub up: f32,
    pub belly: f32,
    /// a swallow on its way down, 0..1
    pub gulp: f32,
    /// its own special bit (see each)
    pub ext: f32,
    pub air: bool,
    /// in the gym, which draws what they lift with itself: no arms
    pub bare: bool,
    /// of those that come with a tree, a post or an egg: 1 just them, 2 just that
    pub part: u8,
}

fn rot(a: f32) -> Xf {
    let (s, c) = a.sin_cos();
    Xf { a: c, b: s, c: -s, d: c, x: 0.0, y: 0.0 }
}

fn at(x: f32, y: f32) -> Xf {
    Xf { x, y, ..Xf::ID }
}

pub fn inverse(m: &Xf) -> Xf {
    let det = m.a * m.d - m.b * m.c;
    let det = if det.abs() < 1e-6 { 1e-6f32.copysign(det) } else { det };
    Xf { a: m.d / det, b: -m.b / det, c: -m.c / det, d: m.a / det, x: (m.c * m.y - m.d * m.x) / det, y: (m.b * m.x - m.a * m.y) / det }
}

impl Act {
    /// The whole figure's move, in its sketch units.
    pub fn root(&self) -> Xf {
        if !self.on {
            return Xf::ID;
        }
        let c = self.spin.cos();
        let c = if c.abs() < 0.12 { 0.12f32.copysign(c) } else { c };
        at(self.x, self.y - self.pivot)
            .then(&Xf { a: c, ..Xf::ID })
            .then(&rot(self.rot))
            .then(&at(0.0, self.pivot))
            .then(&Xf { a: 1.0 + self.sx, d: 1.0 + self.sy, ..Xf::ID })
    }
    /// The head's move, for a head drawn about its own middle.
    pub fn head(&self) -> Xf {
        at(self.hx, self.hy).then(&rot(self.hr))
    }
    /// Move a head drawn about (`cx`, `cy`).
    pub fn nod(&self, ink: &mut Ink, cx: f32, cy: f32) {
        if self.on || self.bare {
            ink.translate(cx + self.hx, cy + self.hy);
            ink.rotate(self.hr);
            ink.translate(-cx, -cy);
        }
    }
}

/// 0..1..0 between `a` and `b`.
fn bump(t: f32, a: f32, b: f32) -> f32 {
    if t > a && t < b {
        ((t - a) / (b - a) * PI).sin()
    } else {
        0.0
    }
}

/// 0..1 rising over `a0`..`a1`, falling back over `b0`..`b1`.
fn during(t: f32, a0: f32, a1: f32, b0: f32, b1: f32) -> f32 {
    smoothstep(a0, a1, t) * (1.0 - smoothstep(b0, b1, t))
}

/// How much is left after `n` even bites between `a` and `b`.
fn bites(t: f32, n: f32, a: f32, b: f32) -> f32 {
    let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
    1.0 - (u * n).floor() / n
}

/// Something thrown from `p0` to `p1` over `a`..`b`, `high` above the straight line.
fn thrown(t: f32, a: f32, b: f32, p0: (f32, f32), p1: (f32, f32), high: f32) -> (f32, f32) {
    let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
    (lerp(p0.0, p1.0, u), lerp(p0.1, p1.1, u) - 4.0 * u * (1.0 - u) * high)
}

/// How something eating is, `m.t` seconds in.
pub fn act(kind: Deco, m: &Meal) -> Act {
    let t = m.t;
    let b = |a: f32, c: f32| bump(t, a, c);
    let s = |a: f32, c: f32| smoothstep(a, c, t);
    // what most of them do: a few bites, full cheeks, a swallow, and shut eyes after
    let mut a = base(m);
    match kind {
        // sits up with it in its paws and nibbles very fast; then a binky: a leap with a
        // twist in the air, and another
        Deco::Bunny => {
            a.ext = during(t, 0.0, 0.3, 1.6, 1.85);
            a.left = bites(t, 8.0, 0.35, 1.5);
            a.hy = 0.4 * (t * 50.0).sin() * during(t, 0.3, 0.4, 1.4, 1.5);
            a.arm = during(t, 0.0, 0.25, 1.5, 1.7);
            a.open *= 0.6;
            let (h1, h2) = (b(1.95, 2.7), b(2.85, 3.5));
            a.y = -17.0 * h1 - 11.0 * h2;
            a.pivot = 7.0;
            a.spin = TAU * s(2.0, 2.65);
            a.rot = 0.4 * (t * 14.0).sin() * h2 - 0.25 * h1;
            a.sy = -0.16 * (b(1.8, 1.97) + b(2.68, 2.87) + b(3.48, 3.7));
            a.sx = -a.sy * 0.7;
            a.up = h1.max(h2);
            a.air = h1 + h2 > 0.05;
        }
        // pecks it up off the snow, puffs its chest out, and flies a little loop, singing
        Deco::Cardinal => {
            a.loose = true;
            a.at = (9.6, -1.8);
            a.left = bites(t, 5.0, 0.35, 1.5);
            let peck = (t * 9.0).sin().max(0.0).powi(2) * during(t, 0.1, 0.25, 1.4, 1.55);
            a.rot = 0.42 * peck;
            a.pivot = 2.0;
            a.hr = 0.5 * peck;
            a.hy = 1.6 * peck;
            a.belly = 0.22 * b(1.55, 2.2);
            a.open = if t < 1.5 { peck } else { 0.5 + 0.5 * (t * 15.0).sin() } * during(t, 0.1, 0.2, 3.7, 3.9);
            let up = during(t, 1.95, 2.4, 3.3, 3.95);
            a.air = up > 0.02;
            a.y = -17.0 * up;
            let l = TAU * s(2.1, 3.6);
            a.x = 9.0 * l.sin() * up;
            a.y -= 5.0 * (1.0 - l.cos()) * up;
            a.spin = TAU * s(2.45, 3.15);
        }
        // holds it in both paws, head on one side then the other; then hugs its full
        // tummy and rolls from side to side on its bottom like a wobbly toy
        Deco::Teddy => {
            a.arm = during(t, 0.0, 0.3, 1.45, 1.75);
            a.left = bites(t, 5.0, 0.45, 1.45);
            a.hr = 0.14 * (t * 7.0).sin() * during(t, 0.3, 0.5, 1.4, 1.6);
            let roll = during(t, 1.75, 2.0, 3.3, 4.1);
            a.ext = during(t, 1.7, 1.95, 3.5, 3.9);
            a.rot = 0.45 * ((t - 1.75) * 6.2).sin() * roll;
            a.x = a.rot * 13.0;
            a.hr += -a.rot * 0.35;
            a.belly = 0.14 * during(t, 1.6, 1.85, 3.6, 4.1);
        }
        // thrown up, beak wide, down in one; then flat on its belly, spinning round and
        // round on the snow with its flippers out
        Deco::Penguin => {
            a.loose = true;
            a.at = thrown(t, 0.05, 1.0, (15.0, -16.0), (6.0, -25.0), 22.0);
            a.tilt = t * 7.0;
            a.left = if t < 1.0 { 1.0 } else { 0.0 };
            let up = during(t, 0.1, 0.4, 1.15, 1.45);
            a.hr = -0.95 * up;
            a.open = during(t, 0.3, 0.6, 0.98, 1.04);
            a.cheek = 0.0;
            a.gulp = ((t - 1.05) / 0.6).clamp(0.0, 1.0);
            a.sy = 0.08 * up - 0.12 * b(1.65, 1.85);
            let flat = during(t, 1.8, 2.1, 3.35, 3.65);
            a.rot = 1.5 * flat;
            a.pivot = 6.0;
            a.y = -7.0 * b(1.78, 2.1) - 9.0 * b(3.35, 3.75) + 0.6 * flat;
            a.spin = 3.0 * TAU * s(2.05, 3.4);
            a.up = during(t, 0.2, 0.4, 0.95, 1.1).max(during(t, 1.8, 2.0, 3.6, 3.9));
        }
        // down whole with its head tipped back; then its head goes all the way round,
        // twice, and it winks
        Deco::Owl => {
            a.left = 1.0 - s(0.8, 1.05);
            a.hr = -0.35 * during(t, 0.35, 0.6, 1.1, 1.3);
            a.hy = -1.6 * during(t, 0.35, 0.6, 1.1, 1.3);
            a.at = (0.0, -0.6);
            a.open = during(t, 0.1, 0.35, 0.95, 1.05);
            a.cheek = 0.0;
            a.gulp = ((t - 1.0) / 0.7).clamp(0.0, 1.0);
            a.belly = 0.16 * b(1.5, 1.95);
            a.ext = 2.0 * TAU * s(1.9, 3.3);
            a.up = (b(1.85, 2.15) + b(3.2, 3.6)).min(1.0);
            a.joy = t > 3.3 && t < 4.0;
        }
        // eats it like corn on the cob, side to side; then a cartwheel there and one back
        Deco::Elf => {
            a.arm = during(t, 0.0, 0.3, 1.5, 1.7);
            a.left = bites(t, 6.0, 0.4, 1.5);
            a.at = (0.8 + 1.4 * (t * 10.0).sin(), 0.3);
            a.hr = 0.06 * (t * 20.0).sin() * during(t, 0.4, 0.5, 1.4, 1.5);
            let (c1, c2) = (s(1.95, 2.75), s(2.9, 3.7));
            a.pivot = 17.0;
            a.rot = TAU * (c1 - c2);
            a.x = 24.0 * (c1 - c2);
            a.y = -5.0 * (b(1.95, 2.75) + b(2.9, 3.7));
            a.up = during(t, 1.75, 1.95, 3.8, 4.1);
            a.sy = -0.12 * (b(1.75, 1.95) + b(2.73, 2.92) + b(3.68, 3.9));
        }
        // opens up enormously and the whole thing goes in; chews with vast cheeks, then
        // a burp that shakes it, and it's rather embarrassed
        Deco::Yeti => {
            a.arm = during(t, 0.0, 0.35, 0.8, 1.05);
            a.left = if t < 0.72 { 1.0 } else { 1.0 - s(0.72, 0.86) };
            a.at = (lerp(3.4, 0.0, s(0.45, 0.8)), 0.4);
            a.hr = -0.16 * during(t, 0.2, 0.5, 0.75, 0.9);
            let burp = during(t, 2.0, 2.12, 2.6, 2.75);
            a.open = (during(t, 0.15, 0.5, 0.78, 0.86) * 1.15).max(burp * 0.75);
            a.cheek = during(t, 0.84, 0.95, 1.5, 1.7) * (0.85 + 0.15 * (t * 11.0).sin());
            a.hy = 0.9 * (t * 11.0).sin() * during(t, 0.9, 1.0, 1.4, 1.5);
            a.hr -= 0.12 * burp;
            a.x = 0.9 * (t * 55.0).sin() * burp;
            a.belly = 0.12 * b(1.55, 2.0) - 0.05 * burp;
            a.joy = (t > 0.95 && t < 1.9) || (t > 2.8 && t < 4.0);
            a.ext = during(t, 2.75, 3.0, 3.8, 4.1);
            a.hr += 0.14 * a.ext;
            a.y = -5.0 * (b(3.0, 3.3) + b(3.35, 3.65));
            a.sy = -0.05 * (b(3.28, 3.42) + b(3.63, 3.8));
        }
        // three good bites, crumbs in his beard; then a ho, ho, ho, the belly going with
        // each one, and a wave
        Deco::Santa => {
            a.arm = during(t, 0.0, 0.35, 1.45, 1.7);
            a.left = bites(t, 3.0, 0.5, 1.45);
            a.hr = 0.07 * (t * 8.0).sin() * during(t, 0.4, 0.6, 1.4, 1.6);
            let ho = b(1.95, 2.35) + b(2.4, 2.8) + b(2.85, 3.35);
            a.belly = 0.17 * ho + 0.06 * during(t, 1.6, 1.9, 3.4, 4.0);
            a.y = -3.2 * ho;
            a.rot = -0.09 * during(t, 1.9, 2.0, 3.2, 3.5);
            a.hr -= 0.1 * ho;
            a.open = a.open.max(0.95 * ho);
            a.up = during(t, 2.9, 3.15, 3.8, 4.1);
        }
        // every bite, new sprinkles come up on him; then he dances about in them
        Deco::Gingerbread => {
            a.arm = during(t, 0.0, 0.3, 1.5, 1.7);
            a.left = bites(t, 4.0, 0.45, 1.5);
            let jig = during(t, 1.8, 2.0, 3.6, 4.0);
            let w = ((t - 1.8) * 9.0).sin();
            a.x = 5.0 * ((t - 1.8) * 4.5).sin() * jig;
            a.y = -5.0 * w.abs() * jig;
            a.rot = 0.24 * w * jig;
            a.up = jig;
            a.ext = during(t, 0.5, 1.5, 3.7, 4.2);
        }
        // floats up off the ground with it, tiny polite bites, then turns once in a
        // shower of stars and drifts back down
        Deco::Angel => {
            a.arm = during(t, 0.0, 0.3, 1.5, 1.8);
            a.left = bites(t, 6.0, 0.45, 1.5);
            a.open *= 0.7;
            let up = during(t, 0.15, 1.3, 3.2, 4.15);
            a.y = -15.0 * up + 1.2 * (t * 4.0).sin() * up;
            a.up = up;
            a.spin = TAU * s(1.95, 3.0);
            a.ext = during(t, 1.7, 2.1, 3.3, 4.0);
        }
        // CRACK, crack, crack: its jaw is made for it. Its hat jumps, then it marches on
        // the spot and salutes
        Deco::Nutcracker => {
            a.arm = during(t, 0.0, 0.3, 0.55, 0.75);
            a.left = bites(t, 3.0, 0.45, 1.3);
            let snap = |at: f32| smoothstep(at - 0.3, at - 0.07, t) * (1.0 - smoothstep(at - 0.05, at, t));
            a.open = snap(0.6) + snap(0.95) + snap(1.3);
            a.cheek = 0.0;
            a.sy = -0.05 * (b(0.58, 0.72) + b(0.93, 1.07) + b(1.28, 1.42));
            a.gulp = 0.0;
            a.ext = 7.0 * b(1.65, 2.15);
            a.up = during(t, 2.9, 3.1, 3.8, 4.0);
            a.joy = t > 1.7 && t < 2.3;
        }
        // chews sideways like a real one; then off at a gallop on its rockers
        Deco::RockingHorse => {
            a.left = bites(t, 4.0, 0.45, 1.5);
            a.hy = 1.0 * during(t, 0.0, 0.3, 1.4, 1.7);
            a.hx = 0.6 * (t * 12.0).sin() * during(t, 0.4, 0.5, 1.4, 1.5);
            let go = during(t, 1.7, 2.3, 3.0, 4.15);
            a.ext = 0.34 * ((t - 1.7) * 6.4).sin() * go;
            a.hr = -0.25 * ((t - 1.7) * 6.4).sin() * go;
        }
        // a catch, and he's gone: down into the box with it, which rattles about; then
        // BOING
        Deco::JackInBox => {
            a.loose = true;
            a.at = thrown(t, 0.0, 0.5, (18.0, -40.0), (0.0, -27.0), 16.0);
            a.tilt = t * 6.0;
            a.left = if t < 0.5 { 1.0 } else { 0.0 };
            a.open = during(t, 0.05, 0.25, 0.48, 0.55) + 0.8 * during(t, 1.8, 1.9, 3.3, 3.7);
            a.cheek = 0.0;
            let down = during(t, 0.55, 0.8, 1.7, 1.78);
            let since = (t - 1.75).max(0.0);
            a.ext = -15.0 * down + 15.0 * (-since * 1.5).exp() * (since * 9.0).cos() * s(1.7, 1.8) * (1.0 - s(3.6, 4.2));
            let rattle = during(t, 0.8, 0.9, 1.6, 1.7);
            a.x = 1.1 * (t * 60.0).sin() * rattle;
            a.rot = 0.05 * (t * 38.0).sin() * rattle;
            a.y = -2.0 * (t * 21.0).sin().abs() * rattle - 5.0 * b(1.75, 2.1);
            a.up = down;
            a.joy = t > 1.75 && t < 3.6;
        }
        // the bird pecks it to bits, fluffs up into a ball, and its whole tree shakes
        Deco::Partridge => {
            a.left = bites(t, 6.0, 0.35, 1.5);
            let peck = (t * 11.0).sin().max(0.0) * during(t, 0.2, 0.3, 1.4, 1.5);
            a.hx = 1.0 * peck;
            a.hy = 1.8 * peck;
            a.hr = 0.4 * peck;
            a.at = (1.6 - a.hx, 0.4 - a.hy);
            a.open = peck;
            a.ext = 0.42 * during(t, 1.6, 1.9, 3.2, 3.9) * (1.0 + 0.1 * (t * 26.0).sin());
            a.up = during(t, 2.0, 2.1, 3.0, 3.3);
            a.rot = 0.05 * (t * 17.0).sin() * during(t, 1.7, 2.0, 3.0, 3.8);
        }
        // turn and turn about at the same thing until their beaks meet
        Deco::Doves => {
            a.loose = true;
            a.at = (0.0, -9.6);
            a.left = bites(t, 6.0, 0.3, 1.5);
            let on = during(t, 0.1, 0.3, 1.4, 1.5);
            a.hx = (t * 7.5).sin().max(0.0) * on;
            a.hy = (-(t * 7.5).sin()).max(0.0) * on;
            a.ext = during(t, 1.6, 1.95, 3.4, 3.9);
            a.joy = t > 1.7 && t < 3.8;
            let up = during(t, 2.2, 2.6, 3.0, 3.6);
            a.y = -10.0 * up;
            a.air = up > 0.03;
            a.rot = 0.1 * (t * 6.0).sin() * up;
            a.pivot = 8.0;
        }
        // gobbles, shaking its neck, and you can see it going all the way down; then
        // three honks with its wings out
        Deco::Goose => {
            let e = during(t, 0.0, 0.25, 1.05, 1.25);
            a.left = bites(t, 4.0, 0.3, 1.05);
            a.hx = 1.5 * e;
            a.hy = 3.0 * e + 1.3 * (t * 24.0).sin() * during(t, 0.25, 0.35, 0.95, 1.05) - 1.6 * during(t, 1.1, 1.3, 1.6, 1.8);
            a.cheek = 0.0;
            a.gulp = ((t - 1.1) / 0.7).clamp(0.0, 1.0);
            let honk = b(2.0, 2.35) + b(2.45, 2.8) + b(2.9, 3.35);
            a.open = (a.open * during(t, 0.0, 0.1, 1.0, 1.05)).max(honk);
            a.hy -= 2.4 * honk;
            a.hx += 1.0 * honk;
            a.hr = -0.3 * honk;
            a.up = during(t, 1.85, 2.0, 3.3, 3.7);
            a.rot = 0.09 * (t * 9.0).sin() * during(t, 1.9, 2.1, 3.3, 3.8);
            a.joy = false;
        }
        // bows its head to take it; it slips down that long neck; then a slow turn on
        // the water with its wings arched
        Deco::Swan => {
            let e = during(t, 0.0, 0.4, 1.0, 1.35);
            a.left = bites(t, 4.0, 0.4, 1.1);
            a.hx = 1.8 * e;
            a.hy = 5.0 * e + 0.5 * (t * 13.0).sin() * e;
            a.hr = 0.35 * e;
            a.cheek = 0.0;
            a.gulp = ((t - 1.1) / 0.8).clamp(0.0, 1.0);
            a.spin = TAU * s(1.95, 3.5);
            a.up = during(t, 1.7, 2.2, 3.4, 4.0);
            a.y = 0.7 * (t * 4.0).sin() * a.up;
        }
        // lowers his pipe to eat; and then what comes out of it! He skips to it, too
        Deco::Piper => {
            a.ext = during(t, 0.0, 0.25, 1.65, 1.9);
            a.arm = during(t, 0.05, 0.35, 1.4, 1.65);
            a.left = bites(t, 4.0, 0.45, 1.5);
            a.at = (1.0, 0.2);
            let skip = during(t, 1.95, 2.1, 3.7, 4.1);
            let w = (t - 1.95) * 7.0;
            a.y = -5.0 * w.sin().abs() * skip;
            a.rot = 0.13 * w.sin() * skip;
            a.cheek = a.cheek.max(0.9 * skip * w.sin().abs());
            a.up = skip;
            a.open = a.open * (1.0 - s(1.5, 1.7));
        }
        // eats it off the ends of his drumsticks; then a drum solo, ending with a crash
        Deco::Drummer => {
            a.arm = during(t, 0.0, 0.25, 1.5, 1.7);
            a.left = bites(t, 5.0, 0.4, 1.5);
            a.at = (0.0, 0.8);
            a.hy = 0.7 * (t * 9.0).sin().abs() * during(t, 1.8, 2.0, 3.2, 3.3);
            a.hr = 0.16 * (t * 9.0).sin() * during(t, 1.8, 2.0, 3.2, 3.3);
            a.up = during(t, 3.05, 3.2, 3.32, 3.38);
            a.ext = 5.0 * b(3.36, 3.8);
            a.y = -4.0 * b(3.1, 3.38);
            a.sy = -0.1 * b(3.36, 3.6);
        }
        // spots it, wriggles, and pounces: up and down nose first, the way foxes hunt
        // under snow. Licks its lips, and jumps right round
        Deco::Fox => {
            a.loose = true;
            a.at = (22.0, -2.6);
            a.left = bites(t, 4.0, 0.95, 1.5);
            let creep = during(t, 0.0, 0.2, 0.38, 0.5);
            let j = ((t - 0.42) / 0.42).clamp(0.0, 1.0);
            let back = 1.0 - s(1.6, 2.0);
            a.x = (-3.0 * creep + 8.5 * smoothstep(0.42, 0.84, t)) * back;
            a.y = -17.0 * (j * PI).sin() - 3.0 * b(1.6, 2.0);
            a.pivot = 8.0;
            let dig = during(t, 0.7, 0.86, 1.48, 1.66);
            a.rot = -0.55 * bump(t, 0.42, 0.68) + 0.42 * dig + 0.05 * (t * 40.0).sin() * creep;
            a.sy = -0.16 * creep;
            a.hr = 0.45 * dig + 0.14 * (t * 22.0).sin() * during(t, 0.95, 1.0, 1.4, 1.5);
            a.hy = 2.2 * dig;
            a.open = (t * 14.0).sin().abs() * dig;
            a.ext = during(t, 0.0, 0.2, 3.7, 4.2);
            let h = b(2.6, 3.25);
            a.y -= 12.0 * h;
            a.spin = TAU * s(2.65, 3.2);
            a.air = (j > 0.0 && j < 1.0) || h > 0.03;
            a.sy -= 0.12 * (b(2.45, 2.62) + b(3.23, 3.45));
        }
        // looks one way, looks the other, and it's gone in three snatches. Then his
        // heart does what it does
        Deco::Grinch => {
            a.arm = during(t, 0.0, 0.2, 1.5, 1.7);
            a.left = bites(t, 3.0, 1.05, 1.5);
            a.at = (lerp(-1.0, 0.4, s(0.8, 1.0)), lerp(4.6, 0.4, s(0.8, 1.0)));
            a.open = (t * 21.0).sin().abs() * during(t, 0.9, 1.0, 1.45, 1.52);
            a.hr = 0.1 * (t * 7.0).sin() * (1.0 - s(0.7, 1.2)) + 0.12 * (t * 21.0).sin() * during(t, 1.0, 1.05, 1.4, 1.5);
            a.x = 1.6 * (t * 7.0).sin() * during(t, 0.0, 0.1, 0.7, 1.2);
            let d = during(t, 2.0, 2.3, 3.5, 4.0);
            a.rot = 0.13 * ((t - 2.0) * 6.5).sin() * d;
            a.y = -3.5 * ((t - 2.0) * 6.5).sin().abs() * d;
            a.joy = t > 2.0 && t < 3.6;
        }
        _ => {}
    }
    a
}

fn base(m: &Meal) -> Act {
    let t = m.t;
    let mut a = Act { on: true, t, meal: Some((m.food, m.seed, m.taken)), prey: m.prey, bleeds: m.bleeds(), ..Act::default() };
    a.left = bites(t, 4.0, 0.45, 1.5);
    let e = during(t, 0.05, 0.3, 1.4, 1.55);
    a.open = e * (0.35 + 0.65 * (t * 13.0).sin().abs());
    a.cheek = during(t, 0.6, 0.85, 1.5, 1.75);
    a.gulp = ((t - GULP + 0.1) / 0.4).clamp(0.0, 1.0);
    a.joy = t > 1.6 && t < 3.7;
    if drink(m.food) {
        // tipped up and drunk in one go
        a.left = if t < 1.5 { 1.0 } else { 0.0 };
        a.tilt = -0.5 * during(t, 0.3, 0.6, 1.35, 1.5);
        a.open = 0.5 * e;
    }
    a
}

/// Set a thing's pose for what it's eating (`mouth`: open in hope, while food's held up
/// to it).
pub fn perform(kind: Deco, meal: Option<&Meal>, hope: f32, p: &mut Pose) {
    let Some(m) = meal else {
        if hope > 0.01 {
            p.act = Act { on: true, open: hope * 0.85, at: (0.0, 0.0), hr: if matches!(kind, Deco::Nutcracker | Deco::Doves | Deco::Partridge | Deco::Gingerbread | Deco::Teddy) { 0.0 } else { -0.1 * hope }, ..Act::default() };
        }
        return;
    };
    let t = m.t;
    let a = act(kind, m);
    // its idle fidgets and reactions wait
    p.poked = 99.0;
    p.moving = 0.0;
    p.look *= 0.2;
    p.wave = 0.0;
    p.blink &= t > GULP;
    p.air |= a.air;
    match kind {
        Deco::Cardinal if a.air => {
            p.flying = true;
            p.phase = t * 4.5;
        }
        Deco::Santa => p.wave = a.up,
        Deco::Elf => p.wave = a.up * 0.9,
        Deco::Nutcracker => {
            p.moving = during(t, 2.2, 2.4, 3.6, 3.9);
            p.phase = t * 1.9;
        }
        Deco::Grinch => {
            p.look = (t * 7.0).sin() * (1.0 - smoothstep(0.7, 0.9, t));
            if t > 1.75 {
                p.poked = (t - 1.75) * 1.4;
            }
        }
        Deco::Fox => p.poked = 99.0,
        _ => {}
    }
    p.act = a;
}

/// How an animal eats: what its pose does, and how the whole of it moves.
pub fn perform_pet(b: Breed, m: &Meal, p: &mut critter::Pose) {
    let t = m.t;
    let bp = |a: f32, c: f32| bump(t, a, c);
    let s = |a: f32, c: f32| smoothstep(a, c, t);
    let mut a = base(m);
    p.amp = 0.0;
    p.run = 0.0;
    p.graze = 0.0;
    p.bow = 0.0;
    p.sit *= 1.0 - s(0.0, 0.3);
    p.look = 0.0;
    p.blink &= t > GULP;
    match b {
        // chews from side to side with its ears going; then up it goes, galloping on
        // air, trailing stars
        Breed::Reindeer => {
            a.left = bites(t, 5.0, 0.45, 1.5);
            a.at = (0.8 * (t * 11.0).sin(), 0.0);
            p.look = 0.08 * (t * 11.0).sin() * during(t, 0.4, 0.5, 1.4, 1.5);
            p.ear = 0.45 * (t * 16.0).sin() * during(t, 0.4, 0.6, 1.5, 1.8);
            p.crouch = 0.8 * bp(1.65, 2.0);
            let up = during(t, 1.9, 2.5, 3.2, 3.95);
            a.y = -21.0 * up + 1.6 * (t * 5.0).sin() * up;
            a.pivot = 24.0;
            a.rot = -0.24 * bp(1.9, 2.7) + 0.16 * bp(3.2, 4.0);
            p.air = up > 0.03;
            p.amp = up;
            p.run = up;
            p.phase = t * 1.7;
            p.tail = 0.5 * (t * 18.0).sin() * up;
            a.ext = up;
        }
        // each chew its nose glows brighter; then it's a lighthouse, and he prances
        Breed::Rudolph => {
            a.left = bites(t, 4.0, 0.45, 1.5);
            p.look = 0.06 * (t * 12.0).sin() * during(t, 0.4, 0.5, 1.4, 1.5) - 0.3 * during(t, 1.8, 2.0, 3.3, 3.8);
            let beat = bp(1.95, 2.35) + bp(2.45, 2.85) + bp(2.95, 3.4);
            a.y = -8.0 * beat;
            a.pivot = 20.0;
            a.rot = -0.13 * beat;
            p.leap = 0.55 * beat;
            p.tail = 0.4 * (t * 20.0).sin() * during(t, 1.8, 1.9, 3.3, 3.6);
            a.ext = 0.45 * during(t, 0.4, 1.5, 1.6, 1.8) + during(t, 1.75, 1.95, 3.4, 4.0) * (0.55 + 0.45 * beat);
        }
        // in no hurry at all. Fairy lights come on in his antlers, and he sways to them,
        // hoof to hoof
        Breed::Moose => {
            a.left = bites(t, 3.0, 0.55, 1.5);
            a.open = 0.9 * during(t, 0.05, 0.3, 1.4, 1.55) * (t * 7.0).sin().abs();
            a.at = (0.9 * (t * 7.0).cos(), 0.7 * (t * 7.0).sin());
            p.look = 0.1 * (t * 7.0).sin() * during(t, 0.3, 0.5, 1.4, 1.6);
            a.joy = t > 0.5 && t < 3.8;
            let sway = during(t, 1.9, 2.2, 3.4, 4.0);
            let w = (t - 1.9) * 5.2;
            a.rot = 0.055 * w.sin() * sway;
            a.x = 2.6 * w.sin() * sway;
            p.look += -0.16 * (w * 2.0).cos() * sway;
            p.crouch = 0.4 * (w * 2.0).sin().max(0.0) * sway;
            a.ext = during(t, 1.7, 2.1, 3.5, 4.1);
        }
        // sits, begs, and snaps it out of the air without so much as chewing; then round
        // and round after his own tail, and down in a bow for more
        Breed::BlackDog => {
            a.loose = true;
            a.at = thrown(t, 0.25, 0.85, (27.0, -20.0), (19.0, -27.0), 16.0);
            a.tilt = t * 8.0;
            a.left = if t < 0.85 { 1.0 } else { 0.0 };
            p.sit = during(t, 0.0, 0.2, 0.5, 0.65);
            p.look = -0.35 * during(t, 0.05, 0.2, 0.9, 1.1);
            a.y = -7.0 * bp(0.6, 1.1);
            p.leap = 0.8 * bp(0.6, 1.1);
            a.open = during(t, 0.3, 0.7, 0.82, 0.88).max(0.5 * during(t, 1.9, 2.0, 3.6, 4.0));
            a.cheek = during(t, 0.86, 0.92, 1.4, 1.6);
            let chase = during(t, 1.75, 1.9, 3.1, 3.3);
            a.spin = 3.0 * TAU * s(1.75, 3.25);
            a.y -= 3.0 * (t * 17.0).sin().abs() * chase;
            p.look += 0.4 * chase;
            p.amp = 0.8 * chase;
            p.run = 0.6 * chase;
            p.phase = t * 3.4;
            p.bow = during(t, 3.25, 3.45, 3.85, 4.15);
            p.tail = 0.65 * (t * 27.0).sin();
            a.ext = during(t, 1.9, 2.0, 3.8, 4.1);
        }
        // it falls into the cone and rolls about in there, the pup after it; then the
        // cone gets licked clean, and shaken out
        Breed::ConePup => {
            let run = during(t, 0.0, 0.2, 1.2, 1.4);
            a.at = (2.4 + 1.0 * (t * 9.0).cos() * run, -2.6 + 6.0 * (t * 9.0).sin() * run);
            a.tilt = t * 9.0;
            a.left = bites(t, 4.0, 0.6, 1.5);
            p.look = 0.24 * (t * 9.0 - 0.5).sin() * run;
            a.ext = during(t, 1.8, 1.95, 2.65, 2.8);
            p.look += 0.2 * (t * 7.0).sin() * a.ext;
            let shake = during(t, 2.85, 2.95, 3.5, 3.8);
            p.look += 0.32 * (t * 38.0).sin() * shake;
            p.ear = 0.8 * (t * 38.0).cos() * shake;
            a.x = 0.9 * (t * 38.0).sin() * shake;
            a.y = -6.0 * bp(3.75, 4.1);
            p.tail = 0.55 * (t * 24.0).sin();
        }
    }
    p.act = a;
}

/// How a snowman eats: chews with a mouth of coal, you can see it go down through the
/// middle of him, and then his arms and his hat both go up.
pub fn perform_man(m: &Meal, p: &mut crate::snowman::Pose, r: f32) {
    let t = m.t;
    let mut a = base(m);
    a.left = bites(t, 4.0, 0.45, 1.5);
    a.gulp = ((t - 1.45) / 0.75).clamp(0.0, 1.0);
    p.oh = p.oh.max(a.open);
    p.head_tilt += 0.09 * (t * 9.0).sin() * during(t, 0.35, 0.5, 1.4, 1.5);
    let cheer = during(t, 2.0, 2.2, 3.5, 4.0);
    p.wave = p.wave.max(cheer);
    a.up = cheer;
    let flip = bump(t, 2.1, 3.0);
    p.hat_lift += r * 1.9 * flip;
    p.hat_tilt += TAU * smoothstep(2.15, 2.95, t);
    p.lean += 0.07 * (t * 13.0).sin() * during(t, 2.1, 2.2, 2.9, 3.9);
    p.act = a;
}

// ---- mouths -----------------------------------------------------------------------------

/// Where its mouth is this frame, in its sketch units, and how big it opens.
pub fn mouth_xf(kind: Deco, p: &Pose) -> Option<(Xf, f32)> {
    let (x, y, r) = match kind {
        Deco::Bunny => (4.4, 2.8, 1.0),
        Deco::Teddy => (0.0, 3.7, 1.5),
        Deco::Penguin => (6.6, 0.6, 1.4),
        Deco::Owl => (0.0, 2.2, 1.2),
        Deco::Elf => (3.0, 2.8, 1.2),
        Deco::Yeti => (4.0, 3.4, 3.1),
        Deco::Santa => (2.4, 4.4, 1.6),
        Deco::Gingerbread => (0.0, 2.0, 1.6),
        Deco::Angel => (0.0, 1.9, 0.8),
        Deco::Nutcracker => (0.0, 3.2, 1.8),
        Deco::Piper => (1.2, 2.6, 1.0),
        Deco::Drummer => (0.0, 2.1, 1.1),
        Deco::Grinch => (2.6, 2.0, 1.6),
        Deco::Goose => (4.4, 0.9, 1.0),
        Deco::Swan => (4.6, 1.5, 1.0),
        Deco::JackInBox => (0.0, 2.1, 1.5),
        Deco::RockingHorse => (3.2, 1.3, 0.9),
        Deco::Fox => (4.4, 2.2, 1.0),
        Deco::Cardinal => {
            let (hx, hy, hr) = decor::cardinal_head(p);
            return Some((at(hx, hy).then(&rot(hr)).then(&at(4.4, 0.5)), 1.0));
        }
        Deco::Partridge => return Some((decor::grown(kind, p).then(&at(1.4 + 4.5 + p.act.hx, -44.0 + p.act.hy)).then(&rot(p.act.hr)).then(&at(4.2, 0.6)), 1.0)),
        Deco::Doves => return Some((at(0.0, -10.4), 1.0)),
        _ => return None,
    };
    Some((decor::head_xf(kind, p)?.then(&at(x, y)), r))
}

/// The same for an animal.
pub fn pet_mouth(b: Breed, p: &critter::Pose) -> (Xf, f32) {
    let (x, y) = match b {
        Breed::Moose => (9.0, 5.2),
        _ if b.is_dog() => (6.6, 3.8),
        _ => (6.8, 3.9),
    };
    (critter::head_xf(b, p).then(&at(x, y)), 1.4)
}

// ---- drawing ------------------------------------------------------------------------------

/// Shut, smiling eyes: a little arch.
pub fn happy_eye(ink: &mut Ink, x: f32, y: f32, r: f32, col: Rgba) {
    ink.path(&[(x - r, y + r * 0.45), (x - r * 0.55, y - r * 0.35), (x, y - r * 0.6), (x + r * 0.55, y - r * 0.35), (x + r, y + r * 0.45)], r * 0.6, col);
}

/// An arm from a shoulder to a hand, bent at the elbow if the hand's close.
pub fn bent(ink: &mut Ink, from: (f32, f32), to: (f32, f32), len: f32, side: f32, w: f32, col: Rgba) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let d = (dx * dx + dy * dy).sqrt().max(0.01);
    let h = ((len * 0.5).powi(2) - (d * 0.5).powi(2)).max(0.0).sqrt();
    let e = ((from.0 + to.0) * 0.5 - dy / d * h * side, (from.1 + to.1) * 0.5 + dx / d * h * side);
    ink.path(&[from, e, to], w, col);
}

/// The colour of its crumbs.
fn crumb_col(food: Deco, seed: u32, pal: &[Rgba]) -> Rgba {
    match food {
        Deco::Berry => hex(if seed % 2 == 0 { 0xd0242c } else { 0xf6f3e8 }),
        Deco::Carrot => hex(0xee7d2a),
        Deco::Pear => hex(0xe9e2a0),
        Deco::Marshmallow | Deco::Milk => hex(0xfffdf8),
        Deco::Gumdrop => hex(GUMDROPS[seed as usize % 6]),
        Deco::Sweet => pc(pal, seed),
        Deco::CandyCane | Deco::Peppermint | Deco::Lollipop | Deco::WrappedCandy => hex(0xf4707a),
        Deco::Gumdrops => hex(0xf08a24),
        Deco::Cocoa | Deco::YuleLog => hex(0x7a4a2e),
        _ => hex(0xc98a4b),
    }
}

pub const GUMDROPS: [u32; 6] = [0xd8232f, 0x2f9a55, 0xf08a24, 0xf2c838, 0x8a4fc8, 0xe8559a];

/// The food, `want` across, its middle at the origin.
fn snack(ink: &mut Ink, gpu: &Gpu, a: &Act, want: f32, pal: &[Rgba]) {
    if a.prey.is_some() {
        return victim(ink, gpu, a, want, pal);
    }
    let Some((food, seed, taken)) = a.meal.filter(|_| a.left > 0.02) else { return };
    let (hw, h) = food.size();
    let small = match food {
        Deco::Berry | Deco::Sweet => 0.5,
        Deco::Marshmallow | Deco::Gumdrop => 0.62,
        Deco::Cookie | Deco::Milk => 0.85,
        _ => 1.0,
    };
    // it comes up to the mouth, and each bite leaves less of it
    let k = want * small / (hw * 2.0).max(h) * (0.35 + 0.65 * a.left);
    ink.save();
    ink.rotate(a.tilt);
    ink.scale(k, k);
    ink.translate(0.0, h * 0.5);
    let p = Pose { taken, ..Pose::still(seed) };
    decor::paint(ink, food, &p, pal);
    ink.restore();
}

/// How much bigger than a bit of food someone looks in its mouth.
fn mouthful(a: &Act) -> f32 {
    a.prey.map_or(1.0, |p| (1.7 * p.bulk).clamp(1.35, 2.7))
}

/// Someone being eaten, kicking, their middle at the origin.
fn victim(ink: &mut Ink, gpu: &Gpu, a: &Act, want: f32, pal: &[Rgba]) {
    let (Some((food, seed, taken)), Some(p)) = (a.meal.filter(|_| a.left > 0.02), a.prey) else { return };
    let want = want * mouthful(a) * (0.35 + 0.65 * a.left);
    let t = 40.0 + a.t;
    let (root, col, line, fade) = (ink.xf, ink.ink, ink.line, ink.fade);
    ink.save();
    ink.rotate(a.tilt + 0.22 * (a.t * 23.0).sin());
    match p.who {
        Flesh::Thing => {
            let ((fx, fy), hw, h) = crate::gym::just_them(food).unwrap_or(((0.0, 0.0), food.size().0, food.size().1));
            let k = want / (hw * 2.0).max(h);
            ink.scale(k, k);
            ink.translate(-fx, h * 0.5 - fy);
            let act = Act { part: 1, ..Act::default() };
            decor::paint(ink, food, &Pose { t, taken, moving: 1.0, phase: a.t * 3.0, act, ..Pose::still(seed) }, pal);
            ink.restore();
        }
        // (these draw themselves in several goes)
        Flesh::Pet(b) => {
            let k = want / b.height().max(b.half_len() * 2.0);
            ink.scale(k, k);
            ink.translate(0.0, b.height() * 0.45);
            let xf = ink.xf;
            ink.xf = root;
            ink.flush(gpu);
            ink.begin(xf, col, line, fade);
            critter::draw(ink, gpu, b, &critter::Pose { t, seed, amp: 1.0, run: 0.5, phase: a.t * 3.0, ..Default::default() }, false);
            ink.begin(root, col, line, fade);
        }
        Flesh::Man(r, parts) => {
            let h = snowman::height(r, &parts);
            let k = want / h.max(r[0] * 2.0);
            ink.scale(k, k);
            ink.translate(0.0, h * 0.5);
            let xf = ink.xf;
            ink.xf = root;
            ink.flush(gpu);
            ink.begin(xf, hex(snowman::INK), line, fade);
            snowman::draw(ink, gpu, r, &parts, &snowman::Pose { t, born: 1.0, twinkle: 1.0, wave: 1.0, oh: 1.0, ..Default::default() }, pal);
            ink.begin(root, col, line, fade);
        }
    }
}

const BLOOD: u32 = 0xd3141f;
const BLOOD_DARK: u32 = 0x9e0c18;

/// Blood, the cartoon kind: a splat and a spray with every bite, more and more of it round
/// the `mouth`, dribbling down, and a puddle where it's standing. All of
/// it's licked up by the end. The bites are at the origin (that's not the mouth, for what's
/// caught in the air or pounced on). `k`: how big; `floor`: where it's standing.
fn gore(ink: &mut Ink, a: &Act, k: f32, mouth: Option<&Xf>, floor: &Xf) {
    if !a.bleeds {
        return;
    }
    let (t, bitten, blood, dark) = (a.t, ink.xf, hex(BLOOD), hex(BLOOD_DARK));
    // (those have to get hold of it first)
    let first = if a.loose { 0.86 } else { 0.48 };
    let every = (1.56 - first) / 4.0;
    let clean = 1.0 - smoothstep(3.0, 3.7, t);
    // the puddle, spreading, with a few splashes round it
    let pool = smoothstep(first + 0.27, 1.9, t) * (1.0 - smoothstep(3.3, 4.1, t));
    if pool > 0.02 {
        ink.xf = *floor;
        ink.details(true);
        for (i, &(x, w)) in [(5.0f32, 8.0f32), (-3.0, 5.0), (13.0, 3.6)].iter().enumerate() {
            let w = w * k * pool;
            ink.ell(x * k, -0.3 - 0.1 * i as f32, w, w * 0.2, dark);
            ink.ell(x * k, -0.6 - 0.1 * i as f32, w * 0.92, w * 0.16, blood);
        }
        ink.ell(3.6 * k, -0.9, 2.2 * k * pool, 0.4 * k * pool, hex(0xf4606a));
        ink.details(false);
    }
    ink.xf = mouth.copied().unwrap_or(bitten);
    let bites = ((t - first + 0.03) / every).clamp(0.0, 4.0);
    // smeared round its mouth, a bit more each bite
    if mouth.is_some() && bites > 0.0 && clean > 0.02 {
        ink.details(true);
        for i in 0..8u32 {
            let on = ((bites - i as f32 * 0.5) * 3.0).clamp(0.0, 1.0) * clean;
            if on > 0.02 {
                let g = i as f32 * 2.4 + 0.4;
                let d = (1.1 + 1.3 * hash(i, 61)) * k;
                ink.circle(g.cos() * d * 1.25, g.sin().abs() * d * 0.9 + 0.2 * k, (0.5 + 0.5 * hash(i, 62)) * k * on, blood);
            }
        }
        // dribbling down
        for i in 0..3u32 {
            let len = ((t - first - 0.27 - i as f32 * 0.25) * 2.6).clamp(0.0, 2.2 + 2.6 * hash(i, 63)) * k * clean;
            if len > 0.1 {
                let x = (i as f32 - 1.0) * 1.25 * k;
                ink.line(x, 0.7 * k, x, 0.7 * k + len, 0.62 * k, blood);
                ink.circle(x, 0.9 * k + len, 0.55 * k, blood);
            }
        }
        ink.details(false);
    }
    ink.xf = bitten;
    for b in 0..4u32 {
        let u = t - first - b as f32 * every;
        if u < 0.0 {
            break;
        }
        // a splat
        if u < 0.2 {
            let s = (u / 0.07).min(1.0) * (1.0 - smoothstep(0.1, 0.2, u)) * 3.4 * k;
            let v: Vec<(f32, f32)> = (0..18).map(|j| {
                let g = j as f32 * TAU / 18.0 + b as f32;
                let d = s * if j % 2 == 0 { 1.0 + 0.7 * hash(j, 64 + b) } else { 0.62 };
                (g.cos() * d, g.sin() * d)
            }).collect();
            if s > 0.3 {
                ink.poly(&v, blood);
            }
        }
        // and drops flying off it
        for i in 0..9u32 {
            let (h1, h2, h3) = (hash(i, 65 + b), hash(i, 71 + b), hash(i, 77 + b));
            let life = 0.55 + 0.3 * h3;
            let v = u / life;
            if v < 1.0 {
                let g = -PI * (0.02 + 0.96 * h1);
                let speed = (17.0 + 19.0 * h2) * k;
                let (vx, vy) = (g.cos() * speed, g.sin() * speed + 62.0 * k * u);
                let (x, y) = (g.cos() * speed * u, g.sin() * speed * u + 31.0 * k * u * u);
                let s = (0.55 + 0.75 * h3) * k * (1.0 - v * v * v);
                let n = vx.hypot(vy).max(0.1);
                // a tail behind it, the way it came
                ink.line(x, y, x - vx / n * s * 2.0, y - vy / n * s * 2.0, s * 0.9, blood);
                ink.circle(x, y, s, blood);
            }
        }
    }
}

/// Crumbs flying from the origin with every bite.
fn crumbs(ink: &mut Ink, a: &Act, k: f32, col: Rgba) {
    if a.bleeds || a.t > 2.1 || a.meal.is_some_and(|m| drink(m.0)) {
        return;
    }
    ink.details(true);
    for i in 0..9u32 {
        let u = (a.t - 0.5 - i as f32 * 0.11) / 0.5;
        if (0.0..1.0).contains(&u) {
            let (h1, h2) = (hash(i, 51), hash(i, 52));
            let x = (h1 - 0.35) * 11.0 * u * k;
            let y = (-7.0 * (0.4 + h2) * u + 15.0 * u * u) * k;
            ink.circle(x, y, (0.35 + 0.4 * h2) * k, alpha(col, 1.0 - u * u * u));
        }
    }
    ink.details(false);
}

/// An open mouth over the one that's drawn, with a tongue in it.
fn mouth(ink: &mut Ink, r: f32, open: f32) {
    if open < 0.08 {
        return;
    }
    ink.details(true);
    ink.ell(0.0, 0.0, r * (0.8 + 0.25 * open), r * (0.25 + 0.85 * open), hex(0x4a1a18));
    if open > 0.3 {
        ink.ell(0.0, r * 0.45 * open, r * 0.6, r * 0.4 * open, hex(0xe8707a));
    }
    ink.details(false);
}

fn star(ink: &mut Ink, x: f32, y: f32, r: f32, col: Rgba) {
    ink.glow(x, y, r * 2.6, col, 0.9);
    ink.details(true);
    let c = mix(col, hex(0xffffff), 0.6);
    ink.line(x - r, y, x + r, y, r * 0.32, c);
    ink.line(x, y - r, x, y + r, r * 0.32, c);
    ink.details(false);
}

/// A ball of snow, not once it has shrunk to a dot (its outline would still show).
fn puff(ink: &mut Ink, x: f32, y: f32, r: f32, col: Rgba) {
    if r * ink.xf.unit() > 0.6 {
        ink.circle(x, y, r, col);
    }
}

fn little_heart(ink: &mut Ink, x: f32, y: f32, r: f32, a: f32) {
    let c = alpha(hex(0xe2405c), a);
    ink.details(true);
    ink.circle(x - r * 0.5, y, r * 0.62, c);
    ink.circle(x + r * 0.5, y, r * 0.62, c);
    ink.poly(&[(x - r * 1.06, y + r * 0.26), (x + r * 1.06, y + r * 0.26), (x, y + r * 1.4)], c);
    ink.details(false);
}

fn tune(ink: &mut Ink, x: f32, y: f32, s: f32, col: Rgba) {
    ink.ell_rot(x, y, 1.25 * s, 0.9 * s, -0.4, col);
    ink.line(x + 1.0 * s, y - 0.2 * s, x + 1.0 * s, y - 4.2 * s, 0.5 * s, col);
    ink.line(x + 1.0 * s, y - 4.2 * s, x + 2.5 * s, y - 3.0 * s, 0.5 * s, col);
}

const RAINBOW: [u32; 6] = [0xe8404a, 0xf08a24, 0xf2c838, 0x3fae62, 0x3a86d8, 0xa05fd0];

/// Everything that goes over a thing that's eating. `ink` is in its sketch units, and
/// moved with it.
pub fn garnish(ink: &mut Ink, gpu: &Gpu, kind: Deco, p: &Pose, pal: &[Rgba]) {
    let a = &p.act;
    let Some((m, r)) = mouth_xf(kind, p) else { return };
    let t = a.t;
    let base = ink.xf;
    let still = base.then(&inverse(&a.root()));
    let col = if a.bleeds { hex(BLOOD) } else { a.meal.map_or(hex(0xffffff), |(f, s, _)| crumb_col(f, s, pal)) };
    // birds open their beaks, and the nutcracker his jaw, in their own drawings
    let beak = matches!(kind, Deco::Cardinal | Deco::Penguin | Deco::Owl | Deco::Goose | Deco::Swan | Deco::Partridge | Deco::Doves | Deco::Nutcracker);
    ink.xf = base.then(&m);
    if !beak {
        mouth(ink, r, a.open);
    }
    if a.meal.is_none() {
        ink.xf = base;
        return;
    }
    // full cheeks, in its own colour
    if a.cheek > 0.05 {
        let cheeks: &[(f32, f32, f32, u32)] = match kind {
            Deco::Bunny => &[(-1.4, -0.4, 1.9, 0)],
            Deco::Teddy => &[(-3.4, -0.6, 2.3, 0), (3.4, -0.6, 2.3, 0)],
            Deco::Elf => &[(-1.0, -0.4, 1.8, decor::SKIN)],
            Deco::Yeti => &[(-4.2, -0.4, 3.2, 0x9fb3c9), (3.4, -0.4, 3.0, 0x9fb3c9)],
            Deco::Santa => &[(-3.6, -2.6, 1.9, decor::SKIN), (3.2, -2.6, 1.9, decor::SKIN)],
            Deco::Gingerbread => &[(-3.0, -0.4, 1.7, 0xb8743c), (3.0, -0.4, 1.7, 0xb8743c)],
            Deco::Angel => &[(-1.8, -0.5, 1.1, decor::SKIN), (1.8, -0.5, 1.1, decor::SKIN)],
            Deco::Piper => &[(-3.2, -0.6, 1.7, decor::SKIN), (1.0, -0.6, 1.7, decor::SKIN)],
            Deco::Drummer => &[(-2.2, -0.5, 1.4, decor::SKIN), (2.2, -0.5, 1.4, decor::SKIN)],
            Deco::Fox => &[(-2.4, -0.8, 1.5, 0xfbf6ee)],
            Deco::RockingHorse => &[(-1.4, -0.2, 1.5, 0xf2e6d8)],
            Deco::Grinch => &[(-3.4, -0.4, 1.7, 0x86b33c), (2.2, -1.2, 1.7, 0x86b33c)],
            _ => &[],
        };
        ink.details(true);
        for &(x, y, pr, c) in cheeks {
            let c = match kind {
                Deco::Bunny => hex(crate::trinkets::pick(p, &crate::trinkets::BUNNY_FUR)),
                Deco::Teddy => mix(hex(crate::trinkets::pick(p, &crate::trinkets::TEDDY_FUR)), hex(0xfff1dc), 0.25),
                _ => hex(c),
            };
            let pr = pr * a.cheek * (1.0 + 0.12 * (t * 13.0).sin());
            ink.circle(x, y, pr, shade(c, 0.93));
            ink.circle(x - pr * 0.1, y - pr * 0.1, pr * 0.86, c);
            ink.circle(x, y + pr * 0.1, pr * 0.5, alpha(hex(0xf08a8a), 0.45));
        }
        ink.details(false);
    }
    // the food: at its mouth, or lying (or flying) where it is
    let head = decor::head_r(kind).max(3.4);
    let want = match kind {
        Deco::Yeti => 11.0,
        Deco::Owl | Deco::JackInBox => 6.0,
        Deco::Fox | Deco::Cardinal | Deco::Doves => 6.6,
        _ => (head * 1.55).min(9.5),
    };
    ink.xf = if a.loose { still } else { base.then(&m) };
    ink.translate(a.at.0, a.at.1);
    if !a.loose {
        // held out from the mouth a little, so there's a face to see
        let out = if matches!(kind, Deco::Owl | Deco::Teddy | Deco::Gingerbread | Deco::Angel | Deco::Nutcracker | Deco::Drummer | Deco::JackInBox) { (0.0, want * 0.34 * a.left) } else { (want * 0.38 * a.left, want * 0.12) };
        let k = mouthful(a);
        ink.translate(out.0 * k, out.1 * k);
    }
    snack(ink, gpu, a, want, pal);
    ink.xf = if a.loose { still.then(&at(a.at.0, a.at.1)) } else { base.then(&m) };
    let gulped_whole = matches!(kind, Deco::Penguin | Deco::Owl | Deco::JackInBox);
    if !gulped_whole {
        crumbs(ink, a, head / 5.0, col);
    }
    // (nobody's to see it while he's down in his box)
    let face = base.then(&m);
    gore(ink, a, head / 4.2, Some(&face).filter(|_| kind != Deco::JackInBox || t > 1.65), &still);
    ink.xf = base;
    let part = |a0: f32, a1: f32| ((t - a0) / (a1 - a0)).clamp(0.0, 1.0);
    match kind {
        // two paws round it
        Deco::Bunny | Deco::Teddy if a.arm > 0.5 && a.left > 0.02 => {
            ink.xf = base.then(&m);
            let c = if kind == Deco::Bunny { hex(crate::trinkets::pick(p, &crate::trinkets::BUNNY_FUR)) } else { hex(crate::trinkets::pick(p, &crate::trinkets::TEDDY_FUR)) };
            if kind == Deco::Bunny {
                ink.ell_rot(1.2, 2.6, 1.7, 1.1, -0.7, c);
                ink.ell_rot(3.4, 2.9, 1.7, 1.1, -0.9, c);
            } else {
                ink.ell_rot(-4.0, 4.0, 2.4, 1.9, 0.5, c);
                ink.ell_rot(4.0, 4.0, 2.4, 1.9, -0.5, c);
            }
        }
        // singing as it flies
        Deco::Cardinal => notes(ink, &still, t, 1.95, 3.9, (6.0, -24.0), 0.75),
        // snow thrown out by the spinning
        Deco::Penguin => {
            let k = during(t, 2.0, 2.2, 3.2, 3.5);
            ink.xf = still;
            for i in 0..8u32 {
                let u = (t * 1.6 + i as f32 / 8.0).fract();
                let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                puff(ink, side * (9.0 + 17.0 * u), -1.0 - 13.0 * u * (1.0 - u) * (0.6 + hash(i, 3)), 1.3 * (1.0 - u) * k, hex(decor::SNOW));
            }
        }
        // stars go round with its head
        Deco::Owl => {
            let k = during(t, 1.9, 2.1, 3.2, 3.8);
            ink.xf = base.then(&decor::grown(kind, p));
            for i in 0..5 {
                let g = t * 6.0 + i as f32 * TAU / 5.0;
                if k > 0.02 {
                    star(ink, g.cos() * 10.0, -53.0 + g.sin() * 2.6, 1.3 * k, hex(0xffd75e));
                }
            }
        }
        // its bells jingle all the way round
        Deco::Elf => notes(ink, &still, t, 1.95, 3.9, (4.0, -38.0), 0.95),
        // the burp: a cloud, with a few snowflakes in it; and a blush
        Deco::Yeti => {
            ink.xf = base.then(&m);
            let u = part(2.05, 3.1);
            if u > 0.0 && u < 1.0 {
                for i in 0..6u32 {
                    let (h1, h2) = (hash(i, 7), hash(i, 8));
                    let d = 4.0 + 22.0 * u.sqrt() * (0.5 + 0.5 * h1);
                    let y = (h2 - 0.6) * 14.0 * u - 4.0 * u;
                    puff(ink, d, y, (2.2 + 2.4 * h2) * (0.4 + u) * (1.0 - u * u), hex(0xeaf3fb));
                }
                for i in 0..4u32 {
                    star(ink, 8.0 + 20.0 * u * (0.5 + hash(i, 9)), (hash(i, 10) - 0.6) * 20.0 * u, 1.1 * (1.0 - u), hex(0xbfe0ff));
                }
            }
            if a.ext > 0.02 {
                ink.details(true);
                for x in [-4.6f32, 3.4] {
                    ink.ell(x, -1.2, 1.9, 1.3, alpha(hex(0xf08a9a), 0.75 * a.ext));
                }
                ink.details(false);
            }
        }
        // crumbs caught in his beard
        Deco::Santa => {
            ink.xf = base.then(&m);
            let k = during(t, 0.7, 1.3, 3.2, 4.1);
            ink.details(true);
            for i in 0..7u32 {
                let shake = 0.4 * (t * 24.0 + i as f32).sin() * a.belly * 5.0;
                ink.circle(-4.4 + hash(i, 21) * 8.0, 1.8 + hash(i, 22) * 5.4 + shake, 0.55 * k, col);
            }
            ink.details(false);
        }
        // sprinkles
        Deco::Gingerbread => {
            let spots = [(-3.0f32, -22.4f32), (2.6, -23.0), (0.2, -23.4), (-3.4, -9.6), (3.2, -9.0), (-3.0, -13.0), (3.0, -12.6), (-3.8, -3.4), (3.8, -3.4), (-6.6, -14.0), (0.0, -5.6), (3.6, -20.6)];
            ink.xf = base.then(&decor::body_xf(kind, p));
            for (i, (x, y)) in spots.iter().enumerate() {
                let k = crate::ink::pop(part(0.5 + i as f32 * 0.085, 0.75 + i as f32 * 0.085)) * (1.0 - part(3.6, 4.15));
                if k > 0.02 {
                    let c = hex(RAINBOW[(i + (t * 5.0) as usize) % 6]);
                    ink.details(true);
                    let g = hash(i as u32, 4) * PI;
                    ink.line(x - g.cos() * 0.8 * k, y - g.sin() * 0.8 * k, x + g.cos() * 0.8 * k, y + g.sin() * 0.8 * k, 0.9 * k, c);
                    ink.details(false);
                    ink.glow(*x, *y, 3.0 * k, c, 0.5 * a.up);
                }
            }
        }
        // a shower of stars
        Deco::Angel => {
            ink.xf = still;
            for i in 0..10u32 {
                let u = (t * 0.8 + hash(i, 31)).fract();
                let x = (hash(i, 32) - 0.5) * 34.0;
                star(ink, x, -46.0 + 44.0 * u, 1.5 * a.ext * (u * PI).sin(), hex(if i % 2 == 0 { 0xffe08a } else { 0xffffff }));
            }
            ink.glow(0.0, -32.0, 26.0, hex(0xfff3c4), 0.22 * a.ext);
        }
        // CRACK
        Deco::Nutcracker => {
            ink.xf = base.then(&m);
            for (k, at) in [0.6f32, 0.95, 1.3].iter().enumerate() {
                let u = part(*at, at + 0.28);
                if u > 0.0 && u < 1.0 {
                    for i in 0..7 {
                        let g = i as f32 * TAU / 7.0 + k as f32 * 0.4;
                        let (d0, d1) = (4.6 + 4.0 * u, 6.4 + 6.0 * u);
                        ink.line(g.cos() * d0, g.sin() * d0, g.cos() * d1, g.sin() * d1, 1.1 * (1.0 - u), hex(0xffd75e));
                    }
                }
            }
        }
        // snow kicked up behind the rockers
        Deco::RockingHorse => {
            let k = during(t, 2.0, 2.3, 3.0, 3.8);
            ink.xf = still;
            for i in 0..7u32 {
                let u = (t * 1.5 + i as f32 / 7.0).fract();
                puff(ink, -10.0 - 17.0 * u, -1.0 - 15.0 * u * (1.0 - u) * (0.5 + hash(i, 6)), 1.6 * (1.0 - u) * k, hex(decor::SNOW));
            }
        }
        // out he comes, and so does everything else
        Deco::JackInBox => {
            let u = part(1.75, 3.3);
            ink.xf = still;
            if u > 0.0 && u < 1.0 {
                for i in 0..16u32 {
                    let g = -PI * (0.12 + 0.76 * hash(i, 41));
                    let v = 26.0 + 30.0 * hash(i, 42);
                    let (x, y) = (g.cos() * v * u, -18.0 + g.sin() * v * 1.5 * u + 48.0 * u * u);
                    let c = alpha(hex(RAINBOW[i as usize % 6]), 1.0 - u * u);
                    ink.details(true);
                    let q = t * 9.0 + i as f32;
                    ink.line(x - q.cos(), y - q.sin() * 0.5, x + q.cos(), y + q.sin() * 0.5, 1.2, c);
                    ink.details(false);
                }
            }
        }
        // leaves shaken out of the tree
        Deco::Partridge => {
            let k = during(t, 1.8, 2.0, 3.5, 4.1);
            ink.xf = still;
            for i in 0..8u32 {
                let u = ((t - 1.8) * 0.75 + i as f32 / 8.0).fract();
                let x = (hash(i, 61) - 0.5) * 26.0 + 2.5 * (u * 9.0 + i as f32).sin();
                if t > 1.8 + (1.0 - i as f32 / 8.0) * 0.6 {
                    ink.ell_rot(x, -34.0 + 33.0 * u, 1.7 * k, 0.8 * k, (u * 8.0 + i as f32).sin(), hex(if i % 2 == 0 { 0x4a9a62 } else { 0x7ab84f }));
                }
            }
        }
        // one big heart between them, and little ones after it
        Deco::Doves => {
            let u = part(1.7, 3.9);
            if u > 0.0 && u < 1.0 {
                little_heart(ink, 0.0, -20.0 - 5.0 * u, 3.6 * crate::ink::pop((u * 5.0).min(1.0)) * (1.0 + 0.08 * (t * 9.0).sin()), 1.0 - part(3.4, 3.9));
                for i in 0..5u32 {
                    let v = (u * 1.7 - i as f32 * 0.13).clamp(0.0, 1.0);
                    little_heart(ink, (hash(i, 71) - 0.5) * 26.0, -16.0 - 18.0 * v, 1.3 * (v * PI).sin(), 1.0 - v);
                }
            }
        }
        // HONK
        Deco::Goose => {
            ink.xf = base.then(&m);
            if t > 1.9 && a.open > 0.2 {
                for g in [-0.55f32, 0.0, 0.55] {
                    let (d0, d1) = (3.6, 5.0 + 4.0 * a.open);
                    ink.line(d0 * g.cos(), d0 * g.sin(), d1 * g.cos(), d1 * g.sin(), 0.9, hex(0xffd75e));
                }
            }
            ink.xf = base;
            ink.glow(9.6, -7.0, 20.0, hex(0xffe08a), 0.6 * a.up);
        }
        // rings going out across the water
        Deco::Swan => {
            ink.xf = still;
            ink.details(true);
            for i in 0..3 {
                let u = ((t - 1.8) * 0.8 + i as f32 / 3.0).fract();
                let k = during(t, 1.8, 2.1, 3.4, 4.0) * (1.0 - u);
                let ring: Vec<(f32, f32)> = (0..=22).map(|j| {
                    let g = j as f32 * TAU / 22.0;
                    (g.cos() * (12.0 + 14.0 * u), -0.6 + g.sin() * (1.6 + 2.0 * u))
                }).collect();
                ink.path(&ring, 0.7, [0.72, 0.87, 0.98, 0.8 * k]);
            }
            ink.details(false);
        }
        // a rainbow of a tune, and bubbles
        Deco::Piper => {
            let k = during(t, 1.95, 2.1, 3.8, 4.15);
            ink.xf = still;
            for i in 0..9u32 {
                let u = ((t - 1.95) * 0.9 + i as f32 / 9.0).fract();
                let (x, y) = (15.0 + 13.0 * u + 3.0 * (u * 9.0 + i as f32).sin(), -19.0 - 26.0 * u);
                let c = hex(RAINBOW[i as usize % 6]);
                let al = k * (u / 0.12).min(1.0) * (1.0 - u);
                ink.details(true);
                if i % 3 == 0 {
                    ink.circle(x, y, 1.8 + 1.4 * u, alpha(c, 0.45 * al));
                    ink.circle(x - 0.7, y - 0.7, 0.5, alpha(hex(0xffffff), al));
                } else {
                    tune(ink, x, y, 1.1, alpha(c, al));
                }
                ink.details(false);
            }
        }
        // a crash to finish
        Deco::Drummer => {
            let u = part(3.38, 3.85);
            if u > 0.0 && u < 1.0 {
                for i in 0..9 {
                    let g = -PI * (0.02 + 0.96 * i as f32 / 8.0);
                    let (d0, d1) = (8.0 + 6.0 * u, 11.0 + 10.0 * u);
                    ink.line(g.cos() * d0, -15.0 + g.sin() * d0, g.cos() * d1, -15.0 + g.sin() * d1, 1.2 * (1.0 - u), hex(0xffd75e));
                }
            }
            notes(ink, &still, t, 1.9, 3.5, (10.0, -24.0), 0.8);
        }
        // licks its lips
        Deco::Fox => {
            let k = during(t, 1.9, 2.0, 2.5, 2.6);
            if k > 0.05 {
                ink.xf = base.then(&m);
                let g = (t * 13.0).sin();
                ink.ell_rot(1.2 + 0.5 * g, -0.1 - 0.7 * g, 1.5 * k, 0.8 * k, -0.5 * g, hex(0xe8707a));
            }
            // the snow it dived into
            let u = part(0.84, 1.3);
            ink.xf = still;
            if u > 0.0 && u < 1.0 {
                for i in 0..8u32 {
                    let g = -PI * (0.1 + 0.8 * hash(i, 81));
                    puff(ink, 20.0 + g.cos() * 13.0 * u, -1.0 + g.sin() * 13.0 * u + 13.0 * u * u, 1.4 * (1.0 - u), hex(decor::SNOW));
                }
            }
        }
        // hearts, whatever he says
        Deco::Grinch => {
            ink.xf = still;
            let k = during(t, 2.0, 2.2, 3.7, 4.1);
            for i in 0..5u32 {
                let u = ((t - 2.0) * 0.7 + i as f32 / 5.0).fract();
                little_heart(ink, (hash(i, 91) - 0.5) * 24.0, -26.0 - 20.0 * u, 1.7 * (u * PI).sin(), k * (1.0 - u));
            }
        }
        _ => {}
    }
    ink.xf = base;
}

/// Music notes floating up from `from` between `t0` and `t1`.
fn notes(ink: &mut Ink, still: &Xf, t: f32, t0: f32, t1: f32, from: (f32, f32), s: f32) {
    let k = during(t, t0, t0 + 0.2, t1 - 0.4, t1);
    if k < 0.02 {
        return;
    }
    let was = ink.xf;
    ink.xf = *still;
    for i in 0..4u32 {
        let u = ((t - t0) * 0.8 + i as f32 / 4.0).fract();
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let (x, y) = (from.0 + side * (5.0 + 7.0 * u) + (u * 8.0).sin() * 1.5, from.1 - 15.0 * u);
        let c = alpha(hex(RAINBOW[(i as usize * 2 + 1) % 6]), k * (1.0 - u) * (u / 0.12).min(1.0));
        ink.details(true);
        tune(ink, x, y, s, c);
        ink.details(false);
    }
    ink.xf = was;
}

/// The same for an animal.
pub fn garnish_pet(ink: &mut Ink, gpu: &Gpu, b: Breed, p: &critter::Pose, pal: &[Rgba]) {
    let a = &p.act;
    let (m, r) = pet_mouth(b, p);
    let t = a.t;
    let base = ink.xf;
    ink.xf = base.then(&m);
    mouth(ink, r, a.open);
    ink.xf = base;
    let Some((food, seed, _)) = a.meal else { return };
    let still = base.then(&inverse(&a.root()));
    let head = base.then(&critter::head_xf(b, p));
    let want = if b.is_dog() { 7.5 } else { 9.0 };
    ink.xf = if a.loose { still } else { base.then(&m) };
    ink.translate(a.at.0, a.at.1);
    if !a.loose && b != Breed::ConePup {
        ink.translate(want * 0.3 * a.left * mouthful(a), want * 0.1);
    }
    snack(ink, gpu, a, want, pal);
    ink.xf = if a.loose { still.then(&at(a.at.0, a.at.1)) } else { base.then(&m) };
    gore(ink, a, if b.is_dog() { 1.4 } else { 1.7 }, Some(&base.then(&m)), &still);
    ink.xf = base.then(&m);
    if b != Breed::BlackDog {
        crumbs(ink, a, 1.1, crumb_col(food, seed, pal));
    }
    match b {
        // a trail of stars from under its hooves
        Breed::Reindeer => {
            ink.xf = still;
            for i in 0..14u32 {
                let u = (t * 1.1 + hash(i, 101)).fract();
                let x = 14.0 - 34.0 * hash(i, 102) - 20.0 * u;
                let c = hex(if i % 3 == 0 { 0xffffff } else { 0xffd75e });
                star(ink, x, a.y - 3.0 + 14.0 * u * hash(i, 103), 2.0 * a.ext * (1.0 - u), c);
            }
        }
        // rings of red light from his nose
        Breed::Rudolph => {
            ink.xf = head;
            ink.glow(8.6, 1.0, 14.0 + 26.0 * a.ext, hex(0xff3a30), 1.3 * a.ext);
            ink.details(true);
            for t0 in [1.95f32, 2.45, 2.95] {
                let u = (t - t0) / 0.7;
                if (0.0..1.0).contains(&u) {
                    for i in 0..10 {
                        let g = i as f32 * TAU / 10.0 + t0;
                        let (d0, d1) = (5.0 + 14.0 * u, 7.5 + 19.0 * u);
                        ink.line(8.6 + g.cos() * d0, 1.0 + g.sin() * d0, 8.6 + g.cos() * d1, 1.0 + g.sin() * d1, 1.1 * (1.0 - u), alpha(hex(0xff7a68), 1.0 - u));
                    }
                }
            }
            ink.circle(8.6, 1.0, 2.0 + 0.7 * a.ext, mix(hex(0xe0242a), hex(0xff8a7a), 0.7 * a.ext.min(1.0)));
            ink.circle(8.0, 0.3, 0.7, hex(0xffe0dc));
            ink.details(false);
        }
        // fairy lights in his antlers
        Breed::Moose => {
            ink.xf = head;
            let s = 0.9 + 0.2 * hash(p.seed, 5);
            let wire = [(0.5f32, -13.0f32), (-3.4, -11.4), (-5.4, -13.8), (-8.0, -12.4), (-10.4, -13.8), (-13.0, -11.6), (-15.6, -11.8)];
            if a.ext > 0.05 {
                ink.details(true);
                let n = ((wire.len() as f32) * (a.ext * 1.3).min(1.0)) as usize;
                let pts: Vec<(f32, f32)> = wire[..n.max(1)].iter().map(|&(x, y)| (x * s, y * s)).collect();
                ink.path(&pts, 0.5, hex(0x1e3a2a));
                for (i, &(x, y)) in pts.iter().enumerate() {
                    let on = 0.35 + 0.65 * (t * 6.0 + i as f32 * 2.1).sin().max(0.0);
                    let c = if pal.is_empty() { hex(RAINBOW[i % 6]) } else { pal[i % pal.len()] };
                    ink.glow(x, y + 1.0, 6.0, c, 0.6 * on * a.ext);
                    ink.ell(x, y + 1.0, 1.1, 1.4, mix(c, hex(0xffffff), 0.35 * on));
                }
                ink.details(false);
            }
        }
        // tongue out, and going round after his own tail
        Breed::BlackDog => {
            if a.ext > 0.05 {
                ink.xf = base.then(&m);
                let flap = 0.25 * (t * 16.0).sin();
                ink.ell_rot(0.4, 1.8, 1.2, 2.3 * a.ext, 0.25 + flap, hex(0xf08090));
            }
            let k = during(t, 1.85, 2.0, 3.0, 3.3);
            ink.xf = still;
            ink.details(true);
            for i in 0..3 {
                let g0 = t * 11.0 + i as f32 * TAU / 3.0;
                let v: Vec<(f32, f32)> = (0..8).map(|j| {
                    let g = g0 + j as f32 * 0.16;
                    (g.cos() * 21.0, -9.0 + g.sin() * 4.0 - i as f32 * 3.0)
                }).collect();
                ink.path(&v, 0.8, alpha(hex(0xdfeaf5), 0.75 * k));
            }
            ink.details(false);
        }
        // licks round the inside of the cone, then shakes the crumbs out
        Breed::ConePup => {
            ink.xf = head;
            if a.ext > 0.05 {
                let g = (t * 8.0).sin();
                ink.line(7.0, 3.4, 10.4, 3.0 + 7.0 * g * a.ext, 2.0, hex(0xf08090));
            }
            let u = ((t - 2.9) / 0.8).clamp(0.0, 1.0);
            if u > 0.0 && u < 1.0 {
                ink.details(true);
                for i in 0..9u32 {
                    let g = (hash(i, 111) - 0.6) * 2.0;
                    let d = 10.0 + 20.0 * u * (0.5 + hash(i, 112));
                    ink.circle(d * g.cos(), d * g.sin() + 14.0 * u * u, 0.8 * (1.0 - u), if a.bleeds { hex(BLOOD) } else { crumb_col(food, seed, pal) });
                }
                ink.details(false);
            }
        }
    }
    ink.xf = base;
}

/// The same for a snowman, his head's middle at the origin and `r` its radius (px).
pub fn garnish_man(ink: &mut Ink, gpu: &Gpu, a: &Act, r: f32, feet: &Xf, pal: &[Rgba]) {
    let Some((food, seed, _)) = a.meal else { return };
    let base = ink.xf;
    ink.details(true);
    let k = a.cheek.max(during(a.t, 1.6, 1.8, 3.4, 4.0) * 0.8);
    for x in [-0.55f32, 0.55] {
        ink.ell(x * r, r * 0.2, r * 0.2 * k, r * 0.14 * k, alpha(hex(0xf08a9a), 0.6));
    }
    ink.details(false);
    ink.translate(0.0, r * 0.42 + r * 0.42 * a.left * mouthful(a));
    snack(ink, gpu, a, r * 1.15, pal);
    ink.xf = base;
    ink.translate(0.0, r * 0.42);
    crumbs(ink, a, r / 6.0, crumb_col(food, seed, pal));
    let floor = Xf { x: ink.xf.x, y: feet.y, ..ink.xf };
    let mouth = ink.xf;
    gore(ink, a, r / 5.0, Some(&mouth), &floor);
    ink.xf = base;
    // bits of snow shaken off by all the jiggling
    let s = during(a.t, 2.1, 2.3, 3.2, 3.8);
    for i in 0..8u32 {
        let u = (a.t * 1.2 + hash(i, 121)).fract();
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        puff(ink, side * r * (1.0 + 2.2 * u), r * (0.8 - 1.6 * u + 4.0 * u * u), r * 0.13 * (1.0 - u) * s, hex(decor::SNOW));
    }
    ink.xf = base;
}
