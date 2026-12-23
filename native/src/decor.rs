//! The advent finds that live in the yard but aren't on the big animal rig: things
//! that sit in the snow (a candy cane, a lamppost, a Christmas tree, a menorah...),
//! and the ones that get about on their own (a bunny that hops, a cardinal that hops
//! and flies, a penguin, an elf, a yeti and Santa, who walk).
//!
//! Everything stands on the same ground as the rest of the yard (`ground::Feet`), can
//! be picked up and dropped, and does a little something when clicked.
//! Drawing is in local units: one per DIP, ground under the middle at (0, 0), facing +x.

use crate::anim::hash;
use crate::feast::{self, Meal};
use crate::ground::{Event, Feet, Legs};
use crate::gfx::Gpu;
use crate::ink::{alpha, hex, lerp, mix, shade, smoothstep, Ink, Rgba, Spring, Xf};
use crate::snow::{Pile, Rng};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Deco {
    CandyCane,
    Gingerbread,
    Lantern,
    Wreath,
    Bunny,
    Garland,
    Cardinal,
    Teddy,
    Penguin,
    GingerHouse,
    Owl,
    Lamppost,
    Igloo,
    Elf,
    SnowGlobe,
    RemNote,
    Yeti,
    Tree,
    Santa,
    Menorah,
    // the smaller finds that fill out each day (drawn in `trinkets`); new ones go on
    // the end, since a saved yard stores each thing as its place in `ALL`
    Lollipop,
    WrappedCandy,
    Peppermint,
    GingerStar,
    GingerTree,
    YuleLog,
    Cocoa,
    CookiePlate,
    Candle,
    Stocking,
    Mitten,
    KnitHat,
    SantaHat,
    ElfHat,
    Sweater,
    Ornament,
    StarOrnament,
    JingleBell,
    Bow,
    Holly,
    Mistletoe,
    MiniTree,
    Angel,
    Nutcracker,
    RockingHorse,
    Drum,
    JackInBox,
    Top,
    Sled,
    Skates,
    Shovel,
    Snowballs,
    Partridge,
    Doves,
    Rings,
    Goose,
    Swan,
    Piper,
    Drummer,
    Pear,
    Gumdrops,
    SnowFort,
    Train,
    MusicBox,
    Fox,
    Presents,
    Fireplace,
    GiftSack,
    Kettle,
    Grinch,
    Countdown,
    // bits of food pulled off bigger things (`feast`): never on the calendar
    Marshmallow,
    Cookie,
    Gumdrop,
    Sweet,
    Berry,
    Carrot,
    Milk,
}

const ALL: [Deco; 78] = [
    Deco::CandyCane,
    Deco::Gingerbread,
    Deco::Lantern,
    Deco::Wreath,
    Deco::Bunny,
    Deco::Garland,
    Deco::Cardinal,
    Deco::Teddy,
    Deco::Penguin,
    Deco::GingerHouse,
    Deco::Owl,
    Deco::Lamppost,
    Deco::Igloo,
    Deco::Elf,
    Deco::SnowGlobe,
    Deco::RemNote,
    Deco::Yeti,
    Deco::Tree,
    Deco::Santa,
    Deco::Menorah,
    Deco::Lollipop,
    Deco::WrappedCandy,
    Deco::Peppermint,
    Deco::GingerStar,
    Deco::GingerTree,
    Deco::YuleLog,
    Deco::Cocoa,
    Deco::CookiePlate,
    Deco::Candle,
    Deco::Stocking,
    Deco::Mitten,
    Deco::KnitHat,
    Deco::SantaHat,
    Deco::ElfHat,
    Deco::Sweater,
    Deco::Ornament,
    Deco::StarOrnament,
    Deco::JingleBell,
    Deco::Bow,
    Deco::Holly,
    Deco::Mistletoe,
    Deco::MiniTree,
    Deco::Angel,
    Deco::Nutcracker,
    Deco::RockingHorse,
    Deco::Drum,
    Deco::JackInBox,
    Deco::Top,
    Deco::Sled,
    Deco::Skates,
    Deco::Shovel,
    Deco::Snowballs,
    Deco::Partridge,
    Deco::Doves,
    Deco::Rings,
    Deco::Goose,
    Deco::Swan,
    Deco::Piper,
    Deco::Drummer,
    Deco::Pear,
    Deco::Gumdrops,
    Deco::SnowFort,
    Deco::Train,
    Deco::MusicBox,
    Deco::Fox,
    Deco::Presents,
    Deco::Fireplace,
    Deco::GiftSack,
    Deco::Kettle,
    Deco::Grinch,
    Deco::Countdown,
    Deco::Marshmallow,
    Deco::Cookie,
    Deco::Gumdrop,
    Deco::Sweet,
    Deco::Berry,
    Deco::Carrot,
    Deco::Milk,
];

/// Everything is drawn a touch bigger than its sketch units.
pub const UNIT: f32 = 1.15;

/// How one that walks gets about: (top speed, stride per step cycle), sketch units.
fn gait(kind: Deco) -> (f32, f32) {
    match kind {
        Deco::Penguin => (16.0, 18.0),
        Deco::Elf => (30.0, 15.0),
        Deco::Yeti => (24.0, 30.0),
        Deco::Santa => (14.0, 16.0),
        Deco::Nutcracker => (12.0, 11.0),
        Deco::Drummer => (13.0, 11.0),
        Deco::Piper => (11.0, 12.0),
        Deco::Goose => (15.0, 13.0),
        Deco::Top => (26.0, 22.0),
        Deco::Train => (20.0, 15.0),
        Deco::Fox => (32.0, 14.0),
        Deco::Grinch => (13.0, 13.0),
        _ => (0.0, 1.0),
    }
}

impl Deco {
    pub fn to_u8(self) -> u8 {
        ALL.iter().position(|&d| d == self).unwrap_or(0) as u8
    }
    pub fn from_u8(v: u8) -> Deco {
        ALL[(v as usize).min(ALL.len() - 1)]
    }
    /// (half width, height) in sketch units.
    pub fn size(self) -> (f32, f32) {
        match self {
            Deco::CandyCane => (6.0, 31.0),
            Deco::Gingerbread => (10.0, 25.0),
            Deco::Lantern => (7.0, 25.0),
            Deco::Wreath => (13.0, 37.0),
            Deco::Bunny => (9.0, 17.0),
            Deco::Garland => (40.0, 26.0),
            Deco::Cardinal => (8.0, 14.0),
            Deco::Teddy => (11.0, 32.0),
            Deco::Penguin => (8.0, 24.0),
            Deco::GingerHouse => (23.0, 44.0),
            Deco::Owl => (8.0, 52.0),
            Deco::Lamppost => (9.0, 84.0),
            Deco::Igloo => (28.0, 28.0),
            Deco::Elf => (8.0, 38.0),
            Deco::SnowGlobe => (14.0, 32.0),
            Deco::RemNote => (26.0, 40.0),
            Deco::Yeti => (15.0, 57.0),
            Deco::Tree => (27.0, 74.0),
            Deco::Santa => (12.0, 49.0),
            Deco::Menorah => (20.0, 37.0),
            k => crate::trinkets::size(k),
        }
    }
    /// Hops about.
    pub fn hops(self) -> bool {
        matches!(self, Deco::Bunny | Deco::Cardinal | Deco::Doves | Deco::JackInBox)
    }
    /// Walks about.
    pub fn walks(self) -> bool {
        matches!(self, Deco::Penguin | Deco::Elf | Deco::Yeti | Deco::Santa | Deco::Nutcracker | Deco::Drummer | Deco::Piper | Deco::Goose | Deco::Top | Deco::Train | Deco::Fox | Deco::Grinch)
    }
    /// Gets about on its own (and turns to face where it's going).
    pub fn moves(self) -> bool {
        self.hops() || self.walks()
    }
    /// How many colour options it comes in (1: always the same look).
    pub fn colors(self) -> u32 {
        crate::trinkets::colors(self)
    }
    /// A bit of food off something bigger, that no present holds.
    pub fn is_piece(self) -> bool {
        self.to_u8() > Deco::Countdown.to_u8()
    }
    /// One of the smaller finds drawn in `trinkets`.
    pub fn is_trinket(self) -> bool {
        self.to_u8() > Deco::Menorah.to_u8()
    }
}

/// A cardinal's flight from one spot to another.
#[derive(Clone, Copy)]
struct Fly {
    from: (f32, f32),
    to: (f32, f32),
    t: f32,
    dur: f32,
}

/// Where a thing sits on something else: a hat on a head, a present on a present, a
/// rider on the sled, an ornament on the string of lights. `to` is the other one's id,
/// `kind` what it is (0 a thing, 1 an animal, 2 a snowman, 3 a present, 4 the string
/// of lights), `spot` which of its spots (`play`), and (`dx`, `dy`) where on it, for
/// spots that take a position (ornaments on branches; along the string, `dx` is the
/// share of the screen's width). A garland strung between two things keeps the second
/// one in `to2`.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mount {
    pub to: u32,
    pub kind: u8,
    pub spot: u8,
    pub dx: f32,
    pub dy: f32,
    pub to2: u32,
}

/// How a mounted thing is drawn this frame: its feet at (`x`, `y`), `k` times its own
/// size, turned `rot` and facing `flip` (+1 right).
#[derive(Clone, Copy, Debug, Default)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub k: f32,
    pub rot: f32,
    pub flip: f32,
}

pub struct Thing {
    // Yard only. Saved mounts are in sketch units, so they follow the tree as it grows.
    tree_scale: f32,
    pub branch_scale: f32,
    collapsed: bool,
    hover_remaining: f32,
    pub id: u32,
    pub kind: Deco,
    pub seed: u32,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub feet: Feet,
    /// facing, +1 right
    pub dir: f32,
    turn: Spring,
    /// carried by the mouse
    pub held: bool,
    /// tipping about its base (knocked, landed, carried)
    pub wob: Spring,
    squash: Spring,
    /// seconds since it was last clicked
    poked: f32,
    look: Spring,
    wave: Spring,
    timer: f32,
    /// hops left in this run, or (walkers) whether it's out for a walk
    hops: u8,
    phase: f32,
    fly: Option<Fly>,
    pub age: f32,
    blink: f32,
    /// sitting on something else; `place` says where, each frame (`play`)
    pub on: Option<Mount>,
    pub place: Place,
    /// hanging from the lights and kicking its legs, 0 still .. 1 hard (`play`)
    pub dangle: f32,
    /// which bits of food have been pulled off it (`feast::parts`)
    pub taken: u16,
    /// which of those have something else put in their place (`play` keeps this up)
    pub filled: u16,
    /// how big it is, times its usual size: the ones that eat grow, and a bit of food
    /// pulled off something starts out as small as it was there. `grow` follows it.
    pub size: f32,
    grow: Spring,
    /// eating this
    pub meal: Option<Meal>,
    /// it swallowed just now (the yard clears this)
    pub gulped: bool,
    /// food's being held up to it: its mouth opens
    pub offered: bool,
    hope: Spring,
}

/// What a thing sees this frame.
pub struct Env<'a> {
    pub pile: &'a Pile,
    pub sc: f32,
    pub w: f32,
    pub dt: f32,
    pub cursor: Option<(f32, f32)>,
    /// where the sleigh is, while it's going over
    pub sleigh: Option<(f32, f32)>,
}

impl Thing {
    pub fn new(id: u32, kind: Deco, seed: u32, x: f32) -> Thing {
        let dir = if hash(seed, 1) < 0.5 { -1.0 } else { 1.0 };
        Thing {
            tree_scale: 1.0,
            branch_scale: 1.0,
            collapsed: false,
            hover_remaining: 0.0,
            id,
            kind,
            seed,
            x,
            y: 0.0,
            vx: 0.0,
            feet: Feet::default(),
            dir,
            turn: Spring::new(dir),
            held: false,
            wob: Spring::default(),
            squash: Spring::default(),
            poked: 99.0,
            look: Spring::default(),
            wave: Spring::default(),
            timer: 1.0 + 3.0 * hash(seed, 2),
            hops: 0,
            phase: hash(seed, 3),
            fly: None,
            age: hash(seed, 4) * 100.0,
            blink: 0.0,
            on: None,
            place: Place { x: 0.0, y: 0.0, k: 1.0, rot: 0.0, flip: 1.0 },
            dangle: 0.0,
            taken: 0,
            filled: 0,
            size: 1.0,
            grow: Spring::new(1.0),
            meal: None,
            gulped: false,
            offered: false,
            hope: Spring::default(),
        }
    }

    /// Make it this big straight away.
    pub fn set_size(&mut self, size: f32) {
        self.size = size;
        self.grow = Spring::new(size);
    }

    /// Start out `k` times its size, and grow back to it.
    pub fn grow_from(&mut self, k: f32) {
        self.grow = Spring::new(self.size * k);
    }

    /// How filling it is, if it's food.
    pub fn portion(&self) -> Option<f32> {
        feast::portion(self.kind, self.taken)
    }

    /// Still wobbling or settling to size, after being put somewhere.
    pub fn squash_moving(&self) -> bool {
        self.squash.v.abs() > 0.05 || self.wob.v.abs() > 0.05
    }

    /// Would it eat `food` just now? Not in the air, or with its mouth full.
    pub fn would_eat(&self, food: Deco) -> bool {
        feast::likes(self.kind, food) && self.can_eat()
    }

    /// Would it eat anyone at all just now?
    pub fn can_eat(&self) -> bool {
        feast::eats(self.kind) && !self.held && self.fly.is_none() && !self.feet.busy() && self.meal.is_none_or(|m| m.t > feast::GULP + 0.6)
    }

    /// Eat something `portion` filling, which is `side` of it (-1 left, +1 right).
    pub fn eat(&mut self, meal: Meal, portion: f32, side: f32) {
        self.size = feast::fed_size(self.size, portion);
        self.meal = Some(meal);
        self.offered = false;
        self.vx = 0.0;
        self.hops = 0;
        if self.kind.moves() && self.on.is_none() {
            self.dir = if side < 0.0 { -1.0 } else { 1.0 };
        }
    }

    pub fn squash(&mut self, v: f32) {
        self.squash.kick(v);
    }

    /// Where it's drawn from: its feet at `at`, wobbling, turned to face its way, and
    /// (on something) placed by `place`.
    pub fn xf(&self, sc: f32, at: (f32, f32)) -> Xf {
        let mounted = self.on.is_some();
        let u = self.unit(sc) * if mounted { self.place.k } else { 1.0 };
        let tx = self.turn.x;
        let flip = if mounted {
            self.place.flip
        } else if self.kind.moves() {
            if tx.abs() < 0.12 {
                0.12 * tx.signum()
            } else {
                tx
            }
        } else {
            1.0
        };
        let sq = self.squash.x.clamp(-8.0, 8.0) * 0.02;
        let lean = if mounted { self.place.rot } else { 0.0 };
        Xf { x: at.0, y: at.1, ..Xf::ID }.then(&rot(lean + self.wob.x.clamp(-0.6, 0.6) * 0.18)).then(&Xf { a: flip * u * (1.0 - sq * 0.5), d: u * (1.0 + sq), ..Xf::ID }).then(&self.meal.map_or(Xf::ID, |m| feast::act(self.kind, &m).root()))
    }

    pub fn unit(&self, sc: f32) -> f32 {
        sc * UNIT * self.tree_scale * if perch(self.kind).is_some() { 1.0 } else { self.grow.x.max(0.05) }
    }

    /// One sketch unit of its head: more than `unit` for one that grows by itself.
    pub fn head_unit(&self, sc: f32) -> f32 {
        self.unit(sc) * self.big()
    }

    /// How much bigger whoever's perched on (or in, or by) it has grown; 1 for one that
    /// grows all together (that's in `unit`).
    fn big(&self) -> f32 {
        if perch(self.kind).is_some() { self.grow.x.max(0.05) } else { 1.0 }
    }

    /// Its (half width, height) in sketch units, as grown as it is.
    pub fn extent(&self) -> (f32, f32) {
        let (hw, h) = self.kind.size();
        let Some((x, y, left, right)) = perch(self.kind) else { return (hw, h) };
        let g = self.big();
        (hw.max(left * g - x).max(right * g + x), h.max(-y + (h + y) * g))
    }

    pub fn grow_tree(&mut self, fraction: Option<f32>, w: f32, h: f32, sc: f32, dt: f32) -> bool {
        if self.kind != Deco::Tree {
            return false;
        }
        let (hw, height) = self.kind.size();
        if fraction.is_none() {
            self.collapsed = false;
            self.hover_remaining = 0.0;
        }
        let expanded = if let Some(fraction) = fraction.filter(|_| self.on.is_none()) {
            ((h * fraction / height).min(w * 0.44 / hw) / (sc * UNIT)).max(1.0)
        } else {
            1.0
        };
        let target = if self.collapsed && self.hover_remaining <= 0.0 { 1.0 } else { expanded };
        let delta = target - self.tree_scale;
        self.tree_scale = if delta.abs() < 0.001 {
            target
        } else {
            self.tree_scale + delta * (1.0 - (-dt * 10.0).exp())
        };
        // Only miniaturize the decorations for a temporary collapse. Normal
        // slider changes still leave the models at their original sizes.
        let old = self.branch_scale;
        self.branch_scale = if self.collapsed || old < 1.0 {
            (self.tree_scale / expanded).min(1.0)
        } else {
            1.0
        };
        delta != 0.0 || old != self.branch_scale
    }

    pub fn large_tree(&self) -> bool {
        self.tree_scale > 1.0
    }

    pub fn toggle_tree(&mut self) {
        self.collapsed = !self.collapsed;
        self.hover_remaining = 0.0;
    }

    /// Ctrl starts a temporary expansion. Returning to the tree during the
    /// grace period keeps it open, even after releasing Ctrl.
    pub fn update_tree_hover(&mut self, over: bool, ctrl: bool, dt: f32) {
        if !self.collapsed || self.on.is_some() {
            return;
        }
        if over && (ctrl || self.hover_remaining > 0.0) {
            self.hover_remaining = 3.0;
        } else if !self.held {
            self.hover_remaining = (self.hover_remaining - dt).max(0.0);
        }
    }

    /// Only the trunk needs to stay on screen when dragging a large tree.
    pub fn drag_margin(&self, sc: f32) -> f32 {
        if self.large_tree() { self.legs(sc).half + 4.0 * sc } else { self.extent().0 * self.unit(sc) }
    }

    /// (left, top, right, bottom) to click or grab it by.
    pub fn rect(&self, sc: f32) -> [f32; 4] {
        let u = self.unit(sc) * if self.on.is_some() { self.place.k.max(0.35) } else { 1.0 };
        let (hw, h) = self.extent();
        let pad = 4.0 * sc;
        [self.x - hw * u - pad, self.y - h * u - pad, self.x + hw * u + pad, self.y + 2.0 * sc]
    }

    fn legs(&self, sc: f32) -> Legs {
        let u = self.unit(sc);
        let (hw, h) = self.kind.size();
        let walker = self.kind.walks();
        Legs {
            half: (if self.large_tree() { 4.0 * u } else { hw * u * 0.6 }).max(4.0 * sc),
            step: if walker { (h * u * 0.3).max(6.0 * sc) } else { 4.0 * sc },
            jump: if walker { (h * u * 1.4).max(46.0 * sc) } else { 0.0 },
            sink: 1.5 * sc,
            top_speed: 180.0 * sc,
        }
    }

    /// Put it down on the ground here, right away.
    pub fn place(&mut self, pile: &Pile, sc: f32) {
        let legs = self.legs(sc);
        self.feet.place(pile, &legs, self.x, &mut self.y);
    }

    /// Clicked: everything reacts in its own way.
    pub fn poke(&mut self, sc: f32) {
        self.poked = 0.0;
        self.squash.kick(-6.0);
        if self.kind.hops() || self.kind == Deco::Penguin || self.kind == Deco::Elf {
            if !self.feet.busy() && self.fly.is_none() {
                let up = if self.kind.walks() { 220.0 } else { 300.0 };
                self.feet.launch(&mut self.vx, 0.0, -up * sc);
            }
        } else if matches!(self.kind, Deco::CandyCane | Deco::Gingerbread | Deco::Wreath | Deco::SnowGlobe | Deco::Garland | Deco::RemNote) || self.kind.is_trinket() {
            self.wob.kick(if hash(self.seed, (self.age * 10.0) as u32) < 0.5 { -2.2 } else { 2.2 });
        }
    }

    /// Let go of it after carrying it: it drops, and a flick throws it a little.
    pub fn drop_from_hand(&mut self, vx: f32, vy: f32) {
        self.held = false;
        self.fly = None;
        self.feet.launch(&mut self.vx, vx, vy);
    }

    /// Get on with its meal, and with growing. True while there's anything to see.
    fn step_meal(&mut self, dt: f32) -> bool {
        self.hope.step(if self.offered { 1.0 } else { 0.0 }, 16.0, 0.8, dt);
        let mut swallowed = true;
        if let Some(m) = &mut self.meal {
            if m.step(dt) {
                self.squash.kick(9.0);
                self.gulped = true;
            }
            swallowed = m.t >= feast::GULP;
            if m.t >= feast::LEN {
                self.meal = None;
            }
            // it stays where it is till it's done
            self.hops = 0;
            self.timer = self.timer.max(0.8);
        }
        if swallowed {
            self.grow.step(self.size, 11.0, 0.38, dt);
        }
        self.meal.is_some() || self.hope.x > 0.01 || self.grow.v.abs() > 0.004 || (swallowed && (self.grow.x - self.size).abs() > 0.004)
    }

    /// One frame. Returns how hard it came down if it landed, and whether it's moving.
    pub fn step(&mut self, e: &Env, rng: &mut Rng) -> (Option<f32>, bool) {
        let (dt, sc) = (e.dt, e.sc);
        let u = self.unit(sc);
        self.age += dt;
        self.poked += dt;
        let mut busy = self.poked < 4.0;
        self.blink -= dt;
        if self.blink < -2.0 - 4.0 * hash(self.seed, (self.age * 0.3) as u32) {
            self.blink = 0.13;
        }
        let waving = matches!(self.kind, Deco::Santa | Deco::Yeti | Deco::Elf) && (e.sleigh.is_some() || self.poked < 2.5);
        self.wave.step(if waving { 1.0 } else { 0.0 }, 7.0, 0.8, dt);
        busy |= self.step_meal(dt);
        if self.held {
            self.wob.step(0.0, 9.0, 0.5, dt);
            self.phase += dt * 1.5;
            return (None, true);
        }
        let legs = self.legs(sc);
        let mut want = 0.0;
        let mut landed = None;

        // the cardinal's flights are its own
        if let Some(mut f) = self.fly {
            f.t += dt;
            let k = (f.t / f.dur).min(1.0);
            let ease = k * k * (3.0 - 2.0 * k);
            self.x = lerp(f.from.0, f.to.0, ease);
            let arc = (k * PI).sin() * (40.0 * sc + (f.to.0 - f.from.0).abs() * 0.25);
            self.y = lerp(f.from.1, f.to.1, ease) - arc;
            self.phase += dt * 9.0;
            // it turns to face the way it's flying as it takes off, not after landing
            self.turn.step(self.dir, 14.0, 1.0, dt);
            if k >= 1.0 {
                self.fly = None;
                self.place(e.pile, sc);
                self.squash.kick(-3.0);
            } else {
                self.fly = Some(f);
            }
            return (None, true);
        }

        // sitting on something: `play` keeps it where it belongs
        if self.on.is_some() {
            self.vx = 0.0;
            self.turn.step(self.dir, 14.0, 1.0, dt);
            self.wob.step(0.0, 11.0, 0.18, dt);
            self.squash.step(0.0, 18.0, 0.3, dt);
            self.look.step(0.25 * (self.age * 0.37 + hash(self.seed, 7) * 9.0).sin(), 6.0, 0.9, dt);
            if self.dangle > 0.01 {
                self.phase += dt * (0.6 + 1.6 * self.dangle);
                busy = true;
            }
            if self.wob.x.abs() > 0.002 || self.squash.x.abs() > 0.01 || self.look.v.abs() > 0.01 || (self.turn.x - self.dir).abs() > 0.01 {
                busy = true;
            }
            return (None, busy);
        }

        self.timer -= dt;
        let free = !self.feet.busy();
        let near_edge = self.x < 60.0 * sc || self.x > e.w - 60.0 * sc;
        if self.kind.hops() {
            let bird = self.kind == Deco::Cardinal;
            let small = matches!(self.kind, Deco::Cardinal | Deco::Doves);
            if free && self.timer <= 0.0 {
                if self.hops == 0 {
                    // what's next: a run of hops, a flight, or a rest
                    let v = rng.next();
                    if bird && v < 0.22 {
                        let to_x = (self.x + (rng.next() - 0.5) * 700.0 * sc).clamp(30.0 * sc, e.w - 30.0 * sc);
                        let to_y = crate::ground::stand(e.pile, to_x, legs.half * 0.5) + legs.sink;
                        self.dir = if to_x > self.x { 1.0 } else { -1.0 };
                        let dur = 0.9 + (to_x - self.x).abs() / (420.0 * sc);
                        self.fly = Some(Fly { from: (self.x, self.y), to: (to_x, to_y), t: 0.0, dur });
                        self.timer = 2.0 + 3.0 * rng.next();
                    } else if v < 0.7 {
                        self.hops = 2 + (rng.next() * 4.0) as u8;
                        if rng.next() < 0.4 || near_edge {
                            self.dir = if self.x < e.w * 0.5 { 1.0 } else { -1.0 };
                            if !near_edge && rng.next() < 0.3 {
                                self.dir = -self.dir;
                            }
                        }
                    } else {
                        self.timer = 1.5 + 4.0 * rng.next();
                    }
                }
                if self.hops > 0 && (self.turn.x - self.dir).abs() < 0.2 {
                    self.hops -= 1;
                    let (vx, vy) = match self.kind {
                        _ if small => (55.0, 170.0),
                        // the jack-in-the-box boings along, high and short
                        Deco::JackInBox => (60.0, 300.0),
                        _ => (95.0, 250.0),
                    };
                    let (mut vx, mut vy) = (vx * sc * (0.8 + 0.4 * rng.next()), vy * sc);
                    // a step up in the way (the taskbar's edge): hop high enough to clear
                    // it, or, if it's too tall, turn round
                    let g = crate::ground::GRAVITY * sc;
                    let half = legs.half * 0.5;
                    let here = crate::ground::stand(e.pile, self.x, half);
                    let reach = (vx * 2.0 * vy / g).max(legs.half * 2.5);
                    let top = (1..=4).map(|i| crate::ground::stand(e.pile, self.x + self.dir * reach * i as f32 / 4.0, half)).fold(here, f32::min);
                    let rise = here - top;
                    if rise > vy * vy / (2.0 * g) * 0.7 {
                        let up = rise + 8.0 * sc;
                        if up > 120.0 * sc {
                            self.dir = -self.dir;
                            self.hops = 0;
                            self.timer = 0.3;
                            return (None, false);
                        }
                        vy = (2.0 * g * up).sqrt();
                        // forward enough to come down clear of the edge
                        vx = vx.max(legs.half * 1.6 * g / (2.0 * vy));
                    }
                    self.feet.launch(&mut self.vx, self.dir * vx, -vy);
                    self.timer = if small { 0.12 } else { 0.18 } + 0.15 * rng.next();
                    if self.hops == 0 {
                        self.timer = 1.0 + 3.5 * rng.next();
                    }
                }
            }
        } else if self.kind.walks() {
            let (speed, _) = gait(self.kind);
            let keen = if self.kind == Deco::Santa { 0.35 } else { 0.6 };
            if free && self.timer <= 0.0 {
                if self.hops == 0 && rng.next() < keen {
                    self.hops = 1;
                    if rng.next() < 0.5 || near_edge {
                        self.dir = if self.x < e.w * 0.5 { 1.0 } else { -1.0 };
                    }
                    self.timer = 3.0 + 6.0 * rng.next();
                } else {
                    self.hops = 0;
                    self.timer = 2.0 + 5.0 * rng.next();
                }
            }
            if self.hops > 0 && (self.turn.x - self.dir).abs() < 0.2 {
                want = self.dir * speed * u;
            }
        }
        // everyone stops to watch the sleigh go over
        if let Some((sx, _)) = e.sleigh {
            if self.kind.moves() && free && self.meal.is_none() && self.vx.abs() < 2.0 * sc {
                want = 0.0;
                self.hops = 0;
                if (sx - self.x).abs() > 20.0 * sc {
                    self.dir = if sx > self.x { 1.0 } else { -1.0 };
                }
            }
        }
        let was_air = self.feet.in_air();
        let ev = self.feet.step(e.pile, &legs, &mut self.x, &mut self.y, &mut self.vx, want, self.dir, 60.0 * u, dt, sc, e.w);
        match ev {
            Event::Land(v) => {
                if !self.kind.moves() {
                    self.vx = 0.0;
                    self.wob.kick((v / (300.0 * sc)).min(3.0) * if hash(self.seed, self.age as u32) < 0.5 { -1.0 } else { 1.0 });
                }
                self.squash.kick(-(v / (120.0 * sc)).min(6.0));
                if v > 250.0 * sc || !self.kind.moves() && was_air {
                    landed = Some(v);
                }
            }
            Event::Blocked => {
                self.dir = -self.dir;
                self.hops = 0;
            }
            _ => {}
        }
        if self.kind.moves() && self.feet.busy() {
            busy = true;
        }
        if self.kind.walks() && (want != 0.0 || self.vx.abs() > 1.0) {
            let (_, stride) = gait(self.kind);
            self.phase += self.vx.abs() * dt / (stride * u);
            busy = true;
        }
        self.turn.step(self.dir, 14.0, 1.0, dt);
        self.wob.step(0.0, 11.0, 0.18, dt);
        self.squash.step(0.0, 18.0, 0.3, dt);
        if self.wob.x.abs() > 0.002 || self.squash.x.abs() > 0.01 || (self.turn.x - self.dir).abs() > 0.01 || self.wave.x > 0.01 {
            busy = true;
        }

        // where it looks: the sleigh, or the cursor when it's close, or idly about
        let head = (self.x, self.y - self.extent().1 * u * 0.85);
        let mut look = 0.25 * (self.age * 0.37 + hash(self.seed, 7) * 9.0).sin() * (self.age * 0.11).sin().signum();
        if let Some((sx, _)) = e.sleigh {
            look = ((sx - head.0) / (300.0 * sc)).clamp(-1.0, 1.0);
        } else if let Some((cx, cy)) = e.cursor {
            if (cx - head.0).abs() < 260.0 * sc && (cy - head.1).abs() < 260.0 * sc {
                look = ((cx - head.0) / (90.0 * sc)).clamp(-1.0, 1.0);
            }
        }
        self.look.step(look, 6.0, 0.9, dt);
        if self.look.v.abs() > 0.01 {
            busy = true;
        }
        (landed, busy)
    }

    pub fn draw(&self, ink: &mut Ink, gpu: &Gpu, sc: f32, line: f32, pal: &[Rgba], t: f32, candles: u8, at: (f32, f32)) {
        let xf = self.xf(sc, at);
        let line = if self.on.is_some() { line * self.place.k.sqrt().clamp(0.6, 1.0) } else { line };
        if self.large_tree() && xf.unit() >= 3.8 && ink.halo.is_none() && ink.figure_transform.is_none() {
            if gpu.draw_tree(xf.m(), |k| {
                let root = Xf { x: 29.0 * k, y: 76.0 * k, a: k, d: k, ..Xf::ID };
                ink.begin(root, hex(INK), 2.0, 1.0);
                tree(ink);
                ink.flush(gpu);
            }).is_ok() {
                return;
            }
        }
        ink.begin(xf, hex(INK), line, 1.0);
        let pose = Pose { candles, ..self.pose(sc, t) };
        draw(ink, gpu, self.kind, &pose, pal);
    }

    /// How it is this frame, for drawing (and for what sits on it to move with it).
    pub fn pose(&self, sc: f32, t: f32) -> Pose {
        let u = self.unit(sc) * if self.on.is_some() { self.place.k } else { 1.0 };
        let flip = if self.on.is_some() { self.place.flip } else if self.kind.moves() { self.turn.x.signum() } else { 1.0 };
        let (_, stride) = gait(self.kind);
        let mut pose = Pose {
            t: t + self.age,
            seed: self.seed,
            poked: self.poked,
            look: self.look.x * flip,
            phase: self.phase,
            air: self.feet.in_air() || self.fly.is_some() || self.held || self.on.is_some_and(|m| m.kind == 4),
            flying: self.fly.is_some() || (self.held && self.kind == Deco::Cardinal),
            climb: if self.fly.is_some() { 0.0 } else { (-self.feet.vy() / (400.0 * sc)).clamp(-1.0, 1.0) },
            crouch: self.feet.crouch,
            moving: if self.held { 0.6 } else if self.on.is_some() { self.dangle.max(0.0) } else { smoothstep(0.0, stride * 0.4 * u, self.vx.abs()) },
            blink: self.blink > 0.0,
            candles: 8,
            wave: self.wave.x.clamp(0.0, 1.1),
            taken: self.taken,
            filled: self.filled,
            big: self.big(),
            act: feast::Act::default(),
        };
        feast::perform(self.kind, self.meal.as_ref(), self.hope.x.clamp(0.0, 1.0), &mut pose);
        pose
    }

    /// Where its mouth is this frame, on screen.
    pub fn mouth(&self, sc: f32, t: f32) -> Option<(f32, f32)> {
        let m = feast::mouth_xf(self.kind, &self.pose(sc, t))?.0;
        Some(self.xf(sc, (self.x, self.y)).apply(m.x, m.y))
    }

    /// Where a part of it is this frame, on screen: its body (whatever its upper body
    /// does as it walks, rocks or bobs) or, `head`, its head, for one that has one
    /// that moves of its own accord.
    pub fn part_xf(&self, sc: f32, t: f32, head: bool) -> Xf {
        let pose = self.pose(sc, t);
        let root = self.xf(sc, (self.x, self.y));
        match head_xf(self.kind, &pose).filter(|_| head) {
            Some(h) => root.then(&h),
            None => root.then(&body_xf(self.kind, &pose)),
        }
    }

    /// Where its near hand is this frame, on screen, if it has one.
    pub fn hand(&self, sc: f32, t: f32, far: bool) -> Option<Xf> {
        let pose = self.pose(sc, t);
        hand_xf(self.kind, &pose, far).map(|h| self.xf(sc, (self.x, self.y)).then(&h))
    }

    /// Which hands it has that can hold things: none, the near one, or both.
    pub fn hands(&self) -> u8 {
        let p = Pose::default();
        hand_xf(self.kind, &p, false).is_some() as u8 + hand_xf(self.kind, &p, true).is_some() as u8
    }

    /// Has a head that moves of its own accord (something can sit on it).
    pub fn has_head(&self) -> bool {
        head_xf(self.kind, &Pose::default()).is_some()
    }
}

/// Creatures drawn together with something that isn't them (a tree, a post, a box, an
/// egg), which stays the size it is as they grow: where they grow from, and how far
/// they reach to the left and right of there, in sketch units.
pub fn perch(kind: Deco) -> Option<(f32, f32, f32, f32)> {
    Some(match kind {
        Deco::Partridge => (1.5, -34.2, 9.0, 11.0),
        Deco::Owl => (0.0, -28.2, 8.0, 8.0),
        Deco::JackInBox => (0.0, -16.0, 5.4, 5.4),
        // clear of the egg in front of it
        Deco::Goose => (3.0, 0.0, 18.0, 5.0),
        _ => return None,
    })
}

/// What a creature that grows by itself is drawn through.
pub fn grown(kind: Deco, p: &Pose) -> Xf {
    match perch(kind) {
        Some((x, y, ..)) if p.big > 0.0 && p.big != 1.0 => {
            // (it has to squeeze back into its box)
            let g = if kind == Deco::JackInBox { lerp(p.big, 1.0, p.act.up) } else { p.big };
            Xf { a: g, d: g, x: x * (1.0 - g), y: y * (1.0 - g), ..Xf::ID }
        }
        _ => Xf::ID,
    }
}

/// How the upper body of one that walks (or rocks) moves this frame, the same as its
/// drawing moves it, in its sketch units.
pub fn body_xf(kind: Deco, p: &Pose) -> Xf {
    let still = 1.0 - p.moving;
    let up = |y: f32| Xf { y, ..Xf::ID };
    let sc = |k: f32| Xf { a: k, d: k, ..Xf::ID };
    match kind {
        Deco::Elf => {
            let hop = every(p.t, 5.0, 0.45, p.seed) * 4.0 * still;
            let bounce = walk_bob(p, 2.6) - if p.air { 1.0 } else { 0.0 } - hop - (p.t * 3.0).sin().abs() * 0.5 * still;
            sc(1.15).then(&up(bounce))
        }
        Deco::Yeti => up(walk_bob(p, 1.8)),
        Deco::Santa => up(walk_bob(p, 1.2)),
        Deco::Penguin => {
            let still = if p.act.on { 0.0 } else { still };
            let rock = (p.phase * TAU).sin() * 0.14 * p.moving + 0.04 * (p.t * 1.3).sin() * still;
            up(-1.0 + p.crouch * 1.5).then(&rot(rock))
        }
        Deco::Nutcracker => up(walk_bob(p, 1.0)),
        Deco::Goose => grown(kind, p).then(&goose_rock(p)),
        Deco::Piper => up(walk_bob(p, 1.0)).then(&rot(0.05 * (p.t * 2.4).sin() * (1.0 - 0.5 * p.moving))),
        Deco::Drummer => {
            let beat = p.t * 2.2;
            let bounce = ((beat * TAU).sin().max(0.0) + (-(beat * TAU).sin()).max(0.0)) * 0.3;
            up(-bounce * 0.4 + walk_bob(p, 1.0))
        }
        Deco::Fox => up(walk_bob(p, 1.2)),
        Deco::Gingerbread => up(-every(p.t + 3.0, 7.0, 0.4, p.seed + 1) * 2.5).then(&rot(0.05 * (p.t * 1.4).sin())),
        Deco::Teddy => {
            let (side, flop) = teddy_flop(p);
            Xf { x: -side * 8.0 * flop, ..Xf::ID }.then(&rot(side * 1.15 * flop + 0.03 * (p.t * 0.9).sin())).then(&Xf { x: side * 8.0 * flop * 0.4, ..Xf::ID })
        }
        Deco::Bunny => {
            let air = if p.air { 1.0 } else { 0.0 };
            let lift = (every(p.t, 8.0, 2.0, p.seed) * (1.0 - air)).max(p.act.ext * 1.5);
            up(p.crouch * 1.5).then(&rot(-0.35 * p.climb * air - 0.35 * lift))
        }
        Deco::Swan => up(-(0.4 * (p.t * 1.1).sin() + crate::trinkets::jiggle(p, 1.8, 9.0) * 1.2) * 0.3),
        Deco::JackInBox => {
            let boing = crate::trinkets::jiggle(p, 3.0, 9.0);
            let air = if p.air { p.climb } else { 0.0 };
            let lean = 0.05 * (p.t * 1.6).sin() + 0.1 * boing - 0.25 * air;
            up(-16.0).then(&rot(lean)).then(&up(16.0)).then(&grown(kind, p))
        }
        Deco::Grinch => sc(1.2).then(&up(walk_bob(p, 1.6))).then(&rot(0.06 * p.moving + 0.03 * (p.t * 1.1).sin())),
        Deco::RockingHorse => {
            // it rolls along its rockers as it tips
            let rock = 0.06 * (p.t * 1.6).sin() + 0.22 * crate::trinkets::jiggle(p, 3.0, 4.5) + p.act.ext;
            let r = 34.0;
            Xf { x: r * rock, y: -r, ..Xf::ID }.then(&rot(rock)).then(&up(r))
        }
        _ => Xf::ID,
    }
}

/// A waddling goose rocks from side to side.
pub fn goose_rock(p: &Pose) -> Xf {
    Xf { x: -4.0, y: -1.0, ..Xf::ID }.then(&rot((p.phase * TAU).sin() * 0.1 * p.moving)).then(&Xf { x: 4.0, y: 1.0 + walk_bob(p, 0.8), ..Xf::ID })
}

/// Where the near hand of one with hands is this frame (the middle of its grip), the
/// same as its drawing puts it, in its sketch units.
pub fn hand_xf(kind: Deco, p: &Pose, far: bool) -> Option<Xf> {
    let still = 1.0 - p.moving;
    let body = body_xf(kind, p);
    let arm = |sx: f32, sy: f32, a: f32, len: f32| body.then(&Xf { x: sx, y: sy, ..Xf::ID }).then(&rot(a)).then(&Xf { y: len, ..Xf::ID }).then(&rot(-a));
    let at = |x: f32, y: f32| body.then(&Xf { x, y, ..Xf::ID });
    if p.act.arm > 0.0 {
        let q = Pose { act: feast::Act { arm: 0.0, ..p.act }, ..*p };
        let rest = hand_xf(kind, &q, far)?;
        let to = hand_at_mouth(kind, p, far)?;
        return Some(Xf { x: lerp(rest.x, to.0, p.act.arm), y: lerp(rest.y, to.1, p.act.arm), ..rest });
    }
    // the far hands that are out in front, where something can be held
    if far {
        return Some(match kind {
            Deco::Gingerbread => at(lerp(-9.0, -8.6, p.act.up), lerp(-15.0 + 0.6 * (p.t * 1.4).sin(), -19.0, p.act.up)),
            Deco::Teddy => at(-8.5, -13.5),
            Deco::Nutcracker => {
                let (_, fb) = crate::trinkets::strides(p);
                at(-6.7 + fb * 1.8, -12.0)
            }
            _ => return None,
        });
    }
    Some(match kind {
        Deco::Gingerbread => {
            let wave = if p.poked < 2.0 { (p.poked * 12.0).sin() * (1.0 - p.poked / 2.0) } else { every(p.t, 6.0, 1.4, p.seed) * (p.t * 9.0).sin() };
            let a = -0.35 + wave * 0.6;
            at(lerp(4.0 + 5.4 * a.cos(), 8.6, p.act.up), lerp(-14.0 + 5.4 * a.sin(), -19.0, p.act.up))
        }
        Deco::Teddy => {
            let (_, flop) = teddy_flop(p);
            let paw = every(p.t, 8.0, 1.6, p.seed) * (1.0 - flop);
            at(8.5 + paw * 2.0, -13.5 - paw * 5.0)
        }
        Deco::Penguin => {
            let flap = if p.air { 0.9 } else if p.poked < 1.2 { (p.poked * 20.0).sin() * 0.5 + 0.5 } else { every(p.t, 6.0, 0.6, p.seed) * ((p.t * 22.0).sin() * 0.4 + 0.5) };
            let a = 0.25 + flap;
            at(-2.0 - a.sin() * 4.2, -11.5 + a.cos() * 4.2)
        }
        Deco::Angel => Xf { x: 0.0, y: -13.4, ..Xf::ID },
        Deco::Elf => {
            let swing = (p.phase * TAU).sin() * 0.5 * p.moving;
            let rest = 0.35 + swing * 0.9 + 0.08 * (p.t * 2.0 + 1.0).sin() * still;
            arm(2.0, -19.5, lerp(-rest, -2.5 + (p.t * 9.0).sin() * 0.35, p.wave), 7.2)
        }
        Deco::Yeti => {
            let swing = (p.phase * TAU).sin() * 0.35 * p.moving;
            let sway = 0.06 * (p.t * 1.9).sin() * still;
            let scratch = if p.act.on { 0.0 } else { every(p.t, 9.0, 2.2, p.seed) * still * (1.0 - p.wave) };
            let scratch_a = -2.9 + (p.t * 14.0).sin() * 0.12;
            arm(6.0, -38.0, lerp(lerp(-0.1 + swing - sway, scratch_a, scratch), -2.6 + (p.t * 7.0).sin() * 0.3, p.wave), 21.0)
        }
        Deco::Santa => {
            let swing = (p.phase * TAU).sin() * 0.4 * p.moving;
            arm(5.0, -27.0, lerp(lerp(-0.2 + swing, -0.7, still * 0.6), -2.7 + (p.t * 8.0).sin() * 0.3, p.wave), 11.4)
        }
        Deco::Grinch => {
            let rub = (p.t * 6.0).sin() * (1.0 - p.moving) * every(p.t, 7.0, 2.0, p.seed);
            body.then(&Xf { x: 3.6 + rub, y: -15.4, ..Xf::ID })
        }
        Deco::Nutcracker => {
            let (fa, _) = crate::trinkets::strides(p);
            body.then(&Xf { x: lerp(6.7 + fa * 1.8, 5.0, p.act.up), y: lerp(-12.0, -29.4, p.act.up), ..Xf::ID })
        }
        _ => return None,
    })
}

/// Where a hand goes to hold food at its mouth, in its sketch units.
fn hand_at_mouth(kind: Deco, p: &Pose, far: bool) -> Option<(f32, f32)> {
    let (m, _) = feast::mouth_xf(kind, p)?;
    let (x, y) = match kind {
        Deco::Gingerbread => (if far { -3.4 } else { 3.4 }, 3.2),
        Deco::Teddy => (if far { -4.0 } else { 4.0 }, 4.0),
        Deco::Nutcracker => (if far { return None } else { 3.4 }, 3.0),
        Deco::Angel => (0.0, 3.2),
        Deco::Yeti => (5.0 + p.act.at.0 * 0.6, 4.6),
        Deco::Santa => (4.4, 3.4),
        Deco::Grinch => (2.0 + p.act.at.0, 2.6 + p.act.at.1),
        Deco::Elf => (3.2 + p.act.at.0, 2.4),
        _ => (2.0, 2.0),
    };
    Some(m.apply(x, y))
}

/// Where the head of one whose head moves of its own accord is this frame (centred on
/// it), the same as its drawing puts it, in its sketch units.
pub fn head_xf(kind: Deco, p: &Pose) -> Option<Xf> {
    let still = 1.0 - p.moving;
    let act = p.act.head();
    let at = |x: f32, y: f32, a: f32| body_xf(kind, p).then(&Xf { x, y, ..Xf::ID }).then(&rot(a)).then(&act);
    Some(match kind {
        Deco::Elf => at(1.0, -25.5, 0.08 * (p.t * 0.9).sin() * still + p.look * 0.05),
        Deco::Yeti => at(2.0, -47.0, p.look * 0.12 + 0.05 * (p.t * 0.7).sin() * still),
        Deco::Santa => at(2.0, -37.5, 0.06 * (p.t * 0.8).sin() * still),
        Deco::Penguin => at(1.2, -19.0, p.look * 0.12 + 0.1 * every(p.t, 5.3, 1.5, p.seed + 4)),
        Deco::Fox => at(7.6, -14.2, p.look * 0.08 + 0.12 * every(p.t, 5.5, 1.2, p.seed) * still),
        Deco::Gingerbread => at(0.0, -19.5, 0.0),
        Deco::Teddy => at(0.0, -24.5, 0.12 * (p.t * 0.7).sin() + p.look * 0.08),
        Deco::Bunny => at(4.0, -11.6, 0.0),
        Deco::Owl => grown(kind, p).then(&at(0.0, -48.0, 0.25 * every(p.t, 7.0, 2.0, p.seed + 5))),
        Deco::Partridge => grown(kind, p).then(&at(5.9, -44.0, 0.0)),
        Deco::Angel => at(0.0, -23.4, 0.0),
        Deco::Nutcracker => at(0.0, -26.2, 0.0),
        Deco::Piper => at(0.0, -24.0, 0.0),
        Deco::Drummer => at(0.0, -24.5, 0.0),
        Deco::Grinch => at(1.2, -26.6, 0.0),
        Deco::Goose => {
            let dip = if p.act.on { 0.0 } else { every(p.t, 6.5, 1.6, p.seed) + crate::trinkets::jiggle(p, 1.6, 8.0).abs() };
            at(2.4 + dip * 1.8, -21.4 + dip * 3.0, dip * 0.3)
        }
        Deco::Swan => at(8.6, -25.2 + (0.4 * (p.t * 1.1).sin() + crate::trinkets::jiggle(p, 1.8, 9.0) * 1.2) * 0.5, 0.0),
        Deco::JackInBox => {
            let boing = crate::trinkets::jiggle(p, 3.0, 9.0);
            let air = if p.air { p.climb } else { 0.0 };
            let ext = (7.0 + 0.6 * (p.t * 2.2).sin() + 4.0 * boing - 2.5 * air.max(0.0) + 4.0 * (-air).max(0.0) - 2.5 * p.crouch).max(2.0) + p.act.ext;
            at(0.0, -16.0 - ext - 5.2, 0.0)
        }
        Deco::RockingHorse => at(11.6, -22.4, 0.5),
        _ => return None,
    })
}

/// How big the head is (its radius, in sketch units), for one with a head.
pub fn head_r(kind: Deco) -> f32 {
    match kind {
        Deco::Elf => 4.8,
        Deco::Yeti => 8.0,
        Deco::Santa => 6.0,
        Deco::Penguin => 5.2,
        Deco::Fox => 3.8,
        Deco::Gingerbread => 5.2,
        Deco::Teddy => 7.2,
        Deco::Bunny => 3.9,
        Deco::Owl => 6.2,
        Deco::Partridge => 3.1,
        Deco::Angel => 3.5,
        Deco::Nutcracker => 3.8,
        Deco::Piper => 4.2,
        Deco::Drummer => 4.0,
        Deco::Grinch => 5.0,
        Deco::Goose => 3.0,
        Deco::Swan => 2.6,
        Deco::JackInBox => 4.6,
        Deco::RockingHorse => 4.0,
        _ => 5.0,
    }
}

/// Which side a teddy flops over to when poked, and how far over it is.
fn teddy_flop(p: &Pose) -> (f32, f32) {
    let flop = if p.poked < 3.2 { smoothstep(0.0, 0.35, p.poked) * (1.0 - smoothstep(2.2, 3.2, p.poked)) } else { 0.0 };
    (if hash(p.seed, 9) < 0.5 { -1.0 } else { 1.0 }, flop)
}

fn rot(a: f32) -> Xf {
    let (s, c) = a.sin_cos();
    Xf { a: c, b: s, c: -s, d: c, x: 0.0, y: 0.0 }
}

/// How a thing is this frame, for drawing.
#[derive(Clone, Copy, Default)]
pub struct Pose {
    pub t: f32,
    pub seed: u32,
    /// seconds since it was clicked
    pub poked: f32,
    /// -1 left .. 1 right (in its own facing)
    pub look: f32,
    /// walk cycle (counts up, one per stride) or flap cycle
    pub phase: f32,
    pub air: bool,
    pub flying: bool,
    /// -1 falling .. 1 rising
    pub climb: f32,
    pub crouch: f32,
    /// 0 standing .. 1 walking
    pub moving: f32,
    pub blink: bool,
    /// menorah candles lit, 1..=8
    pub candles: u8,
    /// an arm up waving, 0..1
    pub wave: f32,
    /// the bits of food pulled off it
    pub taken: u16,
    /// the ones of those with something else in their place
    pub filled: u16,
    /// how much bigger whoever's perched on it has grown (0: not at all; see `perch`)
    pub big: f32,
    /// what eating does to it
    pub act: feast::Act,
}

impl Pose {
    /// Standing still, for pictures.
    pub fn still(seed: u32) -> Pose {
        Pose { seed, poked: 99.0, candles: 8, ..Default::default() }
    }
}

pub(crate) const INK: u32 = 0x24170f;
pub(crate) const SNOW: u32 = 0xf4f7fb;
pub(crate) const SNOW_SHADE: u32 = 0xd6e0ec;
pub(crate) const WOOD: u32 = 0x9a6438;
pub(crate) const IRON: u32 = 0x2b2f38;
pub(crate) const WARM: u32 = 0xffd98a;
pub(crate) const GOLD: u32 = 0xe3b34c;
pub(crate) const RED: u32 = 0xc8322b;
pub(crate) const GREEN: u32 = 0x2f7a4a;
pub(crate) const SKIN: u32 = 0xf2c9a4;

pub fn draw(ink: &mut Ink, gpu: &Gpu, kind: Deco, p: &Pose, pal: &[Rgba]) {
    let (root, col, line, fade) = (ink.xf, ink.ink, ink.line, ink.fade);
    paint(ink, kind, p, pal);
    ink.flush(gpu);
    if p.act.on {
        // the food and all that goes over the top, a figure of its own
        let outer = ink.figure_transform.take();
        ink.begin(root, col, line * 0.85, fade);
        feast::garnish(ink, gpu, kind, p, pal);
        ink.flush(gpu);
        ink.figure_transform = outer;
    }
}

/// Queue a thing's shapes, without drawing them yet.
pub fn paint(ink: &mut Ink, kind: Deco, p: &Pose, pal: &[Rgba]) {
    match kind {
        Deco::CandyCane => candy_cane(ink, p),
        Deco::Gingerbread => gingerbread(ink, p, pal),
        Deco::Lantern => lantern(ink, p),
        Deco::Wreath => wreath(ink, p, pal),
        Deco::Bunny => bunny(ink, p),
        Deco::Garland => garland(ink, p, pal),
        Deco::Cardinal => cardinal(ink, p),
        Deco::Teddy => teddy(ink, p, pal),
        Deco::Penguin => penguin(ink, p, pal),
        Deco::GingerHouse => ginger_house(ink, p, pal),
        Deco::Owl => owl(ink, p),
        Deco::Lamppost => lamppost(ink, p),
        Deco::Igloo => igloo(ink, p),
        Deco::Elf => elf(ink, p),
        Deco::SnowGlobe => snow_globe(ink, p, pal),
        Deco::RemNote => remnote(ink, p),
        Deco::Yeti => yeti(ink, p),
        Deco::Tree => tree(ink),
        Deco::Santa => santa(ink, p),
        Deco::Menorah => menorah(ink, p),
        k => crate::trinkets::draw(ink, k, p, pal),
    }
}

/// How much room a picture of `kind` needs, (half width, height), for fitting it.
#[cfg(test)]
pub fn fit(kind: Deco) -> (f32, f32) {
    let (hw, h) = kind.size();
    let extra = match kind {
        Deco::GingerHouse => 12.0,
        Deco::Lamppost | Deco::Lantern | Deco::Menorah | Deco::Candle | Deco::StarOrnament => 5.0,
        Deco::Cocoa | Deco::Piper | Deco::Kettle | Deco::Train => 8.0,
        _ => 2.0,
    };
    (hw + 2.0, h + extra)
}

/// Two legs walking: hips at `hip_y`, `spread` apart, each `len` long; feet swing
/// `stride` either way while `moving`. A foot is lifted while it swings forward and
/// planted while the body passes over it. Far leg first (in `far`), then near.
#[allow(clippy::too_many_arguments)]
pub(crate) fn walk_legs(ink: &mut Ink, p: &Pose, hip_y: f32, spread: f32, len: f32, w: f32, stride: f32, col: Rgba, far: Rgba, stripes: Option<Rgba>, foot: &dyn Fn(&mut Ink, f32, f32, bool)) {
    for near in [false, true] {
        let a = p.phase * TAU + if near { 0.0 } else { PI };
        let mut fx = a.sin() * stride * p.moving;
        let mut lift = a.cos().max(0.0) * len * 0.22 * p.moving;
        if p.air {
            fx = if near { stride * 0.6 } else { -stride * 0.5 };
            lift = len * 0.25;
        }
        let hx = if near { spread * 0.5 } else { -spread * 0.5 };
        let c = if near { col } else { far };
        let (x1, y1) = (hx + fx, -lift - w * 0.3);
        ink.line(hx, hip_y, x1, y1, w, c);
        if let Some(s) = stripes {
            ink.details(true);
            for k in 1..4 {
                let u = k as f32 / 4.0;
                let (x, y) = (lerp(hx, x1, u), lerp(hip_y, y1, u));
                let (dx, dy) = ((x1 - hx) * 0.06, (y1 - hip_y) * 0.06);
                ink.line(x - dx, y - dy, x + dx, y + dy, w, if near { s } else { shade(s, 0.85) });
            }
            ink.details(false);
        }
        foot(ink, hx + fx, -lift, near);
    }
}

/// How high a walker bobs this frame (negative is up).
pub(crate) fn walk_bob(p: &Pose, amount: f32) -> f32 {
    -(p.phase * TAU * 2.0).cos().mul_add(-0.5, 0.5) * amount * p.moving
}

fn wreath(ink: &mut Ink, p: &Pose, pal: &[Rgba]) {
    let wood = hex(WOOD);
    ink.line(-9.0, 0.0, -1.5, -33.0, 2.0, wood);
    ink.line(9.0, 0.0, 1.5, -33.0, 2.0, wood);
    ink.line(-6.5, -10.0, 6.5, -10.0, 1.6, wood);
    let (cx, cy, r) = (0.0, -23.0, 10.5);
    let g0 = hex(0x2c6e45);
    let g1 = hex(0x3d8a57);
    for k in 0..20 {
        let a = TAU * k as f32 / 20.0;
        ink.circle(cx + a.cos() * r, cy + a.sin() * r, 3.7, if k % 2 == 0 { g0 } else { g1 });
    }
    ink.details(true);
    for k in 0..28 {
        let a = TAU * k as f32 / 28.0 + 0.1;
        let rr = r + (hash(p.seed, 200 + k) - 0.5) * 4.0;
        let (x, y) = (cx + a.cos() * rr, cy + a.sin() * rr);
        ink.line(x, y, x + (a + 1.2).cos() * 2.0, y + (a + 1.2).sin() * 2.0, 0.6, shade(g0, 0.7));
    }
    for k in 0..5u32 {
        let (x, y) = feast::wreath_berries(k);
        if feast::gone(p.taken, k as usize) {
            continue;
        }
        for (dx, dy) in [(0.0, 0.0), (1.3, 0.6), (-0.2, 1.3)] {
            ink.circle(x + dx, y + dy, 0.9, hex(0xd8262e));
        }
    }
    ink.details(false);
    // snow settled on the top
    for k in 0..5 {
        let a = -PI * 0.5 + (k as f32 - 2.0) * 0.32;
        ink.ell(cx + a.cos() * r, cy + a.sin() * r - 2.6, 3.4, 1.5, hex(SNOW));
    }
    // a big bow at the bottom
    let red = hex(0xc8262e);
    // the ribbon tails stir in the breeze
    let fl = 0.9 * (p.t * 2.4).sin();
    let fr = 0.9 * (p.t * 2.4 + 1.3).sin();
    ink.poly(&[(-1.0, cy + r + 2.0), (-4.5 + fl, cy + r + 10.0), (-2.0 + fl, cy + r + 9.0), (-0.5 + fl * 0.6, cy + r + 11.0)], shade(red, 0.85));
    ink.poly(&[(1.0, cy + r + 2.0), (4.5 + fr, cy + r + 10.0), (2.0 + fr, cy + r + 9.0), (0.5 + fr * 0.6, cy + r + 11.0)], shade(red, 0.85));
    ink.ell_rot(-4.0, cy + r - 0.5, 4.2, 2.6, 0.35, red);
    ink.ell_rot(4.0, cy + r - 0.5, 4.2, 2.6, -0.35, red);
    ink.circle(0.0, cy + r, 1.8, shade(red, 0.9));
    ink.details(true);
    ink.ell_rot(-4.0, cy + r - 0.5, 2.0, 1.1, 0.35, shade(red, 0.7));
    ink.ell_rot(4.0, cy + r - 0.5, 2.0, 1.1, -0.35, shade(red, 0.7));
    ink.details(false);
    // lights woven through
    for k in 0..8u32 {
        let a = TAU * k as f32 / 8.0 + 0.4;
        let (x, y) = (cx + a.cos() * (r - 1.5), cy + a.sin() * (r - 1.5));
        let tw = 0.6 + 0.4 * (p.t * 1.5 + k as f32 * 2.1).sin();
        let col = pc(pal, k);
        ink.details(true);
        ink.circle(x, y, 0.9, mix(col, hex(0xffffff), 0.4));
        ink.details(false);
        ink.glow(x, y, 4.5, col, 0.55 * tw);
    }
}

fn teddy(ink: &mut Ink, p: &Pose, pal: &[Rgba]) {
    let fur = hex(crate::trinkets::pick(p, &crate::trinkets::TEDDY_FUR));
    let light = mix(fur, hex(0xfff1dc), 0.45);
    let flop = if p.poked < 3.2 { smoothstep(0.0, 0.35, p.poked) * (1.0 - smoothstep(2.2, 3.2, p.poked)) } else { 0.0 };
    let side = if hash(p.seed, 9) < 0.5 { -1.0 } else { 1.0 };
    // a toy that's a little bit alive: it sways, tilts its head, waves a paw
    let paw = every(p.t, 8.0, 1.6, p.seed) * (1.0 - flop);
    let br = breath(p, 0.02);
    ink.save();
    ink.translate(-side * 8.0 * flop, 0.0);
    ink.rotate(side * 1.15 * flop + 0.03 * (p.t * 0.9).sin());
    ink.translate(side * 8.0 * flop * 0.4, 0.0);
    ink.ell(-5.5, -3.2, 4.0, 3.4, fur);
    ink.ell(5.5, -3.2, 4.0, 3.4, fur);
    ink.save();
    ink.translate(0.0, -3.0);
    ink.scale(1.0 + p.act.belly, br);
    ink.ell(0.0, -9.0, 8.5, 9.5, fur);
    ink.restore();
    if !p.act.on && !p.act.bare {
        ink.ell_rot(-8.5, -13.5, 2.8, 5.0, 0.45, fur);
        ink.ell_rot(8.5 + paw * 2.0, -13.5 - paw * 5.0, 2.8, 5.0, -0.45 - paw * 2.0 + paw * 0.3 * (p.t * 8.0).sin(), fur);
    }
    ink.details(true);
    ink.ell(-5.5, -2.8, 2.2, 2.2, light);
    ink.ell(5.5, -2.8, 2.2, 2.2, light);
    ink.ell(0.0, -11.0, 5.0 * (1.0 + p.act.belly), 6.0, light);
    ink.details(false);
    if p.act.on {
        // both paws up to its mouth, then rubbing its tummy
        let rub = (p.act.t * 11.0).sin() * p.act.ext;
        for s in [-1.0f32, 1.0] {
            let (x, y) = (lerp(8.5, 6.4, p.act.arm), lerp(-13.5, -17.0, p.act.arm));
            let (x, y) = (lerp(x, 5.6 + s * rub, p.act.ext), lerp(y, -10.6 + rub, p.act.ext));
            ink.ell_rot(s * x, y, 2.8, 5.0, s * (-0.45 - 0.35 * p.act.arm + 1.4 * p.act.ext), fur);
        }
    }
    let bow = pc(pal, p.seed % 4);
    ink.save();
    ink.translate(0.0, -24.5);
    ink.rotate(0.12 * (p.t * 0.7).sin() + p.look * 0.08);
    p.act.nod(ink, 0.0, 0.0);
    ink.circle(-5.6, -5.5, 2.8, fur);
    ink.circle(5.6, -5.5, 2.8, fur);
    ink.circle(0.0, 0.0, 7.2, fur);
    ink.details(true);
    ink.circle(-5.6, -5.5, 1.4, light);
    ink.circle(5.6, -5.5, 1.4, light);
    ink.ell(0.0, 2.5, 3.6, 2.7, light);
    ink.ell(0.0, 1.3, 1.3, 0.9, hex(0x2a1a12));
    ink.path(&[(-1.2, 3.5), (0.0, 4.2), (1.2, 3.5)], 0.6, hex(0x2a1a12));
    for x in [-2.6f32, 2.6] {
        if p.act.joy {
        feast::happy_eye(ink, x, -1.5, 1.3, hex(0x1a1210));
    } else if p.blink {
            ink.line(x - 0.8, -1.5, x + 0.8, -1.5, 0.6, hex(0x1a1210));
        } else {
            ink.circle(x + p.look * 0.4, -1.5, 0.95, hex(0x1a1210));
            ink.circle(x + p.look * 0.4 + 0.3, -1.9, 0.3, hex(0xffffff));
        }
    }
    ink.details(false);
    ink.restore();
    ink.poly(&[(0.0, -17.5), (-4.5, -19.5), (-4.5, -15.5)], bow);
    ink.poly(&[(0.0, -17.5), (4.5, -19.5), (4.5, -15.5)], bow);
    ink.circle(0.0, -17.5, 1.3, shade(bow, 0.85));
    ink.restore();
}

/// The near arm of one that's holding food to its mouth: from its shoulder, bent.
#[allow(clippy::too_many_arguments)]
pub(crate) fn eating_arm(ink: &mut Ink, kind: Deco, p: &Pose, shoulder: (f32, f32), len: f32, w: f32, col: Rgba, r: f32, hand: Rgba) {
    if p.act.arm <= 0.0 {
        return;
    }
    let Some(h) = hand_xf(kind, p, false) else { return };
    // the drawing is already in its body's frame
    let to = feast::inverse(&body_xf(kind, p)).apply(h.x, h.y);
    feast::bent(ink, shoulder, to, len, -1.0, w, col);
    ink.circle(to.0, to.1, r, hand);
}

fn elf(ink: &mut Ink, p: &Pose) {
    let green = hex(0x2f8f4e);
    let red = hex(0xc8322b);
    let still = 1.0 - p.moving;
    // standing about it bounces on its toes, and now and then hops on the spot
    let hop = every(p.t, 5.0, 0.45, p.seed) * 4.0 * still;
    let bounce = walk_bob(p, 2.6) - if p.air { 1.0 } else { 0.0 } - hop - (p.t * 3.0).sin().abs() * 0.5 * still;
    ink.save();
    ink.scale(1.15, 1.15);
    walk_legs(ink, p, -10.0 + bounce, 3.6, 10.0, 2.7, 4.0, hex(0xf6f4ef), hex(0xdcd8d0), Some(red), &|ink, x, y, near| {
        let c = if near { red } else { shade(red, 0.8) };
        ink.ell(x + 1.2, y - 1.0, 2.7, 1.4, c);
        ink.path(&[(x + 3.4, y - 1.2), (x + 4.8, y - 2.6), (x + 4.0, y - 3.6)], 0.9, c);
        ink.circle(x + 4.0, y - 3.8, 0.7, hex(GOLD));
    });
    ink.save();
    ink.translate(0.0, bounce);
    let swing = (p.phase * TAU).sin() * 0.5 * p.moving;
    // far arm
    if !p.act.bare {
        ink.save();
        ink.translate(-1.5, -19.5);
        ink.rotate(lerp(0.25 - swing * 0.8 + 0.1 * (p.t * 2.0).sin() * still, 2.5, p.act.up));
        ink.line(0.0, 0.0, 0.0, 6.5, 2.3, shade(green, 0.8));
        ink.circle(0.0, 7.2, 1.3, shade(hex(SKIN), 0.9));
        ink.restore();
    }
    ink.poly(&[(-4.0, -21.5), (4.0, -21.5), (6.5, -10.5), (-6.5, -10.5)], green);
    ink.details(true);
    let mut hem = Vec::new();
    for k in 0..=6 {
        hem.push((-6.5 + k as f32 * 13.0 / 6.0, if k % 2 == 0 { -10.5 } else { -12.4 }));
    }
    ink.path(&hem, 1.0, hex(GOLD));
    ink.rect(-5.2, -16.0, 10.4, 1.8, 0.4, hex(0x231a14));
    ink.rect(-1.2, -16.3, 2.4, 2.4, 0.3, hex(GOLD));
    ink.rect(-4.0, -21.5, 8.0, 1.6, 0.6, red);
    ink.details(false);
    // near arm: swings walking, rests on the hip standing, waves when it waves
    let rest = 0.35 + swing * 0.9 + 0.08 * (p.t * 2.0 + 1.0).sin() * still;
    if p.act.arm <= 0.0 && !p.act.bare {
        ink.save();
        ink.translate(2.0, -19.5);
        ink.rotate(lerp(-rest, -2.5 + (p.t * 9.0).sin() * 0.35, p.wave));
        ink.line(0.0, 0.0, 0.0, 6.5, 2.3, green);
        ink.circle(0.0, 7.2, 1.35, hex(SKIN));
        ink.restore();
    }
    // head, pointy ear, hat flopping back with a bell at the tip
    let tilt = 0.08 * (p.t * 0.9).sin() * still + p.look * 0.05;
    ink.save();
    ink.translate(1.0, -25.5);
    ink.rotate(tilt);
    p.act.nod(ink, 0.0, 0.0);
    ink.poly(&[(-3.6, 0.0), (-8.8, -2.8), (-3.4, 2.5)], hex(SKIN));
    ink.circle(0.0, 0.0, 4.8, hex(SKIN));
    let flop = (p.phase * TAU * 2.0).sin() * 1.2 * p.moving + if p.air { 2.0 } else { 0.0 } + (p.t * 2.3).sin() * 0.8 * still + hop * 0.5;
    ink.poly(&[(-4.8, -2.6), (4.4, -3.6), (-7.0 - flop, -11.8 - flop * 0.3)], red);
    ink.rect(-5.6, -4.4, 10.8, 2.6, 1.3, hex(0xf6f4ef));
    ink.circle(-7.2 - flop, -11.8 - flop * 0.3, 1.7, hex(GOLD));
    ink.details(true);
    let ex = 2.0 + p.look * 0.7;
    if p.act.joy {
        feast::happy_eye(ink, ex, -0.4, 1.3, hex(0x1a1210));
    } else if p.blink {
        ink.line(ex - 0.9, -0.4, ex + 0.9, -0.4, 0.6, hex(0x1a1210));
    } else {
        ink.circle(ex, -0.4, 0.9, hex(0x1a1210));
        ink.circle(ex + 0.3, -0.8, 0.3, hex(0xffffff));
    }
    ink.circle(2.8, 1.8, 1.2, alpha(hex(0xe57373), 0.55));
    ink.path(&[(1.8, 2.8), (3.0, 3.5), (4.2, 2.8)], 0.6, hex(0x7a3a2a));
    ink.details(false);
    ink.circle(4.7, 0.8, 1.1, hex(0xf0b896));
    ink.restore();
    eating_arm(ink, Deco::Elf, p, (2.0, -19.5), 8.2, 2.3, green, 1.35, hex(SKIN));
    ink.restore();
    ink.restore();
}

fn yeti(ink: &mut Ink, p: &Pose) {
    let fur = hex(0xf1f5fb);
    let fur_far = hex(0xdde6f1);
    let shade_fur = hex(0xc9d6e6);
    let face = hex(0x9fb3c9);
    let still = 1.0 - p.moving;
    let bounce = walk_bob(p, 1.8);
    let br = breath(p, 0.025);
    // shaggy legs: tufts down each one
    walk_legs(ink, p, -14.0 + bounce, 9.0, 14.0, 7.5, 8.0, fur, fur_far, None, &|ink, x, y, near| {
        let c = if near { fur } else { fur_far };
        ink.ell(x + 2.0, y - 1.8, 5.6, 2.6, c);
        ink.details(true);
        ink.ell(x + 2.6, y - 0.7, 4.4, 0.9, alpha(face, 0.7));
        ink.details(false);
    });
    ink.save();
    ink.translate(0.0, bounce);
    let swing = (p.phase * TAU).sin() * 0.35 * p.moving;
    let sway = 0.06 * (p.t * 1.9).sin() * still;
    // now and then it scratches its head
    let scratch = if p.act.on { 0.0 } else { every(p.t, 9.0, 2.2, p.seed) * still * (1.0 - p.wave) };
    // far arm, long and hanging
    if !p.act.bare {
        ink.save();
        ink.translate(-5.0, -38.0);
        ink.rotate(0.15 - swing + sway);
        for k in 0..3 {
            ink.circle(0.0, 4.0 + k as f32 * 6.0, 4.1, fur_far);
        }
        ink.ell(0.0, 21.0, 3.8, 3.2, fur_far);
        ink.restore();
    }
    // shaggy body: a fringe of tufts round the outline
    ink.save();
    ink.translate(0.0, -15.0);
    ink.scale(1.0 + p.act.belly, br);
    for k in 0..16 {
        let a = TAU * k as f32 / 16.0;
        ink.circle(a.cos() * 12.0, -15.0 + a.sin() * 15.0, 3.6, fur);
    }
    ink.ell(0.0, -15.0, 12.5, 15.5, fur);
    ink.details(true);
    for k in 0..9 {
        let x = (hash(p.seed, 300 + k) - 0.5) * 18.0;
        let y = -7.0 - hash(p.seed, 310 + k) * 18.0;
        ink.path(&[(x - 1.0, y - 1.6), (x, y), (x + 1.0, y - 1.6)], 0.6, shade_fur);
    }
    ink.details(false);
    ink.restore();
    // eating, the near arm goes behind the face, so as not to hide it
    if p.act.arm > 0.0 {
        if let Some(h) = hand_xf(Deco::Yeti, p, false) {
            let to = feast::inverse(&body_xf(Deco::Yeti, p)).apply(h.x, h.y);
            feast::bent(ink, (6.0, -38.0), to, 22.0, -1.0, 7.6, fur);
            ink.ell(to.0, to.1, 4.0, 3.3, fur);
        }
    }
    // head
    let look = p.look * 0.12 + 0.05 * (p.t * 0.7).sin() * still;
    ink.save();
    ink.translate(2.0, -47.0 + (br - 1.0) * -14.0);
    ink.rotate(look);
    p.act.nod(ink, 0.0, 0.0);
    for k in 0..10 {
        let a = TAU * k as f32 / 10.0;
        ink.circle(a.cos() * 8.0, a.sin() * 7.5, 2.7, fur);
    }
    ink.circle(0.0, 0.0, 8.6, fur);
    ink.details(true);
    ink.ell(3.0, 1.5, 5.6, 5.4, face);
    let ex = p.look * 0.6;
    if p.act.joy {
        feast::happy_eye(ink, 2.0 + ex, -1.0, 1.4, hex(0x1a2230));
        feast::happy_eye(ink, 6.0 + ex, -1.0, 1.4, hex(0x1a2230));
    } else if p.blink {
        ink.line(1.0 + ex, -1.0, 3.0 + ex, -1.0, 0.7, hex(0x1a2230));
        ink.line(5.0 + ex, -1.0, 7.0 + ex, -1.0, 0.7, hex(0x1a2230));
    } else {
        for x in [2.0f32, 6.0] {
            ink.circle(x + ex, -1.0, 1.15, hex(0x1a2230));
            ink.circle(x + ex + 0.35, -1.4, 0.38, hex(0xffffff));
        }
    }
    ink.line(0.6, -3.2, 3.0, -3.6 - scratch * 0.6, 0.8, shade(face, 0.6));
    ink.line(4.8, -3.6 - scratch * 0.6, 7.2, -3.2, 0.8, shade(face, 0.6));
    let grin: Vec<(f32, f32)> = (0..=8).map(|i| {
        let a = PI * 0.15 + PI * 0.7 * i as f32 / 8.0;
        (4.0 + a.cos() * 3.2, 2.5 + a.sin() * 1.8)
    }).collect();
    ink.path(&grin, 0.8, hex(0x24303f));
    ink.poly(&[(2.2, 3.4), (3.0, 3.6), (2.6, 4.6)], hex(0xffffff));
    ink.poly(&[(5.0, 3.6), (5.8, 3.4), (5.4, 4.6)], hex(0xffffff));
    ink.details(false);
    ink.restore();
    // near arm: swings, waves high, or reaches up to scratch its head
    if p.act.arm > 0.0 || p.act.bare {
        ink.restore();
        return;
    }
    ink.save();
    ink.translate(6.0, -38.0);
    let scratch_a = -2.9 + (p.t * 14.0).sin() * 0.12;
    let arm = lerp(lerp(-0.1 + swing - sway, scratch_a, scratch), -2.6 + (p.t * 7.0).sin() * 0.3, p.wave);
    ink.rotate(arm);
    for k in 0..3 {
        ink.circle(0.0, 4.0 + k as f32 * 6.0, 4.2, fur);
    }
    ink.ell(0.0, 21.0, 4.0, 3.3, fur);
    ink.restore();
    ink.restore();
}

fn santa(ink: &mut Ink, p: &Pose) {
    let red = hex(0xc62828);
    let fur = hex(0xfbfaf6);
    let boot = hex(0x17171c);
    let still = 1.0 - p.moving;
    let bounce = walk_bob(p, 1.2);
    walk_legs(ink, p, -10.0 + bounce, 6.0, 9.0, 4.8, 4.0, shade(red, 0.9), shade(red, 0.72), None, &|ink, x, y, near| {
        ink.rect(x - 2.6, y - 4.2, 6.2, 4.2, 1.6, if near { boot } else { shade(boot, 1.4) });
    });
    ink.save();
    ink.translate(0.0, bounce);
    // a chuckle every so often makes the belly bounce; clicking gets a big one
    let chuckle = if p.act.on { 0.0 } else { every(p.t, 7.0, 1.2, p.seed) * still };
    let jig = p.act.belly + if p.poked < 1.6 { (p.poked * 22.0).sin() * 0.07 * (1.0 - p.poked / 1.6) } else { 0.0 } + (p.t * 18.0).sin() * 0.03 * chuckle;
    let br = breath(p, 0.02);
    let swing = (p.phase * TAU).sin() * 0.4 * p.moving;
    if !p.act.bare {
        ink.save();
        ink.translate(-4.0, -27.0);
        ink.rotate(0.25 - swing + 0.05 * (p.t * 1.9).sin() * still + 0.5 * (p.act.belly * 6.0).min(1.0));
        ink.line(0.0, 0.0, 0.0, 10.0, 4.2, shade(red, 0.82));
        ink.circle(0.0, 11.0, 2.0, boot);
        ink.restore();
    }
    ink.save();
    ink.translate(0.0, -20.0);
    ink.scale(1.0 - jig * 0.6 + p.act.belly * 1.3, (1.0 + jig - p.act.belly * 0.5) * br);
    ink.ell(0.0, 0.0, 11.5, 12.0, red);
    ink.details(true);
    ink.rect(-1.6, -11.5, 3.2, 17.0, 1.0, fur);
    ink.rect(-11.0, 0.5, 22.0, 3.0, 0.6, hex(0x1b1b20));
    ink.rect(-2.5, -0.1, 5.0, 4.2, 0.6, hex(GOLD));
    ink.rect(-1.2, 0.9, 2.4, 2.2, 0.3, hex(0x1b1b20));
    ink.details(false);
    ink.restore();
    ink.ell(0.0, -9.0, 11.0, 2.8, fur);
    // head: a proper face, the beard below it, the hat above
    let tilt = 0.06 * (p.t * 0.8).sin() * still + chuckle * 0.08;
    ink.save();
    ink.translate(2.0, -37.5 - chuckle * 0.8);
    ink.rotate(tilt);
    p.act.nod(ink, 0.0, 0.0);
    ink.circle(0.0, 0.0, 6.6, hex(SKIN));
    ink.ell(0.8, 6.0, 7.4, 6.4, fur);
    for k in 0..5 {
        ink.circle(-4.0 + k as f32 * 2.4, 10.8 + (k % 2) as f32, 2.1, fur);
    }
    ink.details(true);
    let ex = p.look * 0.7;
    for x in [0.4f32, 4.2] {
        if p.act.joy {
            feast::happy_eye(ink, x + ex, -1.3, 1.3, hex(0x1a1210));
        } else if p.blink || chuckle > 0.4 {
            ink.path(&[(x - 1.0 + ex, -1.2), (x + ex, -1.9), (x + 1.0 + ex, -1.2)], 0.6, hex(0x1a1210));
        } else {
            ink.circle(x + ex, -1.4, 0.9, hex(0x1a1210));
            ink.circle(x + ex + 0.3, -1.8, 0.3, hex(0xffffff));
        }
    }
    ink.line(-0.6, -3.4, 1.4, -3.8, 0.8, fur);
    ink.line(3.2, -3.8, 5.2, -3.4, 0.8, fur);
    ink.circle(-1.6, 1.4, 1.4, alpha(hex(0xe57373), 0.55));
    ink.circle(6.0, 1.4, 1.4, alpha(hex(0xe57373), 0.55));
    ink.details(false);
    ink.ell_rot(4.0, 3.4, 3.0, 1.4, 0.25, fur);
    ink.ell_rot(0.6, 3.4, 2.8, 1.3, -0.3, fur);
    ink.circle(2.4, 1.6, 1.5, hex(0xe58a7a));
    let flop = (p.phase * TAU * 2.0).sin() * 0.8 * p.moving + (p.t * 1.6).sin() * 0.7 * still;
    ink.poly(&[(-6.2, -4.0), (6.2, -5.0), (-9.5 - flop, -13.0)], red);
    ink.ell(0.0, -4.6, 7.6, 2.3, fur);
    ink.circle(-9.9 - flop, -13.0, 2.3, fur);
    ink.restore();
    // near arm: swings walking, rests on the belly, waves at the sleigh and when clicked
    if p.act.arm > 0.0 {
        eating_arm(ink, Deco::Santa, p, (5.0, -27.0), 13.0, 4.4, red, 2.1, boot);
        ink.restore();
        return;
    }
    if p.act.bare {
        ink.restore();
        return;
    }
    ink.save();
    ink.translate(5.0, -27.0);
    ink.rotate(lerp(lerp(-0.2 + swing, -0.7, still * 0.6), -2.7 + (p.t * 8.0).sin() * 0.3, p.wave));
    ink.line(0.0, 0.0, 0.0, 10.0, 4.4, red);
    ink.rect(-2.6, 8.0, 5.2, 2.0, 0.8, fur);
    ink.circle(0.0, 11.4, 2.1, boot);
    ink.restore();
    ink.restore();
}

/// The RemNote mark: three rays over a bar, a triangle through it, in its blue,
/// standing on a drift of snow like an ice sculpture lit from within.
fn remnote(ink: &mut Ink, p: &Pose) {
    let blue = hex(0x506cf7);
    let k = 0.26;
    let glow = 0.22 + 0.06 * (p.t * 1.3).sin() + if p.poked < 1.5 { 0.3 * (1.0 - p.poked / 1.5) } else { 0.0 };
    ink.ell(0.0, -0.5, 18.0, 2.8, hex(SNOW));
    ink.save();
    ink.translate(0.0, -2.0);
    ink.scale(k, k);
    ink.translate(-98.0, -168.0);
    // logo units: 196 across, the bar from y 97 to 129, rays meeting below it
    let (bar0, bar1) = (97.0, 129.0);
    let hub = (98.0, 130.0);
    for ang in [-PI * 0.25, 0.0, PI * 0.25] {
        let (s, c) = (ang as f32).sin_cos();
        let (hw, len) = (19.0, 108.0);
        // the ray as a rectangle out from the hub, its far corners rounded
        let mut pts = vec![(-hw, 0.0)];
        for i in 0..=4 {
            let a = PI + PI * 0.5 * i as f32 / 4.0;
            pts.push((-hw + 6.0 + a.cos() * 6.0, -len + 6.0 + a.sin() * 6.0));
        }
        for i in 0..=4 {
            let a = PI * 1.5 + PI * 0.5 * i as f32 / 4.0;
            pts.push((hw - 6.0 + a.cos() * 6.0, -len + 6.0 + a.sin() * 6.0));
        }
        pts.push((hw, 0.0));
        let world: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| (hub.0 + x * c - y * s, hub.1 + x * s + y * c)).collect();
        let clipped = clip_above(&world, bar0 + 0.5);
        ink.poly(&clipped, blue);
    }
    // the bar, with the triangle's tip cut out of it
    let slope = 0.75;
    let half = |y: f32| ((y - 96.0) * slope).max(0.0);
    ink.poly(&[(0.0, bar0), (98.0 - half(bar0), bar0), (98.0 - half(bar1), bar1), (0.0, bar1)], blue);
    ink.poly(&[(196.0, bar0), (98.0 + half(bar0), bar0), (98.0 + half(bar1), bar1), (196.0, bar1)], blue);
    // and the rest of the triangle under it
    let t0 = bar1 + 5.0;
    ink.poly(&[(98.0 - half(t0), t0), (98.0 + half(t0), t0), (98.0 + half(168.0), 168.0), (98.0 - half(168.0), 168.0)], blue);
    ink.details(true);
    ink.rect(4.0, bar0 + 3.0, 60.0, 4.0, 2.0, alpha(hex(0xffffff), 0.25));
    // a sheen sweeps across it now and then
    let s = ((p.t * 0.22 + hash(p.seed, 6)) % 1.0) * 2.2 - 0.3;
    if (-0.2..1.2).contains(&s) {
        let x = s * 196.0;
        let cl = |v: f32| v.clamp(0.0, 196.0);
        ink.poly(&[(cl(x), bar0), (cl(x + 16.0), bar0), (cl(x + 6.0), bar1), (cl(x - 10.0), bar1)], alpha(hex(0xffffff), 0.35));
    }
    ink.details(false);
    ink.restore();
    // snow on the bar's shoulders
    cap(ink, -17.0, -2.0 - (168.0 - 97.0) * k, 6.0, 1.3);
    cap(ink, 17.0, -2.0 - (168.0 - 97.0) * k, 6.0, 1.3);
    ink.glow(0.0, -20.0, 30.0, blue, glow);
}

/// The part of convex polygon `pts` with y at most `ylim` (above that line on screen).
fn clip_above(pts: &[(f32, f32)], ylim: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(pts.len() + 2);
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let (ain, bin) = (a.1 <= ylim, b.1 <= ylim);
        if ain {
            out.push(a);
        }
        if ain != bin {
            let t = (ylim - a.1) / (b.1 - a.1);
            out.push((a.0 + (b.0 - a.0) * t, ylim));
        }
    }
    out
}

fn menorah(ink: &mut Ink, p: &Pose) {
    let gold = hex(0xd9a93a);
    let light = hex(0xf6d77a);
    let flare = if p.poked < 1.5 { 1.0 - p.poked / 1.5 } else { 0.0 };
    let top = -26.0;
    // foot and stem
    ink.poly(&[(-9.0, 0.0), (9.0, 0.0), (3.0, -5.0), (-3.0, -5.0)], gold);
    ink.rect(-1.5, -31.0, 3.0, 27.0, 0.8, gold);
    // four arms each side, curving up to the cups
    for k in 1..=4 {
        let r = 4.6 * k as f32;
        let arc: Vec<(f32, f32)> = (0..=14).map(|i| {
            let a = PI * i as f32 / 14.0;
            (a.cos() * r, top + a.sin() * r)
        }).collect();
        ink.path(&arc, 1.5, gold);
    }
    let cups: Vec<f32> = (0..8).map(|i| {
        let k = if i < 4 { 4 - i } else { i - 3 } as f32;
        if i < 4 {
            -4.6 * k
        } else {
            4.6 * k
        }
    }).collect();
    for &x in &cups {
        ink.rect(x - 1.8, top - 1.8, 3.6, 2.2, 0.6, gold);
    }
    ink.rect(-1.9, -33.0, 3.8, 2.4, 0.6, gold);
    ink.details(true);
    ink.line(-0.6, -30.0, -0.6, -5.5, 0.6, alpha(light, 0.7));
    ink.details(false);
    // candles: lit from the right, one more each night
    let lit = p.candles.clamp(1, 8) as usize;
    let mut flames = Vec::new();
    for (i, &x) in cups.iter().enumerate() {
        let on = i >= 8 - lit;
        ink.rect(x - 0.9, top - 7.5, 1.8, 6.0, 0.4, hex(0xf3f6ff));
        ink.details(true);
        ink.line(x, top - 7.0, x, top - 2.2, 0.5, alpha(hex(0x3b6fd8), 0.6));
        ink.details(false);
        if on {
            flames.push((x, top - 7.5));
        }
    }
    ink.rect(-0.9, -39.0, 1.8, 6.0, 0.4, hex(0xf3f6ff));
    flames.push((0.0, -39.0));
    for (i, &(x, y)) in flames.iter().enumerate() {
        let f = flicker(p.t + i as f32 * 1.3, p.seed + i as u32) + flare * 0.3;
        let lean = 0.6 * (p.t * 1.1 + i as f32 * 0.4).sin();
        ink.details(true);
        ink.ell(x + lean * 0.4, y - 1.8 * f, 0.8, 1.9 * f, hex(0xffb347));
        ink.ell(x + lean * 0.3, y - 1.3 * f, 0.4, 0.9 * f, hex(0xfff3c4));
        ink.details(false);
        ink.glow(x + lean * 0.4, y - 2.0, 6.5 * f, hex(0xffcf73), 0.55 * f);
    }
}

pub(crate) fn pc(pal: &[Rgba], i: u32) -> Rgba {
    if pal.is_empty() {
        [hex(RED), hex(GREEN), hex(GOLD), hex(0x2446a8)][i as usize % 4]
    } else {
        pal[i as usize % pal.len()]
    }
}

/// A slow candle flicker, 0.8..1.
pub(crate) fn flicker(t: f32, seed: u32) -> f32 {
    let s = hash(seed, 77) * 10.0;
    0.9 + 0.05 * (t * 7.3 + s).sin() + 0.035 * (t * 13.1 + s * 2.0).sin() + 0.015 * (t * 23.0).sin()
}

/// A little cap of snow sitting on top of something `w` wide at `y`.
pub(crate) fn cap(ink: &mut Ink, x: f32, y: f32, w: f32, h: f32) {
    ink.ell(x, y, w, h, hex(SNOW));
    ink.details(true);
    ink.ell(x, y + h * 0.45, w * 0.8, h * 0.4, alpha(hex(SNOW_SHADE), 0.7));
    ink.details(false);
}

/// Smoke or steam puffing from `(x, y)`: soft rising rings, `n` in the air.
pub(crate) fn puffs(ink: &mut Ink, x: f32, y: f32, t: f32, n: usize, rise: f32, r: f32, col: Rgba, strength: f32) {
    ink.details(true);
    for i in 0..n {
        let s = (t * 0.32 + i as f32 / n as f32).fract();
        let drift = (s * 5.0 + i as f32 * 2.1).sin() * r * 0.8 + s * r * 1.6;
        ink.circle(x + drift, y - s * rise, r * (0.5 + 1.2 * s), alpha(col, (1.0 - s) * s.min(0.15) / 0.15 * 0.55 * strength));
    }
    ink.details(false);
}

fn candy_cane(ink: &mut Ink, p: &Pose) {
    let sway = 0.03 * (p.t * 0.9).sin();
    ink.rotate(sway);
    let mut pts = Vec::new();
    for i in 0..=8 {
        pts.push((0.0, -(i as f32) * 3.0));
    }
    for i in 1..=10 {
        let a = PI - PI * i as f32 / 10.0;
        pts.push((4.5 + a.cos() * 4.5, -24.0 - a.sin() * 4.5));
    }
    pts.push((9.0, -22.0));
    ink.path(&pts, 4.6, hex(0xfbf7f2));
    ink.details(true);
    for (i, s) in pts.windows(2).enumerate() {
        if i % 2 == 0 {
            ink.line(s[0].0, s[0].1, s[1].0, s[1].1, 4.6, hex(crate::trinkets::pick(p, &crate::trinkets::CANE_STRIPES)));
        }
    }
    ink.line(-1.0, -2.0, -1.0, -22.0, 1.0, alpha(hex(0xffffff), 0.6));
    ink.details(false);
    ink.ell_rot(-2.8, -18.0, 2.6, 1.6, 0.5 + 0.1 * (p.t * 1.3).sin(), hex(GREEN));
    ink.ell_rot(2.8, -18.0, 2.6, 1.6, -0.5 - 0.1 * (p.t * 1.3).sin(), hex(GREEN));
    ink.circle(0.0, -18.0, 1.3, shade(hex(GREEN), 0.8));
    // a glint runs up the cane now and then
    let g = every(p.t, 4.5, 1.2, p.seed);
    if g > 0.0 {
        let s = ((p.t + hash(p.seed, 91) * 4.5) % 4.5) / 1.2;
        let k = ((s * (pts.len() - 1) as f32) as usize).min(pts.len() - 1);
        ink.glow(pts[k].0 - 0.8, pts[k].1, 4.0, hex(0xffffff), 0.9 * g);
    }
}

fn gingerbread(ink: &mut Ink, p: &Pose, pal: &[Rgba]) {
    let dough = hex(0xb8743c);
    let icing = hex(0xfffaf2);
    let wave = if p.poked < 2.0 { (p.poked * 12.0).sin() * (1.0 - p.poked / 2.0) } else { every(p.t, 6.0, 1.4, p.seed) * (p.t * 9.0).sin() };
    // a little hop of excitement every so often, and a sway side to side
    let hop = every(p.t + 3.0, 7.0, 0.4, p.seed + 1) * 2.5;
    ink.translate(0.0, -hop);
    ink.rotate(0.05 * (p.t * 1.4).sin());
    ink.line(-2.2, -6.0, -4.5, -1.0, 4.6, dough);
    ink.line(2.2, -6.0, 4.5, -1.0, 4.6, dough);
    // the far arm, to its mouth or thrown up
    let (bx, by) = (-9.0, -15.0 + 0.6 * (p.t * 1.4).sin());
    let (bx, by) = (lerp(lerp(bx, -3.4, p.act.arm), -8.6, p.act.up), lerp(lerp(by, -14.6, p.act.arm), -19.0, p.act.up));
    if !p.act.bare {
        ink.line(-4.0, -13.0, bx, by, 4.4, dough);
    }
    let a = -0.35 + wave * 0.6;
    let (ax, ay) = (4.0 + 5.4 * a.cos(), -13.0 + 5.4 * a.sin() - 1.0);
    let (ax, ay) = (lerp(lerp(ax, 3.4, p.act.arm), 8.6, p.act.up), lerp(lerp(ay, -14.6, p.act.arm), -19.0, p.act.up));
    if !p.act.bare {
        ink.line(4.0, -13.0, ax, ay, 4.4, dough);
    }
    ink.ell(0.0, -10.0, 5.6, 6.4, dough);
    ink.circle(0.0, -19.5, 5.2, dough);
    ink.details(true);
    if !p.act.bare {
        ink.path(&[(bx - 1.0, by - 1.4), (bx, by + 1.0), (bx + 0.8, by - 1.0)], 0.8, icing);
        ink.path(&[(ax - 1.0, ay - 1.6), (ax, ay + 0.6), (ax + 0.9, ay - 1.4)], 0.8, icing);
    }
    ink.path(&[(-6.0, -1.8), (-4.6, 0.0), (-3.2, -1.8)], 0.8, icing);
    ink.path(&[(3.2, -1.8), (4.6, 0.0), (6.0, -1.8)], 0.8, icing);
    for k in 0..3 {
        ink.circle(0.0, -13.0 + k as f32 * 3.0, 1.1, pc(pal, p.seed + k));
    }
    let ex = p.look * 0.6;
    for x in [-1.8f32, 1.8] {
        if p.act.joy {
        feast::happy_eye(ink, x + ex, -20.5, 1.1, hex(0x2a1810));
    } else if p.blink {
            ink.line(x - 0.7 + ex, -20.5, x + 0.7 + ex, -20.5, 0.5, hex(0x2a1810));
        } else {
            ink.circle(x + ex, -20.5, 0.8, hex(0x2a1810));
        }
    }
    let smile: Vec<(f32, f32)> = (0..=6).map(|i| {
        let a = PI * 0.2 + PI * 0.6 * i as f32 / 6.0;
        (a.cos() * 2.4, -19.0 + a.sin() * (1.6 + hop * 0.3))
    }).collect();
    ink.path(&smile, 0.7, icing);
    ink.details(false);
}

fn lantern(ink: &mut Ink, p: &Pose) {
    let f = flicker(p.t, p.seed) + if p.poked < 1.5 { 0.3 * (1.0 - p.poked / 1.5) } else { 0.0 };
    let iron = hex(IRON);
    ink.rect(-6.0, -4.0, 12.0, 4.0, 1.0, iron);
    ink.rect(-5.0, -17.0, 10.0, 13.0, 1.0, mix(hex(WARM), hex(0xfff5d6), 0.3 * (f - 0.85)));
    ink.poly(&[(-6.5, -17.0), (6.5, -17.0), (0.0, -22.5)], iron);
    // the handle rocks a little
    ink.save();
    ink.translate(0.0, -22.0);
    ink.rotate(0.25 * (p.t * 0.8).sin());
    let ring: Vec<(f32, f32)> = (0..=8).map(|i| {
        let a = PI + PI * i as f32 / 8.0;
        (a.cos() * 2.6, -1.0 + a.sin() * 2.6)
    }).collect();
    ink.path(&ring, 1.1, iron);
    ink.restore();
    ink.details(true);
    ink.line(-5.0, -17.0, -5.0, -4.0, 1.2, iron);
    ink.line(5.0, -17.0, 5.0, -4.0, 1.2, iron);
    ink.line(0.0, -17.0, 0.0, -4.0, 0.7, alpha(iron, 0.6));
    ink.rect(-1.4, -9.5, 2.8, 5.5, 0.6, hex(0xfbf3e4));
    ink.ell(0.3 * (p.t * 3.1).sin(), -11.3 - (f - 0.9) * 4.0, 1.0, 1.9 * f, hex(0xffb347));
    ink.details(false);
    ink.glow(0.0, -10.5, 20.0 * f, hex(0xffcf73), 0.75 * f);
    ink.glow(0.0, -0.5, 14.0, hex(0xffcf73), 0.25 * f);
    // a spark drifts up out of the top now and then
    let s = ((p.t * 0.35 + hash(p.seed, 5)) % 1.0) * 3.0;
    if s < 1.0 {
        ink.glow(1.5 * (s * 9.0).sin(), -23.0 - s * 14.0, 2.5, hex(0xffc35a), 0.8 * (1.0 - s));
    }
}

fn bunny(ink: &mut Ink, p: &Pose) {
    let fur = hex(crate::trinkets::pick(p, &crate::trinkets::BUNNY_FUR));
    let inner = hex(0xf2b8c0);
    let air = if p.air { 1.0 } else { 0.0 };
    let tilt = -0.35 * p.climb * air;
    let squat = p.crouch * 1.5;
    let br = if p.air { 1.0 } else { breath(p, 0.04) };
    // sitting still it twitches its ears, and now and then sits up to look round
    let up = (every(p.t, 8.0, 2.0, p.seed) * (1.0 - air)).max(p.act.ext * 1.5);
    let twitch = every(p.t, 2.7, 0.25, p.seed + 3);
    ink.save();
    ink.translate(0.0, squat);
    ink.rotate(tilt - 0.35 * up);
    let (fx, fy) = (lerp(-3.0, -8.5, air), lerp(-1.2, -3.0, air));
    ink.ell_rot(fx, fy, 4.2, 1.5, -0.4 * air + 0.35 * up, fur);
    ink.save();
    ink.translate(-1.0, -1.0);
    ink.scale(1.0, br);
    ink.ell(0.0, -5.5, 7.2, 5.6 - squat * 0.3, fur);
    ink.restore();
    ink.circle(-7.6, -7.4, 2.4, fur);
    let ear = -0.15 - 0.2 * air + 0.3 * twitch + p.act.ext * 0.12 * (p.act.t * 25.0).sin();
    ink.save();
    p.act.nod(ink, 5.0, -10.6);
    ink.ell_rot(3.0, -17.0, 1.7, 5.2, -0.35 - 0.3 * air, fur);
    ink.ell_rot(5.0, -16.6, 1.7, 5.2, ear, fur);
    ink.circle(5.0, -10.6, 3.9, fur);
    ink.restore();
    if p.act.arm < 0.5 {
        ink.ell_rot(lerp(4.0, 7.0, air), lerp(-1.2, -3.5, air), 1.5, 1.0, 0.0, fur);
    }
    ink.save();
    p.act.nod(ink, 5.0, -10.6);
    ink.details(true);
    ink.ell_rot(5.1, -16.2, 0.8, 3.8, ear, inner);
    let wig = (p.t * 9.0).sin() * 0.25;
    ink.circle(8.8, -10.2 + wig, 0.75, hex(0xe58a9a));
    if p.act.joy {
        feast::happy_eye(ink, 6.4, -11.4, 1.2, hex(0x1d1410));
    } else if p.blink {
        ink.line(5.6, -11.5, 7.2, -11.5, 0.6, hex(0x1d1410));
    } else {
        ink.circle(6.4 + p.look * 0.3, -11.4, 0.9, hex(0x1d1410));
    }
    ink.details(false);
    ink.restore();
    ink.restore();
}

/// The cardinal's head: where it is, and how far it's turned.
pub fn cardinal_head(p: &Pose) -> (f32, f32, f32) {
    let peck = if p.air || p.act.on { 0.0 } else { every(p.t, 3.2, 0.9, p.seed) * (p.t * 14.0).sin().abs() * 1.4 };
    (3.4 + p.act.hx, -8.6 + p.act.hy, p.act.hr + peck * 0.35 + p.look * 0.15 + 0.12 * every(p.t, 4.1, 0.8, p.seed + 7))
}

fn cardinal(ink: &mut Ink, p: &Pose) {
    let red = hex(0xcc2a2a);
    let dark = shade(red, 0.72);
    let flap = if p.flying { (p.phase * TAU).sin() } else if p.air { 0.4 } else { -0.3 + every(p.t, 5.0, 0.35, p.seed + 2) * 0.8 };
    let tilt = if p.flying { 0.0 } else { -0.25 * p.climb };
    let bob = if p.air { 0.0 } else { (p.t * 3.0).sin() * 0.6 };
    ink.save();
    ink.rotate(tilt);
    if !p.air {
        ink.line(-0.5, -2.2, -1.0, 0.0, 0.7, hex(0x5a3a2a));
        ink.line(1.0, -2.2, 1.4, 0.0, 0.7, hex(0x5a3a2a));
    }
    ink.poly(&[(-3.6, -6.0), (-10.0, -8.4 + flap * 0.5 + bob), (-9.4, -5.2 + bob), (-3.4, -3.8)], dark);
    if p.flying {
        ink.ell_rot(0.5, -8.0 - flap * 2.0, 4.6, 1.8, -0.6 - flap * 0.9, dark);
    }
    ink.ell(0.9 * p.act.belly * 4.0, -5.6 - 3.0 * p.act.belly, 4.8 * (1.0 + p.act.belly), 3.7 * (1.0 + p.act.belly * 1.4), red);
    ink.save();
    let (hx, hy, hr) = cardinal_head(p);
    ink.translate(hx, hy);
    ink.rotate(hr);
    ink.circle(0.0, 0.0, 2.9, red);
    ink.poly(&[(-1.2, -2.2), (-2.6, -5.4), (0.9, -2.5)], red);
    ink.details(true);
    ink.ell(1.7, 0.4, 1.5, 1.2, hex(0x1b1416));
    ink.details(false);
    if p.act.open > 0.05 {
        let o = p.act.open;
        ink.poly(&[(2.3, -0.7), (5.0, -0.2 - 1.5 * o), (2.5, 0.6)], hex(0xf2a03a));
        ink.poly(&[(2.4, 0.4), (4.5, 0.9 + 1.5 * o), (2.2, 1.5)], hex(0xdd8a2a));
    } else {
        ink.poly(&[(2.3, -0.5), (5.0, 0.4), (2.3, 1.3)], hex(0xf2a03a));
    }
    ink.details(true);
    if p.act.joy {
        feast::happy_eye(ink, 1.0, -0.6, 0.8, hex(0x0d0a0a));
    } else if p.blink {
        ink.line(0.5, -0.6, 1.5, -0.6, 0.4, hex(0x0d0a0a));
    } else {
        ink.circle(1.0, -0.6, 0.55, hex(0x0d0a0a));
    }
    ink.details(false);
    ink.restore();
    ink.details(true);
    if !p.flying {
        ink.ell_rot(-1.0, -5.5, 3.6, 1.9, 0.15 + flap * 0.2, dark);
    }
    ink.details(false);
    if p.flying {
        ink.ell_rot(-0.5, -6.5 - flap * 2.5, 5.2, 2.0, -0.4 - flap * 1.0, shade(red, 0.85));
    }
    ink.restore();
}

fn garland(ink: &mut Ink, p: &Pose, pal: &[Rgba]) {
    let stake = hex(WOOD);
    ink.rect(-38.0, -24.0, 3.0, 24.0, 0.8, stake);
    ink.rect(35.0, -24.0, 3.0, 24.0, 0.8, stake);
    let sway = (p.t * 1.1).sin() * 0.9;
    let wire = |x: f32| {
        let sag = 1.0 - (x / 36.5).powi(2);
        -22.0 + sag * (9.0 + sway)
    };
    let pts: Vec<(f32, f32)> = (0..=16).map(|i| {
        let x = -36.5 + 73.0 * i as f32 / 16.0;
        (x, wire(x))
    }).collect();
    ink.details(true);
    ink.path(&pts, 0.8, hex(0x2b3a2b));
    ink.details(false);
    cap(ink, -36.5, -24.0, 2.6, 1.3);
    cap(ink, 36.5, -24.0, 2.6, 1.3);
    // a chase of brightness runs along the bulbs, on top of each one's own twinkle
    let chase = (p.t * 0.7) % 1.6;
    for i in 0..9 {
        let x = -30.0 + i as f32 * 7.5;
        let y = wire(x) + 2.6;
        let col = pc(pal, i + p.seed % 3);
        let run = (1.0 - ((i as f32 / 8.0) - chase).abs() * 5.0).max(0.0);
        let tw = 0.55 + 0.3 * (p.t * 1.6 + i as f32 * 2.3 + hash(p.seed, i) * 6.0).sin() + 0.35 * run;
        let lean = (x / 36.5) * 0.25 + sway * 0.05;
        ink.ell_rot(x, y, 1.5, 2.3, lean, mix(col, hex(0xffffff), 0.25 * tw));
        ink.glow(x, y, 7.0, col, 0.55 * tw);
    }
}

fn penguin(ink: &mut Ink, p: &Pose, _pal: &[Rgba]) {
    let black = hex(0x1d2129);
    let white = hex(0xfafafa);
    let orange = hex(0xf09a2a);
    let still = 1.0 - p.moving;
    let rock = (p.phase * TAU).sin() * 0.14 * p.moving + if p.act.on { 0.0 } else { 0.04 * (p.t * 1.3).sin() * still };
    let step = (p.phase * TAU).sin() * p.moving;
    // flaps now and then, and when clicked
    let flap = if p.air { 0.9 } else if p.poked < 1.2 { (p.poked * 20.0).sin() * 0.5 + 0.5 } else { every(p.t, 6.0, 0.6, p.seed) * ((p.t * 22.0).sin() * 0.4 + 0.5) };
    let flap = flap.max(p.act.up * 1.5);
    let br = breath(p, 0.025);
    ink.ell(-0.5 + step * 1.6, -0.8 - step.max(0.0) * 1.2, 3.2, 1.1, orange);
    ink.ell(3.0 - step * 1.6, -0.8 - (-step).max(0.0) * 1.2, 3.2, 1.1, orange);
    ink.save();
    ink.translate(0.0, -1.0 + p.crouch * 1.5);
    ink.rotate(rock);
    ink.scale(1.0, br);
    ink.ell(0.0, -10.0, 6.8, 10.0, black);
    ink.save();
    ink.translate(1.2, -19.0);
    ink.rotate(p.look * 0.12 + 0.1 * every(p.t, 5.3, 1.5, p.seed + 4));
    p.act.nod(ink, 0.0, 0.0);
    ink.circle(0.0, 0.0, 5.2, black);
    ink.details(true);
    ink.ell(2.0, 0.5, 2.4, 2.6, white);
    ink.details(false);
    if p.act.open > 0.05 {
        let o = p.act.open;
        ink.poly(&[(4.2, -0.9), (8.0, -0.4 - 2.2 * o), (4.8, 0.7)], orange);
        ink.poly(&[(4.6, 0.5), (7.6, 0.8 + 2.4 * o), (4.0, 1.9)], shade(orange, 0.85));
    } else {
        ink.poly(&[(4.4, -0.6), (8.0, 0.4), (4.4, 1.6)], orange);
    }
    ink.details(true);
    if p.act.joy {
        feast::happy_eye(ink, 2.7, -1.4, 1.1, hex(0x0a0a0a));
    } else if p.blink {
        ink.line(1.8, -1.4, 3.4, -1.4, 0.6, hex(0x0a0a0a));
    } else {
        ink.circle(2.6 + p.look * 0.3, -1.4, 0.8, hex(0x0a0a0a));
        ink.circle(2.9 + p.look * 0.3, -1.8, 0.25, hex(0xffffff));
    }
    ink.details(false);
    ink.restore();
    ink.details(true);
    ink.ell(2.0, -9.0, 4.6, 8.4, white);
    if p.act.gulp > 0.0 && p.act.gulp < 1.0 {
        // you can see it go down
        let g = p.act.gulp;
        ink.ell(3.4, -16.0 + 10.0 * g, 4.4, 2.6 * (g * PI).sin(), white);
        ink.ell(3.8, -14.6 + 10.0 * g, 3.0, 0.7, alpha(hex(0xb8c4d2), (g * PI).sin()));
    }
    ink.details(false);
    let sc = hex(crate::trinkets::pick(p, &crate::trinkets::PENGUIN_SCARF));
    ink.ell(1.0, -14.6, 5.8, 1.6, sc);
    ink.line(-3.0, -14.0, -5.0 - 0.5 * (p.t * 2.0).sin(), -9.5 - flap, 1.8, sc);
    if !p.act.bare {
        ink.ell_rot(-2.0, -11.5, 1.8, 5.6, 0.25 + flap, black);
    }
    ink.restore();
}

fn ginger_house(ink: &mut Ink, p: &Pose, pal: &[Rgba]) {
    let dough = hex(0xb8743c);
    let icing = hex(0xfffaf2);
    let f = flicker(p.t, p.seed);
    puffs(ink, 11.5, -40.0, p.t, 5, 30.0, 2.4, hex(0xe9edf2), 1.0);
    ink.rect(8.0, -39.0, 6.0, 10.0, 0.6, shade(dough, 0.85));
    cap(ink, 11.0, -39.0, 3.6, 1.2);
    ink.rect(-18.0, -24.0, 36.0, 24.0, 1.0, dough);
    ink.poly(&[(-22.5, -21.0), (0.0, -41.0), (22.5, -21.0)], shade(dough, 0.8));
    ink.details(true);
    // windows lit from inside
    for wx in [-14.0f32, 7.0] {
        ink.rect(wx, -18.0, 7.0, 6.5, 1.0, mix(hex(WARM), hex(0xffffff), 0.2 * (f - 0.85)));
        ink.line(wx + 3.5, -18.0, wx + 3.5, -11.5, 0.7, icing);
        ink.line(wx, -14.8, wx + 7.0, -14.8, 0.7, icing);
        ink.rect(wx - 0.8, -18.8, 8.6, 8.1, 1.4, alpha(icing, 0.0));
    }
    ink.rect(-4.0, -12.0, 8.0, 12.0, 4.0, shade(dough, 0.55));
    ink.circle(2.0, -6.0, 0.7, hex(GOLD));
    // icing drips along the roof and the base
    ink.path(&[(-22.5, -21.0), (0.0, -41.0), (22.5, -21.0)], 2.4, icing);
    for k in 0..8 {
        let x = -19.0 + k as f32 * 5.4;
        let y = -21.0 - (1.0 - (x.abs() / 22.5)) * 20.0;
        ink.line(x, y, x, y + 2.0 + 1.6 * hash(p.seed, k), 1.4, icing);
    }
    ink.path(&[(-18.0, -1.0), (-15.0, -2.5), (-12.0, -1.0), (-9.0, -2.5), (-6.0, -1.0)], 1.0, icing);
    ink.path(&[(6.0, -1.0), (9.0, -2.5), (12.0, -1.0), (15.0, -2.5), (18.0, -1.0)], 1.0, icing);
    // sweets on the roof
    for k in 0..6u32 {
        let (x, y) = feast::roof_sweet(k);
        if !feast::gone(p.taken, k as usize) {
            ink.circle(x, y, 1.4, pc(pal, p.seed.wrapping_add(k)));
        }
    }
    ink.details(false);
    for (k, x) in feast::BASE_SWEETS.iter().enumerate() {
        if !feast::gone(p.taken, 6 + k) {
            ink.ell(*x, -1.4, 2.2, 1.8, pc(pal, k as u32 + 1));
        }
    }
    for wx in [-10.5f32, 10.5] {
        ink.glow(wx, -14.8, 9.0, hex(0xffc35a), 0.5 * f);
    }
}

fn owl(ink: &mut Ink, p: &Pose) {
    let feather = hex(0xf5f3ee);
    let speck = hex(0x6b6458);
    if p.act.part != 1 {
        ink.rect(-2.6, -28.0, 5.2, 28.0, 1.0, hex(WOOD));
        cap(ink, 0.0, -28.0, 4.0, 1.2);
    }
    if p.act.part == 2 {
        return;
    }
    ink.xf = ink.xf.then(&grown(Deco::Owl, p));
    let hoot = if p.poked < 1.0 { (p.poked * PI).sin() } else { 0.0 };
    // a ruffle of its feathers now and then, and slow breathing
    let ruffle = every(p.t, 11.0, 0.6, p.seed) * (p.t * 30.0).sin().abs();
    let br = breath(p, 0.02);
    ink.save();
    ink.translate(0.0, -29.0);
    for s in [-1.0f32, 1.0] {
        // wings out, when it's pleased
        if p.act.up > 0.02 {
            ink.ell_rot(s * (5.0 + 3.6 * p.act.up), -10.5 - 2.5 * p.act.up, 3.0, 6.4, s * (0.2 + 1.1 * p.act.up), shade(feather, 0.94));
        }
    }
    ink.scale(1.0 + 0.08 * hoot + 0.07 * ruffle + p.act.belly, (1.0 + 0.06 * hoot) * br);
    ink.ell(0.0, -8.0, 6.8, 8.6, feather);
    if p.act.gulp > 0.0 && p.act.gulp < 1.0 {
        ink.ell(0.0, -14.0 + 9.0 * p.act.gulp, 7.2 * (0.8 + 0.25 * (p.act.gulp * PI).sin()), 3.0, feather);
    }
    ink.details(true);
    for k in 0..7u32 {
        let x = (hash(p.seed, 30 + k) - 0.5) * 8.0;
        let y = -3.0 - hash(p.seed, 40 + k) * 9.0;
        ink.path(&[(x - 0.9, y), (x, y + 0.6), (x + 0.9, y)], 0.6, speck);
    }
    ink.details(false);
    ink.line(-1.6, -0.4, -1.8, 0.8, 0.8, hex(0x8a8070));
    ink.line(1.6, -0.4, 1.8, 0.8, 0.8, hex(0x8a8070));
    // its face goes round to the back of its head, and comes round the other side
    let round = p.act.ext;
    let away = round.cos() < 0.12;
    let lx = p.look.clamp(-1.0, 1.0) * 2.6 + round.sin() * 5.4;
    let thin = if round == 0.0 { 1.0 } else { round.cos().abs().max(0.35) };
    // and a curious head tilt
    let tilt = 0.25 * every(p.t, 7.0, 2.0, p.seed + 5);
    ink.save();
    ink.translate(0.0, -19.0 + hoot * 0.8);
    ink.rotate(tilt);
    p.act.nod(ink, 0.0, 0.0);
    ink.circle(0.0, 0.0, 6.2, feather);
    ink.poly(&[(-5.6, -2.5), (-4.6, -7.0), (-2.6, -4.6)], feather);
    ink.poly(&[(5.6, -2.5), (4.6, -7.0), (2.6, -4.6)], feather);
    ink.details(true);
    if away {
        // the back of its head
        for k in 0..5u32 {
            let (x, y) = ((hash(k, 5) - 0.5) * 8.0, (hash(k, 6) - 0.5) * 7.0);
            ink.path(&[(x - 0.9, y), (x, y + 0.6), (x + 0.9, y)], 0.6, speck);
        }
        ink.details(false);
        ink.restore();
        ink.restore();
        return;
    }
    for s in [-1.0f32, 1.0] {
        let ex = lx + s * 2.5 * thin;
        if p.act.joy && s > 0.0 {
            // a wink
            feast::happy_eye(ink, ex, -0.5, 1.9, hex(0x3a3020));
        } else if p.blink {
            ink.line(ex - 1.6, -0.5, ex + 1.6, -0.5, 0.7, hex(0x3a3020));
        } else {
            ink.circle(ex, -0.5, 2.1, hex(0xf2c230));
            ink.circle(ex + p.look * 0.4, -0.5, 1.15, hex(0x0f0d0a));
            ink.circle(ex + 0.6, -1.2, 0.4, hex(0xffffff));
        }
    }
    let o = p.act.open;
    if o > 0.05 {
        ink.ell(lx, 2.2 + o, 1.3, 1.0 + 1.3 * o, hex(0x5a1e1a));
        ink.poly(&[(lx - 0.7, 2.6 + 2.0 * o), (lx + 0.7, 2.6 + 2.0 * o), (lx, 3.6 + 2.2 * o)], hex(0x3a3328));
    }
    ink.poly(&[(lx - 0.9, 1.0 - o), (lx + 0.9, 1.0 - o), (lx, 3.0 - o * 0.8)], hex(0x3a3328));
    ink.details(false);
    ink.restore();
    ink.restore();
}

fn lamppost(ink: &mut Ink, p: &Pose) {
    let iron = hex(IRON);
    let f = flicker(p.t * 0.6, p.seed) + if p.poked < 1.5 { 0.25 * (1.0 - p.poked / 1.5) } else { 0.0 };
    ink.rect(-5.5, -7.0, 11.0, 7.0, 1.5, iron);
    ink.rect(-1.7, -68.0, 3.4, 62.0, 0.6, iron);
    ink.rect(-3.0, -10.0, 6.0, 4.0, 1.0, iron);
    ink.poly(&[(-6.5, -78.0), (6.5, -78.0), (4.5, -68.0), (-4.5, -68.0)], mix(hex(WARM), hex(0xfff6dd), 0.4 * (f - 0.85)));
    ink.poly(&[(-8.5, -78.0), (8.5, -78.0), (0.0, -84.0)], iron);
    ink.rect(-5.5, -69.0, 11.0, 2.0, 0.6, iron);
    ink.circle(0.0, -85.0, 1.3, iron);
    ink.details(true);
    ink.line(0.0, -78.0, 0.0, -68.0, 0.7, alpha(iron, 0.7));
    ink.ell(0.0, -72.5, 1.4, 2.4, hex(0xfff3c4));
    ink.details(false);
    cap(ink, 0.0, -82.0, 6.5, 1.6);
    let ring: Vec<(f32, f32)> = (0..=14).map(|i| {
        let a = TAU * i as f32 / 14.0;
        (a.cos() * 4.2, -46.0 + a.sin() * 4.2)
    }).collect();
    ink.path(&ring, 2.4, hex(GREEN));
    ink.details(true);
    for k in 0..5 {
        let a = TAU * k as f32 / 5.0 + 0.4;
        ink.circle(a.cos() * 4.2, -46.0 + a.sin() * 4.2, 0.8, hex(0xd82a2a));
    }
    ink.details(false);
    ink.ell_rot(-2.0, -50.0, 2.0, 1.2, 0.4, hex(RED));
    ink.ell_rot(2.0, -50.0, 2.0, 1.2, -0.4, hex(RED));
    ink.glow(0.0, -73.0, 46.0 * f, hex(0xffd98a), 0.55 * f);
    ink.glow(0.0, -73.0, 14.0, hex(0xfff3c4), 0.6 * f);
    ink.glow(0.0, 0.0, 26.0, hex(0xffd98a), 0.18 * f);
    // flakes drifting down through the light
    for k in 0..7u32 {
        let s = (p.t * (0.09 + 0.04 * hash(p.seed, 400 + k)) + hash(p.seed, 410 + k)).fract();
        let x = (hash(p.seed, 420 + k) - 0.5) * 34.0 + (p.t * 0.8 + k as f32).sin() * 2.0;
        let y = -80.0 + s * 60.0;
        let a = (s * PI).sin() * (1.0 - (x.abs() / 20.0)).max(0.0);
        ink.glow(x, y, 1.6, hex(0xffffff), a);
    }
}

fn igloo(ink: &mut Ink, p: &Pose) {
    let ice = hex(0xeef4fb);
    let joint = alpha(hex(0xa9bdd4), 0.9);
    let f = flicker(p.t, p.seed);
    // warm air curling out of a vent in the top
    puffs(ink, 6.0, -26.0, p.t * 0.8, 3, 16.0, 1.6, hex(0xffffff), 0.6);
    let dome: Vec<(f32, f32)> = (0..=24).map(|i| {
        let a = PI + PI * i as f32 / 24.0;
        (a.cos() * 26.0, a.sin() * 26.0)
    }).collect();
    ink.poly(&dome, ice);
    ink.details(true);
    for row in 1..5 {
        let y = -(row as f32) * 5.5;
        let hw = (26.0f32 * 26.0 - y * y).max(0.0).sqrt();
        ink.line(-hw + 0.8, y, hw - 0.8, y, 0.7, joint);
        let n = (hw / 6.0) as i32;
        for k in -n..=n {
            let x = k as f32 * 6.0 + if row % 2 == 0 { 3.0 } else { 0.0 };
            if x.abs() < hw - 2.0 {
                ink.line(x, y, x, y + 5.5, 0.7, joint);
            }
        }
    }
    ink.details(false);
    let arch = |r: f32, h: f32| -> Vec<(f32, f32)> {
        let mut v: Vec<(f32, f32)> = (0..=12).map(|i| {
            let a = PI + PI * i as f32 / 12.0;
            (a.cos() * r, -h + r + a.sin() * r)
        }).collect();
        v.push((r, 0.0));
        v.push((-r, 0.0));
        v
    };
    ink.poly(&arch(9.5, 16.0), ice);
    ink.details(true);
    ink.poly(&arch(6.5, 12.5), mix(hex(0xffb85c), hex(0xffdb9a), f - 0.8));
    ink.poly(&arch(6.5, 12.5).iter().map(|&(x, y)| (x * 0.6 + 1.0, y * 0.7)).collect::<Vec<_>>(), alpha(hex(0xffe9b8), 0.5));
    // someone moving about inside throws a shadow across the doorway now and then
    let pass = every(p.t, 9.0, 2.5, p.seed);
    if pass > 0.0 {
        let s = ((p.t + hash(p.seed, 91) * 9.0) % 9.0) / 2.5;
        ink.ell(lerp(-5.0, 5.0, s), -5.0, 2.2, 5.0, alpha(hex(0x7a4a20), 0.35 * pass));
    }
    ink.details(false);
    ink.glow(0.0, -5.0, 16.0 * f, hex(0xffb85c), 0.6 * f);
    cap(ink, -6.0, -25.5, 10.0, 1.6);
}

// Half-width (left edge), base and tip of each tier, shared with hit testing.
pub const TREE_TIERS: [(f32, f32, f32); 3] = [(-27.0, -8.0, -40.0), (-22.0, -30.0, -58.0), (-16.0, -50.0, -74.0)];

fn tree(ink: &mut Ink) {
    let detail = smoothstep(1.6, 3.8, ink.xf.unit());
    ink.rect(-3.5, -9.0, 7.0, 9.0, 1.0, hex(0x76452d));
    ink.details(true);
    if detail > 0.0 {
        ink.rect(1.0, -8.0, 2.5, 7.9, 0.7, alpha(hex(0x502920), 0.55 * detail));
        ink.line(-2.2, -7.0, -2.2, -1.3, 0.65, alpha(hex(0xcf8650), 0.52 * detail));
        ink.line(-0.7, -3.2, -0.7, -1.7, 0.32, alpha(hex(0x512719), detail));
        ink.rect(-3.5, -8.0, 7.0, 2.6, 0.4, alpha(hex(0x3b2018), 0.52 * detail));
    }
    for (i, &(left, base, top)) in TREE_TIERS.iter().enumerate() {
        let w = -left;
        let h = base - top;
        let green = hex([0x236243, 0x286e49, 0x317c52][i]);
        ink.details(false);
        ink.poly(&[(left, base), (0.0, top), (w, base)], green);
        ink.details(true);
        if detail > 0.0 {
            // Cool deep green on the right, a lighter spray of needles on the left.
            let local = |x: f32, y: f32| (w * x, top + h * y);
            ink.poly(&[local(0., 0.), local(1., 1.), local(0.36, 1.), local(0.20, 0.68),
                local(0.34, 0.73), local(0.13, 0.39), local(0.19, 0.42)],
                alpha(hex(0x0c4035), 0.40 * detail));
            ink.poly(&[local(0., 0.), local(-1., 1.), local(-0.79, 1.), local(-0.46, 0.65),
                local(-0.58, 0.72), local(-0.26, 0.4), local(-0.33, 0.45)],
                alpha(hex(0x79bd7b), 0.32 * detail));
            // Short, sparse needle clusters leave room for the user's decorations.
            for &(x, y, side) in &[(-0.54, 0.83, -1.), (0.08, 0.67, 1.), (0.57, 0.78, 1.),
                (-0.23, 0.57, -1.), (0.25, 0.91, 1.), (-0.14, 0.87, -1.), (0.03, 0.31, 1.)] {
                let (x, y) = local(x, y);
                let col = if side < 0.0 { hex(0x8ad28d) } else { hex(0x073a2c) };
                ink.line(x, y, x + side * 1.25, y + 1.4, 0.55, alpha(col, 0.33 * detail));
                ink.line(x - side * 0.72, y + 0.7, x - side * 0.3, y + 1.75, 0.48, alpha(col, 0.30 * detail));
            }
            if let Some(&(_, hem, _)) = TREE_TIERS.get(i + 1) {
                let edge = w * (hem - top) / h;
                ink.poly(&[(-edge, hem), (0., top), (edge, hem), (edge + 2.2, hem + 3.0),
                    (edge * 0.52, hem + 2.1), (0., hem + 3.9), (-edge * 0.6, hem + 2.65),
                    (-edge - 1.8, hem + 2.45)], alpha(hex(0x092f27), 0.42 * detail));
            }
        }
        // Snow hangs in gentle scallops with a blue-grey lip underneath.
        let lobes = [6, 5, 4][i];
        let span = 2.0 * w / lobes as f32;
        for j in 0..lobes {
            let x = left + j as f32 * span;
            let sag = [1.2, 1.65, 1.35][(i + j) % 3];
            let arc = |drop: f32| -> [(f32, f32); 5] {
                std::array::from_fn(|k| {
                    let t = k as f32 * 0.25;
                    (x + t * span, base - 1.3 + drop + sag * 4.0 * t * (1.0 - t))
                })
            };
            if detail > 0.0 {
                ink.path(&arc(0.48), 2.15, alpha(hex(0xb2ccdc), detail));
            }
            ink.path(&arc(0.0), 2.0, hex(SNOW));
        }
    }
    ink.details(false);
}

fn snow_globe(ink: &mut Ink, p: &Pose, pal: &[Rgba]) {
    let base = hex(crate::trinkets::pick(p, &crate::trinkets::GLOBE_BASE));
    let shake = if p.poked < 6.0 { (-p.poked * 0.7).exp() } else { 0.0 };
    ink.rect(-13.0, -7.0, 26.0, 7.0, 2.0, base);
    ink.details(true);
    ink.rect(-13.0, -5.0, 26.0, 1.4, 0.0, hex(GOLD));
    ink.details(false);
    let (cx, cy, r) = (0.0, -19.0, 12.5);
    ink.circle(cx, cy, r, [0.80, 0.90, 1.0, 0.28]);
    ink.details(true);
    // inside: a snowy mound, a little house and a tree
    let mound: Vec<(f32, f32)> = (0..=12).map(|i| {
        let a = PI * i as f32 / 12.0;
        (cx + a.cos() * 11.6, cy + 6.0 - a.sin() * 3.2)
    }).collect();
    let mut m = mound.clone();
    m.push((cx - 11.0, cy + 9.0));
    m.push((cx + 11.0, cy + 9.0));
    ink.poly(&m, hex(SNOW));
    ink.rect(cx - 6.0, cy - 1.0, 6.0, 5.0, 0.3, hex(0xb8743c));
    ink.poly(&[(cx - 7.0, cy - 1.0), (cx - 3.0, cy - 5.0), (cx + 1.0, cy - 1.0)], pc(pal, p.seed % 4));
    ink.rect(cx - 4.0, cy + 1.0, 2.0, 2.0, 0.2, hex(WARM));
    ink.poly(&[(cx + 3.0, cy + 4.0), (cx + 5.5, cy - 4.0), (cx + 8.0, cy + 4.0)], hex(GREEN));
    // flakes drifting; a click sets them whirling
    for k in 0..14u32 {
        let h1 = hash(p.seed, 120 + k);
        let h2 = hash(p.seed, 140 + k);
        let fall = (p.t * (0.05 + 0.04 * h2) + h1).fract();
        let ang = p.t * (0.5 + h2) * (0.2 + 2.5 * shake) + h1 * TAU;
        let rr = r * 0.8 * (0.3 + 0.7 * h2);
        let calm = (cx + (h1 - 0.5) * r * 1.5 + (p.t * 0.8 + k as f32).sin() * 1.0, cy - r * 0.8 + fall * r * 1.4);
        let swirl = (cx + ang.cos() * rr, cy + ang.sin() * rr * 0.9);
        let x = lerp(calm.0, swirl.0, shake.min(1.0));
        let y = lerp(calm.1, swirl.1, shake.min(1.0));
        if (x - cx).powi(2) + (y - cy).powi(2) < (r - 1.0).powi(2) {
            ink.circle(x, y, 0.55, hex(0xffffff));
        }
    }
    // glass: rim and highlight
    let ring: Vec<(f32, f32)> = (0..=24).map(|i| {
        let a = TAU * i as f32 / 24.0;
        (cx + a.cos() * r, cy + a.sin() * r)
    }).collect();
    ink.path(&ring, 0.8, alpha(hex(0xe8f2ff), 0.9));
    let hl: Vec<(f32, f32)> = (0..=6).map(|i| {
        let a = PI * 1.1 + PI * 0.35 * i as f32 / 6.0;
        (cx + a.cos() * r * 0.75, cy + a.sin() * r * 0.75)
    }).collect();
    ink.path(&hl, 1.2, alpha(hex(0xffffff), 0.7));
    ink.details(false);
}

/// 0..1..0 over `len` seconds once every `period` (offset by `seed`): for idle
/// fidgets that come round now and then.
pub(crate) fn every(t: f32, period: f32, len: f32, seed: u32) -> f32 {
    let s = ((t + hash(seed, 91) * period) % period) / len;
    if s < 1.0 {
        (s * PI).sin()
    } else {
        0.0
    }
}

/// Breathing: a slow rise and fall, `amount` of the height.
pub(crate) fn breath(p: &Pose, amount: f32) -> f32 {
    1.0 + amount * (p.t * 1.9 + hash(p.seed, 92) * 6.0).sin()
}
