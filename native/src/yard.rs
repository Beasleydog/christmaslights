//! The snow yard: life in the drift along the bottom of the screen.
//!
//! - Now and then a sleigh flies over and drops presents that plunge into the snow.
//!   Click one to open it (`reveal`): it flies up to the middle of the screen, pops
//!   open, and a reel of the calendar's finds spins to a stop on what was inside,
//!   which then shrinks and flies down to its place in the yard. What a present can hold
//!   comes from the advent calendar (`advent`): one new find for each day of December.
//! - The finds stay: animals walk the drift, little creatures hop and waddle about,
//!   decorations stand in the snow and glow. Everything can be picked up and moved,
//!   and does something when clicked.
//!
//! Everything here lives in the snow windows and shares their frame clock: it costs
//! nothing while the yard is off, and next to nothing while it's quiet.

use crate::gym;
use crate::advent::{self, Find, Item};
use crate::anim::hash;
use crate::config::Snow;
use crate::critter::{self, Breed};
use crate::feast;
use crate::gfx::Gpu;
use crate::ink::{alpha, hex, lerp, mix, pop, shade, smoothstep, Ink, Rgba, Spring, Xf};
use crate::sleigh;
use crate::decor::{self, Deco, Thing};
use crate::ground::{Event, Feet, Legs};
use crate::snow::{Pile, Rng};
use crate::snowman;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
#[path = "reveal.rs"]
mod reveal;
#[path = "play.rs"]
mod play;

/// The scene stage's scenes (dev builds): (name for `stage NAME`, caption).
pub fn stage_scenes() -> &'static [(&'static str, &'static str)] {
    &play::SCENES
}

// ---- clicking ---------------------------------------------------------------------------
//
// Snow windows are click-through. While the cursor is over something clickable, that
// one window stops being click-through and answers hit tests inside that thing's
// rectangle only; everywhere else clicks fall through as always.

pub static HOVER_HWND: AtomicIsize = AtomicIsize::new(0);
static HOVER_RECT: [AtomicI32; 4] = [AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0)];
/// The button is down after a press on something in the yard (cleared on release).
pub static HELD: AtomicBool = AtomicBool::new(false);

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
    things: Vec<SavedThing>,
    /// when the sleigh comes next (seconds since 1970). Nonzero once the first sleigh
    /// has been scheduled, which is how a new install knows to get one right away.
    next_sleigh: u64,
    /// everything ever found in a present (`advent` keys)
    found: Vec<String>,
    found_colors: std::collections::BTreeMap<String, Vec<u32>>,
    next_id: u32,
    packed: Vec<Packed>,
    /// somebody has been fed (which opens the gym)
    fed: bool,
    /// who's in the gym
    gym: Option<GymVisit>,
}

/// Someone working out. They're already saved at the size they'll come out at, so
/// nothing that happens meanwhile can lose them or the visit.
#[derive(Clone, Serialize, Deserialize)]
struct GymVisit {
    packed: Packed,
    /// which machine (`gym::Workout`)
    #[serde(default)]
    work: u8,
    /// when they went in (ms since 1970), and their size then
    #[serde(default)]
    since: u64,
    #[serde(default)]
    from: f32,
    /// where they were dropped, to come out there if the gym's gone from the screen:
    /// the monitor, and how far across and down it, 0..1
    #[serde(default)]
    mon: usize,
    #[serde(default)]
    at: (f32, f32),
    /// what they were wearing, holding or carrying: put by till they come out
    #[serde(default)]
    kit: Kit,
}

/// Everything that was on somebody, and on that in turn, each still knowing its place.
/// (Places on a snowman are in DIPs here, for whichever monitor they come out on.)
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kit {
    things: Vec<SavedThing>,
    pets: Vec<SavedPet>,
    men: Vec<SavedMan>,
    /// presents, and their ids
    gifts: Vec<(u32, SavedGift)>,
}

impl Kit {
    /// How many of these count towards the yard's limit.
    fn count(&self) -> usize {
        self.things.iter().filter(|t| t.piece.is_none()).count() + self.pets.len() + self.men.len()
    }

    /// Take what's on `host` out of the yard. `host` has just left it, `swell` times
    /// the size it stood at, and is `now` from here on; `food` went in with it.
    fn take(sh: &mut Shared, y: &mut Win, host: Target, swell: f32, now: u32, food: &[SavedThing], sc: f32) -> Kit {
        let mut on = vec![host];
        on.extend(food.iter().map(|f| Target::Thing(f.id)));
        let mut i = 0;
        while i < on.len() {
            on.extend(play::riders(y, on[i]).filter(|t| !on.contains(t)).collect::<Vec<_>>());
            i += 1;
        }
        let riding = |t: Target| on[1 + food.len()..].contains(&t);
        let swells: Vec<(u32, f32)> = y.men.iter().map(|m| (m.id, m.swell)).collect();
        let place = |m: Option<decor::Mount>| m.map(|mut m| {
            let to = play::host_of(&m);
            if let Some(Target::Man(id)) = to {
                let k = if to == Some(host) { swell } else { swells.iter().find(|s| s.0 == id).map_or(1.0, |s| s.1) } / sc;
                (m.dx, m.dy) = (m.dx * k, m.dy * k);
            }
            if to == Some(host) {
                m.to = now;
            }
            m
        });
        let mut kit = Kit::default();
        for t in y.things.iter().filter(|t| riding(Target::Thing(t.id))) {
            let (kind, piece) = save_kind(t.kind);
            kit.things.push(SavedThing { id: t.id, kind, piece, seed: t.seed, taken: t.taken, size: t.size, on: place(t.on), ..Default::default() });
        }
        for p in y.pets.iter().filter(|p| riding(Target::Pet(p.id))) {
            kit.pets.push(SavedPet { id: p.id, breed: p.breed.to_u8(), seed: p.seed, sit: place(p.on), size: p.size });
        }
        for m in y.men.iter().filter(|m| riding(Target::Man(m.id)) && !m.melting) {
            kit.men.push(SavedMan { id: m.id, r: m.r.map(|r| r * m.swell / sc), parts: m.parts, sit: place(m.on), ..Default::default() });
        }
        for g in y.gifts.iter().filter(|g| riding(Target::Gift(g.id))) {
            kit.gifts.push((g.id, SavedGift { find: g.find.map(|i| i.key.to_string()).unwrap_or_default(), rarity: g.rarity, seed: g.seed, w: g.w / sc, cap: g.cap, sit: place(g.on), ..Default::default() }));
        }
        for &t in &on[1 + food.len()..] {
            if !matches!(t, Target::Man(id) if y.men.iter().any(|m| m.id == id && m.melting)) {
                remove_target(sh, y, t);
            }
        }
        kit
    }

    /// Back in the yard, on whoever had them. `slim`: a snowman's come out this many
    /// times the size it went in.
    fn put_back(self, sh: &mut Shared, y: &mut Win, host: u32, slim: f32, at: (f32, f32), sc: f32) {
        let place = |m: Option<decor::Mount>| m.map(|mut m| {
            if let Some(Target::Man(id)) = play::host_of(&m) {
                let k = if id == host { slim } else { 1.0 } * sc;
                (m.dx, m.dy) = (m.dx * k, m.dy * k);
            }
            m
        });
        let mut back = Vec::new();
        for t in &self.things {
            let mut thing = t.live(at.0);
            (thing.y, thing.on) = (at.1, place(t.on));
            back.push(Target::Thing(t.id));
            y.things.push(thing);
        }
        for p in self.pets {
            let mut pet = p.live(at.0, &mut sh.rng);
            (pet.y, pet.on) = (at.1, place(p.sit));
            y.pets.push(pet);
            sh.saved.critters.push(p);
        }
        for m in &self.men {
            let mut man = m.live(at.0, sc, &mut sh.rng);
            (man.y, man.placed, man.on) = (at.1, true, place(m.sit));
            y.men.push(man);
        }
        for (id, g) in &self.gifts {
            let mut gift = g.live(*id, at.0, sc);
            (gift.y, gift.on) = (at.1, place(g.sit));
            y.gifts.push(gift);
        }
        play::fit_at_once(y, &back, sc);
    }
}

impl GymVisit {
    /// How many this counts for towards the yard's limit.
    fn count(&self) -> usize {
        1 + self.kit.count()
    }
    fn guest(&self) -> Option<GymGuest> {
        let (name, who) = match &self.packed.content {
            Content::Snowman(r, parts) => ("Snowman", gym::Who::Man(*r, *parts)),
            Content::Find(_, seed) => {
                let item = self.packed.item()?;
                let filled = self.packed.food.iter().filter_map(|f| f.on?.spot.checked_sub(play::SLOT)).fold(0, |m, b| m | (1u16 << b.min(15)));
                (item.name, match item.find {
                    Find::Thing(d) => gym::Who::Thing(d, *seed, self.packed.taken, filled),
                    Find::Pet(b) => gym::Who::Pet(b, *seed),
                    Find::Snowman => return None,
                })
            }
            Content::Present(_) => return None,
        };
        let to = match &self.packed.content {
            Content::Snowman(r, _) => man_size(r[0]),
            _ => sized(self.packed.size),
        };
        Some(GymGuest { id: self.packed.id, name, who, work: gym::Workout::from_u8(self.work), since: self.since, from: if self.from > 0.05 { self.from } else { to }, to })
    }
    /// Seconds in; past the end if the clock's been put back.
    fn t(&self) -> f32 {
        gym::elapsed(self.since)
    }
}

/// Who the gym on the Yard page shows.
#[derive(Clone, Copy)]
pub struct GymGuest {
    pub id: u32,
    pub name: &'static str,
    pub who: gym::Who,
    pub work: gym::Workout,
    pub since: u64,
    pub from: f32,
    pub to: f32,
}

/// A snowman's size, going by the bottom ball (DIPs): 1 is what presents bring.
fn man_size(r: f32) -> f32 {
    r / 17.0
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedThing {
    id: u32,
    mon: usize,
    /// across the monitor, 0..1
    x: f32,
    kind: u8,
    seed: u32,
    /// hung on, stood on or worn by something else
    on: Option<decor::Mount>,
    /// which bits of food have been pulled off it, and how big it is (0: its usual size)
    taken: u16,
    size: f32,
    /// a bit of food pulled off something: which (`kind` is then a pear, for versions
    /// from before there were any)
    piece: Option<u8>,
}

impl SavedThing {
    fn deco(&self) -> Deco {
        Deco::from_u8(self.piece.unwrap_or(self.kind))
    }
}

// Back from how they're saved, at `x` px. (What they're on is for the caller.)
impl SavedThing {
    fn live(&self, x: f32) -> Thing {
        let mut t = Thing::new(self.id, self.deco(), self.seed, x);
        t.taken = self.taken;
        t.set_size(sized(self.size));
        t
    }
}
impl SavedPet {
    fn live(&self, x: f32, rng: &mut Rng) -> Pet {
        let mut p = Pet::new(self.id, Breed::from_u8(self.breed), self.seed, x, rng);
        p.set_size(sized(self.size));
        p
    }
}
impl SavedMan {
    fn live(&self, x: f32, sc: f32, rng: &mut Rng) -> Man {
        let mut m = Man::new(self.id, x, self.r.map(|r| r * sc), self.parts, rng);
        (m.born, m.age) = (1.0, 1.0);
        m
    }
}
impl SavedGift {
    fn live(&self, id: u32, x: f32, sc: f32) -> Gift {
        let mut g = new_gift(id, x, 0.0, self.rarity, self.seed, self.w.max(30.0) * sc);
        g.find = advent::by_key(&self.find);
        g.state = GState::Land;
        g.cap = self.cap;
        g
    }
}

/// A thing's kind as it's saved: (`kind`, `piece`).
fn save_kind(d: Deco) -> (u8, Option<u8>) {
    if d.is_piece() {
        (Deco::Pear.to_u8(), Some(d.to_u8()))
    } else {
        (d.to_u8(), None)
    }
}

/// A saved size (0 from before they were saved).
fn sized(v: f32) -> f32 {
    if v > 0.05 {
        v.min(feast::BIGGEST)
    } else {
        1.0
    }
}

/// The regular schedule uses one clock: time is cut into windows of this many seconds
/// (counted from 1970, UTC), and each window gets exactly one sleigh at a time picked
/// from the window's number. Every copy of the app works out the same times, so they
/// all see it together, with no server.
const SLEIGH_WINDOW: u64 = 5 * 3600;
/// Mixed into the window number; change it and every install moves to a new schedule.
const SLEIGH_SEED: u64 = 0x5_1E16_C0DE;

/// When the shared sleigh comes in window `n`: somewhere from one to four hours in,
/// so two in a row are always at least two hours apart (at most eight).
fn sleigh_in_window(n: u64) -> u64 {
    // splitmix64
    let mut z = n.wrapping_add(SLEIGH_SEED).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    n * SLEIGH_WINDOW + 3600 + z % (3 * 3600)
}

/// The first shared sleigh strictly after `t`.
fn next_shared_sleigh(t: u64) -> u64 {
    let n = t / SLEIGH_WINDOW;
    let here = sleigh_in_window(n);
    let regular = if here > t { here } else { sleigh_in_window(n + 1) };

    // Dec 17, 2026 at 8:30 and 9:30 PM EST (Dec 18 at 01:30 and 02:30 UTC).
    const BONUS: [u64; 2] = [1_797_557_400, 1_797_561_000];
    BONUS.into_iter().filter(|&at| at > t).fold(regular, u64::min)
}

#[test]
fn december_17_bonus_drops_preserve_the_regular_schedule() {
    let afternoon = 1_797_539_346; // 3:29:06 PM EST
    let evening = 1_797_564_142; // 10:22:22 PM EST
    assert_eq!(next_shared_sleigh(afternoon - 1), afternoon);
    assert_eq!(next_shared_sleigh(afternoon), 1_797_557_400);
    assert_eq!(next_shared_sleigh(1_797_557_400), 1_797_561_000);
    assert_eq!(next_shared_sleigh(1_797_561_000), evening);
    assert_eq!(next_shared_sleigh(evening), 1_797_574_825); // 1:20:25 AM EST
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedPet {
    id: u32,
    breed: u8,
    seed: u32,
    /// sitting on, or hanging from, something else (a present by its place in the list)
    sit: Option<decor::Mount>,
    /// how big it's grown (0: its usual size)
    size: f32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedMan {
    id: u32,
    mon: usize,
    /// across the monitor, 0..1
    x: f32,
    /// ball radii in DIPs
    r: [f32; 3],
    parts: snowman::Parts,
    /// sitting on, or hanging from, something else (a present by its place in the list)
    sit: Option<decor::Mount>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedGift {
    mon: usize,
    x: f32,
    /// what's inside (an `advent` key; empty for presents from before the calendar)
    find: String,
    rarity: u8,
    seed: u32,
    /// width in DIPs
    w: f32,
    cap: f32,
    /// stacked on another present: its place in this list (older saves)
    under: Option<usize>,
    /// sitting on, or hanging from, something else (a present by its place in the list)
    sit: Option<decor::Mount>,
}

/// A packed copy retains its own appearance, even for non-calendar items.
/// The ID is a single-use ticket so a repeated click can't withdraw it twice.
#[derive(Clone, Serialize, Deserialize)]
struct Packed {
    id: u32,
    content: Content,
    /// as in `SavedThing`
    #[serde(default)]
    taken: u16,
    #[serde(default)]
    size: f32,
    #[serde(default)]
    piece: Option<u8>,
    /// other food put where its own was pulled off, gone in with it
    #[serde(default)]
    food: Vec<SavedThing>,
}

#[derive(Clone, Serialize, Deserialize)]
enum Content {
    Find(String, u32),
    Snowman([f32; 3], snowman::Parts),
    Present(SavedGift),
}

pub struct BoxTile {
    pub id: u32,
    pub name: &'static str,
    pub art: Option<(Find, crate::album::Look)>,
}

impl Packed {
    fn new(id: u32, content: Content) -> Packed {
        Packed { id, content, taken: 0, size: 0.0, piece: None, food: Vec::new() }
    }
    /// What a find in here is.
    fn item(&self) -> Option<&'static Item> {
        match (self.piece, &self.content) {
            (Some(d), _) => advent::thing(Deco::from_u8(d)),
            (None, Content::Find(key, _)) => advent::by_key(key),
            _ => None,
        }
    }
    fn tile(&self) -> Option<BoxTile> {
        let (name, art) = match &self.content {
            Content::Find(_, seed) => {
                let item = self.item()?;
                (item.name, Some((item.find, crate::album::Look { seed: Some(*seed), taken: self.taken, ..Default::default() })))
            }
            Content::Snowman(r, parts) => ("Snowman", Some((Find::Snowman, crate::album::Look {
                snowman: Some((*r, *parts)), ..Default::default()
            }))),
            Content::Present(_) => ("Wrapped present", None),
        };
        Some(BoxTile { id: self.id, name, art })
    }
}

fn save_path() -> std::path::PathBuf {
    crate::config::config_dir().join("yard.json")
}

fn load_saved() -> Saved {
    // An old or busy machine can fail a read for a moment (a scanner holding the file).
    for _ in 0..5 {
        if let Some(saved) = read_saved() {
            return saved;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    // Still unreadable: keep a copy, so starting over can never cost the old yard.
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let keep = crate::config::config_dir().join(format!("yard.unreadable-{secs}.json"));
    if std::fs::copy(save_path(), &keep).is_ok() {
        crate::config::log_line(&format!("yard.json couldn't be read; kept a copy as {}", keep.display()));
    }
    Saved::default()
}

fn backup_path() -> std::path::PathBuf {
    crate::config::config_dir().join("yard.backup.json")
}

/// Leftover temp files from saves that never finished. Call once at startup,
/// before anything saves.
pub fn clean_temp_files() {
    let Ok(entries) = std::fs::read_dir(crate::config::config_dir()) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("yard.") && name.ends_with(".tmp") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Write `bytes` to `path` without ever leaving it half written: into a temp file of
/// its own, then swapped in. A virus scanner or indexer often holds a fresh file open
/// for a moment, so the swap gets a few quick tries before it counts as a failure.
pub fn write_file_safely(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = path.parent().unwrap_or(std::path::Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().map_or_else(|| "save".into(), |n| n.to_string_lossy());
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!("{name}.{}-{n}.tmp", std::process::id()));
    let result = std::fs::write(&tmp, bytes).and_then(|()| {
        let mut tries = 0;
        loop {
            match std::fs::rename(&tmp, path) {
                Err(_) if tries < 3 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(15 * tries));
                }
                result => return result,
            }
        }
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// How long to wait before trying a failed save again: quickly at first, then less often.
fn retry_delay(fails: u32) -> f32 {
    [0.1, 0.25, 0.5, 1.0, 2.0][(fails.max(1) - 1).min(4) as usize]
}

/// Saves failing this long count as real trouble, worth telling the person about.
pub const SAVE_TROUBLE_AFTER: f32 = 30.0;

#[derive(Default)]
struct SaveHealth {
    /// failed writes in a row
    fails: u32,
    /// seconds since the first of them
    failing_for: f32,
    error: String,
}

fn read_saved() -> Option<Saved> {
    let mut saved: Saved = match std::fs::read_to_string(save_path()) {
        Ok(json) => serde_json::from_str(&json).ok()?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Saved::default(),
        Err(_) => return None,
    };
    saved.upgrade();
    Some(saved)
}

impl Saved {
    fn upgrade(&mut self) {
        self.next_id = self.things.iter().map(|t| t.id)
            .chain(self.critters.iter().map(|p| p.id))
            .chain(self.snowmen.iter().map(|m| m.id))
            .chain(self.packed.iter().map(|p| p.id))
            .chain(self.gym.iter().flat_map(|g| {
                let k = &g.kit;
                std::iter::once(g.packed.id).chain(k.things.iter().map(|t| t.id)).chain(k.pets.iter().map(|p| p.id)).chain(k.men.iter().map(|m| m.id)).chain(k.gifts.iter().map(|g| g.0))
            }))
            .max().unwrap_or(0).max(self.next_id);
        let ids = self.things.iter_mut().map(|t| &mut t.id)
            .chain(self.critters.iter_mut().map(|p| &mut p.id))
            .chain(self.snowmen.iter_mut().map(|m| &mut m.id));
        // Both processes assign the same IDs when reading a save from before IDs existed.
        for id in ids {
            if *id == 0 {
                self.next_id += 1;
                *id = self.next_id;
            }
        }
        for t in &self.things {
            let d = t.deco();
            if d.colors() > 1 && !d.is_piece() {
                if let Some(item) = advent::all().find(|it| it.find == Find::Thing(d) && self.found.iter().any(|key| key == it.key)) {
                    record_color(&mut self.found_colors, item.key, t.seed % d.colors());
                }
            }
        }
    }
}

fn record_color(colors: &mut std::collections::BTreeMap<String, Vec<u32>>, key: &str, color: u32) {
    let list = colors.entry(key.to_string()).or_default();
    if let Err(i) = list.binary_search(&color) {
        list.insert(i, color);
    }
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
    pub tree_height: Option<f32>,
    // Includes a tree currently being unwrapped on any monitor.
    tree_claimed: bool,
    rng: Rng,
    pub palette: Vec<Rgba>,
    sleigh_in: f32,
    /// menorah candles lit tonight, and when to look at the date again
    candles: u8,
    date_check: f32,
    saved: Saved,
    save_due: bool,
    /// the last thing written to yard.json, so an unchanged yard isn't rewritten
    last_json: String,
    save_check: f32,
    save_health: SaveHealth,
    /// yard.json was copied to yard.backup.json before this run first replaced it
    backed_up: bool,
    fast: bool,
    ink: Ink,
    /// admin commands waiting for the next step (they need a window and its snow)
    admin: Vec<Admin>,
    /// finds to take out of the yard, and how many windows have looked for one
    remove: Vec<(&'static Item, u8)>,
    /// presents stay shut once the yard is full (`config::YARD_LIMIT`)
    limit: bool,
    /// A present or box placement was blocked by a full yard.
    want_limit_help: bool,
    tree_help_in: Option<f32>,
    /// the reel's grey shadows, on the GPU
    reveal_imgs: reveal::Imgs,
    /// the reel ticks and chimes
    sounds: bool,
}

/// What a dev build's admin panel can ask of the yard.
enum Admin {
    /// a present holding this drops out of the sky
    Gift(&'static Item),
    /// straight out of a present: shown off, then put down
    Show(&'static Item),
    /// put straight down in the yard
    Place(&'static Item),
    /// every calendar find, put down in a row
    PlaceAll,
    /// the scene stage (`play`): `all`, a scene's name, or `stop`
    Stage(String),
}

impl Shared {
    pub fn new() -> Shared {
        // HL_YARD_FAST=1: a sleigh every half minute
        let fast = std::env::var_os("HL_YARD_FAST").is_some_and(|v| v != "0");
        let mut rng = Rng(0x5107_BA11 ^ (std::process::id().wrapping_mul(2654435761)));
        let _ = rng.next();
        let mut sh = Shared {
            tree_height: None,
            tree_claimed: false,
            rng,
            palette: vec![hex(0xc23a2f), hex(0x2f8f5b), hex(0xe3b34c), hex(0x2446a8)],
            sleigh_in: 0.0,
            candles: advent::candles(),
            date_check: 60.0,
            saved: load_saved(),
            save_due: false,
            last_json: String::new(),
            save_check: 0.0,
            save_health: SaveHealth::default(),
            backed_up: false,
            admin: Vec::new(),
            remove: Vec::new(),
            fast,
            ink: Ink::new(),
            limit: true,
            want_limit_help: false,
            tree_help_in: None,
            reveal_imgs: reveal::Imgs::default(),
            sounds: true,
        };
        // `sleigh_in` is a countdown for the odd sleigh off the shared clock (a new
        // install's first, a dev command, fast mode); the rest come at `next_sleigh`.
        // One that came by while the yard was off is missed, like everyone else's.
        sh.sleigh_in = if fast {
            8.0
        } else if sh.saved.next_sleigh == 0 {
            // the very first time (a new install, or the update that brings the yard):
            // the sleigh comes right away, so there's something to open
            6.0
        } else {
            f32::INFINITY
        };
        sh.saved.next_sleigh = next_shared_sleigh(unix_now());
        // HL_STAGE=all (or a scene's name): play the yard's scenes one after another
        if let Some(v) = std::env::var("HL_STAGE").ok().filter(|v| !v.trim().is_empty() && v != "0") {
            sh.admin.push(Admin::Stage(v.trim().to_string()));
        }
        sh
    }

    fn id(&mut self) -> u32 {
        self.saved.next_id += 1;
        self.saved.next_id
    }

    /// A dev build's admin command: `sleigh`, `day N` (0 = the real date),
    /// `findall`, `forget`, `gift KEY`, `show KEY`, `place KEY`, `placeall`.
    /// Take one of these (an `advent` key) out of the yard: the newest one that isn't
    /// in someone's hand. Done in the next step of whichever window has one.
    pub fn remove(&mut self, key: &str) {
        if let Some(it) = advent::by_key(key) {
            self.remove.push((it, 0));
        }
    }

    pub fn admin(&mut self, cmd: &str) {
        let mut words = cmd.split_whitespace();
        let verb = words.next().unwrap_or("");
        let item = words.next().and_then(advent::by_key);
        match (verb, item) {
            ("sleigh", _) => self.sleigh_in = 0.0,
            ("day", _) => {
                let d = cmd.split_whitespace().nth(1).and_then(|v| v.parse::<u8>().ok()).unwrap_or(0);
                advent::pretend(d);
                self.candles = advent::candles();
            }
            ("findall", _) => {
                for it in advent::all() {
                    self.discover(it.key);
                    if let Find::Thing(d) = it.find {
                        if d.colors() <= 1 {
                            continue;
                        }
                        for color in 0..d.colors() {
                            record_color(&mut self.saved.found_colors, it.key, color);
                        }
                    }
                }
                write_saved(self);
            }
            ("forget", _) => {
                self.saved.found.clear();
                self.saved.found_colors.clear();
                write_saved(self);
            }
            ("gift", Some(it)) => self.admin.push(Admin::Gift(it)),
            ("show", Some(it)) => self.admin.push(Admin::Show(it)),
            ("place", Some(it)) => self.admin.push(Admin::Place(it)),
            ("placeall", _) => self.admin.push(Admin::PlaceAll),
            ("remove", Some(it)) => self.remove(it.key),
            ("stage", _) => self.admin.push(Admin::Stage(cmd.split_whitespace().nth(1).unwrap_or("all").to_string())),
            _ => {}
        }
    }

    /// Note something found in a present, for the collection.
    fn discover(&mut self, what: &str) {
        if !self.saved.found.iter().any(|f| f == what) {
            self.saved.found.push(what.to_string());
            self.save_due = true;
        }
    }

    fn discover_color(&mut self, item: &Item, seed: u32) {
        if let Find::Thing(d) = item.find {
            if d.colors() > 1 {
                record_color(&mut self.saved.found_colors, item.key, seed % d.colors());
                self.save_due = true;
            }
        }
    }

    /// Check live windows, including in-flight rewards, before processing any clicks.
    /// A tree recorded in the calendar alone doesn't mean it's still owned.
    pub fn check_trees<'a>(&mut self, mut yards: impl Iterator<Item = &'a Win>) {
        self.tree_claimed = yards.any(|y| {
            y.things.iter().any(|t| t.kind == Deco::Tree)
                || y.reveal.as_ref().and_then(|r| r.unopened()).and_then(|g| g.find).is_some_and(|i| i.key == "tree")
                || y.unwraps.iter().any(|u| u.item.key == "tree")
        });
    }

    /// Outstanding gifts (including boxed ones) may have been rolled before
    /// the first tree was earned. Reserve it only when a gift is actually opened.
    fn open_find(&mut self, rolled: Option<&'static Item>, rng: &mut Rng) -> &'static Item {
        if !self.tree_claimed && !self.saved.packed.iter().any(|p| matches!(&p.content, Content::Find(k, _) if k == "tree"))
            && !self.saved.gym.iter().any(|g| g.kit.things.iter().any(|t| t.deco() == Deco::Tree)) {
            self.tree_claimed = true;
            return &advent::TREE;
        }
        rolled.filter(|it| it.key != "tree").unwrap_or_else(|| self.pick_find(rng))
    }

    /// Regular gifts exclude the guaranteed tree. While any of today's finds are still out there,
    /// every present has the same fair shot at one of them, on the first of December
    /// or the twenty-fourth: a quarter with one left to find, more with two or three
    /// (`today_chance`). Likely, never sure: what's missed stays findable, and is
    /// five times likelier than something already found.
    /// Otherwise now and then a snowman, or something from an earlier day.
    /// No limits: the yard can fill up as much as it likes.
    fn pick_find(&self, rng: &mut Rng) -> &'static Item {
        let today_chance = |left: usize| 0.25 + 0.1 * (left.saturating_sub(1)) as f32;
        let days = advent::days(advent::season_year());
        let n = advent::open_days().clamp(1, days.len());
        let open = days[..n].concat();
        let saved = &self.saved;
        let have = |k: &str| saved.found.iter().any(|f| f == k);
        // today's still out there: they get their own draw, and none of the rest
        let hunting: Vec<&'static Item> = days[n - 1].iter().copied().filter(|it| !have(it.key)).collect();
        if !hunting.is_empty() && rng.next() < today_chance(hunting.len()) {
            return hunting[(rng.next() * hunting.len() as f32) as usize % hunting.len()];
        }
        if rng.next() < 0.2 {
            return &advent::SNOWMAN;
        }
        let weights: Vec<f32> = open
            .iter()
            .map(|it| if hunting.iter().any(|t| t.key == it.key) { 0.0 } else if have(it.key) { 1.0 } else { 5.0 })
            .collect();
        let total: f32 = weights.iter().sum();
        if total <= 0.0 {
            // the first day, still hunting: nothing else is out yet
            return &advent::SNOWMAN;
        }
        let mut v = rng.next() * total;
        for (it, w) in open.iter().zip(&weights) {
            if v < *w {
                return it;
            }
            v -= w;
        }
        open.iter().zip(&weights).rev().find(|(_, w)| **w > 0.0).map_or(&advent::SNOWMAN, |(it, _)| it)
    }

    /// A seed for a new `item` that gives it the colour option there's least of in the
    /// yard (a thing's option is `seed % options`), so getting one again brings a
    /// different colour while there are colours still to have. Ties go either way.
    fn tint_seed(&self, item: &Item, raw: u32) -> u32 {
        let Find::Thing(d) = item.find else { return raw };
        let n = d.colors();
        if n <= 1 {
            return raw;
        }
        let mut have = vec![0u32; n as usize];
        for t in self.saved.things.iter().filter(|t| t.kind == d.to_u8()) {
            have[(t.seed % n) as usize] += 1;
        }
        let least = have.iter().copied().min().unwrap_or(0);
        let start = (raw / n) % n;
        let want = (0..n).map(|i| (start + i) % n).find(|&v| have[v as usize] == least).unwrap_or(0);
        raw - raw % n + want
    }

    pub fn set_limit(&mut self, on: bool) {
        self.limit = on;
    }

    /// Sounds on or off; off cuts short anything playing.
    pub fn set_sounds(&mut self, on: bool) {
        if self.sounds && !on {
            crate::sound::stop_all();
        }
        self.sounds = on;
    }

    /// The limit is on and the yard holds as much as it's allowed to.
    fn full(&self) -> bool {
        let s = &self.saved;
        // (loose bits of food don't count: they were there already)
        self.limit && s.things.iter().filter(|t| t.piece.is_none()).count() + s.critters.len() + s.snowmen.len() + s.gym.as_ref().map_or(0, GymVisit::count) >= crate::config::YARD_LIMIT
    }

    /// True once after the yard limit blocked an addition.
    /// Why saving has kept failing, once it has for `SAVE_TROUBLE_AFTER` seconds.
    pub fn save_trouble(&self) -> Option<&str> {
        let h = &self.save_health;
        (h.fails > 0 && h.failing_for >= SAVE_TROUBLE_AFTER).then_some(h.error.as_str())
    }

    pub fn take_limit_help(&mut self) -> bool {
        std::mem::take(&mut self.want_limit_help)
    }

    fn tree_landed(&mut self, u: &Unwrap) {
        if u.item.key == advent::TREE.key && u.new && u.start.is_some() && !self.saved.found.iter().any(|k| k == u.item.key) {
            self.discover(u.item.key);
            self.tree_help_in = Some(0.85);
        }
    }

    pub fn take_tree_help(&mut self) -> bool {
        self.tree_help_in.take_if(|delay| *delay <= 0.0).is_some()
    }

    pub fn set_palette(&mut self, p: &[[u8; 3]]) {
        if !p.is_empty() {
            self.palette = p.iter().map(|&c| crate::ink::rgb8(c)).collect();
        }
    }

    /// Advance the yard's clocks. Returns which window gets the sleigh, if it's time.
    pub fn tick(&mut self, dt: f32, widths: &[f32], busy_sleigh: bool) -> Option<usize> {
        if let Some(delay) = &mut self.tree_help_in {
            *delay -= dt;
        }
        self.date_check -= dt;
        if self.date_check <= 0.0 {
            self.date_check = 60.0;
            self.candles = advent::candles();
        }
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
        let mut sleigh = None;
        if !busy_sleigh {
            self.sleigh_in -= dt;
            // by the wall clock, not by counting frames, so sleep and hibernate
            // can't push this install out of step with everyone else
            let now = unix_now();
            let shared = !self.fast && now >= self.saved.next_sleigh;
            if self.sleigh_in <= 0.0 || shared {
                if self.fast {
                    self.sleigh_in = 30.0;
                } else {
                    self.sleigh_in = f32::INFINITY;
                    self.saved.next_sleigh = next_shared_sleigh(now);
                }
                self.save_due = true;
                sleigh = pick(&mut self.rng);
            }
        }
        sleigh
    }
}

// ---- one monitor's yard ------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Target {
    Gift(u32),
    Man(u32),
    Pet(u32),
    Thing(u32),
}

pub struct Win {
    men: Vec<Man>,
    gifts: Vec<Gift>,
    pets: Vec<Pet>,
    things: Vec<Thing>,
    bits: Vec<Bit>,
    unwraps: Vec<Unwrap>,
    /// a present being opened in the middle of the screen
    reveal: Option<reveal::Reveal>,
    sleigh: Option<Sleigh>,
    cur: Option<(f32, f32)>,
    prev: Option<(f32, f32)>,
    cv: (f32, f32),
    hover: Option<Target>,
    /// a snowman or an animal picked up with the mouse
    drag: Option<Drag>,
    /// a bit of food under the cursor that dragging would pull off: where, how big
    part_hover: Option<((f32, f32), f32)>,
    /// Alt has been seen held during this drag
    alt_seen: bool,
    click_through: bool,
    poofs: Vec<Poof>,
    /// something is moving: the snow clock should run at full rate
    pub lively: bool,
    t: f32,
    /// the yard's residents getting on with each other (`play`)
    play: play::Play,
}


impl Win {
    pub fn new() -> Win {
        Win {
            men: vec![],
            gifts: vec![],
            pets: vec![],
            things: vec![],
            bits: vec![],
            unwraps: vec![],
            reveal: None,
            sleigh: None,
            cur: None,
            prev: None,
            cv: (0.0, 0.0),
            hover: None,
            drag: None,
            part_hover: None,
            alt_seen: false,
            click_through: true,
            poofs: Vec::new(),
            lively: false,
            t: 0.0,
            play: play::Play::default(),
        }
    }
    pub fn has_sleigh(&self) -> bool {
        self.sleigh.is_some()
    }

    pub fn has_moved_drag(&self) -> bool {
        self.drag.is_some_and(|d| d.moved)
    }

}

/// Something picked up with the mouse. Until the cursor moves a few pixels it is
/// still just a click.
#[derive(Clone, Copy)]
struct Drag {
    target: Target,
    /// where it is relative to the cursor
    off: (f32, f32),
    from: (f32, f32),
    moved: bool,
    /// grabbed by this bit of food on it, which comes off once it's dragged
    part: Option<feast::Part>,
}

impl Drag {
    fn moved_to(self, point: (f32, f32), sc: f32) -> bool {
        self.moved || (point.0 - self.from.0).hypot(point.1 - self.from.1) > 6.0 * sc
    }
}

struct Man {
    id: u32,
    x: f32,
    y: f32,
    placed: bool,
    r: [f32; 3],
    parts: snowman::Parts,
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
    /// being carried by the mouse
    held: bool,
    /// let go of: falling back to the snow
    vy: f32,
    air: bool,
    /// sitting on, or hanging from, something else (`play`)
    on: Option<decor::Mount>,
    /// eating this; and how many times bigger it's still to grow for it
    meal: Option<feast::Meal>,
    swell: f32,
    /// food's being held up to it
    offered: bool,
    /// this monitor's scale (its size is in px)
    sc: f32,
}

impl Man {
    fn would_eat(&self) -> bool {
        self.alive() && self.born >= 1.0 && !self.held && !self.air && self.meal.is_none_or(|m| m.t > feast::GULP + 0.6)
    }
    fn new(id: u32, x: f32, r: [f32; 3], parts: snowman::Parts, rng: &mut Rng) -> Man {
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
            held: false,
            vy: 0.0,
            air: false,
            on: None,
            meal: None,
            swell: 1.0,
            offered: false,
            sc: 1.0,
        }
    }
    fn rect(&self) -> [f32; 4] {
        [self.x - self.r[0], self.y - snowman::height(self.r, &self.parts), self.x + self.r[0], self.y]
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
}

struct Gift {
    id: u32,
    /// what's inside (presents saved before the calendar find out when opened)
    find: Option<&'static Item>,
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
    hover: Spring,
    /// seconds left of a "not yet" shake (clicked while the yard is full)
    nope: f32,
    /// sitting on, or hanging from, something else (`play`)
    on: Option<decor::Mount>,
    /// being carried by the mouse
    held: bool,
}

impl Gift {
    fn h(&self) -> f32 {
        self.w * 0.74
    }
    fn bottom(&self) -> f32 {
        self.y + self.sink.x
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
    feet: Feet,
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
    happy: f32,
    chase_seen: f32,
    glance: f32,
    glance_at: f32,
    /// being carried by the mouse
    held: bool,
    /// sitting on, or hanging from, something else (`play`), and tipped this far
    on: Option<decor::Mount>,
    rot: f32,
    /// how big it's grown, times its usual size, and `grow` following that
    size: f32,
    grow: Spring,
    /// eating this
    meal: Option<feast::Meal>,
    /// food's being held up to it: its mouth opens
    offered: bool,
    hope: Spring,
}

impl Pet {
    fn set_size(&mut self, size: f32) {
        self.size = size;
        self.grow = Spring::new(size);
    }
    fn would_eat(&self) -> bool {
        !self.held && !self.feet.busy() && self.meal.is_none_or(|m| m.t > feast::GULP + 0.6)
    }
    fn new(id: u32, breed: Breed, seed: u32, x: f32, rng: &mut Rng) -> Pet {
        Pet {
            id,
            breed,
            seed,
            x,
            y: 0.0,
            feet: Feet::default(),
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
            happy: 0.0,
            chase_seen: 0.0,
            glance: 0.0,
            glance_at: 2.0,
            held: false,
            on: None,
            rot: 0.0,
            size: 1.0,
            grow: Spring::new(1.0),
            meal: None,
            offered: false,
            hope: Spring::default(),
        }
    }
    /// What its legs can do, at this monitor's scale.
    fn legs(&self, sc: f32) -> Legs {
        let unit = sc * self.size();
        let tall = self.breed.height() * unit;
        // gentle drifts are walked over; only a real step (the taskbar's edge) is jumped
        Legs { half: self.breed.half_len() * unit, step: tall * 0.45, jump: (tall * 2.2).max(70.0 * sc), sink: 1.5 * unit, top_speed: self.breed.run_speed() * unit * 1.3 }
    }
    fn size(&self) -> f32 {
        Pet::size_of(self.breed) * self.grow.x.max(0.05)
    }
    fn size_of(b: Breed) -> f32 {
        match b {
            Breed::Moose => 1.3,
            _ if b.is_dog() => 1.2,
            _ => 0.95,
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

/// A find coming out of a present: it rises out of the box and is shown off big in
/// the middle of the screen, then shrinks and flies down to its place in the yard,
/// where it comes to life.
struct Unwrap {
    item: &'static Item,
    seed: u32,
    /// the top of the open box
    from: (f32, f32),
    /// where it'll stand (ground under its middle)
    to: (f32, f32),
    t: f32,
    /// its first time out of a present
    new: bool,
    /// shown off already (by the reel): it starts down from here, (x, ground y, size
    /// multiple), at `SHOW_HOLD`
    start: Option<(f32, f32, f32)>,
}

/// When a shown-off find reaches the middle, starts back down, and arrives, s.
const SHOW_RISE: f32 = 0.6;
const SHOW_HOLD: f32 = 2.0;
const SHOW_END: f32 = 2.9;

/// A find's (half width, height) at scale 1, px per sc.
fn find_size(f: Find) -> (f32, f32) {
    match f {
        Find::Thing(d) => {
            let (hw, h) = d.size();
            (hw * decor::UNIT, h * decor::UNIT)
        }
        Find::Pet(b) => {
            let k = Pet::size_of(b);
            (b.half_len() * k * 1.3, b.height() * k * if b.is_dog() { 1.0 } else { 1.3 })
        }
        Find::Snowman => snowman::GIFT_SIZE,
    }
}

/// Where a shown-off find is at its time `u.t`: (x, ground y, size multiple, how much
/// it's on show 0..1). Out of the box up to the middle of the screen, growing; a
/// moment there, bobbing; then it shrinks back to life size on its way down.
fn show_path(u: &Unwrap, w: f32, hgt: f32, sc: f32) -> (f32, f32, f32, f32) {
    let (_, tall) = find_size(u.item.find);
    let big = ((hgt * 0.3).min(320.0 * sc) / (tall * sc)).clamp(2.0, 6.0);
    let mid = (w * 0.5, hgt * 0.5 + tall * sc * big * 0.5);
    let t = u.t;
    if t < SHOW_RISE {
        let k = smoothstep(0.0, SHOW_RISE, t);
        let x = lerp(u.from.0, mid.0, k);
        let y = lerp(u.from.1, mid.1, k) - (k * PI).sin() * 40.0 * sc;
        (x, y, lerp(0.4, big, k), k)
    } else if t < SHOW_HOLD {
        let s = t - SHOW_RISE;
        let bob = (s * 3.2).sin() * 5.0 * sc;
        (mid.0, mid.1 + bob, big * (1.0 + 0.03 * (s * 4.0).sin()), 1.0)
    } else {
        let (mid, big) = match u.start {
            Some((x, y, k)) => ((x, y), k),
            None => (mid, big),
        };
        let k = smoothstep(SHOW_HOLD, SHOW_END, t);
        let arc = (k * PI).sin() * 60.0 * sc;
        (lerp(mid.0, u.to.0, k), lerp(mid.1, u.to.1, k) - arc, lerp(big, 1.0, k), 1.0 - k)
    }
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
    // fresh windows: no reveal is running, so no shadows are needed
    sh.reveal_imgs = reveal::Imgs::default();
    let saved = sh.saved.clone();
    let last = yards.len() - 1;
    for m in &saved.snowmen {
        let wi = m.mon.min(last);
        let (w, sc) = dims[wi];
        yards[wi].men.push(m.live((m.x * w).clamp(30.0 * sc, w - 30.0 * sc), sc, &mut sh.rng));
    }
    let mut gift_ids = Vec::new();
    for g in &saved.gifts {
        let wi = g.mon.min(last);
        let (w, sc) = dims[wi];
        let id = sh.id();
        gift_ids.push((wi, id));
        yards[wi].gifts.push(g.live(id, (g.x * w).clamp(30.0 * sc, w - 30.0 * sc), sc));
    }
    // what everything sits on or hangs from; presents get new ids, so one sitting on
    // a present remembers it by its place in the saved list
    let back = |m: Option<decor::Mount>, wi: usize| -> Option<decor::Mount> {
        let mut m = m.filter(|m| play::restorable(m))?;
        if m.kind == 3 {
            let g = gift_ids.get(m.to as usize).filter(|g| g.0 == wi)?;
            m.to = g.1;
        }
        Some(m)
    };
    for (i, g) in saved.gifts.iter().enumerate() {
        let Some(&(wi, id)) = gift_ids.get(i) else { continue };
        // older saves: stacked straight on top of the present below
        let old = g.under.map(|u| decor::Mount { to: u as u32, kind: 3, spot: play::FREE, dx: 0.0, dy: -g.w.max(30.0) * 0.74, to2: 0 });
        let on = back(g.sit.or(old), wi).filter(|m| !(m.kind == 3 && m.to == id));
        if let Some(gift) = yards[wi].gifts.iter_mut().find(|gf| gf.id == id) {
            gift.on = on;
        }
    }
    for (m, wi) in saved.snowmen.iter().map(|m| (m, m.mon.min(last))) {
        let on = back(m.sit, wi);
        if let Some(man) = yards[wi].men.iter_mut().find(|x| x.id == m.id) {
            man.on = on;
        }
    }
    for t in &saved.things {
        let wi = t.mon.min(last);
        let (w, sc) = dims[wi];
        let mut thing = t.live((t.x * w).clamp(30.0 * sc, w - 30.0 * sc));
        thing.on = back(t.on, wi);
        yards[wi].things.push(thing);
    }
    let pw = primary.min(last);
    let (w, sc) = dims[pw];
    for p in &saved.critters {
        let x = (0.1 + 0.8 * sh.rng.next()) * w;
        let mut pet = p.live(x.max(40.0 * sc), &mut sh.rng);
        pet.on = back(p.sit, pw);
        yards[pw].pets.push(pet);
    }
}

/// Remember the current state (before windows are torn down, and for saving).
pub fn snapshot(sh: &mut Shared, yards: &[&Win], dims: &[(f32, f32)]) {
    let mut snowmen = Vec::new();
    let mut gifts = Vec::new();
    let mut things = Vec::new();
    let mut critters = sh.saved.critters.clone();
    for (wi, y) in yards.iter().enumerate() {
        let (w, sc) = dims[wi];
        // a present being opened is still a present until the reel stops
        let opening = y.reveal.as_ref().and_then(|r| r.unopened());
        let first = gifts.len();
        let kept: Vec<&Gift> = y.gifts.iter().filter(|g| !y.play.staged(Target::Gift(g.id))).chain(opening).collect();
        // presents get new ids each time the yard comes back: one sitting on a present
        // remembers it by its place in the saved list
        let keep = |m: Option<decor::Mount>| -> Option<decor::Mount> {
            let mut m = m?;
            if m.kind == 3 {
                m.to = (first + kept.iter().position(|k| k.id == m.to)?) as u32;
            } else if let Some(Target::Man(id)) = play::host_of(&m) {
                // (it's saved as big as it's going to get)
                let k = y.men.iter().find(|x| x.id == id).map_or(1.0, |x| x.swell);
                (m.dx, m.dy) = (m.dx * k, m.dy * k);
            }
            Some(m)
        };
        for m in y.men.iter().filter(|m| !y.play.staged(Target::Man(m.id))) {
            if m.melting {
                continue;
            }
            snowmen.push(SavedMan { id: m.id, mon: wi, x: m.x / w, r: m.r.map(|r| r * m.swell / sc), parts: m.parts, sit: keep(m.on) });
        }
        for g in &kept {
            gifts.push(SavedGift { mon: wi, x: g.x / w, find: g.find.map(|i| i.key.to_string()).unwrap_or_default(), rarity: g.rarity, seed: g.seed, w: g.w / sc, cap: g.cap, under: None, sit: keep(g.on) });
        }
        for t in y.things.iter().filter(|t| !y.play.staged(Target::Thing(t.id))) {
            let (kind, piece) = save_kind(t.kind);
            things.push(SavedThing { id: t.id, mon: wi, x: t.x / w, kind, seed: t.seed, on: keep(t.on), taken: t.taken, size: t.size, piece });
        }
        for p in &y.pets {
            if let Some(c) = critters.iter_mut().find(|c| c.id == p.id) {
                c.sit = keep(p.on);
                c.size = p.size;
            }
        }
    }
    sh.saved.snowmen = snowmen;
    sh.saved.gifts = gifts;
    sh.saved.things = things;
    sh.saved.critters = critters;
}

/// Write the yard to disk now and then (and right away after something big), but only
/// when it actually changed.
pub fn save_if_due(sh: &mut Shared, yards: &[&Win], dims: &[(f32, f32)], dt: f32) {
    if sh.save_health.fails > 0 {
        sh.save_health.failing_for += dt;
    }
    sh.save_check -= dt;
    if sh.save_check <= 0.0 {
        sh.save_check = 15.0;
        sh.save_due = true;
    }
    if !sh.save_due {
        return;
    }
    sh.save_due = false;
    snapshot(sh, yards, dims);
    write_saved(sh);
}

/// True once the yard on disk matches the one in memory.
fn write_saved(sh: &mut Shared) -> bool {
    let Ok(json) = serde_json::to_string_pretty(&sh.saved) else { return false };
    if json == sh.last_json {
        return true;
    }
    if !sh.backed_up {
        // the yard as this run found it, a restore point if anything goes wrong later
        sh.backed_up = true;
        if save_path().exists() {
            let _ = write_file_safely(&backup_path(), &std::fs::read(save_path()).unwrap_or_default());
        }
    }
    match write_file_safely(&save_path(), json.as_bytes()) {
        Ok(()) => {
            if sh.save_health.fails > 0 {
                crate::config::log_line(&format!("yard saved again after {} failed tries", sh.save_health.fails));
            }
            sh.save_health = SaveHealth::default();
            sh.last_json = json;
            true
        }
        Err(error) => {
            if sh.save_health.fails == 0 {
                crate::config::log_line(&format!("couldn't save the yard: {error}"));
            }
            sh.save_health.fails += 1;
            sh.save_health.error = error.to_string();
            sh.save_check = sh.save_check.min(retry_delay(sh.save_health.fails));
            false
        }
    }
}

/// Save everything now (the yard is being turned off, or the app is closing).
pub fn save_now(sh: &mut Shared, yards: &[&Win], dims: &[(f32, f32)]) {
    snapshot(sh, yards, dims);
    write_saved(sh);
}

/// The last save before the app closes: there's no later frame to try again on, so
/// keep at it for up to a second.
pub fn save_on_exit(sh: &mut Shared, yards: &[&Win], dims: &[(f32, f32)]) {
    snapshot(sh, yards, dims);
    for _ in 0..10 {
        if write_saved(sh) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    crate::config::log_line(&format!("closed without saving the yard: {}", sh.save_health.error));
}

/// Start over: no snowmen, presents, animals or decorations. What's been found
/// stays in the collection.
pub fn clear_all(sh: &mut Shared, yards: &mut [&mut Win], hwnds: &[isize]) {
    for (y, &h) in yards.iter_mut().zip(hwnds) {
        release(y, h);
        **y = Win::new();
    }
    sh.reveal_imgs = reveal::Imgs::default();
    sh.saved.critters.clear();
    sh.saved.snowmen.clear();
    sh.saved.gifts.clear();
    sh.saved.things.clear();
    sh.saved.gym = None;
    write_saved(sh);
}

fn new_gift(id: u32, x: f32, y: f32, rarity: u8, seed: u32, w: f32) -> Gift {
    Gift {
        id,
        find: None,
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
        hover: Spring::default(),
        nope: 0.0,
        on: None,
        held: false,
    }
}

// ---- simulation ---------------------------------------------------------------------------------

/// A ball, a present or anything else hitting the snow: dig a crater, bank the rims,
/// and throw powder and clumps.
#[allow(clippy::too_many_arguments)]
fn thump(pile: &mut Pile, puffs: &mut Vec<Puff>, bits: &mut Vec<Bit>, rng: &mut Rng, c: &Ctx, x: f32, half: f32, dig: f32, force: f32) {
    // with the snow off there's nothing to dig or throw
    if c.s.yard_only {
        return;
    }
    let sc = c.sc;
    let surf = pile.support_y(x - half, x + half);
    let reach = half * 1.4;
    let area = pile.carve(x - reach, x + reach, |cx| {
        let d = (cx - x) / reach;
        dig * (1.0 - d * d).max(0.0)
    });
    let cap = c.s.pile_depth * sc * 1.4;
    for side in [-1.0f32, 1.0] {
        pile.heap(x + side * reach * 1.2, area * 0.32, half * 0.8, cap);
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
pub fn step(sh: &mut Shared, y: &mut Win, pile: &mut Pile, puffs: &mut Vec<Puff>, c: &Ctx, start_sleigh: bool) {
    let dt = c.dt;
    if dt <= 0.0 {
        return;
    }
    for poof in &mut y.poofs {
        poof.age += dt;
    }
    y.poofs.retain(|poof| poof.age < POOF_TIME);
    y.t += dt;
    let mut lively = !y.poofs.is_empty() || y.has_moved_drag();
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

    if start_sleigh && y.sleigh.is_none() {
        start_the_sleigh(y, &mut rng, c);
    }
    for cmd in std::mem::take(&mut sh.admin) {
        run_admin(sh, y, pile, &mut rng, c, cmd);
        lively = true;
    }
    // removals: whichever window has one takes it; the rest pass it on for a moment
    let mut left = Vec::new();
    for (it, tries) in std::mem::take(&mut sh.remove) {
        if take_away(sh, y, it) {
            sh.save_due = true;
            lively = true;
        } else if tries < 30 {
            left.push((it, tries + 1));
        }
    }
    sh.remove.extend(left);

    step_sleigh(sh, y, &mut rng, c, &mut lively);
    step_men(sh, y, pile, puffs, &mut rng, c, &mut lively);
    step_gifts(sh, y, pile, puffs, &mut rng, c, &mut lively);
    reveal::step(sh, y, pile, &mut rng, c, &mut lively);
    step_pets(sh, y, pile, &mut rng, c, &mut lively);
    step_things(sh, y, pile, puffs, &mut rng, c, &mut lively);
    play::step(sh, y, pile, puffs, &mut rng, c, &mut lively);
    step_bits(sh, y, pile, &mut rng, c, &mut lively);
    hover_and_click(sh, y, &mut rng, c);

    y.lively = lively || y.part_hover.is_some();
    sh.rng = rng;
}

fn step_men(sh: &mut Shared, y: &mut Win, pile: &mut Pile, puffs: &mut Vec<Puff>, rng: &mut Rng, c: &Ctx, lively: &mut bool) {
    let (dt, sc) = (c.dt, c.sc);
    let sleigh_x = y.sleigh.as_ref().map(|s| s.x);
    let cur = y.cur;
    let cv = y.cv;
    let speed = (cv.0 * cv.0 + cv.1 * cv.1).sqrt();
    let ev_scale = if sh.fast { 0.2 } else { 1.0 };
    let mut started_wave: Vec<f32> = Vec::new();
    let mut thumps: Vec<(f32, f32, f32)> = Vec::new();
    let mut fed: Vec<u32> = Vec::new();
    let mut grew: Vec<(u32, f32)> = Vec::new();
    for m in y.men.iter_mut() {
        m.age += dt;
        m.sc = sc;
        let mut chewing = false;
        if let Some(meal) = &mut m.meal {
            *lively = true;
            if meal.step(dt) {
                m.pop.kick(-90.0 * sc);
                fed.push(m.id);
            }
            chewing = meal.t < feast::GULP;
            if meal.t >= feast::LEN {
                m.meal = None;
            }
            m.next_event = m.next_event.max(2.0);
        }
        if m.swell != 1.0 && !chewing {
            // getting bigger
            *lively = true;
            let k = if (m.swell - 1.0).abs() < 0.002 { m.swell } else { m.swell.powf(1.0 - (-dt * 7.0).exp()) };
            m.r = m.r.map(|r| r * k);
            grew.push((m.id, k));
            m.swell = if k == m.swell { 1.0 } else { m.swell / k };
        }
        let surf = pile.support_y(m.x - m.r[0] * 0.5, m.x + m.r[0] * 0.5);
        let d = pile.depth_at(m.x);
        let base = surf + (d * 0.5).min(m.r[0] * 0.28);
        if !m.placed {
            m.y = base;
            m.placed = true;
        }
        if m.on.is_some() && !m.held {
            // standing on another snowman's head: `play` puts it there
        } else if m.held {
            *lively = true;
        } else if m.air {
            // let go of: it drops and lands with a thud
            *lively = true;
            m.vy = (m.vy + crate::ground::GRAVITY * sc * dt).min(1400.0 * sc);
            m.y += m.vy * dt;
            if m.y >= base {
                let force = (m.vy / (900.0 * sc)).clamp(0.2, 1.2);
                m.y = base;
                m.air = false;
                m.pop.kick(m.vy * 0.25);
                m.hat_lift.kick(-m.vy * 0.3);
                thumps.push((m.x, m.r[0], force));
                m.vy = 0.0;
            }
        } else {
            m.y += (base - m.y) * (1.0 - (-dt * 6.0).exp());
        }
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
        let mut oh = if m.offered { 1.0 } else { 0.0 };
        *lively |= m.offered;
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
        m.lean.step(0.0, 7.0, 0.35, dt);
        // a snowman rocks, it never tips over
        let lim = 0.3;
        if m.lean.x.abs() > lim {
            m.lean.x = m.lean.x.clamp(-lim, lim);
            m.lean.v *= -0.3;
        }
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
            if !c.s.yard_only {
                pile.heap(m.x, vol * (m.melt - before), m.r[0] * 1.4, c.s.pile_depth * sc * 1.2);
            }
        }
    }
    // (places on a snowman are in px, so they spread out with it)
    for (id, k) in grew {
        play::spread(y, Target::Man(id), k);
    }
    for id in fed {
        swallowed(sh, y, Target::Man(id), rng, sc);
    }
    for (x, r, force) in thumps {
        thump(pile, puffs, &mut y.bits, rng, c, x, r * 0.8, r * 0.2 * force, force);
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
    for gi in 0..y.gifts.len() {
        let g = &mut y.gifts[gi];
        if g.held {
            continue;
        }
        if g.on.is_some() {
            // sitting on something (or hanging): `play` puts it there
            g.sink.step(0.0, 14.0, 1.0, dt);
            g.y0 = g.y;
            g.hover.step(if y.hover == Some(Target::Gift(g.id)) { 1.0 } else { 0.0 }, 18.0, 0.6, dt);
            if g.sink.v.abs() > 0.5 || (g.hover.x > 0.01 && g.hover.x < 0.99) {
                *lively = true;
            }
            continue;
        }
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
                let surf = pile.support_y(g.x - g.w * 0.45, g.x + g.w * 0.45);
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
                    if !c.s.yard_only {
                        let cap = c.s.pile_depth * sc * 1.4;
                        pile.heap(x - half - 5.0 * sc, sink * g.w * 0.28, 7.0 * sc, cap);
                        pile.heap(x + half + 5.0 * sc, sink * g.w * 0.28, 7.0 * sc, cap);
                    }
                    thump(pile, puffs, &mut y.bits, rng, c, x, half * 0.8, 0.0, force);
                    sh.save_due = true;
                }
            }
            GState::Land => {
                let surf = pile.support_y(g.x - g.w * 0.45, g.x + g.w * 0.45);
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
                if g.nope > 0.0 {
                    // a quick side-to-side "not yet", dying away
                    g.nope = (g.nope - dt).max(0.0);
                    let k = (g.nope / 0.7).powf(0.8);
                    g.rot = g.settle + ((0.7 - g.nope) * 34.0).sin() * 0.16 * k;
                    *lively = true;
                }
                // snow collects on the lid while it's snowing
                g.cap = (g.cap + dt * (c.s.amount / 100.0).min(3.0) * c.s.pile_rate.min(3.0) / 400.0).min(1.0);
                g.hover.step(if y.hover == Some(Target::Gift(g.id)) { 1.0 } else { 0.0 }, 18.0, 0.6, dt);
                if g.hover.x > 0.01 && g.hover.x < 0.99 {
                    *lively = true;
                }
            }
        }
    }
}

/// A present opened at `x` (its top at `top`): out comes its find, to be shown off
/// and then put down beside the box.
#[allow(clippy::too_many_arguments)]
fn give_reward(sh: &mut Shared, y: &mut Win, pile: &Pile, rng: &mut Rng, c: &Ctx, x: f32, top: f32, find: Option<&'static Item>) {
    let sc = c.sc;
    let item = find.unwrap_or_else(|| sh.pick_find(rng));
    let collected = item.find != Find::Snowman;
    let new = collected && !sh.saved.found.iter().any(|f| f == item.key);
    if collected {
        sh.discover(item.key);
    }
    let (hw, _) = find_size(item.find);
    let half = hw * sc;
    let side = if rng.next() < 0.5 { -1.0 } else { 1.0 };
    let tx = (x + side * (half + 34.0 * sc)).clamp(half + 20.0 * sc, c.w - half - 20.0 * sc);
    let ty = pile.support_y(tx - half * 0.5, tx + half * 0.5);
    let seed = sh.tint_seed(item, (rng.next() * 4e9) as u32);
    sh.discover_color(item, seed);
    y.unwraps.push(Unwrap { item, seed, from: (x, top), to: (tx, ty), t: 0.0, new, start: None });
}

/// Carry out an admin command in this window.
fn run_admin(sh: &mut Shared, y: &mut Win, pile: &Pile, rng: &mut Rng, c: &Ctx, cmd: Admin) {
    let sc = c.sc;
    let somewhere = |rng: &mut Rng| c.w * (0.25 + 0.5 * rng.next());
    let put = |sh: &mut Shared, y: &mut Win, rng: &mut Rng, item: &'static Item, x: f32| {
        if item.find != Find::Snowman {
            sh.discover(item.key);
        }
        let ty = pile.support_y(x - 4.0 * sc, x + 4.0 * sc);
        let seed = sh.tint_seed(item, (rng.next() * 4e9) as u32);
        let u = Unwrap { item, seed, from: (x, ty), to: (x, ty), t: SHOW_END, new: false, start: None };
        arrive(sh, y, pile, rng, c.sc, &u);
    };
    match cmd {
        Admin::Gift(item) => {
            let day = advent::day_of(advent::season_year(), item.key);
            let id = sh.id();
            let seed = (rng.next() * 4e9) as u32;
            let w = (40.0 + 12.0 * rng.next()) * sc;
            let mut g = new_gift(id, somewhere(rng), -40.0 * sc, advent::tier(day), seed, w);
            g.find = Some(item);
            g.vrot = rng.next() - 0.5;
            y.gifts.push(g);
        }
        Admin::Show(item) => {
            let x = somewhere(rng);
            let top = pile.support_y(x - 4.0 * sc, x + 4.0 * sc) - 20.0 * sc;
            give_reward(sh, y, pile, rng, c, x, top, Some(item));
        }
        Admin::Place(item) => {
            let x = somewhere(rng);
            put(sh, y, rng, item, x);
        }
        Admin::PlaceAll => {
            let mut cal = advent::calendar(advent::season_year());
            cal.insert(0, &advent::TREE);
            let n = cal.len() as f32;
            for (i, item) in cal.iter().enumerate() {
                put(sh, y, rng, item, c.w * (0.04 + 0.92 * (i as f32 + 0.5) / n));
            }
        }
        Admin::Stage(what) => {
            play::stage_cmd(sh, y, pile, rng, c, &what);
            return;
        }
    }
    sh.save_due = true;
}

/// Take the newest `it` out of this window's yard, unless it's being carried.
/// Snowmen melt away; anything else is just gone.
fn take_away(sh: &mut Shared, y: &mut Win, it: &Item) -> bool {
    let held = y.drag.as_ref().map(|d| d.target);
    match it.find {
        Find::Thing(d) => {
            let Some(t) = y.things.iter().rev().find(|t| t.kind == d && held != Some(Target::Thing(t.id))) else { return false };
            remove_target(sh, y, Target::Thing(t.id));
        }
        Find::Pet(b) => {
            let Some(p) = y.pets.iter().rev().find(|p| p.breed == b && held != Some(Target::Pet(p.id))) else { return false };
            remove_target(sh, y, Target::Pet(p.id));
        }
        Find::Snowman => {
            let Some(m) = y.men.iter_mut().rev().find(|m| !m.melting && held != Some(Target::Man(m.id))) else { return false };
            m.melting = true;
        }
    }
    if y.hover.is_some_and(|h| !matches!(h, Target::Gift(_))) {
        y.hover = None;
    }
    true
}

fn remove_target(sh: &mut Shared, y: &mut Win, target: Target) {
    match target {
        Target::Gift(id) => y.gifts.retain(|g| g.id != id),
        Target::Thing(id) => y.things.retain(|t| t.id != id),
        Target::Man(id) => y.men.retain(|m| m.id != id),
        Target::Pet(id) => {
            y.pets.retain(|p| p.id != id);
            sh.saved.critters.retain(|p| p.id != id);
        }
    }
    if y.drag.is_some_and(|d| d.target == target) {
        y.drag = None;
    }
}

pub fn trash_dragged(sh: &mut Shared, y: &mut Win, point: (f32, f32), sc: f32, slot: usize) -> bool {
    let Some(packed) = pack_dragged(sh, y, point, sc) else { return false };
    sh.saved.packed.insert(slot.min(sh.saved.packed.len()), packed);
    true
}

/// What dropping what's being dragged on the gym would do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GymAnswer {
    Welcome = 1,
    /// it isn't an animal or a friend
    NotForThat = 2,
    /// one at a time
    Busy = 3,
    /// already down to their usual size
    Small = 4,
}

pub fn gym_answer(sh: &Shared, y: &Win) -> Option<GymAnswer> {
    let drag = y.drag?;
    // how big they are, if they're somebody
    let size = match drag.target {
        _ if drag.part.is_some() => None,
        Target::Pet(id) => y.pets.iter().find(|c| c.id == id).map(|c| c.size),
        Target::Man(id) => y.men.iter().find(|m| m.id == id && m.alive()).map(|m| man_size(m.r[0])),
        Target::Thing(id) => y.things.iter().find(|t| t.id == id && feast::eats(t.kind)).map(|t| t.size),
        Target::Gift(_) => None,
    };
    let Some(size) = size else { return Some(GymAnswer::NotForThat) };
    Some(if !gym::can_slim(size) { GymAnswer::Small } else if sh.saved.gym.is_some() { GymAnswer::Busy } else { GymAnswer::Welcome })
}

/// Put what's being dragged on one of the gym's machines. `mon` and `at` say where it
/// was dropped.
pub fn send_to_gym(sh: &mut Shared, y: &mut Win, point: (f32, f32), sc: f32, work: gym::Workout, mon: usize, at: (f32, f32)) -> bool {
    if gym_answer(sh, y) != Some(GymAnswer::Welcome) {
        return false;
    }
    let Some(host) = y.drag.map(|d| d.target) else { return false };
    let swell = y.men.iter().find(|m| Target::Man(m.id) == host).map_or(1.0, |m| m.swell);
    let Some(mut packed) = pack_dragged(sh, y, point, sc) else { return false };
    let kit = Kit::take(sh, y, host, swell, packed.id, &packed.food, sc);
    let from = match &mut packed.content {
        Content::Snowman(r, _) => {
            let from = man_size(r[0]);
            let k = gym::slimmer(from) / from;
            *r = r.map(|v| v * k);
            from
        }
        _ => {
            let from = sized(packed.size);
            packed.size = gym::slimmer(from);
            from
        }
    };
    sh.saved.gym = Some(GymVisit { packed, work: work as u8, since: gym::now(), from, mon, at, kit });
    sh.save_due = true;
    true
}

/// The machine someone in the gym has finished on, and where they come out if it isn't
/// on the screen: the monitor, and how far across and down it. `None` while they're still at it.
pub fn gym_done(sh: &Shared) -> Option<(gym::Workout, usize, (f32, f32))> {
    sh.saved.gym.as_ref().filter(|g| g.t() >= gym::LEN).map(|g| (gym::Workout::from_u8(g.work), g.mon, g.at))
}

/// Hop out of the gym into the yard at `point`.
pub fn leave_gym(sh: &mut Shared, y: &mut Win, width: f32, sc: f32, point: (f32, f32)) {
    let Some(visit) = sh.saved.gym.take() else { return };
    let Some(d) = BoxDrag::of(sh, &visit.packed, sc) else { return };
    let side = if point.0 > width * 0.5 { -1.0 } else { 1.0 };
    let id = visit.packed.id;
    let slim = match &visit.packed.content {
        Content::Snowman(r, _) if visit.from > 0.05 => man_size(r[0]) / visit.from,
        _ => 1.0,
    };
    d.settle(sh, y, width, point, visit.packed, (side * 150.0 * sc, -430.0 * sc));
    visit.kit.put_back(sh, y, id, slim, point, sc);
    let mut rng = Rng(sh.rng.0);
    sparkle(&mut y.bits, &mut rng, point.0, point.1, 16, 16.0 * sc, &sh.palette, sc);
    sh.rng = rng;
}

/// Take what's being dragged out of the yard, as it's kept in the box or the gym.
fn pack_dragged(sh: &mut Shared, y: &mut Win, point: (f32, f32), sc: f32) -> Option<Packed> {
    let mut drag = y.drag.filter(|drag| drag.moved_to(point, sc))?;
    if drag.part.is_some() {
        let mut rng = Rng(sh.rng.0);
        pull_off(sh, y, &mut drag, &mut rng, sc);
        sh.rng = rng;
        y.drag = Some(drag);
    }
    let (mut taken, mut size, mut piece) = (0, 0.0, None);
    let content = match drag.target {
        Target::Thing(id) => y.things.iter().find(|t| t.id == id).and_then(|t| {
            (taken, size, piece) = (t.taken, t.size, save_kind(t.kind).1);
            // (a bit of food goes in as a pear, for versions from before there were any)
            advent::thing(if piece.is_some() { Deco::Pear } else { t.kind }).map(|it| Content::Find(it.key.into(), t.seed))
        }),
        Target::Pet(id) => y.pets.iter().find(|p| p.id == id).and_then(|p| {
            size = p.size;
            advent::all().find(|it| it.find == Find::Pet(p.breed)).map(|it| Content::Find(it.key.into(), p.seed))
        }),
        Target::Man(id) => y.men.iter().find(|m| m.id == id).map(|m| Content::Snowman(m.r.map(|r| r * m.swell / sc), m.parts)),
        Target::Gift(id) => y.gifts.iter().find(|g| g.id == id).map(|g| Content::Present(SavedGift {
            find: g.find.map(|i| i.key.into()).unwrap_or_default(), rarity: g.rarity,
            seed: g.seed, w: g.w / sc, cap: g.cap, ..Default::default()
        })),
    };
    let content = content?;
    let mut food = Vec::new();
    if let Target::Thing(host) = drag.target {
        y.things.retain(|t| {
            let Some(on) = t.on.filter(|m| !t.held && m.kind == 0 && m.to == host && m.spot >= play::SLOT) else { return true };
            let (kind, piece) = save_kind(t.kind);
            food.push(SavedThing { id: t.id, kind, piece, seed: t.seed, taken: t.taken, size: t.size, on: Some(on), ..Default::default() });
            false
        });
    }
    let id = sh.id();
    remove_target(sh, y, drag.target);
    y.hover = None;
    Some(Packed { taken, size, piece, food, ..Packed::new(id, content) })
}

/// Settings starts a drag, but the actual figure travels on the desktop layer.
/// Keep the ticket in the save until release, so cancellation and restarts are safe.
pub struct BoxDrag {
    id: u32,
    scale: f32,
    half_height: f32,
    figure: Figure,
    last_x: Option<f32>,
}

enum Figure {
    Thing(Thing),
    Pet(Pet),
    Man(Man),
    Gift(Gift),
}

impl Shared {
    // Both ends are tickets, so a stale Settings view cannot move another copy.
    pub fn move_in_box(&mut self, id: u32, target: u32) {
        let packed = &mut self.saved.packed;
        let Some(from) = packed.iter().position(|p| p.id == id) else { return };
        let Some(to) = packed.iter().position(|p| p.id == target) else { return };
        if from != to {
            let item = packed.remove(from);
            packed.insert(to, item);
            write_saved(self);
        }
    }
}

impl BoxDrag {
    pub fn start(sh: &Shared, id: u32, scale: f32) -> Option<Self> {
        Self::of(sh, sh.saved.packed.iter().find(|p| p.id == id)?, scale)
    }

    fn of(sh: &Shared, packed: &Packed, scale: f32) -> Option<Self> {
        let id = packed.id;
        let mut rng = Rng(sh.rng.0);
        let (figure, height) = match &packed.content {
            Content::Find(_, seed) => {
                let find = packed.item()?.find;
                let size = sized(packed.size);
                let figure = match find {
                    Find::Thing(d) => {
                        let mut t = Thing::new(id, d, *seed, 0.0);
                        t.held = true;
                        t.taken = packed.taken;
                        t.set_size(size);
                        Figure::Thing(t)
                    }
                    Find::Pet(b) => {
                        let mut p = Pet::new(id, b, *seed, 0.0, &mut rng);
                        p.held = true;
                        p.happy = 1.0;
                        p.set_size(size);
                        Figure::Pet(p)
                    }
                    Find::Snowman => return None,
                };
                (figure, find_size(find).1 * scale * size)
            }
            Content::Snowman(r, parts) => {
                let mut m = Man::new(id, 0.0, r.map(|v| v * scale), *parts, &mut rng);
                m.born = 1.0;
                m.placed = true;
                let height = snowman::height(m.r, parts);
                (Figure::Man(m), height)
            }
            Content::Present(g) => {
                let mut gift = new_gift(id, 0.0, 0.0, g.rarity, g.seed, g.w * scale);
                gift.find = advent::by_key(&g.find);
                gift.cap = g.cap;
                let height = gift.h();
                (Figure::Gift(gift), height)
            }
        };
        Some(Self { id, scale, half_height: height * 0.5, figure, last_x: None })
    }

    pub fn follow(&mut self, x: f32, dt: f32) {
        let dx = x - self.last_x.replace(x).unwrap_or(x);
        let sway = (-dx / (self.scale * dt.max(0.001) * 900.0)).clamp(-0.5, 0.5);
        match &mut self.figure {
            Figure::Thing(t) => { t.wob.step(sway * 4.0, 10.0, 0.65, dt); }
            Figure::Pet(p) => p.phase += dt * 2.2,
            Figure::Man(m) => { m.lean.step(sway, 9.0, 0.45, dt); }
            Figure::Gift(g) => g.rot += (sway * 0.4 - g.rot) * (1.0 - (-dt * 15.0).exp()),
        }
    }

    pub fn rescale(&mut self, scale: f32) {
        if scale == self.scale { return }
        let k = scale / self.scale;
        self.half_height *= k;
        match &mut self.figure {
            Figure::Man(m) => m.r = m.r.map(|r| r * k),
            Figure::Gift(g) => g.w *= k,
            _ => {}
        }
        self.scale = scale;
    }

    pub fn draw(&self, sh: &mut Shared, gpu: &Gpu, time: f32, pointer: (f32, f32)) {
        let at = (pointer.0, pointer.1 + self.half_height);
        let sc = self.scale;
        let line = 1.25 * sc;
        match &self.figure {
            Figure::Thing(t) => t.draw(&mut sh.ink, gpu, sc, line, &sh.palette, time, sh.candles, at),
            Figure::Pet(p) => draw_pet(&mut sh.ink, gpu, p, time, line, sc, at),
            Figure::Man(m) => draw_man(&mut sh.ink, gpu, m, time, line, &sh.palette, at, false),
            Figure::Gift(g) => draw_gift(&mut sh.ink, gpu, g, &sh.palette, time, line, sc, at),
        }
    }

    pub fn release(self, sh: &mut Shared, y: &mut Win, width: f32, pointer: (f32, f32)) -> bool {
        let Some(i) = sh.saved.packed.iter().position(|p| p.id == self.id) else { return false };
        let free = matches!(&self.figure, Figure::Gift(_)) || matches!(&self.figure, Figure::Thing(t) if t.kind.is_piece());
        if !free && sh.full() {
            sh.want_limit_help = true;
            return false;
        }
        let packed = sh.saved.packed.remove(i);
        self.settle(sh, y, width, pointer, packed, (0.0, 0.0));
        true
    }

    /// Put it in the yard, thrown at `v` px/s.
    fn settle(self, sh: &mut Shared, y: &mut Win, width: f32, pointer: (f32, f32), packed: Packed, v: (f32, f32)) {
        let sc = self.scale;
        let bottom = pointer.1 + self.half_height;
        let x = |half: f32| {
            let margin = half.min(width * 0.5);
            pointer.0.clamp(margin, width - margin)
        };
        let host = match &self.figure {
            Figure::Thing(t) => Some(t.id),
            _ => None,
        };
        match self.figure {
            Figure::Thing(mut t) => {
                t.x = x(t.kind.size().0 * t.unit(sc));
                t.y = bottom;
                t.drop_from_hand(v.0, v.1);
                y.things.push(t);
            }
            Figure::Pet(mut p) => {
                p.x = x(p.breed.half_len() * sc * p.size());
                p.y = bottom;
                p.held = false;
                if v.0 != 0.0 {
                    p.dir = v.0.signum();
                    p.turn = Spring::new(p.dir);
                }
                p.feet.launch(&mut p.vx, v.0, v.1);
                sh.saved.critters.push(SavedPet { id: p.id, breed: p.breed.to_u8(), seed: p.seed, sit: None, size: p.size });
                y.pets.push(p);
            }
            Figure::Man(mut m) => {
                m.x = x(m.r[0]);
                m.y = bottom;
                m.air = true;
                m.vy = v.1;
                y.men.push(m);
            }
            Figure::Gift(mut g) => {
                g.x = x(g.w);
                g.y = bottom;
                y.gifts.push(g);
            }
        }
        // and whatever was put in the places of its own food, back in them
        if let (Some(host), false) = (host, packed.food.is_empty()) {
            for f in packed.food {
                let Some(on) = f.on else { continue };
                let mut t = f.live(pointer.0);
                t.y = bottom;
                if t.id == 0 {
                    t.id = sh.id();
                }
                t.on = Some(decor::Mount { to: host, ..on });
                y.things.push(t);
            }
        }
        sh.save_due = true;
    }
}

pub fn poof(sh: &mut Shared, y: &mut Win, center: (f32, f32), sc: f32) {
    y.poofs.push(Poof { center, radius: 17.0 * sc, age: 0.0, seed: sh.rng.0 });
    let _ = sh.rng.next();
}

#[derive(Default)]
pub struct Inventory {
    pub found: Vec<String>,
    pub colors: std::collections::BTreeMap<String, Vec<u32>>,
    pub total: usize,
    pub packed: Vec<BoxTile>,
    /// somebody's been fed: there's a gym now
    pub gym_open: bool,
    pub gym: Option<GymGuest>,
}

/// The collection and individual items from the same saved snapshot.
pub fn inventory() -> Option<Inventory> {
    read_saved().map(Saved::into_inventory)
}

impl Saved {
    fn into_inventory(self) -> Inventory {
        let total = self.things.iter().filter(|t| t.piece.is_none()).count() + self.critters.len() + self.snowmen.len() + self.gym.as_ref().map_or(0, GymVisit::count);
        // (or was, by a version from before that was written down)
        let grown = gym::can_slim;
        let gym_open = self.fed || self.gym.is_some()
            || self.critters.iter().any(|p| grown(p.size))
            || self.things.iter().any(|t| t.piece.is_none() && grown(t.size) && feast::eats(t.deco()))
            || self.packed.iter().any(|p| p.piece.is_none() && grown(p.size) && p.item().is_some_and(|i| match i.find {
                Find::Thing(d) => feast::eats(d),
                Find::Pet(_) => true,
                Find::Snowman => false,
            }));
        let gym = self.gym.as_ref().and_then(GymVisit::guest);
        let packed = self.packed.iter().filter_map(Packed::tile).collect();
        Inventory { found: self.found, colors: self.found_colors, total, packed, gym_open, gym }
    }
}

#[cfg(test)]
mod inventory_tests {
    use super::*;

    fn scratch_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hl-save-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn leftovers(dir: &std::path::Path) -> Vec<String> {
        std::fs::read_dir(dir).unwrap().flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp")).collect()
    }

    #[test]
    fn safe_write_replaces_the_file_and_leaves_no_temp_files() {
        let dir = scratch_dir("replace");
        let path = dir.join("yard.json");
        write_file_safely(&path, b"first").unwrap();
        write_file_safely(&path, b"second").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        assert!(leftovers(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_write_fails_cleanly_while_another_program_locks_the_save() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = scratch_dir("locked");
        let path = dir.join("yard.json");
        write_file_safely(&path, b"good").unwrap();
        // a scanner that opened it without letting anyone delete or replace it
        let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
        assert!(write_file_safely(&path, b"new").is_err());
        assert!(leftovers(&dir).is_empty());
        drop(lock);
        assert_eq!(std::fs::read(&path).unwrap(), b"good");
        write_file_safely(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_trouble_waits_for_failures_to_last_and_clears_on_success() {
        let mut sh = Shared::new();
        assert!(sh.save_trouble().is_none());
        sh.save_health = SaveHealth { fails: 3, failing_for: SAVE_TROUBLE_AFTER - 1.0, error: "locked".into() };
        assert!(sh.save_trouble().is_none());
        sh.save_health.failing_for = SAVE_TROUBLE_AFTER;
        assert_eq!(sh.save_trouble(), Some("locked"));
        sh.save_health = SaveHealth::default();
        assert!(sh.save_trouble().is_none());
        assert_eq!(retry_delay(1), 0.1);
        assert_eq!(retry_delay(99), 2.0);
    }

    #[test]
    fn tree_help_waits_for_the_first_unboxed_tree_to_settle() {
        let mut sh = Shared::new();
        sh.saved = Saved::default();
        let mut u = Unwrap { item: &advent::TREE, seed: 1, from: (0.0, 0.0), to: (1.0, 1.0), t: SHOW_END, new: true, start: None };
        sh.tree_landed(&u);
        assert!(sh.saved.found.is_empty());
        u.start = Some((0.0, 0.0, 1.0));
        sh.tree_landed(&u);
        assert_eq!(sh.saved.found, ["tree"]);
        sh.tick(0.4, &[800.0], true);
        assert!(!sh.take_tree_help());
        sh.tick(0.5, &[800.0], true);
        assert!(sh.take_tree_help());
        assert!(!sh.take_tree_help());
        sh.tree_landed(&u);
        sh.tick(2.0, &[800.0], true);
        assert!(!sh.take_tree_help());
    }

    #[test]
    fn next_present_guarantees_one_tree_across_windows_and_box() {
        let mut sh = Shared::new();
        sh.saved = Saved::default();
        let mut rng = Rng(42);
        let tree = advent::by_key("tree").unwrap();
        let other = advent::by_key("ornament").unwrap();
        let a = Win::new();
        let mut b = Win::new();
        sh.discover("tree"); // calendar history alone isn't ownership
        sh.check_trees([&a, &b].into_iter());
        assert_eq!(sh.open_find(Some(other), &mut rng).key, "tree");
        assert_ne!(sh.open_find(Some(tree), &mut rng).key, "tree");
        b.unwraps.push(Unwrap { item: tree, seed: 1, from: (0.0, 0.0), to: (1.0, 1.0), t: 0.0, new: true, start: None });
        sh.check_trees([&a, &b].into_iter());
        assert_eq!(sh.open_find(Some(other), &mut rng).key, other.key);
        b.unwraps.clear();
        b.things.push(Thing::new(1, Deco::Tree, 2, 300.0));
        sh.check_trees([&a, &b].into_iter());
        assert_ne!(sh.open_find(Some(tree), &mut rng).key, "tree");
        b.things.clear();
        sh.saved.packed.push(Packed::new(1, Content::Find("tree".into(), 2)));
        sh.check_trees([&a, &b].into_iter());
        for _ in 0..100 {
            assert_ne!(sh.open_find(None, &mut rng).key, "tree");
        }
        sh.saved.packed.clear();
        assert_eq!(sh.open_find(None, &mut rng).key, "tree");
    }

    fn place(sh: &mut Shared, y: &mut Win, sc: f32, width: f32, at: f32, id: u32) -> bool {
        BoxDrag::start(sh, id, sc).is_some_and(|d| d.release(sh, y, width, (at, 100.0)))
    }

    #[test]
    fn upgrades_old_copies_and_keeps_discovered_colors() {
        let legacy = serde_json::json!({
            "found": ["candycane", "ornament"],
            "things": [
                { "kind": Deco::CandyCane.to_u8(), "seed": 41 },
                { "kind": Deco::CandyCane.to_u8(), "seed": 41 },
                { "kind": Deco::CandyCane.to_u8(), "seed": 42 }
            ],
            "snowmen": [{}, {}]
        });
        let mut saved: Saved = serde_json::from_value(legacy.clone()).unwrap();
        saved.upgrade();
        let mut second_read: Saved = serde_json::from_value(legacy).unwrap();
        second_read.upgrade();
        assert_eq!(saved.next_id, 5);
        assert_eq!(saved.things[1].id, second_read.things[1].id);
        let inventory = saved.clone().into_inventory();
        assert_eq!(inventory.total, 5);
        assert_eq!(inventory.colors["candycane"], [0, 1]);
        assert!(!inventory.colors.contains_key("ornament"));

        saved.things.retain(|t| t.id == 3);
        let mut reopened: Saved = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        reopened.upgrade();
        assert_eq!(reopened.next_id, 5);
        let inventory = reopened.into_inventory();
        assert_eq!(inventory.total, 3);
        assert_eq!(inventory.colors["candycane"], [0, 1]);
    }

    #[test]
    fn finds_cannot_spawn_copies_and_identical_items_withdraw_separately() {
        let mut sh = Shared::new();
        sh.saved = Saved::default();
        let mut y = Win::new();
        sh.discover("candycane");
        assert!(!place(&mut sh, &mut y, 1.0, 900.0, 100.0, 1));
        for id in [1, 2] {
            sh.saved.packed.push(Packed::new(id, Content::Find("candycane".into(), 41)));
        }
        sh.saved.upgrade();
        let tiles = sh.saved.clone().into_inventory().packed;
        assert_eq!(tiles.len(), 2);
        assert_ne!(tiles[0].id, tiles[1].id);
        assert!(place(&mut sh, &mut y, 1.0, 900.0, 300.0, tiles[1].id));
        assert!(!place(&mut sh, &mut y, 1.0, 900.0, 310.0, tiles[1].id));
        assert_eq!(sh.saved.packed.len(), 1);
        assert!(place(&mut sh, &mut y, 1.0, 900.0, 400.0, tiles[0].id));
        assert_eq!(y.things.len(), 2);
        assert!(sh.saved.packed.is_empty());
    }

    #[test]
    fn carry_keeps_ticket_until_release_and_falls_from_the_pointer() {
        let mut sh = Shared::new();
        sh.saved = Saved::default();
        sh.saved.packed.push(Packed::new(10, Content::Find("teddy".into(), 123)));
        sh.saved.upgrade();
        let mut y = Win::new();
        {
            let mut canceled = BoxDrag::start(&sh, 10, 1.0).unwrap();
            canceled.follow(300.0, 0.033);
            canceled.follow(350.0, 0.033);
        }
        assert_eq!(sh.saved.packed.len(), 1);
        let mut drag = BoxDrag::start(&sh, 10, 1.0).unwrap();
        let half = drag.half_height;
        drag.rescale(1.5);
        assert!(drag.release(&mut sh, &mut y, 1600.0, (550.0, 200.0)));
        assert_eq!(y.things[0].y, 200.0 + half * 1.5);
        assert_eq!(y.things[0].x, 550.0);
        assert!(!y.things[0].held);
        assert!(sh.saved.packed.is_empty());
    }

    #[test]
    fn packed_snowman_survives_reload_and_dpi_change() {
        let mut sh = Shared::new();
        sh.saved = Saved::default();
        let mut y = Win::new();
        let (r, parts) = snowman::from_gift(42);
        let mut m = Man::new(1, 200.0, r.map(|v| v * 2.0), parts, &mut sh.rng);
        m.y = 500.0;
        m.born = 1.0;
        y.men.push(m);
        begin_drag(&mut y, (200.0, 500.0 - r[0] * 2.0), 2.0);
        for id in [10, 11] {
            sh.saved.packed.push(Packed::new(id, Content::Find("ornament".into(), 41)));
        }
        assert!(trash_dragged(&mut sh, &mut y, (100.0, 50.0), 2.0, 1));
        snapshot(&mut sh, &[&y], &[(900.0, 2.0)]);
        sh.saved = serde_json::from_slice(&serde_json::to_vec(&sh.saved).unwrap()).unwrap();
        sh.saved.upgrade();
        let inv = sh.saved.clone().into_inventory();
        assert_eq!(inv.total, 0);
        assert_eq!(inv.packed.len(), 3);
        assert_eq!((inv.packed[0].id, inv.packed[2].id), (10, 11));
        let src = inv.packed[1].id;
        sh.saved.things.resize(crate::config::YARD_LIMIT, SavedThing::default());
        assert!(!place(&mut sh, &mut y, 1.0, 900.0, 100.0, src));
        assert_eq!(sh.saved.packed.len(), 3);
        sh.saved.things.clear();
        assert!(place(&mut sh, &mut y, 1.0, 900.0, 320.0, src));
        assert!(!place(&mut sh, &mut y, 1.0, 900.0, 100.0, src));
        assert_eq!(y.men[0].r, r);
        assert_eq!(y.men[0].x, 320.0);
        assert!(y.men[0].air && y.men[0].placed);
        assert_eq!(serde_json::to_value(y.men[0].parts).unwrap(), serde_json::to_value(parts).unwrap());
    }

    #[test]
    fn trash_drop_requires_a_drag_and_removes_only_the_grabbed_copy() {
        let mut shared = Shared::new();
        shared.saved = Saved::default();
        let mut window = Win::new();
        for id in [1, 2, 3] {
            let mut thing = Thing::new(id, Deco::CandyCane, 41, 50.0 * id as f32);
            thing.y = 120.0;
            window.things.push(thing);
        }
        let from = (100.0, 100.0);
        begin_drag(&mut window, from, 1.5);
        assert_eq!(window.drag.unwrap().target, Target::Thing(2));
        assert!(!trash_dragged(&mut shared, &mut window, (107.0, 100.0), 1.5, usize::MAX));
        assert_eq!(window.things.len(), 3);
        assert!(trash_dragged(&mut shared, &mut window, (150.0, 100.0), 1.5, usize::MAX));
        assert!(!trash_dragged(&mut shared, &mut window, (150.0, 100.0), 1.5, usize::MAX));
        assert_eq!(window.things.iter().map(|t| t.id).collect::<Vec<_>>(), [1, 3]);
        let src = shared.saved.clone().into_inventory().packed[0].id;
        assert!(place(&mut shared, &mut window, 1.0, 800.0, 410.0, src));
        assert_eq!(window.things[2].seed, 41);
        assert_eq!(window.things[2].x, 410.0);
        assert!(window.things[2].y > 100.0 && window.things[2].y < 200.0);
    }

    #[test]
    fn a_pear_comes_off_the_tree_grows_and_goes_back() {
        let mut sh = Shared::new();
        sh.saved = Saved { next_id: 50, ..Saved::default() };
        let mut y = Win::new();
        let mut rng = Rng(3);
        let mut tree = Thing::new(1, Deco::Partridge, 5, 300.0);
        tree.y = 500.0;
        y.things.push(tree);
        let pear = feast::parts(Deco::Partridge, 5, 0, 0)[1];
        let at = y.things[0].xf(1.0, (300.0, 500.0)).apply(pear.x, pear.y);
        // grabbing the trunk takes the whole thing; a pear, just that
        begin_drag(&mut y, (300.0, 497.0), 1.0);
        assert!(y.drag.take().unwrap().part.is_none());
        begin_drag(&mut y, at, 1.0);
        let mut d = y.drag.unwrap();
        assert_eq!(d.part.unwrap().bit, 1);
        pull_off(&mut sh, &mut y, &mut d, &mut rng, 1.0);
        assert_eq!(y.things[0].taken, 0b10);
        let food = &mut y.things[1];
        assert_eq!((food.kind, Target::Thing(food.id)), (Deco::Pear, d.target));
        let small = food.unit(1.0);
        food.grow_from(1.0);
        assert!(food.unit(1.0) > small * 1.2);
        // held over the tree with Ctrl: back where it was, and part of it again
        (food.x, food.y) = (at.0 + 5.0, at.1 + 12.0);
        assert!(play::candidate(&y, d.target, 1.0, false).is_none());
        let snap = play::candidate(&y, d.target, 1.0, true).unwrap();
        assert_eq!((snap.to, snap.spot), (1, play::SLOT));
        // something else to eat goes there too, shrunk to fit, and stays itself
        let mut cookie = Thing::new(9, Deco::Cookie, 0, at.0);
        cookie.y = at.1 + 5.0;
        y.things.push(cookie);
        play::attach(&mut y, Target::Thing(9), snap, &mut rng, &[], 1.0);
        for _ in 0..60 {
            play::settle_for_test(&mut y, &mut rng);
        }
        assert_eq!((y.things.len(), y.things[0].taken), (3, 0b10));
        assert!(y.things[2].place.k < 0.95);
        y.things.pop();
        play::attach(&mut y, d.target, snap, &mut rng, &[], 1.0);
        for _ in 0..60 {
            play::settle_for_test(&mut y, &mut rng);
        }
        assert_eq!((y.things.len(), y.things[0].taken), (1, 0));
    }

    #[test]
    fn everyone_can_be_fed_and_grows() {
        let mut sh = Shared::new();
        sh.saved = Saved::default();
        let mut y = Win::new();
        let mut rng = Rng(9);
        for (i, k) in feast::EATERS.into_iter().enumerate() {
            let x = 200.0 + 300.0 * i as f32;
            let mut t = Thing::new(i as u32 + 1, k, 3, x);
            t.y = 900.0;
            y.things.push(t);
        }
        for (i, b) in [Breed::Reindeer, Breed::BlackDog, Breed::ConePup, Breed::Moose, Breed::Rudolph].into_iter().enumerate() {
            let mut p = Pet::new(100 + i as u32, b, 3, 7000.0 + 300.0 * i as f32, &mut rng);
            p.y = 900.0;
            y.pets.push(p);
        }
        let targets: Vec<Target> = y.things.iter().map(|t| Target::Thing(t.id)).chain(y.pets.iter().map(|p| Target::Pet(p.id))).collect();
        for t in targets {
            let r = layers(&y, 1.0).into_iter().find(|l| l.what == t).unwrap().rect;
            let mut pear = Thing::new(500, Deco::Pear, 0, (r[0] + r[2]) * 0.5);
            pear.y = r[1] + (r[3] - r[1]) * 0.6;
            y.things.push(pear);
            let snap = play::feed_candidate(&y, Target::Thing(500), 1.0).unwrap();
            assert_eq!(play::host_of(&decor::Mount { to: snap.to, kind: snap.kind, ..Default::default() }), Some(t));
            assert!(snap.at.0 > r[0] - 20.0 && snap.at.0 < r[2] + 20.0 && snap.at.1 > r[1] - 20.0 && snap.at.1 < r[3], "{t:?} {snap:?} {r:?}");
            feed(&mut sh, &mut y, Target::Thing(500), snap, 1.0);
            let size = match t {
                Target::Thing(id) => y.things.iter().find(|t| t.id == id).unwrap().size,
                Target::Pet(id) => y.pets.iter().find(|p| p.id == id).unwrap().size,
                _ => 0.0,
            };
            assert!(size > 1.1 && size < 1.2);
            // not with its mouth full
            let mut more = Thing::new(501, Deco::Pear, 0, (r[0] + r[2]) * 0.5);
            more.y = r[1] + (r[3] - r[1]) * 0.6;
            y.things.push(more);
            assert!(play::feed_candidate(&y, Target::Thing(501), 1.0).is_none());
            // and only food
            y.things.last_mut().unwrap().kind = Deco::Drum;
            assert!(play::feed_candidate(&y, Target::Thing(501), 1.0).is_none());
            y.things.pop();
        }
    }

    /// Fed `what` to `to`, as a drop on its mouth would.
    fn feed_to(sh: &mut Shared, y: &mut Win, what: Target, to: Target) -> f32 {
        let r = layers(y, 1.0).into_iter().find(|l| l.what == to).unwrap().rect;
        let mid = ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5);
        for t in y.things.iter_mut().filter(|t| Target::Thing(t.id) == what) {
            (t.x, t.y) = (mid.0, mid.1 + t.kind.size().1 * t.unit(1.0) * 0.5);
        }
        for p in y.pets.iter_mut().filter(|p| Target::Pet(p.id) == what) {
            (p.x, p.y) = (mid.0, mid.1 + p.breed.height() * p.size() * 0.5);
        }
        for m in y.men.iter_mut().filter(|m| Target::Man(m.id) == what) {
            (m.x, m.y) = (mid.0, mid.1 + 40.0);
        }
        let snap = play::feed_candidate(y, what, 1.0).unwrap();
        assert_eq!(play::host_of(&decor::Mount { to: snap.to, kind: snap.kind, ..Default::default() }), Some(to));
        feed(sh, y, what, snap, 1.0);
        assert!(target_position(y, what).is_none(), "still there");
        match to {
            Target::Thing(id) => y.things.iter().find(|t| t.id == id).unwrap().size,
            Target::Pet(id) => y.pets.iter().find(|p| p.id == id).unwrap().size,
            Target::Man(id) => y.men.iter().find(|m| m.id == id).unwrap().swell,
            _ => 0.0,
        }
    }

    #[test]
    fn anyone_can_be_fed_to_anyone_and_counts_for_their_size() {
        let mut rng = Rng(9);
        let mut meal = |prey: Deco, size: f32, eater: Deco| {
            let (mut sh, mut y) = (Shared::new(), Win::new());
            sh.saved = Saved::default();
            for (id, k, x) in [(1, prey, 300.0), (2, eater, 900.0)] {
                let mut t = Thing::new(id, k, 3, x);
                t.y = 900.0;
                y.things.push(t);
            }
            y.things[0].set_size(size);
            let was = (y.things[0].size, y.things[1].size);
            assert_eq!(was, (size, 1.0));
            feed_to(&mut sh, &mut y, Target::Thing(1), Target::Thing(2))
        };
        let (small, fat, huge) = (meal(Deco::Bunny, 1.0, Deco::Yeti), meal(Deco::Bunny, 2.4, Deco::Yeti), meal(Deco::Yeti, 1.0, Deco::Bunny));
        println!("bunny to yeti {small}, big bunny to yeti {fat}, yeti to bunny {huge}");
        assert!(small > 1.03 && small < 1.2 && fat > small + 0.2 && huge > 2.0 && huge <= feast::BIGGEST);
        for prey in feast::EATERS {
            for eater in feast::EATERS {
                let g = meal(prey, 1.0, eater);
                assert!(g > 1.02 && g <= feast::BIGGEST, "{prey:?} {eater:?} {g}");
            }
        }
        // animals and snowmen, both ways
        let (mut sh, mut y) = (Shared::new(), Win::new());
        sh.saved = Saved::default();
        for (id, b, x) in [(1, Breed::Moose, 300.0), (2, Breed::BlackDog, 700.0), (3, Breed::Reindeer, 1100.0)] {
            let mut p = Pet::new(id, b, 3, x, &mut rng);
            p.y = 900.0;
            y.pets.push(p);
        }
        for (id, x) in [(4, 1500.0), (5, 1900.0)] {
            let (r, parts) = snowman::from_gift(7);
            let mut m = Man::new(id, x, r, parts, &mut rng);
            (m.y, m.born, m.assemble) = (900.0, 1.0, 1.0);
            y.men.push(m);
        }
        assert!(feed_to(&mut sh, &mut y, Target::Pet(1), Target::Pet(2)) > 1.8);
        assert!(feed_to(&mut sh, &mut y, Target::Man(4), Target::Pet(3)) > 1.05);
        assert!(feed_to(&mut sh, &mut y, Target::Pet(2), Target::Man(5)) > 1.05);
        assert_eq!((y.pets.len(), y.men.len()), (1, 1));
        // nobody eats themselves, or whoever they're riding on
        assert!(play::feed_candidate(&y, Target::Pet(3), 1.0).is_none());
    }

    #[test]
    fn the_gym_takes_off_one_step_and_lets_them_go() {
        let mut sh = Shared::new();
        sh.saved = Saved { next_id: 50, ..Saved::default() };
        let mut y = Win::new();
        for (id, k) in [(1, Deco::Bunny), (2, Deco::Drum), (3, Deco::Partridge)] {
            let mut t = Thing::new(id, k, 3, 300.0 * id as f32);
            t.y = 900.0;
            y.things.push(t);
        }
        y.things[0].set_size(1.6);
        y.things[2].taken = 0b10;
        y.things[2].set_size(1.1);
        let go = |sh: &mut Shared, y: &mut Win, x: f32| {
            begin_drag(y, (x, 895.0), 1.0);
            assert!(y.drag.is_some());
            let ok = send_to_gym(sh, y, (x + 90.0, 700.0), 1.0, gym::Workout::Rope, 0, (0.5, 0.4));
            y.drag = None;
            ok
        };
        assert!(!go(&mut sh, &mut y, 600.0), "a drum doesn't work out");
        assert!(go(&mut sh, &mut y, 300.0));
        assert!(!go(&mut sh, &mut y, 900.0), "one at a time");
        assert_eq!(y.things.len(), 2);
        assert!(gym_done(&sh).is_none());
        // closed and opened again half way: still in there
        let json = serde_json::to_string(&sh.saved).unwrap();
        sh.saved = serde_json::from_str(&json).unwrap();
        sh.saved.gym.as_mut().unwrap().since -= 60_000;
        assert_eq!(gym_done(&sh).unwrap().0, gym::Workout::Rope);
        leave_gym(&mut sh, &mut y, 1600.0, 1.0, (400.0, 500.0));
        assert!(sh.saved.gym.is_none() && y.things.len() == 3);
        let bunny = y.things.iter().find(|t| t.kind == Deco::Bunny).unwrap();
        assert!((bunny.size - gym::slimmer(1.6)).abs() < 0.001 && bunny.size < 1.6 && bunny.size > 1.0, "{}", bunny.size);
        assert!(go(&mut sh, &mut y, 900.0));
        assert_eq!(sh.saved.gym.as_ref().unwrap().packed.taken, 0b10);
        // down to their usual size, and there's nothing left to take off
        sh.saved.gym.as_mut().unwrap().since -= 60_000;
        leave_gym(&mut sh, &mut y, 1600.0, 1.0, (1200.0, 500.0));
        let bird = y.things.iter_mut().find(|t| t.kind == Deco::Partridge).unwrap();
        assert_eq!(bird.size, 1.0);
        (bird.x, bird.y) = (900.0, 900.0);
        assert!(!go(&mut sh, &mut y, 900.0), "small enough already");
        assert!(sh.saved.gym.is_none() && y.things.len() == 3);
    }

    #[test]
    fn everything_on_them_waits_and_goes_back_on_after_the_gym() {
        let on = |kind: u8, to: u32, spot: u8, dx: f32, dy: f32| Some(decor::Mount { to, kind, spot, dx, dy, to2: 0 });
        // a fox and a reindeer, dressed and loaded up, and a snowman
        for who in 0..3 {
            let mut sh = Shared::new();
            sh.saved = Saved { next_id: 50, ..Saved::default() };
            sh.set_limit(true);
            let mut y = Win::new();
            let mut rng = Rng(3);
            let bystander = Thing::new(9, Deco::Drum, 3, 1200.0);
            y.things.push(bystander);
            match who {
                0 => {
                    let mut t = Thing::new(1, Deco::Fox, 3, 300.0);
                    t.y = 900.0;
                    t.set_size(1.6);
                    y.things.push(t);
                }
                1 => {
                    let mut p = Pet::new(1, Breed::Reindeer, 3, 300.0, &mut rng);
                    p.y = 900.0;
                    p.set_size(1.6);
                    sh.saved.critters.push(SavedPet { id: 1, breed: p.breed.to_u8(), seed: 3, sit: None, size: 1.6 });
                    y.pets.push(p);
                }
                _ => {
                    let mut m = Man::new(1, 300.0, [27.2, 20.0, 15.0], snowman::Parts::random(4), &mut rng);
                    (m.y, m.placed, m.born) = (900.0, true, 1.0);
                    y.men.push(m);
                }
            }
            // a hat; a present on its back; a cookie plate on that, missing a cookie with a
            // pear put there instead; a puppy on the plate; a little snowman, in a hat too
            let mut hat = Thing::new(2, Deco::SantaHat, 5, 300.0);
            hat.on = on(who, 1, play::HEAD, 0.0, -8.0);
            let mut gift = new_gift(3, 300.0, 800.0, 1, 77, 40.0);
            (gift.state, gift.on, gift.find) = (GState::Land, on(who, 1, play::FREE, 2.0, -20.0), advent::by_key("teddy"));
            let mut plate = Thing::new(4, Deco::CookiePlate, 5, 300.0);
            (plate.on, plate.taken) = (on(3, 3, play::FREE, 0.0, -30.0), 0b10);
            let mut pear = Thing::new(5, Deco::Pear, 1, 300.0);
            pear.on = on(0, 4, play::SLOT + 1, 0.0, 0.0);
            let mut pup = Pet::new(6, Breed::ConePup, 8, 300.0, &mut rng);
            (pup.on, pup.size) = (on(0, 4, play::FREE, 1.0, -5.0), 1.2);
            sh.saved.critters.push(SavedPet { id: 6, breed: pup.breed.to_u8(), seed: 8, sit: None, size: 1.2 });
            let mut man = Man::new(7, 300.0, [12.0, 9.0, 7.0], snowman::Parts::random(9), &mut rng);
            (man.on, man.born) = (on(1, 6, play::FREE, 0.0, -9.0), 1.0);
            let mut cap = Thing::new(8, Deco::ElfHat, 5, 300.0);
            cap.on = on(2, 7, play::HEAD, 0.0, -4.0);
            y.things.extend([hat, plate, pear, cap]);
            y.gifts.push(gift);
            y.pets.push(pup);
            y.men.push(man);
            for _ in 0..60 {
                play::settle_for_test(&mut y, &mut rng);
            }
            // who's on what, how far the hat is from the head it's on (over the scale and
            // their size), and everything about them that ought to last
            let look = |y: &Win, sc: f32, size: f32| {
                let host = [Target::Thing(1), Target::Pet(1), Target::Man(1)][who as usize];
                let of = |m: &Option<decor::Mount>| m.map(|m| (m.kind, m.spot));
                let host = if play::riders(y, host).next().is_some() { host } else {
                    match who {
                        0 => Target::Thing(y.things.iter().find(|t| t.kind == Deco::Fox).unwrap().id),
                        1 => Target::Pet(y.pets.iter().find(|p| p.breed == Breed::Reindeer).unwrap().id),
                        _ => Target::Man(y.men.iter().find(|m| m.id != 7).unwrap().id),
                    }
                };
                let mut on_host: Vec<u32> = play::riders(y, host).map(|t| match t { Target::Thing(i) | Target::Pet(i) | Target::Man(i) | Target::Gift(i) => i }).collect();
                on_host.sort();
                assert_eq!(on_host, [2, 3]);
                let hat = y.things.iter().find(|t| t.id == 2).unwrap();
                let head = play::part_frame(y, host, play::HEAD, sc).unwrap();
                let hat_up = (head.x - hat.x).hypot(head.y - hat.y) / sc / size;
                let mut things: Vec<_> = y.things.iter().filter(|t| t.id != 9 && t.kind != Deco::Fox).map(|t| (t.id, t.kind, t.seed, t.taken, of(&t.on))).collect();
                things.sort_by_key(|t| t.0);
                let g = &y.gifts[0];
                let pup = y.pets.iter().find(|p| p.id == 6).unwrap();
                let man = y.men.iter().find(|m| m.id == 7).unwrap();
                ((things, (g.id, g.seed, g.find.map(|f| f.key), of(&g.on)), (pup.size, of(&pup.on)), man.parts.seed, of(&man.on)), hat_up, man.r[0] / sc, g.w / sc)
            };
            let before = look(&y, 1.0, 1.6);
            let total = |sh: &Shared| sh.saved.clone().into_inventory().total;
            snapshot(&mut sh, &[&y], &[(1600.0, 1.0)]);
            let had = total(&sh);
            y.drag = Some(Drag { target: [Target::Thing(1), Target::Pet(1), Target::Man(1)][who as usize], off: (0.0, 0.0), from: (300.0, 890.0), moved: true, part: None });
            assert!(send_to_gym(&mut sh, &mut y, (500.0, 400.0), 1.0, gym::Workout::Rope, 0, (0.5, 0.4)));
            // nothing's left behind but the drum, and it's all still counted, and saved
            assert!(y.things.len() == 1 && y.pets.is_empty() && y.men.is_empty() && y.gifts.is_empty());
            snapshot(&mut sh, &[&y], &[(1600.0, 1.0)]);
            assert_eq!(total(&sh), had);
            sh.saved = serde_json::from_str(&serde_json::to_string(&sh.saved).unwrap()).unwrap();
            sh.saved.upgrade();
            // out again on a monitor at another scale
            leave_gym(&mut sh, &mut y, 1600.0, 1.5, (400.0, 500.0));
            let hat = y.things.iter().find(|t| t.id == 2).unwrap();
            assert!(hat.place.k > 0.0 && hat.on.is_some());
            let k0 = hat.place.k;
            play::settle_at(&mut y, 1.5, &mut rng);
            let k1 = y.things.iter().find(|t| t.id == 2).unwrap().place.k;
            assert!((k0 - k1).abs() < 0.02, "the hat doesn't jump: {k0} {k1}");
            let after = look(&y, 1.5, gym::slimmer(1.6));
            assert_eq!(before.0, after.0);
            assert!((before.1 - after.1).abs() < before.1 * 0.02, "hat on the head: {} {}", before.1, after.1);
            assert!((before.2 - after.2).abs() < 0.01 && (before.3 - after.3).abs() < 0.01);
            snapshot(&mut sh, &[&y], &[(1600.0, 1.5)]);
            assert_eq!((total(&sh), sh.saved.critters.len()), (had, 1 + (who == 1) as usize));
            assert!(sh.saved.critters.iter().all(|p| p.id != 6 || p.sit.is_some()));
        }
    }

    #[test]
    fn a_snowmans_hat_goes_up_as_it_grows() {
        let mut sh = Shared::new();
        sh.saved = Saved::default();
        let mut y = Win::new();
        let mut m = Man::new(1, 300.0, [17.0, 13.0, 10.0], snowman::Parts::random(4), &mut Rng(3));
        (m.placed, m.born, m.swell) = (true, 1.0, 1.5);
        y.men.push(m);
        let mut hat = Thing::new(2, Deco::SantaHat, 5, 300.0);
        hat.on = Some(decor::Mount { to: 1, kind: 2, spot: play::HEAD, dx: 0.0, dy: -5.5, to2: 0 });
        y.things.push(hat);
        // saved half way, it's where it'll end up
        snapshot(&mut sh, &[&y], &[(900.0, 1.0)]);
        assert!((sh.saved.things[0].on.unwrap().dy + 8.25).abs() < 0.01);
        let s = Snow::default();
        let mut pile = Pile::for_test(900.0, 600.0, 1.0);
        for _ in 0..90 {
            let c = Ctx { s: &s, dt: 0.033, w: 900.0, h: 600.0, sc: 1.0, cursor: None, hwnd: 0, origin: (0, 0), wind: 0.0 };
            sh.sleigh_in = 999.0;
            step(&mut sh, &mut y, &mut pile, &mut Vec::new(), &c, false);
        }
        assert!((y.men[0].r[2] - 15.0).abs() < 0.05);
        assert!((y.things[0].on.unwrap().dy + 8.25).abs() < 0.05);
    }

    #[test]
    fn only_the_creature_grows() {
        for k in [Deco::Partridge, Deco::Owl, Deco::JackInBox, Deco::Goose] {
            let mut t = Thing::new(1, k, 5, 300.0);
            t.y = 500.0;
            let (unit, rect, head) = (t.unit(1.0), t.rect(1.0), t.part_xf(1.0, 0.0, true));
            t.set_size(2.0);
            let grown = t.part_xf(1.0, 0.0, true);
            assert_eq!(t.unit(1.0), unit, "{k:?}");
            assert!((grown.unit() / head.unit() - 2.0).abs() < 0.01, "{k:?}");
            // up, not down into what it's on
            assert!(grown.y < head.y && t.rect(1.0)[1] < rect[1] && t.rect(1.0)[3] == rect[3], "{k:?}");
        }
    }

    #[test]
    fn a_gumdrop_pile_makes_room_for_other_food() {
        let mut y = Win::new();
        let mut rng = Rng(3);
        let mut pile = Thing::new(1, Deco::Gumdrops, 5, 300.0);
        (pile.y, pile.taken) = (500.0, 0b111);
        y.things.push(pile);
        for id in 2..5 {
            let mut c = Thing::new(id, Deco::Cookie, 0, 300.0 + id as f32);
            c.y = 495.0;
            y.things.push(c);
            let snap = play::candidate(&y, Target::Thing(id), 1.0, true).unwrap();
            assert_eq!(snap.spot, play::SLOT);
            play::attach(&mut y, Target::Thing(id), snap, &mut rng, &[], 1.0);
            for _ in 0..40 {
                play::settle_for_test(&mut y, &mut rng);
            }
        }
        assert_eq!(y.things[0].filled, 0b111);
        // each in a place of its own, and clear of the drops still there
        let mut at: Vec<(f32, f32)> = y.things[1..].iter().map(|t| { let m = t.on.unwrap(); (m.dx, m.dy) }).collect();
        at.extend(feast::parts(Deco::Gumdrops, 5, 0b111, 0b111).iter().map(|p| (p.x, p.y)));
        for i in 0..at.len() {
            for j in 0..i {
                assert!((at[i].0 - at[j].0).hypot(at[i].1 - at[j].1) > 4.0, "{at:?}");
            }
        }
    }

    /// Hands at the mouse for a long while, all through the real code: pulling food off,
    /// stacking, feeding, boxing, saving and loading. (HL_FUZZ=n: n runs.)
    #[test]
    fn a_yard_full_of_food_survives_anything() {
        let runs = std::env::var("HL_FUZZ").ok().and_then(|v| v.parse().ok()).unwrap_or(2u32);
        let first = std::env::var("HL_FUZZ_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0u32);
        let (mut fed, mut pulled, mut back, mut boxed, mut eaten, mut trained, mut carried) = (0, 0, 0, 0, 0, 0, 0);
        for run in first..first + runs {
            let mut rng = Rng(run * 7919 + 17);
            let mut sh = Shared::new();
            sh.saved = Saved::default();
            let (w, h) = (1600.0f32, 900.0f32);
            let sc = if run % 3 == 2 { 1.5 } else { 1.0 };
            let mut pile = Pile::for_test(w, h, sc);
            let mut y = Win::new();
            let mut pick = |n: usize| (rng.next() * n as f32) as usize % n;
            let hosts = [Deco::Partridge, Deco::Stocking, Deco::GiftSack, Deco::Cocoa, Deco::CookiePlate, Deco::Gumdrops, Deco::GingerHouse, Deco::Holly, Deco::Candle, Deco::Mistletoe, Deco::Wreath];
            for i in 0..26 {
                let k = match i % 4 { 0 | 1 => hosts[pick(hosts.len())], 2 => feast::EATERS[pick(feast::EATERS.len())], _ => Deco::from_u8(pick(78) as u8) };
                let mut t = Thing::new(sh.id(), k, pick(90) as u32, 60.0 + pick(1480) as f32);
                t.y = h;
                // (some have had a good few snacks already, and could do with the gym)
                if feast::eats(k) && i % 8 == 2 {
                    t.set_size(1.2 + pick(12) as f32 * 0.1);
                }
                y.things.push(t);
            }
            let mut r2 = Rng(run + 5);
            for b in [Breed::Reindeer, Breed::BlackDog, Breed::ConePup, Breed::Moose] {
                let mut p = Pet::new(sh.id(), b, 3, 100.0 + 1400.0 * r2.next(), &mut r2);
                p.y = h;
                y.pets.push(p);
            }
            for _ in 0..2 {
                let (r, parts) = snowman::from_gift(pick(500) as u32);
                y.men.push(Man::new(sh.id(), 100.0 + pick(1400) as f32, r.map(|r| r * sc), parts, &mut r2));
            }
            let s = Snow::default();
            let mut puffs = Vec::new();
            let mut cur = (400.0, 400.0);
            // how many went in to the gym, and how many were worn or carried in
            let mut away = 0;
            let was_lost = std::cell::RefCell::new(Vec::<u32>::new());
            let frame = |sh: &mut Shared, y: &mut Win, pile: &mut Pile, puffs: &mut Vec<Puff>, cur: (f32, f32), keys: (bool, bool), held: bool| {
                TEST_KEYS.set(Some(keys));
                TEST_HELD.set(Some(held));
                sh.sleigh_in = 999.0;
                let c = Ctx { s: &s, dt: 0.033, w, h, sc, cursor: Some(cur), hwnd: 0, origin: (0, 0), wind: 0.0 };
                step(sh, y, pile, puffs, &c, false);
                for t in &y.things {
                    assert!(t.x.is_finite() && t.y.is_finite() && t.place.k.is_finite() && t.unit(sc).is_finite() && t.unit(sc) > 0.0, "{:?}", t.kind);
                    assert!(t.size > 0.0 && t.size <= feast::BIGGEST + 0.01 && t.place.k > 0.0, "{:?} {} {}", t.kind, t.size, t.place.k);
                }
                // (what's lost its place comes down the frame after)
                let lost: Vec<u32> = y.things.iter().filter(|t| t.on.is_some_and(|p| p.spot >= play::SLOT && !y.things.iter().any(|o| o.id == p.to && o.taken & (1 << (p.spot - play::SLOT)) != 0))).map(|t| t.id).collect();
                assert!(!lost.iter().any(|id| was_lost.borrow().contains(id)), "left in the air");
                *was_lost.borrow_mut() = lost;
                let mut slots: Vec<(u32, u8)> = y.things.iter().filter(|t| !t.held).filter_map(|t| t.on.filter(|m| m.kind == 0 && m.spot >= play::SLOT)).map(|m| (m.to, m.spot)).collect();
                let n = slots.len();
                slots.sort();
                slots.dedup();
                assert_eq!(n, slots.len(), "two in one place");
                let mut ids: Vec<u32> = y.things.iter().map(|t| t.id).collect();
                ids.sort();
                ids.dedup();
                assert_eq!(ids.len(), y.things.len());
                for m in &y.men {
                    assert!(m.r.iter().all(|r| r.is_finite() && *r > 0.0 && *r < 90.0 * sc), "{:?}", m.r);
                }
                for p in &y.pets {
                    assert!(p.x.is_finite() && p.y.is_finite() && p.size <= feast::BIGGEST + 0.01);
                }
            };
            for n in 0..160 {
                // go to something: often right to a bit of food on it, or a loose bit
                let bits: Vec<(f32, f32)> = y.things.iter().flat_map(|t| feast::parts(t.kind, t.seed, t.taken, t.filled).into_iter().map(move |p| t.xf(sc, (t.x, t.y)).apply(p.x, p.y))).collect();
                let loose: Vec<(f32, f32)> = y.things.iter().filter(|t| t.portion().is_some()).map(|t| (t.x, t.y - t.kind.size().1 * t.unit(sc) * 0.5 * t.place.k)).collect();
                let folk: Vec<(f32, f32)> = layers(&y, sc).iter().filter(|l| play::edible(&y, l.what)).map(|l| ((l.rect[0] + l.rect[2]) * 0.5, (l.rect[1] + l.rect[3]) * 0.5)).collect();
                let aim = match pick(6) { 4 | 5 if !folk.is_empty() => folk[pick(folk.len())], 0 | 1 if !bits.is_empty() => bits[pick(bits.len())], 2 | 3 if !loose.is_empty() => loose[pick(loose.len())], _ => (pick(1600) as f32, 500.0 + pick(400) as f32) };
                let keys = [(false, true), (true, false), (false, false), (true, true)][pick(4)];
                frame(&mut sh, &mut y, &mut pile, &mut puffs, aim, (false, false), false);
                // (a click on a present opens it, with a sound)
                let on = pick_layer(&y, aim, sc).map(|l| l.what);
                if on.is_some_and(|t| !matches!(t, Target::Gift(_))) && y.drag.is_none() {
                    let n0 = y.things.len();
                    begin_drag(&mut y, aim, sc);
                    let everyone: Vec<Target> = layers(&y, sc).iter().map(|l| l.what).collect();
                    let to = layers(&y, sc).into_iter().find(|l| l.what == everyone[(n * 7 + run as usize) % everyone.len()]).map(|l| ((l.rect[0] + l.rect[2]) * 0.5, l.rect[1] * 0.6 + l.rect[3] * 0.4)).unwrap();
                    cur = if pick(5) == 0 { (pick(1600) as f32, pick(900) as f32) } else { to };
                    let taken0: u32 = y.things.iter().map(|t| t.taken.count_ones()).sum();
                    for k in 1..=9 {
                        let u = k as f32 / 8.0;
                        let at = if u > 1.0 { cur } else { (lerp(aim.0, cur.0, u), lerp(aim.1, cur.1, u)) };
                        frame(&mut sh, &mut y, &mut pile, &mut puffs, at, keys, true);
                    }
                    pulled += (y.things.len() > n0) as u32;
                    let will_feed = play::feeding(&y);
                    let creature = as_prey(&y, y.drag.map_or(Target::Gift(0), |d| d.target), sc).is_some();
                    let crowd = |y: &Win| y.things.len() + y.pets.len() + y.men.len();
                    let n1 = crowd(&y);
                    if gym_answer(&sh, &y) == Some(GymAnswer::Welcome) && pick(3) == 0 && send_to_gym(&mut sh, &mut y, cur, sc, gym::Workout::ALL[pick(5)], 0, (0.5, 0.5)) {
                        away = n1 - crowd(&y);
                        let visit = sh.saved.gym.as_ref().unwrap();
                        let kit = visit.kit.things.len() + visit.kit.pets.len() + visit.kit.men.len();
                        assert_eq!(away, 1 + kit + visit.packed.food.len());
                        carried += kit;
                        trained += 1;
                    } else if pick(9) == 0 && trash_dragged(&mut sh, &mut y, cur, sc, 0) {
                        boxed += 1;
                    } else {
                        frame(&mut sh, &mut y, &mut pile, &mut puffs, cur, keys, false);
                        fed += will_feed as u32;
                        if will_feed && creature {
                            assert!(crowd(&y) < n1);
                            eaten += 1;
                        }
                    }
                    assert!(y.drag.is_none() && y.things.iter().all(|t| !t.held));
                    for _ in 0..pick(50) {
                        frame(&mut sh, &mut y, &mut pile, &mut puffs, (5.0, 5.0), (false, false), false);
                    }
                    back += (y.things.iter().map(|t| t.taken.count_ones()).sum::<u32>() < taken0) as u32;
                }
                if pick(12) == 0 && !sh.saved.packed.is_empty() {
                    let id = sh.saved.packed[pick(sh.saved.packed.len())].id;
                    place(&mut sh, &mut y, sc, 200.0 + pick(1200) as f32, 400.0, id);
                }
                if pick(4) == 0 && sh.saved.gym.is_some() {
                    let n = y.things.len() + y.pets.len() + y.men.len();
                    leave_gym(&mut sh, &mut y, w, sc, (200.0 + pick(1200) as f32, 400.0));
                    assert!(y.things.len() + y.pets.len() + y.men.len() == n + away && sh.saved.gym.is_none());
                }
                if pick(10) == 0 {
                    // quit and come back
                    snapshot(&mut sh, &[&y], &[(w, sc)]);
                    let json = serde_json::to_string(&sh.saved).unwrap();
                    sh.saved = serde_json::from_str(&json).unwrap();
                    let before: Vec<_> = y.things.iter().map(|t| (t.id, t.kind, t.taken, t.size, t.on.map(|m| (m.to, m.spot)))).collect();
                    let mut again = Win::new();
                    restore(&mut sh, &mut [&mut again], &[(w, sc)], 0);
                    let after: Vec<_> = again.things.iter().map(|t| (t.id, t.kind, t.taken, t.size, t.on.map(|m| (m.to, m.spot)))).collect();
                    assert_eq!(before, after);
                    y = again;
                }
            }
        }
        TEST_KEYS.set(None);
        TEST_HELD.set(None);
        println!("fed {fed}, pulled off {pulled}, put back {back}, boxed {boxed}, eaten {eaten}, trained {trained}, carried in {carried}");
        assert!(first > 0 || (fed > 5 && pulled > 20 && back > 0 && boxed > 2 && eaten + trained > 0));
    }

    #[test]
    fn half_eaten_and_swapped_things_keep_that_in_the_box_and_when_hung() {
        let mut sh = Shared::new();
        sh.saved = Saved { next_id: 50, ..Saved::default() };
        let mut y = Win::new();
        let mut rng = Rng(3);
        // a pear tree with its grown bird, one pear gone and a cookie where another was
        let mut tree = Thing::new(1, Deco::Partridge, 5, 300.0);
        (tree.y, tree.taken) = (500.0, 0b11);
        tree.set_size(1.4);
        let mut cookie = Thing::new(2, Deco::Cookie, 1, 300.0);
        cookie.y = 500.0;
        cookie.on = Some(decor::Mount { to: 1, spot: play::SLOT + 1, ..Default::default() });
        y.things.extend([tree, cookie]);
        let check = |y: &Win| {
            let t = y.things.iter().find(|t| t.kind == Deco::Partridge).unwrap();
            assert_eq!((t.taken, t.size), (0b11, 1.4));
            let c = y.things.iter().find(|t| t.kind == Deco::Cookie).unwrap();
            assert_eq!(c.on.map(|m| (m.to, m.spot)), Some((t.id, play::SLOT + 1)));
            t.id
        };
        play::settle_for_test(&mut y, &mut rng);
        check(&y);
        begin_drag(&mut y, (300.0, 495.0), 1.0);
        assert!(trash_dragged(&mut sh, &mut y, (600.0, 100.0), 1.0, 0));
        assert!(y.things.is_empty());
        let json = serde_json::to_string(&sh.saved).unwrap();
        sh.saved = serde_json::from_str(&json).unwrap();
        let id = sh.saved.packed[0].id;
        assert!(place(&mut sh, &mut y, 1.0, 900.0, 200.0, id));
        play::settle_for_test(&mut y, &mut rng);
        let tree = check(&y);
        // hung from the lights, through a restart
        y.things.iter_mut().find(|t| t.id == tree).unwrap().on = Some(decor::Mount { kind: 4, spot: play::HANG, dx: 0.4, ..Default::default() });
        for _ in 0..30 {
            play::settle_for_test(&mut y, &mut rng);
        }
        check(&y);
        snapshot(&mut sh, &[&y], &[(900.0, 1.0)]);
        let mut again = Win::new();
        restore(&mut sh, &mut [&mut again], &[(900.0, 1.0)], 0);
        assert_eq!(check(&again), tree);
        assert_eq!(again.things.iter().find(|t| t.id == tree).unwrap().on.map(|m| m.spot), Some(play::HANG));
    }

    #[test]
    fn food_and_growth_survive_a_save() {
        let mut sh = Shared::new();
        sh.saved = Saved::default();
        let mut y = Win::new();
        let mut plate = Thing::new(1, Deco::CookiePlate, 5, 300.0);
        plate.taken = 0b10;
        let mut fox = Thing::new(2, Deco::Fox, 5, 400.0);
        fox.set_size(1.5);
        y.things.extend([plate, fox, Thing::new(3, Deco::Cookie, 1, 500.0)]);
        snapshot(&mut sh, &[&y], &[(900.0, 1.0)]);
        let json = serde_json::to_string(&sh.saved).unwrap();
        // versions from before there was loose food see a pear
        assert_eq!(sh.saved.things[2].kind, Deco::Pear.to_u8());
        sh.saved = serde_json::from_str(&json).unwrap();
        assert_eq!(sh.saved.clone().into_inventory().total, 2);
        let mut back = Win::new();
        restore(&mut sh, &mut [&mut back], &[(900.0, 1.0)], 0);
        assert_eq!((back.things[0].taken, back.things[1].size, back.things[2].kind), (0b10, 1.5, Deco::Cookie));
        // into the box and out again
        back.things[2].y = 200.0;
        begin_drag(&mut back, (500.0, 195.0), 1.0);
        assert!(trash_dragged(&mut sh, &mut back, (600.0, 100.0), 1.0, 0));
        let tile = &sh.saved.clone().into_inventory().packed[0];
        assert_eq!(tile.name, "Cookie");
        assert!(place(&mut sh, &mut back, 1.0, 900.0, 200.0, tile.id));
        assert_eq!(back.things.last().unwrap().kind, Deco::Cookie);
    }

    #[test]
    fn trashing_a_present_does_not_open_it() {
        let mut shared = Shared::new();
        shared.saved = Saved::default();
        let mut window = Win::new();
        let mut gift = new_gift(1, 100.0, 120.0, 0, 10, 40.0);
        gift.state = GState::Land;
        window.gifts.push(gift);
        begin_drag(&mut window, (100.0, 110.0), 1.0);
        assert!(trash_dragged(&mut shared, &mut window, (150.0, 80.0), 1.0, usize::MAX));
        assert!(window.gifts.is_empty() && window.reveal.is_none());
        let src = shared.saved.clone().into_inventory().packed[0].id;
        assert!(place(&mut shared, &mut window, 1.5, 800.0, 100.0, src));
        assert_eq!(window.gifts[0].seed, 10);
        assert_eq!(window.gifts[0].w, 60.0);
        assert!(window.reveal.is_none());
    }

    #[test]
    fn trashing_one_pet_keeps_the_other_pet_with_the_same_seed() {
        let mut shared = Shared::new();
        shared.saved = Saved::default();
        let mut window = Win::new();
        let breed = Breed::Reindeer;
        shared.saved.critters.clear();
        for (id, x) in [(1, 75.0), (2, 275.0)] {
            let mut pet = Pet::new(id, breed, 13, x, &mut shared.rng);
            pet.y = 150.0;
            window.pets.push(pet);
            shared.saved.critters.push(SavedPet { id, breed: breed.to_u8(), seed: 13, ..Default::default() });
        }
        begin_drag(&mut window, (75.0, 135.0), 1.0);
        assert!(trash_dragged(&mut shared, &mut window, (300.0, 150.0), 1.0, usize::MAX));
        assert_eq!(window.pets.iter().map(|p| p.id).collect::<Vec<_>>(), [2]);
        assert_eq!(shared.saved.critters.iter().map(|p| p.id).collect::<Vec<_>>(), [2]);
        let src = shared.saved.clone().into_inventory().packed[0].id;
        assert!(place(&mut shared, &mut window, 1.0, 800.0, 100.0, src));
        assert_eq!(window.pets[1].seed, 13);
        assert_eq!(window.pets[1].breed, breed);
    }
}

/// A shown-off find reaches its spot and comes to life there.
fn arrive(sh: &mut Shared, y: &mut Win, pile: &Pile, rng: &mut Rng, sc: f32, u: &Unwrap) {
    let (x, gy) = u.to;
    let id = sh.id();
    match u.item.find {
        Find::Thing(d) => {
            sh.discover_color(u.item, u.seed);
            let mut t = Thing::new(id, d, u.seed, x);
            t.place(pile, sc);
            t.wob.kick(1.5);
            y.things.push(t);
            sh.tree_landed(u);
            // counted straight away, so the next present knows (the save fills in where)
            sh.saved.things.push(SavedThing { id, mon: 0, x: 0.0, kind: d.to_u8(), seed: u.seed, ..Default::default() });
        }
        Find::Pet(b) => {
            let mut p = Pet::new(id, b, u.seed, x, rng);
            p.y = gy - 2.0 * sc;
            p.feet.launch(&mut p.vx, 0.0, -160.0 * sc);
            p.happy = 1.0;
            y.pets.push(p);
            sh.saved.critters.push(SavedPet { id, breed: b.to_u8(), seed: u.seed, ..Default::default() });
        }
        Find::Snowman => {
            let (r, parts) = snowman::from_gift(u.seed);
            let mut m = Man::new(id, x, [r[0] * sc, r[1] * sc, r[2] * sc], parts, rng);
            m.y = gy;
            m.born = 1.0;
            m.pop.v = -4.0;
            y.men.push(m);
            sh.saved.snowmen.push(SavedMan { id, mon: 0, x: 0.0, r, parts, sit: None });
        }
    }
    let (_, tall) = find_size(u.item.find);
    sparkle(&mut y.bits, rng, x, gy - tall * sc * 0.5, if u.new { 18 } else { 10 }, tall * sc * 0.5, &sh.palette, sc);
    sh.save_due = true;
}

/// Someone's just swallowed: a burst of sparkles as they grow, and a heart.
fn swallowed(sh: &mut Shared, y: &mut Win, t: Target, rng: &mut Rng, sc: f32) {
    let Some(r) = layers(y, sc).into_iter().find(|l| l.what == t).map(|l| l.rect) else { return };
    let half = (r[3] - r[1]) * 0.5;
    sparkle(&mut y.bits, rng, (r[0] + r[2]) * 0.5, r[1] + half, 14, half, &sh.palette, sc);
    y.play.mark(t, play::Mark::Heart);
    sh.saved.fed = true;
    sh.save_due = true;
}

fn step_things(sh: &mut Shared, y: &mut Win, pile: &mut Pile, puffs: &mut Vec<Puff>, rng: &mut Rng, c: &Ctx, lively: &mut bool) {
    let _t = crate::timing::span("yard.step.things");
    let sc = c.sc;
    let mut lands = Vec::new();
    {
        let sleigh = y.sleigh.as_ref().map(|s| (s.x, s.y(sc)));
        let env = decor::Env { pile, sc, w: c.w, dt: c.dt, cursor: y.cur, sleigh };
        for t in y.things.iter_mut() {
            *lively |= t.grow_tree(sh.tree_height, c.w, c.h, sc, c.dt);
            let (land, busy) = t.step(&env, rng);
            if busy {
                *lively = true;
            }
            if let Some(v) = land {
                lands.push((t.x, t.kind.size().0 * t.unit(sc), v));
            }
        }
    }
    let fed: Vec<u32> = y.things.iter_mut().filter_map(|t| std::mem::take(&mut t.gulped).then_some(t.id)).collect();
    for id in fed {
        swallowed(sh, y, Target::Thing(id), rng, sc);
    }
    for (x, half, v) in lands {
        thump(pile, puffs, &mut y.bits, rng, c, x, half * 0.6, 0.0, (v / (1000.0 * sc)).clamp(0.2, 0.8));
        sh.save_due = true;
    }
}

fn step_pets(sh: &mut Shared, y: &mut Win, pile: &Pile, rng: &mut Rng, c: &Ctx, lively: &mut bool) {
    let (dt, sc) = (c.dt, c.sc);
    let sleigh = y.sleigh.as_ref().map(|s| (s.x, s.y(sc)));
    let cur = y.cur;
    let cv = y.cv;
    let cspeed = (cv.0 * cv.0 + cv.1 * cv.1).sqrt();
    let mut fed: Vec<u32> = Vec::new();
    for p in y.pets.iter_mut() {
        // eating, and growing
        p.hope.step(if p.offered { 1.0 } else { 0.0 }, 16.0, 0.8, dt);
        let mut chewing = false;
        if let Some(m) = &mut p.meal {
            *lively = true;
            if m.step(dt) {
                fed.push(p.id);
            }
            chewing = m.t < feast::GULP;
            if m.t >= feast::LEN {
                p.meal = None;
                p.happy = 1.0;
            }
            // it stays put till it's done
            p.state = PState::Idle;
            p.timer = p.timer.max(0.8);
        }
        if !chewing {
            p.grow.step(p.size, 11.0, 0.38, dt);
        }
        *lively |= p.hope.x > 0.01 || p.grow.v.abs() > 0.004;
        let unit = sc * p.size();

        // what to do next
        p.timer -= dt;
        let wspeed = p.breed.walk_speed() * unit;
        let rspeed = p.breed.run_speed() * unit;
        // the black dog chases a cursor down by the drift
        if p.breed == Breed::BlackDog && !p.feet.busy() && p.meal.is_none() {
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
        // stop for the sleigh, and turn to keep facing it as it goes over
        let watching = sleigh.is_some() && p.state != PState::Chase;
        if let Some((sx, _)) = sleigh {
            if watching && !p.feet.busy() && p.vx.abs() < 4.0 * sc && (sx - p.x).abs() > 30.0 * sc {
                p.dir = if sx > p.x { 1.0 } else { -1.0 };
            }
        }

        // movement: ease up to speed, brake to arrive, stop to turn around
        let moving = matches!(p.state, PState::Walk | PState::Chase) && !watching;
        let mut want = 0.0;
        if moving {
            let to = p.target - p.x;
            let want_dir = if to >= 0.0 { 1.0 } else { -1.0 };
            if to.abs() > 4.0 * sc {
                if want_dir != p.dir {
                    // never turn round mid-jump or while crouching for one
                    if p.vx.abs() < 4.0 * sc && !p.feet.busy() {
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
        let was_air = p.feet.in_air();
        let legs = p.legs(sc);
        if p.on.is_none() && p.rot != 0.0 {
            // let go of from something it was tipped on: righting itself
            p.rot *= (-dt * 10.0).exp();
            if p.rot.abs() < 0.002 {
                p.rot = 0.0;
            }
            *lively = true;
        }
        let ev = if p.held || p.on.is_some() {
            if p.on.is_some() {
                p.vx = 0.0;
            }
            *lively |= p.held;
            Event::None
        } else {
            p.feet.step(pile, &legs, &mut p.x, &mut p.y, &mut p.vx, want, p.dir, acc, dt, sc, c.w)
        };
        match ev {
            Event::Land(v) => {
                // the landing squashes it a little, harder the further it fell
                p.hop.v = (v * 0.12).min(90.0 * unit);
                if p.state == PState::Idle || was_air && !moving {
                    p.state = PState::Idle;
                    p.timer = p.timer.max(0.6);
                }
            }
            Event::Blocked => {
                // too tall to jump: go somewhere else
                p.state = PState::Idle;
                p.timer = 0.8 + rng.next();
            }
            Event::Crouch | Event::None => {}
        }
        if p.feet.busy() {
            *lively = true;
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
    for id in fed {
        swallowed(sh, y, Target::Pet(id), rng, sc);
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
    let waiting = y.gifts.len() + y.reveal.is_some() as usize;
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
            // what's inside decides how special the wrapping is
            let item = sh.pick_find(rng);
            let day = advent::day_of(advent::season_year(), item.key);
            let seed = (rng.next() * 4e9) as u32;
            let w = (40.0 + 12.0 * rng.next()) * sc;
            let id = sh.id();
            let mut g = new_gift(id, sack.0, sack.1, advent::tier(day), seed, w);
            g.find = Some(item);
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
    for b in y.bits.iter_mut() {
        b.life -= dt;
        match &mut b.k {
            BitK::Clump(r) => {
                b.vy += 1300.0 * sc * dt;
                b.x += b.vx * dt;
                b.y += b.vy * dt;
                if b.vy > 0.0 && b.y >= pile.support_y(b.x, b.x) {
                    if !c.s.yard_only {
                        pile.heap(b.x, PI * *r * *r, *r * 2.0, cap);
                    }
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
                    if b.vy > 0.0 && b.y >= pile.support_y(b.x, b.x) {
                        *rest = true;
                        b.y = pile.support_y(b.x, b.x);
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
    // finds out of presents being shown off, then put down
    let mut i = 0;
    while i < y.unwraps.len() {
        y.unwraps[i].t += dt;
        *lively = true;
        if y.unwraps[i].t < SHOW_END {
            i += 1;
            continue;
        }
        let u = y.unwraps.remove(i);
        arrive(sh, y, pile, rng, c.sc, &u);
    }
}

/// One thing standing in the yard, for layering and for picking under the mouse.
struct Layer {
    what: Target,
    /// where it can be grabbed
    rect: [f32; 4],
    /// whether it can be hovered and clicked just now
    live: bool,
}

/// Everything standing in the yard, back to front: the biggest at the back so the
/// smaller ones in front of them stay in sight, then the presents (never hidden),
/// and whatever's being carried on top. Ties keep the order things arrived in, so
/// nothing flickers.
fn layers(y: &Win, sc: f32) -> Vec<Layer> {
    let mut out = Vec::with_capacity(y.gifts.len() + y.things.len() + y.men.len() + y.pets.len());
    // while the stage plays (dev), only its cast is out
    let shown = |t: Target| !y.play.stage_on() || y.play.staged(t);
    let held = |t: Target| match t {
        Target::Thing(id) => y.things.iter().any(|t| t.id == id && t.held),
        Target::Pet(id) => y.pets.iter().any(|p| p.id == id && p.held),
        Target::Man(id) => y.men.iter().any(|m| m.id == id && m.held),
        Target::Gift(id) => y.gifts.iter().any(|g| g.id == id && g.held),
    };
    // a carried thing goes in front of everything; the rest as they always are
    let key = |t: Target, ground: u8| if held(t) { 20 } else { ground };
    for g in y.gifts.iter().filter(|g| shown(Target::Gift(g.id))) {
        let b = g.bottom();
        let rect = [g.x - g.w * 0.62, b - g.h() * 1.55, g.x + g.w * 0.62, if g.y0.is_nan() || g.on.is_some() { b } else { b.min(g.y0) }];
        out.push((Layer { what: Target::Gift(g.id), rect, live: g.state == GState::Land && y.reveal.is_none() }, key(Target::Gift(g.id), 2)));
    }
    for t in y.things.iter().filter(|t| shown(Target::Thing(t.id))) {
        out.push((Layer { what: Target::Thing(t.id), rect: t.rect(sc), live: true }, key(Target::Thing(t.id), 0)));
    }
    for m in y.men.iter().filter(|m| shown(Target::Man(m.id))) {
        out.push((Layer { what: Target::Man(m.id), rect: m.rect(), live: m.alive() && m.born >= 1.0 }, key(Target::Man(m.id), 0)));
    }
    for p in y.pets.iter().filter(|p| shown(Target::Pet(p.id))) {
        let u = sc * p.size();
        let hl = p.breed.half_len() * u + 6.0 * u;
        out.push((Layer { what: Target::Pet(p.id), rect: [p.x - hl, p.y - p.breed.height() * u, p.x + hl, p.y], live: !p.feet.busy() }, key(Target::Pet(p.id), 0)));
    }
    let area = |r: &[f32; 4]| (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0);
    // something sitting on something takes its place in the order: straight after what
    // it's on, the whole pile wherever its bottom goes
    let own: std::collections::HashMap<Target, (u8, f32)> = out.iter().map(|(l, k)| (l.what, (*k, area(&l.rect)))).collect();
    let mut keyed: Vec<((u8, f32, u32, u8, f32), Layer)> = out
        .into_iter()
        .map(|(mut l, k)| {
            let (depth, base) = play::pile_of(y, l.what);
            if depth > 0 {
                l.rect = play::visible_bounds(y, l.what, l.rect);
            }
            let (bk, ba) = own.get(&base).copied().unwrap_or((k, area(&l.rect)));
            let tie = match base {
                Target::Thing(i) | Target::Pet(i) | Target::Man(i) | Target::Gift(i) => i,
            };
            ((bk, ba, tie, depth, area(&l.rect)), l)
        })
        .collect();
    keyed.sort_by(|a, b| {
        let (x, z) = (a.0, b.0);
        x.0.cmp(&z.0).then(z.1.total_cmp(&x.1)).then(x.2.cmp(&z.2)).then(x.3.cmp(&z.3)).then(z.4.total_cmp(&x.4))
    });
    keyed.into_iter().map(|l| l.1).collect()
}

const POOF_TIME: f32 = 0.48;

struct Poof {
    center: (f32, f32),
    radius: f32,
    age: f32,
    seed: u32,
}

fn set_hover_rect(y: &mut Win, c: &Ctx, rect: Option<[f32; 4]>) {
    if let Some(r) = rect {
        let (ox, oy) = c.origin;
        HOVER_RECT[0].store(ox + r[0] as i32, Ordering::Relaxed);
        HOVER_RECT[1].store(oy + r[1] as i32, Ordering::Relaxed);
        HOVER_RECT[2].store(ox + r[2] as i32 + 1, Ordering::Relaxed);
        HOVER_RECT[3].store(oy + r[3] as i32 + 1, Ordering::Relaxed);
        HOVER_HWND.store(c.hwnd, Ordering::Relaxed);
    } else if HOVER_HWND.load(Ordering::Relaxed) == c.hwnd {
        HOVER_HWND.store(0, Ordering::Relaxed);
    }
    if rect.is_some() == y.click_through {
        y.click_through = rect.is_none();
        set_click_through(c.hwnd, y.click_through);
    }
}

fn pick_layer(y: &Win, point: (f32, f32), sc: f32) -> Option<Layer> {
    let (x, y_pos) = point;
    layers(y, sc).into_iter().rev().find(|layer| {
        let [l, t, r, b] = layer.rect;
        layer.live && x >= l && x < r && y_pos >= t && y_pos < b
            && play::inside_tree(y, layer.what, point, sc, 3.0)
    })
}

pub fn begin_drag(y: &mut Win, point: (f32, f32), sc: f32) {
    let Some(layer) = pick_layer(y, point, sc).filter(|_| y.drag.is_none()) else { return };
    let part = food_part(y, layer.what, point, sc).map(|p| p.0);
    y.drag = target_position(y, layer.what).map(|(x, y)| Drag {
        target: layer.what, off: (x - point.0, y - point.1), from: point, moved: false, part,
    });
}

/// The bit of food at `point` that could be pulled off `what`, where its middle is on
/// screen, and how many px one of its sketch units is there.
fn food_part(y: &Win, what: Target, point: (f32, f32), sc: f32) -> Option<(feast::Part, (f32, f32), f32)> {
    // (nothing's too small to point at)
    let least = 4.0 * sc;
    match what {
        Target::Thing(id) => {
            let t = y.things.iter().find(|t| t.id == id)?;
            let xf = play::attachment_transform(y, what).unwrap_or(Xf::ID).then(&t.xf(sc, (t.x, t.y)));
            let (lx, ly) = feast::inverse(&xf).apply(point.0, point.1);
            let unit = xf.unit();
            let part = feast::part_at(t.kind, t.seed, t.taken, t.filled, lx, ly, least / unit)?;
            Some((part, xf.apply(part.x, part.y), unit))
        }
        Target::Man(id) => {
            let m = y.men.iter().find(|m| m.id == id && m.parts.nose < 2 && m.meal.is_none())?;
            let (head, rh) = (m.head(), m.r[2]);
            let dir = if hash(m.parts.seed, 70) < 0.5 { -1.0 } else { 1.0 };
            let at = (head.0 + dir * rh * 0.4, head.1 + rh * 0.08);
            let near = ((point.0 - at.0) / (rh * 0.45)).hypot((point.1 - at.1) / (rh * 0.16).max(least)) <= 1.0;
            let unit = sc * decor::UNIT;
            let from = rh * 0.75 / (18.0 * unit);
            near.then_some((feast::Part { bit: 0, x: 0.0, y: 0.0, r: rh * 0.3 / unit, food: Deco::Carrot, seed: 0, from, to: 1.0 }, at, unit))
        }
        _ => None,
    }
}

/// The drag has moved: pull the bit of food it began on off, and carry that instead.
fn pull_off(sh: &mut Shared, y: &mut Win, d: &mut Drag, rng: &mut Rng, sc: f32) {
    if d.part.take().is_none() {
        return;
    }
    let Some((part, at, unit)) = food_part(y, d.target, d.from, sc) else { return };
    match d.target {
        Target::Thing(id) => {
            let Some(t) = y.things.iter_mut().find(|t| t.id == id) else { return };
            t.taken |= 1 << part.bit;
            t.wob.kick(0.8);
        }
        Target::Man(id) => {
            let Some(m) = y.men.iter_mut().find(|m| m.id == id) else { return };
            m.parts.nose = 2;
            m.cross_for = 1.6;
            m.pop.kick(-120.0 * sc);
        }
        _ => return,
    }
    let id = sh.id();
    let mut food = Thing::new(id, part.food, part.seed, at.0);
    let h = part.food.size().1 * 0.5;
    // as big as it was there, then growing to its own size
    food.size = part.to;
    food.grow_from(part.from * unit / (sc * decor::UNIT * part.to));
    food.y = at.1 + h * food.unit(sc);
    food.held = true;
    y.things.push(food);
    d.target = Target::Thing(id);
    d.off = (at.0 - d.from.0, at.1 + h * sc * decor::UNIT * part.to - d.from.1);
    y.hover = Some(d.target);
    sparkle(&mut y.bits, rng, at.0, at.1, 5, 4.0 * sc, &sh.palette, sc);
    sh.save_due = true;
}

/// How much of someone there is, and what they'd be as a meal.
fn as_prey(y: &Win, what: Target, sc: f32) -> Option<(f32, feast::Flesh)> {
    match what {
        Target::Thing(id) => y.things.iter().find(|t| t.id == id && feast::eats(t.kind)).map(|t| (feast::bulk(t.kind, t.size), feast::Flesh::Thing)),
        Target::Pet(id) => y.pets.iter().find(|p| p.id == id).map(|p| (feast::bulk_pet(p.breed, Pet::size_of(p.breed) * p.size), feast::Flesh::Pet(p.breed))),
        Target::Man(id) => y.men.iter().find(|m| m.id == id).map(|m| {
            let r = m.r.map(|r| r * m.swell / sc);
            (feast::bulk_man(r), feast::Flesh::Man(r, m.parts))
        }),
        Target::Gift(_) => None,
    }
}

/// Food, or someone, let go of at someone's mouth: they eat it, and there's no getting
/// it back.
fn feed(sh: &mut Shared, y: &mut Win, what: Target, snap: play::Snap, sc: f32) {
    let Some(eater) = play::host_of(&decor::Mount { to: snap.to, kind: snap.kind, ..Default::default() }) else { return };
    // how filling someone is goes by how big they are, next to the eater at its usual size
    let usual = match eater {
        Target::Thing(id) => y.things.iter().find(|t| t.id == id).map(|t| feast::bulk(t.kind, 1.0)),
        Target::Pet(id) => y.pets.iter().find(|p| p.id == id).map(|p| feast::bulk_pet(p.breed, Pet::size_of(p.breed))),
        Target::Man(id) => y.men.iter().find(|m| m.id == id).map(|m| feast::bulk_man(m.r.map(|r| r * 17.0 / m.r[0].max(0.1)))),
        Target::Gift(_) => None,
    };
    let Some(usual) = usual else { return };
    let now = as_prey(y, eater, sc).map_or(usual, |e| e.0);
    let someone = as_prey(y, what, sc);
    let prey = someone.map(|(b, who)| feast::Prey { who, bulk: (b / now.max(1.0)).sqrt() });
    let (meal, plain) = match what {
        Target::Thing(id) => {
            let Some(f) = y.things.iter().find(|t| t.id == id) else { return };
            (feast::Meal { t: 0.0, food: f.kind, seed: f.seed, taken: f.taken, prey }, f.portion())
        }
        Target::Pet(id) => {
            let Some(p) = y.pets.iter().find(|p| p.id == id) else { return };
            (feast::Meal { t: 0.0, food: Deco::Bunny, seed: p.seed, taken: 0, prey }, None)
        }
        Target::Man(_) => (feast::Meal { t: 0.0, food: Deco::Bunny, seed: 0, taken: 0, prey }, None),
        Target::Gift(_) => return,
    };
    let Some(portion) = someone.map(|(b, _)| feast::portion_of(b, usual)).or(plain) else { return };
    let Some((fx, _)) = target_position(y, what) else { return };
    remove_target(sh, y, what);
    match eater {
        Target::Thing(id) => {
            if let Some(t) = y.things.iter_mut().find(|t| t.id == id) {
                t.eat(meal, portion, fx - t.x);
            }
        }
        Target::Pet(id) => {
            if let Some(p) = y.pets.iter_mut().find(|p| p.id == id) {
                p.size = feast::fed_size(p.size, portion);
                p.meal = Some(meal);
                p.offered = false;
                p.vx = 0.0;
                p.state = PState::Idle;
                if p.on.is_none() {
                    p.dir = if fx < p.x { -1.0 } else { 1.0 };
                }
            }
        }
        Target::Man(id) => {
            if let Some(m) = y.men.iter_mut().find(|m| m.id == id) {
                // the size a present's snowman comes at counts as its usual one
                let size = m.r[0] * m.swell / (17.0 * m.sc.max(0.1));
                m.swell *= feast::fed_size(size, portion) / size;
                m.meal = Some(meal);
                m.offered = false;
            }
        }
        Target::Gift(_) => {}
    }
    sh.save_due = true;
}

fn target_position(y: &Win, what: Target) -> Option<(f32, f32)> {
    match what {
        Target::Gift(id) => y.gifts.iter().find(|g| g.id == id).map(|g| (g.x, g.bottom())),
        Target::Pet(id) => y.pets.iter().find(|p| p.id == id).map(|p| (p.x, p.y)),
        Target::Man(id) => y.men.iter().find(|m| m.id == id).map(|m| (m.x, m.y)),
        Target::Thing(id) => y.things.iter().find(|t| t.id == id).map(|t| (t.x, t.y)),
    }
}

fn hover_and_click(sh: &mut Shared, y: &mut Win, rng: &mut Rng, c: &Ctx) {
    let sc = c.sc;
    let mut hov = y.cur.and_then(|point| pick_layer(y, point, sc)).map(|layer| (layer.what, layer.rect));
    y.hover = hov.map(|h| h.0);
    let stack = y.drag.is_some() && ctrl_down();
    if sh.tree_height.is_some() && sh.tree_claimed {
        let base = y.hover.map(|what| play::pile_of(y, what).1);
        let snap = play::outlined(y).map(|what| play::pile_of(y, what).1);
        for i in 0..y.things.len() {
            let tree = &y.things[i];
            if tree.kind != Deco::Tree { continue }
            let target = Target::Thing(tree.id);
            // A carried model can cover the tree in the normal hover test.
            let over = base == Some(target) || snap == Some(target) || y.cur.is_some_and(|point| {
                let [l, t, r, b] = tree.rect(sc);
                point.0 >= l && point.0 <= r && point.1 >= t && point.1 <= b
                    && play::inside_tree(y, target, point, sc, 3.0)
            });
            let ctrl = stack || (over && y.drag.is_none() && ctrl_down());
            y.things[i].update_tree_hover(over, ctrl, c.dt);
        }
    }
    if let (Some(d), Some((cx, cy))) = (y.drag, y.cur) {
        // carrying something: keep the mouse whatever's under it
        hov = Some((d.target, [cx - 40.0 * sc, cy - 40.0 * sc, cx + 40.0 * sc, cy + 40.0 * sc]));
    }
    set_hover_rect(y, c, hov.map(|(_, rect)| rect));
    // a bit of food under the cursor that would come off lights up
    y.part_hover = match (y.drag, y.cur, y.hover) {
        (None, Some(point), Some(what)) if y.reveal.is_none() => food_part(y, what, point, sc).map(|(p, at, unit)| (at, (p.r * unit).max(3.5 * sc))),
        _ => None,
    };
    for t in y.things.iter_mut() {
        t.offered = false;
    }
    for p in y.pets.iter_mut() {
        p.offered = false;
    }
    for m in y.men.iter_mut() {
        m.offered = false;
    }

    let Some(mut d) = y.drag else {
        y.alt_seen = false;
        y.play.snap = None;
        return;
    };
    let held = HELD.load(Ordering::Relaxed);
    #[cfg(test)]
    let held = TEST_HELD.get().unwrap_or(held);
    if let Some(cp) = c.cursor {
        d.moved = d.moved_to(cp, sc);
    }
    if held && d.moved {
        pull_off(sh, y, &mut d, rng, sc);
    }
    // food (or anyone), with Alt held: it's for feeding
    let feeding = play::edible(y, d.target) && alt_down();
    if feeding && !y.alt_seen {
        y.alt_seen = true;
        hush_alt();
    }
    // stacking is on while Ctrl is held (hanging from the lights always is)
    let k = 1.0 - (-c.dt * 30.0).exp();
    let cv = y.cv;
    if !held && d.moved {
        if let Some(snap) = y.play.snap.filter(|s| s.spot == play::FEED) {
            y.play.snap = None;
            feed(sh, y, d.target, snap, sc);
            y.hover = None;
            y.drag = None;
            return;
        }
    }
    match d.target {
        Target::Man(id) => {
            let Some(m) = y.men.iter_mut().find(|m| m.id == id) else {
                y.drag = None;
                return;
            };
            if held && d.moved {
                if let Some(cp) = c.cursor {
                    let h = snowman::height(m.r, &m.parts);
                    let tx = (cp.0 + d.off.0).clamp(m.r[0], c.w - m.r[0]);
                    let ty = (cp.1 + d.off.1).clamp(h, c.h);
                    m.x += (tx - m.x) * k;
                    m.y += (ty - m.y) * k;
                }
                m.held = true;
                m.on = None;
                // it swings as it's carried
                m.lean.step((-cv.0 / (sc * 900.0)).clamp(-0.5, 0.5), 9.0, 0.45, c.dt);
                y.play.snap = aim(y, Target::Man(id), sc, stack, feeding);
            } else if !held {
                if d.moved {
                    m.held = false;
                    if let Some(snap) = y.play.snap.take() {
                        play::attach(y, Target::Man(id), snap, rng, &sh.palette, sc);
                    } else if let Some(m) = y.men.iter_mut().find(|m| m.id == id) {
                        m.air = true;
                        m.vy = cv.1.clamp(-500.0 * sc, 500.0 * sc).max(0.0);
                    }
                } else {
                    m.pop.kick(-200.0 * sc);
                    m.hat_lift.kick(-150.0 * sc);
                    m.wave_for = 1.5;
                    let head = m.head();
                    sparkle(&mut y.bits, rng, head.0, head.1, 6, m.r[2], &sh.palette, sc);
                }
                y.drag = None;
                sh.save_due = true;
                return;
            }
        }
        Target::Pet(id) => {
            let Some(p) = y.pets.iter_mut().find(|p| p.id == id) else {
                y.drag = None;
                return;
            };
            if held && d.moved {
                if let Some(cp) = c.cursor {
                    let half = p.breed.half_len() * sc * p.size();
                    let tx = (cp.0 + d.off.0).clamp(half, c.w - half);
                    let ty = (cp.1 + d.off.1).clamp(0.0, c.h);
                    p.x += (tx - p.x) * k;
                    p.y += (ty - p.y) * k;
                }
                p.held = true;
                p.on = None;
                p.rot = 0.0;
                p.happy = 1.0;
                p.vx = 0.0;
                p.phase += c.dt * 2.2;
                y.play.snap = aim(y, Target::Pet(id), sc, stack, feeding);
            } else if !held {
                if d.moved && y.play.snap.is_some() {
                    p.held = false;
                    let snap = y.play.snap.take().unwrap();
                    play::attach(y, Target::Pet(id), snap, rng, &sh.palette, sc);
                    sh.save_due = true;
                } else if d.moved {
                    // let go: it drops (a flick throws it a little) and lands on its feet
                    p.held = false;
                    let (vx, vy) = ((cv.0 * 0.4).clamp(-400.0 * sc, 400.0 * sc), (cv.1 * 0.4).clamp(-400.0 * sc, 400.0 * sc));
                    p.feet.launch(&mut p.vx, vx, vy);
                    p.state = PState::Idle;
                    p.timer = 1.0;
                } else {
                    p.hop.v = -150.0 * sc * p.size();
                    p.happy = 1.0;
                    if p.breed.is_dog() && p.state != PState::Chase {
                        p.state = PState::Bow;
                        p.timer = 1.0;
                    }
                }
                y.drag = None;
                return;
            }
        }
        Target::Thing(id) => {
            let Some(t) = y.things.iter_mut().find(|t| t.id == id) else {
                y.drag = None;
                return;
            };
            if held && d.moved {
                if let Some(cp) = c.cursor {
                    let u = t.unit(sc);
                    let h = t.extent().1;
                    let margin = t.drag_margin(sc).min(c.w * 0.5);
                    let tx = (cp.0 + d.off.0).clamp(margin, c.w - margin);
                    let ty = (cp.1 + d.off.1).clamp(h * u, c.h);
                    t.x += (tx - t.x) * k;
                    t.y += (ty - t.y) * k;
                }
                t.held = true;
                play::unmount(t);
                // it swings as it's carried
                t.wob.x = (-cv.0 / (sc * 300.0)).clamp(-2.5, 2.5) * 0.3 + t.wob.x * 0.7;
                y.play.snap = aim(y, Target::Thing(id), sc, stack, feeding);
            } else if !held {
                if d.moved {
                    if let Some(snap) = y.play.snap.take() {
                        t.held = false;
                        play::attach(y, Target::Thing(id), snap, rng, &sh.palette, sc);
                    } else {
                        t.drop_from_hand((cv.0 * 0.4).clamp(-400.0 * sc, 400.0 * sc), (cv.1 * 0.4).clamp(-400.0 * sc, 400.0 * sc));
                    }
                } else {
                    if t.kind == Deco::Tree && sh.tree_height.is_some() && t.on.is_none() {
                        if !stack {
                            t.toggle_tree();
                        }
                    } else {
                        t.poke(sc);
                    }
                }
                y.drag = None;
                sh.save_due = true;
                return;
            }
        }
        Target::Gift(id) => {
            let Some(gi) = y.gifts.iter().position(|g| g.id == id) else {
                y.drag = None;
                return;
            };
            let gift = &mut y.gifts[gi];
            if held && d.moved {
                if let Some(cp) = c.cursor {
                    let margin = gift.w.min(c.w * 0.5);
                    gift.x = lerp(gift.x, (cp.0 + d.off.0).clamp(margin, c.w - margin), k);
                    gift.y = lerp(gift.bottom(), (cp.1 + d.off.1).clamp(gift.h().min(c.h), c.h), k);
                    gift.sink = Spring::default();
                    gift.y0 = f32::NAN;
                    gift.on = None;
                    gift.held = true;
                }
                y.play.snap = play::candidate(y, Target::Gift(id), sc, stack);
            } else if !held {
                if d.moved {
                    let gift = &mut y.gifts[gi];
                    gift.held = false;
                    gift.y = gift.bottom();
                    gift.sink = Spring::default();
                    gift.vx = 0.0;
                    gift.vy = 0.0;
                    gift.state = GState::Fall;
                    if let Some(snap) = y.play.snap.take() {
                        gift.state = GState::Land;
                        gift.placed = true;
                        play::attach(y, Target::Gift(id), snap, rng, &sh.palette, sc);
                    }
                    sh.save_due = true;
                } else if sh.full() {
                    if gift.nope <= 0.0 {
                        sh.want_limit_help = true;
                    }
                    gift.nope = 0.7;
                } else if y.reveal.is_none() {
                    let gift = y.gifts.remove(gi);
                    y.hover = None;
                    reveal::start(sh, y, gift, rng, c);
                }
                y.drag = None;
                return;
            }
        }
    }
    y.drag = Some(d);
}

/// Ctrl and Alt, for a test to press.
#[cfg(test)]
thread_local! {
    static TEST_KEYS: std::cell::Cell<Option<(bool, bool)>> = const { std::cell::Cell::new(None) };
    static TEST_HELD: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Where what's being carried would go if let go of now.
fn aim(y: &mut Win, t: Target, sc: f32, stack: bool, feeding: bool) -> Option<play::Snap> {
    if !feeding {
        return play::candidate(y, t, sc, stack);
    }
    let snap = play::feed_candidate(y, t, sc)?;
    offer(y, snap);
    Some(snap)
}

/// Food's being held up to someone: they open wide.
fn offer(y: &mut Win, s: play::Snap) {
    match play::host_of(&decor::Mount { to: s.to, kind: s.kind, ..Default::default() }) {
        Some(Target::Thing(id)) => y.things.iter_mut().filter(|t| t.id == id).for_each(|t| t.offered = true),
        Some(Target::Pet(id)) => y.pets.iter_mut().filter(|p| p.id == id).for_each(|p| p.offered = true),
        Some(Target::Man(id)) => y.men.iter_mut().filter(|m| m.id == id).for_each(|m| m.offered = true),
        _ => {}
    }
}

/// Is an Alt key down right now?
fn alt_down() -> bool {
    #[cfg(test)]
    if let Some(keys) = TEST_KEYS.get() {
        return keys.1;
    }
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU};
    unsafe { GetAsyncKeyState(VK_MENU.0 as i32) < 0 }
}

/// Alt pressed and let go of by itself opens the menu bar of whatever app is in front.
/// Pressing a key that means nothing in between stops that.
fn hush_alt() {
    #[cfg(test)]
    if TEST_KEYS.get().is_some() {
        return;
    }
    use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP};
    unsafe {
        keybd_event(0xE8, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(0xE8, 0, KEYEVENTF_KEYUP, 0);
    }
}

/// Is a Ctrl key down right now?
fn ctrl_down() -> bool {
    #[cfg(test)]
    if let Some(keys) = TEST_KEYS.get() {
        return keys.0;
    }
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
    unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 }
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

/// Probe the desktop behind the snow without changing hover state or capture.
pub fn hit_behind(y: &Win, hwnd: isize, hit: impl FnOnce() -> bool) -> bool {
    if y.click_through {
        return hit();
    }
    set_click_through(hwnd, true);
    let result = hit();
    set_click_through(hwnd, false);
    result
}

// ---- drawing ------------------------------------------------------------------------------

/// Things that stand in the drift: drawn before the pile so the snow covers their feet.
pub fn draw_back(sh: &mut Shared, y: &Win, gpu: &Gpu, c: &Ctx, carried_elsewhere: bool) {
    let sc = c.sc;
    let candles = sh.candles;
    let ink = &mut sh.ink;
    let pal = &sh.palette;
    let line = 1.25 * sc;

    for layer in layers(y, sc) {
        if carried_elsewhere && y.drag.is_some_and(|drag| drag.target == layer.what) {
            continue;
        }
        let _t = crate::timing::span(match layer.what {
            Target::Gift(_) => "yard.draw.gift",
            Target::Thing(_) => "yard.draw.thing",
            Target::Pet(_) => "yard.draw.pet",
            Target::Man(_) => "yard.draw.man",
        });
        draw_one(ink, gpu, y, layer.what, sc, line, pal, candles, (0.0, 0.0));
    }
    // the hooks things hang from the lights by
    play::draw_hooks(ink, gpu, y, sc);
}

/// One thing in the yard, drawn live (outlined, in gold or in pink to be fed, if what's being carried would
/// go onto it).
#[allow(clippy::too_many_arguments)]
fn draw_one(ink: &mut Ink, gpu: &Gpu, y: &Win, what: Target, sc: f32, line: f32, pal: &[Rgba], candles: u8, shift: (f32, f32)) {
    ink.figure_transform = play::attachment_transform(y, what);
    let line = line * ink.figure_transform.map_or(1.0, |xf| xf.a);
    if play::outlined(y) == Some(what) {
        ink.halo = Some((hex(if play::feeding(y) { play::FEED_PINK } else { 0xffd75e }), 2.6 * sc));
        draw_figure(ink, gpu, y, what, sc, line, pal, candles, shift);
        ink.halo = None;
    }
    draw_figure(ink, gpu, y, what, sc, line, pal, candles, shift);
    ink.figure_transform = None;
    play::draw_grip(ink, gpu, y, what, sc, line, shift);
}

#[allow(clippy::too_many_arguments)]
fn draw_figure(ink: &mut Ink, gpu: &Gpu, y: &Win, what: Target, sc: f32, line: f32, pal: &[Rgba], candles: u8, shift: (f32, f32)) {
    match what {
        Target::Gift(id) => {
            if let Some(g) = y.gifts.iter().find(|g| g.id == id) {
                let at = (g.x + shift.0, g.bottom() + shift.1);
                draw_gift(ink, gpu, g, pal, y.t, line, sc, at);
            }
        }
        Target::Thing(id) => {
            if let Some(t) = y.things.iter().find(|t| t.id == id) {
                let at = (t.x + shift.0, t.y + shift.1);
                t.draw(ink, gpu, sc, line, pal, y.t, candles, at);
            }
        }
        Target::Pet(id) => {
            if let Some(p) = y.pets.iter().find(|p| p.id == id) {
                let at = (p.x + shift.0, p.y + shift.1);
                draw_pet(ink, gpu, p, y.t, line, sc, at);
            }
        }
        Target::Man(id) => {
            if let Some(m) = y.men.iter().find(|m| m.id == id) {
                let at = (m.x + shift.0, m.y + shift.1);
                draw_man(ink, gpu, m, y.t, line, pal, at, false);
            }
        }
    }
}

/// Draw the grabbed figure on a different monitor without changing its saved position.
pub fn draw_carried(sh: &mut Shared, y: &Win, gpu: &Gpu, scale: f32, pointer: (f32, f32)) {
    let Some(drag) = y.drag.filter(|d| d.moved) else { return };
    let Some((x, y_pos)) = target_position(y, drag.target) else { return };
    let shift = (pointer.0 + drag.off.0 - x, pointer.1 + drag.off.1 - y_pos);
    draw_one(&mut sh.ink, gpu, y, drag.target, scale, 1.25 * scale, &sh.palette, sh.candles, shift);
}

#[allow(clippy::too_many_arguments)]
fn draw_man(ink: &mut Ink, gpu: &Gpu, m: &Man, t: f32, line: f32, pal: &[Rgba], at: (f32, f32), hat_off: bool) {
    {
        let mut pose = snowman::Pose {
            t,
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
            act: feast::Act::default(),
        };
        if let Some(meal) = &m.meal {
            feast::perform_man(meal, &mut pose, m.r[2]);
        }
        // wearing a hat of its own from the yard: its own goes
        let mut parts = m.parts;
        if hat_off {
            parts.hat = 0;
        }
        let a = m.assemble;
        let fade = smoothstep(0.0, 0.25, a);
        ink.begin(Xf { x: at.0, y: at.1, ..Xf::ID }, hex(snowman::INK), line, fade * (1.0 - smoothstep(0.7, 1.0, m.melt)));
        // a kit's balls pop into place bottom-up
        let k = |i: f32| pop((a * 3.2 - i).clamp(0.0, 1.0));
        let r = [m.r[0] * k(0.0).max(0.05), m.r[1] * k(0.8).max(0.05), m.r[2] * k(1.6).max(0.05)];
        snowman::draw(ink, gpu, r, &parts, &pose, pal);
    }
}

/// Things in the air: drawn over the snow.
pub fn draw_front(sh: &mut Shared, y: &Win, gpu: &Gpu, c: &Ctx) {
    let sc = c.sc;
    let candles = sh.candles;
    let ink = &mut sh.ink;
    let pal = &sh.palette;
    let line = 1.25 * sc;
    if let Some(r) = &y.reveal {
        reveal::draw(r, ink, &mut sh.reveal_imgs, gpu, c, pal, y.t, candles);
    }
    for u in &y.unwraps {
        let (x, gy, k, show) = show_path(u, c.w, c.h, sc);
        let col = |i: usize| if pal.is_empty() { hex(0xc23a2f) } else { pal[i % pal.len()] };
        let (_, tall) = find_size(u.item.find);
        let hgt = tall * sc * k;
        // a soft halo behind it while it's on show, brighter the first time
        if show > 0.01 {
            ink.begin(Xf { x, y: gy - hgt * 0.5, ..Xf::ID }, hex(snowman::INK), 0.0, show);
            ink.glow(0.0, 0.0, hgt * 0.85, hex(0xfff3c4), if u.new { 0.7 } else { 0.45 });
            for i in 0..6 {
                let a = i as f32 / 6.0 * TAU + u.t * 0.9;
                let d = hgt * (0.62 + 0.04 * (u.t * 5.0 + i as f32).sin());
                let tw = 0.5 + 0.5 * (u.t * 7.0 + i as f32 * 1.7).sin();
                ink.glow(a.cos() * d, a.sin() * d, 3.5 * sc * (0.6 + tw) * k.sqrt(), col(i), 0.9 * tw);
            }
            ink.flush(gpu);
        }
        draw_find(ink, gpu, u.item.find, (x, gy), k, sc, line, pal, y.t, u.seed, candles, 1.0);
    }
    if let Some(s) = &y.sleigh {
        sleigh::draw(ink, gpu, s.xf(sc), line, s.t, s.phase, s.wave.x, pal);
    }
    draw_poofs(ink, gpu, &y.poofs, sc);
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
    // a bit of food that would come off, under the cursor
    if let Some((at, r)) = y.part_hover {
        ink.begin(Xf::ID, hex(0x24170f), 1.25 * sc, 1.0);
        ink.glow(at.0, at.1, r * 2.4, hex(0xffd75e), 0.75 + 0.2 * (y.t * 6.0).sin());
        ink.flush(gpu);
    }
    // the residents' little reactions, thrown snowballs, where a dragged thing would go,
    // and the scene stage's caption
    play::draw_front(ink, gpu, y, c, pal);
}

fn draw_poofs(ink: &mut Ink, gpu: &Gpu, poofs: &[Poof], sc: f32) {
    for p in poofs {
        let t = p.age / POOF_TIME;
        let spread = 1.0 - (1.0 - t).powi(3);
        let fade = 1.0 - smoothstep(0.04, 1.0, t);
        let (x, y) = p.center;
        ink.begin(Xf { x, y, ..Xf::ID }, hex(0x9aaeb6), 0.85 * sc, fade);
        for i in 0..10 {
            let angle = (i as f32 + 0.5 * hash(p.seed, i)) * TAU / 10.0;
            let distance = p.radius * (0.18 + spread * (0.8 + hash(p.seed, i + 10) * 0.65));
            let r = p.radius * (0.22 + hash(p.seed, i + 20) * 0.16) * (0.75 + spread * 0.5);
            ink.circle(angle.cos() * distance, angle.sin() * distance - t * 7.0 * sc, r, hex(0xf3fbff));
        }
        ink.flush(gpu);
    }
}

/// A find standing at `at` (ground under its middle), `k` times life size.
#[allow(clippy::too_many_arguments)]
fn draw_find(ink: &mut Ink, gpu: &Gpu, f: Find, at: (f32, f32), k: f32, sc: f32, line: f32, pal: &[Rgba], t: f32, seed: u32, candles: u8, fade: f32) {
    match f {
        Find::Thing(d) => {
            let u = sc * decor::UNIT * k;
            ink.begin(Xf { x: at.0, y: at.1, a: u, d: u, ..Xf::ID }, hex(0x24170f), line * k.sqrt(), fade);
            let p = decor::Pose { t, candles, ..decor::Pose::still(seed) };
            decor::draw(ink, gpu, d, &p, pal);
        }
        Find::Pet(b) => {
            let u = sc * Pet::size_of(b) * k;
            ink.begin(Xf { x: at.0, y: at.1, a: u, d: u, ..Xf::ID }, hex(0x24170f), line * k.sqrt(), fade);
            let p = critter::Pose { seed, t, blink: (t * 0.6).fract() < 0.04, ..Default::default() };
            critter::draw(ink, gpu, b, &p, false);
        }
        Find::Snowman => {
            let (r, parts) = snowman::from_gift(seed);
            let u = sc * k;
            ink.begin(Xf { x: at.0, y: at.1, a: u, d: u, ..Xf::ID }, hex(snowman::INK), line * k.sqrt(), fade);
            let p = snowman::Pose { t, born: 1.0, twinkle: 1.0, blink: (t * 0.5).fract() < 0.04, ..Default::default() };
            snowman::draw(ink, gpu, r, &parts, &p, pal);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_pet(ink: &mut Ink, gpu: &Gpu, p: &Pet, t: f32, line: f32, sc: f32, at: (f32, f32)) {
    let (root, pose) = pet_pose(p, t, sc, (0.0, 0.0));
    let (s, c) = p.rot.sin_cos();
    let xf = Xf { x: at.0, y: at.1, a: c, b: s, c: -s, d: c }.then(&root);
    ink.begin(xf, hex(0x24170f), line, 1.0);
    critter::draw(ink, gpu, p.breed, &pose, false);
}

/// An animal's root transform (ground under its middle, facing its way) and its pose
/// for drawing, this frame.
fn pet_pose(p: &Pet, t: f32, sc: f32, at: (f32, f32)) -> (Xf, critter::Pose) {
    let unit = sc * p.size();
    let speed = p.vx.abs() / unit;
    let run = smoothstep(p.breed.walk_speed() * 1.25, p.breed.run_speed() * 0.85, speed);
    let amp = smoothstep(0.0, p.breed.walk_speed() * 0.55, speed);
    let tx = p.turn.x;
    // turning around: a quick flip with a little hop
    let sx = if tx.abs() < 0.12 { 0.12 * if tx < 0.0 { -1.0 } else { 1.0 } } else { tx };
    let turn_hop = (1.0 - tx.abs()).max(0.0) * 3.0 * unit;
    let xf = Xf { x: at.0, y: at.1 - turn_hop, ..Xf::ID }.then(&Xf { a: sx * unit, d: unit, ..Xf::ID });
    let mut pose = critter::Pose {
        phase: p.phase,
        run,
        amp,
        // dangling from the cursor or the lights: paws paddle in the air
        air: p.held || p.on.is_some_and(|m| m.kind == 4),
        crouch: p.feet.crouch,
        leap: if p.feet.in_air() { 1.0 } else { 0.0 },
        climb: (-p.feet.vy() / (500.0 * sc)).clamp(-1.0, 1.0),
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
        act: feast::Act::default(),
    };
    if let Some(m) = &p.meal {
        feast::perform_pet(p.breed, m, &mut pose);
    } else if p.hope.x > 0.01 {
        // up on its toes for it, mouth open
        let k = p.hope.x.clamp(0.0, 1.0);
        pose.act = feast::Act { on: true, open: 0.9 * k, hr: -0.12 * k, ..Default::default() };
    }
    (xf.then(&pose.act.root()), pose)
}

fn draw_gift(ink: &mut Ink, gpu: &Gpu, g: &Gift, pal: &[Rgba], t: f32, line: f32, sc: f32, at: (f32, f32)) {
    let hov = g.hover.x;
    let look = GiftLook { at, w: g.w, rot: g.rot, grow: 1.0 + 0.05 * hov, glow: hov, body: 1.0, open: false, lid: Some((0.0, 0.0, 0.0, 1.0)) };
    paint_gift(ink, gpu, g, pal, t, line, sc, &look);
}

/// How to draw a present: where (the middle of its bottom), how big and turned, and
/// how much of it. An open one shows its inside and has no snow on the lid.
struct GiftLook {
    at: (f32, f32),
    w: f32,
    rot: f32,
    grow: f32,
    /// the legendary one's glow, brighter under the mouse
    glow: f32,
    /// the box's alpha; nothing but the lid at 0
    body: f32,
    open: bool,
    /// the lid, moved (x, y, turn) off the box, and its alpha
    lid: Option<(f32, f32, f32, f32)>,
}

#[allow(clippy::too_many_arguments)]
fn paint_gift(ink: &mut Ink, gpu: &Gpu, g: &Gift, pal: &[Rgba], t: f32, line: f32, sc: f32, l: &GiftLook) {
    let (w, h) = (l.w, l.w * 0.74);
    let lh = h * 0.24;
    let pcol = |i: u32| if pal.is_empty() { hex(0xc23a2f) } else { pal[i as usize % pal.len()] };
    let (paper, ribbon, pattern) = match g.rarity {
        0 => (pcol((hash(g.seed, 1) * 16.0) as u32), hex(0xf6f4ef), alpha(hex(0xffffff), 0.45)),
        1 => (hex(0x2f8f5b), hex(0xc23a2f), hex(0x4fb07a)),
        2 => (hex(0x2446a8), hex(0xe3b34c), hex(0xe3b34c)),
        _ => (hex(0x15151c), hex(0xe3b34c), hex(0xe3b34c)),
    };
    // bigger presents get a thicker line, but not in step
    let line = line * (w / g.w).max(1.0).sqrt();
    let root = Xf { x: l.at.0, y: l.at.1, ..Xf::ID };

    // the legendary one glows from inside, gently, all the time
    if g.rarity >= 3 && !l.open && l.body > 0.0 {
        ink.begin(Xf { x: l.at.0, y: l.at.1 - h * 0.5, ..Xf::ID }, hex(0), 0.0, l.body);
        ink.glow(0.0, 0.0, w * 1.1, hex(0xffd36b), 0.45 + 0.25 * (t * 2.0).sin() + 0.3 * l.glow);
        ink.flush(gpu);
    }

    ink.begin(root, hex(0x24170f), line, 1.0);
    ink.rotate(l.rot);
    ink.scale(l.grow, l.grow);
    if l.body > 0.0 {
        ink.fade = l.body;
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
        if l.open {
            // looking into the open box
            ink.rect(-w * 0.46, -h - 1.0 * sc, w * 0.92, h * 0.16, 1.0 * sc, shade(paper, 0.45));
        }
        ink.details(false);
    }

    if let Some((dx, dy, turn, a)) = l.lid {
        ink.fade = a;
        ink.save();
        ink.translate(dx, dy);
        ink.rotate(turn);
        let lw = w * 1.08;
        // bow
        let by = -h - lh;
        ink.ell_rot(-w * 0.14, by - w * 0.07, w * 0.16, w * 0.1, -0.45, ribbon);
        ink.ell_rot(w * 0.14, by - w * 0.07, w * 0.16, w * 0.1, 0.45, ribbon);
        ink.rect(-lw * 0.5, -h - lh, lw, lh, 1.2 * sc, shade(paper, 0.92));
        ink.details(true);
        ink.rect(-w * 0.09, -h - lh, w * 0.18, lh, 0.0, ribbon);
        ink.ell_rot(-w * 0.14, by - w * 0.07, w * 0.07, w * 0.04, -0.45, shade(ribbon, 0.8));
        ink.ell_rot(w * 0.14, by - w * 0.07, w * 0.07, w * 0.04, 0.45, shade(ribbon, 0.8));
        ink.details(false);
        ink.circle(0.0, by - w * 0.05, w * 0.06, shade(ribbon, 0.95));
        // a cap of snow on the lid
        if g.cap > 0.02 && !l.open {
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

#[cfg(test)]
mod bench {
    use super::*;
    /// HL_BENCH=1: a full yard, stepped and drawn (best of several rounds).
    #[test]
    fn bench_a_full_yard() {
        if std::env::var_os("HL_BENCH").is_none() {
            return;
        }
        let gpu = Gpu::new().unwrap();
        let (w, h) = (1920.0f32, 1080.0f32);
        let target = gpu.target_bitmap(w as u32, h as u32).unwrap();
        let mut sh = Shared::new();
        sh.saved = Saved::default();
        let mut pile = Pile::for_test(w, h, 1.0);
        let mut y = Win::new();
        let mut rng = Rng(4);
        for k in 0..71u8 {
            let mut t = Thing::new(sh.id(), Deco::from_u8(k), 3, 25.0 + 26.0 * k as f32);
            t.y = h;
            y.things.push(t);
        }
        for (i, b) in [Breed::Reindeer, Breed::BlackDog, Breed::ConePup, Breed::Moose].into_iter().enumerate() {
            let mut p = Pet::new(sh.id(), b, 3, 200.0 + 400.0 * i as f32, &mut rng);
            p.y = h;
            y.pets.push(p);
        }
        for i in 0..4 {
            let (r, parts) = snowman::from_gift(i * 7);
            y.men.push(Man::new(sh.id(), 150.0 + 420.0 * i as f32, r, parts, &mut rng));
        }
        let s = Snow::default();
        let mut puffs = Vec::new();
        let (mut steps, mut draws) = (vec![], vec![]);
        for round in 0..14 {
            let (mut a, mut b) = (0.0, 0.0);
            for i in 0..60 {
                sh.sleigh_in = 999.0;
                let cur = (100.0 + 28.0 * i as f32, h - 25.0);
                let c = Ctx { s: &s, dt: 0.033, w, h, sc: 1.0, cursor: Some(cur), hwnd: 0, origin: (0, 0), wind: 0.0 };
                let t0 = std::time::Instant::now();
                step(&mut sh, &mut y, &mut pile, &mut puffs, &c, false);
                a += t0.elapsed().as_secs_f64();
                let t0 = std::time::Instant::now();
                unsafe {
                    gpu.dc.SetTarget(&target);
                    gpu.dc.BeginDraw();
                }
                draw_back(&mut sh, &y, &gpu, &c, false);
                draw_front(&mut sh, &y, &gpu, &c);
                unsafe {
                    let _ = gpu.dc.EndDraw(None, None);
                    gpu.dc.SetTarget(None);
                }
                b += t0.elapsed().as_secs_f64();
            }
            if round > 1 {
                steps.push(a / 60.0 * 1e6);
                draws.push(b / 60.0 * 1e6);
            }
        }
        for v in [&mut steps, &mut draws] {
            v.sort_by(|a, b| a.total_cmp(b));
        }
        println!("step median {:.0}us best {:.0}us   draw median {:.0}us best {:.0}us", steps[6], steps[0], draws[6], draws[0]);
    }
}
