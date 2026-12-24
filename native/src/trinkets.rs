//! The smaller advent finds that fill out each day: sweets, cosy things, decorations,
//! toys and the twelve days of Christmas. Same rules as `decor`: local sketch units,
//! one per DIP, ground under the middle at (0, 0), facing +x.
//!
//! They're drawn to be cheap. Almost everything is built from ellipses, round-capped
//! strokes and rounded rects, which all go out as sprites in one batch; a polygon
//! (a geometry of its own) is used only where nothing else gives the shape, and
//! none of them has more than a few. Each sits still in the snow with a small idle
//! life of its own (a sway, a flicker, steam, a spin) and a reaction when clicked.

use crate::anim::hash;
use crate::decor::{cap, every, flicker, pc, walk_bob, Deco, Pose, GOLD, GREEN, IRON, RED, SKIN, SNOW, SNOW_SHADE, WARM, WOOD};
use crate::feast::{self, gone, happy_eye};
use crate::ink::{alpha, hex, lerp, mix, shade, smoothstep, Ink, Rgba};
use std::f32::consts::{PI, TAU};

const WHITE: u32 = 0xffffff;
const DOUGH: u32 = 0xb8743c;
const ICING: u32 = 0xfffaf2;
const CHOC: u32 = 0x5b3320;
const BRASS: u32 = 0xe8b93a;
const BERRY: u32 = 0xd0242c;
const DARK: u32 = 0x2a1810;

// ---- colour options: a thing's option is `seed % len` of its set (see `colors`),
// so a saved yard needs nothing new; the yard steers each new find's seed toward the
// option you have fewest of. Signature looks (Santa, the Grinch...) have just one.

const SET_RED: u32 = 0xc8322b;
const SET_GREEN: u32 = 0x2f7a4a;
const SET_BLUE: u32 = 0x2d5fa8;
const SET_PURPLE: u32 = 0x8a4fc8;
const SET_CREAM: u32 = 0xf2ece0;
pub(crate) const CANE_STRIPES: [u32; 2] = [0xd2262e, 0x2f8a4e];
pub(crate) const TEDDY_FUR: [u32; 3] = [0xa8703f, 0xd9b48a, 0xf0ebe2];
pub(crate) const BUNNY_FUR: [u32; 2] = [0xf7f5f0, 0xb89474];
pub(crate) const PENGUIN_SCARF: [u32; 4] = [SET_RED, SET_GREEN, SET_BLUE, 0xe3b34c];
pub(crate) const GLOBE_BASE: [u32; 3] = [0x7a2a24, 0x2c4f7a, 0x2f5e3e];
const LOLLY: [u32; 4] = [0xd8232f, 0x2f9a55, 0x2d6fd0, SET_PURPLE];
const CANDY: [u32; 4] = [0xd8232f, 0x2f9a55, 0xe8a020, SET_PURPLE];
const MINT: [u32; 3] = [BERRY, 0x2f9a55, 0x2d6fd0];
const MUG: [u32; 4] = [SET_RED, SET_GREEN, SET_BLUE, SET_CREAM];
const WAX: [u32; 3] = [SET_RED, 0xf3e9d2, SET_GREEN];
const SOCK: [(u32, u32); 3] = [(SET_RED, SET_GREEN), (SET_GREEN, SET_RED), (SET_BLUE, SET_CREAM)];
const MITT: [u32; 4] = [SET_RED, SET_GREEN, SET_BLUE, SET_PURPLE];
const BEANIE: [(u32, u32); 4] = [(SET_RED, SET_CREAM), (SET_GREEN, SET_RED), (SET_BLUE, SET_CREAM), (0xe3a32c, 0x7a3f2a)];
const JUMPER: [(u32, u32); 3] = [(0xb8302b, 0x2f8a4e), (0x2a6e45, 0x9ccf4a), (0x283c78, 0x2f9a55)];
const BAUBLE: [u32; 4] = [SET_RED, SET_GREEN, SET_BLUE, 0xe3b34c];
const METAL: [(u32, u32); 2] = [(0xf2c040, 0xffe7a0), (0xcfd5de, 0xffffff)];
const BELL: [u32; 2] = [BRASS, 0xc9ced6];
const RIBBON: [u32; 4] = [SET_RED, 0x2f9a55, 0x2d6fd0, 0xe3b34c];
const POT: [u32; 3] = [0xb5562f, SET_CREAM, SET_BLUE];
const DRUM: [(u32, u32); 3] = [(SET_RED, 0x2446a8), (SET_GREEN, 0xe3b34c), (SET_BLUE, SET_CREAM)];
const JACK: [u32; 3] = [SET_BLUE, SET_RED, 0x2f9a55];
const TOP: [u32; 3] = [0xd29a5c, SET_RED, 0x2d6fd0];
const SLED: [u32; 2] = [SET_RED, SET_BLUE];
const SKATE: [u32; 2] = [0xf6f2ec, 0x34343a];
const SCOOP: [u32; 3] = [0x2f6fb8, SET_RED, 0x2f9a55];
pub(crate) const PIPER: [(u32, u32); 3] = [(SET_GREEN, 0xe3b34c), (SET_RED, SET_CREAM), (SET_BLUE, SET_RED)];
const PEAR: [u32; 3] = [0xc9c24a, 0x9cc443, 0xd0703a];
pub(crate) const COAT: [u32; 2] = [0xc0262d, 0x2d4fa8];
const TRAIN: [u32; 3] = [SET_RED, SET_GREEN, SET_BLUE];
const MUSIC_BOX: [u32; 3] = [0x9a6438, 0xb8302b, SET_BLUE];
const WRAPS: [[u32; 4]; 3] = [[SET_RED, SET_GREEN, 0xe3b34c, SET_CREAM], [SET_BLUE, SET_CREAM, SET_RED, 0xe3b34c], [SET_PURPLE, 0xe3b34c, 0x2f9a55, SET_CREAM]];
const SACK: [u32; 2] = [0xb8302b, 0xa8875a];
const KETTLE: [u32; 3] = [SET_RED, 0x3a9a9a, 0xf0e8d8];
const SCARF: [u32; 3] = [SET_RED, SET_GREEN, 0x2d6fd0];

/// One of a set, by the thing's colour option.
pub(crate) fn pick<T: Copy, const N: usize>(p: &Pose, set: &[T; N]) -> T {
    set[p.seed as usize % N]
}

/// How many colour options `kind` comes in (1: always looks the same).
pub fn colors(kind: Deco) -> u32 {
    (match kind {
        Deco::CandyCane => CANE_STRIPES.len(),
        Deco::Teddy => TEDDY_FUR.len(),
        Deco::Bunny => BUNNY_FUR.len(),
        Deco::Penguin => PENGUIN_SCARF.len(),
        Deco::SnowGlobe => GLOBE_BASE.len(),
        Deco::Lollipop => LOLLY.len(),
        Deco::WrappedCandy => CANDY.len(),
        Deco::Peppermint => MINT.len(),
        Deco::Cocoa => MUG.len(),
        Deco::Candle => WAX.len(),
        Deco::Stocking => SOCK.len(),
        Deco::Mitten => MITT.len(),
        Deco::KnitHat => BEANIE.len(),
        Deco::Sweater => JUMPER.len(),
        Deco::Ornament => BAUBLE.len(),
        Deco::StarOrnament => METAL.len(),
        Deco::JingleBell => BELL.len(),
        Deco::Bow => RIBBON.len(),
        Deco::MiniTree => POT.len(),
        Deco::Drum => DRUM.len(),
        Deco::JackInBox => JACK.len(),
        Deco::Top => TOP.len(),
        Deco::Sled => SLED.len(),
        Deco::Skates => SKATE.len(),
        Deco::Shovel => SCOOP.len(),
        Deco::Piper => PIPER.len(),
        Deco::Pear => PEAR.len(),
        Deco::Nutcracker => COAT.len(),
        Deco::Train => TRAIN.len(),
        Deco::MusicBox => MUSIC_BOX.len(),
        Deco::Presents => WRAPS.len(),
        Deco::GiftSack => SACK.len(),
        Deco::Kettle => KETTLE.len(),
        Deco::Fox => SCARF.len(),
        Deco::Gumdrop => feast::GUMDROPS.len(),
        Deco::Berry => 2,
        Deco::Sweet => 4,
        _ => 1,
    }) as u32
}

/// (half width, height) in sketch units.
pub fn size(kind: Deco) -> (f32, f32) {
    match kind {
        Deco::Lollipop => (9.0, 34.0),
        Deco::WrappedCandy => (14.0, 11.5),
        Deco::Peppermint => (9.5, 19.0),
        Deco::GingerStar => (10.0, 20.0),
        Deco::GingerTree => (11.0, 25.5),
        Deco::YuleLog => (15.5, 18.0),
        Deco::Cocoa => (13.0, 22.0),
        Deco::CookiePlate => (16.0, 17.0),
        Deco::Candle => (6.5, 30.0),
        Deco::Stocking => (10.5, 36.0),
        Deco::Mitten => (10.5, 25.0),
        Deco::KnitHat => (11.0, 26.0),
        Deco::SantaHat => (14.0, 23.0),
        Deco::ElfHat => (10.0, 30.0),
        Deco::Sweater => (15.5, 26.0),
        Deco::Ornament => (9.5, 26.0),
        Deco::StarOrnament => (11.0, 28.0),
        Deco::JingleBell => (9.0, 23.0),
        Deco::Bow => (13.0, 20.0),
        Deco::Holly => (12.5, 18.0),
        Deco::Mistletoe => (10.0, 23.0),
        Deco::MiniTree => (9.5, 31.0),
        Deco::Angel => (12.0, 31.0),
        Deco::Nutcracker => (8.5, 41.0),
        Deco::RockingHorse => (16.0, 28.0),
        Deco::Drum => (11.0, 24.0),
        Deco::JackInBox => (12.5, 37.0),
        Deco::Top => (10.5, 23.0),
        Deco::Sled => (17.5, 13.0),
        Deco::Skates => (12.0, 22.0),
        Deco::Shovel => (10.0, 43.0),
        Deco::Snowballs => (11.5, 21.0),
        Deco::Partridge => (13.5, 46.0),
        Deco::Doves => (16.0, 15.0),
        Deco::Rings => (15.0, 24.0),
        Deco::Goose => (15.0, 25.0),
        Deco::Swan => (14.0, 28.0),
        Deco::Piper => (13.0, 33.0),
        Deco::Drummer => (9.0, 34.0),
        Deco::Pear => (8.0, 26.0),
        Deco::Gumdrops => (10.5, 17.0),
        Deco::SnowFort => (17.0, 29.0),
        Deco::Train => (15.5, 20.0),
        Deco::MusicBox => (10.0, 32.0),
        Deco::Countdown => (9.0, 22.0),
        Deco::Fox => (17.0, 21.0),
        Deco::Presents => (12.0, 28.0),
        Deco::Fireplace => (19.5, 30.0),
        Deco::GiftSack => (12.0, 31.0),
        Deco::Kettle => (12.0, 26.0),
        Deco::Grinch => (10.0, 42.0),
        Deco::Marshmallow => (3.4, 5.6),
        Deco::Cookie => (5.8, 11.4),
        Deco::Gumdrop => (3.9, 6.6),
        Deco::Sweet => (3.2, 6.2),
        Deco::Berry => (2.8, 5.4),
        Deco::Carrot => (9.0, 6.0),
        Deco::Milk => (3.6, 14.8),
        _ => (8.0, 20.0),
    }
}

pub fn draw(ink: &mut Ink, kind: Deco, p: &Pose, pal: &[Rgba]) {
    match kind {
        Deco::Lollipop => lollipop(ink, p),
        Deco::WrappedCandy => wrapped_candy(ink, p),
        Deco::Peppermint => peppermint(ink, p),
        Deco::GingerStar => ginger_star(ink, p, pal),
        Deco::GingerTree => ginger_tree(ink, p, pal),
        Deco::YuleLog => yule_log(ink, p),
        Deco::Cocoa => cocoa(ink, p),
        Deco::CookiePlate => cookie_plate(ink, p),
        Deco::Candle => candle(ink, p),
        Deco::Stocking => stocking(ink, p),
        Deco::Mitten => mitten(ink, p),
        Deco::KnitHat => knit_hat(ink, p),
        Deco::SantaHat => santa_hat(ink, p),
        Deco::ElfHat => elf_hat(ink, p),
        Deco::Sweater => sweater(ink, p, pal),
        Deco::Ornament => ornament(ink, p),
        Deco::StarOrnament => star_ornament(ink, p),
        Deco::JingleBell => jingle_bell(ink, p),
        Deco::Bow => bow(ink, p),
        Deco::Holly => holly(ink, p),
        Deco::Mistletoe => mistletoe(ink, p),
        Deco::MiniTree => mini_tree(ink, p, pal),
        Deco::Angel => angel(ink, p),
        Deco::Nutcracker => nutcracker(ink, p),
        Deco::RockingHorse => rocking_horse(ink, p),
        Deco::Drum => drum(ink, p),
        Deco::JackInBox => jack_in_box(ink, p, pal),
        Deco::Top => spinning_top(ink, p, pal),
        Deco::Sled => sled(ink, p),
        Deco::Skates => skates(ink, p),
        Deco::Shovel => shovel(ink, p),
        Deco::Snowballs => snowballs(ink, p),
        Deco::Partridge => partridge(ink, p),
        Deco::Doves => doves(ink, p),
        Deco::Rings => rings(ink, p),
        Deco::Goose => goose(ink, p),
        Deco::Swan => swan(ink, p),
        Deco::Piper => piper(ink, p),
        Deco::Drummer => drummer(ink, p),
        Deco::Pear => big_pear(ink, p),
        Deco::Gumdrops => gumdrops(ink, p),
        Deco::SnowFort => snow_fort(ink, p),
        Deco::Train => train(ink, p),
        Deco::MusicBox => music_box(ink, p),
        Deco::Countdown => countdown(ink, p),
        Deco::Fox => fox(ink, p),
        Deco::Presents => presents(ink, p),
        Deco::Fireplace => fireplace(ink, p),
        Deco::GiftSack => gift_sack(ink, p),
        Deco::Kettle => kettle(ink, p),
        Deco::Grinch => grinch(ink, p),
        Deco::Marshmallow => marshmallow(ink, p),
        Deco::Cookie => cookie(ink, 0.0, -5.6, 5.6, 1.0),
        Deco::Gumdrop => gumdrop(ink, p, 0.0, 0.0, p.seed as usize % 6),
        Deco::Sweet => sweet(ink, pc(pal, p.seed)),
        Deco::Berry => berry(ink, p),
        Deco::Carrot => carrot(ink, p),
        Deco::Milk => milk(ink, 0.0, -0.2),
        _ => {}
    }
}

// ---- little helpers

/// Points round an ellipse from angle `a0` to `a1` (y down: PI/2 is the bottom).
fn arc(cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, n: usize) -> Vec<(f32, f32)> {
    (0..=n).map(|i| {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        (cx + a.cos() * rx, cy + a.sin() * ry)
    }).collect()
}

/// A spiral out from (cx, cy): `turns` round, radius 0..`r`, starting at angle `a0`.
fn spiral(cx: f32, cy: f32, r: f32, sx: f32, turns: f32, a0: f32, n: usize) -> Vec<(f32, f32)> {
    (0..=n).map(|i| {
        let u = i as f32 / n as f32;
        let a = a0 + u * turns * TAU;
        let rr = 0.3 + u * (r - 0.3);
        (cx + a.cos() * rr * sx, cy + a.sin() * rr)
    }).collect()
}

/// A wobble that rings out over `len` seconds after a click, 0 at rest.
pub(crate) fn jiggle(p: &Pose, len: f32, rate: f32) -> f32 {
    if p.poked < len {
        (p.poked * rate).sin() * (1.0 - p.poked / len)
    } else {
        0.0
    }
}

/// Where each foot is in a walk: (-1..1 swing for the far foot, near foot), held
/// apart mid-jump.
pub(crate) fn strides(p: &Pose) -> (f32, f32) {
    if p.air {
        (-0.6, 0.6)
    } else {
        let s = (p.phase * TAU).sin() * p.moving;
        (s, -s)
    }
}

/// A slow idle sway, radians.
fn sway(p: &Pose, amount: f32, rate: f32) -> f32 {
    amount * (p.t * rate + hash(p.seed, 3) * TAU).sin()
}

/// A glint that sweeps by now and then.
fn glint(ink: &mut Ink, p: &Pose, x: f32, y: f32, r: f32, period: f32) {
    let g = every(p.t, period, 0.9, p.seed + 7);
    if g > 0.0 {
        ink.glow(x, y, r, hex(WHITE), 0.9 * g);
    }
}

/// A filled triangle from round strokes laid parallel to its side `a`–`b`: sprites,
/// where a polygon would be a geometry of its own (and cost several times as much).
/// The corners come out softly rounded.
fn tri(ink: &mut Ink, a: (f32, f32), b: (f32, f32), c: (f32, f32), n: usize, col: Rgba) {
    let (ex, ey) = (b.0 - a.0, b.1 - a.1);
    let base = (ex * ex + ey * ey).sqrt().max(1e-3);
    let h = ((c.0 - a.0) * ey - (c.1 - a.1) * ex).abs() / base;
    let w = (h / n as f32 * 1.7).min(h);
    let (t0, t1) = (w * 0.5 / h, 1.0 - w * 0.5 / h);
    for k in 0..n {
        let t = if n == 1 { 0.5 } else { t0 + (t1 - t0) * k as f32 / (n - 1) as f32 };
        let l = (a.0 + (c.0 - a.0) * t, a.1 + (c.1 - a.1) * t);
        let r = (b.0 + (c.0 - b.0) * t, b.1 + (c.1 - b.1) * t);
        let len = ((r.0 - l.0).powi(2) + (r.1 - l.1).powi(2)).sqrt();
        let pull = (w * 0.5).min(len * 0.5) / len.max(1e-3);
        let (dx, dy) = ((r.0 - l.0) * pull, (r.1 - l.1) * pull);
        ink.line(l.0 + dx, l.1 + dy, r.0 - dx, r.1 - dy, w, col);
    }
}

/// A heart: two lobes centred on `y`, and a turned square for the point.
fn heart(ink: &mut Ink, x: f32, y: f32, r: f32, col: Rgba) {
    ink.circle(x - r * 0.75, y, r, col);
    ink.circle(x + r * 0.75, y, r, col);
    ink.save();
    ink.translate(x, y + r * 0.55);
    ink.rotate(PI / 4.0);
    let s = r * 1.55;
    ink.rect(-s * 0.5, -s * 0.5, s, s, r * 0.15, col);
    ink.restore();
}

/// A chunky five-armed star: a hub and five round-ended strokes (no polygon).
fn chunky_star(ink: &mut Ink, cx: f32, cy: f32, reach: f32, w: f32, col: Rgba) {
    ink.circle(cx, cy, reach * 0.62, col);
    for k in 0..5 {
        let a = -PI / 2.0 + k as f32 * TAU / 5.0;
        ink.line(cx, cy, cx + a.cos() * reach, cy + a.sin() * reach, w, col);
    }
}

/// A star's outline (tips at `r1`, notches at `r0`), closed, for icing and facets.
fn star_line(cx: f32, cy: f32, r1: f32, r0: f32) -> Vec<(f32, f32)> {
    (0..=10).map(|k| {
        let a = -PI / 2.0 + k as f32 * PI / 5.0;
        let r = if k % 2 == 0 { r1 } else { r0 };
        (cx + a.cos() * r, cy + a.sin() * r)
    }).collect()
}

/// A pear standing on (x, y), `s` times its sketch size (about 10 tall at 1).
fn pear(ink: &mut Ink, x: f32, y: f32, s: f32, col: Rgba) {
    ink.line(x, y - 9.4 * s, x + 0.7 * s, y - 11.4 * s, 0.8 * s, hex(0x6b4126));
    ink.circle(x, y - 3.5 * s, 3.5 * s, col);
    ink.ell(x - 0.2 * s, y - 7.0 * s, 2.3 * s, 3.0 * s, col);
    ink.details(true);
    ink.ell(x + 1.3 * s, y - 3.4 * s, 1.5 * s, 1.3 * s, alpha(hex(0xe0603a), 0.35));
    ink.ell_rot(x - 1.5 * s, y - 5.2 * s, 0.7 * s, 1.5 * s, 0.25, alpha(hex(WHITE), 0.55));
    ink.details(false);
}

/// A small leaf from (x, y) pointing at angle `a` (0 is right).
fn leaf(ink: &mut Ink, x: f32, y: f32, len: f32, a: f32, col: Rgba) {
    let (s, c) = a.sin_cos();
    ink.ell_rot(x + c * len * 0.5, y + s * len * 0.5, len * 0.5, len * 0.22, a, col);
    ink.details(true);
    ink.line(x + c * len * 0.15, y + s * len * 0.15, x + c * len * 0.85, y + s * len * 0.85, len * 0.05, shade(col, 1.3));
    ink.details(false);
}

/// A holly leaf from (x, y) pointing along `a` (radians from straight up): a spiky
/// outline, the one polygon holly needs.
fn holly_leaf(ink: &mut Ink, x: f32, y: f32, len: f32, wid: f32, a: f32, col: Rgba) {
    ink.save();
    ink.translate(x, y);
    ink.rotate(a);
    // the blade, and spikes standing out from its edges and tip
    ink.ell(0.0, -len * 0.5, wid * 0.85, len * 0.5, col);
    for i in [1usize, 3, 5] {
        let u = i as f32 / 6.0;
        let w = wid * 0.85 * (u * PI).sin();
        for side in [-1.0f32, 1.0] {
            ink.line(side * w * 0.6, -u * len, side * (w + wid * 0.45), -u * len - len * 0.05, 1.0, col);
        }
    }
    ink.line(0.0, -len * 0.9, 0.0, -len * 1.05, 1.0, col);
    ink.details(true);
    ink.line(0.0, -len * 0.08, 0.0, -len * 0.9, 0.5, shade(col, 1.35));
    ink.details(false);
    ink.restore();
}

/// Three holly berries round (x, y).
fn berries(ink: &mut Ink, x: f32, y: f32, r: f32) {
    berries_left(ink, x, y, r, 0);
}

/// The berries of a cluster that haven't been picked.
fn berries_left(ink: &mut Ink, x: f32, y: f32, r: f32, taken: u16) {
    let spots = feast::berry_spots(x, y, r);
    let left = || spots.iter().enumerate().filter(|(k, _)| !gone(taken, *k)).map(|(_, s)| *s);
    for (x, y) in left() {
        ink.circle(x, y, r, hex(BERRY));
    }
    ink.details(true);
    for (x, y) in left() {
        ink.circle(x - r * 0.35, y - r * 0.35, r * 0.3, alpha(hex(WHITE), 0.7));
    }
    ink.details(false);
}

/// A little bow: two loops, a knot and two short tails.
fn little_bow(ink: &mut Ink, x: f32, y: f32, s: f32, col: Rgba) {
    ink.line(x - 0.5 * s, y, x - 2.4 * s, y + 3.6 * s, 1.3 * s, col);
    ink.line(x + 0.5 * s, y, x + 2.6 * s, y + 3.4 * s, 1.3 * s, col);
    ink.ell_rot(x - 2.7 * s, y - 0.3 * s, 2.7 * s, 1.5 * s, 0.35, col);
    ink.ell_rot(x + 2.7 * s, y - 0.3 * s, 2.7 * s, 1.5 * s, -0.35, col);
    ink.circle(x, y, 1.2 * s, shade(col, 0.82));
}

/// A music note at (x, y), `a` opaque.
fn note(ink: &mut Ink, x: f32, y: f32, s: f32, col: Rgba) {
    ink.ell_rot(x, y, 1.25 * s, 0.9 * s, -0.4, col);
    ink.line(x + 1.0 * s, y - 0.2 * s, x + 1.0 * s, y - 4.2 * s, 0.5 * s, col);
    ink.line(x + 1.0 * s, y - 4.2 * s, x + 2.5 * s, y - 3.0 * s, 0.5 * s, col);
}

/// A fluffy white edge: a row of bumps from (x0, y) to (x1, y).
fn fluff(ink: &mut Ink, x0: f32, x1: f32, y: f32, r: f32, col: Rgba) {
    let n = ((x1 - x0) / (r * 1.6)).round().max(1.0) as usize;
    for i in 0..=n {
        ink.circle(x0 + (x1 - x0) * i as f32 / n as f32, y, r, col);
    }
}

// ---- sweets

fn lollipop(ink: &mut Ink, p: &Pose) {
    ink.rotate(sway(p, 0.04, 0.8) + 0.12 * jiggle(p, 1.6, 9.0));
    ink.line(0.0, 0.0, 0.0, -18.0, 2.0, hex(0xf4ede2));
    let (cx, cy, r) = (0.0, -24.5, 8.5);
    ink.circle(cx, cy, r, hex(0xfdf7ef));
    ink.details(true);
    // the swirl turns slowly; a click gives it a full extra turn
    let spin = p.t * 0.5 + TAU * smoothstep(0.0, 1.6, p.poked.min(1.6));
    let swirl = hex(pick(p, &LOLLY));
    ink.path(&spiral(cx, cy, r - 1.1, 1.0, 2.2, spin, 26), 2.0, swirl);
    ink.path(&spiral(cx, cy, r - 1.1, 1.0, 2.2, spin + PI, 26), 1.0, mix(swirl, hex(WHITE), 0.55));
    ink.ell_rot(cx - 3.6, cy - 3.8, 2.4, 1.1, -0.8, alpha(hex(WHITE), 0.75));
    ink.details(false);
    little_bow(ink, 0.0, -15.6, 1.0, hex(GREEN));
    glint(ink, p, cx - 3.0, cy - 3.0, 5.0, 5.5);
}

fn wrapped_candy(ink: &mut Ink, p: &Pose) {
    let c = hex(pick(p, &CANDY));
    let wrap = mix(c, hex(WHITE), 0.4);
    let rustle = 0.08 * (p.t * 1.3 + hash(p.seed, 9) * 6.0).sin() + 0.25 * jiggle(p, 1.4, 14.0);
    // the twisted ends: a fan of cellophane each side
    for s in [-1.0f32, 1.0] {
        ink.save();
        ink.translate(s * 5.6, -5.5);
        ink.rotate(s * rustle);
        ink.line(0.0, 0.0, s * 4.6, 0.0, 3.4, wrap);
        for (x, y) in [(6.0f32, -4.2f32), (6.8, 0.0), (6.0, 4.2)] {
            ink.line(0.0, 0.0, s * x, y, 2.4, wrap);
        }
        ink.details(true);
        ink.line(s * 1.8, -0.4, s * 5.4, -3.4, 0.5, alpha(hex(WHITE), 0.8));
        ink.line(s * 1.8, 0.4, s * 5.0, 2.8, 0.5, alpha(shade(wrap, 0.8), 0.8));
        ink.details(false);
        ink.restore();
    }
    ink.ell(0.0, -5.5, 6.6, 5.4, c);
    ink.details(true);
    for k in -1..=1 {
        let x = k as f32 * 3.4;
        let e = 5.4 * (1.0 - (x / 6.6).powi(2)).sqrt() * 0.78;
        ink.line(x - 0.3 * e, -5.5 - e, x + 0.3 * e, -5.5 + e, 1.3, alpha(hex(WHITE), 0.7));
    }
    // pinched where the wrapper twists
    for s in [-1.0f32, 1.0] {
        ink.line(s * 6.3, -6.6, s * 6.3, -4.4, 1.2, shade(c, 0.75));
    }
    ink.ell_rot(-2.4, -8.0, 2.0, 1.0, -0.3, alpha(hex(WHITE), 0.85));
    ink.details(false);
    glint(ink, p, -2.4, -8.0, 4.5, 6.0);
}

fn peppermint(ink: &mut Ink, p: &Pose) {
    ink.rotate(sway(p, 0.03, 0.7));
    let (cx, cy, r) = (0.0, -9.3, 9.0);
    ink.circle(cx, cy, r, hex(0xfdf8f2));
    ink.details(true);
    // six curved red wedges, each three strokes widening outwards; a click spins them
    let spin = p.t * 0.25 + TAU / 6.0 * smoothstep(0.0, 1.2, p.poked.min(1.2)) * 2.0;
    let red = hex(pick(p, &MINT));
    for k in 0..6 {
        let a0 = spin + k as f32 * TAU / 6.0;
        let at = |rr: f32| {
            let a = a0 + rr * 0.11;
            (cx + a.cos() * rr, cy + a.sin() * rr)
        };
        for (r0, r1, w) in [(0.8f32, 3.4f32, 1.1f32), (3.0, 5.6, 2.1), (5.2, 7.3, 3.0)] {
            let (a, b) = (at(r0), at(r1));
            ink.line(a.0, a.1, b.0, b.1, w, red);
        }
    }
    ink.circle(cx, cy, 1.2, hex(0xfdf8f2));
    ink.ell_rot(cx - 3.8, cy - 4.4, 2.6, 1.0, -0.75, alpha(hex(WHITE), 0.85));
    ink.details(false);
    glint(ink, p, cx - 3.8, cy - 4.4, 5.0, 6.5);
}

fn ginger_star(ink: &mut Ink, p: &Pose, pal: &[Rgba]) {
    let dough = hex(DOUGH);
    let hop = every(p.t + 2.0, 7.5, 0.4, p.seed + 1) * 2.0 + jiggle(p, 1.0, 12.0).abs() * 2.5;
    ink.translate(0.0, -hop);
    ink.rotate(sway(p, 0.05, 1.2));
    let (cx, cy) = (0.0, -9.6);
    chunky_star(ink, cx, cy, 7.6, 5.0, dough);
    ink.details(true);
    ink.path(&star_line(cx, cy, 7.4, 3.6), 0.8, hex(ICING));
    ink.circle(cx, cy, 1.6, pc(pal, p.seed));
    for k in 0..5 {
        let a = -PI / 2.0 + k as f32 * TAU / 5.0;
        ink.circle(cx + a.cos() * 4.6, cy + a.sin() * 4.6, 0.6, hex(ICING));
    }
    ink.details(false);
}

fn ginger_tree(ink: &mut Ink, p: &Pose, pal: &[Rgba]) {
    let dough = hex(DOUGH);
    let icing = hex(ICING);
    ink.rotate(sway(p, 0.04, 1.1) + 0.12 * jiggle(p, 1.4, 10.0));
    ink.rect(-2.2, -5.5, 4.4, 5.5, 1.2, shade(dough, 0.85));
    // three tiers, each a soft-cornered triangle like a baked edge
    tri(ink, (-10.6, -4.4), (10.6, -4.4), (0.0, -15.0), 5, dough);
    tri(ink, (-8.0, -10.6), (8.0, -10.6), (0.0, -20.0), 4, dough);
    tri(ink, (-5.6, -16.2), (5.6, -16.2), (0.0, -24.6), 4, dough);
    ink.details(true);
    // icing garlands across each tier, and sweets
    for (y, hw) in [(-7.4f32, 6.6f32), (-13.0, 4.6), (-18.4, 2.8)] {
        let pts: Vec<(f32, f32)> = (0..=6).map(|i| {
            let u = i as f32 / 6.0;
            (-hw + 2.0 * hw * u, y + (u * PI).sin() * 1.6 - u * 1.4)
        }).collect();
        ink.path(&pts, 0.75, icing);
    }
    for (k, (x, y)) in [(-3.0f32, -9.6f32), (3.4, -8.4), (-1.4, -14.6), (1.8, -19.6)].iter().enumerate() {
        ink.circle(*x, *y, 0.95, pc(pal, p.seed + k as u32));
    }
    ink.circle(0.0, -22.2, 1.0, icing);
    ink.details(false);
}

fn yule_log(ink: &mut Ink, p: &Pose) {
    let choc = hex(CHOC);
    let cream = hex(0xf1dfc2);
    ink.rotate(0.06 * jiggle(p, 1.4, 10.0));
    // a stub of a branch, cut
    ink.rect(-5.0, -16.5, 4.6, 5.0, 1.2, choc);
    ink.ell(-2.7, -16.5, 2.3, 0.9, cream);
    ink.rect(-14.0, -13.0, 25.0, 13.0, 5.5, choc);
    // the rolled end
    ink.ell(11.0, -6.5, 4.2, 6.5, cream);
    ink.details(true);
    ink.path(&spiral(11.0, -6.5, 5.6, 0.64, 2.0, 0.0, 22), 0.95, choc);
    // bark
    let bark = shade(choc, 1.45);
    for (k, y) in [-10.0f32, -6.0, -2.6].iter().enumerate() {
        let pts: Vec<(f32, f32)> = (0..=5).map(|i| {
            let x = -12.0 + i as f32 * 4.2 + if k == 1 { 1.5 } else { 0.0 };
            (x, y + ((i + k) as f32 * 1.9).sin() * 0.6)
        }).collect();
        ink.path(&pts[..if k == 1 { 5 } else { 6 }], 0.7, bark);
    }
    // a dusting of sugar along the top
    ink.path(&[(-11.5, -12.6), (-7.0, -13.0), (-1.0, -12.4), (4.0, -13.0), (9.0, -12.4)], 1.5, hex(SNOW));
    ink.details(false);
    // a sprig of holly on top
    ink.ell_rot(4.2, -14.3, 2.8, 1.3, -0.35, hex(GREEN));
    ink.ell_rot(8.6, -14.3, 2.8, 1.3, 0.35, hex(GREEN));
    berries(ink, 6.4, -14.6, 1.1);
}

// ---- bits of food pulled off bigger things

fn marshmallow(ink: &mut Ink, p: &Pose) {
    // soft: a click squashes it
    let sq = 0.25 * jiggle(p, 1.2, 12.0);
    ink.scale(1.0 + sq * 0.6, 1.0 - sq);
    ink.rect(-3.1, -5.4, 6.2, 5.4, 1.9, hex(0xfffdf8));
    ink.details(true);
    ink.ell(0.0, -4.4, 2.3, 0.7, hex(0xf3ece6));
    ink.line(-1.9, -2.8, -1.9, -1.6, 0.6, hex(WHITE));
    ink.details(false);
}

/// A chocolate chip cookie seen face on, `r` across its middle.
fn cookie(ink: &mut Ink, x: f32, y: f32, r: f32, bright: f32) {
    let c = shade(hex(0xc98a4b), bright);
    ink.circle(x, y, r, c);
    ink.details(true);
    let k = r / 5.6;
    ink.ell(x - 0.8 * k, y - 1.0 * k, r * 0.7, r * 0.6, shade(c, 1.07));
    for (dx, dy) in [(-2.4f32, -1.6f32), (1.6, -2.8), (0.6, 1.0), (-1.8, 1.8), (2.8, 0.2)] {
        ink.circle(x + dx * k, y + dy * k, 0.78 * k, hex(0x4a2a18));
    }
    ink.details(false);
}

/// One sugared gumdrop standing on (x, y).
fn gumdrop(ink: &mut Ink, p: &Pose, x: f32, y: f32, k: usize) {
    let c = hex(feast::GUMDROPS[k]);
    // domes: a round top on a flat, sugared bottom
    ink.rect(x - 3.6, y - 3.4, 7.2, 3.4, 0.9, c);
    ink.ell(x, y - 3.4, 3.6, 3.0, c);
    ink.details(true);
    ink.ell_rot(x - 1.4, y - 4.4, 1.2, 0.7, -0.5, alpha(hex(WHITE), 0.6));
    for j in 0..3 {
        let (a, b) = (hash(p.seed.wrapping_add(k as u32), j), hash(p.seed.wrapping_add(k as u32), j + 9));
        ink.circle(x - 2.2 + a * 4.4, y - 5.4 + b * 4.2, 0.35, alpha(hex(WHITE), 0.85));
    }
    ink.details(false);
}

/// A round boiled sweet off a gingerbread house, icing still on its bottom.
fn sweet(ink: &mut Ink, c: Rgba) {
    ink.ell(0.0, -0.7, 2.5, 0.9, hex(ICING));
    ink.circle(0.0, -3.2, 3.0, c);
    ink.details(true);
    ink.path(&arc(0.0, -3.2, 1.7, 1.7, 0.2, 1.9, 6), 0.5, shade(c, 0.78));
    ink.ell_rot(-1.0, -4.4, 1.0, 0.6, -0.6, alpha(hex(WHITE), 0.75));
    ink.details(false);
}

fn berry(ink: &mut Ink, p: &Pose) {
    let white = p.seed % 2 == 1;
    ink.circle(0.0, -2.6, 2.6, hex(if white { 0xf6f3e8 } else { BERRY }));
    ink.details(true);
    ink.circle(-0.9, -3.5, 0.75, alpha(hex(WHITE), 0.8));
    ink.circle(0.8, -1.5, 0.5, if white { alpha(hex(0x9aa0a8), 0.6) } else { hex(0x7a1018) });
    ink.details(false);
}

/// A snowman's nose, lying on its side.
fn carrot(ink: &mut Ink, p: &Pose) {
    let c = hex(0xee7d2a);
    ink.rotate(0.12 * jiggle(p, 1.4, 11.0));
    for (dx, dy) in [(-3.0f32, -2.6f32), (-3.4, -0.6), (-2.6, 1.2)] {
        ink.line(-6.0, -2.8, -6.0 + dx, -2.8 + dy, 1.1, hex(0x4a9a52));
    }
    ink.line(-4.6, -2.8, -3.0, -2.8, 5.2, c);
    ink.line(-3.0, -2.7, 2.6, -2.3, 4.0, c);
    ink.line(2.0, -2.2, 6.4, -1.7, 2.4, c);
    ink.line(6.0, -1.7, 8.2, -1.4, 1.2, c);
    ink.details(true);
    ink.line(-3.4, -4.8, -2.8, -3.2, 0.6, shade(c, 0.75));
    ink.line(0.2, -1.0, 0.6, -2.4, 0.6, shade(c, 0.75));
    ink.line(3.2, -3.0, 3.5, -2.0, 0.5, shade(c, 0.75));
    ink.line(-4.2, -4.4, 1.0, -3.6, 0.5, shade(c, 1.25));
    ink.details(false);
}

/// A glass of milk standing at (x, y).
fn milk(ink: &mut Ink, x: f32, y: f32) {
    ink.rect(x - 3.25, y - 14.5, 6.5, 14.5, 1.6, hex(0xfafafa));
    ink.details(true);
    ink.rect(x - 3.25, y - 14.5, 6.5, 2.8, 1.2, [0.82, 0.90, 1.0, 0.7]);
    ink.line(x - 1.85, y - 10.5, x - 1.85, y - 2.0, 0.8, alpha(hex(0xd6e0ec), 0.9));
    ink.details(false);
}

fn cocoa(ink: &mut Ink, p: &Pose) {
    let mug = hex(pick(p, &MUG));
    // steam: wavy wisps rising and fading
    ink.details(true);
    for k in 0..3 {
        let s = (p.t * 0.45 + k as f32 / 3.0).fract();
        let x0 = -3.6 + k as f32 * 3.6;
        let pts: Vec<(f32, f32)> = (0..=5).map(|j| {
            let v = j as f32 / 5.0;
            (x0 + (v * 5.0 + p.t * 1.6 + k as f32 * 2.0).sin() * 1.1, -21.0 - s * 6.0 - v * 7.0)
        }).collect();
        let a = (1.0 - s) * (s / 0.2).min(1.0) * 0.7;
        ink.path(&pts, 1.1, alpha(hex(0xd5dde7), a));
    }
    ink.details(false);
    ink.path(&arc(7.6, -9.6, 4.8, 5.0, -PI / 2.0, PI / 2.0, 10), 2.6, mug);
    ink.rect(-8.0, -18.0, 16.0, 18.0, 2.8, mug);
    ink.ell(0.0, -18.0, 8.0, 1.9, mix(mug, hex(WHITE), 0.25));
    ink.details(true);
    ink.ell(0.0, -17.9, 6.8, 1.4, hex(0x6b3b22));
    ink.details(false);
    // marshmallows bobbing; a click dunks them
    let dunk = jiggle(p, 1.5, 8.0).abs() * 1.2;
    for (k, x) in feast::MALLOWS.iter().enumerate() {
        if gone(p.taken, k) {
            continue;
        }
        let bob = 0.35 * (p.t * 1.5 + k as f32 * 2.1).sin() + dunk;
        ink.rect(x - 1.5, -20.4 + bob - if k == 1 { 0.6 } else { 0.0 }, 3.0, 2.6, 0.9, hex(0xfffdf8));
    }
    ink.details(true);
    // a snowflake on the side
    let (fx, fy) = (-0.8, -9.0);
    for k in 0..3 {
        let a = k as f32 * PI / 3.0;
        ink.line(fx - a.cos() * 3.0, fy - a.sin() * 3.0, fx + a.cos() * 3.0, fy + a.sin() * 3.0, 0.7, alpha(hex(WHITE), 0.85));
    }
    ink.line(-6.6, -16.0, -6.6, -2.5, 1.0, alpha(hex(WHITE), 0.35));
    ink.details(false);
}

fn cookie_plate(ink: &mut Ink, p: &Pose) {
    if !gone(p.taken, 3) {
        milk(ink, 12.25, -2.0);
    }
    ink.ell(0.0, -2.4, 15.5, 3.0, hex(0xf7f5f1));
    ink.details(true);
    ink.ell(0.0, -2.6, 11.5, 1.9, hex(0xe9e6e0));
    ink.details(false);
    // cookies standing up, one in front of the other; a click knocks the front one
    let knock = 0.18 * jiggle(p, 1.6, 10.0);
    if !gone(p.taken, 0) {
        cookie(ink, -4.2, -9.4, 6.4, 1.0);
    }
    if !gone(p.taken, 1) {
        ink.save();
        ink.translate(3.0, -2.0);
        ink.rotate(knock);
        cookie(ink, 0.0, -5.4, 5.6, 1.05);
        ink.restore();
    }
    // and one lying flat in front
    if !gone(p.taken, 2) {
        ink.ell(-9.0, -3.4, 4.6, 1.7, shade(hex(0xc98a4b), 0.95));
    } else if p.taken & 0b111 == 0b111 {
        // only crumbs left
        ink.details(true);
        for (x, y) in [(-6.0f32, -2.8f32), (-2.0, -2.2), (1.5, -3.0), (4.6, -2.4), (-3.6, -3.2)] {
            ink.circle(x, y, 0.5, hex(0xc98a4b));
        }
        ink.details(false);
    }
}

// ---- cosy things

fn candle(ink: &mut Ink, p: &Pose) {
    let f = flicker(p.t, p.seed) + 0.3 * jiggle(p, 1.4, 16.0).abs();
    let wax = hex(pick(p, &WAX));
    ink.rect(-5.5, -21.0, 11.0, 21.0, 1.8, wax);
    ink.ell(0.0, -21.0, 5.5, 1.5, mix(wax, hex(WHITE), 0.2));
    ink.details(true);
    // drips down the side
    for (x, len) in [(-3.6f32, 4.5f32), (-0.6, 2.4), (2.8, 6.0)] {
        ink.line(x, -20.6, x, -20.6 + len, 1.4, mix(wax, hex(WHITE), 0.15));
    }
    ink.line(-3.8, -15.0, -3.8, -3.0, 1.0, alpha(hex(WHITE), 0.3));
    ink.line(0.0, -21.2, 0.0, -23.4, 0.6, hex(DARK));
    let wob = 0.4 * (p.t * 3.1).sin();
    ink.ell(wob, -25.8 - (f - 0.9) * 3.0, 1.7, 3.0 * f, hex(0xffb347));
    ink.ell(wob * 0.6, -25.0 - (f - 0.9) * 2.0, 0.8, 1.6 * f, hex(0xfff1b0));
    ink.details(false);
    ink.glow(0.0, -25.5, 22.0 * f, hex(0xffcf73), 0.8 * f);
    ink.glow(0.0, -12.0, 12.0, hex(0xffcf73), 0.18 * f);
    // a sprig of holly at its foot
    ink.ell_rot(-3.0, -1.6, 3.2, 1.4, -0.3, hex(GREEN));
    ink.ell_rot(3.2, -1.6, 3.2, 1.4, 0.3, hex(GREEN));
    berries_left(ink, 0.0, -2.0, 1.1, p.taken);
}

fn stocking(ink: &mut Ink, p: &Pose) {
    let (body, trim) = pick(p, &SOCK);
    let (red, green) = (hex(body), hex(trim));
    ink.rotate(sway(p, 0.035, 0.9) + 0.1 * jiggle(p, 1.6, 10.0));
    // a candy cane poking out the top
    let peek = 0.8 * jiggle(p, 1.6, 10.0).abs();
    if !gone(p.taken, 0) {
        let cane = [(2.6, -26.0), (2.6, -33.0 - peek), (3.3, -34.6 - peek), (4.8, -35.0 - peek), (6.0, -34.0 - peek)];
        ink.path(&cane, 1.8, hex(0xfbf7f2));
        ink.details(true);
        ink.line(2.6, -29.0, 2.6, -30.6 - peek, 1.8, hex(BERRY));
        ink.line(3.3, -34.6 - peek, 4.8, -35.0 - peek, 1.8, hex(BERRY));
        ink.details(false);
    }
    // the boot: two fat strokes, round at heel and toe
    ink.line(0.0, -24.0, 0.0, -8.0, 10.0, red);
    ink.line(0.0, -5.0, 5.5, -5.0, 9.5, red);
    ink.details(true);
    ink.circle(-2.2, -4.4, 2.6, green);
    ink.circle(6.8, -5.0, 3.0, green);
    for y in [-17.0f32, -13.0] {
        ink.rect(-5.0, y, 10.0, 1.5, 0.0, alpha(hex(WHITE), 0.9));
    }
    ink.details(false);
    // the fluffy cuff
    ink.rect(-6.5, -30.0, 13.0, 6.5, 3.0, hex(SNOW));
    fluff(ink, -5.4, 5.4, -23.6, 1.3, hex(SNOW));
    ink.details(true);
    ink.rect(-6.0, -26.0, 12.0, 1.6, 0.8, alpha(hex(SNOW_SHADE), 0.7));
    ink.details(false);
    ink.path(&arc(-5.2, -31.2, 1.9, 2.0, 0.0, TAU, 10), 0.9, red);
}

fn mitten(ink: &mut Ink, p: &Pose) {
    let c = hex(pick(p, &MITT));
    let wave = jiggle(p, 1.8, 10.0) + every(p.t, 7.0, 1.2, p.seed) * (p.t * 8.0).sin() * 0.5;
    ink.translate(0.0, -6.0);
    ink.rotate(wave * 0.22);
    ink.translate(0.0, 6.0);
    ink.ell_rot(-6.6, -14.0, 2.8, 5.0, -0.45, c);
    ink.rect(-7.0, -25.0, 14.0, 19.0, 7.0, c);
    ink.details(true);
    let w = alpha(hex(WHITE), 0.9);
    let zig: Vec<(f32, f32)> = (0..=8).map(|i| (-6.4 + 12.8 * i as f32 / 8.0, -15.0 + if i % 2 == 0 { -1.2 } else { 1.2 })).collect();
    ink.path(&zig, 0.9, w);
    for x in [-3.5f32, 0.0, 3.5] {
        ink.circle(x, -19.6, 0.75, w);
        ink.circle(x, -10.6, 0.75, w);
    }
    ink.details(false);
    ink.rect(-7.8, -8.0, 15.6, 8.0, 1.8, hex(0xf3efe6));
    ink.details(true);
    for i in 0..7 {
        let x = -6.0 + i as f32 * 2.0;
        ink.line(x, -7.0, x, -1.0, 0.6, hex(0xd9d3c6));
    }
    ink.details(false);
}

fn knit_hat(ink: &mut Ink, p: &Pose) {
    let (c, band) = pick(p, &BEANIE);
    let (c, band) = (hex(c), hex(band));
    let bob = jiggle(p, 2.0, 9.0) * 2.0;
    ink.rotate(0.06 * jiggle(p, 1.6, 9.0));
    ink.rect(-9.0, -19.0, 18.0, 14.0, 9.0, c);
    ink.details(true);
    for (y, h) in [(-13.4f32, 2.2f32), (-9.4, 1.4)] {
        let hw = (81.0 - (y + 10.0).min(0.0).powi(2)).sqrt() - 0.2;
        ink.rect(-hw, y, hw * 2.0, h, 0.6, band);
    }
    let zig: Vec<(f32, f32)> = (0..=6).map(|i| (-5.4 + 10.8 * i as f32 / 6.0, -16.2 + if i % 2 == 0 { -0.8 } else { 0.8 })).collect();
    ink.path(&zig, 0.7, alpha(hex(WHITE), 0.8));
    ink.details(false);
    ink.rect(-10.5, -8.0, 21.0, 8.0, 3.0, shade(c, 0.9));
    ink.details(true);
    for i in 0..9 {
        let x = -8.0 + i as f32 * 2.0;
        ink.line(x, -6.8, x, -1.2, 0.7, shade(c, 0.72));
    }
    ink.details(false);
    // the pom-pom, fluffy, bouncing
    let (px, py) = (bob * 0.4, -21.2 + bob.abs() * -0.5);
    for k in 0..7 {
        let a = k as f32 * TAU / 7.0;
        ink.circle(px + a.cos() * 3.0, py + a.sin() * 3.0, 1.6, hex(SNOW));
    }
    ink.circle(px, py, 3.4, hex(SNOW));
}

fn santa_hat(ink: &mut Ink, p: &Pose) {
    let red = hex(RED);
    let sw = 0.6 * (p.t * 1.1 + hash(p.seed, 4) * 6.0).sin() + 2.0 * jiggle(p, 1.8, 9.0);
    let tip = (11.4 + sw * 0.5, -12.6 + sw * 0.4);
    tri(ink, (-8.8, -6.6), (8.8, -6.6), (1.6, -21.6), 6, red);
    let bend = (8.4, -18.4 + sw * 0.2);
    ink.line(1.4, -19.6, bend.0, bend.1, 4.8, red);
    ink.line(bend.0, bend.1, tip.0, tip.1, 3.0, red);
    ink.details(true);
    ink.path(&[(1.0, -19.0), (4.5, -18.2), (7.6, -16.0)], 0.9, shade(red, 0.75));
    ink.line(-5.0, -10.0, -3.6, -17.0, 0.8, alpha(hex(WHITE), 0.25));
    ink.details(false);
    // pom-pom on the tip
    ink.circle(tip.0 + 0.2, tip.1 + 1.6, 3.2, hex(SNOW));
    // the fluffy trim
    ink.rect(-11.0, -8.0, 22.0, 7.4, 3.6, hex(SNOW));
    fluff(ink, -9.6, 9.6, -0.9, 1.2, hex(SNOW));
    ink.details(true);
    ink.rect(-10.0, -3.6, 20.0, 1.8, 0.9, alpha(hex(SNOW_SHADE), 0.7));
    ink.details(false);
}

fn elf_hat(ink: &mut Ink, p: &Pose) {
    let g = hex(0x3a9a5b);
    let red = hex(RED);
    let bounce = jiggle(p, 1.8, 11.0);
    ink.rotate(sway(p, 0.03, 1.0) + 0.06 * bounce);
    tri(ink, (-7.8, -6.2), (7.8, -6.2), (1.5, -25.4), 7, g);
    // the curled tip, thinning as it rolls in, with a bell on the end
    let (cx, cy) = (5.0, -25.0);
    let curl: Vec<(f32, f32, f32)> = (0..=9).map(|i| {
        let u = i as f32 / 9.0;
        let a = PI + u * 1.65 * PI + bounce * 0.25 * u;
        let r = 3.5 - u * 2.2;
        (cx + a.cos() * r, cy + a.sin() * r, 2.8 - u * 1.8)
    }).collect();
    for s in curl.windows(2) {
        ink.line(s[0].0, s[0].1, s[1].0, s[1].1, s[0].2, g);
    }
    let end = curl[curl.len() - 1];
    ink.circle(end.0, end.1 + 1.2, 1.5, hex(GOLD));
    ink.details(true);
    ink.line(-3.6, -9.0, 0.6, -20.0, 0.9, alpha(hex(WHITE), 0.25));
    ink.details(false);
    ink.rect(-9.5, -8.5, 19.0, 6.6, 2.0, red);
    // little points round the brim
    for k in 0..6 {
        let x = -8.0 + k as f32 * 3.2;
        ink.circle(x, -1.6, 1.4, if k % 2 == 0 { g } else { red });
    }
    ink.details(true);
    for k in 0..5 {
        ink.circle(-6.4 + k as f32 * 3.2, -5.2, 0.7, hex(GOLD));
    }
    ink.details(false);
}

fn sweater(ink: &mut Ink, p: &Pose, pal: &[Rgba]) {
    let (body, tree) = pick(p, &JUMPER);
    let body = hex(body);
    let wool = hex(0xfaf6ee);
    ink.rotate(sway(p, 0.025, 0.8) + 0.08 * jiggle(p, 1.6, 9.0));
    for s in [-1.0f32, 1.0] {
        ink.line(s * 8.0, -21.0, s * 12.4, -6.0, 6.0, body);
        ink.line(s * 12.0, -7.2, s * 12.5, -4.6, 6.2, wool);
    }
    ink.rect(-9.5, -24.0, 19.0, 22.0, 2.5, body);
    ink.rect(-9.5, -3.6, 19.0, 3.6, 1.2, wool);
    ink.ell(0.0, -24.0, 4.4, 1.8, wool);
    ink.details(true);
    for i in 0..9 {
        let x = -8.0 + i as f32 * 2.0;
        ink.line(x, -3.0, x, -0.6, 0.6, hex(0xddd6c8));
    }
    let zig: Vec<(f32, f32)> = (0..=12).map(|i| (-9.0 + 18.0 * i as f32 / 12.0, -20.4 + if i % 2 == 0 { -0.9 } else { 0.9 })).collect();
    ink.path(&zig, 0.9, wool);
    // the big tree on the front
    tri(ink, (-6.0, -6.4), (6.0, -6.4), (0.0, -17.8), 5, hex(tree));
    ink.rect(-1.0, -6.4, 2.0, 2.0, 0.2, hex(0x6b4126));
    ink.path(&[(-2.6, -12.0), (2.2, -13.0)], 0.6, hex(GOLD));
    ink.path(&[(-4.2, -8.8), (3.8, -10.2)], 0.6, hex(GOLD));
    for (k, (x, y)) in [(-1.6f32, -14.4f32), (1.8, -11.0), (-2.6, -10.0), (2.8, -7.6), (-0.4, -8.2)].iter().enumerate() {
        let tw = 0.75 + 0.25 * (p.t * 2.0 + k as f32 * 1.7).sin();
        ink.circle(*x, *y, 0.95, mix(pc(pal, k as u32), hex(WHITE), 0.3 * (1.0 - tw)));
    }
    ink.circle(0.0, -18.2, 1.3, hex(0xf5c842));
    for (x, y) in [(-7.0f32, -15.0f32), (7.2, -13.0), (-7.4, -8.0), (7.0, -6.6), (-5.6, -11.6)] {
        ink.circle(x, y, 0.55, wool);
    }
    ink.details(false);
}

// ---- decorations

fn ornament(ink: &mut Ink, p: &Pose) {
    let c = hex(pick(p, &BAUBLE));
    ink.rotate(sway(p, 0.05, 0.9) + 0.18 * jiggle(p, 2.0, 8.0));
    ink.path(&arc(0.0, -23.0, 2.0, 2.2, 0.0, TAU, 10), 0.9, hex(GOLD));
    ink.rect(-2.8, -21.6, 5.6, 3.6, 0.8, hex(GOLD));
    ink.circle(0.0, -9.4, 9.0, c);
    ink.details(true);
    ink.line(-1.2, -21.0, -1.2, -18.6, 0.5, shade(hex(GOLD), 0.75));
    ink.line(1.2, -21.0, 1.2, -18.6, 0.5, shade(hex(GOLD), 0.75));
    let zig: Vec<(f32, f32)> = (0..=8).map(|i| (-8.4 + 16.8 * i as f32 / 8.0, -9.4 + if i % 2 == 0 { -1.1 } else { 1.1 })).collect();
    ink.path(&zig, 1.1, hex(0xfff3d0));
    for x in [-4.8f32, 0.0, 4.8] {
        ink.circle(x, -13.4, 0.75, hex(GOLD));
        ink.circle(x, -5.4, 0.75, hex(GOLD));
    }
    ink.ell_rot(-3.6, -13.4, 2.6, 1.5, -0.7, alpha(hex(WHITE), 0.6));
    ink.circle(-5.4, -10.8, 0.7, alpha(hex(WHITE), 0.7));
    ink.details(false);
    glint(ink, p, -3.6, -13.4, 6.0, 5.0);
}

fn star_ornament(ink: &mut Ink, p: &Pose) {
    let (gold, hi) = pick(p, &METAL);
    let (gold, hi) = (hex(gold), hex(hi));
    ink.rotate(sway(p, 0.05, 0.85) + 0.18 * jiggle(p, 2.0, 8.0));
    let (cx, cy) = (0.0, -9.6);
    ink.path(&arc(0.0, -25.6, 1.8, 2.0, 0.0, TAU, 10), 0.9, hex(0xc9ced6));
    ink.rect(-2.0, -23.6, 4.0, 3.0, 0.8, hex(0xc9ced6));
    chunky_star(ink, cx, cy, 8.4, 5.2, gold);
    ink.details(true);
    ink.path(&star_line(cx, cy, 6.0, 3.0), 1.0, hi);
    for k in 0..5 {
        let a = -PI / 2.0 + k as f32 * TAU / 5.0;
        ink.line(cx, cy, cx + a.cos() * 7.0, cy + a.sin() * 7.0, 0.5, alpha(shade(gold, 0.75), 0.8));
    }
    ink.details(false);
    let pulse = 0.75 + 0.25 * (p.t * 1.7).sin() + 0.5 * jiggle(p, 2.0, 8.0).abs();
    ink.glow(cx, cy, 15.0 * pulse, hex(0xffe08a), 0.45 * pulse);
    // now and then a sparkle at a point
    let g = every(p.t, 4.0, 0.8, p.seed);
    if g > 0.0 {
        let k = ((p.t / 4.0) as u32 + p.seed) % 5;
        let a = -PI / 2.0 + k as f32 * TAU / 5.0;
        let (x, y) = (cx + a.cos() * 8.4, cy + a.sin() * 8.4);
        ink.details(true);
        ink.line(x - 2.6 * g, y, x + 2.6 * g, y, 0.6, hex(WHITE));
        ink.line(x, y - 2.6 * g, x, y + 2.6 * g, 0.6, hex(WHITE));
        ink.details(false);
        ink.glow(x, y, 4.0, hex(WHITE), g);
    }
}

fn jingle_bell(ink: &mut Ink, p: &Pose) {
    let gold = hex(pick(p, &BELL));
    let shake = jiggle(p, 1.6, 22.0) + every(p.t, 5.0, 0.6, p.seed) * (p.t * 25.0).sin() * 0.4;
    ink.translate(0.0, -17.0);
    ink.rotate(shake * 0.18);
    ink.translate(0.0, 17.0);
    ink.circle(0.0, -8.4, 8.2, gold);
    ink.details(true);
    ink.line(-7.6, -11.5, 7.6, -11.5, 0.9, shade(gold, 0.8));
    ink.line(-4.8, -5.8, 4.8, -5.8, 1.5, hex(0x4a3418));
    ink.circle(-4.8, -5.8, 1.3, hex(0x4a3418));
    ink.circle(4.8, -5.8, 1.3, hex(0x4a3418));
    ink.line(0.0, -5.8, 0.0, -1.8, 1.1, hex(0x4a3418));
    ink.ell_rot(-3.4, -12.2, 2.4, 1.3, -0.6, alpha(hex(WHITE), 0.65));
    ink.details(false);
    ink.rect(-1.6, -18.2, 3.2, 2.4, 0.8, shade(gold, 0.82));
    little_bow(ink, 0.0, -18.8, 1.55, hex(RED));
    glint(ink, p, -3.4, -12.2, 5.0, 4.5);
}

fn bow(ink: &mut Ink, p: &Pose) {
    let c = hex(pick(p, &RIBBON));
    let d = shade(c, 0.72);
    let flut = 0.08 * (p.t * 1.4 + hash(p.seed, 5) * 6.0).sin() + 0.2 * jiggle(p, 1.6, 10.0);
    // tails with notched ends, fluttering
    for s in [-1.0f32, 1.0] {
        ink.save();
        ink.translate(s * 1.0, -11.0);
        ink.rotate(s * flut);
        // a tail with a swallowtail end
        ink.line(s * 0.4, 0.0, s * 5.2, 9.4, 3.4, c);
        ink.line(s * 5.2, 9.4, s * 4.0, 11.2, 2.2, c);
        ink.line(s * 5.2, 9.4, s * 7.2, 10.6, 2.2, c);
        ink.restore();
    }
    ink.ell_rot(-6.0, -13.0, 6.4, 4.2, 0.32 + flut * 0.3, c);
    ink.ell_rot(6.0, -13.0, 6.4, 4.2, -0.32 - flut * 0.3, c);
    ink.details(true);
    ink.ell_rot(-5.4, -13.2, 3.4, 1.6, 0.32, d);
    ink.ell_rot(5.4, -13.2, 3.4, 1.6, -0.32, d);
    ink.path(&arc(-6.0, -13.0, 5.2, 3.0, PI * 1.15, PI * 1.6, 5), 0.6, alpha(hex(WHITE), 0.5));
    ink.path(&arc(6.0, -13.0, 5.2, 3.0, PI * 1.4, PI * 1.85, 5), 0.6, alpha(hex(WHITE), 0.5));
    ink.details(false);
    ink.rect(-2.4, -15.8, 4.8, 5.6, 1.6, shade(c, 0.9));
}

fn holly(ink: &mut Ink, p: &Pose) {
    let g0 = hex(0x2c6e45);
    let g1 = hex(0x3d8a57);
    ink.rotate(sway(p, 0.04, 0.9) + 0.12 * jiggle(p, 1.6, 10.0));
    ink.line(0.0, 0.0, 0.0, -6.0, 1.2, hex(0x6b4126));
    holly_leaf(ink, -0.6, -5.4, 12.0, 3.6, -0.95, g0);
    holly_leaf(ink, 0.6, -5.4, 12.0, 3.6, 0.85, g1);
    berries_left(ink, 0.0, -7.6, 2.0, p.taken);
}

fn mistletoe(ink: &mut Ink, p: &Pose) {
    let (hx, hy) = (0.0, -13.5);
    ink.translate(0.0, hy);
    ink.rotate(sway(p, 0.05, 0.8) + 0.12 * jiggle(p, 1.8, 8.0));
    ink.translate(0.0, -hy);
    ink.path(&arc(0.0, -20.4, 1.8, 2.0, 0.0, TAU, 10), 0.9, hex(RED));
    ink.line(0.0, -18.4, 0.0, -15.0, 0.9, hex(RED));
    // pale leaves fanning down from the hub
    for (k, a) in [-1.15f32, -0.6, -0.12, 0.38, 0.9, 1.3].iter().enumerate() {
        let col = if k % 2 == 0 { hex(0x7ea04a) } else { hex(0x6a8c3e) };
        let (s, c) = a.sin_cos();
        let len = if k == 2 || k == 3 { 12.0 } else { 10.5 };
        ink.ell_rot(hx + s * len * 0.5, hy + c * len * 0.5, 2.0, len * 0.5, -a, col);
    }
    ink.details(true);
    for a in [-0.6f32, 0.38, 0.9] {
        let (s, c) = a.sin_cos();
        ink.line(hx + s * 2.0, hy + c * 2.0, hx + s * 9.0, hy + c * 9.0, 0.45, hex(0xa9c47a));
    }
    ink.details(false);
    // pearly berries
    let pearls: Vec<(f32, f32)> = feast::PEARLS.iter().enumerate().filter(|(k, _)| !gone(p.taken, *k)).map(|(_, s)| *s).collect();
    for &(x, y) in &pearls {
        ink.circle(x, y, 1.45, hex(0xf6f3e8));
    }
    ink.details(true);
    for &(x, y) in &pearls {
        ink.circle(x - 0.4, y - 0.4, 0.4, hex(WHITE));
        ink.circle(x + 0.3, y + 0.5, 0.35, alpha(hex(0x9aa0a8), 0.6));
    }
    ink.details(false);
    little_bow(ink, 0.0, -14.8, 1.3, hex(RED));
}

fn mini_tree(ink: &mut Ink, p: &Pose, pal: &[Rgba]) {
    let green = hex(0x2d7348);
    let burst = 1.0 - smoothstep(0.0, 2.0, p.poked.min(2.0));
    let pot = hex(pick(p, &POT));
    ink.rect(-6.0, -9.0, 12.0, 9.0, 2.0, pot);
    ink.rect(-7.2, -11.0, 14.4, 3.4, 1.2, shade(pot, 1.1));
    ink.details(true);
    ink.rect(-6.0, -6.4, 12.0, 1.6, 0.0, pc(pal, p.seed + 2));
    ink.details(false);
    let tiers = [(9.0f32, -10.6f32, -22.0f32), (7.0, -17.0, -28.0)];
    for (i, (hw, base, top)) in tiers.iter().enumerate() {
        tri(ink, (-hw, *base), (*hw, *base), (0.0, *top), 6, shade(green, 0.94 + 0.08 * i as f32));
    }
    ink.details(true);
    for (hw, base, _) in tiers.iter() {
        ink.path(&[(-hw + 0.5, base - 0.6), (-hw * 0.4, base - 1.2), (hw * 0.3, base - 0.6), (hw - 0.5, base - 1.1)], 1.6, hex(SNOW));
    }
    for (k, (x, y)) in [(-4.2f32, -13.6f32), (3.6, -14.8), (-1.0, -18.6), (2.6, -21.2), (-2.4, -23.6)].iter().enumerate() {
        ink.circle(*x, *y, 1.2, pc(pal, k as u32 + p.seed));
    }
    ink.details(false);
    for k in 0..4u32 {
        let (x, y) = [(0.6f32, -15.6f32), (-3.2, -20.4), (4.6, -12.4), (0.8, -25.0)][k as usize];
        let tw = 0.55 + 0.45 * (p.t * (1.3 + hash(p.seed, 100 + k)) + k as f32 * 1.7).sin() + burst * 0.6;
        ink.glow(x, y, 4.5 + 2.0 * burst, pc(pal, k + 1), 0.6 * tw);
    }
    let pulse = 0.8 + 0.2 * (p.t * 1.8).sin() + 0.4 * burst;
    chunky_star(ink, 0.0, -28.4, 2.4, 1.5, hex(0xf5c842));
    ink.glow(0.0, -28.4, 9.0 * pulse, hex(0xffe08a), 0.6 * pulse);
}

fn angel(ink: &mut Ink, p: &Pose) {
    let gown = hex(0xfbf8f1);
    let wing = hex(0xeef0f6);
    let hair = hex(0xe9c46a);
    let flap = 0.08 * (p.t * 1.3).sin() + 0.3 * jiggle(p, 2.0, 7.0) - p.act.up * (0.25 + 0.3 * (p.act.t * 15.0).sin());
    for s in [-1.0f32, 1.0] {
        ink.ell_rot(s * 6.2, -17.5, 4.0, 7.6, s * (0.65 + flap), wing);
    }
    ink.details(true);
    for s in [-1.0f32, 1.0] {
        for k in 0..3 {
            let off = k as f32 * 1.6;
            ink.line(s * (4.0 + off), -18.0 + off * 0.4, s * (7.0 + off), -12.6 + off, 0.5, hex(0xc9cfdc));
        }
    }
    ink.details(false);
    tri(ink, (-8.0, -0.2), (8.0, -0.2), (0.0, -26.0), 8, gown);
    ink.details(true);
    ink.path(&[(-7.4, -1.6), (-3.8, -0.6), (0.0, -0.4), (3.8, -0.6), (7.4, -1.6)], 0.9, hex(GOLD));
    ink.line(-2.6, -17.8, 2.6, -17.8, 0.8, hex(GOLD));
    ink.details(false);
    for s in if p.act.bare { &[][..] } else { &[-1.0f32, 1.0][..] } {
        // hands together, or up to its mouth, or thrown wide
        let (hx, hy) = (lerp(lerp(0.9, 1.3, p.act.arm), 8.0, p.act.ext), lerp(lerp(-13.8, -18.6, p.act.arm), -22.0, p.act.ext));
        ink.line(s * 2.6, -18.4, s * hx, hy, 2.4, gown);
        if p.act.on {
            ink.circle(s * hx, hy, 1.1, hex(SKIN));
        }
    }
    if !p.act.on && !p.act.bare {
        ink.circle(0.0, -13.4, 1.3, hex(SKIN));
    }
    ink.ell(0.0, -24.4, 4.2, 3.4, hair);
    ink.circle(0.0, -23.2, 3.5, hex(SKIN));
    ink.details(true);
    ink.ell(0.0, -26.0, 3.4, 1.4, hair);
    for x in [-1.3f32, 1.3] {
        ink.path(&arc(x, -23.4, 0.7, 0.5, 0.2, PI - 0.2, 4), 0.45, hex(DARK));
        ink.circle(x * 1.5, -22.0, 0.7, alpha(hex(0xf08a8a), 0.5));
    }
    ink.details(false);
    let pulse = 0.8 + 0.2 * (p.t * 1.5).sin();
    let halo = -29.4 - 1.6 * p.act.ext;
    let tip = 1.0 + 1.6 * p.act.ext * (p.act.t * 9.0).sin().abs();
    ink.path(&arc(0.0, halo, 3.4, tip, 0.0, TAU, 14), 1.0, hex(0xf5c842));
    ink.glow(0.0, halo, (8.0 + 8.0 * p.act.ext) * pulse, hex(0xffe08a), 0.55 * pulse);
    ink.glow(0.0, -14.0, 18.0, hex(0xfff3c4), 0.18 * pulse);
}

// ---- toys and winter things

fn nutcracker(ink: &mut Ink, p: &Pose) {
    let red = hex(pick(p, &COAT));
    let black = hex(0x23232b);
    let white = hex(0xf2f0ea);
    let chomp = if p.act.on { p.act.open * 3.4 } else { jiggle(p, 1.6, 14.0).abs() * 1.6 + every(p.t, 6.0, 0.5, p.seed) * 0.8 };
    // a stiff, knees-up march when it's walking
    let (fa, fb) = strides(p);
    for (x, st) in [(-2.2f32, fa), (2.2, fb)] {
        let lift = st.max(0.0) * 2.0;
        let fx = x + st * 1.6;
        ink.line(x, -10.5, fx, -3.6 - lift, 3.2, white);
        ink.rect(fx - 2.1, -3.4 - lift, 4.4, 3.4, 1.0, black);
    }
    ink.translate(0.0, walk_bob(p, 1.0));
    for (s, st) in [(-1.0f32, fb), (1.0, fa)] {
        if p.act.bare || s > 0.0 && p.act.arm.max(p.act.up) > 0.0 {
            continue;
        }
        let hand = (s * 6.7 + st * 1.8, -12.0);
        ink.line(s * 6.7, -19.8, hand.0, hand.1, 2.6, red);
        ink.circle(hand.0, hand.1 + 0.4, 1.3, hex(SKIN));
    }
    ink.rect(-5.5, -21.5, 11.0, 11.0, 1.5, red);
    ink.details(true);
    ink.rect(-5.5, -12.4, 11.0, 1.8, 0.0, black);
    ink.rect(-1.2, -12.6, 2.4, 2.2, 0.4, hex(GOLD));
    for y in [-19.4f32, -17.0, -14.6] {
        ink.circle(0.0, y, 0.7, hex(GOLD));
        ink.line(-3.6, y, -1.4, y, 0.5, hex(GOLD));
        ink.line(1.4, y, 3.6, y, 0.5, hex(GOLD));
    }
    ink.details(false);
    for s in [-1.0f32, 1.0] {
        ink.ell(s * 5.6, -21.0, 2.0, 1.1, hex(GOLD));
    }
    // the square face and its jaw
    ink.rect(-4.2, -29.6, 8.4, 7.6, 1.2, hex(SKIN));
    ink.rect(-4.2, -23.4 + chomp, 8.4, 2.8, 0.8, white);
    ink.details(true);
    ink.line(-2.0, -23.4 + chomp * 0.5, 2.0, -23.4 + chomp * 0.5, 0.7 + chomp * 0.6, hex(DARK));
    for s in [-1.0f32, 1.0] {
        ink.rect(s * 4.2 - if s < 0.0 { 0.0 } else { 1.4 }, -28.4, 1.4, 5.0, 0.4, white);
        if p.act.joy {
            happy_eye(ink, s * 1.8, -26.6, 1.0, hex(DARK));
        } else if p.blink {
            ink.line(s * 1.8 - 0.6, -26.8, s * 1.8 + 0.6, -26.8, 0.5, hex(DARK));
        } else {
            ink.circle(s * 1.8, -26.8, 0.7, hex(DARK));
        }
        ink.line(s * 1.0, -28.2, s * 2.6, -28.6, 0.6, hex(DARK));
        ink.circle(s * 2.6, -25.0, 0.8, alpha(hex(0xe05050), 0.6));
    }
    ink.circle(0.0, -25.4, 0.8, shade(hex(SKIN), 0.85));
    ink.details(false);
    // the tall hat with its plume, blown off a moment by a good crack
    ink.save();
    ink.translate(0.0, -p.act.ext);
    ink.rotate(p.act.ext * 0.05);
    ink.ell(0.0, -38.6, 1.5, 2.2, red);
    ink.rect(-4.6, -37.0, 9.2, 7.8, 1.0, black);
    ink.details(true);
    ink.rect(-4.6, -31.4, 9.2, 1.4, 0.0, hex(GOLD));
    ink.circle(0.0, -34.4, 1.2, hex(GOLD));
    ink.details(false);
    ink.restore();
    // his right arm: feeding himself, or a smart salute
    if p.act.arm.max(p.act.up) > 0.0 && !p.act.bare {
        if let Some(h) = crate::decor::hand_xf(Deco::Nutcracker, p, false) {
            let (x, y) = (h.x, h.y - walk_bob(p, 1.0));
            feast::bent(ink, (6.2, -19.8), (x, y), 9.0, -1.0, 2.6, red);
            ink.circle(x, y, 1.4, hex(SKIN));
        }
    }
}

fn rocking_horse(ink: &mut Ink, p: &Pose) {
    let horse = hex(0xf2e6d8);
    let red = hex(RED);
    let wood = hex(0x8a4f2a);
    let rock = 0.06 * (p.t * 1.6).sin() + 0.22 * jiggle(p, 3.0, 4.5) + p.act.ext;
    // it rolls along its rockers as it tips
    let r = 34.0;
    ink.translate(r * rock, -r);
    ink.rotate(rock);
    ink.translate(0.0, r);
    for (fx, rx, c) in [(-5.0f32, -6.2f32, shade(wood, 0.8)), (5.0, 6.4, shade(wood, 0.8))] {
        ink.line(fx, -11.0, rx, -0.9, 1.8, c);
    }
    ink.path(&arc(0.0, -r, r, r, PI / 2.0 - 0.45, PI / 2.0 + 0.45, 10), 2.2, wood);
    for (fx, rx) in [(-7.0f32, -9.4f32), (7.0, 9.8)] {
        ink.line(fx, -11.0, rx, -1.5, 2.0, wood);
    }
    ink.path(&[(-9.2, -13.6), (-12.4, -10.6), (-13.0, -6.4)], 2.2, red);
    ink.ell(0.0, -13.0, 9.5, 4.6, horse);
    ink.line(6.4, -15.0, 9.4, -22.0, 4.4, horse);
    ink.save();
    p.act.nod(ink, 11.6, -22.4);
    ink.ell_rot(9.8, -26.0, 0.9, 1.8, -0.2, horse);
    ink.ell_rot(11.6, -22.4, 4.2, 2.6, 0.5, horse);
    ink.restore();
    ink.path(&[(5.4, -16.6), (7.0, -21.0), (8.6, -25.0)], 1.8, red);
    ink.rect(-3.6, -17.8, 7.2, 3.2, 1.2, red);
    ink.details(true);
    ink.line(-3.6, -16.0, 3.6, -16.0, 0.6, hex(GOLD));
    for (x, y) in [(-5.0f32, -12.0f32), (-1.6, -11.0), (2.6, -12.4), (-3.4, -14.6)] {
        ink.circle(x, y, 0.9, alpha(hex(0x9a8e86), 0.45));
    }
    p.act.nod(ink, 11.6, -22.4);
    ink.path(&[(9.4, -23.6), (12.0, -21.0), (14.2, -20.8)], 0.6, hex(GOLD));
    if p.act.joy {
        happy_eye(ink, 11.0, -23.4, 0.9, hex(DARK));
    } else {
        ink.circle(11.0, -23.4, 0.65, hex(DARK));
    }
    ink.circle(14.6, -20.4, 0.4, hex(DARK));
    ink.details(false);
}

fn drum(ink: &mut Ink, p: &Pose) {
    let (red, rim) = pick(p, &DRUM);
    let (red, rim) = (hex(red), hex(rim));
    let wood = hex(0xc69a5a);
    let tap = jiggle(p, 2.4, 12.0).abs();
    ink.ell(0.0, -2.6, 10.5, 2.6, rim);
    ink.rect(-10.5, -14.0, 21.0, 11.4, 0.5, red);
    ink.ell(0.0, -14.0, 10.5, 2.8, rim);
    ink.details(true);
    ink.ell(0.0, -14.3, 9.4, 2.0, hex(0xf6ead2));
    let zig: Vec<(f32, f32)> = (0..=8).map(|i| (-9.6 + 19.2 * i as f32 / 8.0, if i % 2 == 0 { -11.0 } else { -4.6 })).collect();
    ink.path(&zig, 0.8, hex(GOLD));
    ink.line(-8.0, -12.0, -8.0, -4.0, 0.9, alpha(hex(WHITE), 0.3));
    ink.details(false);
    // the sticks, crossed on the head; a click sets them drumming
    let (l, r2) = (tap * 3.0 * (p.poked * 12.0).sin().max(0.0), tap * 3.0 * (-(p.poked * 12.0).sin()).max(0.0));
    ink.line(-8.0, -21.0 - l, 4.6, -14.8, 1.3, wood);
    ink.circle(-8.0, -21.0 - l, 1.5, hex(0xf6ead2));
    ink.line(8.0, -21.0 - r2, -4.6, -14.8, 1.3, wood);
    ink.circle(8.0, -21.0 - r2, 1.5, hex(0xf6ead2));
}

fn jack_in_box(ink: &mut Ink, p: &Pose, pal: &[Rgba]) {
    let boing = jiggle(p, 3.0, 9.0);
    let air = if p.air { p.climb } else { 0.0 };
    let ext = (7.0 + 0.6 * (p.t * 2.2).sin() + 4.0 * boing - 2.5 * air.max(0.0) + 4.0 * (-air).max(0.0) - 2.5 * p.crouch).max(2.0) + p.act.ext;
    let top = -16.0 - ext;
    let lean = 0.05 * (p.t * 1.6).sin() + 0.1 * boing - 0.25 * air;
    // the lid, open behind
    ink.save();
    ink.translate(-9.0, -16.0);
    // (it shuts while he's down there eating)
    ink.rotate(-2.0 * (1.0 - p.act.up));
    let boxc = hex(pick(p, &JACK));
    ink.rect(0.0, -1.8, 18.0, 1.8, 0.5, shade(boxc, 0.85));
    ink.restore();
    ink.save();
    ink.translate(0.0, -16.0);
    ink.rotate(lean);
    ink.translate(0.0, 16.0);
    ink.xf = ink.xf.then(&crate::decor::grown(Deco::JackInBox, p));
    let spring: Vec<(f32, f32)> = (0..=8).map(|i| {
        let u = i as f32 / 8.0;
        (if i % 2 == 0 { -2.4 } else { 2.4 }, -16.0 - ext * u)
    }).collect();
    ink.path(&spring, 1.0, hex(0xb8bec8));
    // ruff, head and hat, squeezed small to fit back in
    ink.translate(0.0, top);
    ink.scale(1.0, 1.0 - 0.7 * p.act.up);
    ink.translate(0.0, -top);
    let ruff = pc(pal, p.seed + 1);
    for k in 0..5 {
        ink.circle(-4.0 + k as f32 * 2.0, top - 0.4, 1.4, if k % 2 == 0 { ruff } else { hex(WHITE) });
    }
    let hy = top - 5.2;
    tri(ink, (-3.8, hy - 3.0), (3.8, hy - 3.0), (1.6, hy - 11.0), 4, pc(pal, p.seed + 2));
    ink.circle(1.6, hy - 11.4, 1.4, hex(SNOW));
    ink.circle(0.0, hy, 4.6, hex(SKIN));
    ink.details(true);
    for s in [-1.0f32, 1.0] {
        if p.act.joy {
            happy_eye(ink, s * 1.7, hy - 1.2, 1.0, hex(DARK));
        } else if p.blink {
            ink.line(s * 1.7 - 0.6, hy - 1.2, s * 1.7 + 0.6, hy - 1.2, 0.5, hex(DARK));
        } else {
            ink.circle(s * 1.7, hy - 1.2, 0.7, hex(DARK));
        }
        ink.circle(s * 2.9, hy + 1.2, 0.9, alpha(hex(0xf08a8a), 0.6));
    }
    ink.path(&arc(0.0, hy + 0.8, 2.4, 1.8, 0.25, PI - 0.25, 6), 0.6, hex(DARK));
    ink.details(false);
    ink.circle(0.0, hy + 0.2, 1.1, hex(BERRY));
    ink.restore();
    // the box, panels and a crank
    let c = boxc;
    ink.line(9.0, -9.0, 12.0, -9.0, 1.0, hex(IRON));
    let ca = p.t * 1.5 + boing * 4.0;
    ink.line(12.0, -9.0, 12.0 + ca.cos() * 2.6, -9.0 + ca.sin() * 2.6, 1.0, hex(IRON));
    ink.circle(12.0 + ca.cos() * 2.6, -9.0 + ca.sin() * 2.6, 1.1, hex(BERRY));
    ink.rect(-9.0, -16.0, 18.0, 16.0, 1.2, c);
    ink.details(true);
    ink.rect(-6.6, -13.6, 13.2, 11.2, 1.0, mix(c, hex(WHITE), 0.3));
    chunky_star(ink, 0.0, -8.0, 3.4, 2.2, hex(0xf5c842));
    ink.details(false);
}

fn spinning_top(ink: &mut Ink, p: &Pose, pal: &[Rgba]) {
    let wood = hex(pick(p, &TOP));
    // it wobbles round its point as it spins; a click gives it a hard spin
    let boost = (1.0 - smoothstep(0.0, 3.0, p.poked.min(3.0))).max(p.moving * 0.6);
    let tilt = (0.05 + 0.08 * boost) * (p.t * (1.7 + boost * 3.0)).sin() + 0.12 * p.moving;
    ink.rotate(tilt);
    tri(ink, (-8.6, -9.8), (8.6, -9.8), (0.0, -0.2), 5, wood);
    ink.ell(0.0, -11.5, 10.0, 5.2, wood);
    ink.rect(-1.5, -21.0, 3.0, 6.0, 1.0, shade(wood, 0.8));
    ink.circle(0.0, -21.0, 1.9, shade(wood, 0.8));
    ink.details(true);
    // painted bands sweeping round
    let spin = p.t * (2.0 + 6.0 * boost) + 30.0 * smoothstep(0.0, 3.0, p.poked.min(3.0));
    for k in 0..6 {
        let th = spin + k as f32 * TAU / 6.0;
        let face = th.sin();
        if face <= 0.05 {
            continue;
        }
        let x = th.cos() * 8.6;
        let e = 5.2 * (1.0 - (x / 10.0).powi(2)).max(0.0).sqrt() * 0.85;
        ink.line(x, -11.5 - e, x * 0.92, -11.5 + e, 1.8 * face, pc(pal, k as u32 + p.seed));
    }
    ink.line(-9.8, -11.5, 9.8, -11.5, 1.0, hex(GOLD));
    ink.ell(0.0, -15.2, 4.6, 1.4, shade(wood, 1.12));
    ink.ell_rot(-5.0, -14.0, 2.6, 1.0, -0.2, alpha(hex(WHITE), 0.45));
    ink.details(false);
}

fn sled(ink: &mut Ink, p: &Pose) {
    let red = hex(pick(p, &SLED));
    let wood = hex(WOOD);
    ink.rotate(0.05 * jiggle(p, 1.6, 9.0));
    let runner = |dx: f32, dy: f32| -> Vec<(f32, f32)> {
        let mut v = vec![(-15.0 + dx, -2.2 + dy)];
        v.extend(arc(10.5 + dx, -6.5 + dy, 4.3, 4.3, PI / 2.0, -PI * 0.85, 10));
        v
    };
    ink.path(&runner(1.6, -1.4), 1.5, shade(red, 0.72));
    for x in [-11.0f32, -3.0, 5.0] {
        ink.line(x, -9.0, x, -2.2, 1.1, red);
    }
    ink.rect(-14.5, -10.6, 22.0, 2.8, 1.0, wood);
    ink.details(true);
    ink.line(-13.5, -9.2, 6.5, -9.2, 0.5, shade(wood, 0.75));
    ink.details(false);
    ink.path(&runner(0.0, 0.0), 1.6, red);
    ink.path(&[(7.0, -9.4), (12.0, -6.4), (15.6, -2.6), (17.0, -0.6), (14.6, -0.4)], 0.7, hex(0xc9a777));
    cap(ink, -5.0, -10.8, 7.0, 1.3);
}

fn skates(ink: &mut Ink, p: &Pose) {
    let lift = jiggle(p, 1.4, 12.0).abs() * 1.5;
    for (k, dx, dy) in [(0, -4.6f32, -1.2f32), (1, 3.0, 0.0)] {
        let near = k == 1;
        let k2 = if near { 1.0 } else { 0.84 };
        let boot = shade(hex(pick(p, &SKATE)), k2);
        let steel = shade(hex(0xc6ccd6), k2);
        ink.save();
        ink.translate(dx, dy - if near { lift } else { 0.0 });
        ink.path(&[(-6.4, -1.2), (7.0, -1.2), (8.6, -2.6), (8.2, -4.0)], 1.1, steel);
        ink.rect(-5.2, -3.6, 2.0, 2.4, 0.4, steel);
        ink.rect(3.6, -3.6, 2.0, 2.4, 0.4, steel);
        ink.rect(-6.4, -5.4, 13.6, 2.2, 1.0, shade(hex(0x3b3030), k2));
        ink.rect(-6.4, -19.6, 6.8, 14.6, 1.2, boot);
        ink.rect(-6.2, -10.4, 13.4, 5.4, 2.4, boot);
        ink.line(0.2, -12.0, 4.6, -9.2, 3.4, boot);
        ink.rect(-6.9, -21.0, 7.6, 2.4, 1.0, boot);
        ink.details(true);
        let lace: Vec<(f32, f32)> = (0..=6).map(|i| {
            let u = i as f32 / 6.0;
            (0.4 + u * 3.6 + if i % 2 == 0 { -0.8 } else { 0.8 }, -18.0 + u * 8.0)
        }).collect();
        ink.path(&lace, 0.5, shade(hex(0xa9a4a0), k2));
        ink.details(false);
        ink.circle(1.0, -19.6, 1.5, shade(hex(BERRY), k2));
        ink.restore();
    }
}

fn shovel(ink: &mut Ink, p: &Pose) {
    let blue = hex(pick(p, &SCOOP));
    ink.rotate(0.14 + sway(p, 0.015, 0.7) + 0.08 * jiggle(p, 1.8, 8.0));
    ink.line(0.0, -13.0, 0.0, -37.0, 2.5, hex(WOOD));
    let grip = hex(IRON);
    ink.path(&[(0.0, -37.0), (-3.2, -37.6), (-3.2, -41.6), (3.2, -41.6), (3.2, -37.6), (0.0, -37.0)], 1.8, grip);
    ink.rect(-1.6, -16.5, 3.2, 4.2, 0.6, hex(0xc9ced6));
    ink.rect(-8.5, -13.5, 17.0, 13.0, 1.5, blue);
    ink.details(true);
    for x in [-4.2f32, 0.0, 4.2] {
        ink.line(x, -12.0, x, -3.6, 0.7, shade(blue, 0.78));
    }
    ink.rect(-8.5, -2.2, 17.0, 2.2, 0.8, hex(0xd8dde4));
    ink.details(false);
    cap(ink, 0.0, -13.2, 7.6, 1.6);
}

fn snowballs(ink: &mut Ink, p: &Pose) {
    let snow = hex(SNOW);
    let shade_c = alpha(hex(SNOW_SHADE), 0.75);
    let wob = 0.25 * jiggle(p, 2.5, 8.0);
    let r = 5.6;
    for x in [-5.6f32, 5.6] {
        ink.circle(x, -r, r, snow);
    }
    ink.details(true);
    for x in [-5.6f32, 5.6] {
        ink.ell(x + 0.8, -r + 2.4, 3.6, 2.0, shade_c);
    }
    ink.details(false);
    ink.save();
    ink.translate(0.0, -10.0);
    ink.rotate(wob);
    ink.translate(0.0, 10.0);
    ink.circle(0.0, -15.3, r, snow);
    ink.details(true);
    ink.ell(0.8, -15.3 + 2.4, 3.6, 2.0, shade_c);
    ink.details(false);
    ink.restore();
    // a sparkle hops from ball to ball
    let g = every(p.t, 3.0, 0.7, p.seed);
    if g > 0.0 {
        let k = ((p.t / 3.0) as u32 + p.seed) % 3;
        let (x, y) = [(-7.4f32, -7.6f32), (3.8, -8.0), (-1.8, -17.6)][k as usize];
        ink.glow(x, y, 3.5, hex(WHITE), g);
    }
}

// ---- the twelve days

fn partridge(ink: &mut Ink, p: &Pose) {
    let g0 = hex(0x3d8a57);
    let g1 = hex(0x2f7a4a);
    let fruit = hex(0xd8c64a);
    let bark = hex(0x7a4a2a);
    if p.act.part != 1 {
        ink.rotate(sway(p, 0.02, 0.8));
        ink.line(0.0, 0.0, 0.0, -21.0, 3.2, bark);
        ink.line(0.0, -13.0, -5.0, -17.6, 1.5, bark);
        for (k, (x, y, r)) in [(0.0f32, -29.0f32, 9.0f32), (-6.6, -25.0, 6.0), (6.6, -25.0, 6.0), (-3.8, -34.0, 5.4), (3.8, -34.0, 5.4)].iter().enumerate() {
            ink.circle(*x, *y, *r, if k % 2 == 0 { g0 } else { g1 });
        }
        ink.details(true);
        for (x, y) in [(-6.0f32, -27.0f32), (5.0, -33.0), (-2.6, -35.4), (1.0, -26.0)] {
            ink.ell_rot(x, y, 1.6, 0.8, 0.5, shade(g0, 0.8));
        }
        ink.details(false);
        // big pears hanging below the leaves, swinging a little
        let swing = 0.07 * (p.t * 1.2).sin() + 0.15 * jiggle(p, 2.0, 7.0);
        for (k, (x, y, s)) in feast::PEARS.iter().enumerate() {
            if gone(p.taken, k) {
                continue;
            }
            ink.save();
            ink.translate(*x, *y);
            ink.rotate(if k == 1 { -swing } else { swing });
            pear(ink, 0.0, 11.0 * s, *s, fruit);
            ink.restore();
        }
    }
    if p.act.part == 2 {
        return;
    }
    // the partridge, round and perched on top, bobbing and blinking
    ink.xf = ink.xf.then(&crate::decor::grown(Deco::Partridge, p));
    let bob = if p.act.on { 0.0 } else { every(p.t, 5.0, 0.8, p.seed) + jiggle(p, 1.4, 12.0).abs() * 1.5 };
    let puff = 1.0 + p.act.ext;
    let (bx, by) = (1.4, -40.0);
    let k = 1.25;
    ink.line(bx - 3.6 * k, by - 0.6 * k, bx - 6.8 * k, by - 3.0 * k, 2.4 * k, hex(0x8c6038));
    ink.ell(bx, by - 3.8 * k * (puff - 1.0), 4.6 * k * puff, 3.8 * k * puff, hex(0xa07048));
    if p.act.up > 0.02 {
        let beat = p.act.up * (1.1 + 0.7 * (p.act.t * 24.0).sin());
        ink.ell_rot(bx - 4.0 * k, by - 3.4 * k, 4.6 * k, 1.9 * k, beat, hex(0x8c6038));
    }
    let (hx, hy) = (bx + 3.6 * k + p.act.hx, by - 3.2 * k + bob * 0.6 + p.act.hy - 3.0 * p.act.ext);
    let turned = |ink: &mut Ink| {
        ink.translate(hx, hy);
        ink.rotate(p.act.hr);
        ink.translate(-hx, -hy);
    };
    ink.save();
    turned(ink);
    ink.circle(hx, hy, 2.5 * k, hex(0xc8743a));
    let o = p.act.open;
    ink.line(hx + 2.3 * k, hy + 0.3 - 0.4 * o, hx + 3.6 * k, hy + 0.8 - 1.6 * o, (1.0 - 0.2 * o) * k, hex(0x6b4a2a));
    if o > 0.05 {
        ink.line(hx + 2.2 * k, hy + 1.1, hx + 3.3 * k, hy + 1.2 + 1.0 * o, 0.8 * k, hex(0x6b4a2a));
    }
    ink.restore();
    for fx in [-1.2f32, 1.4] {
        ink.line(bx + fx, by + 3.4 * k, bx + fx, by + 4.8 * k, 0.6, hex(0x6b4a2a));
    }
    ink.details(true);
    ink.ell(bx + 1.4 * k, by + 1.0 * k, 2.6 * k, 2.2 * k, hex(0xbdb5a8));
    for j in 0..3 {
        let x = bx - 2.6 * k + j as f32 * 1.5 * k;
        ink.line(x, by - 1.4 * k, x + 0.9 * k, by + 0.9 * k, 0.55, hex(0x6b4a2a));
    }
    turned(ink);
    if p.act.joy {
        happy_eye(ink, hx + 1.0 * k, hy - 0.5, 1.0, hex(DARK));
    } else if p.blink {
        ink.line(hx + 0.4, hy - 0.5, hx + 1.6, hy - 0.5, 0.5, hex(DARK));
    } else {
        ink.circle(hx + 1.0 * k, hy - 0.5, 0.6 * k, hex(DARK));
    }
    ink.details(false);
}

fn doves(ink: &mut Ink, p: &Pose) {
    let col = hex(0xcdc3cb);
    let nuzzle = if p.act.on { p.act.ext } else { every(p.t, 6.0, 2.0, p.seed) + jiggle(p, 2.4, 3.0).abs() };
    let sharing = if p.act.meal.is_some() { smoothstep(0.0, 0.3, p.act.t) * (1.0 - smoothstep(1.45, 1.8, p.act.t)) } else { 0.0 };
    for s in [-1.0f32, 1.0] {
        let x = s * 6.5;
        let c = if s < 0.0 { col } else { shade(col, 0.95) };
        ink.line(x + s * 4.6, -6.8, x + s * 8.4, -9.0, 2.6, shade(c, 0.88));
        for fx in [-1.2f32, 1.2] {
            ink.line(x + fx, -2.4, x + fx + 0.2, -0.4, 0.7, hex(0xd77a7a));
        }
        ink.ell(x, -6.2, 6.0, 4.6, c);
        // sharing something: back from it, and in for a peck in turn
        let peck = if s < 0.0 { p.act.hx } else { p.act.hy };
        let back = sharing * (3.8 - 2.6 * peck);
        let (hx, hy) = (x - s * (3.6 + nuzzle * 0.7 - back), -11.4 + nuzzle * 0.9 + 0.8 * peck);
        ink.circle(hx, hy, 3.0, c);
        ink.line(hx - s * 2.8, hy + 0.3, hx - s * 4.0, hy + 0.8, 1.0, hex(0x6b4a3a));
        if p.air {
            // wings up for the hop
            ink.ell_rot(x + s * 2.2, -10.4, 4.4, 2.0, s * (0.9 + 0.3 * p.climb + if p.act.on { 0.5 * (p.act.t * 24.0).sin() } else { 0.0 }), shade(c, 0.86));
        }
        ink.details(true);
        if !p.air {
            ink.ell_rot(x + s * 1.4, -6.8, 4.0, 2.4, s * 0.25, shade(c, 0.86));
        }
        for k in 0..3 {
            ink.line(hx + s * 1.6, hy + 1.4 + k as f32 * 0.7, hx + s * 2.8, hy + 1.6 + k as f32 * 0.7, 0.4, hex(0x3a3238));
        }
        ink.ell(x - s * 1.0, -4.6, 3.0, 1.8, alpha(hex(0xe9c9c4), 0.6));
        if p.act.joy {
            happy_eye(ink, hx - s * 1.1, hy - 0.5, 0.9, hex(DARK));
        } else if p.blink || nuzzle > 0.6 {
            ink.line(hx - s * 1.6, hy - 0.5, hx - s * 0.6, hy - 0.5, 0.45, hex(DARK));
        } else {
            ink.circle(hx - s * 1.1, hy - 0.5, 0.55, hex(DARK));
        }
        ink.details(false);
    }
    // a heart floats up when they're clicked
    if p.poked < 2.4 {
        let u = p.poked / 2.4;
        let (x, y, k) = (0.0, -16.0 - u * 10.0, 1.0 - u);
        let c = alpha(hex(0xe0485a), k);
        ink.details(true);
        heart(ink, x, y, 1.2, c);
        ink.details(false);
    }
}

fn rings(ink: &mut Ink, p: &Pose) {
    let gold = hex(BRASS);
    let hi = hex(0xfff0b0);
    let set = [(-7.6f32, -7.1f32, 6.0f32), (7.6, -7.1, 6.0), (0.0, -9.0, 6.5), (-3.8, -17.0, 5.5), (3.8, -17.0, 5.5)];
    let bounce = jiggle(p, 1.6, 12.0);
    for (k, (x, y, r)) in set.iter().enumerate() {
        let dy = if k >= 3 { bounce * 1.2 } else { 0.0 };
        ink.path(&arc(*x, y + dy, *r, *r, 0.0, TAU, 14), 2.2, gold);
    }
    ink.details(true);
    for (k, (x, y, r)) in set.iter().enumerate() {
        let dy = if k >= 3 { bounce * 1.2 } else { 0.0 };
        ink.path(&arc(*x, y + dy, *r, *r, PI * 1.05, PI * 1.45, 4), 0.7, hi);
    }
    ink.circle(0.0, -15.5, 1.3, hex(0xd0304a));
    ink.circle(-0.4, -15.9, 0.4, alpha(hex(WHITE), 0.8));
    ink.details(false);
    let g = every(p.t, 3.2, 0.8, p.seed);
    if g > 0.0 {
        let k = ((p.t / 3.2) as u32 + p.seed) as usize % set.len();
        let (x, y, r) = set[k];
        ink.glow(x - r * 0.6, y - r * 0.6, 4.0, hex(WHITE), g);
    }
}

/// A swallowed lump on its way down a neck (the last point's the head): `g` 0..1.
fn swallow(ink: &mut Ink, neck: &[(f32, f32)], g: f32, r: f32, col: Rgba) {
    if g > 0.0 && g < 1.0 {
        let u = (1.0 - g) * (neck.len() - 1) as f32;
        let i = (u as usize).min(neck.len() - 2);
        let f = u - i as f32;
        ink.circle(lerp(neck[i].0, neck[i + 1].0, f), lerp(neck[i].1, neck[i + 1].1, f), r * (0.6 + 0.4 * (g * PI).sin()), col);
    }
}

fn goose(ink: &mut Ink, p: &Pose) {
    let white = hex(0xf7f5ef);
    let orange = hex(0xf0932b);
    let egg = hex(0xf2c14e);
    // now and then it dips its head to admire the egg
    let dip = if p.act.on { 0.0 } else { every(p.t, 6.5, 1.6, p.seed) + jiggle(p, 1.6, 8.0).abs() };
    // a waddle: feet slap along, the body rocks from side to side
    let (fa, fb) = strides(p);
    if p.act.part == 2 {
        golden_egg(ink, p, egg, dip);
        return;
    }
    ink.save();
    ink.xf = ink.xf.then(&crate::decor::grown(Deco::Goose, p));
    for (x, st) in [(-6.0f32, fa), (-2.2, fb)] {
        let (fx, lift) = (x + st * 1.8, st.max(0.0) * 1.2);
        ink.line(x, -3.4, fx - 0.2, -0.5 - lift, 1.2, orange);
        ink.line(fx - 0.2, -0.5 - lift, fx + 1.6, -0.4 - lift, 1.0, orange);
    }
    ink.xf = ink.xf.then(&crate::decor::goose_rock(p));
    ink.ell_rot(-12.0, -10.2, 3.0, 1.6, -0.5, white);
    ink.ell(-4.5, -8.0, 8.0, 5.6, white);
    let a = &p.act;
    let (hx, hy) = (2.4 + dip * 1.8 + a.hx, -21.4 + dip * 3.0 + a.hy);
    let neck = [(0.0, -11.0), (1.6 + a.hx * 0.3, -15.5 + a.hy * 0.3), (1.4 + dip * 0.8 + a.hx * 0.7, -19.0 + dip * 1.6 + a.hy * 0.75), (hx - 0.6, hy + 0.6)];
    ink.path(&neck, 3.6, white);
    swallow(ink, &neck, a.gulp, 2.9, white);
    if a.up > 0.02 {
        // wings out and beating
        let beat = a.up * (0.9 + 0.45 * (a.t * 21.0).sin());
        ink.ell_rot(-8.0, -13.0 - 3.0 * a.up, 7.0, 2.8, beat, shade(white, 0.92));
    }
    ink.ell(hx, hy, 3.0, 2.5, white);
    ink.save();
    ink.translate(hx, hy);
    ink.rotate(a.hr);
    if a.open > 0.05 {
        ink.ell_rot(3.3, -0.2 - 0.6 * a.open, 2.2, 0.8, 0.1 - 0.35 * a.open, orange);
        ink.ell_rot(3.0, 1.0 + 0.7 * a.open, 1.9, 0.7, 0.2 + 0.4 * a.open, shade(orange, 0.85));
    } else {
        ink.ell_rot(3.2, 0.5 + dip * 0.4, 2.2, 1.0, 0.15 + dip * 0.3, orange);
    }
    ink.restore();
    ink.details(true);
    ink.ell_rot(-5.6, -8.6, 5.2, 3.0, -0.12, hex(0xe4e2dc));
    for k in 0..3 {
        let x = -9.0 + k as f32 * 2.2;
        ink.line(x, -8.0, x + 2.4, -6.6, 0.45, hex(0xc9c6be));
    }
    if p.act.joy {
        happy_eye(ink, hx + 0.9, hy - 0.6, 0.9, hex(DARK));
    } else if p.blink {
        ink.line(hx + 0.4, hy - 0.6, hx + 1.4, hy - 0.6, 0.45, hex(DARK));
    } else {
        ink.circle(hx + 0.9, hy - 0.6, 0.55, hex(DARK));
    }
    ink.details(false);
    // the golden egg, glowing (it's the goose that grows, not the egg)
    ink.restore();
    if p.act.part == 1 {
        return;
    }
    ink.xf = ink.xf.then(&crate::decor::goose_rock(p));
    golden_egg(ink, p, egg, dip);
}

fn golden_egg(ink: &mut Ink, p: &Pose, egg: Rgba, dip: f32) {
    ink.ell(9.6, -7.0, 5.0, 6.6, egg);
    ink.details(true);
    ink.ell_rot(7.8, -10.0, 1.4, 2.6, 0.3, alpha(hex(WHITE), 0.7));
    ink.details(false);
    let pulse = 0.75 + 0.25 * (p.t * 1.6).sin() + 0.4 * dip;
    ink.glow(9.6, -7.0, 14.0 * pulse, hex(0xffe08a), 0.45 * pulse);
    glint(ink, p, 7.8, -10.0, 4.5, 3.5);
}

fn swan(ink: &mut Ink, p: &Pose) {
    let white = hex(0xfbfaf6);
    let orange = hex(0xf0802b);
    let bob = 0.4 * (p.t * 1.1).sin() + jiggle(p, 1.8, 9.0) * 1.2;
    ink.details(true);
    ink.ell(0.0, -0.6, 13.0, 1.6, [0.70, 0.84, 0.96, 0.55]);
    ink.details(false);
    ink.translate(0.0, -bob * 0.3);
    ink.ell_rot(-10.4, -9.0, 3.4, 1.8, -0.6, white);
    ink.ell(-1.5, -6.5, 10.0, 5.6, white);
    ink.ell_rot(-3.0, -10.0, 7.5, 4.0, -0.25, white);
    let nod = bob * 0.5;
    let a = &p.act;
    let bend = |x: f32, y: f32, k: f32| (x + a.hx * k, y + (a.hy + nod) * k);
    let neck = [bend(6.0, -9.0, 0.0), bend(8.0, -13.0, 0.05), bend(7.6, -17.5, 0.2), bend(5.4, -21.0, 0.4), bend(5.6, -24.0, 0.75), bend(7.4, -25.4, 1.0)];
    ink.path(&neck, 3.0, white);
    swallow(ink, &neck, a.gulp, 2.5, white);
    if a.up > 0.02 {
        // wings arched up like a heart behind her
        ink.ell_rot(-6.0, -13.0 - 3.0 * a.up, 7.0, 3.4, 0.55 * a.up + 0.08 * (a.t * 7.0).sin() * a.up, shade(white, 0.95));
        ink.ell_rot(-3.0, -13.0 - 4.0 * a.up, 7.0, 3.4, 0.85 * a.up, white);
    }
    let (hx, hy) = bend(8.6, -25.2, 1.0);
    ink.save();
    ink.translate(hx, hy);
    ink.rotate(a.hr);
    ink.translate(-hx, -hy);
    ink.ell(hx, hy, 2.6, 2.0, white);
    if a.open > 0.05 {
        ink.ell_rot(hx + 2.9, hy + 0.4 - 0.4 * a.open, 2.4, 0.75, 0.3 - 0.3 * a.open, orange);
        ink.ell_rot(hx + 2.5, hy + 1.3 + 0.5 * a.open, 2.0, 0.65, 0.45 + 0.35 * a.open, shade(orange, 0.85));
    } else {
        ink.ell_rot(hx + 2.8, hy + 0.8, 2.4, 0.95, 0.35, orange);
    }
    ink.details(true);
    ink.circle(hx + 1.4, hy + 0.2, 1.0, hex(0x2a2a2a));
    if p.act.joy {
        happy_eye(ink, hx + 0.2, hy - 0.6, 0.8, hex(DARK));
    } else if !p.blink {
        ink.circle(hx + 0.4, hy - 0.6, 0.5, hex(DARK));
    }
    ink.restore();
    for k in 0..4 {
        let x = -8.0 + k as f32 * 2.6;
        ink.path(&[(x, -11.0), (x + 1.6, -9.6), (x + 3.2, -10.4)], 0.5, hex(0xd8dbe2));
    }
    ink.details(false);
}

fn piper(ink: &mut Ink, p: &Pose) {
    let (coat, scarf) = pick(p, &PIPER);
    let (coat, scarf) = (hex(coat), hex(scarf));
    let skin = hex(SKIN);
    // swaying to the tune, faster once clicked
    let quick = 1.0 - smoothstep(0.0, 4.0, p.poked.min(4.0));
    let (fa, fb) = strides(p);
    for (x, st) in [(-4.6f32, fa), (0.6, fb)] {
        ink.rect(x + st * 1.8, -3.0 - st.max(0.0) * 1.4, 4.0, 3.0, 1.2, hex(0x3b2a20));
    }
    ink.translate(0.0, walk_bob(p, 1.0));
    ink.rotate(0.05 * (p.t * (2.4 + 2.0 * quick)).sin() * (1.0 - 0.5 * p.moving));
    ink.rect(-5.6, -20.0, 11.2, 17.5, 4.0, coat);
    ink.details(true);
    for y in [-15.0f32, -11.0, -7.0] {
        ink.circle(0.0, y, 0.6, shade(coat, 0.7));
    }
    ink.details(false);
    ink.circle(0.0, -24.0, 4.2, skin);
    ink.rect(-4.6, -30.0, 9.2, 6.0, 4.4, scarf);
    ink.rect(-4.9, -26.4, 9.8, 2.0, 1.0, shade(scarf, 0.85));
    ink.circle(0.0, -30.8, 1.8, hex(SNOW));
    ink.rect(-4.6, -20.8, 9.2, 2.6, 1.2, scarf);
    ink.line(-2.4, -19.2, -3.0, -13.0, 2.0, scarf);
    ink.details(true);
    ink.path(&arc(-1.4, -23.4, 0.7, 0.5, PI + 0.2, TAU - 0.2, 4), 0.45, hex(DARK));
    ink.path(&arc(1.2, -23.4, 0.7, 0.5, PI + 0.2, TAU - 0.2, 4), 0.45, hex(DARK));
    ink.circle(-2.4, -21.8, 0.9, alpha(hex(0xf08a8a), 0.6));
    ink.circle(1.9, -21.6, 1.3, alpha(hex(0xf08a8a), 0.6));
    ink.details(false);
    if p.act.bare {
        return;
    }
    // the pipe at the lips, both hands on it
    // (hanging down in one of them, while he eats out of the other)
    let down = p.act.ext;
    let (a, b) = ((lerp(2.8, 6.4, down), lerp(-22.0, -15.0, down)), (lerp(12.0, 9.8, down), lerp(-18.0, -6.0, down)));
    let along = |u: f32| (lerp(a.0, b.0, u), lerp(a.1, b.1, u));
    ink.line(a.0, a.1, b.0, b.1, 1.4, hex(0xc69a5a));
    ink.circle(b.0 + 0.2, b.1 + 0.1, 1.2, hex(0xc69a5a));
    let (h1, h2) = (along(0.36), along(lerp(0.7, 0.2, down)));
    let m = p.act.arm;
    let h1 = (lerp(h1.0, 3.4, m), lerp(h1.1, -20.0, m));
    ink.line(2.8, -17.0, h2.0 - 0.2, h2.1 + 0.2, 2.6, coat);
    ink.line(lerp(-2.0, -1.0, m), -18.0 + 1.2 * m, h1.0 - 0.2, h1.1 + 0.2, 2.6, coat);
    ink.circle(h1.0, h1.1, 1.2, skin);
    ink.circle(h2.0, h2.1, 1.2, skin);
    ink.details(true);
    for k in 0..3 {
        let u = 0.62 + k as f32 * 0.1;
        let (x, y) = along(u);
        ink.circle(x, y - 0.3 * (1.0 - down), 0.35, hex(DARK));
    }
    ink.details(false);
    // notes drift up from the end of the pipe
    for k in 0..2 {
        let s = (p.t * (0.5 + 0.4 * quick) + k as f32 * 0.5).fract();
        let a = (1.0 - s) * (s / 0.15).min(1.0) * if p.act.on { 0.0 } else { 1.0 };
        ink.details(true);
        note(ink, 13.0 + s * 3.0 + (s * 9.0).sin() * 1.2, -21.0 - s * 12.0, 0.9, alpha(hex(0xd29b2a), a));
        ink.details(false);
    }
}

fn drummer(ink: &mut Ink, p: &Pose) {
    let red = hex(RED);
    let blue = hex(0x2446a8);
    let white = hex(0xf2f0ea);
    let skin = hex(SKIN);
    let quick = 1.0 - smoothstep(0.0, 4.0, p.poked.min(4.0));
    // (eating, he stops; then it's a solo)
    let solo = smoothstep(1.75, 1.95, p.act.t) * (1.0 - smoothstep(2.95, 3.05, p.act.t));
    let (beat, loud) = if p.act.meal.is_some() { (p.act.t * 5.5, solo * 1.7) } else { (p.t * (2.2 + 3.0 * quick), 1.0) };
    let lift_l = (beat * TAU).sin().max(0.0) * loud;
    let lift_r = (-(beat * TAU).sin()).max(0.0) * loud;
    let bounce = (lift_l + lift_r) * 0.3;
    let (fa, fb) = strides(p);
    for (x, st) in [(-2.2f32, fa), (2.2, fb)] {
        let lift = st.max(0.0) * 1.8;
        let fx = x + st * 1.5;
        ink.line(x, -7.6, fx, -3.2 - lift, 3.2, white);
        ink.rect(fx - 2.0, -3.0 - lift, 4.2, 3.0, 1.0, hex(0x23232b));
    }
    ink.translate(0.0, -bounce * 0.4 + walk_bob(p, 1.0));
    ink.rect(-5.4, -20.5, 10.8, 13.0, 2.0, red);
    ink.details(true);
    ink.line(-4.6, -19.6, 4.0, -9.0, 0.9, white);
    ink.line(4.6, -19.6, -4.0, -9.0, 0.9, white);
    ink.details(false);
    ink.save();
    p.act.nod(ink, 0.0, -24.5);
    ink.circle(0.0, -24.5, 4.0, skin);
    let hat = p.act.ext;
    ink.rect(-4.0, -33.6 - hat, 8.0, 6.4, 1.0, blue);
    ink.line(-4.6, -27.4 - hat, 4.6, -27.4 - hat, 1.0, hex(0x23232b));
    ink.details(true);
    ink.circle(0.0, -30.4 - hat, 1.2, hex(GOLD));
    for s in [-1.0f32, 1.0] {
        if p.act.joy {
            happy_eye(ink, s * 1.5, -24.4, 0.9, hex(DARK));
        } else if p.blink {
            ink.line(s * 1.5 - 0.5, -24.6, s * 1.5 + 0.5, -24.6, 0.45, hex(DARK));
        } else {
            ink.circle(s * 1.5, -24.6, 0.6, hex(DARK));
        }
        ink.circle(s * 2.5, -23.0, 0.8, alpha(hex(0xf08a8a), 0.6));
    }
    ink.path(&arc(0.0, -23.2, 1.2, 0.8, 0.3, PI - 0.3, 4), 0.45, hex(DARK));
    ink.details(false);
    ink.restore();
    // the drum hung in front
    ink.ell(0.0, -8.4, 6.6, 1.8, white);
    ink.rect(-6.6, -15.0, 13.2, 6.6, 0.5, hex(BRASS));
    ink.ell(0.0, -15.0, 6.6, 1.8, white);
    ink.details(true);
    let zig: Vec<(f32, f32)> = (0..=6).map(|i| (-6.0 + 12.0 * i as f32 / 6.0, if i % 2 == 0 { -13.4 } else { -9.8 })).collect();
    ink.path(&zig, 0.6, red);
    ink.details(false);
    if p.act.bare {
        return;
    }
    // arms and sticks, beating in turn
    for (s, lift) in [(-1.0f32, lift_l), (1.0, lift_r)] {
        let (hx, hy) = (s * 3.4, -17.6 - lift * 2.4);
        let tip = (hx - s * 2.6, hy + 1.8 - lift * 1.6);
        // food held between the ends of both, like chopsticks; or both thrown up for
        // the last crash
        let (m, u) = (p.act.arm, p.act.up);
        let to = |a: f32, b: f32, c: f32| lerp(lerp(a, b, m), c, u);
        let (hx, hy) = (to(hx, s * 5.6, s * 7.4), to(hy, -18.4, -25.0));
        let tip = (to(tip.0, s * 2.0, s * 6.0), to(tip.1, -21.2, -31.0));
        ink.line(s * 4.8, -19.4, hx, hy, 2.4, red);
        ink.circle(hx, hy, 1.1, skin);
        ink.line(hx, hy, tip.0, tip.1, 0.9, hex(0xc69a5a));
    }
}

fn big_pear(ink: &mut Ink, p: &Pose) {
    ink.rotate(sway(p, 0.035, 0.9) + 0.12 * jiggle(p, 1.8, 9.0));
    pear(ink, 0.0, 0.0, 2.15, hex(pick(p, &PEAR)));
    leaf(ink, 1.2, -23.2, 7.4, -0.45, hex(GREEN));
    glint(ink, p, -3.2, -11.0, 5.0, 6.0);
}


// ---- the last ten: more sweets and cosy things, and a few that get about

fn gumdrops(ink: &mut Ink, p: &Pose) {
    let bounce = jiggle(p, 1.6, 12.0).abs() * 2.2;
    // a little pile: three on the bottom, two on those, one on top (fewer once some
    // have been taken)
    // (whatever's put in their places holds up the rest)
    let mut drops = feast::drops(p.taken & !p.filled);
    let top = drops.iter().map(|d| d.1).fold(0.0, f32::min);
    drops.retain(|d| !gone(p.taken, d.2));
    for (x, y, k) in drops {
        gumdrop(ink, p, x, if y == top && y < 0.0 { y - bounce } else { y }, k);
    }
    if top < 0.0 {
        glint(ink, p, -1.0, top - 4.2, 4.0, 4.0);
    }
}

fn snow_fort(ink: &mut Ink, p: &Pose) {
    let snow = hex(SNOW);
    let seam = alpha(hex(SNOW_SHADE), 0.95);
    // a flag on the middle tower, flapping
    let flap = (p.t * 3.2).sin() * 0.8 + jiggle(p, 1.6, 10.0) * 1.5;
    ink.line(0.0, -17.0, 0.0, -28.5, 0.9, hex(WOOD));
    tri(ink, (0.3, -28.6), (0.3, -23.6), (7.8, -26.4 + flap), 3, hex(SET_RED));
    ink.rect(-16.0, -12.0, 32.0, 12.0, 1.5, snow);
    for x in [-16.0f32, -4.0, 8.0] {
        ink.rect(x, -17.0, 8.0, 5.6, 1.4, snow);
    }
    ink.details(true);
    ink.line(-15.6, -6.0, 15.6, -6.0, 0.6, seam);
    ink.line(-15.6, -12.0, 15.6, -12.0, 0.6, seam);
    for x in [-8.0f32, 0.0, 8.0] {
        ink.line(x, -11.6, x, -6.4, 0.6, seam);
    }
    for x in [-12.0f32, -4.0, 4.0, 12.0] {
        ink.line(x, -5.6, x, -0.4, 0.6, seam);
    }
    for x in [-12.0f32, 0.0, 12.0] {
        ink.ell(x, -14.6, 2.6, 0.9, alpha(hex(SNOW_SHADE), 0.5));
    }
    ink.details(false);
    // a stack of snowballs ready at the front
    for (x, y) in [(10.6f32, -2.2f32), (14.8, -2.2), (12.7, -5.8)] {
        ink.circle(x, y, 2.2, snow);
        ink.details(true);
        ink.path(&arc(x, y, 2.2, 2.2, 0.2, PI - 0.2, 5), 0.5, hex(SNOW_SHADE));
        ink.details(false);
    }
}

fn train(ink: &mut Ink, p: &Pose) {
    let body = hex(pick(p, &TRAIN));
    let black = hex(0x2b2f38);
    let chug = (p.phase * TAU * 2.0).sin() * 0.4 * p.moving;
    // smoke: more of it on the move, a big puff when clicked
    let puff = 0.6 + 0.6 * p.moving + jiggle(p, 2.0, 3.0).abs() * 1.5;
    crate::decor::puffs(ink, 5.5, -19.5, p.t * (1.0 + p.moving), 4, 16.0, 2.2, hex(0xe6eaef), puff.min(1.6));
    // wheels, turning with the distance travelled
    let roll = p.phase * TAU * 1.4;
    for (x, r) in [(-10.0f32, 3.0f32), (-3.2, 2.6), (3.6, 2.6)] {
        ink.circle(x, -r, r, hex(BERRY));
        ink.details(true);
        ink.line(x - roll.cos() * r * 0.7, -r - roll.sin() * r * 0.7, x + roll.cos() * r * 0.7, -r + roll.sin() * r * 0.7, 0.6, hex(0x8a1c22));
        ink.circle(x, -r, 0.7, hex(0xe8d7c4));
        ink.details(false);
    }
    ink.translate(0.0, chug);
    ink.line(-10.0, -3.0, 3.6, -2.6, 0.9, hex(0xb8bec8));
    // the cowcatcher, the boiler and its stack, the cab
    tri(ink, (7.0, -6.2), (7.0, -0.8), (11.8, -0.8), 3, black);
    ink.rect(-5.0, -11.6, 12.6, 6.6, 3.2, body);
    ink.rect(3.6, -16.4, 3.4, 5.4, 0.6, black);
    ink.rect(2.8, -18.0, 5.0, 2.0, 0.8, black);
    ink.circle(-0.6, -12.0, 1.4, hex(GOLD));
    ink.rect(-14.0, -16.0, 9.6, 11.0, 1.2, body);
    ink.rect(-15.0, -17.8, 11.6, 2.4, 1.0, black);
    ink.rect(-14.4, -6.0, 22.2, 2.2, 0.6, black);
    ink.details(true);
    ink.rect(-12.2, -14.0, 5.6, 4.0, 0.6, hex(WARM));
    ink.line(-5.0, -8.2, 7.6, -8.2, 0.6, hex(GOLD));
    ink.circle(8.2, -8.6, 1.0, hex(0xfff1b0));
    ink.details(false);
    ink.glow(9.6, -8.6, 6.0, hex(0xffe08a), 0.5);
}

/// Ornament-sized alarm clock: red while it counts days, blue with a dark dial while it
/// counts the hours of Christmas Eve. On Christmas morning the number becomes a star.
fn countdown(ink: &mut Ink, p: &Pose) {
    use crate::advent::Left;
    let left = crate::advent::countdown();
    let (body, dial, digits) = match left {
        Left::Days(_) => (RED, 0xfff2d2, DARK),
        Left::Hours(_) => (0x2f7fd6, 0x10264f, 0xffe08a),
        Left::Christmas => (RED, 0x154736, DARK),
    };
    let ring = if p.poked < 1.5 { (p.poked * 48.0).sin() * (-2.5 * p.poked).exp() } else { 0.0 };
    for side in [-1.0, 1.0] {
        ink.line(side * 4.0, -4.0, side * 5.5, -1.0, 1.8, hex(BRASS));
        ink.save();
        ink.translate(side * 5.3, -18.0);
        ink.rotate(side * 0.65 + ring * 0.55);
        ink.ell(0.0, 0.0, 4.0, 2.7, hex(GOLD));
        ink.details(true);
        ink.line(-1.6, -1.1, 0.0, -1.5, 0.85, hex(0xffedb1));
        ink.details(false);
        ink.restore();
    }
    ink.circle(0.0, -10.0, 9.0, hex(body));
    ink.details(true);
    ink.circle(0.0, -10.0, 7.25, hex(dial));
    if left == Left::Christmas {
        let pulse = 0.35 * (p.t * 3.0).sin();
        chunky_star(ink, 0.0, -9.8, 4.5 + pulse, 2.6, hex(BRASS));
        ink.circle(-0.8, -10.7, 0.9, hex(0xfff7af));
    } else if let Left::Days(count) | Left::Hours(count) = left {
        let n = if count >= 100 { 3 } else if count >= 10 { 2 } else { 1 };
        let width = match n { 3 => 2.6, 2 => 3.9, _ => 5.0 };
        let height = match n { 3 => 6.0, 2 => 7.5, _ => 9.0 };
        let spacing = width + if n == 3 { 1.55 } else { 2.1 };
        for i in 0..n {
            let digit = (count / 10u32.pow(i) % 10) as usize;
            let x = ((n - 1) as f32 * 0.5 - i as f32) * spacing;
            clock_digit(ink, digit, x, width, height, hex(digits));
        }
    }
    ink.details(false);
}

/// Rounded strokes on a 2 by 4 grid, anchored at the centre of the dial.
fn clock_digit(ink: &mut Ink, digit: usize, x: f32, w: f32, h: f32, col: Rgba) {
    const PATHS: [&[u8]; 10] = [
        b"0004242000", b"011014", b"0020210424", b"00202212222404",
        b"0002222024", b"200002222404", b"200004242202", b"002014",
        b"00202404000222", b"2420000222",
    ];
    let point = |a: u8, b: u8| (x + (a - b'0') as f32 * w * 0.5 - w * 0.5, -10.0 + ((b - b'0') as f32 - 2.0) * h * 0.25);
    for pair in PATHS[digit].windows(4).step_by(2) {
        let (ax, ay) = point(pair[0], pair[1]);
        let (bx, by) = point(pair[2], pair[3]);
        ink.line(ax, ay, bx, by, h * 0.18, col);
    }
}

fn music_box(ink: &mut Ink, p: &Pose) {
    let wood = hex(pick(p, &MUSIC_BOX));
    let gold = hex(GOLD);
    // the dancer turns slowly, faster for a while after a click
    let quick = 1.0 - smoothstep(0.0, 4.0, p.poked.min(4.0));
    let spin = p.t * (1.2 + 3.0 * quick) + 8.0 * quick;
    // the open lid, behind
    ink.save();
    ink.translate(-9.0, -10.0);
    ink.rotate(-1.75);
    ink.rect(0.0, -1.6, 18.0, 1.6, 0.6, shade(wood, 0.85));
    ink.restore();
    // the key on the side
    let key = p.t * 1.5;
    ink.line(9.0, -5.0, 11.2, -5.0, 0.9, gold);
    ink.ell_rot(12.2, -5.0, 1.2, 2.2 * key.cos().abs().max(0.25), 0.0, gold);
    ink.rect(-9.0, -10.0, 18.0, 10.0, 1.2, wood);
    ink.details(true);
    ink.rect(-9.0, -10.0, 18.0, 1.4, 0.0, gold);
    ink.rect(-6.5, -7.0, 13.0, 5.0, 0.8, shade(wood, 0.8));
    ink.circle(0.0, -4.5, 1.0, gold);
    ink.details(false);
    // the dancer on her pedestal: drawn squeezed to turn
    ink.rect(-1.4, -12.6, 2.8, 2.6, 0.6, gold);
    ink.save();
    ink.translate(0.0, -12.6);
    let face = spin.cos();
    ink.scale(1.25 * face.abs().max(0.45), 1.25);
    let pink = hex(0xf2a8bf);
    ink.line(0.0, 0.0, 0.0, -5.0, 0.8, hex(0xf6d6c6));
    ink.line(0.0, -2.6, if face > 0.0 { 2.6 } else { -2.6 }, -4.6, 0.7, hex(0xf6d6c6));
    ink.ell(0.0, -5.4, 4.2, 1.2, pink);
    ink.rect(-1.2, -9.6, 2.4, 4.4, 1.0, pink);
    ink.circle(0.0, -11.4, 1.6, hex(SKIN));
    ink.circle(0.0, -12.8, 0.9, hex(0x6b4126));
    ink.path(&[(-1.0, -9.0), (-2.6, -11.6), (-1.2, -13.6)], 0.6, hex(SKIN));
    ink.path(&[(1.0, -9.0), (2.6, -11.6), (1.2, -13.6)], 0.6, hex(SKIN));
    ink.restore();
    // a note now and then
    let s = (p.t * (0.35 + 0.4 * quick)).fract();
    if s < 0.6 {
        let u = s / 0.6;
        ink.details(true);
        note(ink, 6.0 + u * 3.0, -14.0 - u * 10.0, 0.85, alpha(hex(0xd29b2a), (1.0 - u) * (u / 0.15).min(1.0)));
        ink.details(false);
    }
}

fn fox(ink: &mut Ink, p: &Pose) {
    let fur = hex(0xe07a32);
    let dark = hex(0x3b2418);
    let white = hex(0xfbf6ee);
    let scarf = hex(pick(p, &SCARF));
    let bob = walk_bob(p, 1.2);
    let still = 1.0 - p.moving;
    let foot = |ink: &mut Ink, x: f32, y: f32, near: bool| {
        ink.ell(x + 0.6, y - 0.6, 1.5, 0.9, if near { dark } else { shade(dark, 0.8) });
    };
    // a trot: back legs then front
    walk_legs_at(ink, p, -5.0, -7.0, 1.6, 7.0, 1.7, 3.2, dark, shade(dark, 0.8), &foot, 0.0);
    walk_legs_at(ink, p, 4.6, -7.0, 1.6, 7.0, 1.7, 3.2, dark, shade(dark, 0.8), &foot, 0.5);
    ink.translate(0.0, bob);
    // the big tail, swishing
    let swish = 0.15 * (p.t * (1.6 + 4.0 * p.moving)).sin() + 0.4 * jiggle(p, 1.8, 9.0) + p.act.ext * (0.25 + 0.4 * (p.act.t * 17.0).sin());
    ink.save();
    ink.translate(-7.0, -9.5);
    ink.rotate(-0.35 + swish);
    ink.ell(-5.6, 0.0, 6.4, 3.0, fur);
    ink.details(true);
    ink.ell(-10.0, 0.0, 2.2, 2.0, white);
    ink.details(false);
    ink.restore();
    ink.ell(0.0, -9.6, 8.0, 4.6, fur);
    let look = p.look * 0.08 + 0.12 * every(p.t, 5.5, 1.2, p.seed) * still;
    ink.save();
    ink.translate(7.6, -14.2);
    ink.rotate(look);
    p.act.nod(ink, 0.0, 0.0);
    ink.ell_rot(-1.8, -3.6, 1.3, 2.6, -0.25, fur);
    ink.ell_rot(1.4, -3.8, 1.3, 2.6, 0.25, fur);
    ink.circle(0.0, 0.0, 3.8, fur);
    ink.ell(3.4, 1.0, 2.8, 1.6, white);
    ink.details(true);
    ink.ell_rot(-1.8, -4.6, 0.7, 1.2, -0.25, dark);
    ink.ell_rot(1.4, -4.8, 0.7, 1.2, 0.25, dark);
    ink.ell(-1.4, 1.6, 1.6, 1.2, white);
    if p.act.joy {
        happy_eye(ink, 1.4, -0.8, 1.1, hex(DARK));
    } else if p.blink {
        ink.line(0.6, -0.8, 2.0, -0.8, 0.5, hex(DARK));
    } else {
        ink.circle(1.4, -0.8, 0.7, hex(DARK));
    }
    ink.details(false);
    ink.circle(6.0, 0.8, 0.9, dark);
    ink.restore();
    ink.details(true);
    ink.ell(3.6, -8.2, 3.6, 2.4, white);
    ink.details(false);
    // the scarf round its neck, its end streaming out behind on the move
    let stream = p.moving * 0.9 + 0.2 + 0.15 * (p.t * 5.0).sin() * p.moving;
    ink.line(4.6, -12.4, 4.6 - 3.6, -12.0 + 3.6 * (1.0 - stream) - stream * 0.6, 1.8, scarf);
    ink.rect(3.0, -14.0, 4.6, 2.8, 1.2, scarf);
}

/// Two legs walking from hips at (`x`, `hip_y`), offset in the stride by `lag` of a
/// cycle (for four-legged walkers).
#[allow(clippy::too_many_arguments)]
fn walk_legs_at(ink: &mut Ink, p: &Pose, x: f32, hip_y: f32, spread: f32, len: f32, w: f32, stride: f32, col: Rgba, far: Rgba, foot: &dyn Fn(&mut Ink, f32, f32, bool), lag: f32) {
    for near in [false, true] {
        let a = (p.phase + lag) * TAU + if near { 0.0 } else { PI };
        let (mut fx, mut lift) = (a.sin() * stride * p.moving, a.cos().max(0.0) * len * 0.25 * p.moving);
        if p.air {
            fx = if near { stride * 0.6 } else { -stride * 0.5 };
            lift = len * 0.25;
        }
        let hx = x + if near { spread * 0.5 } else { -spread * 0.5 };
        ink.line(hx, hip_y, hx + fx, -lift - w * 0.3, w, if near { col } else { far });
        foot(ink, hx + fx, -lift, near);
    }
    let _ = len;
}

fn presents(ink: &mut Ink, p: &Pose) {
    let [a, b, c, rib] = pick(p, &WRAPS);
    let rib = hex(rib);
    let hop = jiggle(p, 1.6, 11.0).abs() * 2.6;
    let boxes = [(-11.0f32, -10.0f32, 22.0f32, 10.0f32, a, 0.0f32), (-8.0, -18.0, 15.0, 8.0, b, -0.06), (-4.6, -24.0 - hop, 8.6, 6.0, c, 0.08)];
    for (x, y, w, h, col, tilt) in boxes {
        ink.save();
        ink.translate(x + w * 0.5, y + h);
        ink.rotate(tilt);
        ink.rect(-w * 0.5, -h, w, h, 1.0, hex(col));
        ink.details(true);
        ink.rect(-1.1, -h, 2.2, h, 0.0, rib);
        ink.rect(-w * 0.5, -h * 0.55 - 1.0, w, 2.0, 0.0, rib);
        ink.line(-w * 0.5 + 1.2, -h + 1.4, -w * 0.5 + 1.2, -1.4, 0.8, alpha(hex(WHITE), 0.3));
        ink.details(false);
        ink.restore();
    }
    little_bow(ink, -0.3, -24.0 - hop, 1.2, rib);
    glint(ink, p, -6.0, -8.0, 5.0, 5.0);
}

fn fireplace(ink: &mut Ink, p: &Pose) {
    let brick = hex(0xa8452f);
    let wood = hex(0x6b4126);
    let soot = hex(0x2a1810);
    let f = flicker(p.t, p.seed) + 0.35 * jiggle(p, 2.0, 14.0).abs();
    ink.rect(-17.0, -26.0, 34.0, 26.0, 1.0, brick);
    ink.details(true);
    for (k, y) in [-22.0f32, -18.0, -14.0, -10.0, -6.0, -2.0].iter().enumerate() {
        ink.line(-16.6, *y, 16.6, *y, 0.5, shade(brick, 0.78));
        let off = if k % 2 == 0 { 0.0 } else { 3.0 };
        for i in 0..6 {
            let x = -15.0 + off + i as f32 * 6.0;
            if x < 16.0 {
                ink.line(x, y - 4.0, x, *y, 0.5, shade(brick, 0.78));
            }
        }
    }
    // the hearth: dark inside, logs and a crackling fire
    ink.rect(-10.0, -17.0, 20.0, 17.0, 7.0, soot);
    ink.line(-6.0, -2.0, 6.0, -3.2, 2.2, hex(0x7a4a2a));
    ink.line(-5.0, -3.4, 5.6, -1.6, 2.2, hex(0x8c5530));
    for (k, (x, h)) in [(-3.4f32, 6.0f32), (0.4, 8.6), (3.6, 5.6)].iter().enumerate() {
        let w = 0.4 * (p.t * (5.0 + k as f32) + k as f32 * 2.0).sin();
        ink.ell(x + w, -3.0 - h * 0.5 * f, 2.2, h * 0.5 * f, hex(0xf08a24));
        ink.ell(x + w * 0.6, -3.0 - h * 0.32 * f, 1.1, h * 0.3 * f, hex(0xffe08a));
    }
    // sparks drift up
    let s = (p.t * 0.6 + hash(p.seed, 5)).fract();
    ink.circle(1.5 * (s * 9.0).sin(), -8.0 - s * 8.0, 0.4, alpha(hex(0xffc35a), 1.0 - s));
    ink.details(false);
    ink.glow(0.0, -6.0, 26.0 * f, hex(0xffb050), 0.7 * f);
    ink.rect(-19.5, -28.6, 39.0, 3.4, 1.0, wood);
    // garland along the mantel
    ink.details(true);
    let g: Vec<(f32, f32)> = (0..=10).map(|i| (-18.5 + 37.0 * i as f32 / 10.0, -28.8 + if i % 2 == 0 { 0.0 } else { -0.8 })).collect();
    ink.path(&g, 1.6, hex(0x2f7a4a));
    for i in 0..5 {
        ink.circle(-14.0 + i as f32 * 7.0, -28.6, 0.7, hex(BERRY));
    }
    ink.details(false);
    // two stockings hung from the mantel, each with its own outline over the bricks
    for (x, col) in [(-13.4f32, SET_GREEN), (13.4, SET_BLUE)] {
        let k = ink.ink;
        ink.details(true);
        ink.line(x, -24.0, x, -18.0, 5.6, k);
        ink.line(x, -17.0, x + 2.6, -17.0, 5.0, k);
        ink.line(x, -24.0, x, -18.0, 4.0, hex(col));
        ink.line(x, -17.0, x + 2.6, -17.0, 3.6, hex(col));
        ink.rect(x - 2.7, -26.0, 5.4, 2.8, 1.2, k);
        ink.rect(x - 2.2, -25.6, 4.4, 2.0, 1.0, hex(SNOW));
        ink.details(false);
    }
}

fn gift_sack(ink: &mut Ink, p: &Pose) {
    let sack = hex(pick(p, &SACK));
    let pop = jiggle(p, 2.0, 9.0).abs() * 3.0;
    // toys poking out of the top
    if !gone(p.taken, 0) {
        ink.path(&[(-2.6, -20.0), (-2.6, -28.0 - pop), (-1.8, -29.6 - pop), (-0.2, -29.8 - pop), (0.8, -28.6 - pop)], 1.6, hex(0xfbf7f2));
        ink.details(true);
        ink.line(-2.6, -23.0, -2.6, -24.6 - pop * 0.5, 1.6, hex(BERRY));
        ink.line(-1.8, -29.6 - pop, -0.2, -29.8 - pop, 1.6, hex(BERRY));
        ink.details(false);
    }
    ink.circle(2.8, -24.6 - pop * 0.6, 2.6, hex(0x2d6fd0));
    chunky_star(ink, 0.6, -28.0 - pop * 0.3, 2.6, 1.6, hex(0xf5c842));
    // the sack: a fat bottom, a gathered neck tied with gold
    ink.ell(0.0, -9.4, 11.6, 9.4, sack);
    ink.rect(-3.6, -21.0, 7.2, 4.6, 1.4, sack);
    ink.ell(0.0, -21.6, 5.4, 2.2, shade(sack, 1.1));
    ink.details(true);
    ink.line(-3.6, -16.6, 3.6, -16.6, 1.2, hex(GOLD));
    ink.path(&[(3.4, -16.6), (5.4, -14.4), (4.6, -12.6)], 0.8, hex(GOLD));
    for (a, b) in [((-6.0f32, -14.0f32), (-4.0, -4.0)), ((5.0, -13.0), (6.0, -4.0)), ((-1.0, -14.6), (-0.6, -3.0))] {
        ink.line(a.0, a.1, b.0, b.1, 0.6, shade(sack, 0.8));
    }
    ink.rect(4.0, -9.0, 4.2, 3.6, 0.6, shade(sack, 0.85));
    ink.ell_rot(-6.0, -12.0, 2.8, 1.4, -0.6, alpha(hex(WHITE), 0.2));
    ink.details(false);
}

fn kettle(ink: &mut Ink, p: &Pose) {
    let pot = hex(pick(p, &KETTLE));
    let iron = hex(IRON);
    let f = flicker(p.t, p.seed);
    // clicked, it whistles: a burst of steam and a rattle
    let whistle = jiggle(p, 2.4, 3.0).abs();
    crate::decor::puffs(ink, 10.6, -20.6, p.t * (1.0 + 2.0 * whistle), 4, 12.0 + 10.0 * whistle, 1.8, hex(0xe6eaef), 0.8 + whistle);
    // the little stove
    for x in [-8.4f32, 8.4] {
        ink.line(x, -3.0, x, 0.0, 1.4, iron);
    }
    ink.rect(-10.0, -11.0, 20.0, 8.6, 1.4, iron);
    ink.rect(-11.0, -12.0, 22.0, 2.0, 0.8, shade(iron, 1.3));
    ink.details(true);
    ink.rect(-5.0, -9.0, 10.0, 5.0, 2.0, mix(hex(0xffb050), hex(0xffe08a), f - 0.85));
    ink.line(-5.0, -6.5, 5.0, -6.5, 0.5, iron);
    ink.details(false);
    ink.glow(0.0, -6.5, 10.0 * f, hex(0xffb050), 0.5 * f);
    // the kettle, rattling when it whistles
    ink.save();
    ink.translate(0.0, -12.0);
    ink.rotate(0.08 * whistle * (p.t * 40.0).sin());
    ink.translate(0.0, 12.0);
    ink.line(4.6, -15.0, 10.0, -20.0, 2.2, pot);
    ink.path(&arc(0.0, -19.6, 5.6, 5.2, PI * 1.05, PI * 1.95, 8), 1.2, hex(0x3b2a20));
    ink.ell(0.0, -15.6, 7.4, 5.0, pot);
    ink.ell(0.0, -19.8, 3.6, 1.2, shade(pot, 0.85));
    ink.circle(0.0, -21.2, 1.0, hex(0x3b2a20));
    ink.details(true);
    ink.ell_rot(-3.6, -17.4, 2.2, 1.0, -0.4, alpha(hex(WHITE), 0.6));
    if whistle > 0.1 {
        for k in 0..3 {
            let a = -0.9 + k as f32 * 0.35;
            ink.line(10.0 + a.cos() * 2.0, -20.0 + a.sin() * 2.0, 10.0 + a.cos() * (3.0 + 2.0 * whistle), -20.0 + a.sin() * (3.0 + 2.0 * whistle), 0.5, alpha(hex(0x9aa0a8), whistle));
        }
    }
    ink.details(false);
    ink.restore();
}

fn grinch(ink: &mut Ink, p: &Pose) {
    let green = hex(0x86b33c);
    let red = hex(RED);
    let bob = walk_bob(p, 1.6);
    ink.scale(1.2, 1.2);
    let foot = |ink: &mut Ink, x: f32, y: f32, near: bool| {
        ink.ell(x + 1.2, y - 0.7, 2.4, 1.0, if near { green } else { shade(green, 0.8) });
    };
    // a sneaky tiptoe
    crate::decor::walk_legs(ink, p, -10.0, 3.2, 10.0, 1.6, 3.0, green, shade(green, 0.8), None, &foot);
    ink.translate(0.0, bob);
    ink.rotate(0.06 * p.moving + 0.03 * (p.t * 1.1).sin());
    // skinny arms; standing, he rubs his hands together
    let rub = (p.t * 6.0).sin() * (1.0 - p.moving) * every(p.t, 7.0, 2.0, p.seed);
    if !p.act.bare {
        ink.line(-3.0, -20.0, 1.6, -15.6, 1.4, green);
    }
    if p.act.arm <= 0.0 && !p.act.bare {
        ink.line(3.0, -20.0, 3.6 + rub, -15.4, 1.4, green);
    }
    ink.ell(0.0, -14.0, 6.6, 7.0, green);
    ink.ell(0.4, -20.0, 3.6, 3.0, green);
    if p.act.arm <= 0.0 && !p.act.bare {
        ink.circle(2.4 + rub * 0.5, -15.2, 1.2, green);
    }
    ink.details(true);
    for k in 0..6 {
        let a = k as f32 * 1.1;
        ink.line(a.cos() * 3.4, -15.0 + a.sin() * 5.0, a.cos() * 3.4 + 0.6, -15.0 + a.sin() * 5.0 + 1.0, 0.4, shade(green, 0.75));
    }
    // clicked, his heart grows three sizes (then settles)
    let grow = if p.poked < 3.5 { 1.0 + 2.0 * smoothstep(0.0, 0.8, p.poked) * (1.0 - smoothstep(2.4, 3.5, p.poked)) } else { 1.0 };
    let (hx, hy, r) = (-1.2, -17.0, 0.7 * grow);
    heart(ink, hx, hy, r * 1.1, hex(0xe0304a));
    ink.details(false);
    if grow > 1.05 {
        ink.glow(hx, hy + r * 0.5, 6.0 * grow, hex(0xff8090), 0.4);
    }
    // the head: a sly grin, yellow eyes, a floppy Santa hat
    let (cx, cy) = (1.2, -26.6);
    ink.save();
    p.act.nod(ink, cx, cy);
    ink.ell(cx, cy, 5.4, 4.4, green);
    ink.ell(cx + 3.6, cy + 0.6, 2.4, 2.2, green);
    let grin = 0.5 + 0.5 * every(p.t, 6.0, 2.5, p.seed + 3) + (grow - 1.0) * 0.3;
    ink.details(true);
    let mouth: Vec<(f32, f32)> = (0..=8).map(|i| {
        let u = i as f32 / 8.0;
        (cx - 3.6 + 8.6 * u, cy + 1.6 + (u * PI).sin() * (0.6 + grin) - u * 2.0)
    }).collect();
    ink.path(&mouth, 0.55, hex(0x3b4a1a));
    for x in [-0.8f32, 2.6] {
        if p.act.joy {
            happy_eye(ink, cx + x, cy - 1.0, 1.2, hex(0x3b4a1a));
            continue;
        }
        ink.ell(cx + x, cy - 1.0, 1.3, 0.9, hex(0xf2e04a));
        if !p.blink {
            ink.circle(cx + x + 0.3 + p.look * 0.2, cy - 1.0, 0.45, hex(0xc0262d));
        }
        ink.line(cx + x - 1.2, cy - 2.4 + if x < 0.0 { -0.6 } else { 0.0 }, cx + x + 1.0, cy - 1.8 - if x < 0.0 { 0.0 } else { 0.6 }, 0.5, hex(0x3b4a1a));
    }
    ink.details(false);
    let flop = 0.6 * (p.t * 1.4).sin() + 1.5 * jiggle(p, 1.8, 9.0);
    tri(ink, (cx - 4.8, cy - 2.4), (cx + 4.6, cy - 2.4), (cx + 1.4, cy - 9.6), 5, red);
    ink.line(cx + 1.4, cy - 9.0, cx + 6.6 + flop * 0.4, cy - 7.0 + flop * 0.3, 2.6, red);
    ink.circle(cx + 7.0 + flop * 0.5, cy - 6.2 + flop * 0.4, 1.6, hex(SNOW));
    ink.rect(cx - 5.4, cy - 3.8, 10.8, 2.6, 1.3, hex(SNOW));
    ink.restore();
    crate::decor::eating_arm(ink, Deco::Grinch, p, (3.0, -20.0), 8.0, 1.6, green, 1.3, green);
}
