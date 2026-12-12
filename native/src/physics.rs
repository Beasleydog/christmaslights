//! Springy-string physics. Everything lives in "run space": `u` runs along the
//! string, `v` points away from the screen edge (down for the top string).
//!
//! The wire is a chain of nodes displaced from their rest catenary by a
//! mass-spring field (tension couples neighbours so pokes travel as waves),
//! pinned at each hang point. Each bulb is a damped pendulum hinged on the
//! wire: it swings from cursor hits *and* from the wire jerking underneath it.
//! When everything is still the sim reports asleep and costs nothing.

pub struct Node {
    pub u: f32,
    rest_v: f32,
    pinned: bool,
    ou: f32,
    ov: f32,
    vu: f32,
    vv: f32,
}

pub struct BulbSim {
    u: f32,
    rest_v: f32,
    node: usize,
    frac: f32,
    /// Rest direction (unit) the bulb hangs in.
    rdu: f32,
    rdv: f32,
    theta: f32,
    omega: f32,
    last_au: f32,
    last_av: f32,
}

pub struct Sim {
    pub nodes: Vec<Node>,
    pub bulbs: Vec<BulbSim>,
    pin: f32,
    sag: f32,
    sw: f32,
    scale: f32,
    awake: bool,
    wire_awake: bool,
    acceleration: Vec<(f32, f32)>,
    reach: f32,
    contact: [(f32, f32); 3],
    contact_reach_sq: f32,
}

const SUB_DT: f32 = 1.0 / 240.0;
const SWING_LIMIT: f32 = 2.5;

#[derive(Clone, Copy)]
pub struct CursorSweep {
    start: (f32, f32),
    end: (f32, f32),
    delta: (f32, f32),
    inv_len_sq: f32,
}

impl CursorSweep {
    pub fn new(start: (f32, f32), end: (f32, f32)) -> Self {
        let delta = (end.0 - start.0, end.1 - start.1);
        let len_sq = delta.0 * delta.0 + delta.1 * delta.1;
        Self { start, end, delta, inv_len_sq: if len_sq > 0.0 { len_sq.recip() } else { 0.0 } }
    }

    fn nearest(self, u: f32, v: f32) -> (f32, f32) {
        let (du, dv) = (u - self.start.0, v - self.start.1);
        let t = ((du * self.delta.0 + dv * self.delta.1) * self.inv_len_sq).clamp(0.0, 1.0);
        (self.start.0 + t * self.delta.0, self.start.1 + t * self.delta.1)
    }
}

fn swag(t: f32) -> f32 {
    let a = 1.25f32;
    (a.cosh() - (a * (2.0 * t - 1.0)).cosh()) / (a.cosh() - 1.0)
}

impl Sim {
    /// `bulbs`: (u position, rest direction du, dv) for each bulb.
    pub fn new(len: f32, pin: f32, sag: f32, sw: f32, scale: f32, bulbs: &[(f32, f32, f32)], reach: f32, contact: [(f32, f32); 3]) -> Sim {
        let spacing = (4.0 * scale).max(3.0);
        let count = (len / spacing).ceil() as usize + 1;
        let step = len / (count - 1) as f32;
        let n_swags = (len / sw).round().max(1.0) as usize;
        let rest_v = |u: f32| pin + sag * swag(u.rem_euclid(sw) / sw);
        let mut nodes: Vec<Node> = (0..count)
            .map(|i| {
                let u = i as f32 * step;
                Node { u, rest_v: rest_v(u), pinned: false, ou: 0.0, ov: 0.0, vu: 0.0, vv: 0.0 }
            })
            .collect();
        for k in 0..=n_swags {
            let i = ((k as f32 * sw) / step).round() as usize;
            if let Some(n) = nodes.get_mut(i.min(count - 1)) {
                n.pinned = true;
            }
        }
        let bulbs = bulbs
            .iter()
            .map(|&(u, du, dv)| {
                let x = (u / step).clamp(0.0, (count - 1) as f32 - 0.001);
                BulbSim {
                    u,
                    rest_v: rest_v(u),
                    node: x.floor() as usize,
                    frac: x.fract(),
                    rdu: du,
                    rdv: dv,
                    theta: 0.0,
                    omega: 0.0,
                    last_au: 0.0,
                    last_av: 0.0,
                }
            })
            .collect();
        // Give the cursor tip a small radius in physical pixels.
        let contact = contact.map(|(centre, radius)| (centre, radius + 2.0 * scale));
        let contact_reach = contact.iter().map(|&(centre, radius)| centre + radius).fold(0.0, f32::max);
        Sim {
            nodes, bulbs, pin, sag, sw, scale, awake: false, wire_awake: false,
            acceleration: vec![(0.0, 0.0); count], reach, contact,
            contact_reach_sq: contact_reach * contact_reach,
        }
    }

    pub fn rest_v(&self, u: f32) -> f32 {
        let t = u.rem_euclid(self.sw) / self.sw;
        self.pin + self.sag * swag(t)
    }

    pub fn is_awake(&self) -> bool {
        self.awake
    }

    /// Displacement of the wire at u (linear between nodes).
    fn offset_at(&self, u: f32) -> (f32, f32) {
        let n = self.nodes.len();
        if n < 2 {
            return (0.0, 0.0);
        }
        let step = self.nodes[1].u - self.nodes[0].u;
        let x = (u / step).clamp(0.0, (n - 1) as f32 - 0.001);
        let i = x.floor() as usize;
        let f = x - i as f32;
        let a = &self.nodes[i];
        let b = &self.nodes[(i + 1).min(n - 1)];
        (a.ou + (b.ou - a.ou) * f, a.ov + (b.ov - a.ov) * f)
    }

    /// Current wire position at u (run space).
    pub fn wire_at(&self, u: f32) -> (f32, f32) {
        let (ou, ov) = if self.wire_awake { self.offset_at(u) } else { (0.0, 0.0) };
        (u + ou, self.rest_v(u) + ov)
    }

    fn anchor(&self, b: &BulbSim) -> (f32, f32) {
        if !self.wire_awake {
            return (b.u, b.rest_v);
        }
        let a = &self.nodes[b.node];
        let c = &self.nodes[b.node + 1];
        (b.u + a.ou + (c.ou - a.ou) * b.frac, b.rest_v + a.ov + (c.ov - a.ov) * b.frac)
    }

    /// (hinge position, hanging direction) of bulb `i` in run space.
    pub fn bulb_pose(&self, i: usize) -> ((f32, f32), (f32, f32)) {
        let b = &self.bulbs[i];
        (self.anchor(b), b.direction())
    }

    fn poke_wire(&mut self, sweep: CursorSweep, dt: f32) {
        let dt = dt.max(SUB_DT);
        let (mut cvu, mut cvv) = (sweep.delta.0 / dt, sweep.delta.1 / dt);
        let speed_sq = cvu * cvu + cvv * cvv;
        let minimum = 30.0 * self.scale;
        if speed_sq < minimum * minimum {
            return;
        }
        let maximum = 5000.0 * self.scale;
        if speed_sq > maximum * maximum {
            let factor = maximum / speed_sq.sqrt();
            cvu *= factor;
            cvv *= factor;
        }

        let r = 18.0 * self.scale;
        let end_u = sweep.start.0 + sweep.delta.0;
        let left = sweep.start.0.min(end_u) - r;
        let right = sweep.start.0.max(end_u) + r;
        for node in &mut self.nodes {
            let u = node.u + node.ou;
            if node.pinned || u < left || u > right {
                continue;
            }
            let v = node.rest_v + node.ov;
            let (cu, cv) = sweep.nearest(u, v);
            let distance_sq = (u - cu).powi(2) + (v - cv).powi(2);
            if distance_sq < r * r {
                let f = (1.0 - distance_sq.sqrt() / r).powi(2);
                node.vu += cvu * f * 0.08;
                node.vv += cvv * f * 0.16;
                self.wire_awake = true;
            }
        }
    }

    fn contact_bulbs(&mut self, sweep: CursorSweep, dt: f32) {
        for i in 0..self.bulbs.len() {
            let (u, v) = self.anchor(&self.bulbs[i]);
            let (cu, cv) = sweep.nearest(u, v);
            if (cu - u).powi(2) + (cv - v).powi(2) >= self.contact_reach_sq {
                continue;
            }

            let bulb = &mut self.bulbs[i];
            let (du, dv) = bulb.direction();
            let at = |cursor: (f32, f32)| {
                let (x, y) = (cursor.0 - u, cursor.1 - v);
                let distance_sq = x * x + y * y;
                let along = du * x + dv * y;
                // All circles share the same axis. Their blocked angular intervals
                // have the same centre, so only the widest interval matters.
                let limit = self.contact.iter().map(|&(centre, radius)| {
                    (distance_sq + centre * centre - radius * radius) / centre
                }).fold(f32::INFINITY, f32::min);
                (2.0 * along > limit).then(|| {
                    let angle = (du * y - dv * x).atan2(along);
                    let half_width = (limit / (2.0 * distance_sq.sqrt())).clamp(-1.0, 1.0).acos();
                    (angle, half_width)
                })
            };

            let end_hit = at(sweep.end);
            let hit = end_hit.or_else(|| {
                if sweep.inv_len_sq == 0.0 {
                    return None;
                }
                // A quick swipe can end beyond the glass. Test the closest
                // point of the cursor's path to each circle as well.
                self.contact.iter().find_map(|&(centre, radius)| {
                    let (bu, bv) = (u + du * centre, v + dv * centre);
                    let (cu, cv) = sweep.nearest(bu, bv);
                    if (cu - bu).powi(2) + (cv - bv).powi(2) < radius * radius {
                        at((cu, cv))
                    } else {
                        None
                    }
                })
            });
            if let Some((angle, half_width)) = hit {
                let from = du * (sweep.start.1 - v) - dv * (sweep.start.0 - u);
                let side = if from.abs() > 0.001 { -from.signum() } else if angle > 0.0 { -1.0 } else { 1.0 };
                let theta = (bulb.theta + angle + side * half_width).clamp(-SWING_LIMIT, SWING_LIMIT);
                let shift = theta - bulb.theta;
                bulb.theta = theta;
                if bulb.omega * side < 0.0 {
                    bulb.omega = 0.0;
                }
                if end_hit.is_none() {
                    // A swipe that has already left the glass transfers some
                    // of its motion along the tangent of the bulb's swing.
                    let tangent = side * (du * sweep.delta.1 - dv * sweep.delta.0);
                    let kick = (tangent / self.reach).max(0.0).min(shift.abs()) / dt.max(SUB_DT);
                    bulb.omega += side * (0.65 * kick).min(12.0);
                    bulb.omega = bulb.omega.clamp(-40.0, 40.0);
                }
                self.awake = true;
            }
        }
    }

    fn step_wire(&mut self, h: f32) {
        let (k_u, k_v, tension, damp) = (260.0f32, 120.0f32, 3200.0f32, 8.5f32);
        let n = self.nodes.len();
        for (i, (nd, acc)) in self.nodes.iter().zip(&mut self.acceleration).enumerate() {
            if nd.pinned {
                continue;
            }
            let (pu, pv) = if i > 0 { (self.nodes[i - 1].ou, self.nodes[i - 1].ov) } else { (0.0, 0.0) };
            let (qu, qv) = if i + 1 < n { (self.nodes[i + 1].ou, self.nodes[i + 1].ov) } else { (0.0, 0.0) };
            *acc = (
                -k_u * nd.ou + tension * (pu + qu - 2.0 * nd.ou) - damp * nd.vu,
                -k_v * nd.ov + tension * (pv + qv - 2.0 * nd.ov) - damp * nd.vv,
            );
        }
        for (nd, a) in self.nodes.iter_mut().zip(&self.acceleration) {
            if nd.pinned {
                continue;
            }
            nd.vu += a.0 * h;
            nd.vv += a.1 * h;
            nd.ou += nd.vu * h;
            nd.ov += nd.vv * h;
        }
    }

    /// Advance one frame. Returns whether the bulbs or wire need redrawing,
    /// and whether the cached wire specifically needs rebuilding.
    pub fn step(&mut self, sweep: Option<CursorSweep>, dt: f32, poke_wire: bool) -> (bool, bool) {
        if let Some(sweep) = sweep.filter(|_| poke_wire) {
            self.poke_wire(sweep, dt);
        }
        let wire_moved = self.wire_awake;
        let was_moving = self.awake || wire_moved;
        if was_moving {
            let dt = dt.min(0.05);
            let steps = (dt / SUB_DT).ceil().max(1.0) as usize;
            let h = dt / steps as f32;
            if h > 0.0 {
                for _ in 0..steps {
                    if self.wire_awake {
                        self.step_wire(h);
                    }
                    for b in &mut self.bulbs {
                        let (avu, avv) = if self.wire_awake {
                            let a = &self.nodes[b.node];
                            let c = &self.nodes[b.node + 1];
                            (a.vu + (c.vu - a.vu) * b.frac, a.vv + (c.vv - a.vv) * b.frac)
                        } else {
                            (0.0, 0.0)
                        };
                        if !self.wire_awake && b.theta == 0.0 && b.omega == 0.0 && b.last_au == 0.0 && b.last_av == 0.0 {
                            continue;
                        }
                        let (au, av) = ((avu - b.last_au) / h, (avv - b.last_av) / h);
                        b.last_au = avu;
                        b.last_av = avv;
                        let (du, dv) = b.direction();
                        let cross = du * av - dv * au;
                        let alpha = -110.0 * b.theta.sin() - 2.6 * b.omega - cross / self.reach * 0.6;
                        b.omega = (b.omega + alpha * h).clamp(-40.0, 40.0);
                        b.theta += b.omega * h;
                        // Can't swing up through the wire.
                        if b.theta.abs() > SWING_LIMIT {
                            b.theta = b.theta.signum() * SWING_LIMIT;
                            b.omega *= -0.3;
                        }
                    }
                }
            }
        }

        if self.wire_awake && self.nodes.iter().all(|n| {
            n.ou.abs() < 0.08 && n.ov.abs() < 0.08 && n.vu.abs() < 1.0 && n.vv.abs() < 1.0
        }) {
            for nd in &mut self.nodes {
                nd.ou = 0.0;
                nd.ov = 0.0;
                nd.vu = 0.0;
                nd.vv = 0.0;
            }
            self.wire_awake = false;
        }

        self.awake = self.wire_awake;
        if let Some(sweep) = sweep {
            self.contact_bulbs(sweep, dt);
        }
        if !self.awake && was_moving {
            self.awake = self.bulbs.iter().any(|b| b.theta.abs() >= 0.003 || b.omega.abs() >= 0.02);
            if !self.awake {
                for b in &mut self.bulbs {
                    b.theta = 0.0;
                    b.omega = 0.0;
                    b.last_au = 0.0;
                    b.last_av = 0.0;
                }
            }
        }
        (was_moving || self.awake, wire_moved)
    }
}

impl BulbSim {
    fn direction(&self) -> (f32, f32) {
        let (s, c) = self.theta.sin_cos();
        (self.rdu * c - self.rdv * s, self.rdu * s + self.rdv * c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::BulbStyle, sprites};

    fn strip(style: BulbStyle, size: f32, scale: f32) -> Sim {
        let size = size * scale;
        Sim::new(
            200.0 * scale, 5.0 * scale, 0.0, 200.0 * scale, scale,
            &[(100.0 * scale, 0.0, 1.0)], 15.0 * size, sprites::bulb_contact(style, size),
        )
    }

    fn sweep(start: (f32, f32), end: (f32, f32)) -> Option<CursorSweep> {
        Some(CursorSweep::new(start, end))
    }

    #[test]
    fn slow_cursor_pushes_and_holds_each_bulb_style() {
        for (style, size, scale) in [
            (BulbStyle::Classic, 1.0, 1.0),
            (BulbStyle::Mini, 0.5, 1.5),
            (BulbStyle::Globe, 2.0, 2.0),
        ] {
            let mut sim = strip(style, size, scale);
            let (centre, radius) = sim.contact[1];
            let (u, v) = sim.anchor(&sim.bulbs[0]);
            let y = v + centre;
            let mut last = (u + radius + scale, y);
            assert_eq!(sim.step(sweep(last, last), 0.05, true), (false, false));
            for i in 1..=4 {
                let x = u + radius + scale - i as f32 * scale * 0.5;
                let (_, wire_moved) = sim.step(sweep(last, (x, y)), 0.05, true);
                last = (x, y);
                assert!(!wire_moved);
            }
            let pushed = sim.bulbs[0].theta;
            assert!(pushed > 0.01);
            for _ in 0..60 {
                let (_, wire_moved) = sim.step(sweep(last, last), 1.0 / 60.0, true);
                assert!(!wire_moved);
            }
            assert!((sim.bulbs[0].theta - pushed).abs() < 0.001);
            for _ in 0..360 {
                sim.step(None, 1.0 / 60.0, false);
            }
            assert!(!sim.is_awake());
            assert_eq!(sim.bulbs[0].theta, 0.0);
        }
    }

    #[test]
    fn quick_swipe_hits_glass_between_cursor_samples() {
        let mut sim = strip(BulbStyle::Classic, 1.0, 1.0);
        assert_eq!(sim.step(sweep((-50.0, 14.0), (250.0, 14.0)), 0.03, false), (true, false));
        assert!(sim.bulbs[0].theta < -0.01);
        assert!(sim.bulbs[0].omega < -1.0);
    }

    #[test]
    fn quick_swipe_past_glass_does_not_move_it() {
        let mut sim = strip(BulbStyle::Classic, 1.0, 1.0);
        assert_eq!(sim.step(sweep((-50.0, 38.0), (250.0, 38.0)), 0.03, false), (false, false));
    }

    #[test]
    fn cord_still_responds_to_swipes() {
        let mut sim = strip(BulbStyle::Classic, 1.0, 1.0);
        assert_eq!(sim.step(sweep((60.0, 5.0), (70.0, 5.0)), 0.03, true), (true, true));
        assert!(sim.nodes.iter().any(|n| n.ou.abs() > 0.08));
    }
}

// ---- the top string's shape, for the yard ------------------------------------------------

/// Where the top light string runs on screen, so the yard can hang things from it.
struct WireShape {
    key: isize,
    /// screen px of the first sample, and the spacing between samples
    left: f32,
    top: f32,
    step: f32,
    /// the wire's height (screen px) at each sample
    ys: Vec<f32>,
}

static WIRES: std::sync::Mutex<Vec<WireShape>> = std::sync::Mutex::new(Vec::new());

/// A top strip's wire as it is now: heights (px below the strip's top) every `step`
/// px from the strip's left edge, which is at (`left`, `top`) on screen.
pub fn publish_wire(key: isize, left: f32, top: f32, step: f32, ys: Vec<f32>) {
    let Ok(mut w) = WIRES.lock() else { return };
    w.retain(|s| s.key != key);
    w.push(WireShape { key, left, top, step, ys });
}

pub fn forget_wire(key: isize) {
    if let Ok(mut w) = WIRES.lock() {
        w.retain(|s| s.key != key);
    }
    if let Ok(mut b) = BULBS.lock() {
        b.retain(|s| s.0 != key);
    }
}

/// Where each bulb of a top string hangs from, on screen, and how long a bulb is: so the
/// yard can hang something in a bulb's place.
static BULBS: std::sync::Mutex<Vec<(isize, Vec<(f32, f32)>, f32)>> = std::sync::Mutex::new(Vec::new());
/// The bulb the yard is about to put something in place of (outlined), and the bulbs
/// something hangs in place of (not drawn); bumped `BULB_GEN` when they change.
static BULB_MARKS: std::sync::Mutex<(Option<(isize, usize)>, Vec<(isize, usize)>)> = std::sync::Mutex::new((None, Vec::new()));
static BULB_GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn publish_bulbs(key: isize, hinges: Vec<(f32, f32)>, len: f32) {
    let Ok(mut b) = BULBS.lock() else { return };
    b.retain(|s| s.0 != key);
    b.push((key, hinges, len));
}

/// The bulb (string, index, screen hinge, length) whose glass is under screen point
/// (`sx`, `sy`), on a string along the top of a monitor whose top is between `top0` and `top1`.
pub fn bulb_under(sx: f32, sy: f32, top0: f32, top1: f32, slack: f32) -> Option<(isize, usize, (f32, f32), f32)> {
    let w = WIRES.lock().ok()?;
    let keys: Vec<isize> = w.iter().filter(|s| s.top >= top0 && s.top < top1).map(|s| s.key).collect();
    drop(w);
    let b = BULBS.lock().ok()?;
    let mut best: Option<(f32, (isize, usize, (f32, f32), f32))> = None;
    for (key, hinges, len) in b.iter().filter(|s| keys.contains(&s.0)) {
        for (i, h) in hinges.iter().enumerate() {
            let (cx, cy) = (h.0, h.1 + len * 0.5);
            let (dx, dy) = ((sx - cx).abs(), (sy - cy).abs());
            if dx < len * 0.45 + slack && dy < len * 0.75 + slack {
                let d = dx + dy * 0.5;
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, (*key, i, *h, *len)));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// The bulb hanging from exactly screen x `sx` (a thing put in a bulb's place), if any.
pub fn bulb_at(sx: f32, top0: f32, top1: f32) -> Option<(isize, usize)> {
    let w = WIRES.lock().ok()?;
    let keys: Vec<isize> = w.iter().filter(|s| s.top >= top0 && s.top < top1).map(|s| s.key).collect();
    drop(w);
    let b = BULBS.lock().ok()?;
    b.iter().filter(|s| keys.contains(&s.0)).find_map(|(key, hinges, _)| hinges.iter().position(|h| (h.0 - sx).abs() < 1.5).map(|i| (*key, i)))
}

pub fn mark_bulbs(outlined: Option<(isize, usize)>, hidden: Vec<(isize, usize)>) {
    let Ok(mut m) = BULB_MARKS.lock() else { return };
    if m.0 != outlined || m.1 != hidden {
        *m = (outlined, hidden);
        BULB_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn bulb_marks() -> (Option<(isize, usize)>, Vec<(isize, usize)>) {
    BULB_MARKS.lock().map(|m| m.clone()).unwrap_or_default()
}

pub fn bulb_gen() -> u32 {
    BULB_GEN.load(std::sync::atomic::Ordering::Relaxed)
}

/// The wire's height on screen at screen x `sx`, for a string along the top of a
/// monitor whose top edge is between `top0` and `top1`.
pub fn wire_y(sx: f32, top0: f32, top1: f32) -> Option<f32> {
    let w = WIRES.lock().ok()?;
    let s = w.iter().find(|s| s.top >= top0 && s.top < top1 && sx >= s.left && sx <= s.left + s.step * (s.ys.len().max(1) - 1) as f32)?;
    let f = ((sx - s.left) / s.step).max(0.0);
    let i = (f.floor() as usize).min(s.ys.len().saturating_sub(1));
    let j = (i + 1).min(s.ys.len() - 1);
    let k = f - i as f32;
    Some(s.top + s.ys[i] + (s.ys[j] - s.ys[i]) * k)
}
