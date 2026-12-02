//! The snow yard: life in the drift along the bottom of the screen.
//!
//! - Now and then a snowball drops out of the sky and thumps into the pile in a burst
//!   of snow. Nobody can make snowballs; you can only push the ones that fall. They
//!   roll, follow the slope, pick up snow as they go (leaving a groove), and knock
//!   into each other. Push a smaller ball into a bigger one fast enough and it hops on
//!   top. Three high, the stack comes alive as a snowman.
//! - Rarely a sleigh flies over and drops presents that plunge into the snow. Click one
//!   to open it: a snowman kit, a new hat, a reindeer, a pup in a cone, or (rarely) the
//!   little black dog. The animals stay, walking the drift, and the collection grows.
//!
//! Everything here lives in the snow windows and shares their frame clock: it costs
//! nothing while snow is off, and next to nothing while the yard is quiet.

use crate::anim::hash;
use crate::config::Snow;
use crate::critter::{self, Breed};
use crate::gfx::Gpu;
use crate::ink::{alpha, hex, lerp, mix, pop, shade, smoothstep, Ink, Rgba, Spring, Xf};
use crate::sleigh;
use crate::snow::{Pile, Rng};
use crate::snowman::{self, Parts};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};

// ---- clicking ---------------------------------------------------------------------------
//
// Snow windows are click-through. While the cursor is over something clickable, that
// one window stops being click-through and answers hit tests inside that thing's
// rectangle only; everywhere else clicks fall through as always.

pub static HOVER_HWND: AtomicIsize = AtomicIsize::new(0);
static HOVER_RECT: [AtomicI32; 4] = [AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0)];
pub static CLICKED: AtomicBool = AtomicBool::new(false);

/// Is screen point (x, y) over something clickable in window `hwnd`?
pub fn hit_test(hwnd: isize, x: i32, y: i32) -> bool {
    if hwnd == 0 || HOVER_HWND.load(Ordering::Relaxed) != hwnd {
        return false;
    }
    let r: Vec<i32> = HOVER_RECT.iter().map(|a| a.load(Ordering::Relaxed)).collect();
    x >= r[0] && x < r[2] && y >= r[1] && y < r[3]
}

// ---- saved between runs ----------------------------------------------------------------

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    critters: Vec<SavedPet>,
    snowmen: Vec<SavedMan>,
    gifts: Vec<SavedGift>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedPet {
    breed: u8,
    seed: u32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedMan {
    mon: usize,
    /// across the monitor, 0..1
    x: f32,
    /// ball radii in DIPs
    r: [f32; 3],
    parts: Parts,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedGift {
    mon: usize,
    x: f32,
    rarity: u8,
    seed: u32,
    /// width in DIPs
    w: f32,
    cap: f32,
}

fn save_path() -> std::path::PathBuf {
    crate::config::config_dir().join("yard.json")
}

fn load_saved() -> Saved {
    std::fs::read_to_string(save_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// A puff of powder for the snow window to throw as a short-lived flake.
pub struct Puff {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub r: f32,
}

/// What one window needs to know this frame.
pub struct Ctx<'a> {
    pub s: &'a Snow,
    pub dt: f32,
    pub w: f32,
    pub h: f32,
    pub sc: f32,
    /// cursor in window pixels, if it's on this monitor
    pub cursor: Option<(f32, f32)>,
    pub hwnd: isize,
    pub origin: (i32, i32),
    /// wind at ground level, px/s
    pub wind: f32,
}

// ---- shared across monitors ----------------------------------------------------------------

pub struct Shared {
    rng: Rng,
    pub palette: Vec<Rgba>,
    ball_in: f32,
    sleigh_in: f32,
    /// someone asked for the sleigh (tray menu, settings window)
    pub call_sleigh: bool,
    saved: Saved,
    save_due: bool,
    fast: bool,
    ink: Ink,
    next_id: u32,
}

impl Shared {
    pub fn new() -> Shared {
        // HL_YARD_FAST=1: snowballs every few seconds and a sleigh every half minute
        let fast = std::env::var_os("HL_YARD_FAST").is_some_and(|v| v != "0");
        let mut rng = Rng(0x5107_BA11 ^ (std::process::id().wrapping_mul(2654435761)));
        let _ = rng.next();
        let mut sh = Shared {
            rng,
            palette: vec![hex(0xc23a2f), hex(0x2f8f5b), hex(0xe3b34c), hex(0x2446a8)],
            ball_in: 0.0,
            sleigh_in: 0.0,
            call_sleigh: false,
            saved: load_saved(),
            save_due: false,
            fast,
            ink: Ink::new(),
            next_id: 1,
        };
        sh.ball_in = sh.next_ball();
        sh.sleigh_in = if fast { 8.0 } else { 60.0 * 6.0 + sh.rng.next() * 60.0 * 10.0 };
        sh
    }

    fn id(&mut self) -> u32 {
        self.next_id = self.next_id.wrapping_add(1);
        self.next_id
    }

    fn next_ball(&mut self) -> f32 {
        let mean = if self.fast { 4.0 } else { 55.0 };
        // never two right on top of each other, otherwise a random wait
        mean * (0.35 + -(1.0 - self.rng.next()).max(1e-4).ln() * 0.65)
    }

    pub fn set_palette(&mut self, p: &[[u8; 3]]) {
        if !p.is_empty() {
            self.palette = p.iter().map(|&c| crate::ink::rgb8(c)).collect();
        }
    }

    /// Advance the yard's clocks. Returns which window gets a snowball and which gets the sleigh.
    pub fn tick(&mut self, s: &Snow, dt: f32, widths: &[f32], busy_sleigh: bool) -> (Option<usize>, Option<usize>) {
        let pick = |rng: &mut Rng| -> Option<usize> {
            let total: f32 = widths.iter().sum();
            if total <= 0.0 {
                return None;
            }
            let mut v = rng.next() * total;
            for (i, w) in widths.iter().enumerate() {
                if v < *w {
                    return Some(i);
                }
                v -= w;
            }
            Some(widths.len() - 1)
        };
        let mut ball = None;
        if s.snowballs {
            self.ball_in -= dt;
            if self.ball_in <= 0.0 {
                self.ball_in = self.next_ball();
                ball = pick(&mut self.rng);
            }
        }
        let mut sleigh = None;
        if s.sleigh && !busy_sleigh {
            self.sleigh_in -= dt;
        }
        if (self.call_sleigh || (s.sleigh && self.sleigh_in <= 0.0)) && !busy_sleigh {
            self.call_sleigh = false;
            let mean = if self.fast { 30.0 } else { s.sleigh_minutes * 60.0 };
            self.sleigh_in = mean * (0.4 + -(1.0 - self.rng.next()).max(1e-4).ln() * 0.6);
            sleigh = pick(&mut self.rng);
        }
        (ball, sleigh)
    }
}

// ---- one monitor's yard ------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Target {
    Gift(u32),
    Man(u32),
    Pet(u32),
}

pub struct Win {
    balls: Vec<Ball>,
    hops: Vec<Hop>,
    men: Vec<Man>,
    gifts: Vec<Gift>,
    pets: Vec<Pet>,
    bits: Vec<Bit>,
    hats: Vec<FlyHat>,
    rays: Vec<Ray>,
    sleigh: Option<Sleigh>,
    cur: Option<(f32, f32)>,
    prev: Option<(f32, f32)>,
    cv: (f32, f32),
    hover: Option<Target>,
    click_through: bool,
    /// something is moving: the snow clock should run at full rate
    pub lively: bool,
    t: f32,
}

impl Win {
    pub fn new() -> Win {
        Win {
            balls: vec![],
            hops: vec![],
            men: vec![],
            gifts: vec![],
            pets: vec![],
            bits: vec![],
            hats: vec![],
            rays: vec![],
            sleigh: None,
            cur: None,
            prev: None,
            cv: (0.0, 0.0),
            hover: None,
            click_through: true,
            lively: false,
            t: 0.0,
        }
    }
    pub fn has_sleigh(&self) -> bool {
        self.sleigh.is_some()
    }
}

struct Ball {
    id: u32,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    r: f32,
    rot: f32,
    spin: f32,
    falling: bool,
    /// smaller balls stacked on this one, bottom up
    stack: Vec<f32>,
    squash: Spring,
    idle: f32,
}

impl Ball {
    fn mass(&self) -> f32 {
        self.r * self.r + self.stack.iter().map(|r| r * r).sum::<f32>()
    }
    /// Every ball in this stack as (x, y, r), bottom up.
    fn circles(&self) -> Vec<(f32, f32, f32)> {
        let mut v = vec![(self.x, self.y, self.r)];
        let mut y = self.y;
        let mut r = self.r;
        for &s in &self.stack {
            y -= r * 0.8 + s * 0.85;
            r = s;
            v.push((self.x, y, s));
        }
        v
    }
    fn top(&self) -> (f32, f32, f32) {
        *self.circles().last().unwrap()
    }
    fn can_take(&self, r: f32) -> bool {
        self.stack.len() < 2 && r < self.top().2 * 0.97
    }
}

struct Hop {
    r: f32,
    from: (f32, f32),
    rot: f32,
    t: f32,
    onto: u32,
}

struct Man {
    id: u32,
    x: f32,
    y: f32,
    placed: bool,
    r: [f32; 3],
    parts: Parts,
    born: f32,
    /// balls popping into place (presents), 0..1
    assemble: f32,
    melt: f32,
    melting: bool,
    age: f32,
    lean: Spring,
    pop: Spring,
    tilt: Spring,
    hat_lift: Spring,
    hat_tilt: Spring,
    lx: Spring,
    ly: Spring,
    oh: Spring,
    cross: Spring,
    wave: Spring,
    scarf: Spring,
    blink: f32,
    next_blink: f32,
    wave_for: f32,
    wave_cool: f32,
    wave_pending: f32,
    next_event: f32,
    look_next: f32,
    look_at: (f32, f32),
    cross_for: f32,
    sneeze: f32,
}

impl Man {
    fn new(id: u32, x: f32, r: [f32; 3], parts: Parts, rng: &mut Rng) -> Man {
        Man {
            id,
            x,
            y: 0.0,
            placed: false,
            r,
            parts,
            born: 0.0,
            assemble: 1.0,
            melt: 0.0,
            melting: false,
            age: 0.0,
            lean: Spring::default(),
            pop: Spring::default(),
            tilt: Spring::default(),
            hat_lift: Spring::default(),
            hat_tilt: Spring::default(),
            lx: Spring::default(),
            ly: Spring::default(),
            oh: Spring::default(),
            cross: Spring::default(),
            wave: Spring::default(),
            scarf: Spring::default(),
            blink: 0.0,
            next_blink: 1.0 + rng.next() * 3.0,
            wave_for: 0.0,
            wave_cool: 0.0,
            wave_pending: -1.0,
            next_event: 20.0 + rng.next() * 40.0,
            look_next: 0.0,
            look_at: (0.0, 0.0),
            cross_for: 0.0,
            sneeze: -1.0,
        }
    }
    fn head(&self) -> (f32, f32) {
        let c = snowman::centres(self.r, &self.parts, self.melt);
        (self.x + c[2].0, self.y + c[2].1)
    }
    fn alive(&self) -> bool {
        !self.melting
    }
}

#[derive(PartialEq, Clone, Copy)]
enum GState {
    Fall,
    Land,
    Open,
}

struct Gift {
    id: u32,
    x: f32,
    y: f32,
    /// bottom of the box once it has landed (it stays put as snow builds around it)
    y0: f32,
    placed: bool,
    vx: f32,
    vy: f32,
    rot: f32,
    vrot: f32,
    settle: f32,
    w: f32,
    rarity: u8,
    seed: u32,
    state: GState,
    sink: Spring,
    cap: f32,
    open_t: f32,
    lid_on: bool,
    lid: (f32, f32, f32),
    lid_v: (f32, f32, f32),
    hover: Spring,
}

impl Gift {
    fn h(&self) -> f32 {
        self.w * 0.74
    }
    fn bottom(&self) -> f32 {
        self.y + self.sink.x
    }
    fn shake_time(&self) -> f32 {
        [0.45, 0.7, 1.0, 1.4][self.rarity.min(3) as usize]
    }
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum PState {
    Idle,
    Walk,
    Sit,
    Graze,
    Chase,
    Bow,
}

struct Pet {
    id: u32,
    breed: Breed,
    seed: u32,
    x: f32,
    y: f32,
    gy: Spring,
    placed: bool,
    vx: f32,
    dir: f32,
    turn: Spring,
    phase: f32,
    state: PState,
    timer: f32,
    target: f32,
    fast: bool,
    sit: Spring,
    graze: Spring,
    bow: Spring,
    look: Spring,
    tail: Spring,
    ear: Spring,
    hop: Spring,
    blink: f32,
    next_blink: f32,
    wag: f32,
    wag_amp: Spring,
    jump: Option<(f32, f32)>,
    happy: f32,
    chase_seen: f32,
    glance: f32,
    glance_at: f32,
}

impl Pet {
    fn new(id: u32, breed: Breed, seed: u32, x: f32, rng: &mut Rng) -> Pet {
        Pet {
            id,
            breed,
            seed,
            x,
            y: 0.0,
            gy: Spring::default(),
            placed: false,
            vx: 0.0,
            dir: if rng.next() < 0.5 { -1.0 } else { 1.0 },
            turn: Spring::new(1.0),
            phase: rng.next(),
            state: PState::Idle,
            timer: 0.5 + rng.next() * 2.0,
            target: x,
            fast: false,
            sit: Spring::default(),
            graze: Spring::default(),
            bow: Spring::default(),
            look: Spring::default(),
            tail: Spring::default(),
            ear: Spring::default(),
            hop: Spring::default(),
            blink: 0.0,
            next_blink: 1.0 + rng.next() * 3.0,
            wag: 0.0,
            wag_amp: Spring::new(0.2),
            jump: None,
            happy: 0.0,
            chase_seen: 0.0,
            glance: 0.0,
            glance_at: 2.0,
        }
    }
    fn size(&self) -> f32 {
        if self.breed.is_dog() {
            1.2
        } else {
            0.95
        }
    }
}

enum BitK {
    Clump(f32),
    Confetti { col: Rgba, w: f32, h: f32, rot: f32, spin: f32, rest: bool },
    Spark { col: Rgba, r: f32 },
}

struct Bit {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    max: f32,
    k: BitK,
}

struct FlyHat {
    kind: u8,
    lights: bool,
    from: (f32, f32),
    t: f32,
    onto: u32,
    c0: u8,
    c1: u8,
}

struct Ray {
    x: f32,
    y: f32,
    t: f32,
    rarity: u8,
}

struct Sleigh {
    x: f32,
    y0: f32,
    dir: f32,
    speed: f32,
    t: f32,
    phase: f32,
    drops: Vec<f32>,
    wave: Spring,
    spark_acc: f32,
}

impl Sleigh {
    fn scale(sc: f32) -> f32 {
        sc * 1.05
    }
    fn y(&self, sc: f32) -> f32 {
        self.y0 + (self.t * 0.8).sin() * 16.0 * sc + (self.t * 2.3).sin() * 3.0 * sc
    }
    fn xf(&self, sc: f32) -> Xf {
        let k = Self::scale(sc);
        let pitch = 0.035 * (self.t * 0.8).cos();
        let (s, c) = pitch.sin_cos();
        Xf { x: self.x, y: self.y(sc), ..Xf::ID }.then(&Xf { a: self.dir * k, d: k, ..Xf::ID }).then(&Xf { a: c, b: s, c: -s, d: c, x: 0.0, y: 0.0 })
    }
}

// ---- restoring and saving ------------------------------------------------------------------

/// Put saved snowmen, presents and animals back into freshly made windows.
/// `dims` is (width, dpi scale) per window; `primary` gets the animals.
pub fn restore(sh: &mut Shared, yards: &mut [&mut Win], dims: &[(f32, f32)], primary: usize) {
    if yards.is_empty() {
        return;
    }
    let saved = sh.saved.clone();
    let last = yards.len() - 1;
    for m in &saved.snowmen {
        let wi = m.mon.min(last);
        let (w, sc) = dims[wi];
        let id = sh.id();
        let mut man = Man::new(id, (m.x * w).clamp(30.0 * sc, w - 30.0 * sc), [m.r[0] * sc, m.r[1] * sc, m.r[2] * sc], m.parts, &mut sh.rng);
        man.born = 1.0;
        man.age = 1.0;
        yards[wi].men.push(man);
    }
    for g in &saved.gifts {
        let wi = g.mon.min(last);
        let (w, sc) = dims[wi];
        let id = sh.id();
        let mut gift = new_gift(id, (g.x * w).clamp(30.0 * sc, w - 30.0 * sc), 0.0, g.rarity, g.seed, g.w.max(30.0) * sc);
        gift.state = GState::Land;
        gift.cap = g.cap;
        yards[wi].gifts.push(gift);
    }
    let pw = primary.min(last);
    let (w, sc) = dims[pw];
    // the newest dozen walk about; the rest are kept safe for later
    let start = saved.critters.len().saturating_sub(12);
    for p in &saved.critters[start..] {
        let id = sh.id();
        let x = (0.1 + 0.8 * sh.rng.next()) * w;
        let pet = Pet::new(id, Breed::from_u8(p.breed), p.seed, x.max(40.0 * sc), &mut sh.rng);
        yards[pw].pets.push(pet);
    }
}

/// Remember the current state (before windows are torn down, and for saving).
pub fn snapshot(sh: &mut Shared, yards: &[&Win], dims: &[(f32, f32)]) {
    let mut snowmen = Vec::new();
    let mut gifts = Vec::new();
    for (wi, y) in yards.iter().enumerate() {
        let (w, sc) = dims[wi];
        for m in &y.men {
            if m.melting {
                continue;
            }
            snowmen.push(SavedMan { mon: wi, x: m.x / w, r: [m.r[0] / sc, m.r[1] / sc, m.r[2] / sc], parts: m.parts });
        }
        for g in &y.gifts {
            if g.state == GState::Open {
                continue;
            }
            gifts.push(SavedGift { mon: wi, x: g.x / w, rarity: g.rarity, seed: g.seed, w: g.w / sc, cap: g.cap });
        }
    }
    sh.saved.snowmen = snowmen;
    sh.saved.gifts = gifts;
}

/// Write the yard to disk if something worth keeping changed.
pub fn save_if_due(sh: &mut Shared, yards: &[&Win], dims: &[(f32, f32)]) {
    if !sh.save_due {
        return;
    }
    sh.save_due = false;
    snapshot(sh, yards, dims);
    let dir = crate::config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(&sh.saved) {
        let tmp = dir.join("yard.json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, save_path());
        }
    }
}

fn new_gift(id: u32, x: f32, y: f32, rarity: u8, seed: u32, w: f32) -> Gift {
    Gift {
        id,
        x,
        y,
        y0: f32::NAN,
        placed: false,
        vx: 0.0,
        vy: 0.0,
        rot: 0.0,
        vrot: 0.0,
        settle: (hash(seed, 3) - 0.5) * 0.08,
        w,
        rarity,
        seed,
        state: GState::Fall,
        sink: Spring::default(),
        cap: 0.0,
        open_t: 0.0,
        lid_on: true,
        lid: (0.0, 0.0, 0.0),
        lid_v: (0.0, 0.0, 0.0),
        hover: Spring::default(),
    }
}

// ---- simulation ---------------------------------------------------------------------------------

fn toward(v: f32, target: f32, step: f32) -> f32 {
    if v < target {
        (v + step).min(target)
    } else {
        (v - step).max(target)
    }
}

/// A ball, a present or anything else hitting the snow: dig a crater, bank the rims,
/// and throw powder and clumps.
#[allow(clippy::too_many_arguments)]
fn thump(pile: &mut Pile, puffs: &mut Vec<Puff>, bits: &mut Vec<Bit>, rng: &mut Rng, c: &Ctx, x: f32, half: f32, dig: f32, force: f32) {
    let sc = c.sc;
    let surf = pile.drift_y(x);
    let reach = half * 1.4;
    let area = pile.carve(x - reach, x + reach, |cx| {
        let d = (cx - x) / reach;
        dig * (1.0 - d * d).max(0.0)
    });
    let cap = c.s.pile_depth * sc * 1.4;
    for side in [-1.0f32, 1.0] {
        pile.yard_heap(x + side * reach * 1.2, area * 0.32, half * 0.8, cap);
    }
    let n = (10.0 + 18.0 * force + half / sc * 0.6) as usize;
    for _ in 0..n.min(48) {
        let side = if rng.next() < 0.5 { -1.0 } else { 1.0 };
        let sp = (60.0 + 320.0 * rng.next()) * force.max(0.35);
        puffs.push(Puff {
            x: x + side * rng.next() * half,
            y: surf - 1.0 * sc,
            vx: side * sp * sc,
            vy: -(140.0 + 420.0 * rng.next()) * force.max(0.35) * sc,
            r: (0.9 + 2.0 * rng.next()) * sc,
        });
    }
    let m = (4.0 + 9.0 * force) as usize;
    for _ in 0..m {
        let side = if rng.next() < 0.5 { -1.0 } else { 1.0 };
        bits.push(Bit {
            x: x + side * rng.next() * half * 0.8,
            y: surf - 2.0 * sc,
            vx: side * (50.0 + 220.0 * rng.next()) * force.max(0.4) * sc,
            vy: -(160.0 + 320.0 * rng.next()) * force.max(0.4) * sc,
            life: 3.0,
            max: 3.0,
            k: BitK::Clump((1.3 + 2.4 * rng.next()) * sc),
        });
    }
}

fn sparkle(bits: &mut Vec<Bit>, rng: &mut Rng, x: f32, y: f32, n: usize, spread: f32, cols: &[Rgba], sc: f32) {
    for i in 0..n {
        let a = rng.next() * TAU;
        let sp = (30.0 + 140.0 * rng.next()) * sc;
        let col = if cols.is_empty() { hex(0xfff3c4) } else { cols[i % cols.len()] };
        bits.push(Bit {
            x: x + a.cos() * spread * rng.next(),
            y: y + a.sin() * spread * rng.next(),
            vx: a.cos() * sp,
            vy: a.sin() * sp - 30.0 * sc,
            life: 0.7 + 0.8 * rng.next(),
            max: 1.5,
            k: BitK::Spark { col, r: (4.0 + 5.0 * rng.next()) * sc },
        });
    }
}

fn confetti(bits: &mut Vec<Bit>, rng: &mut Rng, x: f32, y: f32, n: usize, cols: &[Rgba], sc: f32) {
    for i in 0..n {
        let a = -PI * (0.15 + 0.7 * rng.next());
        let sp = (220.0 + 380.0 * rng.next()) * sc;
        bits.push(Bit {
            x,
            y,
            vx: a.cos() * sp,
            vy: a.sin() * sp,
            life: 3.5 + 2.5 * rng.next(),
            max: 6.0,
            k: BitK::Confetti {
                col: cols[i % cols.len().max(1)],
                w: (2.4 + 2.0 * rng.next()) * sc,
                h: (1.3 + 1.0 * rng.next()) * sc,
                rot: rng.next() * TAU,
                spin: (rng.next() - 0.5) * 18.0,
                rest: false,
            },
        });
    }
}

/// Advance one monitor's yard.
pub fn step(sh: &mut Shared, y: &mut Win, pile: &mut Pile, puffs: &mut Vec<Puff>, c: &Ctx, drop_ball: bool, start_sleigh: bool) {
    let dt = c.dt;
    if dt <= 0.0 {
        return;
    }
    y.t += dt;
    let mut lively = false;
    let mut rng = Rng(sh.rng.0);

    // cursor, with a little smoothing on its speed (raw frame deltas are jittery)
    y.prev = y.cur;
    y.cur = c.cursor.filter(|&(x, yy)| x >= 0.0 && yy >= 0.0 && x < c.w && yy < c.h);
    let raw = match (y.cur, y.prev) {
        (Some(a), Some(b)) => ((a.0 - b.0) / dt, (a.1 - b.1) / dt),
        _ => (0.0, 0.0),
    };
    let k = 1.0 - (-dt * 30.0).exp();
    y.cv.0 += (raw.0 - y.cv.0) * k;
    y.cv.1 += (raw.1 - y.cv.1) * k;
    if y.cur.is_none() {
        y.cv = (0.0, 0.0);
    }

    if drop_ball {
        spawn_ball(sh, y, pile, &mut rng, c);
    }
    if start_sleigh && y.sleigh.is_none() {
        start_the_sleigh(y, &mut rng, c);
    }

    step_sleigh(sh, y, &mut rng, c, &mut lively);
    step_balls(sh, y, pile, puffs, &mut rng, c, &mut lively);
    step_men(sh, y, pile, puffs, &mut rng, c, &mut lively);
    step_gifts(sh, y, pile, puffs, &mut rng, c, &mut lively);
    step_pets(y, pile, &mut rng, c, &mut lively);
    step_bits(sh, y, pile, &mut rng, c, &mut lively);
    hover_and_click(sh, y, &mut rng, c);

    y.lively = lively;
    sh.rng = rng;
}

fn spawn_ball(sh: &mut Shared, y: &mut Win, pile: &Pile, rng: &mut Rng, c: &Ctx) {
    let sc = c.sc;
    if y.balls.len() + y.hops.len() >= 6 {
        return;
    }
    let r = (10.0 + 7.0 * rng.next()) * sc;
    // somewhere open: not on a snowman or a present
    let mut x = c.w * 0.5;
    for _ in 0..10 {
        x = c.w * (0.06 + 0.88 * rng.next());
        let clear = y.men.iter().all(|m| (m.x - x).abs() > m.r[0] + r + 30.0 * sc) && y.gifts.iter().all(|g| (g.x - x).abs() > g.w * 0.5 + r + 20.0 * sc);
        if clear {
            break;
        }
    }
    let _ = pile;
    y.balls.push(Ball {
        id: sh.id(),
        x,
        y: -r - 8.0 * sc,
        vx: 0.0,
        vy: 120.0 * sc,
        r,
        rot: rng.next() * TAU,
        spin: (rng.next() - 0.5) * 5.0,
        falling: true,
        stack: vec![],
        squash: Spring::default(),
        idle: 0.0,
    });
}

/// Where a snowball rests: sunk a little into the snow under it.
fn ball_rest_y(pile: &Pile, x: f32, r: f32) -> f32 {
    let surf = pile.drift_y(x);
    let d = pile.depth_at(x);
    surf + (d * 0.5).min(r * 0.3) - r
}

fn step_balls(sh: &mut Shared, y: &mut Win, pile: &mut Pile, puffs: &mut Vec<Puff>, rng: &mut Rng, c: &Ctx, lively: &mut bool) {
    let (dt, sc) = (c.dt, c.sc);
    let g = 1300.0 * sc;
    let max_r = 26.0 * sc;

    // falling
    let mut landed_on: Vec<(usize, usize)> = Vec::new();
    for i in 0..y.balls.len() {
        if !y.balls[i].falling {
            continue;
        }
        *lively = true;
        let b = &mut y.balls[i];
        b.vy = (b.vy + g * dt).min(1300.0 * sc);
        b.x += c.wind * 0.12 * dt;
        b.y += b.vy * dt;
        b.rot += b.spin * dt;
        // dropping straight onto another ball: a smaller one sits on top, a bigger one rolls off
        let (bx, by, br) = (b.x, b.y, b.r);
        let mut hit = None;
        for (j, o) in y.balls.iter().enumerate() {
            if j == i || o.falling {
                continue;
            }
            let (tx, ty, tr) = o.top();
            let (dx, dy) = (bx - tx, by - ty);
            if dx * dx + dy * dy < (br + tr) * (br + tr) * 0.9 {
                hit = Some((j, tx, tr));
                break;
            }
        }
        if let Some((j, tx, tr)) = hit {
            if y.balls[j].can_take(br) {
                landed_on.push((i, j));
            } else {
                let b = &mut y.balls[i];
                let side = if b.x >= tx { 1.0 } else { -1.0 };
                b.x = tx + side * (tr + b.r) * 0.95;
                b.vx = side * 60.0 * sc;
            }
            continue;
        }
        let b = &mut y.balls[i];
        let rest = ball_rest_y(pile, b.x, b.r);
        if b.y >= rest {
            let force = (b.vy / (1100.0 * sc)).clamp(0.3, 1.2);
            let (x, r) = (b.x, b.r);
            b.y = ball_rest_y(pile, x, r);
            b.falling = false;
            b.vy = 0.0;
            b.squash.v = -6.0 * force;
            thump(pile, puffs, &mut y.bits, rng, c, x, r, r * 0.45 * force, force);
            let b = &mut y.balls[i];
            b.y = ball_rest_y(pile, b.x, b.r);
        }
    }
    for (i, j) in landed_on.into_iter().rev() {
        let r = y.balls[i].r;
        let id = y.balls[j].id;
        let (x, yy) = (y.balls[i].x, y.balls[i].y);
        y.hops.push(Hop { r, from: (x, yy), rot: y.balls[i].rot, t: 0.75, onto: id });
        y.balls.remove(i);
    }

    // rolling on the ground
    let w = c.w;
    for b in y.balls.iter_mut().filter(|b| !b.falling) {
        b.idle += dt;
        let d = pile.depth_at(b.x);
        let slope = ((pile.drift_y(b.x + b.r * 0.6) - pile.drift_y(b.x - b.r * 0.6)) / (b.r * 1.2)).clamp(-0.7, 0.7);
        b.vx += g * 0.45 * slope * dt;
        // deeper snow drags more
        let res = (160.0 + 620.0 * (d / b.r).min(1.2)) * sc;
        if b.vx.abs() <= res * dt && slope.abs() < 0.06 {
            b.vx = 0.0;
        } else {
            b.vx -= b.vx.signum() * res * dt;
        }
        b.vx *= (-0.6 * dt).exp();
        b.vx = b.vx.clamp(-1600.0 * sc, 1600.0 * sc);
        let dx = b.vx * dt;
        b.x += dx;
        b.rot += dx / b.r;
        if b.x < b.r {
            b.x = b.r;
            b.vx = b.vx.abs() * 0.3;
        } else if b.x > w - b.r {
            b.x = w - b.r;
            b.vx = -b.vx.abs() * 0.3;
        }
        // rolling through snow packs it on, leaving a groove behind
        if dx.abs() > 0.05 && d > 0.3 && b.r < max_r {
            let half = b.r * 0.55;
            let x0 = b.x;
            let k = dx.abs() * 0.22;
            let area = pile.carve(x0 - half, x0 + half, |cx| {
                let u = (cx - x0) / half;
                k * (1.0 - u * u).max(0.0)
            });
            b.r = (b.r * b.r + area * 0.4 / PI).sqrt().min(max_r);
        }
        let rest = ball_rest_y(pile, b.x, b.r);
        b.y += (rest - b.y) * (1.0 - (-dt * 20.0).exp());
        b.squash.step(0.0, 18.0, 0.3, dt);
        if b.vx.abs() > 1.0 || b.squash.x.abs() > 0.003 || b.squash.v.abs() > 0.01 {
            *lively = true;
        }
        // an untouched ball slowly melts back into the drift
        if b.idle > 600.0 && b.stack.is_empty() {
            b.r -= 0.12 * sc * dt;
        }
    }
    y.balls.retain(|b| b.r > 4.0 * sc);

    // pushed by the cursor
    if let Some(cp) = y.cur {
        let p0 = y.prev.unwrap_or(cp);
        let cr = 6.0 * sc;
        let cv = y.cv;
        for b in y.balls.iter_mut().filter(|b| !b.falling) {
            for (bx, by, br) in b.circles() {
                // closest point on the cursor's path this frame (fast swipes can't skip through)
                let (sx, sy) = (cp.0 - p0.0, cp.1 - p0.1);
                let l2 = sx * sx + sy * sy;
                let u = if l2 > 0.0 { (((bx - p0.0) * sx + (by - p0.1) * sy) / l2).clamp(0.0, 1.0) } else { 1.0 };
                let (qx, qy) = (p0.0 + sx * u, p0.1 + sy * u);
                let (dx, dy) = (bx - qx, by - qy);
                let d = (dx * dx + dy * dy).sqrt();
                if d >= br + cr {
                    continue;
                }
                let swept = u < 1.0 && ((cp.0 - bx) * sx + (cp.1 - by) * sy) > 0.0;
                let (nx, ny) = if swept || d < 0.5 {
                    let m = (cv.0 * cv.0 + cv.1 * cv.1).sqrt().max(1e-3);
                    (cv.0 / m, cv.1 / m)
                } else {
                    (dx / d, dy / d)
                };
                // only sideways pushes move a ball along the ground
                if nx.abs() < 0.15 {
                    break;
                }
                let vn = (b.vx - cv.0) * nx + (0.0 - cv.1) * ny;
                if vn < 0.0 {
                    b.vx -= vn * 1.12 * nx;
                }
                // keep it just ahead of the cursor
                let (ex, ey) = (bx - cp.0, by - cp.1);
                let de = (ex * ex + ey * ey).sqrt();
                if swept {
                    b.x = cp.0 + nx.signum() * (br + cr) * nx.abs().max(0.6);
                } else if de < br + cr {
                    b.x += nx.signum() * (br + cr - de) * nx.abs();
                }
                b.vx = b.vx.clamp(-1600.0 * sc, 1600.0 * sc);
                b.idle = 0.0;
                *lively = true;
                break;
            }
        }
    }

    // balls against snowmen and presents
    for b in y.balls.iter_mut().filter(|b| !b.falling) {
        for m in y.men.iter_mut().filter(|m| m.alive()) {
            let reach = b.r + m.r[0] * 0.92;
            let dx = b.x - m.x;
            if dx.abs() < reach {
                let n = if dx >= 0.0 { 1.0 } else { -1.0 };
                let vin = -b.vx * n;
                if vin > 0.0 {
                    m.lean.kick(-n * (vin / sc * 0.004).min(2.0));
                    b.vx = n * vin * 0.3;
                }
                b.x = m.x + n * reach;
            }
        }
        for gft in y.gifts.iter().filter(|g| g.state != GState::Fall) {
            let reach = b.r * 0.85 + gft.w * 0.5;
            let dx = b.x - gft.x;
            if dx.abs() < reach {
                let n = if dx >= 0.0 { 1.0 } else { -1.0 };
                if -b.vx * n > 0.0 {
                    b.vx = -b.vx * 0.3;
                }
                b.x = gft.x + n * reach;
            }
        }
    }

    // balls against each other: bounce, or hop on top when pushed in hard
    let mut hop: Option<(usize, usize)> = None;
    let n = y.balls.len();
    for i in 0..n {
        for j in i + 1..n {
            if y.balls[i].falling || y.balls[j].falling {
                continue;
            }
            let (a, b) = {
                let (l, r) = y.balls.split_at_mut(j);
                (&mut l[i], &mut r[0])
            };
            let dy = a.y - b.y;
            let rr = a.r + b.r;
            let s2 = rr * rr - dy * dy;
            if s2 <= 0.0 {
                continue;
            }
            let sep = s2.sqrt();
            let dx = b.x - a.x;
            if dx.abs() >= sep {
                continue;
            }
            let nrm = if dx >= 0.0 { 1.0 } else { -1.0 };
            let vrel = (a.vx - b.vx) * nrm;
            let (ma, mb) = (a.mass(), b.mass());
            if vrel > 0.0 {
                if vrel > 70.0 * sc && hop.is_none() {
                    if a.stack.is_empty() && b.can_take(a.r) {
                        hop = Some((i, j));
                    } else if b.stack.is_empty() && a.can_take(b.r) {
                        hop = Some((j, i));
                    }
                }
                if hop.map_or(true, |(p, q)| !((p == i && q == j) || (p == j && q == i))) {
                    let e = 0.25;
                    let jimp = (1.0 + e) * vrel / (1.0 / ma + 1.0 / mb);
                    a.vx -= jimp / ma * nrm;
                    b.vx += jimp / mb * nrm;
                    a.idle = 0.0;
                    b.idle = 0.0;
                }
            }
            if hop.map_or(true, |(p, q)| !((p == i && q == j) || (p == j && q == i))) {
                let pen = sep - dx.abs();
                a.x -= nrm * pen * mb / (ma + mb);
                b.x += nrm * pen * ma / (ma + mb);
            }
        }
    }
    if let Some((s, onto)) = hop {
        let id = y.balls[onto].id;
        // the big one carries on with a little of the small one's push
        let (sv, sm) = (y.balls[s].vx, y.balls[s].mass());
        let om = y.balls[onto].mass();
        y.balls[onto].vx = (y.balls[onto].vx * om + sv * sm * 0.5) / (om + sm);
        let b = y.balls.remove(s);
        y.hops.push(Hop { r: b.r, from: (b.x, b.y), rot: b.rot, t: 0.0, onto: id });
    }

    // hops onto stacks
    let mut i = 0;
    while i < y.hops.len() {
        *lively = true;
        let hp = &mut y.hops[i];
        hp.t += dt / 0.34;
        hp.rot += dt * 6.0;
        let Some(ti) = y.balls.iter().position(|b| b.id == hp.onto) else {
            // what it was hopping onto is gone: just drop
            let hp = y.hops.remove(i);
            y.balls.push(Ball { id: sh.id(), x: hp.from.0, y: hp.from.1, vx: 0.0, vy: 0.0, r: hp.r, rot: hp.rot, spin: 1.0, falling: true, stack: vec![], squash: Spring::default(), idle: 0.0 });
            continue;
        };
        if hp.t < 1.0 {
            i += 1;
            continue;
        }
        let hp = y.hops.remove(i);
        let b = &mut y.balls[ti];
        if !b.can_take(hp.r) {
            let x = b.x + b.r + hp.r;
            y.balls.push(Ball { id: sh.id(), x, y: hp.from.1, vx: 80.0 * sc, vy: 0.0, r: hp.r, rot: hp.rot, spin: 1.0, falling: true, stack: vec![], squash: Spring::default(), idle: 0.0 });
            continue;
        }
        b.stack.push(hp.r);
        b.squash.v = -3.5;
        let (tx, ty, tr) = b.top();
        for _ in 0..8 {
            puffs.push(Puff { x: tx + (rng.next() - 0.5) * tr * 1.6, y: ty + tr * 0.7, vx: (rng.next() - 0.5) * 160.0 * sc, vy: -(60.0 + 120.0 * rng.next()) * sc, r: (0.8 + 1.2 * rng.next()) * sc });
        }
        if b.stack.len() == 2 {
            // three high: it comes alive
            let b = y.balls.remove(ti);
            let mut r = [b.r, b.stack[0], b.stack[1]];
            r.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
            let id = sh.id();
            let seed = (rng.next() * 4e9) as u32;
            let mut man = Man::new(id, b.x, r, Parts::random(seed), rng);
            man.y = b.y + b.r;
            man.placed = true;
            let head = man.head();
            sparkle(&mut y.bits, rng, head.0, head.1, 14, r[2] * 1.5, &sh.palette, sc);
            add_man(sh, y, man);
        }
    }
}

fn add_man(sh: &mut Shared, y: &mut Win, man: Man) {
    y.men.push(man);
    // no more than four at a time: the oldest melts back into the drift
    let alive = y.men.iter().filter(|m| m.alive()).count();
    if alive > 4 {
        if let Some(m) = y.men.iter_mut().filter(|m| m.alive()).max_by(|a, b| a.age.partial_cmp(&b.age).unwrap_or(std::cmp::Ordering::Equal)) {
            m.melting = true;
        }
    }
    sh.save_due = true;
}

fn step_men(sh: &mut Shared, y: &mut Win, pile: &mut Pile, puffs: &mut Vec<Puff>, rng: &mut Rng, c: &Ctx, lively: &mut bool) {
    let (dt, sc) = (c.dt, c.sc);
    let sleigh_x = y.sleigh.as_ref().map(|s| s.x);
    let cur = y.cur;
    let cv = y.cv;
    let speed = (cv.0 * cv.0 + cv.1 * cv.1).sqrt();
    let ev_scale = if sh.fast { 0.2 } else { 1.0 };
    let mut started_wave: Vec<f32> = Vec::new();
    for m in y.men.iter_mut() {
        m.age += dt;
        let surf = pile.drift_y(m.x);
        let d = pile.depth_at(m.x);
        let base = surf + (d * 0.5).min(m.r[0] * 0.28);
        if !m.placed {
            m.y = base;
            m.placed = true;
        }
        m.y += (base - m.y) * (1.0 - (-dt * 6.0).exp());
        if m.born < 1.0 {
            m.born = (m.born + dt / 1.7).min(1.0);
            *lively = true;
        }
        if m.assemble < 1.0 {
            m.assemble = (m.assemble + dt / 0.9).min(1.0);
            *lively = true;
        }
        let head = m.head();

        // eyes: the sleigh, the cursor, or wandering
        let (tx, ty) = if let Some(sx) = sleigh_x {
            (((sx - m.x) / (500.0 * sc)).clamp(-1.0, 1.0), -1.0)
        } else if let Some((cx, cy)) = cur.filter(|&(cx, cy)| (cx - head.0).abs() < 520.0 * sc && (cy - head.1).abs() < 520.0 * sc) {
            (((cx - head.0) / (220.0 * sc)).clamp(-1.0, 1.0), ((cy - head.1) / (220.0 * sc)).clamp(-1.0, 1.0))
        } else {
            m.look_next -= dt;
            if m.look_next <= 0.0 {
                m.look_next = 1.5 + rng.next() * 4.0;
                m.look_at = ((rng.next() - 0.5) * 1.4, (rng.next() - 0.6) * 0.8);
            }
            m.look_at
        };
        m.lx.step(tx, 16.0, 0.9, dt);
        m.ly.step(ty, 16.0, 0.9, dt);

        // blinking
        m.blink -= dt;
        m.next_blink -= dt;
        if m.next_blink <= 0.0 {
            m.blink = 0.12;
            m.next_blink = if rng.next() < 0.15 { 0.28 } else { 2.2 + rng.next() * 4.5 };
        }

        // waving at a nearby, gentle cursor
        m.wave_cool -= dt;
        m.wave_for -= dt;
        if m.wave_pending >= 0.0 {
            m.wave_pending -= dt;
            if m.wave_pending < 0.0 && m.wave_for <= 0.0 {
                m.wave_for = 1.4;
            }
        }
        if m.born >= 1.0 && m.wave_cool <= 0.0 {
            if let Some((cx, cy)) = cur {
                if (cx - m.x).abs() < 170.0 * sc && cy > head.1 - 160.0 * sc && cy < m.y + 20.0 * sc && speed < 500.0 * sc {
                    m.wave_for = 1.8;
                    m.wave_cool = 8.0;
                    started_wave.push(m.x);
                }
            }
        }
        if m.born < 1.0 && m.born + dt / 1.7 >= 1.0 {
            m.wave_for = 1.6;
        }

        // bumped by a fast cursor: wobble
        if let Some((cx, cy)) = cur {
            if speed > 420.0 * sc && (cx - m.x).abs() < m.r[0] && cy > head.1 - m.r[2] && cy < m.y {
                let k = (cv.0 / sc * 0.0012).clamp(-1.6, 1.6);
                if m.lean.v.abs() < 0.5 {
                    m.lean.kick(k);
                    m.hat_tilt.kick(k * 2.5);
                    m.hat_lift.kick(-60.0 * sc * k.abs());
                }
            }
        }

        // now and then: a sneeze, a gust in the hat, a flake on the nose
        m.next_event -= dt;
        if m.next_event <= 0.0 && m.born >= 1.0 && !m.melting {
            m.next_event = (30.0 + rng.next() * 70.0) * ev_scale;
            let v = rng.next();
            if v < 0.35 {
                m.sneeze = 0.0;
            } else if v < 0.7 {
                let s = if rng.next() < 0.5 { -1.0 } else { 1.0 };
                m.hat_tilt.kick(s * 3.0);
                m.hat_lift.kick(-110.0 * sc);
                m.scarf.kick(s * 2.0);
            } else {
                m.cross_for = 1.6;
            }
        }
        let mut oh = 0.0;
        let mut tilt = 0.035 * (y.t * 0.55 + m.parts.seed as f32 * 0.01).sin();
        if m.sneeze >= 0.0 {
            *lively = true;
            let t0 = m.sneeze;
            m.sneeze += dt;
            if m.sneeze < 0.65 {
                // ah... ah...
                oh = smoothstep(0.0, 0.5, m.sneeze);
                tilt -= 0.16 * oh;
            } else if t0 < 0.65 {
                // ...choo
                m.pop.kick(-240.0 * sc);
                m.hat_lift.kick(-260.0 * sc);
                m.hat_tilt.kick(if rng.next() < 0.5 { 2.5 } else { -2.5 });
                m.tilt.kick(3.0);
                for _ in 0..10 {
                    puffs.push(Puff { x: head.0 + (rng.next() - 0.5) * m.r[2], y: head.1 + m.r[2] * 0.3, vx: (rng.next() - 0.5) * 260.0 * sc, vy: -(60.0 + 160.0 * rng.next()) * sc, r: (0.8 + 1.2 * rng.next()) * sc });
                }
            }
            if m.sneeze > 1.2 {
                m.sneeze = -1.0;
            }
        }
        if m.cross_for > 0.0 {
            m.cross_for -= dt;
            *lively = true;
            if m.cross_for < 0.5 {
                tilt += 0.08 * (m.cross_for * 30.0).sin();
            }
        }
        if sleigh_x.is_some() {
            tilt -= 0.12;
        }
        m.cross.step(if m.cross_for > 0.4 { 1.0 } else { 0.0 }, 14.0, 1.0, dt);
        m.oh.step(oh, 16.0, 1.0, dt);
        m.wave.step(if m.wave_for > 0.0 { 1.0 } else { 0.0 }, 9.0, 0.75, dt);
        m.lean.step(0.0, 7.0, 0.2, dt);
        m.pop.step(0.0, 18.0, 0.32, dt);
        m.tilt.step(tilt, 8.0, 0.5, dt);
        m.hat_lift.step(0.0, 15.0, 0.38, dt);
        m.hat_tilt.step(0.0, 9.0, 0.28, dt);
        m.scarf.step(0.06 * (y.t * 1.3).sin() + c.wind / sc * 0.002, 5.0, 0.3, dt);
        if m.wave.x > 0.02 || m.lean.v.abs() > 0.02 || m.pop.v.abs() > 0.5 || m.hat_lift.v.abs() > 0.5 || m.hat_tilt.v.abs() > 0.02 {
            *lively = true;
        }

        if m.melting {
            *lively = true;
            let before = m.melt;
            m.melt = (m.melt + dt / 8.0).min(1.0);
            // the snow goes back into the drift
            let vol = (m.r[0] * m.r[0] + m.r[1] * m.r[1] + m.r[2] * m.r[2]) * 1.6;
            pile.yard_heap(m.x, vol * (m.melt - before), m.r[0] * 1.4, c.s.pile_depth * sc * 1.2);
        }
    }
    for x in started_wave {
        for m in y.men.iter_mut() {
            if (m.x - x).abs() > 1.0 && (m.x - x).abs() < 600.0 * sc && m.wave_for <= 0.0 && m.wave_pending < 0.0 {
                m.wave_pending = 0.35 + rng.next() * 0.4;
            }
        }
    }
    let before = y.men.len();
    y.men.retain(|m| m.melt < 1.0);
    if y.men.len() != before {
        sh.save_due = true;
    }
}

fn step_gifts(sh: &mut Shared, y: &mut Win, pile: &mut Pile, puffs: &mut Vec<Puff>, rng: &mut Rng, c: &Ctx, lively: &mut bool) {
    let (dt, sc) = (c.dt, c.sc);
    let mut rewards: Vec<(f32, f32, u8, f32)> = Vec::new();
    for gi in 0..y.gifts.len() {
        let g = &mut y.gifts[gi];
        match g.state {
            GState::Fall => {
                *lively = true;
                g.vy = (g.vy + 1100.0 * sc * dt).min(1200.0 * sc);
                g.vx *= (-0.5 * dt).exp();
                g.x += g.vx * dt;
                g.y += g.vy * dt;
                g.rot += g.vrot * dt;
                g.vrot += (-(g.rot - g.settle) * 6.0 - g.vrot * 1.5) * dt;
                g.x = g.x.clamp(g.w, c.w - g.w);
                let surf = pile.drift_y(g.x);
                if g.y >= surf {
                    // plunge into the powder: no bounce, the snow just swallows the bottom
                    let d = pile.depth_at(g.x);
                    let sink = (d * 0.65).min(g.h() * 0.34).min((2.0 + g.vy / sc * 0.03) * sc);
                    let force = (g.vy / (1000.0 * sc)).clamp(0.3, 1.2);
                    g.y = surf;
                    g.y0 = surf + sink;
                    g.sink = Spring { x: 0.0, v: g.vy * 0.35 };
                    g.state = GState::Land;
                    g.placed = true;
                    let (x, half) = (g.x, g.w * 0.5);
                    // the box pushes snow out to both sides
                    let cap = c.s.pile_depth * sc * 1.4;
                    pile.yard_heap(x - half - 5.0 * sc, sink * g.w * 0.28, 7.0 * sc, cap);
                    pile.yard_heap(x + half + 5.0 * sc, sink * g.w * 0.28, 7.0 * sc, cap);
                    thump(pile, puffs, &mut y.bits, rng, c, x, half * 0.8, 0.0, force);
                    sh.save_due = true;
                }
            }
            GState::Land | GState::Open => {
                let surf = pile.drift_y(g.x);
                // buried deeper than any snow here could explain: the floor moved up under
                // it (a taskbar appeared, the screen changed), so it sits on the new floor
                let buried = g.y0 - surf;
                if buried > pile.depth_at(g.x) + g.h() * 0.4 + 2.0 * sc {
                    g.placed = false;
                }
                if !g.placed || g.y0.is_nan() {
                    let d = pile.depth_at(g.x);
                    g.y0 = surf + (d * 0.65).min(g.h() * 0.34);
                    g.y = surf;
                    g.placed = true;
                }
                // stays put while snow builds around it; drops if the snow under it melts
                let bottom = g.y0.max(surf);
                let target_sink = bottom - g.y;
                g.sink.step(target_sink, 14.0, 1.0, dt);
                if (g.sink.x - target_sink).abs() > 0.3 {
                    *lively = true;
                }
                g.rot += (g.settle - g.rot) * (1.0 - (-dt * 6.0).exp());
                // snow collects on the lid while it's snowing
                if g.state == GState::Land {
                    g.cap = (g.cap + dt * (c.s.amount / 100.0).min(3.0) * c.s.pile_rate.min(3.0) / 400.0).min(1.0);
                }
                g.hover.step(if y.hover == Some(Target::Gift(g.id)) { 1.0 } else { 0.0 }, 18.0, 0.6, dt);
                if g.hover.x > 0.01 && g.hover.x < 0.99 {
                    *lively = true;
                }
            }
        }
        if g.state == GState::Open {
            *lively = true;
            let before = g.open_t;
            g.open_t += dt;
            let st = g.shake_time();
            if g.open_t < st {
                let ramp = g.open_t / st;
                g.rot = g.settle + (g.open_t * 38.0).sin() * 0.09 * ramp;
            } else if before < st {
                // pop!
                g.lid_on = false;
                let side = if rng.next() < 0.5 { -1.0 } else { 1.0 };
                g.lid = (0.0, 0.0, 0.0);
                g.lid_v = (side * 90.0 * sc, -540.0 * sc, side * 7.0);
                let top = g.bottom() - g.h();
                let mut cols = sh.palette.clone();
                if g.rarity >= 2 {
                    cols.push(hex(0xe3b34c));
                    cols.push(hex(0xfff3c4));
                }
                confetti(&mut y.bits, rng, g.x, top, 26 + 14 * g.rarity as usize, &cols, sc);
                sparkle(&mut y.bits, rng, g.x, top, 8 + 6 * g.rarity as usize, g.w * 0.5, &cols, sc);
                if g.cap > 0.05 {
                    for _ in 0..(g.cap * 14.0) as usize {
                        puffs.push(Puff { x: g.x + (rng.next() - 0.5) * g.w, y: top, vx: (rng.next() - 0.5) * 200.0 * sc, vy: -(80.0 + 200.0 * rng.next()) * sc, r: (0.9 + 1.4 * rng.next()) * sc });
                    }
                    g.cap = 0.0;
                }
                if g.rarity >= 2 {
                    y.rays.push(Ray { x: g.x, y: top, t: 0.0, rarity: g.rarity });
                }
                rewards.push((g.x, top, g.rarity, g.w));
            }
            if !g.lid_on {
                g.lid_v.1 += 1100.0 * sc * dt;
                g.lid.0 += g.lid_v.0 * dt;
                g.lid.1 += g.lid_v.1 * dt;
                g.lid.2 += g.lid_v.2 * dt;
            }
        }
    }
    let before = y.gifts.len();
    y.gifts.retain(|g| g.state != GState::Open || g.open_t < g.shake_time() + 2.6);
    if y.gifts.len() != before {
        sh.save_due = true;
    }
    for (x, top, rarity, w) in rewards {
        give_reward(sh, y, rng, c, x, top, rarity, w);
        sh.save_due = true;
    }
}

fn give_reward(sh: &mut Shared, y: &mut Win, rng: &mut Rng, c: &Ctx, x: f32, top: f32, rarity: u8, w: f32) {
    let sc = c.sc;
    match rarity {
        0 => {
            // a snowman kit, or something new for a snowman who's already here
            let alive: Vec<u32> = y.men.iter().filter(|m| m.alive() && m.born >= 1.0).map(|m| m.id).collect();
            if !alive.is_empty() && rng.next() < 0.5 {
                let onto = alive[(rng.next() * alive.len() as f32) as usize % alive.len()];
                let lights = rng.next() < 0.3;
                let kind = 1 + ((rng.next() * (snowman::HATS - 1) as f32) as u8).min(snowman::HATS - 2);
                y.hats.push(FlyHat { kind, lights, from: (x, top), t: 0.0, onto, c0: (rng.next() * 16.0) as u8, c1: (rng.next() * 16.0) as u8 });
            } else {
                let r0 = (14.0 + 4.0 * rng.next()) * sc;
                let r = [r0, r0 * (0.72 + 0.06 * rng.next()), r0 * (0.54 + 0.05 * rng.next())];
                let seed = (rng.next() * 4e9) as u32;
                let mut parts = Parts::random(seed);
                // kits always come with something fancy
                if parts.hat == 0 {
                    parts.hat = 1;
                }
                if parts.extra == 0 {
                    parts.extra = 4;
                }
                let id = sh.id();
                // stand it beside the box, never inside another snowman
                let mut mx = (x + w * 0.9 * if rng.next() < 0.5 { -1.0 } else { 1.0 }).clamp(r0 * 2.0, c.w - r0 * 2.0);
                if y.men.iter().any(|m| (m.x - mx).abs() < m.r[0] + r0) {
                    mx = x;
                }
                let mut man = Man::new(id, mx, r, parts, rng);
                man.assemble = 0.0;
                add_man(sh, y, man);
            }
        }
        _ => {
            let breed = match rarity {
                1 => Breed::Reindeer,
                2 => Breed::ConePup,
                _ => Breed::BlackDog,
            };
            let seed = (rng.next() * 4e9) as u32;
            let id = sh.id();
            let mut p = Pet::new(id, breed, seed, x, rng);
            p.y = top;
            p.placed = true;
            p.gy = Spring::new(top);
            let side = if x < c.w * 0.5 { 1.0 } else { -1.0 };
            p.dir = side;
            p.turn = Spring::new(side);
            p.jump = Some((side * 110.0 * sc, -420.0 * sc));
            p.happy = 1.0;
            y.pets.push(p);
            sh.saved.critters.push(SavedPet { breed: breed.to_u8(), seed });
        }
    }
}

fn step_pets(y: &mut Win, pile: &Pile, rng: &mut Rng, c: &Ctx, lively: &mut bool) {
    let (dt, sc) = (c.dt, c.sc);
    let sleigh = y.sleigh.as_ref().map(|s| (s.x, s.y(sc)));
    let cur = y.cur;
    let cv = y.cv;
    let cspeed = (cv.0 * cv.0 + cv.1 * cv.1).sqrt();
    for p in y.pets.iter_mut() {
        let unit = sc * p.size();
        let hl = p.breed.half_len() * unit;
        // feet sink a touch into the powder; sampled along the body so bumps don't jitter
        let ground = (pile.drift_y(p.x - hl) + 2.0 * pile.drift_y(p.x) + pile.drift_y(p.x + hl)) * 0.25 + 1.5 * unit;
        if !p.placed {
            p.y = ground;
            p.gy = Spring::new(ground);
            p.placed = true;
        }
        if let Some((jvx, jvy)) = p.jump.as_mut() {
            *lively = true;
            *jvy += 1300.0 * sc * dt;
            p.x = (p.x + *jvx * dt).clamp(30.0 * sc, c.w - 30.0 * sc);
            p.y += *jvy * dt;
            if *jvy > 0.0 && p.y >= ground {
                p.jump = None;
                p.y = ground;
                p.gy = Spring::new(ground);
                p.hop.v = 60.0 * unit;
                p.state = PState::Idle;
                p.timer = 0.9;
            }
        } else {
            p.gy.step(ground, 16.0, 1.0, dt);
            p.y = p.gy.x;
        }

        // what to do next
        p.timer -= dt;
        let wspeed = p.breed.walk_speed() * unit;
        let rspeed = p.breed.run_speed() * unit;
        // the black dog chases a cursor down by the drift
        if p.breed == Breed::BlackDog && p.jump.is_none() {
            if let Some((cx, cy)) = cur {
                if cy > c.h - 240.0 * sc && cspeed > 40.0 * sc {
                    p.chase_seen = 2.5;
                    if p.state != PState::Chase && p.state != PState::Bow {
                        p.state = PState::Chase;
                    }
                }
                if p.state == PState::Chase {
                    p.target = cx.clamp(30.0 * sc, c.w - 30.0 * sc);
                }
            }
            p.chase_seen -= dt;
            if p.state == PState::Chase && (p.chase_seen <= 0.0 || cur.is_none()) {
                p.state = PState::Idle;
                p.timer = 1.0 + rng.next() * 2.0;
            }
        }
        if p.timer <= 0.0 && matches!(p.state, PState::Idle | PState::Sit | PState::Graze | PState::Bow) {
            let v = rng.next();
            if v < 0.55 {
                p.state = PState::Walk;
                let dist = (80.0 + 380.0 * rng.next()) * sc * if rng.next() < 0.5 { -1.0 } else { 1.0 };
                p.target = (p.x + dist).clamp(40.0 * sc, c.w - 40.0 * sc);
                p.fast = rng.next() < 0.15;
                p.timer = 30.0;
            } else if v < 0.75 {
                p.state = if p.breed.is_dog() { PState::Sit } else { PState::Graze };
                p.timer = 3.0 + rng.next() * 6.0;
            } else if v < 0.85 && p.breed.is_dog() {
                p.state = PState::Graze;
                p.timer = 1.5 + rng.next() * 2.0;
            } else {
                p.state = PState::Idle;
                p.timer = 2.0 + rng.next() * 4.0;
            }
        }
        if p.state == PState::Walk && (p.target - p.x).abs() < 3.0 * sc && p.vx.abs() < 4.0 * sc {
            p.state = PState::Idle;
            p.timer = 2.0 + rng.next() * 5.0;
        }
        if p.state == PState::Chase && (p.target - p.x).abs() < 24.0 * sc && p.vx.abs() < 10.0 * sc {
            p.state = PState::Bow;
            p.timer = 1.2;
            p.happy = 1.0;
        }
        if p.state == PState::Bow && p.timer <= 0.0 && p.chase_seen > 0.0 {
            p.state = PState::Chase;
        }
        // stop for the sleigh
        let watching = sleigh.is_some() && p.state != PState::Chase;

        // movement: ease up to speed, brake to arrive, stop to turn around
        let moving = matches!(p.state, PState::Walk | PState::Chase) && !watching && p.jump.is_none();
        let mut want = 0.0;
        if moving {
            let to = p.target - p.x;
            let want_dir = if to >= 0.0 { 1.0 } else { -1.0 };
            if to.abs() > 4.0 * sc {
                if want_dir != p.dir {
                    if p.vx.abs() < 4.0 * sc {
                        p.dir = want_dir;
                    }
                } else if (p.turn.x - p.dir).abs() < 0.3 {
                    let far = to.abs() > 160.0 * sc;
                    let vmax = if p.fast || (p.state == PState::Chase && far) { rspeed } else { wspeed };
                    let acc = if vmax > wspeed { 260.0 } else { 110.0 } * unit;
                    let brake = (2.0 * acc * (to.abs() - 2.0 * sc).max(0.0)).sqrt();
                    want = p.dir * vmax.min(brake);
                }
            }
        }
        let acc = if want.abs() > wspeed * 1.1 || p.vx.abs() > wspeed * 1.1 { 260.0 } else { 120.0 } * unit;
        if p.jump.is_none() {
            p.vx = toward(p.vx, want, acc * dt);
            p.x = (p.x + p.vx * dt).clamp(25.0 * sc, c.w - 25.0 * sc);
        }
        let speed = p.vx.abs() / unit;
        let run = smoothstep(p.breed.walk_speed() * 1.25, p.breed.run_speed() * 0.85, speed);
        p.phase += p.vx.abs() * dt / (p.breed.stride(run) * unit);
        p.turn.step(p.dir, 12.0, 1.0, dt);
        if speed > 0.5 || (p.turn.x - p.dir).abs() > 0.01 {
            *lively = true;
        }

        // body language
        p.sit.step(if p.state == PState::Sit && !moving { 1.0 } else { 0.0 }, 7.0, 1.0, dt);
        p.graze.step(if p.state == PState::Graze && !watching { 1.0 } else { 0.0 }, 5.0, 1.0, dt);
        p.bow.step(if p.state == PState::Bow { 1.0 } else { 0.0 }, 9.0, 0.8, dt);
        p.hop.step(0.0, 14.0, 0.45, dt);
        let head_y = p.y - p.breed.height() * unit * 0.8;
        p.glance_at -= dt;
        if p.glance_at <= 0.0 {
            p.glance_at = 2.0 + rng.next() * 4.0;
            p.glance = (rng.next() - 0.6) * 0.5;
        }
        let mut look = p.glance * (1.0 - smoothstep(0.0, 0.5, speed / p.breed.walk_speed()));
        if let Some((_, sy)) = sleigh {
            look = ((sy - head_y) / (600.0 * sc)).clamp(-0.7, 0.0) - 0.15;
        } else if let Some((cx, cy)) = cur {
            let (dx, dy) = (cx - p.x, cy - head_y);
            if dx.abs() < 200.0 * sc && dy.abs() < 200.0 * sc {
                look = (dy / (dx.abs() + 40.0 * sc)).atan().clamp(-0.6, 0.35) * 0.7;
                p.happy = (p.happy + dt * 0.8).min(1.0);
            }
        }
        p.look.step(look, 7.0, 0.9, dt);
        p.happy = (p.happy - dt * 0.15).max(0.0);
        // tails: dogs wag (harder when happy), reindeer flick now and then
        if p.breed.is_dog() {
            p.wag += dt * (9.0 + 9.0 * p.happy);
            p.wag_amp.step(0.18 + 0.4 * p.happy + 0.15 * smoothstep(0.0, 30.0, speed), 4.0, 1.0, dt);
            p.tail.x = p.wag_amp.x * p.wag.sin();
            if p.happy > 0.05 {
                *lively = true;
            }
        } else {
            if rng.next() < dt * 0.25 {
                p.tail.kick(5.0);
            }
            p.tail.step(0.0, 14.0, 0.35, dt);
        }
        let bob = smoothstep(0.0, 20.0, speed) * 0.18 * (p.phase * TAU * 2.0).sin();
        if rng.next() < dt * 0.3 {
            p.ear.kick(if rng.next() < 0.5 { 4.0 } else { -4.0 });
        }
        p.ear.step(bob, 16.0, 0.35, dt);
        p.blink -= dt;
        p.next_blink -= dt;
        if p.next_blink <= 0.0 {
            p.blink = 0.12;
            p.next_blink = 2.0 + rng.next() * 4.0;
        }
        if p.sit.v.abs() > 0.01 || p.graze.v.abs() > 0.01 || p.bow.v.abs() > 0.01 || p.hop.v.abs() > 0.1 || p.look.v.abs() > 0.02 {
            *lively = true;
        }
    }
}

fn start_the_sleigh(y: &mut Win, rng: &mut Rng, c: &Ctx) {
    let sc = c.sc;
    let k = Sleigh::scale(sc);
    let dir = if rng.next() < 0.5 { 1.0 } else { -1.0 };
    let speed = (c.w + 700.0 * sc) / 10.5;
    let x = if dir > 0.0 { -sleigh::RIGHT * k - 30.0 * sc } else { c.w + sleigh::RIGHT * k + 30.0 * sc };
    // drop one to three presents, spaced out, not on top of anything
    let mut drops: Vec<f32> = Vec::new();
    let waiting = y.gifts.iter().filter(|g| g.state != GState::Open).count();
    let n = (1 + (rng.next() * 2.6) as usize).min(6usize.saturating_sub(waiting));
    for _ in 0..n {
        for _ in 0..12 {
            let px = c.w * (0.1 + 0.8 * rng.next());
            let ok = drops.iter().all(|d| (d - px).abs() > 140.0 * sc)
                && y.men.iter().all(|m| (m.x - px).abs() > m.r[0] + 60.0 * sc)
                && y.gifts.iter().all(|g| (g.x - px).abs() > 90.0 * sc);
            if ok {
                drops.push(px);
                break;
            }
        }
    }
    y.sleigh = Some(Sleigh { x, y0: c.h * (0.13 + 0.12 * rng.next()), dir, speed, t: 0.0, phase: rng.next(), drops, wave: Spring::default(), spark_acc: 0.0 });
}

fn step_sleigh(sh: &mut Shared, y: &mut Win, rng: &mut Rng, c: &Ctx, lively: &mut bool) {
    let (dt, sc) = (c.dt, c.sc);
    let Some(s) = y.sleigh.as_mut() else { return };
    *lively = true;
    let k = Sleigh::scale(sc);
    s.t += dt;
    s.x += s.dir * s.speed * dt;
    s.phase += dt * 1.6;
    let mid = (s.x - c.w * 0.5).abs() < c.w * 0.2;
    s.wave.step(if mid { 1.0 } else { 0.0 }, 6.0, 0.8, dt);
    let xf = s.xf(sc);
    // presents out of the sack
    let sack = xf.apply(sleigh::SACK.0, sleigh::SACK.1);
    let mut i = 0;
    while i < s.drops.len() {
        let px = s.drops[i];
        if (s.dir > 0.0 && sack.0 >= px) || (s.dir < 0.0 && sack.0 <= px) {
            s.drops.remove(i);
            let r = rng.next();
            let rarity = if r < 0.55 {
                0
            } else if r < 0.83 {
                1
            } else if r < 0.95 {
                2
            } else {
                3
            };
            let seed = (rng.next() * 4e9) as u32;
            let w = (40.0 + 12.0 * rng.next()) * sc;
            let id = sh.id();
            let mut g = new_gift(id, sack.0, sack.1, rarity, seed, w);
            g.vx = s.dir * s.speed * 0.3;
            g.vy = -60.0 * sc;
            g.vrot = s.dir * (1.0 + rng.next());
            y.gifts.push(g);
        } else {
            i += 1;
        }
    }
    // a trail of sparkles off the runners, in the lights' colours
    s.spark_acc += dt * 40.0;
    let tail = xf.apply(sleigh::TAIL.0, sleigh::TAIL.1);
    while s.spark_acc >= 1.0 {
        s.spark_acc -= 1.0;
        let pal = &sh.palette;
        let col = if rng.next() < 0.35 || pal.is_empty() { hex(0xfff3c4) } else { pal[(rng.next() * pal.len() as f32) as usize % pal.len()] };
        y.bits.push(Bit {
            x: tail.0 + (rng.next() - 0.5) * 30.0 * sc,
            y: tail.1 + (rng.next() - 0.5) * 6.0 * sc,
            vx: -s.dir * s.speed * 0.08 + (rng.next() - 0.5) * 30.0 * sc,
            vy: (10.0 + 40.0 * rng.next()) * sc,
            life: 0.8 + 1.0 * rng.next(),
            max: 1.8,
            k: BitK::Spark { col, r: (3.0 + 4.0 * rng.next()) * sc },
        });
    }
    let rear = s.x + s.dir * sleigh::LEFT * k;
    if (s.dir > 0.0 && rear > c.w + 30.0 * sc) || (s.dir < 0.0 && rear < -30.0 * sc) {
        y.sleigh = None;
    }
}

fn step_bits(sh: &mut Shared, y: &mut Win, pile: &mut Pile, rng: &mut Rng, c: &Ctx, lively: &mut bool) {
    let (dt, sc) = (c.dt, c.sc);
    let cap = c.s.pile_depth * sc * 1.3;
    let _ = rng;
    for b in y.bits.iter_mut() {
        b.life -= dt;
        match &mut b.k {
            BitK::Clump(r) => {
                b.vy += 1300.0 * sc * dt;
                b.x += b.vx * dt;
                b.y += b.vy * dt;
                if b.vy > 0.0 && b.y >= pile.drift_y(b.x) {
                    pile.yard_heap(b.x, PI * *r * *r, *r * 2.0, cap);
                    b.life = 0.0;
                }
            }
            BitK::Confetti { rot, spin, rest, .. } => {
                if !*rest {
                    b.vy = (b.vy + 700.0 * sc * dt).min(70.0 * sc);
                    b.vx *= (-2.2 * dt).exp();
                    b.x += (b.vx + (b.life * 6.0 + *rot).sin() * 28.0 * sc) * dt;
                    b.y += b.vy * dt;
                    *rot += *spin * dt;
                    if b.vy > 0.0 && b.y >= pile.drift_y(b.x) {
                        *rest = true;
                        b.y = pile.drift_y(b.x);
                        b.life = b.life.min(2.0);
                    }
                }
            }
            BitK::Spark { .. } => {
                b.vy += 40.0 * sc * dt;
                b.vx *= (-1.5 * dt).exp();
                b.x += b.vx * dt;
                b.y += b.vy * dt;
            }
        }
    }
    y.bits.retain(|b| b.life > 0.0);
    if !y.bits.is_empty() {
        *lively = true;
    }
    for r in y.rays.iter_mut() {
        r.t += dt;
    }
    y.rays.retain(|r| r.t < 2.2);
    if !y.rays.is_empty() {
        *lively = true;
    }

    // hats flying out of presents onto a snowman's head
    let mut i = 0;
    while i < y.hats.len() {
        *lively = true;
        let h = &mut y.hats[i];
        h.t += dt / 0.9;
        let Some(m) = y.men.iter_mut().find(|m| m.id == h.onto && m.alive()) else {
            y.hats.remove(i);
            continue;
        };
        if h.t >= 1.0 {
            if h.lights {
                m.parts.extra = 4;
            } else {
                m.parts.hat = h.kind;
                m.parts.c0 = h.c0;
                m.parts.c1 = h.c1;
            }
            m.hat_lift.v = 120.0 * sc;
            m.wave_for = 1.5;
            let head = m.head();
            let r2 = m.r[2];
            sparkle(&mut y.bits, &mut Rng(h.c0 as u32 * 7919 + 13), head.0, head.1 - r2, 10, r2, &sh.palette, sc);
            y.hats.remove(i);
            sh.save_due = true;
            continue;
        }
        i += 1;
    }
}

fn hover_and_click(sh: &mut Shared, y: &mut Win, rng: &mut Rng, c: &Ctx) {
    let sc = c.sc;
    let mut hov: Option<(Target, [f32; 4])> = None;
    if let Some((cx, cy)) = y.cur {
        let inside = |r: [f32; 4]| cx >= r[0] && cx < r[2] && cy >= r[1] && cy < r[3];
        for g in y.gifts.iter().filter(|g| g.state == GState::Land) {
            let b = g.bottom();
            let r = [g.x - g.w * 0.62, b - g.h() * 1.55, g.x + g.w * 0.62, b.min(g.y0)];
            if inside(r) {
                hov = Some((Target::Gift(g.id), r));
            }
        }
        if hov.is_none() {
            for p in y.pets.iter().filter(|p| p.jump.is_none()) {
                let u = sc * p.size();
                let hl = p.breed.half_len() * u + 6.0 * u;
                let r = [p.x - hl, p.y - p.breed.height() * u, p.x + hl, p.y];
                if inside(r) {
                    hov = Some((Target::Pet(p.id), r));
                }
            }
        }
        if hov.is_none() {
            for m in y.men.iter().filter(|m| m.alive() && m.born >= 1.0) {
                let r = [m.x - m.r[0], m.y - snowman::height(m.r, &m.parts), m.x + m.r[0], m.y];
                if inside(r) {
                    hov = Some((Target::Man(m.id), r));
                }
            }
        }
    }
    y.hover = hov.map(|h| h.0);
    let want_clickable = hov.is_some();
    if let Some((_, r)) = hov {
        let (ox, oy) = c.origin;
        HOVER_RECT[0].store(ox + r[0] as i32, Ordering::Relaxed);
        HOVER_RECT[1].store(oy + r[1] as i32, Ordering::Relaxed);
        HOVER_RECT[2].store(ox + r[2] as i32 + 1, Ordering::Relaxed);
        HOVER_RECT[3].store(oy + r[3] as i32 + 1, Ordering::Relaxed);
        HOVER_HWND.store(c.hwnd, Ordering::Relaxed);
    } else if HOVER_HWND.load(Ordering::Relaxed) == c.hwnd {
        HOVER_HWND.store(0, Ordering::Relaxed);
    }
    if want_clickable == y.click_through {
        y.click_through = !want_clickable;
        set_click_through(c.hwnd, y.click_through);
    }

    // a click lands on whatever is under the cursor
    if let Some((tgt, _)) = hov {
        if CLICKED.swap(false, Ordering::Relaxed) {
            match tgt {
                Target::Gift(id) => {
                    if let Some(g) = y.gifts.iter_mut().find(|g| g.id == id) {
                        g.state = GState::Open;
                        g.open_t = 0.0;
                    }
                }
                Target::Pet(id) => {
                    if let Some(p) = y.pets.iter_mut().find(|p| p.id == id) {
                        p.hop.v = -150.0 * sc * p.size();
                        p.happy = 1.0;
                        if p.breed.is_dog() && p.state != PState::Chase {
                            p.state = PState::Bow;
                            p.timer = 1.0;
                        }
                    }
                }
                Target::Man(id) => {
                    if let Some(m) = y.men.iter_mut().find(|m| m.id == id) {
                        m.pop.kick(-200.0 * sc);
                        m.hat_lift.kick(-150.0 * sc);
                        m.wave_for = 1.5;
                        let head = m.head();
                        sparkle(&mut y.bits, rng, head.0, head.1, 6, m.r[2], &sh.palette, sc);
                    }
                }
            }
        }
    }
}

/// Snow windows ignore the mouse except while the cursor is over something clickable.
fn set_click_through(hwnd: isize, on: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::*;
    if hwnd == 0 {
        return;
    }
    unsafe {
        let h = HWND(hwnd as *mut _);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let t = WS_EX_TRANSPARENT.0 as isize;
        let new = if on { ex | t } else { ex & !t };
        if new != ex {
            SetWindowLongPtrW(h, GWL_EXSTYLE, new);
        }
    }
}

/// Make sure a window is click-through again (yard switched off, window going away).
pub fn release(y: &mut Win, hwnd: isize) {
    if !y.click_through {
        y.click_through = true;
        set_click_through(hwnd, true);
    }
    if HOVER_HWND.load(Ordering::Relaxed) == hwnd {
        HOVER_HWND.store(0, Ordering::Relaxed);
    }
}

// ---- drawing ------------------------------------------------------------------------------

/// Things that stand in the drift: drawn before the pile so the snow covers their feet.
pub fn draw_back(sh: &mut Shared, y: &Win, gpu: &Gpu, c: &Ctx) {
    let sc = c.sc;
    let ink = &mut sh.ink;
    let pal = &sh.palette;
    let line = 1.25 * sc;

    for r in &y.rays {
        draw_rays(ink, gpu, r, sc);
    }
    for g in &y.gifts {
        draw_gift(ink, gpu, g, pal, y.t, line, sc);
    }
    for m in &y.men {
        let pose = snowman::Pose {
            t: y.t,
            lean: m.lean.x,
            head_tilt: m.tilt.x,
            head_pop: -m.pop.x,
            look: (m.lx.x, m.ly.x),
            blink: m.blink > 0.0,
            cross: m.cross.x,
            wave: m.wave.x.clamp(0.0, 1.2),
            hat_lift: -m.hat_lift.x,
            hat_tilt: m.hat_tilt.x,
            oh: m.oh.x.clamp(0.0, 1.0),
            scarf: m.scarf.x,
            born: m.born,
            melt: m.melt,
            twinkle: 1.0,
        };
        let a = m.assemble;
        let fade = smoothstep(0.0, 0.25, a);
        ink.begin(Xf { x: m.x, y: m.y, ..Xf::ID }, hex(snowman::INK), line, fade * (1.0 - smoothstep(0.7, 1.0, m.melt)));
        // a kit's balls pop into place bottom-up
        let k = |i: f32| pop((a * 3.2 - i).clamp(0.0, 1.0));
        let r = [m.r[0] * k(0.0).max(0.05), m.r[1] * k(0.8).max(0.05), m.r[2] * k(1.6).max(0.05)];
        snowman::draw(ink, gpu, r, &m.parts, &pose, pal);
    }
    for b in y.balls.iter().filter(|b| !b.falling) {
        draw_ball(ink, gpu, b.x, b.y, b.r, b.rot, b.squash.x, &b.stack, line);
    }
    for p in &y.pets {
        draw_pet(ink, gpu, p, y.t, line, sc);
    }
}

/// Things in the air: drawn over the snow.
pub fn draw_front(sh: &mut Shared, y: &Win, gpu: &Gpu, c: &Ctx) {
    let sc = c.sc;
    let ink = &mut sh.ink;
    let pal = &sh.palette;
    let line = 1.25 * sc;
    for b in y.balls.iter().filter(|b| b.falling) {
        draw_ball(ink, gpu, b.x, b.y, b.r, b.rot, 0.0, &[], line);
    }
    for h in &y.hops {
        let Some(t) = y.balls.iter().find(|b| b.id == h.onto) else { continue };
        let (tx, ty, tr) = t.top();
        let land = (tx, ty - (tr * 0.8 + h.r * 0.85));
        let u = h.t.clamp(0.0, 1.0);
        let e = u * u * (3.0 - 2.0 * u);
        let arc = (u * PI).sin() * (26.0 * sc + (land.0 - h.from.0).abs() * 0.25);
        let x = lerp(h.from.0, land.0, e);
        let yy = lerp(h.from.1, land.1, e) - arc;
        draw_ball(ink, gpu, x, yy, h.r, h.rot, 0.0, &[], line);
    }
    for h in &y.hats {
        let Some(m) = y.men.iter().find(|m| m.id == h.onto) else { continue };
        let head = m.head();
        let to = (head.0, head.1 - m.r[2] * 0.8);
        let u = h.t.clamp(0.0, 1.0);
        let e = u * u * (3.0 - 2.0 * u);
        let x = lerp(h.from.0, to.0, e);
        let yy = lerp(h.from.1, to.1, e) - (u * PI).sin() * 120.0 * sc;
        let col = |i: u8| if pal.is_empty() { hex(0xc23a2f) } else { pal[i as usize % pal.len()] };
        ink.begin(Xf { x, y: yy, ..Xf::ID }, hex(snowman::INK), line, 1.0);
        ink.rotate((1.0 - u) * 6.0);
        if h.lights {
            for i in 0..5 {
                let a = i as f32 / 5.0 * TAU + u * 8.0;
                ink.glow(a.cos() * 8.0 * sc, a.sin() * 8.0 * sc, 8.0 * sc, col(i), 1.0);
                ink.circle(a.cos() * 8.0 * sc, a.sin() * 8.0 * sc, 1.6 * sc, col(i));
            }
            ink.flush(gpu);
        } else {
            snowman::draw_hat(ink, gpu, h.kind, m.r[2], col(h.c0), col(h.c1));
        }
    }
    if let Some(s) = &y.sleigh {
        sleigh::draw(ink, gpu, s.xf(sc), line, s.t, s.phase, s.wave.x, pal);
    }
    // confetti, sparkles and clumps of snow
    if !y.bits.is_empty() {
        ink.begin(Xf::ID, hex(snowman::INK), 0.8 * sc, 1.0);
        for b in &y.bits {
            match &b.k {
                BitK::Clump(r) => ink.circle(b.x, b.y, *r, hex(0xf4f7fb)),
                _ => {}
            }
        }
        ink.details(true);
        for b in &y.bits {
            if let BitK::Confetti { col, w, h, rot, .. } = &b.k {
                let a = (b.life / 1.2).clamp(0.0, 1.0);
                ink.save();
                ink.translate(b.x, b.y);
                ink.rotate(*rot);
                ink.scale(1.0, (rot * 1.7).cos().abs().max(0.25));
                ink.rect(-w * 0.5, -h * 0.5, *w, *h, 0.3 * sc, alpha(*col, a));
                ink.restore();
            }
        }
        for b in &y.bits {
            if let BitK::Spark { col, r } = &b.k {
                let a = (b.life / b.max * 1.6).clamp(0.0, 1.0);
                ink.glow(b.x, b.y, *r, *col, a);
                ink.circle(b.x, b.y, r * 0.16, alpha(mix(*col, hex(0xffffff), 0.6), a));
            }
        }
        ink.details(false);
        ink.flush(gpu);
    }
}

fn draw_ball(ink: &mut Ink, gpu: &Gpu, x: f32, y: f32, r: f32, rot: f32, squash: f32, stack: &[f32], line: f32) {
    ink.begin(Xf::ID, hex(snowman::INK), line, 1.0);
    let sq = squash.clamp(-0.35, 0.35);
    // squashed from the bottom up
    let base = y + r;
    let one = |ink: &mut Ink, cx: f32, cy: f32, rr: f32, rot: f32| {
        ink.save();
        ink.translate(cx, cy);
        ink.circle(0.0, 0.0, rr, hex(0xf4f7fb));
        ink.details(true);
        ink.ell(0.17 * rr, 0.2 * rr, 0.76 * rr, 0.72 * rr, alpha(hex(0xd6e0ec), 0.75));
        ink.ell(-0.12 * rr, -0.1 * rr, 0.62 * rr, 0.58 * rr, hex(0xf4f7fb));
        // packed-snow flecks turn as it rolls
        for k in 0..5 {
            let a = rot + k as f32 * TAU / 5.0 + (k % 2) as f32 * 0.4;
            let d = rr * (0.45 + 0.12 * (k % 3) as f32);
            ink.ell_rot(a.cos() * d, a.sin() * d, rr * 0.11, rr * 0.07, a, alpha(hex(0xc3d0e0), 0.9));
        }
        ink.ell(-0.38 * rr, -0.42 * rr, 0.13 * rr, 0.08 * rr, hex(0xffffff));
        ink.details(false);
        ink.restore();
    };
    ink.save();
    ink.translate(x, base);
    ink.scale(1.0 + sq * 0.6, 1.0 - sq);
    ink.translate(-x, -base);
    one(ink, x, y, r, rot);
    let (mut cy, mut cr) = (y, r);
    for (i, &s) in stack.iter().enumerate() {
        cy -= cr * 0.8 + s * 0.85;
        cr = s;
        one(ink, x, cy, s, rot * 0.3 + i as f32);
    }
    ink.restore();
    ink.flush(gpu);
}

fn draw_pet(ink: &mut Ink, gpu: &Gpu, p: &Pet, t: f32, line: f32, sc: f32) {
    let unit = sc * p.size();
    let speed = p.vx.abs() / unit;
    let run = smoothstep(p.breed.walk_speed() * 1.25, p.breed.run_speed() * 0.85, speed);
    let amp = smoothstep(0.0, p.breed.walk_speed() * 0.55, speed);
    let tx = p.turn.x;
    // turning around: a quick flip with a little hop
    let sx = if tx.abs() < 0.12 { 0.12 * if tx < 0.0 { -1.0 } else { 1.0 } } else { tx };
    let turn_hop = (1.0 - tx.abs()).max(0.0) * 3.0 * unit;
    let xf = Xf { x: p.x, y: p.y - turn_hop, ..Xf::ID }.then(&Xf { a: sx * unit, d: unit, ..Xf::ID });
    let pose = critter::Pose {
        phase: p.phase,
        run,
        amp,
        air: p.jump.is_some(),
        sit: p.sit.x.clamp(0.0, 1.0),
        graze: p.graze.x.clamp(0.0, 1.0),
        bow: p.bow.x.clamp(0.0, 1.2),
        look: p.look.x,
        tail: p.tail.x,
        ear: p.ear.x,
        blink: p.blink > 0.0,
        hop: p.hop.x / unit,
        t,
        seed: p.seed,
    };
    ink.begin(xf, hex(0x24170f), line, 1.0);
    critter::draw(ink, gpu, p.breed, &pose, false);
}

fn draw_rays(ink: &mut Ink, gpu: &Gpu, r: &Ray, sc: f32) {
    let a = smoothstep(0.0, 0.25, r.t) * (1.0 - smoothstep(1.2, 2.2, r.t));
    let col = if r.rarity >= 3 { hex(0xffd36b) } else { hex(0xfff3c4) };
    ink.begin(Xf { x: r.x, y: r.y, ..Xf::ID }, hex(0x000000), 0.0, a);
    ink.details(true);
    let len = (90.0 + 40.0 * r.rarity as f32) * sc * (0.6 + 0.4 * smoothstep(0.0, 0.6, r.t));
    for i in 0..9 {
        let ang = -PI * (i as f32 + 0.5) / 9.0 + r.t * 0.35;
        let (s0, c0) = (ang - 0.07).sin_cos();
        let (s1, c1) = (ang + 0.07).sin_cos();
        ink.poly(&[(0.0, 0.0), (c0 * len, s0 * len), (c1 * len, s1 * len)], alpha(col, 0.22));
    }
    ink.glow(0.0, 0.0, 70.0 * sc, col, 0.9);
    ink.details(false);
    ink.flush(gpu);
}

fn draw_gift(ink: &mut Ink, gpu: &Gpu, g: &Gift, pal: &[Rgba], t: f32, line: f32, sc: f32) {
    let (w, h) = (g.w, g.h());
    let lh = h * 0.24;
    let pcol = |i: u32| if pal.is_empty() { hex(0xc23a2f) } else { pal[i as usize % pal.len()] };
    let (paper, ribbon, pattern) = match g.rarity {
        0 => (pcol((hash(g.seed, 1) * 16.0) as u32), hex(0xf6f4ef), alpha(hex(0xffffff), 0.45)),
        1 => (hex(0x2f8f5b), hex(0xc23a2f), hex(0x4fb07a)),
        2 => (hex(0x2446a8), hex(0xe3b34c), hex(0xe3b34c)),
        _ => (hex(0x15151c), hex(0xe3b34c), hex(0xe3b34c)),
    };
    let fade = if g.state == GState::Open { 1.0 - smoothstep(g.shake_time() + 1.4, g.shake_time() + 2.5, g.open_t) } else { 1.0 };
    let opened = g.state == GState::Open && g.open_t >= g.shake_time();
    let lift = if g.state == GState::Open && !opened { -((g.open_t * 19.0).sin().abs() * 2.0 * sc * (g.open_t / g.shake_time())) } else { 0.0 };
    let bottom = g.bottom() + lift + if opened { smoothstep(g.shake_time() + 1.0, g.shake_time() + 2.5, g.open_t) * h * 0.6 } else { 0.0 };
    let hov = g.hover.x;
    let grow = 1.0 + 0.05 * hov;

    // the legendary one glows from inside, gently, all the time
    if g.rarity >= 3 && !opened {
        ink.begin(Xf { x: g.x, y: bottom - h * 0.5, ..Xf::ID }, hex(0), 0.0, fade);
        ink.glow(0.0, 0.0, w * 1.1, hex(0xffd36b), 0.45 + 0.25 * (t * 2.0).sin() + 0.3 * hov);
        ink.flush(gpu);
    }

    let root = Xf { x: g.x, y: bottom, ..Xf::ID };
    ink.begin(root, hex(0x24170f), line, fade);
    ink.rotate(g.rot);
    ink.scale(grow, grow);
    // box
    ink.rect(-w * 0.5, -h, w, h, 1.5 * sc, paper);
    ink.details(true);
    match g.rarity {
        0 => {
            for row in 0..3 {
                for col in 0..4 {
                    let x = -w * 0.5 + w * (0.14 + col as f32 * 0.24) + if row % 2 == 1 { w * 0.12 } else { 0.0 };
                    if x > w * 0.46 {
                        continue;
                    }
                    ink.circle(x, -h * (0.2 + row as f32 * 0.3), w * 0.045, pattern);
                }
            }
        }
        1 => {
            for k in 0..5 {
                let x = -w * 0.5 + w * (0.08 + k as f32 * 0.21);
                ink.rect(x, -h, w * 0.07, h, 0.0, pattern);
            }
        }
        2 => {
            for k in 0..5u32 {
                let x = -w * 0.38 + w * 0.76 * hash(g.seed, 20 + k);
                let y = -h * (0.15 + 0.7 * hash(g.seed, 30 + k));
                star(ink, x, y, w * 0.06, pattern);
            }
        }
        _ => {
            // a band of gold light sliding across the black paper
            let u = ((t * 0.35 + hash(g.seed, 9)) % 1.0) * 1.8 - 0.4;
            let x0 = -w * 0.5 + u * w;
            let cl = |x: f32| x.clamp(-w * 0.5, w * 0.5);
            ink.poly(&[(cl(x0), -h), (cl(x0 + w * 0.16), -h), (cl(x0 + w * 0.16 - w * 0.3), 0.0), (cl(x0 - w * 0.3), 0.0)], alpha(hex(0xe3b34c), 0.28));
            for k in 0..4u32 {
                let x = -w * 0.4 + w * 0.8 * hash(g.seed, 40 + k);
                let y = -h * (0.15 + 0.7 * hash(g.seed, 50 + k));
                let tw = (t * 2.5 + k as f32 * 1.7).sin().max(0.0);
                star(ink, x, y, w * 0.05 * (0.5 + tw), alpha(pattern, 0.5 + 0.5 * tw));
            }
        }
    }
    ink.rect(-w * 0.09, -h, w * 0.18, h, 0.0, ribbon);
    ink.rect(-w * 0.5, -h, w * 0.08, h, 0.0, alpha(hex(0xffffff), 0.12));
    if opened {
        // looking into the open box
        ink.rect(-w * 0.46, -h - 1.0 * sc, w * 0.92, h * 0.16, 1.0 * sc, shade(paper, 0.45));
    }
    ink.details(false);

    if g.lid_on || opened {
        ink.save();
        if opened {
            ink.translate(g.lid.0, g.lid.1);
            ink.rotate(g.lid.2);
        }
        let lid_fade = if opened { 1.0 - smoothstep(0.6, 1.3, g.open_t - g.shake_time()) } else { 1.0 };
        let lw = w * 1.08;
        let col_a = |c: Rgba| alpha(c, lid_fade);
        // bow
        let by = -h - lh;
        ink.ell_rot(-w * 0.14, by - w * 0.07, w * 0.16, w * 0.1, -0.45, col_a(ribbon));
        ink.ell_rot(w * 0.14, by - w * 0.07, w * 0.16, w * 0.1, 0.45, col_a(ribbon));
        ink.rect(-lw * 0.5, -h - lh, lw, lh, 1.2 * sc, col_a(shade(paper, 0.92)));
        ink.details(true);
        ink.rect(-w * 0.09, -h - lh, w * 0.18, lh, 0.0, col_a(ribbon));
        ink.ell_rot(-w * 0.14, by - w * 0.07, w * 0.07, w * 0.04, -0.45, col_a(shade(ribbon, 0.8)));
        ink.ell_rot(w * 0.14, by - w * 0.07, w * 0.07, w * 0.04, 0.45, col_a(shade(ribbon, 0.8)));
        ink.details(false);
        ink.circle(0.0, by - w * 0.05, w * 0.06, col_a(shade(ribbon, 0.95)));
        // a cap of snow on the lid
        if g.cap > 0.02 && !opened {
            let ch = (2.0 + 5.0 * g.cap) * sc;
            let cw = lw * 0.5 * (0.6 + 0.42 * g.cap);
            ink.ell(0.0, by + 1.0 * sc, cw, ch, hex(0xf4f7fb));
            ink.ell(-cw * 0.55, by + ch * 0.2, cw * 0.4, ch * 0.9, hex(0xf4f7fb));
            ink.ell(cw * 0.5, by + ch * 0.35, cw * 0.45, ch * 0.8, hex(0xf4f7fb));
            ink.details(true);
            ink.ell(0.0, by + ch * 0.55, cw * 0.8, ch * 0.45, alpha(hex(0xd6e0ec), 0.7));
            ink.details(false);
        }
        ink.restore();
    }
    ink.flush(gpu);
}

fn star(ink: &mut Ink, x: f32, y: f32, r: f32, col: Rgba) {
    let mut pts = Vec::with_capacity(8);
    for k in 0..8 {
        let a = k as f32 * PI / 4.0 - PI / 2.0;
        let rr = if k % 2 == 0 { r } else { r * 0.38 };
        pts.push((x + a.cos() * rr, y + a.sin() * rr));
    }
    ink.poly(&pts, col);
}
