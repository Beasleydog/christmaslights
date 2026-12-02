//! Growth and brief falling events share the existing top strip surface.
use super::*;
use crate::ice::Crystal;
pub(super) fn flick(
    ice_field: &mut [Crystal],
    due: &mut Instant,
    active: &mut bool,
    sim: &Sim,
    us: &[f32],
    cur: Option<(f32, f32)>,
    dt: f32,
    dpi: u32,
    settings: &Settings,
) -> bool {
    let mut any = false;
    if settings.ice_breaks && !ice_field.is_empty() {
        if let (Some((x, y)), Some((lx, ly))) = (cur, sim.last_cursor()) {
            let dx = x - lx;
            let dy = y - ly;
            let span = dx * dx + dy * dy;
            let scale = dpi as f32 / 96.;
            if span.sqrt() > 1600. * dt.max(0.004) * scale {
                for (i, ice) in ice_field.iter_mut().enumerate() {
                    let u = us[i] + (us[i + 1] - us[i]) * crate::ice::fraction(i);
                    let (ax, ay) = sim.wire_at(u);
                    let along = (((ax - lx) * dx + (ay - ly) * dy) / span).clamp(0., 1.);
                    let grown =
                        (ice.born.elapsed().as_secs_f32() / (settings.ice_minutes * 60.)).min(1.);
                    if grown > 0.22
                        && (ax - lx - dx * along).hypot(ay - ly - dy * along) < 8. * scale
                    {
                        let now = Instant::now();
                        ice.event = Some((
                            now,
                            true,
                            crate::ice::length(i, settings.ice_length) * grown,
                        ));
                        ice.born = now;
                        *due = now;
                        *active = true;
                        any = true;
                    }
                }
            }
        }
    }
    any
}
impl Strip {
    pub(super) fn layout_ice(&mut self, s: &Settings, side: Side) {
        if s.icicles && side == Side::Top {
            let mature = std::env::var_os("HL_MATURE_ICE").is_some();
            let born = Instant::now() - Duration::from_secs(if mature { 6000 } else { 0 });
            self.ice
                .resize_with(self.bulbs.len().saturating_sub(1), || crate::ice::Crystal {
                    born,
                    event: None,
                });
            self.ice_due = Instant::now();
        } else {
            self.ice.clear();
        }
    }
    pub(super) fn draw_ice(&self, gpu: &Gpu, state: &[([f32; 3], f32)], s: &Settings) {
        for (i, ice) in self.ice.iter().enumerate() {
            let f = crate::ice::fraction(i);
            let u = self.bulbs[i].u + (self.bulbs[i + 1].u - self.bulbs[i].u) * f;
            let (x, y) = self.sim.as_ref().unwrap().wire_at(u);
            let scale = self.dpi as f32 / 96.;
            let mut art = crate::artwork::Art {
                target: crate::artwork::Target::Desktop(gpu),
                x,
                y,
                scale,
            };
            let col = crate::ice::light(state[i], state[i + 1], f, s.brightness);
            let h = crate::ice::length(i, s.ice_length)
                * (ice.born.elapsed().as_secs_f32() / (60. * s.ice_minutes)).min(1.);
            crate::ice::draw(&art, i, h, col, (x - u) / scale * 0.4);
            if let Some((start, snapped, old_h)) = ice.event {
                let t = start.elapsed().as_secs_f32();
                if snapped {
                    art.y += scale * 220. * t.min(0.34).powi(2);
                    if t < 0.34 {
                        crate::ice::draw(&art, i, old_h, col, t * 9.);
                    } else {
                        let age = t - 0.34;
                        for j in 0..5 {
                            let dx = (j as f32 - 2.) * 45. * age;
                            let y = old_h + 120. * age * age - 40. * age;
                            art.tri(
                                (dx, y),
                                (dx + 1.6, y - 2.),
                                (dx + 2.3, y + 2.),
                                [col[0], col[1], 1., (1. - age * 2.).max(0.)],
                            );
                        }
                    }
                } else {
                    let fall = (t - 0.48).max(0.);
                    art.oval(
                        (0., h + 1. + 240. * fall * fall),
                        1.35 * t.min(0.48) / 0.48,
                        1.85,
                        col,
                    );
                }
            }
        }
    }
    pub(super) fn tick_ice(&mut self, now: Instant, s: &Settings, dirty: &mut bool) -> bool {
        let mut ice_active = false;
        if self.ice.is_empty() {
            return false;
        }
        if now >= self.ice_due {
            let growing = self
                .ice
                .iter()
                .any(|c| c.born.elapsed().as_secs_f32() < s.ice_minutes * 60.);
            self.ice_due = now + Duration::from_secs(if growing { 18 } else { 86400 });
            *dirty = true;
        }
        if now >= self.drip_due && s.ice_drips {
            self.ice_turn = self.ice_turn.wrapping_add(1);
            let i = (anim::hash(self.ice_turn as u32, 48) * self.ice.len() as f32) as usize
                % self.ice.len();
            if self.ice[i].born.elapsed().as_secs() > 30 && self.ice[i].event.is_none() {
                self.ice[i].event = Some((now, false, 0.));
                self.ice_event = true;
            }
            self.drip_due = now
                + Duration::from_secs(if std::env::var_os("HL_TEST_DRIPS").is_some() {
                    2
                } else {
                    35 + (anim::hash(i as u32, 39) * 52.) as u64
                });
        }
        if !self.ice_event {
            return false;
        }
        self.ice_event = false;
        for ice in &mut self.ice {
            if let Some((start, _, _)) = ice.event {
                if start.elapsed().as_secs_f32() > 0.88 {
                    ice.event = None;
                } else {
                    ice_active = true;
                    self.ice_event = true;
                }
                *dirty = true;
            }
        }
        ice_active
    }
}
