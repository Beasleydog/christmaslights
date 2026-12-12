//! Opening a present. It flies up to the middle of the screen and rattles; the lid
//! pops off and the box drops away, and up comes a board that spins like a slot
//! machine through everything the calendar has given out so far, slowing to a stop on
//! what was inside. Finds not found yet ride the reel as grey shadows (nothing from a
//! day still to come). Landing on one of those is a bigger party: its shadow sharpens
//! and fills in with colour. Then the find flies down to the yard like any other.
//! The marker ticks as each tile goes by and a celesta chimes as it lands (`sound`).

use super::*;
use crate::album::{self, Painter, Pic};
use crate::sprites::Img;
use std::sync::{Arc, Mutex};
use windows::core::Interface;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::*;

// the timeline, s after the click
/// up to the middle of the screen
const FLY: f32 = 0.75;
/// rattling until the lid pops
const POP: f32 = 1.4;
/// the board comes up out of the box
const BOARD: f32 = 1.55;
/// spinning, fast and then slower and slower
const SPIN: f32 = 4.6;
const LAND: f32 = BOARD + SPIN;
/// the reel eases the last little way onto the middle
const SETTLE: f32 = 0.45;
/// on show after landing, then off to the yard
const CHEER: f32 = 1.7;
const CHEER_NEW: f32 = 3.2;
/// a new find's shadow sharpening, before its colour comes in
const UNBLUR: f32 = 1.25;
/// the board going away
const OUT: f32 = 0.5;
/// tiles in view
const SHOWN: f32 = 5.0;

/// The blur a new find's shadow sharpens through, as album's (soft, grey, strength).
const LEVELS: [(f32, u8, f32); 4] = [album::UNFOUND, (0.06, 100, 1.1), (0.025, 96, 1.0), (0.008, 90, 1.0)];

struct Tile {
    item: &'static Item,
    seed: u32,
    /// not found yet: a grey shadow
    hidden: bool,
}

struct Shadow {
    key: &'static str,
    level: usize,
    pic: Pic,
    /// the picture's middle, from the find's feet, px at full size
    mid: (f32, f32),
}

type Shadows = Arc<Mutex<Option<Vec<Shadow>>>>;
type Sound = Arc<Mutex<Option<Arc<Vec<u8>>>>>;

pub(super) struct Reveal {
    id: u32,
    /// the present, kept as it was (it's saved until the reel stops)
    gift: Gift,
    item: &'static Item,
    seed: u32,
    /// its first time out of a present
    new: bool,
    t: f32,
    tiles: Vec<Tile>,
    /// the tile it stops on
    land: usize,
    /// how far off the middle the reel first stops, in tiles
    nudge: f32,
    /// a tile's width, px
    tile: f32,
    center: (f32, f32),
    /// the box's width up in the middle
    big: f32,
    side: f32,
    lid: (f32, f32, f32),
    lid_v: (f32, f32, f32),
    /// the tile last under the marker, and the marker's flap
    passed: i64,
    flap: Spring,
    /// the find has gone on down to the yard
    handed: bool,
    shadows: Shadows,
    /// its soundtrack, once rendered, and whether it's been started
    sound: Sound,
    sound_on: bool,
}

impl Drop for Reveal {
    fn drop(&mut self) {
        // cut short (the yard closed, the screens changed): its sound goes with it.
        // One that ran its course is left to ring out.
        if self.t < self.end() {
            crate::sound::stop(self.id);
        }
    }
}

impl Reveal {
    /// The present, while it still counts as one: until its find is on its way to the
    /// yard, so closing the yard mid-reveal never loses it (it opens to the same find).
    pub(super) fn unopened(&self) -> Option<&Gift> {
        (!self.handed).then_some(&self.gift)
    }
    fn end(&self) -> f32 {
        LAND + if self.new { CHEER_NEW } else { CHEER }
    }
}

/// How big a find is drawn on a tile `tile` px across, as a multiple of life size.
fn fit(f: Find, tile: f32, sc: f32) -> f32 {
    let (hw, tall) = find_size(f);
    (tile * 0.64 / (tall * sc)).min(tile * 0.8 / (2.0 * hw * sc))
}

/// Pixels to the sketch unit for a find drawn `k` times life size (what `draw_find` uses).
fn px_per_unit(f: Find, k: f32, sc: f32) -> f32 {
    match f {
        Find::Thing(_) => sc * decor::UNIT * k,
        Find::Pet(b) => sc * Pet::size_of(b) * k,
        Find::Snowman => sc * k,
    }
}

/// Open present `g`: decide what's inside, lay out the reel, and start drawing the
/// shadows it needs (off the main thread: they take a moment).
pub(super) fn start(sh: &mut Shared, y: &mut Win, mut g: Gift, rng: &mut Rng, c: &Ctx) {
    let sc = c.sc;
    let item = sh.open_find(g.find, rng);
    g.find = Some(item);
    let found = sh.saved.found.clone();
    let have = |k: &str| found.iter().any(|f| f == k);
    let new = item.find != Find::Snowman && !have(item.key);

    // on the reel: what the calendar's given out so far, and snowmen
    let days = advent::days(advent::season_year());
    let n = advent::open_days().clamp(1, days.len());
    let today: Vec<&'static Item> = days[n - 1].clone();
    let mut pool = days[..n].concat();
    pool.push(&advent::SNOWMAN);
    if !pool.iter().any(|i| i.key == item.key) {
        pool.push(item);
    }
    let land = 30 + (rng.next() * 8.0) as usize;
    let mut tiles: Vec<Tile> = Vec::with_capacity(land + 4);
    for _ in 0..land + 4 {
        let mut it = pool[(rng.next() * pool.len() as f32) as usize % pool.len()];
        // never the same twice in a row
        while pool.len() > 1 && tiles.last().is_some_and(|l| l.item.key == it.key) {
            it = pool[(rng.next() * pool.len() as f32) as usize % pool.len()];
        }
        tiles.push(Tile { item: it, seed: (rng.next() * 4e9) as u32, hidden: it.find != Find::Snowman && !have(it.key) });
    }
    // its colour: one there's least of in the yard
    let seed = sh.tint_seed(item, (rng.next() * 4e9) as u32);
    tiles[land] = Tile { item, seed, hidden: new };
    let mut nudge = (rng.next() - 0.5) * 0.6;
    // so close: one of today's, still to be found, now and then stops right next to it
    let missing: Vec<&'static Item> = today.iter().copied().filter(|t| !have(t.key) && t.key != item.key).collect();
    if !missing.is_empty() {
        let today = missing[(rng.next() * missing.len() as f32) as usize % missing.len()];
        if rng.next() < 0.5 {
            let side = if rng.next() < 0.5 { -1.0 } else { 1.0 };
            let j = (land as i64 + side as i64) as usize;
            tiles[j] = Tile { item: today, seed: (rng.next() * 4e9) as u32, hidden: true };
            // and the reel creeps almost onto it before it stops
            nudge = side * (0.3 + 0.12 * rng.next());
        }
    }

    let tile = (c.w.min(c.h * 1.7) * 0.8 / SHOWN).clamp(96.0 * sc, 190.0 * sc);
    // the shadows, each drawn so it sits just where its find would stand on a tile
    let mut jobs: Vec<(&'static str, Find, f32, usize)> = Vec::new();
    for tl in tiles.iter().filter(|t| t.hidden) {
        if jobs.iter().any(|j| j.0 == tl.item.key) {
            continue;
        }
        let f = tl.item.find;
        let levels = if tl.item.key == item.key && new { LEVELS.len() } else { 1 };
        jobs.push((tl.item.key, f, px_per_unit(f, fit(f, tile, sc), sc), levels));
    }
    // the reel's own find first, so the one that matters is ready soonest
    jobs.sort_by_key(|j| j.0 != item.key);
    let shadows: Shadows = Arc::new(Mutex::new(None));
    if !jobs.is_empty() {
        let slot = shadows.clone();
        let pal: Vec<[u8; 3]> = sh.palette.iter().map(|c| [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8]).collect();
        let _ = std::thread::Builder::new().name("reel shadows".into()).spawn(move || {
            let Some(mut painter) = Painter::new(&pal) else { return };
            let mut out = Vec::new();
            for (key, f, unit, levels) in jobs {
                let Some(b) = painter.find_bounds(f) else { continue };
                let span = (b[2] - b[0]).max(b[3] - b[1]);
                let inner = ((unit * span / 0.9).ceil() as u32).max(8);
                let Some(pic) = painter.find_in(inner, f, 0.0, b, 0.9) else { continue };
                // the picture is fitted by its bounds; this is where their middle sits
                let k = (inner as f32 * 0.9 / (b[2] - b[0])).min(inner as f32 * 0.9 / (b[3] - b[1]));
                let mid = ((b[0] + b[2]) * 0.5 * k, (b[1] + b[3]) * 0.5 * k);
                for (level, how) in LEVELS.iter().enumerate().take(levels) {
                    out.push(Shadow { key, level, pic: album::shadow(&pic, how.1, how.2, how.0), mid });
                }
            }
            if let Ok(mut s) = slot.lock() {
                *s = Some(out);
            }
        });
    }

    // the soundtrack, from the board coming up: ticks, then the chime as it lands
    let sound: Sound = Arc::new(Mutex::new(None));
    if sh.sounds {
        let slot = sound.clone();
        let ticks = tick_times(land, nudge);
        let sseed = (rng.next() * 4e9) as u32;
        let _ = std::thread::Builder::new().name("reel sound".into()).spawn(move || {
            let wav = crate::sound::reel(sseed, &ticks, SPIN, new, UNBLUR);
            if let Ok(mut s) = slot.lock() {
                *s = Some(Arc::new(wav));
            }
        });
    }

    let id = sh.id();
    let big = (tile * 1.25).min(c.h * 0.25);
    y.reveal = Some(Reveal {
        id,
        gift: g,
        item,
        seed,
        new,
        t: 0.0,
        tiles,
        land,
        nudge,
        tile,
        center: (c.w * 0.5, c.h * 0.46),
        big,
        side: if rng.next() < 0.5 { -1.0 } else { 1.0 },
        lid: (0.0, 0.0, 0.0),
        lid_v: (0.0, 0.0, 0.0),
        passed: 2,
        flap: Spring::default(),
        handed: false,
        shadows,
        sound,
        sound_on: false,
    });
}

/// Where the reel is: which tile is under the marker (fractions in between).
fn reel_pos(r: &Reveal, t: f32) -> f32 {
    pos_at(r.land, r.nudge, t)
}

fn pos_at(land: usize, nudge: f32, t: f32) -> f32 {
    let from = 2.0;
    if t < LAND {
        let u = ((t - BOARD) / SPIN).clamp(0.0, 1.0);
        let e = 1.0 - (1.0 - u).powi(4);
        from + (land as f32 + nudge - from) * e
    } else {
        land as f32 + nudge * (1.0 - smoothstep(LAND, LAND + SETTLE, t))
    }
}

/// When (s after the board comes up) the reel's edges pass the marker: a tick each.
fn tick_times(land: usize, nudge: f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut last = 2i64;
    let step = 0.0005;
    let mut t = BOARD;
    while t < LAND + SETTLE {
        let idx = (pos_at(land, nudge, t) + 0.5).floor() as i64;
        if idx != last {
            last = idx;
            out.push(t - BOARD);
        }
        t += step;
    }
    out
}

/// The board's size and alpha: up out of the box with a little overshoot, and away.
fn board_look(r: &Reveal, t: f32) -> (f32, f32) {
    let k = ((t - BOARD) / 0.5).clamp(0.0, 1.0);
    let end = r.end();
    let o = smoothstep(end, end + OUT, t);
    (lerp(0.5, 1.0, pop(k)) * lerp(1.0, 0.88, o), smoothstep(BOARD, BOARD + 0.25, t) * (1.0 - o))
}

/// How much bigger the winning tile's find is: it jumps up on landing, and again as
/// a new one's colour comes in.
fn win_grow(r: &Reveal, t: f32) -> f32 {
    let mut k = 1.0 + 0.24 * pop(((t - LAND) / 0.45).clamp(0.0, 1.0));
    if r.new {
        let c0 = LAND + UNBLUR;
        if t > c0 {
            k *= 1.0 + 0.22 * (-(t - c0) * 5.0).exp() * smoothstep(c0, c0 + 0.06, t);
        }
    }
    k
}

/// The winning find's feet and size, px, with the board at size `s`.
fn win_spot(r: &Reveal, t: f32, s: f32, sc: f32) -> ((f32, f32), f32) {
    let f = r.item.find;
    let (_, tall) = find_size(f);
    let k = fit(f, r.tile, sc) * s * win_grow(r, t);
    let x = r.center.0 + (r.land as f32 - reel_pos(r, t)) * r.tile * s;
    ((x, r.center.1 + tall * sc * k * 0.5), k)
}

fn gift_cols(sh: &Shared, rarity: u8) -> Vec<Rgba> {
    let mut cols = sh.palette.clone();
    if rarity >= 2 {
        cols.push(hex(0xe3b34c));
        cols.push(hex(0xfff3c4));
    }
    cols
}

pub(super) fn step(sh: &mut Shared, y: &mut Win, pile: &Pile, rng: &mut Rng, c: &Ctx, lively: &mut bool) {
    let (dt, sc) = (c.dt, c.sc);
    let Some(r) = y.reveal.as_mut() else { return };
    *lively = true;
    let before = r.t;
    r.t += dt;
    let t = r.t;
    let crossed = |at: f32| before < at && t >= at;
    let gold = [hex(0xe3b34c), hex(0xfff3c4), hex(0xffd36b)];
    let (hw, hh) = (r.tile * SHOWN * 0.5, r.tile * 0.56);
    let top = r.center.1 - hh - r.tile * 0.2;

    // the sound starts with the board; one still rendering a moment late is let go
    // rather than played out of step
    if sh.sounds && !r.sound_on && t >= BOARD && t < BOARD + 0.12 {
        if let Some(wav) = r.sound.try_lock().ok().and_then(|s| s.clone()) {
            crate::sound::play(r.id, wav);
            r.sound_on = true;
        }
    }

    // pop! off comes the lid
    if crossed(POP) {
        r.lid_v = (r.side * 170.0 * sc, -1050.0 * sc, r.side * 5.5);
        let cols = gift_cols(sh, r.gift.rarity);
        let lid_y = r.center.1 - r.big * 0.74 * 0.5;
        confetti(&mut y.bits, rng, r.center.0, lid_y, 34 + 10 * r.gift.rarity as usize, &cols, sc);
        sparkle(&mut y.bits, rng, r.center.0, lid_y, 14, r.big * 0.4, &cols, sc);
    }
    if t >= POP {
        r.lid_v.1 += 1700.0 * sc * dt;
        r.lid.0 += r.lid_v.0 * dt;
        r.lid.1 += r.lid_v.1 * dt;
        r.lid.2 += r.lid_v.2 * dt;
    }

    // the marker's flap catches on every tile going by
    let idx = (reel_pos(r, t) + 0.5).floor() as i64;
    if idx != r.passed {
        r.passed = idx;
        r.flap.kick(-7.0);
    }
    r.flap.step(0.0, 38.0, 0.32, dt);

    if crossed(LAND) {
        // Count the first tree when it lands, so an interrupted reveal can
        // still introduce the tree when the present is reopened.
        if r.item.find != Find::Snowman && r.item.key != advent::TREE.key {
            sh.discover(r.item.key);
        }
        sh.save_due = true;
        let mut cols = sh.palette.clone();
        cols.extend_from_slice(&gold);
        let n = if r.new { 40 } else { 26 };
        confetti(&mut y.bits, rng, r.center.0 - hw * 0.7, top, n, &cols, sc);
        confetti(&mut y.bits, rng, r.center.0 + hw * 0.7, top, n, &cols, sc);
        sparkle(&mut y.bits, rng, r.center.0, r.center.1, if r.new { 10 } else { 18 }, r.tile * 0.5, &gold, sc);
    }
    // a new one: its colour comes in with the biggest burst
    if r.new && crossed(LAND + UNBLUR) {
        let mut cols = sh.palette.clone();
        cols.extend_from_slice(&gold);
        for x in [-0.9, -0.3, 0.3, 0.9] {
            confetti(&mut y.bits, rng, r.center.0 + hw * x, top, 45, &cols, sc);
        }
        sparkle(&mut y.bits, rng, r.center.0, r.center.1, 40, r.tile * 0.9, &gold, sc);
    }

    let end = r.end();
    if crossed(end) {
        // the find goes on down to the yard from right where it is
        r.handed = true;
        let ((fx, fy), k) = win_spot(r, end, 1.0, sc);
        let (fw, _) = find_size(r.item.find);
        let half = fw * sc;
        let side = if rng.next() < 0.5 { -1.0 } else { 1.0 };
        let tx = (r.gift.x + side * (half + 34.0 * sc)).clamp(half + 20.0 * sc, c.w - half - 20.0 * sc);
        let ty = pile.support_y(tx - half * 0.5, tx + half * 0.5);
        y.unwraps.push(Unwrap { item: r.item, seed: r.seed, from: (fx, fy), to: (tx, ty), t: SHOW_HOLD, new: r.new, start: Some((fx, fy, k)) });
    }
    if t >= end + OUT {
        let id = r.id;
        y.reveal = None;
        sh.reveal_imgs.forget(id);
    }
}

// ---- drawing ------------------------------------------------------------------------------

/// The shadows on the GPU, per reveal, for the device that drew them.
#[derive(Default)]
pub(super) struct Imgs {
    dc: usize,
    ready: Vec<u32>,
    imgs: Vec<(u32, &'static str, usize, (f32, f32), crate::gfx::GpuImg)>,
}

impl Imgs {
    fn forget(&mut self, id: u32) {
        self.ready.retain(|&r| r != id);
        self.imgs.retain(|i| i.0 != id);
    }
    /// Upload a reveal's shadows once they're drawn.
    fn load(&mut self, r: &Reveal, gpu: &Gpu) {
        let dc = gpu.dc.as_raw() as usize;
        if dc != self.dc {
            // a new device: what's here belongs to the old one
            self.dc = dc;
            self.ready.clear();
            self.imgs.clear();
        }
        if self.ready.contains(&r.id) {
            return;
        }
        let Ok(slot) = r.shadows.try_lock() else { return };
        let Some(list) = slot.as_ref() else { return };
        for s in list {
            // grey, so the same in either byte order
            let img = Img { w: s.pic.size, h: s.pic.size, ox: 0.0, oy: 0.0, px: s.pic.rgba.clone() };
            if let Ok(g) = gpu.upload(&img) {
                self.imgs.push((r.id, s.key, s.level, s.mid, g));
            }
        }
        self.ready.push(r.id);
    }
    fn get(&self, id: u32, key: &str, level: usize) -> Option<(&crate::gfx::GpuImg, (f32, f32))> {
        self.imgs.iter().find(|i| i.0 == id && i.1 == key && i.2 == level).map(|i| (&i.4, i.3))
    }
}

/// A shadow standing with its feet at `feet`, `s` times the size it was drawn.
fn draw_shadow(gpu: &Gpu, img: &crate::gfx::GpuImg, mid: (f32, f32), feet: (f32, f32), s: f32, a: f32) {
    if a <= 0.004 {
        return;
    }
    let w = (img.rect.right - img.rect.left) * s;
    let (x, y) = (feet.0 + mid.0 * s, feet.1 + mid.1 * s);
    let dst = D2D_RECT_F { left: x - w * 0.5, top: y - w * 0.5, right: x + w * 0.5, bottom: y + w * 0.5 };
    unsafe {
        gpu.dc.SetTransform(&crate::gfx::identity());
        gpu.dc.DrawBitmap(&img.bmp, Some(&dst), a.min(1.0), D2D1_INTERPOLATION_MODE_LINEAR, None, None);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(r: &Reveal, ink: &mut Ink, imgs: &mut Imgs, gpu: &Gpu, c: &Ctx, pal: &[Rgba], wt: f32, candles: u8) {
    let sc = c.sc;
    let t = r.t;
    let line = 1.25 * sc;
    let end = r.end();
    let (cx, cy) = r.center;
    imgs.load(r, gpu);

    // the screen dims a little while it's on
    let dim = 0.34 * smoothstep(0.0, 0.6, t) * (1.0 - smoothstep(end, end + OUT, t));
    if dim > 0.004 {
        ink.begin(Xf::ID, hex(0), 0.0, 1.0);
        ink.details(true);
        ink.rect(-4.0, -4.0, c.w + 8.0, c.h + 8.0, 0.0, [0.02, 0.03, 0.07, dim]);
        ink.flush(gpu);
    }

    let (bs, ba) = board_look(r, t);
    // light fanning out behind the board once it lands; a new find's is bigger, gold
    if t > LAND && ba > 0.01 {
        let a = smoothstep(LAND, LAND + 0.3, t) * ba;
        let (len, col, strength) = if r.new {
            let c0 = LAND + UNBLUR;
            (r.tile * (2.3 + 1.2 * smoothstep(c0 - 0.2, c0 + 0.3, t)), hex(0xffd36b), 0.5 + 0.5 * smoothstep(c0 - 0.2, c0 + 0.2, t))
        } else {
            (r.tile * 2.1, hex(0xfff3c4), 0.6)
        };
        ink.begin(Xf { x: cx, y: cy, ..Xf::ID }, hex(0), 0.0, a);
        ink.details(true);
        let n = 14;
        for i in 0..n {
            let ang = i as f32 / n as f32 * TAU + t * 0.25;
            let (s0, c0) = (ang - 0.075).sin_cos();
            let (s1, c1) = (ang + 0.075).sin_cos();
            ink.poly(&[(0.0, 0.0), (c0 * len, s0 * len), (c1 * len, s1 * len)], alpha(col, 0.2 * strength));
        }
        ink.glow(0.0, 0.0, len * 0.75, col, 0.8 * strength);
        ink.details(false);
        ink.flush(gpu);
    }

    // the present: up to the middle, a rattle, then the box drops away behind the board
    let h_big = r.big * 0.74;
    let home = (cx, cy + h_big * 0.5);
    let g = &r.gift;
    let (gx, gb, gw, grot) = if t < FLY {
        let e = smoothstep(0.0, 1.0, t / FLY);
        let rot = lerp(g.rot, 0.0, e) + (e * PI).sin() * 0.3 * r.side;
        (lerp(g.x, home.0, e), lerp(g.bottom(), home.1, e) - (e * PI).sin() * 80.0 * sc, lerp(g.w, r.big, e), rot)
    } else if t < POP {
        let ramp = ((t - FLY) / (POP - FLY)).powf(1.5);
        let hop = (t * 21.0).sin().abs() * 9.0 * sc * ramp;
        (home.0, home.1 - hop, r.big, (t * 42.0).sin() * 0.1 * ramp)
    } else {
        let d = smoothstep(POP, POP + 0.7, t);
        (home.0, home.1 + d * d * h_big * 1.2, r.big, 0.0)
    };
    let lid_a = 1.0 - smoothstep(POP + 0.25, POP + 0.8, t);
    if t < POP {
        let look = GiftLook { at: (gx, gb), w: gw, rot: grot, grow: 1.0, glow: 0.0, body: 1.0, open: false, lid: Some((0.0, 0.0, 0.0, 1.0)) };
        paint_gift(ink, gpu, g, pal, wt, line, sc, &look);
    } else {
        let body = 1.0 - smoothstep(POP + 0.1, POP + 0.65, t);
        if body > 0.0 {
            let look = GiftLook { at: (gx, gb), w: gw, rot: grot, grow: 1.0, glow: 0.0, body, open: true, lid: None };
            paint_gift(ink, gpu, g, pal, wt, line, sc, &look);
        }
    }

    if ba > 0.004 {
        draw_board(r, ink, imgs, gpu, c, pal, wt, candles, bs, ba);
    }

    // the lid flies off over everything
    if t >= POP && lid_a > 0.0 {
        // (not `open`: any snow on the lid goes with it)
        let look = GiftLook { at: (home.0, home.1), w: r.big, rot: 0.0, grow: 1.0, glow: 0.0, body: 0.0, open: false, lid: Some((r.lid.0, r.lid.1, r.lid.2, lid_a)) };
        paint_gift(ink, gpu, g, pal, wt, line, sc, &look);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_board(r: &Reveal, ink: &mut Ink, imgs: &Imgs, gpu: &Gpu, c: &Ctx, pal: &[Rgba], wt: f32, candles: u8, s: f32, a: f32) {
    let sc = c.sc;
    let t = r.t;
    let line = 1.25 * sc;
    let (cx, cy) = r.center;
    let tl = r.tile;
    let (w, h) = (tl * SHOWN, tl * 1.12);
    let pad = tl * 0.2;
    let landed = t >= LAND;
    let bx = Xf { x: cx, y: cy, a: s, d: s, ..Xf::ID };
    let cream = hex(0xfbf4e6);

    // the frame
    ink.begin(bx, hex(0x24170f), line * 1.4, a);
    ink.rect(-w * 0.5 - pad, -h * 0.5 - pad, w + pad * 2.0, h + pad * 2.0, pad * 0.9, hex(0xb3302a));
    ink.details(true);
    ink.rect(-w * 0.5 - pad * 0.45, -h * 0.5 - pad * 0.45, w + pad * 0.9, h + pad * 0.9, pad * 0.55, hex(0x8f231e));
    ink.rect(-w * 0.5 - pad * 0.7, -h * 0.5 - pad * 0.88, w + pad * 1.4, pad * 0.22, pad * 0.11, alpha(hex(0xffffff), 0.16));
    ink.details(false);
    ink.flush(gpu);

    // lights round the frame: chasing while it spins, flashing when it lands
    let speed = if t < LAND { 1.0 - ((t - BOARD) / SPIN).clamp(0.0, 1.0) } else { 0.0 };
    let (lw, lh) = (w + pad * 1.1, h + pad * 1.1);
    let per = (lw + lh) * 2.0;
    let n = ((per / (tl * 0.3)) as usize).max(12);
    let chase = (t * (3.0 + 18.0 * speed)).floor() as usize;
    ink.begin(bx, hex(0x24170f), line * 0.8, a);
    let mut lit = Vec::with_capacity(n);
    for i in 0..n {
        // clockwise from the top left corner
        let d = (i as f32 + 0.5) / n as f32 * per;
        let (x, y) = if d < lw {
            (-lw * 0.5 + d, -lh * 0.5)
        } else if d < lw + lh {
            (lw * 0.5, -lh * 0.5 + d - lw)
        } else if d < lw * 2.0 + lh {
            (lw * 0.5 - (d - lw - lh), lh * 0.5)
        } else {
            (-lw * 0.5, lh * 0.5 - (d - lw * 2.0 - lh))
        };
        let on = if !landed {
            (i + chase) % 3 == 0
        } else if t < LAND + 1.4 {
            ((t * 7.0) as usize + i) % 2 == 0
        } else {
            true
        };
        let col = if pal.is_empty() { hex(0xe3b34c) } else { pal[i % pal.len()] };
        ink.circle(x, y, pad * 0.17, if on { mix(col, hex(0xffffff), 0.35) } else { shade(col, 0.45) });
        if on {
            lit.push((x, y, col));
        }
    }
    ink.details(true);
    for (x, y, col) in lit {
        ink.glow(x, y, pad * 0.75, col, 0.9);
    }
    ink.details(false);
    ink.flush(gpu);

    // the window the reel turns behind
    ink.begin(bx, hex(0x24170f), line * 1.2, a);
    ink.rect(-w * 0.5, -h * 0.5, w, h, tl * 0.08, cream);
    ink.flush(gpu);

    let clip = D2D_RECT_F { left: cx - w * 0.5 * s, top: cy - h * 0.5 * s, right: cx + w * 0.5 * s, bottom: cy + h * 0.5 * s };
    unsafe {
        gpu.dc.SetTransform(&crate::gfx::identity());
        gpu.dc.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }
    let pos = reel_pos(r, t);
    let first = (pos - SHOWN * 0.5 - 1.0).floor().max(0.0) as usize;
    let last = ((pos + SHOWN * 0.5 + 1.0).ceil() as usize).min(r.tiles.len() - 1);

    // the cards, and a warm light behind the winner
    ink.begin(bx, hex(0x24170f), line, a);
    ink.details(true);
    for i in first..=last {
        let x = (i as f32 - pos) * tl;
        let col = if i % 2 == 0 { hex(0xf4e6cc) } else { hex(0xefdcbd) };
        ink.rect(x - tl * 0.5 + 4.0 * sc, -h * 0.5 + 6.0 * sc, tl - 8.0 * sc, h - 12.0 * sc, tl * 0.07, col);
    }
    if landed {
        let x = (r.land as f32 - pos) * tl;
        let k = smoothstep(LAND, LAND + 0.3, t);
        ink.glow(x, 0.0, tl * 0.62, hex(0xffd36b), 0.9 * k);
    }
    ink.details(false);
    ink.flush(gpu);

    for i in first..=last {
        let tile = &r.tiles[i];
        let winner = i == r.land;
        if winner && r.handed {
            continue;
        }
        let f = tile.item.find;
        let (_, tall) = find_size(f);
        let (feet, k) = if winner {
            win_spot(r, t, s, sc)
        } else {
            let k = fit(f, tl, sc) * s;
            ((cx + (i as f32 - pos) * tl * s, cy + tall * sc * k * 0.5), k)
        };
        // a shadow's picture was drawn for the tile at full size
        let ss = k / fit(f, tl, sc);
        if !tile.hidden {
            draw_find(ink, gpu, f, feet, k, sc, line, pal, wt, tile.seed, candles, a);
            continue;
        }
        if winner && r.new && landed {
            // sharpening, level by level, then the colour comes in
            let c0 = LAND + UNBLUR;
            let u = ((t - LAND) / UNBLUR).clamp(0.0, 1.0);
            let colour = smoothstep(c0, c0 + 0.2, t);
            let lv = u * (LEVELS.len() - 1) as f32;
            let lo = (lv.floor() as usize).min(LEVELS.len() - 2);
            let fr = lv - lo as f32;
            // a tremble as it comes clear
            let shake = (t * 47.0).sin() * 2.2 * sc * u * (1.0 - colour);
            let at = (feet.0 + shake, feet.1);
            if colour > 0.0 {
                // a flash as it fills in
                ink.begin(Xf { x: feet.0, y: feet.1 - tall * sc * k * 0.5, ..Xf::ID }, hex(0), 0.0, a);
                ink.glow(0.0, 0.0, tl * 0.7, hex(0xffffff), 1.4 * (1.0 - smoothstep(c0, c0 + 0.6, t)));
                ink.flush(gpu);
            }
            let fade = a * (1.0 - colour);
            match (imgs.get(r.id, tile.item.key, lo), imgs.get(r.id, tile.item.key, lo + 1)) {
                (Some((i0, m0)), Some((i1, m1))) => {
                    draw_shadow(gpu, i0, m0, at, ss, fade * (1.0 - fr));
                    draw_shadow(gpu, i1, m1, at, ss, fade * fr.max(0.0));
                }
                (Some((i0, m0)), None) => draw_shadow(gpu, i0, m0, at, ss, fade),
                _ => blob(ink, gpu, at, tall * sc * k, fade),
            }
            if colour > 0.0 {
                draw_find(ink, gpu, f, feet, k, sc, line, pal, wt, tile.seed, candles, a * colour);
            }
            continue;
        }
        match imgs.get(r.id, tile.item.key, 0) {
            Some((img, mid)) => draw_shadow(gpu, img, mid, feet, ss, a),
            None => blob(ink, gpu, feet, tall * sc * k, a),
        }
    }

    // the edges fade into the window, so tiles come and go softly
    ink.begin(bx, hex(0x24170f), line, a);
    ink.details(true);
    let strips = 10;
    let fw = tl * 0.55;
    for k in 0..strips {
        let f = k as f32 / strips as f32;
        let al = (1.0 - f).powi(2) * 0.95;
        let x = f * fw;
        ink.rect(-w * 0.5 + x, -h * 0.5, fw / strips as f32 + 0.5, h, 0.0, alpha(cream, al));
        ink.rect(w * 0.5 - x - fw / strips as f32, -h * 0.5, fw / strips as f32 + 0.5, h, 0.0, alpha(cream, al));
    }
    ink.details(false);
    ink.flush(gpu);
    unsafe {
        gpu.dc.SetTransform(&crate::gfx::identity());
        gpu.dc.PopAxisAlignedClip();
    }

    // the marker: gold edges round the middle tile, and a flap top and bottom
    let shine = if landed { 0.55 + 0.45 * smoothstep(LAND, LAND + 0.2, t) } else { 0.55 };
    ink.begin(bx, hex(0x24170f), line, a);
    ink.details(true);
    let gold = hex(0xe3b34c);
    for x in [-tl * 0.5, tl * 0.5] {
        ink.rect(x - 1.5 * sc, -h * 0.5, 3.0 * sc, h, 1.5 * sc, alpha(gold, shine));
    }
    ink.details(false);
    let flap = r.flap.x.clamp(-0.7, 0.7);
    let fl = pad * 1.1;
    for (y, dir) in [(-h * 0.5 - pad * 0.35, 1.0), (h * 0.5 + pad * 0.35, -1.0)] {
        ink.save();
        ink.translate(0.0, y);
        ink.rotate(flap * dir);
        ink.poly(&[(-fl * 0.55, -fl * 0.45 * dir), (fl * 0.55, -fl * 0.45 * dir), (0.0, fl * 0.75 * dir)], gold);
        ink.details(true);
        ink.circle(0.0, -fl * 0.2 * dir, fl * 0.14, hex(0xfff3c4));
        ink.details(false);
        ink.restore();
    }
    ink.flush(gpu);
}

/// A soft grey smudge for a find whose shadow isn't drawn yet.
fn blob(ink: &mut Ink, gpu: &Gpu, feet: (f32, f32), tall: f32, a: f32) {
    ink.begin(Xf { x: feet.0, y: feet.1 - tall * 0.5, ..Xf::ID }, hex(0), 0.0, a);
    ink.details(true);
    for (k, al) in [(1.0, 0.12), (0.75, 0.15), (0.5, 0.2)] {
        ink.ell(0.0, 0.0, tall * 0.45 * k, tall * 0.5 * k, alpha(hex(0x707070), al));
    }
    ink.details(false);
    ink.flush(gpu);
}
