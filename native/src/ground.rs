//! Standing, walking, jumping and falling on the yard's ground.
//!
//! Everything in the yard that moves on legs uses this, so a new animal gets the same
//! behaviour for free: it follows the snow, jumps up onto the taskbar or down off it
//! (crouch, leap, land), turns back from steps too tall to jump, and falls when there
//! is nothing under it. The ground is the real surface (drift and snow-capped taskbar
//! icons, nothing bridged), the same one the snowballs and presents land on.

use crate::ink::Spring;
use crate::snow::Pile;

/// Downward acceleration, DIP/s² (times the monitor scale).
pub const GRAVITY: f32 = 1300.0;
/// How long the crouch before a jump lasts, seconds.
const WIND_UP: f32 = 0.16;

/// The highest surface under `x - half .. x + half`.
pub fn stand(pile: &Pile, x: f32, half: f32) -> f32 {
    pile.support_y(x - half, x + half)
}

/// What a creature's legs can do, in px (already scaled).
#[derive(Clone, Copy)]
pub struct Legs {
    /// half the length of its body: where its front and back feet are
    pub half: f32,
    /// the tallest step it simply walks up or down
    pub step: f32,
    /// the tallest step it can jump up
    pub jump: f32,
    /// how far its feet sink into the powder
    pub sink: f32,
    /// its top speed, px/s: a jump never launches it faster than this
    pub top_speed: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    None,
    /// crouching to jump (it holds still meanwhile)
    Crouch,
    /// came down; how fast it was falling, px/s
    Land(f32),
    /// a step too tall to jump: it should turn back
    Blocked,
}

#[derive(Clone, Copy, Default)]
pub struct Feet {
    ground: Spring,
    vy: f32,
    air: bool,
    placed: bool,
    wind_up: f32,
    take_off: (f32, f32),
    /// 0..1 how deep the crouch before a jump is (for drawing)
    pub crouch: f32,
}

impl Feet {
    pub fn in_air(&self) -> bool {
        self.air
    }
    pub fn busy(&self) -> bool {
        self.air || self.wind_up > 0.0
    }
    /// Vertical speed, px/s (negative is up).
    pub fn vy(&self) -> f32 {
        self.vy
    }

    /// Put it down on the ground at `x` right away.
    pub fn place(&mut self, pile: &Pile, legs: &Legs, x: f32, y: &mut f32) {
        *y = stand(pile, x, legs.half * 0.5) + legs.sink;
        self.ground = Spring::new(*y);
        self.placed = true;
        self.air = false;
    }

    /// Throw it into the air (out of a present, say).
    pub fn launch(&mut self, vx: &mut f32, nvx: f32, nvy: f32) {
        *vx = nvx;
        self.vy = nvy;
        self.air = true;
        self.placed = true;
        self.wind_up = 0.0;
    }

    /// Move one frame toward walking speed `want` (px/s, signed) with acceleration `acc`,
    /// facing `facing` (+1 right, -1 left). It only ever jumps the way it faces.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, pile: &Pile, legs: &Legs, x: &mut f32, y: &mut f32, vx: &mut f32, want: f32, facing: f32, acc: f32, dt: f32, sc: f32, w: f32) -> Event {
        let g = GRAVITY * sc;
        let (lo, hi) = (legs.half + 4.0 * sc, w - legs.half - 4.0 * sc);
        let under = |x: f32| stand(pile, x, legs.half * 0.5) + legs.sink;
        if !self.placed {
            self.place(pile, legs, *x, y);
        }

        // crouching, about to spring
        if self.wind_up > 0.0 {
            self.wind_up -= dt;
            self.crouch = (self.crouch + dt / (WIND_UP * 0.6)).min(1.0);
            *vx = 0.0;
            if self.wind_up <= 0.0 {
                self.wind_up = 0.0;
                *vx = self.take_off.0;
                self.vy = self.take_off.1;
                self.air = true;
            } else {
                return Event::Crouch;
            }
        } else {
            self.crouch = (self.crouch - dt * 6.0).max(0.0);
        }

        if self.air {
            self.vy = (self.vy + g * dt).min(1400.0 * sc);
            let nx = (*x + *vx * dt).clamp(lo, hi);
            // against the face of a step: ride up it while rising, slide down it falling
            if under(nx) < *y - 2.0 * sc {
                if self.vy > 0.0 {
                    *vx = 0.0;
                }
            } else {
                *x = nx;
            }
            *y += self.vy * dt;
            let floor = under(*x);
            if self.vy > 0.0 && *y >= floor {
                let impact = self.vy;
                // feet plant: it doesn't skate on after landing
                *vx *= 0.35;
                *y = floor;
                self.ground = Spring::new(floor);
                self.vy = 0.0;
                self.air = false;
                return Event::Land(impact);
            }
            return Event::None;
        }

        *vx = toward(*vx, want, acc * dt);
        let dir = if *vx > 0.0 {
            1.0
        } else if *vx < 0.0 {
            -1.0
        } else {
            0.0
        };
        let nx = (*x + *vx * dt).clamp(lo, hi);
        if dir != 0.0 {
            // what the front feet are about to step onto
            let here = under(*x);
            let ahead = stand(pile, nx + dir * legs.half, legs.half * 0.2) + legs.sink;
            let rise = here - ahead;
            let big = rise > legs.step || -rise > legs.step;
            if rise > legs.jump || (big && (dir != facing || want * dir <= 0.0)) {
                // too tall, or it's backing away / turning round at the edge: just stop
                *vx = 0.0;
                return if rise > legs.jump { Event::Blocked } else { Event::None };
            }
            if big {
                // jump up onto it, or leap down off the edge; either way far enough
                // forward to land clear of the edge
                let up = rise.max(0.0) + legs.step.max(4.0 * sc);
                let v0 = (2.0 * g * up).sqrt();
                let fall = (up - rise).max(0.0);
                let t = (v0 + (2.0 * g * fall).sqrt()) / g;
                let dist = legs.half * 1.6;
                let speed = vx.abs().max(dist / t.max(0.05)).min(legs.top_speed);
                self.take_off = (dir * speed, -v0);
                self.wind_up = if rise > 0.0 { WIND_UP } else { WIND_UP * 0.6 };
                *vx = 0.0;
                return Event::Crouch;
            }
        }
        *x = nx;
        self.ground.step(under(*x), 16.0, 1.0, dt);
        *y = self.ground.x;
        Event::None
    }
}

fn toward(v: f32, target: f32, step: f32) -> f32 {
    if v < target {
        (v + step).min(target)
    } else {
        (v - step).max(target)
    }
}
