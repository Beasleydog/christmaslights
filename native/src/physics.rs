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
    pinned: bool,
    ou: f32,
    ov: f32,
    vu: f32,
    vv: f32,
}

pub struct BulbSim {
    node: usize,
    frac: f32,
    /// Rest direction (unit) the bulb hangs in.
    rdu: f32,
    rdv: f32,
    theta: f32,
    omega: f32,
    /// Hinge to bulb centre distance, px.
    reach: f32,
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
    last_cursor: Option<(f32, f32)>,
}

const SUB_DT: f32 = 1.0 / 240.0;

fn swag(t: f32) -> f32 {
    let a = 1.25f32;
    (a.cosh() - (a * (2.0 * t - 1.0)).cosh()) / (a.cosh() - 1.0)
}

impl Sim {
    /// `bulbs`: (u position, rest direction du, dv) for each bulb.
    pub fn new(len: f32, pin: f32, sag: f32, sw: f32, scale: f32, bulbs: &[(f32, f32, f32)], reach: f32) -> Sim {
        let spacing = (4.0 * scale).max(3.0);
        let count = (len / spacing).ceil() as usize + 1;
        let step = len / (count - 1) as f32;
        let n_swags = (len / sw).round().max(1.0) as usize;
        let mut nodes: Vec<Node> = (0..count)
            .map(|i| Node { u: i as f32 * step, pinned: false, ou: 0.0, ov: 0.0, vu: 0.0, vv: 0.0 })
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
                    node: x.floor() as usize,
                    frac: x.fract(),
                    rdu: du,
                    rdv: dv,
                    theta: 0.0,
                    omega: 0.0,
                    reach,
                    last_au: 0.0,
                    last_av: 0.0,
                }
            })
            .collect();
        Sim { nodes, bulbs, pin, sag, sw, scale, awake: false, last_cursor: None }
    }

    pub fn rest_v(&self, u: f32) -> f32 {
        let t = u.rem_euclid(self.sw) / self.sw;
        self.pin + self.sag * swag(t)
    }

    pub fn last_cursor(&self) -> Option<(f32,f32)> { self.last_cursor }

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
        let (ou, ov) = if self.awake { self.offset_at(u) } else { (0.0, 0.0) };
        (u + ou, self.rest_v(u) + ov)
    }

    fn anchor_vel(&self, b: &BulbSim) -> (f32, f32) {
        let a = &self.nodes[b.node];
        let c = &self.nodes[(b.node + 1).min(self.nodes.len() - 1)];
        (a.vu + (c.vu - a.vu) * b.frac, a.vv + (c.vv - a.vv) * b.frac)
    }

    /// (hinge position, hanging direction) of bulb `i` in run space.
    pub fn bulb_pose(&self, i: usize, u_rest: f32) -> ((f32, f32), (f32, f32)) {
        let b = &self.bulbs[i];
        let p = self.wire_at(u_rest);
        let (s, c) = b.theta.sin_cos();
        let d = (b.rdu * c - b.rdv * s, b.rdu * s + b.rdv * c);
        (p, d)
    }

    /// Feed the cursor (run space, or None when it's away). Called once per frame.
    pub fn poke(&mut self, cursor: Option<(f32, f32)>, dt: f32, u_of_bulb: &[f32]) {
        let Some(c) = cursor else {
            self.last_cursor = None;
            return;
        };
        let Some(last) = self.last_cursor.replace(c) else { return };
        let dt = dt.max(1.0 / 240.0);
        let (mut cvu, mut cvv) = ((c.0 - last.0) / dt, (c.1 - last.1) / dt);
        let sp = (cvu * cvu + cvv * cvv).sqrt();
        let max = 5000.0 * self.scale;
        if sp < 30.0 * self.scale {
            return;
        }
        if sp > max {
            cvu *= max / sp;
            cvv *= max / sp;
        }
        // distance from point to the swept cursor segment, so fast flicks don't tunnel
        let seg = |px: f32, py: f32| -> f32 {
            let (ax, ay, bx, by) = (last.0, last.1, c.0, c.1);
            let (dx, dy) = (bx - ax, by - ay);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 { (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
            let (qx, qy) = (ax + dx * t - px, ay + dy * t - py);
            (qx * qx + qy * qy).sqrt()
        };
        let mut hit = false;
        // wire
        let r = 18.0 * self.scale;
        let vs: Vec<f32> = self.nodes.iter().map(|n| self.rest_v(n.u)).collect();
        for (n, rv) in self.nodes.iter_mut().zip(vs) {
            if n.pinned {
                continue;
            }
            let d = seg(n.u + n.ou, rv + n.ov);
            if d < r {
                let f = (1.0 - d / r).powi(2);
                n.vu += cvu * f * 0.08;
                n.vv += cvv * f * 0.16;
                hit = true;
            }
        }
        // bulbs
        for i in 0..self.bulbs.len() {
            let ((pu, pv), (du, dv)) = self.bulb_pose(i, u_of_bulb[i]);
            let b = &mut self.bulbs[i];
            let rb = b.reach * 0.75 + 6.0 * self.scale;
            let (cu, cv) = (pu + du * b.reach, pv + dv * b.reach);
            let d = seg(cu, cv);
            if d < rb {
                let f = (1.0 - d / rb).powf(1.5);
                let torque = du * cvv - dv * cvu; // cross(dir, cursor velocity)
                b.omega += torque / b.reach * f * 0.36;
                hit = true;
            }
        }
        if hit {
            self.awake = true;
        }
    }

    /// Advance the simulation by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        if !self.awake {
            return;
        }
        let dt = dt.min(0.05);
        let steps = (dt / SUB_DT).ceil().max(1.0) as usize;
        let h = dt / steps as f32;
        let n = self.nodes.len();
        let (k_u, k_v, tension, damp) = (260.0f32, 120.0f32, 3200.0f32, 8.5f32);
        let (g, bdamp) = (110.0f32, 2.6f32);
        let mut acc = vec![(0.0f32, 0.0f32); n];
        for _ in 0..steps {
            for i in 0..n {
                let nd = &self.nodes[i];
                if nd.pinned {
                    acc[i] = (0.0, 0.0);
                    continue;
                }
                let (pu, pv) = if i > 0 { (self.nodes[i - 1].ou, self.nodes[i - 1].ov) } else { (0.0, 0.0) };
                let (qu, qv) = if i + 1 < n { (self.nodes[i + 1].ou, self.nodes[i + 1].ov) } else { (0.0, 0.0) };
                acc[i] = (
                    -k_u * nd.ou + tension * (pu + qu - 2.0 * nd.ou) - damp * nd.vu,
                    -k_v * nd.ov + tension * (pv + qv - 2.0 * nd.ov) - damp * nd.vv,
                );
            }
            for (nd, a) in self.nodes.iter_mut().zip(&acc) {
                if nd.pinned {
                    continue;
                }
                nd.vu += a.0 * h;
                nd.vv += a.1 * h;
                nd.ou += nd.vu * h;
                nd.ov += nd.vv * h;
            }
            for i in 0..self.bulbs.len() {
                let (avu, avv) = self.anchor_vel(&self.bulbs[i]);
                let b = &mut self.bulbs[i];
                let (au, av) = ((avu - b.last_au) / h, (avv - b.last_av) / h);
                b.last_au = avu;
                b.last_av = avv;
                let (s, c) = b.theta.sin_cos();
                let (du, dv) = (b.rdu * c - b.rdv * s, b.rdu * s + b.rdv * c);
                let cross = du * av - dv * au;
                let alpha = -g * b.theta.sin() - bdamp * b.omega - cross / b.reach * 0.6;
                b.omega = (b.omega + alpha * h).clamp(-40.0, 40.0);
                b.theta += b.omega * h;
                // can't swing up through the wire
                let lim = 2.5;
                if b.theta.abs() > lim {
                    b.theta = b.theta.signum() * lim;
                    b.omega *= -0.3;
                }
            }
        }
        // go to sleep once everything has settled
        let still_nodes = self
            .nodes
            .iter()
            .all(|n| n.ou.abs() < 0.08 && n.ov.abs() < 0.08 && n.vu.abs() < 1.0 && n.vv.abs() < 1.0);
        let still_bulbs = self.bulbs.iter().all(|b| b.theta.abs() < 0.003 && b.omega.abs() < 0.02);
        if still_nodes && still_bulbs {
            for nd in &mut self.nodes {
                nd.ou = 0.0;
                nd.ov = 0.0;
                nd.vu = 0.0;
                nd.vv = 0.0;
            }
            for b in &mut self.bulbs {
                b.theta = 0.0;
                b.omega = 0.0;
                b.last_au = 0.0;
                b.last_av = 0.0;
            }
            self.awake = false;
        }
    }
}
