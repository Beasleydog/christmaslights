//! Putting things together.
//!
//! Drag anything onto anything and it stays right where it was let go of, riding along
//! on whatever it was dropped on: a teddy on a present on the yule log, a snowman on
//! another snowman's head, an elf on the sled, a bunny on the moose, a dog on the igloo.
//! A crowded yard tidies up into fewer, bigger piles, and pulling a pile apart is just
//! dragging pieces off. Pick up the bottom of a pile and the whole pile comes along.
//!
//! Anything can hang from the string of lights along the top of the screen too. Each
//! hangs by where you'd hook it (a candy cane by its crook, a mug by its handle, a sled
//! by its front, a fox by the scruff, a reindeer by its antlers, a present by its bow,
//! a snowman by its head) and tips the way that makes it hang, swinging when the wire
//! moves or the cursor brushes past. Birds and the owl sit on the wire instead. The
//! ones that walk about now and then kick and wriggle up there, going nowhere.
//!
//! While something is carried over a place it would stay, a glow marks it. Nothing
//! changes size. None of this costs anything while nothing sits on anything. A dev
//! build can show it all in turn (`stage`).

use super::*;
use crate::decor::Mount;
use crate::feast;

/// Sitting wherever it was put, on the body of what it's on (`dx`, `dy`: where, in that
/// body's own units; `to2` 1: it faces the other way to what it's on).
pub const FREE: u8 = 0;
/// The same, but on its head, moving as the head moves (bobbing, grazing, looking).
pub const HEAD: u8 = 20;
/// Held in its (near, or a snowman's left) hand, by where you'd hold it, or a dog's
/// mouth; and a snowman's other hand.
pub const HAND: u8 = 21;
pub const HAND2: u8 = 22;
/// Being fed to it (never a mount: only where carried food would go).
pub const FEED: u8 = 30;
/// Where a bit of food was pulled off it, shrunk to fit: this plus which bit.
pub const SLOT: u8 = 40;
/// hanging from the string of lights (`dx`: where along it, a share of the width)
pub const HANG: u8 = 12;
/// sitting on the string of lights (a bird)
pub const SIT: u8 = 13;

/// What hosts something (`Mount::kind`).
const ON_THING: u8 = 0;
const ON_PET: u8 = 1;
const ON_MAN: u8 = 2;
const ON_GIFT: u8 = 3;
const ON_LIGHTS: u8 = 4;

/// A saved mount this version understands (older builds had special spots: those
/// things just come back down on the snow).
pub fn restorable(m: &Mount) -> bool {
    if slot(m.spot).is_some() {
        return m.kind == ON_THING;
    }
    m.kind <= ON_LIGHTS && matches!(m.spot, FREE | HEAD | HAND | HAND2 | HANG | SIT) && (m.kind == ON_LIGHTS) == matches!(m.spot, HANG | SIT)
}

fn slot(spot: u8) -> Option<u8> {
    (SLOT..SLOT + 16).contains(&spot).then(|| spot - SLOT)
}

fn kind_of(t: Target) -> u8 {
    match t {
        Target::Thing(_) => ON_THING,
        Target::Pet(_) => ON_PET,
        Target::Man(_) => ON_MAN,
        Target::Gift(_) => ON_GIFT,
    }
}

fn id_of(t: Target) -> u32 {
    match t {
        Target::Thing(id) | Target::Pet(id) | Target::Man(id) | Target::Gift(id) => id,
    }
}

pub fn host_of(m: &Mount) -> Option<Target> {
    match m.kind {
        ON_THING => Some(Target::Thing(m.to)),
        ON_PET => Some(Target::Pet(m.to)),
        ON_MAN => Some(Target::Man(m.to)),
        ON_GIFT => Some(Target::Gift(m.to)),
        _ => None,
    }
}

fn mount_of(y: &Win, t: Target) -> Option<Mount> {
    match t {
        Target::Thing(id) => y.things.iter().find(|t| t.id == id)?.on,
        Target::Pet(id) => y.pets.iter().find(|p| p.id == id)?.on,
        Target::Man(id) => y.men.iter().find(|m| m.id == id)?.on,
        Target::Gift(id) => y.gifts.iter().find(|g| g.id == id)?.on,
    }
}

/// Everything sitting right on `host`, or worn or held by it.
pub fn riders(y: &Win, host: Target) -> impl Iterator<Item = Target> + '_ {
    let on = move |m: &Option<Mount>| m.as_ref().and_then(host_of) == Some(host);
    y.things.iter().filter(move |t| on(&t.on)).map(|t| Target::Thing(t.id))
        .chain(y.pets.iter().filter(move |p| on(&p.on)).map(|p| Target::Pet(p.id)))
        .chain(y.men.iter().filter(move |m| on(&m.on)).map(|m| Target::Man(m.id)))
        .chain(y.gifts.iter().filter(move |g| on(&g.on)).map(|g| Target::Gift(g.id)))
}

/// Move everything on `host` `k` times as far out.
pub fn spread(y: &mut Win, host: Target, k: f32) {
    let mounts = y.things.iter_mut().map(|t| &mut t.on).chain(y.pets.iter_mut().map(|p| &mut p.on)).chain(y.men.iter_mut().map(|m| &mut m.on)).chain(y.gifts.iter_mut().map(|g| &mut g.on));
    for m in mounts.flatten().filter(|m| host_of(m) == Some(host)) {
        (m.dx, m.dy) = (m.dx * k, m.dy * k);
    }
}

/// Draw these the size that fits where they are straight away, not shrinking down to it.
pub fn fit_at_once(y: &mut Win, who: &[Target], sc: f32) {
    let mut order: Vec<(u8, Target)> = who.iter().map(|&t| (pile_of(y, t).0, t)).collect();
    order.sort_by_key(|o| o.0);
    for (_, t) in order {
        let (Target::Thing(id), Some(m)) = (t, mount_of(y, t)) else { continue };
        let Some(host) = host_of(&m) else { continue };
        let k = fit(y, t, host, m.spot, sc);
        if let Some(t) = y.things.iter_mut().find(|t| t.id == id) {
            t.place.k = k;
        }
    }
}

fn held(y: &Win, t: Target) -> bool {
    match t {
        Target::Thing(id) => y.things.iter().any(|t| t.id == id && t.held),
        Target::Pet(id) => y.pets.iter().any(|p| p.id == id && p.held),
        Target::Man(id) => y.men.iter().any(|m| m.id == id && m.held),
        Target::Gift(id) => y.gifts.iter().any(|g| g.id == id && g.held),
    }
}

/// Sits on the string of lights rather than hanging from it.
fn perches(t: Target, y: &Win) -> bool {
    match t {
        Target::Thing(id) => y.things.iter().any(|t| t.id == id && matches!(t.kind, Deco::Cardinal | Deco::Doves | Deco::Owl)),
        _ => false,
    }
}

/// Gets about on its own, so up on the lights it kicks and wriggles now and then.
fn restless(t: Target, y: &Win) -> bool {
    match t {
        Target::Thing(id) => y.things.iter().any(|t| t.id == id && t.kind.moves()),
        Target::Pet(_) | Target::Man(_) => true,
        Target::Gift(_) => false,
    }
}

// ---- where things are ---------------------------------------------------------------

fn rot(a: f32) -> Xf {
    let (s, c) = a.sin_cos();
    Xf { a: c, b: s, c: -s, d: c, x: 0.0, y: 0.0 }
}

fn at(x: f32, y: f32) -> Xf {
    Xf { x, y, ..Xf::ID }
}

fn inverse(m: &Xf) -> Xf {
    let det = m.a * m.d - m.b * m.c;
    let det = if det.abs() < 1e-6 { 1e-6f32.copysign(det) } else { det };
    Xf { a: m.d / det, b: -m.b / det, c: -m.c / det, d: m.a / det, x: (m.c * m.y - m.d * m.x) / det, y: (m.b * m.x - m.a * m.y) / det }
}

/// Which way a frame faces (-1 mirrored), and how far it's turned.
fn facing_and_turn(m: &Xf) -> (f32, f32) {
    let f = if m.a * m.d - m.b * m.c < 0.0 { -1.0 } else { 1.0 };
    (f, (m.b * f).atan2(m.a * f))
}

/// An animal's root on screen, tipped as it's tipped.
fn pet_root(y: &Win, p: &Pet, sc: f32) -> (Xf, critter::Pose) {
    let (root, pose) = pet_pose(p, y.t, sc, (0.0, 0.0));
    (at(p.x, p.y).then(&rot(p.rot)).then(&root), pose)
}

/// The middle of a snowman's head, from its feet (px), and the head's tilt.
fn man_head(m: &Man) -> ((f32, f32), f32) {
    let shrink = 1.0 - 0.3 * m.melt;
    let r = [m.r[0] * shrink, m.r[1] * shrink, m.r[2] * shrink];
    let c = snowman::centres(r, &m.parts, m.melt);
    ((c[2].0, c[2].1 + m.pop.x), m.tilt.x)
}

/// A part of something on screen, for what sits on it to move with: its body (whatever
/// its upper body does as it walks, rocks, bobs or turns), or its head.
pub fn part_frame(y: &Win, t: Target, part: u8, sc: f32) -> Option<Xf> {
    let head = part == HEAD;
    let hand = matches!(part, HAND | HAND2);
    let frame = match t {
        Target::Thing(id) => {
            let th = y.things.iter().find(|t| t.id == id)?;
            if hand {
                th.hand(sc, y.t, part == HAND2)?
            } else {
                th.part_xf(sc, y.t, head)
            }
        }
        Target::Pet(id) => {
            let p = y.pets.iter().find(|p| p.id == id)?;
            let (root, pose) = pet_root(y, p, sc);
            if hand {
                // a dog carries it in its mouth
                if !p.breed.is_dog() {
                    return None;
                }
                root.then(&critter::head_xf(p.breed, &pose)).then(&at(5.5, 2.6))
            } else {
                root.then(&if head { critter::head_xf(p.breed, &pose) } else { critter::body_frame(p.breed, &pose) })
            }
        }
        Target::Man(id) => {
            let m = y.men.iter().find(|m| m.id == id)?;
            let root = at(m.x, m.y).then(&rot(m.lean.x));
            if head {
                let (c, tilt) = man_head(m);
                root.then(&at(c.0, c.1)).then(&rot(tilt))
            } else if hand {
                let h = man_hand(m, y.t, part == HAND2);
                root.then(&at(h.0, h.1))
            } else {
                root
            }
        }
        Target::Gift(id) => {
            if hand {
                return None;
            }
            let g = y.gifts.iter().find(|g| g.id == id)?;
            at(g.x, g.bottom()).then(&rot(g.rot)).then(&Xf { a: sc, d: sc, ..Xf::ID })
        }
    };
    Some(attachment_transform(y, t).map_or(frame, |xf| xf.then(&frame)))
}

/// Where a snowman's hand is, from its feet (px, before it leans), the same as its
/// drawing puts it: its left one, or `right` (the one it waves).
fn man_hand(m: &Man, t: f32, right: bool) -> (f32, f32) {
    let shrink = 1.0 - 0.3 * m.melt;
    let r = [m.r[0] * shrink, m.r[1] * shrink, m.r[2] * shrink];
    let c = snowman::centres(r, &m.parts, m.melt);
    let side = if right { 1.0 } else { -1.0 };
    let ang = if right { 0.35 + m.wave.x.clamp(0.0, 1.2) * (0.75 + 0.32 * (t * 9.0).sin()) } else { 0.42 + 0.06 * (t * 0.7 + m.parts.seed as f32).sin() };
    let len = r[1] * 1.25;
    let (bx, by) = (c[1].0 + side * r[1] * 0.8, c[1].1 - r[1] * 0.12);
    let (sa, ca) = ang.sin_cos();
    (bx + side * ca * len, by - sa * len)
}

fn is_hat(k: Deco) -> bool {
    matches!(k, Deco::KnitHat | Deco::SantaHat | Deco::ElfHat)
}

/// How big the head of `host` is, in its head frame's units.
fn head_size(y: &Win, host: Target) -> f32 {
    match host {
        Target::Thing(id) => y.things.iter().find(|t| t.id == id).map_or(5.0, |t| decor::head_r(t.kind)),
        Target::Pet(id) => y.pets.iter().find(|p| p.id == id).map_or(5.5, |p| if p.breed.is_dog() { 5.0 } else { 5.5 }),
        Target::Man(id) => y.men.iter().find(|m| m.id == id).map_or(10.0, |m| m.r[2] * (1.0 - 0.3 * m.melt)),
        Target::Gift(_) => 5.0,
    }
}

/// Where you'd hold a thing (or a present): from its feet, px, as if it faced right
/// and were drawn at size `k`.
fn hold_point(y: &Win, t: Target, sc: f32, k: f32) -> Option<(f32, f32)> {
    match t {
        Target::Thing(id) => {
            let th = y.things.iter().find(|t| t.id == id)?;
            let u = th.unit(sc) * k;
            let (gx, gy) = thing_grip(th.kind);
            // ones with a loop or a top are held by it; the rest round the middle
            let by_top = matches!(th.kind, Deco::Lantern | Deco::JingleBell | Deco::Stocking | Deco::Ornament | Deco::StarOrnament);
            let gy = if gx == 0.0 && !by_top { gy * 0.55 } else { gy };
            Some((gx * u, gy * u))
        }
        Target::Gift(id) => y.gifts.iter().find(|g| g.id == id).map(|g| (0.0, -g.h() * 1.22)),
        _ => None,
    }
}

/// How big a thing is drawn on what it's on, so it fits: a hat about the size of the
/// head it's on, something held about half the height of what holds it, something
/// big on something small a little smaller. Never bigger than it is.
fn fit(y: &Win, child: Target, host: Target, part: u8, sc: f32) -> f32 {
    let Target::Thing(id) = child else { return 1.0 };
    let Some(th) = y.things.iter().find(|t| t.id == id) else { return 1.0 };
    let u = th.unit(sc);
    let (hw, h) = th.extent();
    let (cw, ch) = (hw * 2.0 * u, h * u);
    let host_h = rect(y, host, sc).map_or(ch, |r| r[3] - r[1]);
    if let (Some(bit), Target::Thing(hid)) = (slot(part), host) {
        return y.things.iter().find(|t| t.id == hid).and_then(|h| Some(feast::empty(h.kind, h.seed, h.taken, h.filled).into_iter().find(|p| p.bit == bit)?.scale(th.kind) * h.unit(sc) / u)).unwrap_or(1.0);
    }
    match part {
        HEAD => {
            let head = match host {
                Target::Thing(hid) => y.things.iter().find(|t| t.id == hid).map_or(6.0 * sc, |t| decor::head_r(t.kind) * 1.1 * t.head_unit(sc)),
                Target::Pet(pid) => y.pets.iter().find(|p| p.id == pid).map_or(6.0 * sc, |p| if p.breed.is_dog() { 6.0 } else { 6.5 } * sc * p.size()),
                Target::Man(mid) => y.men.iter().find(|m| m.id == mid).map_or(10.0 * sc, |m| m.r[2]),
                Target::Gift(_) => 10.0 * sc,
            };
            (head * if is_hat(th.kind) { 2.2 } else { 1.8 } / cw).clamp(0.3, 1.0)
        }
        HAND | HAND2 => (host_h * 0.5 / ch.max(cw * 0.8)).clamp(0.4, 1.0),
        _ => (host_h * 1.3 / ch).clamp(0.75, 1.0),
    }
}

/// Which part of `host` something put down at `f` goes on: a hand if where you'd hold it
/// is at a hand, the head if it's put on (or right by) the head, else the body.
fn part_at(y: &Win, host: Target, child: Target, f: (f32, f32), sc: f32) -> u8 {
    if let Some(g) = hold_point(y, child, sc, fit(y, child, host, HAND, sc)) {
        let f2 = (f.0 + g.0 * facing(y, child), f.1 + g.1);
        let reach = match host {
            Target::Man(id) => y.men.iter().find(|m| m.id == id).map_or(0.0, |m| m.r[1] * 0.6),
            Target::Pet(id) => y.pets.iter().find(|p| p.id == id).map_or(0.0, |p| 7.0 * sc * p.size()),
            _ => 8.0 * sc * decor::UNIT,
        };
        let n = match host {
            Target::Man(_) => 2,
            Target::Thing(id) => y.things.iter().find(|t| t.id == id).map_or(0, |t| t.hands()),
            _ => 1,
        };
        let hands = &[HAND, HAND2][..n as usize];
        let best = hands
            .iter()
            .filter_map(|&h| part_frame(y, host, h, sc).map(|x| (h, (x.x - f2.0).hypot(x.y - f2.1))))
            .filter(|c| c.1 < reach)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((h, _)) = best {
            return h;
        }
    }
    let near = |reach: f32| part_frame(y, host, HEAD, sc).is_some_and(|h| (h.x - f.0).hypot(h.y - f.1) < reach);
    let on_head = match host {
        Target::Thing(id) => y.things.iter().find(|t| t.id == id).is_some_and(|t| t.has_head() && near(11.0 * if t.kind == Deco::Partridge { 0.6 } else { 1.0 } * t.head_unit(sc))),
        Target::Pet(id) => y.pets.iter().find(|p| p.id == id).is_some_and(|p| near(10.0 * sc * p.size())),
        Target::Man(id) => y.men.iter().find(|m| m.id == id).is_some_and(|m| near(m.r[2] * 1.9)),
        Target::Gift(_) => false,
    };
    if on_head {
        HEAD
    } else {
        FREE
    }
}

/// Where something's feet are (the bottom of a present).
fn feet(y: &Win, t: Target) -> Option<(f32, f32)> {
    match t {
        Target::Thing(id) => y.things.iter().find(|t| t.id == id).map(|t| (t.x, t.y)),
        Target::Pet(id) => y.pets.iter().find(|p| p.id == id).map(|p| (p.x, p.y)),
        Target::Man(id) => y.men.iter().find(|m| m.id == id).map(|m| (m.x, m.y)),
        Target::Gift(id) => y.gifts.iter().find(|g| g.id == id).map(|g| (g.x, g.bottom())),
    }
}

/// Which way it faces.
fn facing(y: &Win, t: Target) -> f32 {
    match t {
        Target::Thing(id) => y.things.iter().find(|t| t.id == id).map_or(1.0, |t| if t.kind.moves() { t.dir.signum() } else { 1.0 }),
        Target::Pet(id) => y.pets.iter().find(|p| p.id == id).map_or(1.0, |p| p.dir.signum()),
        _ => 1.0,
    }
}

/// The box it takes up on screen.
fn rect(y: &Win, t: Target, sc: f32) -> Option<[f32; 4]> {
    match t {
        Target::Thing(id) => y.things.iter().find(|t| t.id == id).map(|t| t.rect(sc)),
        Target::Pet(id) => y.pets.iter().find(|p| p.id == id).map(|p| {
            let u = sc * p.size();
            let hl = p.breed.half_len() * u + 6.0 * u;
            [p.x - hl, p.y - p.breed.height() * u * 1.15, p.x + hl, p.y]
        }),
        Target::Man(id) => y.men.iter().find(|m| m.id == id).map(|m| m.rect()),
        Target::Gift(id) => y.gifts.iter().find(|g| g.id == id).map(|g| [g.x - g.w * 0.55, g.bottom() - g.h() * 1.3, g.x + g.w * 0.55, g.bottom()]),
    }
}

/// What something sits on, if anything.
fn under(y: &Win, t: Target) -> Option<Target> {
    host_of(&mount_of(y, t)?)
}

/// The tree already positions each branch in screen space. Scale each child
/// once about its own feet, including items riding on other decorations.
pub fn attachment_transform(y: &Win, t: Target) -> Option<Xf> {
    if !y.play.scaling_attachments {
        return None;
    }
    let (depth, base) = pile_of(y, t);
    if depth == 0 {
        return None;
    }
    let Target::Thing(id) = base else { return None };
    let k = y.things.iter().find(|th| th.id == id)?.branch_scale;
    if k == 1.0 {
        return None;
    }
    let (x, y) = feet(y, t)?;
    Some(Xf { a: k, d: k, x: x * (1.0 - k), y: y * (1.0 - k), ..Xf::ID })
}

pub fn visible_bounds(y: &Win, t: Target, bounds: [f32; 4]) -> [f32; 4] {
    let Some(xf) = attachment_transform(y, t) else { return bounds };
    let (l, top) = xf.apply(bounds[0], bounds[1]);
    let (r, b) = xf.apply(bounds[2], bounds[3]);
    [l, top, r, b]
}

/// How many things down a pile something is (0: on the snow, or hanging), and what's
/// at the bottom, for drawing each thing after what it sits on.
pub fn pile_of(y: &Win, t: Target) -> (u8, Target) {
    let mut at = t;
    let mut n = 0u8;
    while n < 16 {
        match under(y, at) {
            Some(b) => {
                at = b;
                n += 1;
            }
            None => break,
        }
    }
    (n, at)
}

/// Is `host` the thing `child`, or something sitting on it (however far up)?
fn rides_on(y: &Win, host: Target, child: Target) -> bool {
    let mut at = host;
    for _ in 0..16 {
        if at == child {
            return true;
        }
        match under(y, at) {
            Some(b) => at = b,
            None => return false,
        }
    }
    true
}

fn shown(y: &Win, t: Target) -> bool {
    !y.play.stage_on() || y.play.staged(t)
}

/// Take a thing off whatever it sits on (it's been picked up).
pub fn unmount(t: &mut Thing) {
    if let Some(m) = t.on {
        if slot(m.spot).is_some() {
            // out of the little place it was in: it grows back
            t.grow_from(t.place.k);
        }
        t.on = None;
        t.place.k = 1.0;
        t.place.rot = 0.0;
        t.dangle = 0.0;
    }
}

// ---- hanging ----------------------------------------------------------------------------

/// Where on a thing you'd hook it to hang it up, in its sketch units (ground under its
/// middle, facing right). Most hang from the top of their head or their top.
fn thing_grip(d: Deco) -> (f32, f32) {
    use Deco::*;
    let (_, h) = d.size();
    match d {
        // by the crook
        CandyCane => (4.5, -28.0),
        // by the handle
        Cocoa => (12.5, -13.0),
        // by its curled-up front
        Sled => (16.0, -11.0),
        // by the smokestack
        Train => (8.0, -19.0),
        // by one twisted end
        WrappedCandy => (-13.0, -5.5),
        // by the scruff
        Fox => (8.5, -15.5),
        // by its head
        RockingHorse => (10.0, -27.0),
        Goose | Swan => (7.0, -h),
        _ => (0.0, -h),
    }
}

/// Where something hangs from and where its middle is, from its feet (px, as drawn).
fn grip(y: &Win, t: Target, sc: f32) -> Option<((f32, f32), (f32, f32))> {
    Some(match t {
        Target::Thing(id) => {
            let th = y.things.iter().find(|t| t.id == id)?;
            let u = th.unit(sc);
            let f = facing(y, t);
            let (gx, gy) = thing_grip(th.kind);
            // (by the top of whoever's grown out of the top of it)
            let gy = if decor::perch(th.kind).is_some() { -th.extent().1 } else { gy };
            ((f * gx * u, gy * u), (0.0, gy.min(-th.kind.size().1) * u * 0.5))
        }
        Target::Pet(id) => {
            let p = y.pets.iter().find(|p| p.id == id)?;
            let (root, pose) = pet_pose(p, y.t, sc, (0.0, 0.0));
            let head = critter::head_xf(p.breed, &pose);
            // a reindeer or the moose by the antlers, a dog by the scruff
            let local = if p.breed.is_dog() { head.apply(-5.0, -3.0) } else { head.apply(-1.0, -9.0) };
            (root.apply(local.0, local.1), root.apply(0.0, -p.breed.height() * 0.5))
        }
        Target::Man(id) => {
            // by the top of its head (its hat, if it has one)
            let m = y.men.iter().find(|m| m.id == id)?;
            let c = snowman::centres(m.r, &m.parts, 0.0);
            let rh = m.r[2];
            let hat = if m.parts.hat != 0 { rh * 1.0 } else { 0.0 };
            ((c[2].0, c[2].1 - rh * 0.92 - hat), (0.0, -snowman::height(m.r, &m.parts) * 0.4))
        }
        Target::Gift(id) => {
            // by the bow
            let g = y.gifts.iter().find(|g| g.id == id)?;
            ((0.0, -g.h() * 1.22), (0.0, -g.h() * 0.5))
        }
    })
}

/// The string of lights at window x `x` (window px).
fn wire_at(p: &Play, x: f32, sc: f32) -> (f32, f32) {
    let wy = crate::physics::wire_y(p.origin.0 + x, p.origin.1 - 2.0, p.origin.1 + p.size.1 * 0.5);
    (x, wy.map_or(14.0 * sc, |sy| sy - p.origin.1))
}

/// Which way the string runs at window x `x` (radians).
fn wire_slope(p: &Play, x: f32, sc: f32) -> f32 {
    let (a, b) = (wire_at(p, x - 4.0 * sc, sc), wire_at(p, x + 4.0 * sc, sc));
    (b.1 - a.1).atan2(b.0 - a.0)
}

const HOOK: f32 = 4.5;

/// What one hanging from the string of lights that'd rather be walking is doing.
const REST: u8 = 0;
const WIGGLE: u8 = 1;
const PUMP: u8 = 2;

/// Something swinging from the string of lights.
struct Swing {
    on: Target,
    ang: Spring,
    /// one that'd rather be walking: what it's doing, for how much longer, and how
    /// long it's been at it
    mode: u8,
    timer: f32,
    in_mode: f32,
    /// where it hung from last frame, and how fast that was moving
    last: (f32, f32),
    vel: (f32, f32),
    /// where its hook is this frame: on the wire, and the end it hangs from
    anchor: (f32, f32),
    end: (f32, f32),
}

/// Where something on the string of lights goes this frame.
struct Hung {
    at: (f32, f32),
    rot: f32,
    /// how hard its legs (or arms) are going
    kick: f32,
}

/// Hanging from (or sitting on) the string of lights.
fn hang(y: &mut Win, t: Target, on: Mount, sc: f32, rng: &mut Rng) -> Option<Hung> {
    let dt = y.play.dt;
    let (cur, cv) = (y.cur, y.cv);
    let w = y.play.size.0.max(1.0);
    let x = on.dx * w;
    let anchor = wire_at(&y.play, x, sc);
    if on.spot == SIT {
        return Some(Hung { at: (anchor.0, anchor.1 + 0.5 * sc), rot: wire_slope(&y.play, x, sc), kick: 0.0 });
    }
    let (g, mid) = grip(y, t, sc)?;
    // it tips until its middle hangs straight below the hook
    let v = (mid.0 - g.0, mid.1 - g.1);
    let len = v.0.hypot(v.1).max(4.0 * sc);
    let mut tilt = PI * 0.5 - v.1.atan2(v.0);
    if tilt > PI {
        tilt -= TAU;
    }
    let restless = restless(t, y);
    let r = rect(y, t, sc);
    let sw = y.play.swing(t);
    let mut kick = 0.0;
    if dt > 0.0 {
        let mut lean = 0.0;
        if restless {
            sw.timer -= dt;
            if sw.timer <= 0.0 {
                if sw.mode == REST {
                    sw.mode = if rng.next() < 0.7 { WIGGLE } else { PUMP };
                    sw.timer = if sw.mode == WIGGLE { 1.0 + rng.next() * 1.4 } else { 1.4 + rng.next() * 1.0 };
                } else {
                    sw.mode = REST;
                    sw.timer = 4.0 + rng.next() * 7.0;
                }
                sw.in_mode = 0.0;
            }
            sw.in_mode += dt;
            let near = matches!((cur, r), (Some((cx, cy)), Some(r)) if cx > r[0] - 30.0 * sc && cx < r[2] + 30.0 * sc && cy > r[1] - 30.0 * sc && cy < r[3] + 30.0 * sc);
            match sw.mode {
                WIGGLE => {
                    // trying to get going, but it's stuck up here
                    let ease = (sw.timer * 2.5).min(1.0) * (sw.in_mode * 2.5).min(1.0);
                    lean = (sw.in_mode * 6.0).sin() * 0.05 * ease;
                    kick = 0.7 * ease;
                }
                PUMP => {
                    // kicking in time with the swing to swing a little higher
                    let push = if sw.ang.v.abs() < 0.05 { 1.0 } else { sw.ang.v.signum() };
                    sw.ang.v += push * dt * 1.2;
                    kick = 0.5;
                }
                _ => {
                    if near {
                        kick = 0.35;
                    }
                }
            }
        }
        // the wire jerking underneath it, and the cursor brushing past
        let vel = if sw.last.0.is_nan() { (0.0, 0.0) } else { ((anchor.0 - sw.last.0) / dt, (anchor.1 - sw.last.1) / dt) };
        let acc = (vel.0 - sw.vel.0, vel.1 - sw.vel.1);
        sw.last = anchor;
        sw.vel = vel;
        sw.ang.v += (-acc.0 / len) * 0.6 + (acc.1 / len) * 0.15 * (x * 0.37).sin().signum();
        if let (Some((cx, cy)), Some(r)) = (cur, r) {
            if cx > r[0] && cx < r[2] && cy > r[1] && cy < r[3] && cv.0.abs() > 40.0 * sc {
                sw.ang.v += (cv.0 * dt * 3.0 / len).clamp(-1.5, 1.5);
            }
        }
        let wf = (900.0 * sc / (len + HOOK * sc)).sqrt().clamp(2.5, 12.0);
        sw.ang.step(lean, wf, if sw.mode == PUMP { 0.03 } else { 0.08 }, dt);
        sw.ang.x = sw.ang.x.clamp(-1.0, 1.0);
    }
    let s = sw.ang.x;
    let end = (anchor.0 - s.sin() * HOOK * sc, anchor.1 + s.cos() * HOOK * sc);
    sw.anchor = anchor;
    sw.end = end;
    let a = s + tilt;
    let (sa, ca) = a.sin_cos();
    let at = (end.0 - (g.0 * ca - g.1 * sa), end.1 - (g.0 * sa + g.1 * ca));
    Some(Hung { at, rot: a, kick })
}

// ---- picking a place and putting things there -----------------------------------------------

/// Where something being carried would go if let go of now.
#[derive(Clone, Copy, Debug)]
pub struct Snap {
    pub to: u32,
    pub kind: u8,
    pub spot: u8,
    /// on screen: where it'd sit, or where it'd hook onto the lights
    pub at: (f32, f32),
}

/// A big tree's empty corners must let clicks through to the desktop, and
/// decorations should land on a branch, trunk or tip instead of empty air.
pub fn inside_tree(y: &Win, target: Target, point: (f32, f32), sc: f32, pad: f32) -> bool {
    let Target::Thing(id) = target else { return true };
    let Some(t) = y.things.iter().find(|t| t.id == id && t.large_tree()) else { return true };
    let (x, y) = inverse(&t.xf(sc, (t.x, t.y))).apply(point.0, point.1);
    let pad = pad * sc / t.unit(sc);
    (x.abs() <= 3.5 + pad && y >= -9.0 - pad && y <= pad)
        || decor::TREE_TIERS.iter().any(|&(left, base, top)| {
            y >= top - pad && y <= base + pad && x.abs() <= -left * (y - top) / (base - top) + pad
        })
}

/// The middle of a thing on screen.
fn middle(t: &Thing, sc: f32) -> (f32, f32) {
    (t.x, t.y - t.kind.size().1 * t.unit(sc) * 0.5)
}

/// Where on `host` a carried bit of food would go back to: the nearest place that's had
/// its food pulled off and has nothing in it since (one that had just this, if there is
/// one), and how far off that is, px.
fn vacancy(y: &Win, host: Target, child: Target, sc: f32) -> Option<(feast::Part, (f32, f32), f32)> {
    let (Target::Thing(hid), Target::Thing(cid)) = (host, child) else { return None };
    let h = y.things.iter().find(|t| t.id == hid && t.taken != 0)?;
    let food = y.things.iter().find(|t| t.id == cid).filter(|t| t.portion().is_some())?;
    let at = middle(food, sc);
    let fr = part_frame(y, host, FREE, sc)?;
    feast::empty(h.kind, h.seed, h.taken, h.filled)
        .into_iter()
        .filter(|p| !y.things.iter().any(|t| t.id != cid && t.on.is_some_and(|m| m.kind == ON_THING && m.to == hid && m.spot == SLOT + p.bit)))
        .map(|p| {
            let s = fr.apply(p.x, p.y);
            (p, s, (s.0 - at.0).hypot(s.1 - at.1))
        })
        .min_by(|a, b| (!a.0.is(food.kind, food.seed)).cmp(&!b.0.is(food.kind, food.seed)).then(a.2.total_cmp(&b.2)))
}

/// Could `t` be fed to anyone: food, or someone who'd eat themselves?
pub fn edible(y: &Win, t: Target) -> bool {
    match t {
        Target::Thing(id) => y.things.iter().any(|t| t.id == id && (t.portion().is_some() || feast::eats(t.kind))),
        Target::Pet(_) => true,
        Target::Man(id) => y.men.iter().any(|m| m.id == id && m.alive()),
        Target::Gift(_) => false,
    }
}

/// Who carried food (or a carried someone) would be fed to if let go of now (Alt held):
/// whoever would eat it whose mouth is nearest, if it's held up to them.
pub fn feed_candidate(y: &Win, t: Target, sc: f32) -> Option<Snap> {
    if !edible(y, t) {
        return None;
    }
    let food = match t {
        Target::Thing(id) => y.things.iter().find(|t| t.id == id),
        _ => None,
    };
    // someone's as big as they are: anywhere on them will do
    let whole = rect(y, t, sc)?;
    let creature = food.is_none_or(|f| feast::eats(f.kind));
    let at = food.map_or(((whole[0] + whole[2]) * 0.5, (whole[1] + whole[3]) * 0.5), |f| middle(f, sc));
    let things = y.things.iter().filter(|o| Target::Thing(o.id) != t && food.map_or(o.can_eat(), |f| if f.portion().is_some() { o.would_eat(f.kind) } else { o.can_eat() })).map(|o| Target::Thing(o.id));
    let pets = y.pets.iter().filter(|p| Target::Pet(p.id) != t && p.would_eat()).map(|p| Target::Pet(p.id));
    let men = y.men.iter().filter(|m| Target::Man(m.id) != t && m.would_eat()).map(|m| Target::Man(m.id));
    things
        .chain(pets)
        .chain(men)
        .filter(|&h| shown(y, h) && !rides_on(y, h, t))
        .filter_map(|h| {
            let (mx, my) = mouth_of(y, h, sc)?;
            let d = (mx - at.0).hypot(my - at.1);
            let r = visible_bounds(y, h, rect(y, h, sc)?);
            let pad = 8.0 * sc;
            let over = at.0 > r[0] - pad && at.0 < r[2] + pad && at.1 > r[1] - pad && at.1 < r[3] + pad;
            let mouthed = creature && mx > whole[0] && mx < whole[2] && my > whole[1] && my < whole[3];
            (over || mouthed || d < 36.0 * sc).then_some((h, (mx, my), d))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(h, at, _)| Snap { to: id_of(h), kind: kind_of(h), spot: FEED, at })
}

/// Where someone's mouth is on screen.
fn mouth_of(y: &Win, t: Target, sc: f32) -> Option<(f32, f32)> {
    let at = match t {
        Target::Thing(id) => y.things.iter().find(|t| t.id == id)?.mouth(sc, y.t)?,
        Target::Pet(id) => {
            let p = y.pets.iter().find(|p| p.id == id)?;
            let (root, pose) = pet_root(y, p, sc);
            let m = root.then(&feast::pet_mouth(p.breed, &pose).0);
            (m.x, m.y)
        }
        Target::Man(id) => {
            let m = y.men.iter().find(|m| m.id == id)?;
            part_frame(y, t, HEAD, sc)?.apply(0.0, m.r[2] * 0.42)
        }
        Target::Gift(_) => return None,
    };
    Some(attachment_transform(y, t).map_or(at, |xf| xf.apply(at.0, at.1)))
}

/// Food put back where some was pulled off: once it has shrunk into place it's just
/// part of the thing again (if it's what was there).
fn settle_food(y: &mut Win, sc: f32) -> bool {
    let done: Vec<(u32, u32, u8)> = y
        .things
        .iter()
        .filter(|t| !t.held)
        .filter_map(|t| {
            let m = t.on?;
            let bit = slot(m.spot)?;
            let h = y.things.iter().find(|h| h.id == m.to)?;
            let part = feast::empty(h.kind, h.seed, h.taken, h.filled).into_iter().find(|p| p.bit == bit)?;
            let k = fit(y, Target::Thing(t.id), Target::Thing(h.id), m.spot, sc);
            (part.is(t.kind, t.seed) && (t.place.k / k - 1.0).abs() < 0.04).then_some((t.id, h.id, bit))
        })
        .collect();
    for &(id, host, bit) in &done {
        y.things.retain(|t| t.id != id);
        if let Some(h) = y.things.iter_mut().find(|h| h.id == host) {
            h.taken &= !(1 << bit);
        }
    }
    !done.is_empty()
}

/// Where carried `t` would go if let go of now, if anywhere: the string of lights if
/// it's held up to it, else (only while `stack`ing: Ctrl held) whatever its feet are
/// over, the top of a pile first. Not down at the foot of something, so things can
/// still be put down beside each other.
pub fn candidate(y: &Win, t: Target, sc: f32, stack: bool) -> Option<Snap> {
    let f = feet(y, t)?;
    // the string of lights along the top
    let g = if perches(t, y) { (0.0, 0.0) } else { grip(y, t, sc)?.0 };
    let hook = (f.0 + g.0, f.1 + g.1);
    let wire = wire_at(&y.play, hook.0, sc);
    let near = hook.1 - (wire.1 + if perches(t, y) { 0.0 } else { HOOK * sc });
    if near.abs() < 40.0 * sc {
        if perches(t, y) {
            return Some(Snap { to: 0, kind: ON_LIGHTS, spot: SIT, at: (hook.0, wire.1) });
        }
        // put over a bulb, it hangs in that bulb's place
        let p = &y.play;
        let (top0, top1) = (p.origin.1 - 2.0, p.origin.1 + p.size.1 * 0.5);
        if let Some((_, _, h, _)) = crate::physics::bulb_under(p.origin.0 + hook.0, p.origin.1 + hook.1, top0, top1, 5.0 * sc) {
            return Some(Snap { to: 0, kind: ON_LIGHTS, spot: HANG, at: (h.0 - p.origin.0, h.1 - p.origin.1) });
        }
        return Some(Snap { to: 0, kind: ON_LIGHTS, spot: HANG, at: (hook.0, wire.1) });
    }
    if !stack {
        return None;
    }
    // food, over something that's had some pulled off it: back in its place
    let back = y
        .things
        .iter()
        .map(|o| Target::Thing(o.id))
        .filter(|&h| h != t && !held(y, h) && shown(y, h) && !rides_on(y, h, t))
        .filter_map(|h| {
            let (_, at, d) = vacancy(y, h, t, sc)?;
            let Target::Thing(id) = t else { return None };
            let m = middle(y.things.iter().find(|o| o.id == id)?, sc);
            let r = visible_bounds(y, h, rect(y, h, sc)?);
            let pad = 8.0 * sc;
            let over = m.0 > r[0] - pad && m.0 < r[2] + pad && m.1 > r[1] - pad && m.1 < r[3] + pad;
            (over || d < 24.0 * sc).then_some((h, at, d))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2));
    if let Some((h, at, _)) = back {
        return Some(Snap { to: id_of(h), kind: ON_THING, spot: SLOT, at });
    }
    let hosts = y
        .things
        .iter()
        .map(|o| Target::Thing(o.id))
        .chain(y.pets.iter().map(|p| Target::Pet(p.id)))
        .chain(y.men.iter().filter(|m| m.alive() && m.born >= 1.0).map(|m| Target::Man(m.id)))
        .chain(y.gifts.iter().filter(|g| g.state == GState::Land).map(|g| Target::Gift(g.id)));
    let mut best: Option<(u8, f32, Target)> = None;
    for h in hosts {
        if held(y, h) || !shown(y, h) || rides_on(y, h, t) {
            continue;
        }
        let Some(r) = rect(y, h, sc) else { continue };
        let r = visible_bounds(y, h, r);
        let pad = 6.0 * sc;
        let foot_of = r[3] - ((r[3] - r[1]) * 0.12).max(5.0 * sc);
        if f.0 < r[0] - pad || f.0 > r[2] + pad || f.1 < r[1] - pad || f.1 > foot_of {
            continue;
        }
        if !inside_tree(y, h, f, sc, 8.0) {
            continue;
        }
        let depth = pile_of(y, h).0;
        let area = (r[2] - r[0]) * (r[3] - r[1]);
        // the top of a pile, else the smallest (what it's most plainly on)
        if best.is_none_or(|b| depth > b.0 || (depth == b.0 && area < b.1)) {
            best = Some((depth, area, h));
        }
    }
    let (_, _, h) = best?;
    Some(Snap { to: id_of(h), kind: kind_of(h), spot: FREE, at: f })
}

#[test]
fn ctrl_hover_restores_the_whole_tree_stack() {
    let mut y = Win::new();
    let mut rng = Rng(5);
    let mut tree = Thing::new(1, Deco::Tree, 1, 500.0);
    tree.y = 900.0;
    let tick = |tree: &mut Thing, dt| tree.grow_tree(Some(0.75), 1600.0, 1000.0, 1.0, dt);
    tick(&mut tree, 3.0);
    let full = tree.unit(1.0);
    y.things.push(tree);
    for id in [2, 3] {
        let mut child = Thing::new(id, Deco::CandyCane, id, 0.0);
        child.on = Some(Mount { to: id - 1, kind: ON_THING, spot: FREE, dx: 0.0, dy: -20.0, to2: 0 });
        y.things.push(child);
    }
    y.things[0].toggle_tree();
    for dt in [0.05, 3.0] {
        tick(&mut y.things[0], dt);
        place_mounts(&mut y, 1.0, &mut rng);
        let ratio = y.things[0].unit(1.0) / full;
        assert!(ratio < 1.0);
        for id in [2, 3] {
            let t = Target::Thing(id);
            let xf = attachment_transform(&y, t).unwrap();
            assert!((xf.unit() - ratio).abs() < 0.001);
            let r = rect(&y, t, 1.0).unwrap();
            let small = visible_bounds(&y, t, r);
            assert!((small[2] - small[0] - (r[2] - r[0]) * ratio).abs() < 0.001);
        }
        assert!((y.things[1].y - y.things[2].y - 20.0 * decor::UNIT * ratio).abs() < 0.001);
    }
    let tree = &mut y.things[0];
    tree.update_tree_hover(false, true, 0.01);
    tick(tree, 3.0);
    assert!(!tree.large_tree());
    tree.update_tree_hover(true, true, 0.01);
    tick(tree, 3.0);
    assert!((tree.unit(1.0) - full).abs() < 0.001);
    assert!(attachment_transform(&y, Target::Thing(3)).is_none());
    let tree = &mut y.things[0];
    tree.update_tree_hover(false, false, 2.5);
    tree.update_tree_hover(true, false, 0.1);
    tree.update_tree_hover(false, true, 2.9);
    tick(tree, 1.0);
    assert!(tree.large_tree());
    tree.update_tree_hover(false, true, 0.2);
    tick(tree, 3.0);
    assert!(!tree.large_tree());
    tree.toggle_tree();
    tree.update_tree_hover(false, false, 5.0);
    tick(tree, 3.0);
    assert!(tree.large_tree());
}

#[test]
fn tree_click_temporarily_collapses_and_recovers_the_selected_size() {
    let mut tree = Thing::new(1, Deco::Tree, 1, 100.0);
    let tick = |tree: &mut Thing, dt| {
        tree.grow_tree(Some(0.8), 1920.0, 1080.0, 1.0, dt);
        tree.unit(1.0) * 74.0
    };
    let small = tree.unit(1.0) * 74.0;
    let big = tick(&mut tree, 3.0);
    assert!((big - 864.0).abs() < 0.01);
    tree.toggle_tree();
    assert!((small..big).contains(&tick(&mut tree, 0.05)));
    assert!((tick(&mut tree, 3.0) - small).abs() < 0.01);
    tree.toggle_tree();
    assert!((small..big).contains(&tick(&mut tree, 0.05)));
    assert!((tick(&mut tree, 3.0) - big).abs() < 0.01);
}

#[test]
fn big_tree_branches_follow_resize_and_leave_corners_clear() {
    let mut y = Win::new();
    let mut rng = Rng(17);
    let mut tree = Thing::new(1, Deco::Tree, 1, 30.0);
    tree.y = 1000.0;
    tree.grow_tree(Some(2.0 / 3.0), 1920.0, 1080.0, 1.5, 2.0);
    assert!((tree.unit(1.5) * 74.0 - 720.0).abs() < 0.01);
    assert!(tree.drag_margin(1.5) < tree.unit(1.5) * 27.0);
    assert!(tree.x < tree.unit(1.5) * 27.0);
    tree.x = 500.0;
    let branch = tree.xf(1.5, (tree.x, tree.y)).apply(12.0, -37.0);
    let corner = (tree.x + 180.0, 410.0);
    y.things.push(tree);
    assert!(pick_layer(&y, corner, 1.5).is_none());
    assert!(pick_layer(&y, branch, 1.5).is_some());
    let mut child = Thing::new(2, Deco::CandyCane, 1, branch.0);
    child.y = branch.1;
    y.things.push(child);
    let target = Target::Thing(2);
    assert!(candidate(&y, target, 1.5, false).is_none());
    let snap = candidate(&y, target, 1.5, true).unwrap();
    assert_eq!(snap.to, 1);
    attach(&mut y, target, snap, &mut rng, &[hex(0xff0000)], 1.5);
    for big in [None, Some(0.25), Some(0.9)] {
        let tree = &mut y.things[0];
        tree.grow_tree(big, 720.0, 1600.0, 1.0, 2.0);
        assert!(tree.unit(1.0) * 54.0 <= 720.0);
        let expected = tree.xf(1.0, (tree.x, tree.y)).apply(12.0, -37.0);
        place_mounts(&mut y, 1.0, &mut rng);
        let pos = feet(&y, target).unwrap();
        assert!((pos.0 - expected.0).hypot(pos.1 - expected.1) < 0.01);
    }
}

/// The colour of all that says food's about to be fed to someone (Alt), as against the
/// gold of putting things on things (Ctrl).
pub const FEED_PINK: u32 = 0xff7fb0;

/// Would what's being carried be fed to someone if let go of now?
pub fn feeding(y: &Win) -> bool {
    y.play.snap.is_some_and(|s| s.spot == FEED)
}

/// What the thing being carried would go onto, to outline it.
pub fn outlined(y: &Win) -> Option<Target> {
    let s = y.play.snap.or(y.play.demo_snap)?;
    host_of(&Mount { to: s.to, kind: s.kind, spot: FREE, dx: 0.0, dy: 0.0, to2: 0 }).filter(|_| s.kind != ON_LIGHTS)
}

/// Put `t` where `s` says: it stays just where it is on whatever it went on (or hangs
/// from the lights), with a little sparkle, and whatever it went on reacts.
pub fn attach(y: &mut Win, t: Target, s: Snap, rng: &mut Rng, pal: &[Rgba], sc: f32) {
    // a carrot for a snowman without a nose
    if let (Target::Thing(id), ON_MAN) = (t, s.kind) {
        if y.things.iter().any(|t| t.id == id && t.kind == Deco::Carrot) {
            if let Some(m) = y.men.iter_mut().find(|m| m.id == s.to && m.parts.nose > 1) {
                m.parts.nose = snowman::Parts::random(m.parts.seed).nose;
                m.pop.kick(-150.0 * sc);
                m.wave_for = 1.4;
                let head = m.head();
                y.things.retain(|t| t.id != id);
                sparkle(&mut y.bits, rng, head.0, head.1, 9, 10.0 * sc, pal, sc);
                y.play.mark(Target::Man(s.to), Mark::Heart);
                return;
            }
        }
    }
    let mount = if s.kind == ON_LIGHTS {
        let w = y.play.size.0.max(1.0);
        Mount { to: 0, kind: ON_LIGHTS, spot: s.spot, dx: s.at.0 / w, dy: 0.0, to2: 0 }
    } else {
        let Some(host) = host_of(&Mount { to: s.to, kind: s.kind, spot: FREE, dx: 0.0, dy: 0.0, to2: 0 }) else { return };
        let Some(f) = feet(y, t) else { return };
        let empty = vacancy(y, host, t, sc).filter(|_| s.spot == SLOT).map(|v| v.0);
        let part = empty.map_or_else(|| part_at(y, host, t, f, sc), |p| SLOT + p.bit);
        let Some(fr) = part_frame(y, host, part, sc) else { return };
        let (mut dx, mut dy) = inverse(&fr).apply(f.0, f.1);
        if let (Some(p), Target::Thing(id)) = (empty, t) {
            // its middle just where the old one's was
            let Some(food) = y.things.iter().find(|t| t.id == id).map(|t| t.kind) else { return };
            (dx, dy) = (p.x, p.y + food.size().1 * 0.5 * p.scale(food));
        }
        // a hat goes on properly: on the crown, pulled down a little
        if part == HEAD && matches!(t, Target::Thing(id) if y.things.iter().any(|o| o.id == id && is_hat(o.kind))) {
            let r = head_size(y, host);
            (dx, dy) = (0.0, -r * 0.55);
        }
        let turned = empty.is_none() && facing(y, t) * facing_and_turn(&fr).0 < 0.0;
        Mount { to: s.to, kind: s.kind, spot: part, dx, dy, to2: turned as u32 }
    };
    match t {
        Target::Thing(id) => {
            if let Some(th) = y.things.iter_mut().find(|th| th.id == id) {
                th.held = false;
                th.on = Some(mount);
                th.vx = 0.0;
                th.place.k = 1.0;
                th.squash(-5.0);
                th.wob.kick(1.0);
            }
        }
        Target::Pet(id) => {
            if let Some(p) = y.pets.iter_mut().find(|p| p.id == id) {
                p.held = false;
                p.on = Some(mount);
                p.vx = 0.0;
                p.state = PState::Idle;
                p.happy = 1.0;
            }
        }
        Target::Man(id) => {
            if let Some(m) = y.men.iter_mut().find(|m| m.id == id) {
                m.held = false;
                m.on = Some(mount);
                m.air = false;
                m.vy = 0.0;
                m.pop.kick(-120.0 * sc);
                m.wave_for = 1.2;
            }
        }
        Target::Gift(id) => {
            if let Some(g) = y.gifts.iter_mut().find(|g| g.id == id) {
                g.held = false;
                g.on = Some(mount);
                g.state = GState::Land;
                g.placed = true;
                g.vx = 0.0;
                g.vy = 0.0;
                g.sink = Spring { x: 0.0, v: 60.0 * sc };
            }
        }
    }
    sparkle(&mut y.bits, rng, s.at.0, s.at.1 - 4.0 * sc, 9, 10.0 * sc, pal, sc);
    // what it went on notices
    match s.kind {
        ON_THING => {
            if let Some(h) = y.things.iter_mut().find(|h| h.id == s.to) {
                h.wob.kick(0.7);
                h.squash(-4.0);
            }
        }
        ON_PET => {
            if let Some(p) = y.pets.iter_mut().find(|p| p.id == s.to) {
                p.hop.v = -110.0 * sc * p.size();
                p.happy = 1.0;
            }
            y.play.mark(Target::Pet(s.to), Mark::Heart);
        }
        ON_MAN => {
            if let Some(m) = y.men.iter_mut().find(|m| m.id == s.to) {
                m.pop.kick(-150.0 * sc);
                m.cross_for = 1.0;
            }
            y.play.mark(Target::Man(s.to), Mark::Note);
        }
        ON_GIFT => {
            if let Some(g) = y.gifts.iter_mut().find(|g| g.id == s.to) {
                g.sink.kick(90.0 * sc);
            }
        }
        _ => {
            // onto the string: it swings from where it was caught
            let v = y.cv.0;
            let sw = y.play.swing(t);
            sw.ang.v += (-v / (300.0 * sc)).clamp(-3.0, 3.0) + 1.0;
        }
    }
}

/// Note which things have food put where some was pulled off, and keep that food just
/// there (a pile of gumdrops shifts about as it's picked from).
fn keep_food_places(y: &mut Win) {
    if !y.things.iter().any(|t| t.taken != 0) {
        return;
    }
    let put: Vec<(u32, u32, u8, Deco)> = y.things.iter().filter(|t| !t.held).filter_map(|t| t.on.filter(|m| m.kind == ON_THING).and_then(|m| Some((t.id, m.to, slot(m.spot)?, t.kind)))).collect();
    for h in y.things.iter_mut() {
        h.filled = put.iter().filter(|p| p.1 == h.id).fold(0, |f, p| f | 1 << p.2) & h.taken;
    }
    for (id, host, bit, food) in put {
        let Some(part) = y.things.iter().find(|h| h.id == host).and_then(|h| feast::empty(h.kind, h.seed, h.taken, h.filled).into_iter().find(|p| p.bit == bit)) else { continue };
        if let Some(m) = y.things.iter_mut().find(|t| t.id == id).and_then(|t| t.on.as_mut()) {
            (m.dx, m.dy) = (part.x, part.y + food.size().1 * 0.5 * part.scale(food));
        }
    }
}

/// Keep everything that sits on something (or hangs) where it belongs, piles from the
/// bottom up; whatever has lost what it sat on drops to the snow.
fn place_mounts(y: &mut Win, sc: f32, rng: &mut Rng) {
    // Avoid retracing every stack for bounds, poses and drawing when all
    // the decorations are at their normal size.
    y.play.scaling_attachments = y.things.iter().any(|t| t.branch_scale < 1.0);
    keep_food_places(y);
    let mounted: Vec<(Target, Mount)> = y
        .things
        .iter()
        .filter(|t| !t.held)
        .filter_map(|t| t.on.map(|m| (Target::Thing(t.id), m)))
        .chain(y.pets.iter().filter(|p| !p.held).filter_map(|p| p.on.map(|m| (Target::Pet(p.id), m))))
        .chain(y.men.iter().filter(|m| !m.held).filter_map(|m| m.on.map(|o| (Target::Man(m.id), o))))
        .chain(y.gifts.iter().filter(|g| !g.held).filter_map(|g| g.on.map(|m| (Target::Gift(g.id), m))))
        .collect();
    let mut order: Vec<(u8, Target, Mount)> = mounted.into_iter().map(|(t, m)| (pile_of(y, t).0, t, m)).collect();
    order.sort_by_key(|o| o.0);
    for (_, t, on) in order {
        let spot = if on.kind == ON_LIGHTS {
            hang(y, t, on, sc, rng).map(|h| (h.at, h.rot, None, h.kick))
        } else {
            // wherever the part of what it's on is (even while that's being carried)
            host_of(&on).filter(|&h| h != t).and_then(|h| Some((h, part_frame(y, h, on.spot, sc)?))).map(|(h, fr)| {
                let (flip, turn) = facing_and_turn(&fr);
                let face = flip * if on.to2 == 1 { -1.0 } else { 1.0 };
                let k = fit(y, t, h, on.spot, sc);
                let feet = match hold_point(y, t, sc, k).filter(|_| matches!(on.spot, HAND | HAND2)) {
                    // held: where you'd hold it is in the hand, upright as the body is
                    Some(g) => {
                        let (s, c) = turn.sin_cos();
                        let scale = attachment_transform(y, t).map_or(1.0, |xf| xf.a);
                        let g = (g.0 * face * scale, g.1 * scale);
                        (fr.x - (g.0 * c - g.1 * s), fr.y - (g.0 * s + g.1 * c))
                    }
                    None => fr.apply(on.dx, on.dy),
                };
                (feet, turn, Some(face), -k)
            })
        };
        match spot {
            // (a negative kick carries how big it's drawn there)
            Some((at, rot, turn, kick)) => put(y, t, at, rot, turn, kick),
            None => drop_off(y, t, sc),
        }
    }
    let gone: Vec<Target> = y.play.swings.iter().map(|s| s.on).filter(|&t| !mount_of(y, t).is_some_and(|m| m.kind == ON_LIGHTS && m.spot == HANG)).collect();
    y.play.swings.retain(|s| !gone.contains(&s.on));
}

/// A frame of just the stacking.
#[cfg(test)]
pub fn settle_for_test(y: &mut Win, rng: &mut Rng) {
    settle_at(y, 1.0, rng);
}
#[cfg(test)]
pub fn settle_at(y: &mut Win, sc: f32, rng: &mut Rng) {
    y.play.dt = 0.03;
    place_mounts(y, sc, rng);
    settle_food(y, sc);
}

/// Put something at `at` (its feet), tipped `rot`, facing `turn` if that's given.
fn put(y: &mut Win, t: Target, at: (f32, f32), rot: f32, turn: Option<f32>, kick: f32) {
    let dt = y.play.dt;
    match t {
        Target::Thing(id) => {
            if let Some(th) = y.things.iter_mut().find(|th| th.id == id) {
                // it turns round with what it's on (a hat with the head it's on)
                let flip = match turn {
                    Some(f) => {
                        if th.kind.moves() {
                            th.dir = f;
                        }
                        f
                    }
                    None if th.kind.moves() => th.dir.signum(),
                    None => 1.0,
                };
                let k = if kick < 0.0 { -kick } else { 1.0 };
                th.place.k += (k - th.place.k) * (1.0 - (-dt * 12.0).exp());
                th.place = decor::Place { rot, flip, ..th.place };
                th.x = at.0;
                th.y = at.1;
                th.dangle = kick.max(0.0);
            }
        }
        Target::Pet(id) => {
            if let Some(p) = y.pets.iter_mut().find(|p| p.id == id) {
                p.x = at.0;
                p.y = at.1;
                p.rot = rot;
                if let Some(f) = turn {
                    p.dir = f;
                }
                if kick > 0.0 {
                    p.phase += dt * (0.6 + 1.6 * kick);
                }
            }
        }
        Target::Man(id) => {
            if let Some(m) = y.men.iter_mut().find(|m| m.id == id) {
                m.x = at.0;
                m.y = at.1;
                m.lean.x = rot;
                m.lean.v = 0.0;
                if kick > 0.3 {
                    m.wave_for = m.wave_for.max(0.25);
                }
            }
        }
        Target::Gift(id) => {
            if let Some(g) = y.gifts.iter_mut().find(|g| g.id == id) {
                g.x = at.0;
                g.y = at.1 - g.sink.x;
                g.rot = rot;
                g.settle = 0.0;
            }
        }
    }
}

/// What it sat on has gone: down it comes.
fn drop_off(y: &mut Win, t: Target, sc: f32) {
    match t {
        Target::Thing(id) => {
            if let Some(th) = y.things.iter_mut().find(|th| th.id == id) {
                unmount(th);
                th.drop_from_hand(0.0, -60.0 * sc);
            }
        }
        Target::Pet(id) => {
            if let Some(p) = y.pets.iter_mut().find(|p| p.id == id) {
                p.on = None;
                p.feet.launch(&mut p.vx, 0.0, -60.0 * sc);
            }
        }
        Target::Man(id) => {
            if let Some(m) = y.men.iter_mut().find(|m| m.id == id) {
                m.on = None;
                m.air = true;
                m.vy = 0.0;
            }
        }
        Target::Gift(id) => {
            if let Some(g) = y.gifts.iter_mut().find(|g| g.id == id) {
                g.on = None;
                g.state = GState::Fall;
                g.vy = 0.0;
                g.vrot = 0.0;
            }
        }
    }
}

// ---- marks over heads ---------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    Heart,
    Note,
}

struct Emote {
    mark: Mark,
    on: Target,
    /// sideways from the head, so two at once don't overlap
    off: f32,
    age: f32,
}

const MARK_LIFE: f32 = 1.5;

#[derive(Default)]
pub struct Play {
    scaling_attachments: bool,
    /// where the thing being carried would go if let go of now
    pub snap: Option<Snap>,
    marks: Vec<Emote>,
    swings: Vec<Swing>,
    /// this window, on screen: its top left corner and size (px)
    origin: (f32, f32),
    size: (f32, f32),
    /// this frame's step, s
    dt: f32,
    stage: Option<Stage>,
    /// a pretend drag (the stage)
    demo: Option<Demo>,
    demo_snap: Option<Snap>,
}

impl Play {
    /// Put a mark over someone's head.
    pub fn mark(&mut self, on: Target, mark: Mark) {
        if self.marks.iter().any(|e| e.on == on && e.mark == mark && e.age < 0.5) {
            return;
        }
        let n = self.marks.iter().filter(|e| e.on == on).count() as f32;
        self.marks.push(Emote { mark, on, off: n * 9.0, age: 0.0 });
    }
    fn swing(&mut self, on: Target) -> &mut Swing {
        if let Some(i) = self.swings.iter().position(|s| s.on == on) {
            return &mut self.swings[i];
        }
        self.swings.push(Swing {
            on,
            ang: Spring::default(),
            mode: REST,
            timer: 1.5,
            in_mode: 0.0,
            last: (f32::NAN, f32::NAN),
            vel: (0.0, 0.0),
            anchor: (f32::NAN, 0.0),
            end: (0.0, 0.0),
        });
        self.swings.last_mut().unwrap()
    }
    /// One of the stage's cast (dev), not part of the real yard.
    pub fn staged(&self, t: Target) -> bool {
        self.stage.as_ref().is_some_and(|s| s.cast.contains(&t))
    }
    /// The stage is playing: only its cast is out.
    pub fn stage_on(&self) -> bool {
        self.stage.is_some()
    }
}

/// The top of someone's head (where a mark goes), on screen.
fn top_of(y: &Win, t: Target, sc: f32) -> Option<(f32, f32)> {
    let r = rect(y, t, sc)?;
    Some(((r[0] + r[2]) * 0.5, r[1]))
}

// ---- each frame -----------------------------------------------------------------------

pub fn step(sh: &mut Shared, y: &mut Win, pile: &mut Pile, _puffs: &mut Vec<Puff>, rng: &mut Rng, c: &Ctx, lively: &mut bool) {
    y.play.dt = c.dt;
    y.play.origin = (c.origin.0 as f32, c.origin.1 as f32);
    y.play.size = (c.w, c.h);
    if y.play.stage.is_some() {
        stage_step(sh, y, pile, rng, c);
        *lively = true;
    }
    if settle_food(y, c.sc) {
        sh.save_due = true;
        *lively = true;
    }
    // food shrinking into place, or on its way out of one
    *lively |= y.things.iter().any(|t| t.on.is_some_and(|m| slot(m.spot).is_some()) && t.squash_moving());
    let mounted = y.things.iter().any(|t| t.on.is_some()) || y.men.iter().any(|m| m.on.is_some()) || y.pets.iter().any(|p| p.on.is_some()) || y.gifts.iter().any(|g| g.on.is_some());
    if mounted {
        place_mounts(y, c.sc, rng);
        // something in a pile being carried, or swinging, or kicking
        if y.drag.is_some() || y.play.swings.iter().any(|s| s.mode != REST || s.ang.x.abs() > 0.004 || s.ang.v.abs() > 0.02) {
            *lively = true;
        }
    } else {
        y.play.scaling_attachments = false;
    }
    mark_bulbs(y);
    for e in &mut y.play.marks {
        e.age += c.dt;
    }
    y.play.marks.retain(|e| e.age < MARK_LIFE);
    if !y.play.marks.is_empty() || y.play.snap.is_some() || y.play.demo.is_some() {
        *lively = true;
    }
}

/// Tell the lights which bulb would be put in place of (outlined) and which have
/// something hanging in their place (hidden till it's taken down).
fn mark_bulbs(y: &Win) {
    let p = &y.play;
    let (top0, top1) = (p.origin.1 - 2.0, p.origin.1 + p.size.1 * 0.5);
    let bulb = |x: f32| crate::physics::bulb_at(p.origin.0 + x, top0, top1);
    let outlined = p.snap.iter().chain(p.demo_snap.iter()).find(|s| s.kind == ON_LIGHTS && s.spot == HANG).and_then(|s| bulb(s.at.0));
    let w = p.size.0.max(1.0);
    let hung = y
        .things
        .iter()
        .filter(|t| !t.held)
        .filter_map(|t| t.on)
        .chain(y.pets.iter().filter(|q| !q.held).filter_map(|q| q.on))
        .chain(y.men.iter().filter(|m| !m.held).filter_map(|m| m.on))
        .chain(y.gifts.iter().filter(|g| !g.held).filter_map(|g| g.on));
    let mut hidden: Vec<(isize, usize)> = hung.filter(|m| m.kind == ON_LIGHTS && m.spot == HANG).filter_map(|m| bulb(m.dx * w)).collect();
    hidden.sort();
    hidden.dedup();
    crate::physics::mark_bulbs(outlined, hidden);
}

// ---- drawing ---------------------------------------------------------------------------

/// The fingers of whatever holds `what` drawn over it, so it's held, not stuck on.
pub fn draw_grip(ink: &mut Ink, gpu: &Gpu, y: &Win, what: Target, sc: f32, line: f32, shift: (f32, f32)) {
    let Some(on) = mount_of(y, what).filter(|m| matches!(m.spot, HAND | HAND2)) else { return };
    let Some(host) = host_of(&on) else { return };
    if !shown(y, host) {
        return;
    }
    let Some(fr) = part_frame(y, host, on.spot, sc) else { return };
    let fr = at(shift.0, shift.1).then(&fr);
    let skin = hex(decor::SKIN);
    match host {
        Target::Thing(id) => {
            let Some(th) = y.things.iter().find(|t| t.id == id) else { return };
            ink.begin(fr, hex(0x24170f), line, 1.0);
            match th.kind {
                Deco::Elf => ink.circle(0.0, 0.0, 1.6, skin),
                Deco::Santa => {
                    ink.rect(-2.6, -3.2, 5.2, 2.0, 0.8, hex(0xfbfaf6));
                    ink.circle(0.0, 0.0, 2.3, hex(0x17171c));
                }
                Deco::Yeti => ink.ell(0.0, 0.0, 4.0, 3.3, hex(0xf1f5fb)),
                Deco::Grinch => ink.circle(0.0, 0.0, 1.4, hex(0x86b33c)),
                Deco::Nutcracker => ink.circle(0.0, 0.4, 1.5, skin),
                Deco::Gingerbread => ink.circle(0.0, 0.0, 2.3, hex(0xb8743c)),
                Deco::Angel => ink.circle(0.0, 0.0, 1.5, skin),
                Deco::Penguin => ink.ell(0.0, 0.0, 1.6, 2.2, hex(0x1d2129)),
                Deco::Teddy => {
                    let fur = hex(crate::trinkets::pick(&th.pose(sc, y.t), &crate::trinkets::TEDDY_FUR));
                    ink.ell(0.0, 0.0, 2.6, 2.8, fur);
                }
                _ => return,
            }
            ink.flush(gpu);
        }
        Target::Man(_) => {
            // twiggy fingers curled round it
            let r = y.men.iter().find(|m| Target::Man(m.id) == host).map_or(10.0, |m| m.r[1]);
            let w = (r * 0.11).max(1.2);
            ink.begin(fr, hex(0x24170f), line * 0.6, 1.0);
            let side = if on.spot == HAND2 { 1.0 } else { -1.0 };
            let twig = hex(0x5b3a24);
            ink.line(-side * r * 0.22, -r * 0.05, side * r * 0.12, -r * 0.16, w, twig);
            ink.line(-side * r * 0.22, r * 0.12, side * r * 0.14, r * 0.04, w * 0.9, twig);
            ink.flush(gpu);
        }
        _ => {}
    }
}

/// The little gold hooks things hang from the lights by.
pub fn draw_hooks(ink: &mut Ink, gpu: &Gpu, y: &Win, sc: f32) {
    let hooks: Vec<&Swing> = y.play.swings.iter().filter(|s| !s.anchor.0.is_nan() && shown(y, s.on) && !held(y, s.on)).collect();
    if hooks.is_empty() {
        return;
    }
    ink.begin(Xf::ID, hex(0x24170f), 1.25 * sc, 1.0);
    let gold = hex(0xd9b44a);
    for s in hooks {
        let (a, e) = (s.anchor, s.end);
        let arc: Vec<(f32, f32)> = (0..=8)
            .map(|i| {
                let t = PI * (i as f32 / 8.0);
                (a.0 + t.cos() * 2.0 * sc, a.1 + 0.6 * sc - t.sin() * 2.2 * sc)
            })
            .collect();
        ink.path(&arc, 1.1 * sc, gold);
        ink.line(a.0 + 2.0 * sc, a.1 + 0.6 * sc, e.0, e.1, 1.1 * sc, gold);
    }
    ink.flush(gpu);
}

/// A mark's shape at (x, y), `r` across.
fn draw_mark(ink: &mut Ink, m: Mark, x: f32, y: f32, r: f32, a: f32) {
    let outline = alpha(hex(0x24170f), a);
    match m {
        Mark::Heart => {
            let heart = |ink: &mut Ink, s: f32, col: Rgba| {
                ink.circle(x - 0.5 * r * s, y - 0.25 * r * s, 0.58 * r * s, col);
                ink.circle(x + 0.5 * r * s, y - 0.25 * r * s, 0.58 * r * s, col);
                ink.poly(&[(x - 1.04 * r * s, y - 0.05 * r * s), (x + 1.04 * r * s, y - 0.05 * r * s), (x, y + 1.05 * r * s)], col);
            };
            heart(ink, 1.22, outline);
            heart(ink, 1.0, alpha(hex(0xe2405c), a));
            ink.circle(x - 0.55 * r, y - 0.42 * r, 0.18 * r, alpha(hex(0xffc4cf), a));
        }
        Mark::Note => {
            let note = |ink: &mut Ink, grow: f32, col: Rgba| {
                ink.ell_rot(x - 0.3 * r, y + 0.55 * r, 0.42 * r + grow, 0.3 * r + grow, -0.4, col);
                ink.line(x + 0.08 * r, y + 0.5 * r, x + 0.08 * r, y - 0.85 * r, 0.16 * r + grow * 2.0, col);
                ink.poly(&[(x - grow, y - 0.9 * r - grow), (x + 0.75 * r + grow, y - 0.45 * r), (x + 0.6 * r + grow, y - 0.2 * r + grow), (x - grow, y - 0.55 * r + grow)], col);
            };
            note(ink, 0.16 * r, outline);
            note(ink, 0.0, alpha(hex(0xfff3c8), a));
        }
    }
}

/// Marks over heads, where a carried thing would go, and the stage's caption.
pub fn draw_front(ink: &mut Ink, gpu: &Gpu, y: &Win, c: &Ctx, _pal: &[Rgba]) {
    let sc = c.sc;
    let p = &y.play;
    let snaps: Vec<Snap> = p.snap.iter().chain(p.demo_snap.iter()).copied().collect();
    if p.marks.is_empty() && snaps.is_empty() && p.stage.is_none() {
        return;
    }
    ink.begin(Xf::ID, hex(0x24170f), 1.25 * sc, 1.0);
    // where it would go: a soft glow, pulsing (a ring around it on the lights)
    let (top0, top1) = (p.origin.1 - 2.0, p.origin.1 + p.size.1 * 0.5);
    for s in snaps.iter().filter(|s| s.kind == ON_LIGHTS && !(s.spot == HANG && crate::physics::bulb_at(p.origin.0 + s.at.0, top0, top1).is_some())) {
        let pulse = 0.5 + 0.5 * (y.t * 7.0).sin();
        let gold = hex(0xffe08a);
        ink.glow(s.at.0, s.at.1, 22.0 * sc, gold, 0.5 + 0.25 * pulse);
        let wire = s.kind == ON_LIGHTS;
        let r = (if wire { 6.0 } else { 9.0 } + 2.0 * pulse) * sc;
        let ring: Vec<(f32, f32)> = (0..=24)
            .map(|i| {
                let a = i as f32 / 24.0 * TAU;
                (s.at.0 + a.cos() * r, s.at.1 + a.sin() * r * if wire { 1.0 } else { 0.45 })
            })
            .collect();
        ink.path(&ring, 1.6 * sc, alpha(gold, 0.95));
    }
    // the head or hand it would go on, lit up
    let carried = y.drag.as_ref().map(|d| d.target).or(p.demo.as_ref().map(|d| d.what));
    for s in snaps.iter().filter(|s| s.kind != ON_LIGHTS) {
        let (Some(child), Some(host)) = (carried, host_of(&Mount { to: s.to, kind: s.kind, spot: FREE, dx: 0.0, dy: 0.0, to2: 0 })) else { continue };
        if s.spot == FEED || s.spot == SLOT {
            // a mouth to feed, or the place it goes back in
            let (at, r) = match vacancy(y, host, child, sc).filter(|_| s.spot == SLOT) {
                Some((p, at, _)) => (at, p.r.max(2.5) * sc * decor::UNIT),
                None => (mouth_of(y, host, sc).unwrap_or(s.at), 5.0 * sc),
            };
            let pulse = 0.5 + 0.5 * (y.t * 7.0).sin();
            ink.glow(at.0, at.1, r * (3.4 + 0.6 * pulse), hex(if s.spot == FEED { FEED_PINK } else { 0xffd75e }), 0.6 + 0.3 * pulse);
            continue;
        }
        let Some(f) = feet(y, child) else { continue };
        let part = part_at(y, host, child, f, sc);
        if part == FREE {
            continue;
        }
        let Some(fr) = part_frame(y, host, part, sc) else { continue };
        let r = match (host, part) {
            (Target::Man(id), HEAD) => y.men.iter().find(|m| m.id == id).map_or(8.0, |m| m.r[2] * (1.0 - 0.3 * m.melt)),
            (Target::Man(id), _) => y.men.iter().find(|m| m.id == id).map_or(3.0, |m| m.r[1] * 0.28),
            (_, HEAD) => head_size(y, host),
            (Target::Pet(_), _) => 3.2,
            _ => 2.8,
        };
        let pulse = 0.5 + 0.5 * (y.t * 7.0).sin();
        let gold = hex(0xffd75e);
        ink.flush(gpu);
        ink.begin(fr, hex(0x24170f), 1.25 * sc, 1.0);
        ink.glow(0.0, 0.0, r * 2.4, gold, 0.55 + 0.25 * pulse);
        ink.details(true);
        ink.circle(0.0, 0.0, r * 1.08, alpha(gold, 0.5 + 0.15 * pulse));
        ink.details(false);
        ink.flush(gpu);
        ink.begin(Xf::ID, hex(0x24170f), 1.25 * sc, 1.0);
    }
    for e in &p.marks {
        let Some(base) = top_of(y, e.on, sc) else { continue };
        let u = e.age / MARK_LIFE;
        let pop = (e.age / 0.18).min(1.0);
        let k = pop * if e.age < 0.18 { 1.0 } else { 1.0 + 0.12 * (-(e.age - 0.18) * 9.0).exp() };
        let rise = 16.0 * sc * (1.0 - (1.0 - u).powi(2));
        let a = ((MARK_LIFE - e.age) / 0.35).clamp(0.0, 1.0);
        let sway = if e.mark == Mark::Note { (e.age * 6.0).sin() * 3.0 * sc } else { 0.0 };
        draw_mark(ink, e.mark, base.0 + e.off * sc + sway, base.1 - 8.0 * sc - rise, 7.5 * sc * k, a);
    }
    ink.flush(gpu);
    if let Some(st) = &p.stage {
        if !st.caption.is_empty() {
            gpu.caption(c.w * 0.5, c.h * 0.42, &st.caption, (17.0 * sc).round());
        }
    }
}

// ---- the stage (dev builds) --------------------------------------------------------------
//
// `stage all` shows putting things together, one way after another, with a caption: a
// fresh little cast is set out in the middle of the screen (the real yard is hidden
// meanwhile, and none of the cast is ever saved), and a pretend hand carries each piece
// over and lets go. Then the cast is whisked away and the next one starts.

/// Where a pretend drag takes something.
#[derive(Clone, Copy)]
enum Goal {
    /// on top of something
    Top(Target),
    /// at a point on a thing, in its sketch units
    On(Target, f32, f32),
    /// on an animal's back
    Back(Target),
    /// on someone's head
    Head(Target),
    /// in someone's hand (`true`: a snowman's other hand)
    Hand(Target, bool),
    /// up on the string of lights, at this share of the width
    Wire(f32),
}

/// A pretend drag: something carried along an arc and let go of.
#[derive(Clone, Copy)]
pub struct Demo {
    what: Target,
    from: (f32, f32),
    goal: Goal,
    t: f32,
}

const DEMO_TIME: f32 = 1.4;

#[derive(Clone, Copy)]
enum Act {
    Wait(f32),
    Drag(Target, Goal),
    /// a present dropped on top of the stack of presents
    StackGift,
    /// pick the bottom of a pile up and carry it to x (everything on it comes along)
    Carry(Target, f32),
}

pub struct Stage {
    list: Vec<usize>,
    i: usize,
    cast: Vec<Target>,
    acts: Vec<Act>,
    /// time in the current act
    at: f32,
    caption: String,
    begun: bool,
    /// whisking this scene's cast away
    ending: f32,
    /// carrying a whole pile: (what, from, to x, t)
    carry: Option<(Target, (f32, f32), f32, f32)>,
}

pub const SCENES: [(&str, &str); 14] = [
    ("hang", "Hang things on the string of lights (birds sit on it)"),
    ("hang-all", "Anything hangs: each by where you'd hook it"),
    ("wriggle", "The ones that walk kick and wriggle up there"),
    ("stack", "Stack anything on anything, wherever you let go"),
    ("stack-gifts", "Presents on presents, and things on top"),
    ("totem", "Snowmen on snowmen"),
    ("riders", "Riders on the sled, the train and the rocking horse"),
    ("animal-riders", "Riders on the reindeer, the moose, the dog and the yeti"),
    ("anything", "Animals and snowmen go on things too"),
    ("on-the-move", "Hats and riders stay put on things that move"),
    ("hands", "Things held in hands (and a dog's mouth)"),
    ("more-hands", "Gingerbread, teddy, angel, nutcracker and penguin hold things"),
    ("carry", "Pick up the bottom of a pile and it all comes along"),
    ("tidy", "A crowded yard, tidied up"),
];

/// `stage all`, `stage NAME`, `stage next`, `stage stop`.
pub fn stage_cmd(sh: &mut Shared, y: &mut Win, _pile: &Pile, _rng: &mut Rng, c: &Ctx, what: &str) {
    if !crate::updater::dev_build() {
        return;
    }
    let what = what.trim();
    if what == "next" {
        if let Some(st) = &mut y.play.stage {
            st.ending = st.ending.max(0.001);
            st.acts.clear();
        }
        return;
    }
    clear_stage(sh, y, c.sc);
    let list: Vec<usize> = match what {
        "stop" | "" => {
            y.play.stage = None;
            return;
        }
        "all" => (0..SCENES.len()).collect(),
        name => match SCENES.iter().position(|s| s.0 == name) {
            Some(i) => vec![i],
            None => return,
        },
    };
    y.play.stage = Some(Stage { list, i: 0, cast: Vec::new(), acts: Vec::new(), at: 0.0, caption: String::new(), begun: false, ending: 0.0, carry: None });
    y.play.marks.clear();
}

/// Whisk the stage's cast away.
fn clear_stage(sh: &mut Shared, y: &mut Win, sc: f32) {
    let Some(st) = &mut y.play.stage else { return };
    let cast = std::mem::take(&mut st.cast);
    st.carry = None;
    y.play.demo = None;
    y.play.demo_snap = None;
    y.play.marks.retain(|e| !cast.contains(&e.on));
    y.play.swings.retain(|s| !cast.contains(&s.on));
    for t in &cast {
        if let Some(at) = top_of(y, *t, sc).map(|(x, ty)| (x, ty + 14.0 * sc)) {
            poof(sh, y, at, sc);
        }
    }
    for t in &cast {
        match *t {
            Target::Thing(id) => y.things.retain(|t| t.id != id),
            Target::Pet(id) => y.pets.retain(|p| p.id != id),
            Target::Man(id) => y.men.retain(|m| m.id != id),
            Target::Gift(id) => y.gifts.retain(|g| g.id != id),
        }
    }
    if y.drag.is_some_and(|d| cast.contains(&d.target)) {
        y.drag = None;
    }
}

fn cast(y: &mut Win, t: Target) -> Target {
    if let Some(st) = &mut y.play.stage {
        st.cast.push(t);
    }
    t
}

fn put_thing(sh: &mut Shared, y: &mut Win, pile: &Pile, rng: &mut Rng, sc: f32, d: Deco, x: f32) -> Target {
    let id = sh.id();
    let mut t = Thing::new(id, d, (rng.next() * 4e9) as u32, x);
    t.place(pile, sc);
    y.things.push(t);
    cast(y, Target::Thing(id))
}

fn put_pet(sh: &mut Shared, y: &mut Win, pile: &Pile, rng: &mut Rng, sc: f32, b: Breed, x: f32) -> Target {
    let id = sh.id();
    let mut p = Pet::new(id, b, (rng.next() * 4e9) as u32, x, rng);
    p.y = pile.support_y(x - 4.0 * sc, x + 4.0 * sc) - 2.0 * sc;
    p.feet.launch(&mut p.vx, 0.0, -120.0 * sc);
    y.pets.push(p);
    cast(y, Target::Pet(id))
}

fn put_man(sh: &mut Shared, y: &mut Win, pile: &Pile, rng: &mut Rng, sc: f32, x: f32, hat: bool) -> Target {
    let id = sh.id();
    let (r, mut parts) = snowman::from_gift((rng.next() * 4e9) as u32);
    if !hat {
        parts.hat = 0;
    }
    let mut m = Man::new(id, x, [r[0] * sc, r[1] * sc, r[2] * sc], parts, rng);
    m.y = pile.support_y(x - 4.0 * sc, x + 4.0 * sc);
    m.born = 1.0;
    m.age = 1.0;
    y.men.push(m);
    cast(y, Target::Man(id))
}

fn put_gift(sh: &mut Shared, y: &mut Win, rng: &mut Rng, sc: f32, x: f32) -> Target {
    let id = sh.id();
    let w = (36.0 + 14.0 * rng.next()) * sc;
    let g = new_gift(id, x, -40.0 * sc, (rng.next() * 3.0) as u8, (rng.next() * 4e9) as u32, w);
    y.gifts.push(g);
    cast(y, Target::Gift(id))
}

/// Set out scene `n`'s cast; what then happens, in order.
fn set_out(sh: &mut Shared, y: &mut Win, pile: &Pile, rng: &mut Rng, c: &Ctx, n: usize) -> Vec<Act> {
    use Act::*;
    use Goal::*;
    let sc = c.sc;
    let m = c.w * 0.5;
    let x = |dx: f32| m + dx * sc;
    // along the string of lights, as a share of the width
    let along = |dx: f32| x(dx) / c.w;
    macro_rules! thing {
        ($d:expr, $dx:expr) => {
            put_thing(sh, y, pile, rng, sc, $d, x($dx))
        };
    }
    match SCENES[n].0 {
        "hang" => {
            let kinds = [Deco::Ornament, Deco::Stocking, Deco::CandyCane, Deco::StarOrnament, Deco::Wreath, Deco::Cardinal];
            let ids: Vec<Target> = kinds.iter().enumerate().map(|(i, &k)| thing!(k, -250.0 + i as f32 * 100.0)).collect();
            let mut acts = vec![Wait(0.5)];
            acts.extend(ids.iter().enumerate().map(|(i, &t)| Drag(t, Wire(along(-230.0 + i as f32 * 92.0)))));
            acts.push(Wait(2.5));
            acts
        }
        "hang-all" => {
            let man = put_man(sh, y, pile, rng, sc, x(-330.0), true);
            let deer = put_pet(sh, y, pile, rng, sc, Breed::Reindeer, x(-200.0));
            let dog = put_pet(sh, y, pile, rng, sc, Breed::BlackDog, x(-80.0));
            let gift = put_gift(sh, y, rng, sc, x(20.0));
            let sled = thing!(Deco::Sled, 120.0);
            let mug = thing!(Deco::Cocoa, 210.0);
            let fox = thing!(Deco::Fox, 290.0);
            let tree = thing!(Deco::Tree, 380.0);
            vec![
                Wait(1.2),
                Drag(man, Wire(along(-330.0))),
                Drag(deer, Wire(along(-215.0))),
                Drag(dog, Wire(along(-110.0))),
                Drag(gift, Wire(along(-15.0))),
                Drag(sled, Wire(along(80.0))),
                Drag(mug, Wire(along(170.0))),
                Drag(fox, Wire(along(260.0))),
                Drag(tree, Wire(along(370.0))),
                Wait(4.0),
            ]
        }
        "wriggle" => {
            let elf = thing!(Deco::Elf, -240.0);
            let pen = thing!(Deco::Penguin, -80.0);
            let santa = thing!(Deco::Santa, 80.0);
            let bun = thing!(Deco::Bunny, 240.0);
            vec![Wait(0.5), Drag(elf, Wire(along(-240.0))), Drag(pen, Wire(along(-80.0))), Drag(santa, Wire(along(80.0))), Drag(bun, Wire(along(240.0))), Wait(10.0)]
        }
        "stack" => {
            let log = thing!(Deco::YuleLog, -40.0);
            let pres = thing!(Deco::Presents, -200.0);
            let drum = thing!(Deco::Drum, 300.0);
            let ted = thing!(Deco::Teddy, 130.0);
            let hat = thing!(Deco::SantaHat, 230.0);
            let lamp = thing!(Deco::Lamppost, -330.0);
            let bell = thing!(Deco::JingleBell, -260.0);
            vec![
                Wait(0.5),
                Drag(pres, Top(log)),
                Drag(drum, On(pres, 4.0, -26.0)),
                Drag(ted, Top(drum)),
                Drag(hat, On(ted, 0.0, -27.0)),
                Drag(bell, On(lamp, 6.0, -60.0)),
                Wait(2.0),
            ]
        }
        "stack-gifts" => {
            put_gift(sh, y, rng, sc, x(0.0));
            let ted = thing!(Deco::Teddy, 200.0);
            vec![Wait(1.4), StackGift, Wait(0.2), StackGift, Wait(0.2), Drag(ted, Top(Target::Gift(0))), Wait(2.0)]
        }
        "totem" => {
            let a = put_man(sh, y, pile, rng, sc, x(-220.0), false);
            let b = put_man(sh, y, pile, rng, sc, x(0.0), false);
            let top = put_man(sh, y, pile, rng, sc, x(220.0), true);
            let bird = thing!(Deco::Cardinal, 330.0);
            vec![Wait(0.5), Drag(a, Top(b)), Drag(top, Top(a)), Drag(bird, Top(top)), Wait(2.0)]
        }
        "riders" => {
            let sled = thing!(Deco::Sled, -240.0);
            let train = thing!(Deco::Train, 0.0);
            let horse = thing!(Deco::RockingHorse, 240.0);
            let ted = thing!(Deco::Teddy, -330.0);
            let pen = thing!(Deco::Penguin, -110.0);
            let elf = thing!(Deco::Elf, 120.0);
            vec![Wait(0.5), Drag(ted, On(sled, -4.0, -10.4)), Drag(pen, On(train, -9.5, -11.5)), Drag(elf, On(horse, 0.0, -16.5)), Wait(4.0)]
        }
        "animal-riders" => {
            let deer = put_pet(sh, y, pile, rng, sc, Breed::Reindeer, x(-300.0));
            let moose = put_pet(sh, y, pile, rng, sc, Breed::Moose, x(-60.0));
            let dog = put_pet(sh, y, pile, rng, sc, Breed::BlackDog, x(160.0));
            let yeti = thing!(Deco::Yeti, 330.0);
            let santa = thing!(Deco::Santa, -380.0);
            let bun = thing!(Deco::Bunny, 50.0);
            let bird = thing!(Deco::Cardinal, 250.0);
            let pen = thing!(Deco::Penguin, 420.0);
            vec![Wait(0.8), Drag(santa, Back(deer)), Drag(bun, Back(moose)), Drag(bird, Back(dog)), Drag(pen, On(yeti, 1.0, -55.0)), Wait(5.0)]
        }
        "anything" => {
            let igloo = thing!(Deco::Igloo, -220.0);
            let house = thing!(Deco::GingerHouse, 0.0);
            let fire = thing!(Deco::Fireplace, 220.0);
            let dog = put_pet(sh, y, pile, rng, sc, Breed::BlackDog, x(-340.0));
            let man = put_man(sh, y, pile, rng, sc, x(-100.0), true);
            let gift = put_gift(sh, y, rng, sc, x(340.0));
            vec![Wait(1.2), Drag(dog, Top(igloo)), Drag(man, On(house, -8.0, -34.0)), Drag(gift, Top(fire)), Wait(3.0)]
        }
        "on-the-move" => {
            let elf = thing!(Deco::Elf, -320.0);
            let pen = thing!(Deco::Penguin, -160.0);
            let santa = thing!(Deco::Santa, 0.0);
            let deer = put_pet(sh, y, pile, rng, sc, Breed::Reindeer, x(170.0));
            let dog = put_pet(sh, y, pile, rng, sc, Breed::BlackDog, x(340.0));
            let a = thing!(Deco::SantaHat, -240.0);
            let b = thing!(Deco::KnitHat, -80.0);
            let bird = thing!(Deco::Cardinal, 80.0);
            let e = thing!(Deco::ElfHat, 260.0);
            let ted = thing!(Deco::Teddy, 420.0);
            vec![Wait(1.0), Drag(a, Head(elf)), Drag(b, Head(pen)), Drag(bird, Head(santa)), Drag(e, Head(deer)), Drag(ted, Back(dog)), Wait(9.0)]
        }
        "hands" => {
            let santa = thing!(Deco::Santa, -330.0);
            let elf = thing!(Deco::Elf, -170.0);
            let man = put_man(sh, y, pile, rng, sc, x(10.0), true);
            let dog = put_pet(sh, y, pile, rng, sc, Breed::BlackDog, x(190.0));
            let yeti = thing!(Deco::Yeti, 350.0);
            let a = thing!(Deco::Lantern, -250.0);
            let b = thing!(Deco::CandyCane, -90.0);
            let c1 = thing!(Deco::Cocoa, 90.0);
            let c2 = thing!(Deco::JingleBell, -40.0);
            let d = thing!(Deco::Stocking, 270.0);
            let e = thing!(Deco::Teddy, 430.0);
            vec![
                Wait(1.0),
                Drag(a, Hand(santa, false)),
                Drag(b, Hand(elf, false)),
                Drag(c1, Hand(man, false)),
                Drag(c2, Hand(man, true)),
                Drag(d, Hand(dog, false)),
                Drag(e, Hand(yeti, false)),
                Wait(7.0),
            ]
        }
        "more-hands" => {
            let gb = thing!(Deco::Gingerbread, -330.0);
            let ted = thing!(Deco::Teddy, -170.0);
            let angel = thing!(Deco::Angel, -10.0);
            let nut = thing!(Deco::Nutcracker, 150.0);
            let pen = thing!(Deco::Penguin, 310.0);
            let a = thing!(Deco::CandyCane, -250.0);
            let b = thing!(Deco::Lollipop, -400.0);
            let c = thing!(Deco::Ornament, -90.0);
            let d = thing!(Deco::StarOrnament, 70.0);
            let e = thing!(Deco::Lantern, 230.0);
            let f = thing!(Deco::JingleBell, 400.0);
            let h = thing!(Deco::SantaHat, 470.0);
            vec![
                Wait(1.0),
                Drag(a, Hand(gb, false)),
                Drag(b, Hand(gb, true)),
                Drag(c, Hand(ted, false)),
                Drag(d, Hand(angel, false)),
                Drag(e, Hand(nut, true)),
                Drag(f, Hand(pen, false)),
                Drag(h, Head(ted)),
                Wait(7.0),
            ]
        }
        "carry" => {
            let fort = thing!(Deco::SnowFort, -150.0);
            let pres = thing!(Deco::Presents, 0.0);
            let ted = thing!(Deco::Teddy, 120.0);
            vec![Wait(0.5), Drag(pres, Top(fort)), Drag(ted, Top(pres)), Wait(0.6), Carry(fort, x(220.0)), Wait(2.0)]
        }
        "tidy" => {
            // ten things in a row, then a few tidy piles
            let kinds = [Deco::Presents, Deco::Teddy, Deco::Sled, Deco::Gingerbread, Deco::Ornament, Deco::Drum, Deco::Penguin, Deco::StarOrnament, Deco::GiftSack, Deco::JingleBell];
            let mut ids = Vec::new();
            for (i, &k) in kinds.iter().enumerate() {
                ids.push(thing!(k, -405.0 + i as f32 * 90.0));
            }
            vec![
                Wait(1.2),
                Drag(ids[1], Top(ids[0])),
                Drag(ids[3], On(ids[2], -4.0, -10.4)),
                Drag(ids[4], Wire(along(-120.0))),
                Drag(ids[6], Top(ids[5])),
                Drag(ids[7], Wire(along(40.0))),
                Drag(ids[9], Wire(along(180.0))),
                Drag(ids[8], Top(ids[1])),
                Wait(2.5),
            ]
        }
        _ => vec![],
    }
}

fn stage_step(sh: &mut Shared, y: &mut Win, pile: &Pile, rng: &mut Rng, c: &Ctx) {
    let (dt, sc) = (c.dt, c.sc);
    let pal = sh.palette.clone();
    let Some(st) = &mut y.play.stage else { return };
    st.at += dt;
    if !st.begun {
        st.begun = true;
        st.at = 0.0;
        st.ending = 0.0;
        let n = st.list[st.i % st.list.len()];
        st.caption = format!("{} / {} · {}", n + 1, SCENES.len(), SCENES[n].1);
        let mut acts = set_out(sh, y, pile, rng, c, n);
        acts.reverse();
        if let Some(st) = &mut y.play.stage {
            st.acts = acts;
        }
        return;
    }
    if st.ending > 0.0 {
        st.ending += dt;
        if st.ending > 0.6 {
            clear_stage(sh, y, sc);
            if let Some(st) = &mut y.play.stage {
                st.i = (st.i + 1) % st.list.len();
                st.begun = false;
            }
        }
        return;
    }
    if y.play.demo.is_some() {
        step_demo(y, rng, &pal, c);
        return;
    }
    if let Some((what, from, to_x, t)) = st.carry {
        let t = t + dt;
        let u = (t / DEMO_TIME).clamp(0.0, 1.0);
        let e = u * u * (3.0 - 2.0 * u);
        let pos = (from.0 + (to_x - from.0) * e, from.1 - (PI * e).sin() * 60.0 * sc);
        if let Target::Thing(id) = what {
            if let Some(th) = y.things.iter_mut().find(|th| th.id == id) {
                th.held = u < 1.0;
                th.x = pos.0;
                th.y = pos.1;
                if u >= 1.0 {
                    th.drop_from_hand(0.0, 0.0);
                }
            }
        }
        if let Some(st) = &mut y.play.stage {
            st.carry = if u < 1.0 { Some((what, from, to_x, t)) } else { None };
        }
        return;
    }
    let Some(act) = st.acts.last().copied() else {
        st.ending = 0.001;
        return;
    };
    let at = st.at;
    let done = match act {
        Act::Wait(s) => at >= s,
        Act::Drag(what, goal) => {
            // a present to go on: whichever is on top of the stack
            let goal = match goal {
                Goal::Top(Target::Gift(0)) => top_gift(y).map_or(goal, |g| Goal::Top(Target::Gift(g))),
                g => g,
            };
            if let Some(from) = feet(y, what) {
                y.play.demo = Some(Demo { what, from, goal, t: 0.0 });
            }
            true
        }
        Act::StackGift => {
            if let Some(b) = top_gift(y) {
                let bx = y.gifts.iter().find(|g| g.id == b).map_or(c.w * 0.5, |g| g.x);
                let g = put_gift(sh, y, rng, sc, bx + 140.0 * sc);
                if let Some(from) = feet(y, g) {
                    y.play.demo = Some(Demo { what: g, from, goal: Goal::Top(Target::Gift(b)), t: -1.2 });
                }
            }
            true
        }
        Act::Carry(what, to_x) => {
            if let Some(from) = feet(y, what) {
                if let Some(st) = &mut y.play.stage {
                    st.carry = Some((what, from, to_x, 0.0));
                }
            }
            true
        }
    };
    if done {
        if let Some(st) = &mut y.play.stage {
            st.acts.pop();
            st.at = 0.0;
        }
    }
}

/// The present at the top of the stage's stack.
fn top_gift(y: &Win) -> Option<u32> {
    let st = y.play.stage.as_ref()?;
    st.cast
        .iter()
        .filter_map(|t| if let Target::Gift(g) = t { Some(*g) } else { None })
        .filter(|&g| y.gifts.iter().any(|q| q.id == g && q.state == GState::Land))
        .filter(|&g| !y.gifts.iter().any(|q| q.on.is_some_and(|m| m.kind == ON_GIFT && m.to == g)))
        .last()
}

/// Where a pretend drag puts the feet of what it carries, on screen, and the place
/// it'll take there.
fn demo_goal(y: &Win, d: &Demo, sc: f32) -> Option<((f32, f32), Snap)> {
    let host_snap = |h: Target, at: (f32, f32)| Snap { to: id_of(h), kind: kind_of(h), spot: FREE, at };
    Some(match d.goal {
        Goal::Top(h) => {
            let at = match h {
                Target::Thing(id) => {
                    let th = y.things.iter().find(|t| t.id == id)?;
                    let k = th.kind.size().1
                        * match th.kind {
                            Deco::GingerHouse => 0.93,
                            Deco::Igloo => 0.96,
                            Deco::SnowFort => 0.62,
                            Deco::Presents => 0.92,
                            Deco::Fireplace => 0.96,
                            _ => 0.97,
                        };
                    th.xf(sc, (th.x, th.y)).apply(0.0, -k)
                }
                Target::Man(_) => {
                    let (g, _) = grip(y, h, sc)?;
                    let f = feet(y, h)?;
                    (f.0 + g.0, f.1 + g.1 + 2.0 * sc)
                }
                Target::Gift(id) => {
                    let g = y.gifts.iter().find(|g| g.id == id)?;
                    (g.x, g.bottom() - g.h())
                }
                Target::Pet(_) => return demo_goal(y, &Demo { goal: Goal::Back(h), ..*d }, sc),
            };
            (at, host_snap(h, at))
        }
        Goal::On(h, lx, ly) => {
            let Target::Thing(id) = h else { return None };
            let th = y.things.iter().find(|t| t.id == id)?;
            let at = th.xf(sc, (th.x, th.y)).apply(lx, ly);
            (at, host_snap(h, at))
        }
        Goal::Back(h) => {
            let Target::Pet(id) = h else { return None };
            let p = y.pets.iter().find(|p| p.id == id)?;
            let (root, pose) = pet_root(y, p, sc);
            let at = root.then(&critter::back_xf(p.breed, &pose)).apply(0.0, 0.0);
            (at, host_snap(h, at))
        }
        Goal::Hand(h, other) => {
            let hand = part_frame(y, h, if other { HAND2 } else { HAND }, sc)?;
            let k = fit(y, d.what, h, HAND, sc);
            let g = hold_point(y, d.what, sc, k)?;
            let at = (hand.x - g.0 * facing(y, d.what), hand.y - g.1);
            (at, host_snap(h, at))
        }
        Goal::Head(h) => {
            let head = part_frame(y, h, HEAD, sc)?;
            let at = match h {
                Target::Pet(_) => head.apply(0.0, -head_size(y, h) * 0.55),
                Target::Man(id) => {
                    y.men.iter().find(|m| m.id == id)?;
                    head.apply(0.0, -head_size(y, h) * 0.55)
                }
                _ => head.apply(0.0, -head_size(y, h) * 0.55),
            };
            (at, host_snap(h, at))
        }
        Goal::Wire(share) => {
            let anchor = wire_at(&y.play, share * y.play.size.0, sc);
            if perches(d.what, y) {
                (anchor, Snap { to: 0, kind: ON_LIGHTS, spot: SIT, at: anchor })
            } else {
                // in place of the nearest bulb, if there's one close by
                let p = &y.play;
                let (top0, top1) = (p.origin.1 - 2.0, p.origin.1 + p.size.1 * 0.5);
                let anchor = crate::physics::bulb_under(p.origin.0 + anchor.0, p.origin.1 + anchor.1 + 8.0 * sc, top0, top1, 24.0 * sc).map_or(anchor, |b| (b.2 .0 - p.origin.0, b.2 .1 - p.origin.1));
                let (g, _) = grip(y, d.what, sc)?;
                let at = (anchor.0 - g.0, anchor.1 + HOOK * sc - g.1);
                (at, Snap { to: 0, kind: ON_LIGHTS, spot: HANG, at: anchor })
            }
        }
    })
}

/// Carry something to `at` (its feet) in a pretend hand.
fn hold_at(y: &mut Win, t: Target, at: (f32, f32), hold: bool) {
    match t {
        Target::Thing(id) => {
            if let Some(th) = y.things.iter_mut().find(|th| th.id == id) {
                unmount(th);
                th.held = hold;
                th.x = at.0;
                th.y = at.1;
                th.vx = 0.0;
            }
        }
        Target::Man(id) => {
            if let Some(m) = y.men.iter_mut().find(|m| m.id == id) {
                m.on = None;
                m.held = hold;
                m.x = at.0;
                m.y = at.1;
                m.vy = 0.0;
            }
        }
        Target::Pet(id) => {
            if let Some(p) = y.pets.iter_mut().find(|p| p.id == id) {
                p.on = None;
                p.rot = 0.0;
                p.held = hold;
                p.x = at.0;
                p.y = at.1;
                p.vx = 0.0;
            }
        }
        Target::Gift(id) => {
            if let Some(g) = y.gifts.iter_mut().find(|g| g.id == id) {
                g.on = None;
                g.held = hold;
                g.state = GState::Land;
                g.placed = true;
                g.sink = Spring::default();
                g.x = at.0;
                g.y = at.1;
            }
        }
    }
}

fn step_demo(y: &mut Win, rng: &mut Rng, pal: &[Rgba], c: &Ctx) {
    let (dt, sc) = (c.dt, c.sc);
    let Some(mut d) = y.play.demo.take() else { return };
    d.t += dt;
    if d.t < 0.0 {
        // waiting for it to come down first
        if let Some(f) = feet(y, d.what) {
            d.from = f;
        }
        y.play.demo = Some(d);
        return;
    }
    let Some((goal, snap)) = demo_goal(y, &d, sc) else {
        y.play.demo_snap = None;
        hold_at(y, d.what, d.from, false);
        return;
    };
    let lift = 0.25;
    let u = ((d.t - lift) / DEMO_TIME).clamp(0.0, 1.0);
    let e = u * u * (3.0 - 2.0 * u);
    let high = if snap.kind == ON_LIGHTS { 20.0 } else { 80.0 };
    let arc = (PI * e).sin() * high * sc + (d.t / lift).min(1.0) * 10.0 * sc * (1.0 - e);
    let pos = (d.from.0 + (goal.0 - d.from.0) * e, d.from.1 + (goal.1 - d.from.1) * e - arc);
    hold_at(y, d.what, pos, true);
    y.play.demo_snap = (e > 0.45).then_some(Snap { at: if snap.kind == ON_LIGHTS { snap.at } else { pos }, ..snap });
    if d.t < lift + DEMO_TIME + 0.15 {
        y.play.demo = Some(d);
        return;
    }
    // let go
    y.play.demo_snap = None;
    hold_at(y, d.what, goal, false);
    attach(y, d.what, snap, rng, pal, sc);
}
