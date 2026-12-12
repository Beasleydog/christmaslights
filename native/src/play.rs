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

/// Sitting wherever it was put (`dx`, `dy`: where on what it sits, in what it sits on's
/// own units, as if it faced right; `to2` 1: it faces the other way to what it's on).
pub const FREE: u8 = 0;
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
    m.kind <= ON_LIGHTS && matches!(m.spot, FREE | HANG | SIT) && (m.kind == ON_LIGHTS) == (m.spot != FREE)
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

fn host_of(m: &Mount) -> Option<Target> {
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

/// Something's footing on screen, for others to sit in: feet, facing and tilt.
#[derive(Clone, Copy)]
struct Frame {
    x: f32,
    y: f32,
    flip: f32,
    rot: f32,
}

impl Frame {
    /// A point given in this frame's units (as if it faced right), on screen.
    fn out(&self, lx: f32, ly: f32, sc: f32) -> (f32, f32) {
        let (s, c) = self.rot.sin_cos();
        let (px, py) = (self.flip * lx * sc, ly * sc);
        (self.x + px * c - py * s, self.y + px * s + py * c)
    }
    /// A point on screen, in this frame's units.
    fn local(&self, x: f32, y: f32, sc: f32) -> (f32, f32) {
        let (s, c) = self.rot.sin_cos();
        let (dx, dy) = (x - self.x, y - self.y);
        let (px, py) = (dx * c + dy * s, -dx * s + dy * c);
        (px / (self.flip * sc), py / sc)
    }
}

fn frame(y: &Win, t: Target, sc: f32) -> Option<Frame> {
    Some(match t {
        Target::Thing(id) => {
            let th = y.things.iter().find(|t| t.id == id)?;
            let xf = th.xf(sc, (th.x, th.y));
            let mut rot = th.wob.x.clamp(-0.6, 0.6) * 0.18 + if th.on.is_some() { th.place.rot } else { 0.0 };
            if th.kind == Deco::RockingHorse {
                // it rocks, and whatever's on it with it
                rot += 0.06 * ((y.t + th.age) * 1.6).sin();
            }
            Frame { x: th.x, y: th.y, flip: xf.a.signum(), rot }
        }
        Target::Pet(id) => {
            let p = y.pets.iter().find(|p| p.id == id)?;
            let (root, _) = pet_pose(p, y.t, sc, (p.x, p.y));
            let (x, yy) = root.apply(0.0, 0.0);
            Frame { x, y: yy, flip: root.a.signum(), rot: p.rot }
        }
        Target::Man(id) => {
            let m = y.men.iter().find(|m| m.id == id)?;
            Frame { x: m.x, y: m.y, flip: 1.0, rot: m.lean.x }
        }
        Target::Gift(id) => {
            let g = y.gifts.iter().find(|g| g.id == id)?;
            Frame { x: g.x, y: g.bottom(), flip: 1.0, rot: g.rot }
        }
    })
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
    if t.on.is_some() {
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
            ((f * gx * u, gy * u), (0.0, -th.kind.size().1 * u * 0.5))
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
        let spot = if perches(t, y) { SIT } else { HANG };
        return Some(Snap { to: 0, kind: ON_LIGHTS, spot, at: (hook.0, wire.1) });
    }
    if !stack {
        return None;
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
        let pad = 6.0 * sc;
        let foot_of = r[3] - ((r[3] - r[1]) * 0.12).max(5.0 * sc);
        if f.0 < r[0] - pad || f.0 > r[2] + pad || f.1 < r[1] - pad || f.1 > foot_of {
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

/// What the thing being carried would go onto, to outline it.
pub fn outlined(y: &Win) -> Option<Target> {
    let s = y.play.snap.or(y.play.demo_snap)?;
    host_of(&Mount { to: s.to, kind: s.kind, spot: FREE, dx: 0.0, dy: 0.0, to2: 0 }).filter(|_| s.kind != ON_LIGHTS)
}

/// Put `t` where `s` says: it stays just where it is on whatever it went on (or hangs
/// from the lights), with a little sparkle, and whatever it went on reacts.
pub fn attach(y: &mut Win, t: Target, s: Snap, rng: &mut Rng, pal: &[Rgba], sc: f32) {
    let mount = if s.kind == ON_LIGHTS {
        let w = y.play.size.0.max(1.0);
        Mount { to: 0, kind: ON_LIGHTS, spot: s.spot, dx: s.at.0 / w, dy: 0.0, to2: 0 }
    } else {
        let Some(host) = host_of(&Mount { to: s.to, kind: s.kind, spot: FREE, dx: 0.0, dy: 0.0, to2: 0 }) else { return };
        let (Some(fr), Some(f)) = (frame(y, host, sc), feet(y, t)) else { return };
        let (dx, dy) = fr.local(f.0, f.1, sc);
        let turned = facing(y, t) * fr.flip < 0.0;
        Mount { to: s.to, kind: s.kind, spot: FREE, dx, dy, to2: turned as u32 }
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

/// Keep everything that sits on something (or hangs) where it belongs, piles from the
/// bottom up; whatever has lost what it sat on drops to the snow.
fn place_mounts(y: &mut Win, sc: f32, rng: &mut Rng) {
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
            // wherever what it's on is (even while that's being carried)
            host_of(&on).filter(|&h| h != t).and_then(|h| frame(y, h, sc)).map(|fr| {
                let at = fr.out(on.dx, on.dy, sc);
                let turn = fr.flip * if on.to2 == 1 { -1.0 } else { 1.0 };
                (at, fr.rot, Some(turn), 0.0)
            })
        };
        match spot {
            Some((at, rot, turn, kick)) => put(y, t, at, rot, turn, kick),
            None => drop_off(y, t, sc),
        }
    }
    let gone: Vec<Target> = y.play.swings.iter().map(|s| s.on).filter(|&t| !mount_of(y, t).is_some_and(|m| m.kind == ON_LIGHTS && m.spot == HANG)).collect();
    y.play.swings.retain(|s| !gone.contains(&s.on));
}

/// Put something at `at` (its feet), tipped `rot`, facing `turn` if that's given.
fn put(y: &mut Win, t: Target, at: (f32, f32), rot: f32, turn: Option<f32>, kick: f32) {
    let dt = y.play.dt;
    match t {
        Target::Thing(id) => {
            if let Some(th) = y.things.iter_mut().find(|th| th.id == id) {
                let flip = match turn {
                    Some(f) if th.kind.moves() => {
                        th.dir = f;
                        f
                    }
                    _ if th.kind.moves() => th.dir.signum(),
                    _ => 1.0,
                };
                th.place = decor::Place { x: at.0, y: at.1, k: 1.0, rot, flip };
                th.x = at.0;
                th.y = at.1;
                th.dangle = kick;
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
    let mounted = y.things.iter().any(|t| t.on.is_some()) || y.men.iter().any(|m| m.on.is_some()) || y.pets.iter().any(|p| p.on.is_some()) || y.gifts.iter().any(|g| g.on.is_some());
    if mounted {
        place_mounts(y, c.sc, rng);
        // something in a pile being carried, or swinging, or kicking
        if y.drag.is_some() || y.play.swings.iter().any(|s| s.mode != REST || s.ang.x.abs() > 0.004 || s.ang.v.abs() > 0.02) {
            *lively = true;
        }
    }
    for e in &mut y.play.marks {
        e.age += c.dt;
    }
    y.play.marks.retain(|e| e.age < MARK_LIFE);
    if !y.play.marks.is_empty() || y.play.snap.is_some() || y.play.demo.is_some() {
        *lively = true;
    }
}

// ---- drawing ---------------------------------------------------------------------------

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
    for s in snaps.iter().filter(|s| s.kind == ON_LIGHTS) {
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

pub const SCENES: [(&str, &str); 11] = [
    ("hang", "Hang things on the string of lights (birds sit on it)"),
    ("hang-all", "Anything hangs: each by where you'd hook it"),
    ("wriggle", "The ones that walk kick and wriggle up there"),
    ("stack", "Stack anything on anything, wherever you let go"),
    ("stack-gifts", "Presents on presents, and things on top"),
    ("totem", "Snowmen on snowmen"),
    ("riders", "Riders on the sled, the train and the rocking horse"),
    ("animal-riders", "Riders on the reindeer, the moose, the dog and the yeti"),
    ("anything", "Animals and snowmen go on things too"),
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
            let (root, pose) = pet_pose(p, y.t, sc, (p.x, p.y));
            let at = root.then(&critter::back_xf(p.breed, &pose)).apply(0.0, 0.0);
            (at, host_snap(h, at))
        }
        Goal::Wire(share) => {
            let anchor = wire_at(&y.play, share * y.play.size.0, sc);
            if perches(d.what, y) {
                (anchor, Snap { to: 0, kind: ON_LIGHTS, spot: SIT, at: anchor })
            } else {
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
