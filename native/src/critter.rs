//! The yard's animals: a reindeer and two dogs, drawn from one small rig.
//!
//! Gait is driven by distance travelled, never by the clock, so a planted hoof
//! stays exactly where it touched down whatever the speed or frame rate. Swing
//! feet leave and land with zero ground speed (their swing curve's ends match the
//! stance slide), knees bend one fixed way through 2-bone IK so joints never flip,
//! and every stride blends smoothly between walk and gallop and down to standing.

use crate::ink::{self, hex, lerp, mix, shade, Ink, Rgba, Xf};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Breed {
    Reindeer,
    /// the little black dog from the download page
    BlackDog,
    /// the white pup in a cone
    ConePup,
    /// big, dark, slow, with broad flat antlers
    Moose,
    /// a reindeer with a glowing red nose
    Rudolph,
}

impl Breed {
    pub fn from_u8(v: u8) -> Breed {
        match v {
            1 => Breed::BlackDog,
            2 => Breed::ConePup,
            3 => Breed::Moose,
            4 => Breed::Rudolph,
            _ => Breed::Reindeer,
        }
    }
    pub fn to_u8(self) -> u8 {
        match self {
            Breed::Reindeer => 0,
            Breed::BlackDog => 1,
            Breed::ConePup => 2,
            Breed::Moose => 3,
            Breed::Rudolph => 4,
        }
    }
    pub fn is_dog(self) -> bool {
        matches!(self, Breed::BlackDog | Breed::ConePup)
    }
    /// Distance covered by one full gait cycle (local units), walking .. galloping.
    pub fn stride(self, run: f32) -> f32 {
        if self.is_dog() {
            lerp(17.0, 34.0, run)
        } else {
            lerp(34.0, 64.0, run)
        }
    }
    pub fn walk_speed(self) -> f32 {
        match self {
            Breed::Moose => 24.0,
            _ if self.is_dog() => 34.0,
            _ => 30.0,
        }
    }
    pub fn run_speed(self) -> f32 {
        match self {
            Breed::Moose => 95.0,
            _ if self.is_dog() => 115.0,
            _ => 120.0,
        }
    }
    /// Half the body length, for spacing and ground sampling.
    pub fn half_len(self) -> f32 {
        if self.is_dog() {
            12.0
        } else {
            18.0
        }
    }
    /// Head height above the ground, local units.
    pub fn height(self) -> f32 {
        if self.is_dog() {
            26.0
        } else {
            58.0
        }
    }
}

/// Everything about how an animal stands this frame.
#[derive(Clone, Copy, Default, Debug)]
pub struct Pose {
    /// gait cycle position (keeps counting up)
    pub phase: f32,
    /// 0 walk .. 1 gallop
    pub run: f32,
    /// 0 standing still .. 1 full stride
    pub amp: f32,
    /// flying (the sleigh team): no ground under the hooves
    pub air: bool,
    /// dogs sitting, 0..1
    pub sit: f32,
    /// head down to the snow (grazing, sniffing), 0..1
    pub graze: f32,
    /// a dog's play bow, 0..1
    pub bow: f32,
    /// extra head angle, radians (negative looks up)
    pub look: f32,
    pub tail: f32,
    pub ear: f32,
    pub blink: bool,
    /// a little vertical hop, local units (negative is up)
    pub hop: f32,
    /// 0..1 crouched, gathering itself to jump
    pub crouch: f32,
    /// 0..1 mid-jump: front legs tucked up, hind legs stretched back
    pub leap: f32,
    /// -1 falling .. 1 rising, tips the nose up or down mid-jump
    pub climb: f32,
    /// seconds, for small idle motions
    pub t: f32,
    /// per-animal variety
    pub seed: u32,
    /// what eating does to it
    pub act: crate::feast::Act,
}

struct Leg {
    hip: (f32, f32),
    l1: f32,
    l2: f32,
    w1: f32,
    w2: f32,
    /// +1 joint points forward (front knees), -1 backward (hocks)
    bend: f32,
    walk_off: f32,
    run_off: f32,
    near: bool,
    front: bool,
}

fn legs(b: Breed) -> [Leg; 4] {
    // walk: lateral sequence (LH, LF, RH, RF); gallop: rotary, hinds then fronts
    let mk = |hip, l1, l2, w1, w2, bend, walk_off, run_off, near, front| Leg { hip, l1, l2, w1, w2, bend, walk_off, run_off, near, front };
    match b {
        _ if !b.is_dog() => [
            mk((-11.5, 4.0), 10.0, 11.2, 5.6, 2.5, -1.0, 0.0, 0.0, false, false),
            mk((10.5, 5.0), 9.6, 10.6, 4.0, 2.4, 1.0, 0.25, 0.52, false, true),
            mk((-9.5, 4.5), 10.0, 11.2, 5.6, 2.5, -1.0, 0.5, 0.11, true, false),
            mk((8.5, 5.5), 9.6, 10.6, 4.0, 2.4, 1.0, 0.75, 0.63, true, true),
        ],
        _ => [
            mk((-8.0, 4.0), 4.9, 5.0, 4.0, 3.3, -1.0, 0.0, 0.0, false, false),
            mk((8.0, 4.0), 4.8, 5.0, 3.6, 3.2, 1.0, 0.25, 0.5, false, true),
            mk((-6.5, 4.0), 4.9, 5.0, 4.0, 3.3, -1.0, 0.5, 0.1, true, false),
            mk((6.5, 4.0), 4.8, 5.0, 3.6, 3.2, 1.0, 0.75, 0.6, true, true),
        ],
    }
}

/// Foot position relative to its hip's rest spot for gait position `p` (0..1):
/// (forward offset, lift).
fn foot(p: f32, duty: f32, stride: f32, lift: f32) -> (f32, f32) {
    let reach = stride * duty;
    if p < duty {
        // planted: slides back exactly as fast as the body moves forward
        (reach * (0.5 - p / duty), 0.0)
    } else {
        let s = (p - duty) / (1.0 - duty);
        // Hermite from back to front whose end slopes equal the stance slide, so the
        // foot peels off and touches down with no jolt
        let (x0, x1) = (-reach * 0.5, reach * 0.5);
        let m = -stride * (1.0 - duty);
        let (s2, s3) = (s * s, s * s * s);
        let x = (2.0 * s3 - 3.0 * s2 + 1.0) * x0 + (s3 - 2.0 * s2 + s) * m + (-2.0 * s3 + 3.0 * s2) * x1 + (s3 - s2) * m;
        let up = (s * PI).sin();
        (x, lift * up * up.sqrt())
    }
}

/// Two-bone IK: the knee for a hip and a foot target.
fn ik(hip: (f32, f32), target: (f32, f32), l1: f32, l2: f32, bend: f32) -> ((f32, f32), (f32, f32)) {
    let (dx, dy) = (target.0 - hip.0, target.1 - hip.1);
    let d0 = (dx * dx + dy * dy).sqrt().max(1e-3);
    let d = d0.clamp((l1 - l2).abs() + 0.01, l1 + l2 - 0.01);
    let (ux, uy) = (dx / d0, dy / d0);
    let a = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d);
    let h = (l1 * l1 - a * a).max(0.0).sqrt();
    let (px, py) = (hip.0 + ux * a, hip.1 + uy * a);
    let knee = (px + uy * h * bend, py - ux * h * bend);
    let foot = (hip.0 + ux * d, hip.1 + uy * d);
    (knee, foot)
}

fn frac(x: f32) -> f32 {
    x - x.floor()
}

struct Look {
    coat: Rgba,
    coat_far: Rgba,
    belly: Rgba,
    curl: Rgba,
    dark: Rgba,
    eye: Rgba,
    ink: Rgba,
}

fn look(b: Breed, seed: u32, far: bool) -> Look {
    let v = 0.92 + 0.16 * crate::anim::hash(seed, 11);
    match b {
        Breed::Moose => {
            let coat = if far { hex(0x3a2619) } else { shade(hex(0x4f3425), v) };
            Look { coat, coat_far: shade(coat, 0.8), belly: shade(hex(0x7d604a), v), curl: coat, dark: hex(0x1d130d), eye: hex(0x120c08), ink: hex(0x1a110b) }
        }
        Breed::Reindeer | Breed::Rudolph => {
            let coat = if far { hex(0x6d4630) } else { shade(hex(0x8b5a3c), v) };
            Look { coat, coat_far: shade(coat, 0.78), belly: shade(hex(0xc99d75), v), curl: coat, dark: hex(0x2a1a12), eye: hex(0x1a120d), ink: hex(0x24170f) }
        }
        Breed::BlackDog => Look {
            coat: hex(0x1d1d22),
            coat_far: hex(0x141418),
            belly: hex(0xf4f2ee),
            curl: hex(0x34343e),
            dark: hex(0x050507),
            eye: hex(0x000000),
            ink: hex(0x07070a),
        },
        Breed::ConePup => Look {
            coat: hex(0xf7f2ea),
            coat_far: hex(0xdcd3c4),
            belly: hex(0xffffff),
            curl: hex(0xebe2d2),
            dark: hex(0x2a211b),
            eye: hex(0x2a211b),
            ink: hex(0x8a7860),
        },
    }
}

/// Body frame for this pose, in the animal's root frame (feet on y = 0, facing +x).
pub fn body_frame(b: Breed, p: &Pose) -> Xf {
    let dog = b.is_dog();
    let center = if dog { (0.0, -13.0) } else { (0.0, -24.0) };
    let tau = p.phase * TAU;
    // two small bobs a cycle walking, one bigger bound galloping
    let walk_bob = 0.5 - 0.5 * (2.0 * tau).cos();
    let run_bob = 0.5 - 0.5 * (tau + 0.6).cos();
    let size = if dog { 0.5 } else { 1.0 };
    let bob = -p.amp * size * lerp(0.9 * walk_bob, 3.2 * run_bob, p.run);
    let pitch_run = p.amp * p.run * 0.07 * (tau + 2.2).sin();
    // sitting tips the front up around the hind hips; a play bow tips it down
    let pivot = if dog { (-7.5, -9.0) } else { (-10.0, -20.0) };
    let pitch = pitch_run - 0.5 * p.sit + 0.36 * p.bow - 0.32 * p.climb * p.leap + 0.08 * p.crouch;
    let drop = (if dog { 4.0 } else { 6.0 }) * p.sit + 2.0 * p.bow + (if dog { 3.5 } else { 6.5 }) * p.crouch;
    let mut xf = Xf { x: pivot.0, y: pivot.1 + bob + drop + p.hop, ..Xf::ID };
    let (s, c) = pitch.sin_cos();
    xf = xf.then(&Xf { a: c, b: s, c: -s, d: c, x: 0.0, y: 0.0 });
    xf.then(&Xf { x: center.0 - pivot.0, y: center.1 - pivot.1, ..Xf::ID })
}

/// Where the head is and how it's turned, in the root's units: for putting a hat on
/// it, or lights in its antlers. Origin at the middle of the head, +x towards the nose.
pub fn head_xf(b: Breed, p: &Pose) -> Xf {
    let dog = b.is_dog();
    let bf = body_frame(b, p);
    let (head_up, head_down) = if dog { ((12.0, -7.5), (15.5, 7.5)) } else { ((18.0, -14.5), (24.0, 15.5)) };
    let nod = p.amp * (if dog { 0.6 } else { 1.0 }) * (p.phase * TAU * 2.0 + 0.8).sin() * lerp(1.0, 0.4, p.run);
    let g = p.graze;
    let hx = lerp(head_up.0, head_down.0, g);
    let hy = lerp(head_up.1, head_down.1, g) + nod;
    let head_rot = lerp(if dog { 0.0 } else { 0.22 }, if dog { 0.75 } else { 1.15 }, g) + p.look + p.run * p.amp * 0.12;
    let head = bf.apply(hx, hy);
    let (s, c) = head_rot.sin_cos();
    Xf { x: head.0, y: head.1, ..Xf::ID }.then(&Xf { a: c, b: s, c: -s, d: c, x: 0.0, y: 0.0 }).then(&p.act.head())
}

/// The middle of the back, where something could ride, in the root's units.
pub fn back_xf(b: Breed, p: &Pose) -> Xf {
    let bf = body_frame(b, p);
    let at = if b.is_dog() { (-1.0, -7.5) } else if b == Breed::Moose { (-3.0, -9.0) } else { (-2.0, -8.4) };
    bf.then(&Xf { x: at.0, y: at.1, ..Xf::ID })
}

/// Draw one animal into `ink`, whose transform already places its root
/// (ground under the middle of the body, facing +x, one local unit per DIP).
pub fn draw(ink: &mut Ink, gpu: &crate::gfx::Gpu, b: Breed, p: &Pose, far: bool) {
    let lk = look(b, p.seed, far);
    let root = ink.xf;
    let line = ink.line;
    let fade = ink.fade;
    ink.begin(root, lk.ink, line, fade);
    let dog = b.is_dog();
    let bf = body_frame(b, p);
    let run = p.run;
    let duty = lerp(0.62, 0.38, run);
    let stride = b.stride(run);
    let lift = if dog { lerp(2.6, 4.6, run) } else { lerp(4.5, 8.5, run) } * if p.air { 1.6 } else { 1.0 };
    let ls = legs(b);
    let var = crate::anim::hash(p.seed, 5);

    // leg joints for this frame
    let mut joints = [((0.0, 0.0), (0.0, 0.0), (0.0, 0.0)); 4];
    for (i, l) in ls.iter().enumerate() {
        let hip = bf.apply(l.hip.0, l.hip.1);
        let rest_x = l.hip.0 + if l.front { 1.0 } else { 0.0 };
        let ph = frac(p.phase + lerp(l.walk_off, l.run_off, run));
        let (mut fx, mut fy) = foot(ph, duty, stride, lift);
        fx *= p.amp;
        fy *= p.amp.min(1.0);
        let mut target = (rest_x + fx, -fy);
        if p.air {
            // flying: legs reach and tuck around a virtual ground under the hips
            let reach = (l.l1 + l.l2) * 0.86;
            target = (rest_x + fx * 1.1, hip.1 + reach - fy * 1.2);
        }
        if p.leap > 0.0 {
            // mid-jump: front legs fold up under the chest, hind legs push out behind
            let reach = l.l1 + l.l2;
            let tuck = if l.front { (hip.0 + reach * 0.3, hip.1 + reach * 0.55) } else { (hip.0 - reach * 0.45, hip.1 + reach * 0.8) };
            target = (lerp(target.0, tuck.0, p.leap), lerp(target.1, tuck.1, p.leap));
        }
        if !l.front && p.sit > 0.0 {
            let sit_t = (hip.0 + 4.5, 0.0);
            target = (lerp(target.0, sit_t.0, p.sit), lerp(target.1, sit_t.1, p.sit));
        }
        if l.front && p.bow > 0.0 {
            target.0 += 4.0 * p.bow;
        }
        let (knee, ft) = ik(hip, target, l.l1, l.l2, l.bend);
        joints[i] = (hip, knee, ft);
    }

    let draw_leg = |ink: &mut Ink, l: &Leg, j: ((f32, f32), (f32, f32), (f32, f32)), col: Rgba, hoof: Rgba| {
        let (hip, knee, ft) = j;
        ink.line(hip.0, hip.1, knee.0, knee.1, l.w1, col);
        ink.line(knee.0, knee.1, ft.0, ft.1, l.w2, col);
        if dog {
            ink.ell(ft.0 + 0.9, ft.1 - 0.9, 2.1, 1.4, col);
        } else {
            ink.line(ft.0 - 0.3, ft.1 - 1.4, ft.0 + 0.6, ft.1 - 0.4, 2.7, hoof);
        }
    };

    // far legs behind everything
    for (i, l) in ls.iter().enumerate() {
        if !l.near {
            draw_leg(ink, l, joints[i], lk.coat_far, lk.dark);
        }
    }

    // head placement in body frame: upright .. down to the snow
    let (head_up, head_down, shoulder) = if dog { ((12.0, -7.5), (15.5, 7.5), (7.0, -2.0)) } else { ((18.0, -14.5), (24.0, 15.5), (10.5, -4.0)) };
    let nod = p.amp * (if dog { 0.6 } else { 1.0 }) * (p.phase * TAU * 2.0 + 0.8).sin() * lerp(1.0, 0.4, run);
    let g = p.graze;
    let hx = lerp(head_up.0, head_down.0, g);
    let hy = lerp(head_up.1, head_down.1, g) + nod;
    let head_rot = lerp(if dog { 0.0 } else { 0.22 }, if dog { 0.75 } else { 1.15 }, g) + p.look + run * p.amp * 0.12;
    let head = bf.apply(hx, hy);
    let sh = bf.apply(shoulder.0, shoulder.1);

    // tail
    {
        ink.save();
        ink.xf = root.then(&bf);
        if dog {
            ink.translate(-9.5, -4.0);
            ink.rotate(-0.35 + p.tail);
            ink.path(&[(0.0, 0.0), (-3.5, -4.5), (-3.0, -9.0)], 2.8, lk.coat);
            ink.circle(-2.6, -9.4, 2.7, lk.curl);
        } else {
            ink.translate(-15.5, -4.0);
            ink.rotate(-0.55 + p.tail);
            ink.ell(-1.6, 0.0, 3.2, 2.0, hex(0xf6f4ef));
        }
        ink.restore();
    }

    // body
    {
        ink.save();
        ink.xf = root.then(&bf);
        if dog {
            ink.ell(0.0, 0.0, 10.5, 6.6, lk.coat);
            ink.circle(8.6, 0.6, 4.6, lk.coat);
            ink.circle(-8.6, -0.2, 4.6, lk.coat);
            // curly coat along the back makes the fluffy silhouette
            for k in 0..6 {
                let x = -9.5 + k as f32 * 3.9;
                let y = -5.6 + 0.7 * ((k * 7 + 3) % 3) as f32 * 0.5;
                ink.circle(x, y, 2.9, lk.coat);
            }
            ink.details(true);
            for k in 0..5 {
                let x = -7.5 + k as f32 * 3.9;
                ink.circle(x, -4.6 + (k % 2) as f32 * 1.2, 1.5, lk.curl);
                ink.circle(x + 1.8, -0.8 + (k % 2) as f32 * 1.5, 1.2, lk.curl);
            }
            ink.details(false);
        } else {
            ink.ell(0.0, 0.0, 15.0, 8.4, lk.coat);
            ink.ell(10.0, -0.5, 7.6, 8.0, lk.coat);
            if b == Breed::Moose {
                ink.ell_rot(8.0, -6.5, 7.5, 5.0, -0.2, lk.coat);
            }
            ink.ell(-10.5, -0.8, 7.8, 7.6, lk.coat);
            ink.details(true);
            ink.ell(1.0, 4.0, 11.5, 3.6, lk.belly);
            ink.ell(-12.5, 1.5, 4.2, 4.4, mix(lk.coat, lk.belly, 0.35));
            ink.details(false);
        }
        ink.restore();
    }

    // neck
    {
        let w = if dog { 7.0 } else { 7.0 };
        let mid = ((sh.0 + head.0) * 0.5, (sh.1 + head.1) * 0.5);
        ink.line(sh.0, sh.1, head.0 - 1.0, head.1 + 1.5, w, lk.coat);
        if !dog {
            // pale ruff at the throat
            ink.details(true);
            ink.line(sh.0 + 2.5, sh.1 + 3.0, mid.0 + 1.5, mid.1 + 2.0, 3.0, mix(lk.coat, lk.belly, 0.6));
            ink.details(false);
            // collar and bell
            let collar = (lerp(sh.0, head.0, 0.38), lerp(sh.1, head.1, 0.38));
            let kind = if b == Breed::Moose { 9 } else if b == Breed::Rudolph { 0 } else { (var * 3.0) as u32 };
            if kind < 2 && !far {
                let col = if kind == 0 { hex(0xc23a2f) } else { hex(0x2f6e52) };
                let (dx, dy) = (head.0 - sh.0, head.1 - sh.1);
                let n = (dx * dx + dy * dy).sqrt().max(0.01);
                let (px, py) = (-dy / n * 3.6, dx / n * 3.6);
                ink.line(collar.0 - px, collar.1 - py, collar.0 + px, collar.1 + py, 2.6, col);
                let sw = 0.5 * (p.t * 7.0).sin() * p.amp + 0.25 * p.run;
                let bx = collar.0 + px + sw;
                let by = collar.1 + py + 2.0;
                ink.circle(bx, by, 1.8, hex(0xe3b34c));
            }
        }
    }

    // head
    {
        ink.save();
        ink.xf = root;
        ink.translate(head.0, head.1);
        ink.rotate(head_rot);
        p.act.nod(ink, 0.0, 0.0);
        if dog {
            draw_dog_head(ink, b, &lk, p);
        } else {
            draw_deer_head(ink, b, &lk, p, var);
        }
        ink.restore();
    }

    // near legs over the body
    for (i, l) in ls.iter().enumerate() {
        if l.near {
            draw_leg(ink, l, joints[i], lk.coat, lk.dark);
        }
    }
    ink.flush(gpu);

    // the cone sits over everything, see-through
    if b == Breed::ConePup {
        ink.begin(root, lk.ink, line, fade);
        ink.translate(head.0, head.1);
        ink.rotate(head_rot);
        p.act.nod(ink, 0.0, 0.0);
        ink.details(true);
        let cone = [(-0.5, -6.8), (-0.5, 6.8), (11.0, 12.0), (11.0, -12.5)];
        ink.poly(&cone, [0.86, 0.92, 0.97, 0.30]);
        let rim = [0.72, 0.80, 0.88, 0.9];
        ink.line(11.0, -12.5, 11.0, 12.0, 1.4, rim);
        ink.line(-0.5, -6.8, 11.0, -12.5, 0.8, ink::alpha(rim, 0.7));
        ink.line(-0.5, 6.8, 11.0, 12.0, 0.8, ink::alpha(rim, 0.7));
        ink.line(-0.5, -6.8, -0.5, 6.8, 1.0, ink::alpha(rim, 0.8));
        ink.flush(gpu);
    }
    if p.act.on {
        let outer = ink.figure_transform.take();
        ink.begin(root, lk.ink, line * 0.85, fade);
        crate::feast::garnish_pet(ink, gpu, b, p, &[]);
        ink.flush(gpu);
        ink.figure_transform = outer;
    }
    ink.xf = root;
}

fn eye(ink: &mut Ink, x: f32, y: f32, r: f32, col: Rgba, p: &Pose) {
    if p.act.joy {
        crate::feast::happy_eye(ink, x, y, r * 1.35, col);
    } else if p.blink {
        ink.line(x - r, y, x + r, y, r * 0.6, col);
    } else {
        ink.circle(x, y, r, col);
        ink.circle(x + r * 0.35, y - r * 0.4, r * 0.32, hex(0xffffff));
    }
}

fn draw_deer_head(ink: &mut Ink, b: Breed, lk: &Look, p: &Pose, var: f32) {
    if b == Breed::Moose {
        draw_moose_head(ink, lk, p, var);
        return;
    }
    let ant = 0.88 + 0.26 * var;
    let antler = hex(0xe4d1a8);
    let beam = |ink: &mut Ink, ox: f32, oy: f32, col: Rgba| {
        let s = ant;
        let pts = [(-1.5 + ox, -3.6 + oy), (-4.0 * s + ox, -10.0 * s + oy), (-8.0 * s + ox, -14.5 * s + oy), (-12.0 * s + ox, -16.0 * s + oy)];
        ink.path(&pts, 1.6, col);
        ink.line(pts[1].0, pts[1].1, -1.0 * s + ox, -14.0 * s + oy, 1.4, col);
        ink.line(pts[2].0, pts[2].1, -6.5 * s + ox, -19.5 * s + oy, 1.3, col);
        ink.line(-10.4 * s + ox, -15.6 * s + oy, -11.2 * s + ox, -20.5 * s + oy, 1.2, col);
    };
    beam(ink, 2.2, 0.4, shade(antler, 0.82));
    beam(ink, 0.0, 0.0, antler);
    // ear flicks now and then
    ink.ell_rot(-3.4, -2.6, 3.4, 1.5, -0.45 + p.ear, lk.coat);
    ink.ell(0.0, 0.0, 5.6, 4.4, lk.coat);
    ink.ell(5.0, 1.6, 3.8, 2.9, lk.coat);
    if p.act.cheek > 0.05 {
        // a cheekful
        let r = 2.8 * p.act.cheek * (1.0 + 0.12 * (p.act.t * 13.0).sin());
        ink.circle(2.2, 2.6, r, lk.coat);
    }
    ink.details(true);
    ink.ell(5.6, 2.1, 3.0, 2.0, shade(lk.coat, 0.82));
    if b == Breed::Rudolph {
        ink.details(false);
        ink.circle(8.6, 1.0, 2.0, hex(0xe0242a));
        ink.details(true);
        ink.circle(8.0, 0.3, 0.6, hex(0xffb0a8));
        ink.glow(8.6, 1.0, 9.0 + 1.5 * (p.t * 2.2).sin(), hex(0xff3a30), 0.7);
    } else {
        ink.ell(8.4, 1.0, 1.6, 1.35, lk.dark);
    }
    eye(ink, 1.3, -1.3, 1.1, lk.eye, p);
    ink.details(false);
}

/// A moose's head: broad flat antlers, a long overhanging muzzle and the bell
/// hanging under the throat.
fn draw_moose_head(ink: &mut Ink, lk: &Look, p: &Pose, var: f32) {
    let antler = hex(0xd9c49a);
    let s = 0.9 + 0.2 * var;
    // a broad flat palm sweeping back and up off each side of the head, its outer
    // edge broken into a row of points
    let palm = |ink: &mut Ink, ox: f32, oy: f32, col: Rgba| {
        let pts = [
            (-0.5, -3.0),
            (-3.5, -6.5),
            (-2.0, -10.0),
            (-1.0, -14.5),
            (-3.4, -12.6),
            (-4.6, -17.0),
            (-6.4, -13.8),
            (-8.4, -17.6),
            (-9.8, -14.2),
            (-12.4, -17.0),
            (-13.2, -13.2),
            (-16.6, -14.4),
            (-15.6, -10.6),
            (-19.0, -10.4),
            (-16.4, -7.4),
            (-11.0, -6.0),
            (-5.6, -4.6),
            (-2.4, -1.6),
        ];
        let v: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| (x * s + ox, y * s + oy)).collect();
        ink.poly(&v, col);
    };
    palm(ink, 3.0, -0.6, shade(antler, 0.78));
    palm(ink, 0.0, 0.0, antler);
    ink.ell_rot(-3.0, -2.4, 3.0, 1.6, -0.5 + p.ear, lk.coat);
    // the bell under the chin
    ink.ell(1.5, 6.5, 1.6, 3.4, lk.coat);
    ink.ell(0.0, 0.0, 6.0, 4.8, lk.coat);
    ink.ell_rot(7.0, 2.6, 5.0, 3.4, 0.25, lk.coat);
    if p.act.cheek > 0.05 {
        // a cheekful
        let r = 3.4 * p.act.cheek * (1.0 + 0.12 * (p.act.t * 13.0).sin());
        ink.circle(3.6, 3.8, r, lk.coat);
    }
    ink.details(true);
    ink.ell_rot(8.5, 3.8, 3.0, 1.8, 0.25, shade(lk.coat, 0.75));
    ink.ell(10.6, 3.2, 0.9, 0.7, lk.dark);
    eye(ink, 1.4, -1.6, 1.05, lk.eye, p);
    ink.details(false);
}

fn draw_dog_head(ink: &mut Ink, b: Breed, lk: &Look, p: &Pose) {
    ink.circle(0.0, 0.0, 6.0, lk.coat);
    ink.circle(-2.2, -4.4, 2.7, lk.coat);
    ink.circle(1.6, -5.0, 2.5, lk.coat);
    ink.ell(5.2, 1.8, 3.5, 2.8, lk.coat);
    if p.act.cheek > 0.05 {
        // a cheekful
        let r = 3.0 * p.act.cheek * (1.0 + 0.12 * (p.act.t * 13.0).sin());
        ink.circle(2.8, 3.0, r, lk.coat);
    }
    ink.details(true);
    ink.circle(-1.6, -4.6, 1.3, lk.curl);
    ink.circle(1.8, -4.8, 1.1, lk.curl);
    if b == Breed::BlackDog {
        ink.ell(4.6, 4.0, 3.0, 1.6, lk.belly);
    } else {
        ink.ell(5.4, 1.4, 2.6, 2.0, ink::mix(lk.coat, hex(0xe9d7bd), 0.5));
    }
    ink.ell(8.5, 1.1, 1.45, 1.2, lk.dark);
    eye(ink, 2.2, -0.9, 1.15, lk.eye, p);
    ink.details(false);
    // floppy ear swings with every step
    ink.ell_rot(-2.4, 2.6, 2.9, 5.6, 0.22 + p.ear, lk.curl);
    ink.details(true);
    ink.ell_rot(-2.0, 3.6, 1.3, 3.0, 0.22 + p.ear, ink::mix(lk.curl, lk.coat, 0.5));
    ink.details(false);
}
