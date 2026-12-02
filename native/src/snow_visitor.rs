use super::*;
use crate::artwork::{Art, Ink, Target};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;

pub(super) struct Visitor {
    column: Option<usize>,
    next_check: f32,
    deep_since: f32,
    born: Option<f32>,
    seed: u32,
    mass: f32,
    packed: f32,
    head: Option<f32>,
    remaining: f32,
    cache: Option<(ID2D1Bitmap1, Ink)>,
    fast: bool,
}
impl Visitor {
    pub(super) fn new() -> Self {
        Self {
            column: None,
            next_check: 0.,
            deep_since: 0.,
            born: None,
            seed: 0,
            mass: 0.,
            packed: 0.,
            head: None,
            remaining: 1.,
            cache: None,
            fast: std::env::var_os("HL_TEST_SNOWMAN").is_some(),
        }
    }
    pub(super) fn step(
        &mut self,
        p: &mut Pile,
        rect: RECT,
        work: RECT,
        bars: &[(RECT, Vec<RECT>)],
        s: &Snow,
        scale: f32,
        t: f32,
        dt: f32,
        mouse: Option<(f32, f32)>,
        velocity: (f32, f32),
    ) {
        let radius = (20. * scale / p.col_w).ceil() as usize;
        let clear = |i: usize| {
            if i < radius || i + radius >= p.h.len() {
                return false;
            }
            let x = rect.left + (i as f32 * p.col_w) as i32;
            let pad = (19. * scale).ceil() as i32;
            let top = rect.bottom - ((s.pile_depth + 44.) * scale) as i32;
            let mut known_bottom = false;
            for (bar, items) in bars {
                if bar.left >= x + pad
                    || bar.right <= x - pad
                    || bar.bottom <= top
                    || bar.top >= rect.bottom
                {
                    continue;
                }
                if items.is_empty()
                    || items.iter().any(|r| {
                        r.left < x + pad
                            && r.right > x - pad
                            && r.bottom > top
                            && r.top < rect.bottom
                    })
                {
                    return false;
                }
                known_bottom |= bar.bottom >= rect.bottom - 2;
            }
            x - pad >= work.left
                && x + pad <= work.right
                && (work.bottom >= rect.bottom || known_bottom)
        };
        if let Some(i) = self.column {
            if !clear(i) {
                *self = Self::new();
                self.next_check = t + 4.;
                return;
            }
        }
        if self.born.is_none() {
            if t < self.next_check {
                return;
            }
            self.next_check = t + if self.fast { 0.2 } else { 4. };
            let deep = |i: usize| {
                p.h[i] >= 6. * scale
                    && clear(i)
                    && p.h[i - radius..=i + radius].iter().sum::<f32>() / (2 * radius + 1) as f32
                        >= 9. * scale
            };
            if self.column.is_none_or(|i| !deep(i)) {
                let n = p.h.len();
                let start = (hash(t.to_bits(), 17) * n as f32) as usize;
                self.column = (0..n).map(|k| (start + k) % n).find(|&i| deep(i));
                self.deep_since = t;
                return;
            }
            if t - self.deep_since < if self.fast { 0.4 } else { 50. } {
                return;
            }
            self.born = Some(t);
            self.seed = t.to_bits() ^ (self.column.unwrap() as u32);
        }
        let i = self.column.unwrap();
        let age = t - self.born.unwrap();
        if self.fast && age > 9.0 {
            for height in &mut p.h[i - radius..=i + radius] {
                *height = 18. * scale;
            }
            p.dirty = true;
            *self = Self::new();
            return;
        }
        let build = (age / 3.2).min(1.);
        // Roll up a little more of the surrounding bank with each growing ball.
        if build > self.packed {
            for c in i - radius..=i + radius {
                let offset = c.abs_diff(i) as f32 / radius as f32;
                let scoop = (1.0 - offset * offset).max(0.0);
                let take = (p.h[c] - scale)
                    .max(0.)
                    .min((build - self.packed) * 10. * scoop * scale);
                p.h[c] -= take;
                self.mass += take;
            }
            self.packed = build;
            p.dirty = true;
        }
        if age > 3.2 {
            let loss = (s.melt * dt / 1100.).min(self.remaining);
            self.remaining -= loss;
            if loss > 0. {
                let give = loss * self.mass / (2 * radius + 1) as f32;
                for h in &mut p.h[i - radius..=i + radius] {
                    *h += give;
                }
                p.dirty = true;
            }
            if self.remaining <= 0.02 {
                *self = Self::new();
                return;
            }
            if s.cursor_sweep && self.head.is_none() && velocity.0.hypot(velocity.1) > 900. * scale
            {
                if let Some((x, y)) = mouse {
                    let hx = i as f32 * p.col_w;
                    let hy = p.surface(i) - 26. * scale * self.remaining.sqrt();
                    let dx = velocity.0 * dt;
                    let dy = velocity.1 * dt;
                    let f = (((x - hx) * dx + (y - hy) * dy) / (dx * dx + dy * dy).max(0.01))
                        .clamp(0., 1.);
                    if (x - dx * f - hx).hypot(y - dy * f - hy) < 7. * scale {
                        self.head = Some(t);
                        self.cache = None;
                    }
                }
            }
        }
    }
    fn blink(&self, t: f32) -> bool {
        (t + hash(self.seed, 8) * 40.) % 49. < 0.17
    }
    fn resting(&self, t: f32) -> bool {
        self.born.is_some_and(|b| t - b >= 3.2)
            && self.head.is_none_or(|h| t - h > 1.1)
            && !self.blink(t)
    }
    pub(super) fn cache(&mut self, g: &Gpu, sc: f32, scarf: Ink, t: f32) -> bool {
        if !self.resting(t) || self.cache.as_ref().is_some_and(|(_, c)| *c == scarf) {
            return true;
        }
        let (w, h) = ((44. * sc).ceil() as u32, (46. * sc).ceil() as u32);
        let Ok(bmp) = g.target_bitmap(w, h) else {
            return false;
        };
        unsafe {
            g.dc.SetTarget(&bmp);
            g.dc.BeginDraw();
            g.dc.SetTransform(&gfx::identity());
            g.dc.Clear(Some(&gfx::color(0., 0., 0., 0.)));
            crate::snowman::draw(
                &Art {
                    target: Target::Desktop(g),
                    x: 22. * sc,
                    y: 42. * sc,
                    scale: sc,
                },
                self.seed,
                1.,
                self.head.map(|_| 2.),
                false,
                scarf,
            );
            let ok = g.dc.EndDraw(None, None).is_ok();
            g.dc.SetTarget(None);
            if ok {
                self.cache = Some((bmp, scarf));
            }
            ok
        }
    }
    pub(super) fn draw(&self, g: &Gpu, p: &Pile, sc: f32, scarf: Ink, t: f32) {
        let (Some(i), Some(born)) = (self.column, self.born) else {
            return;
        };
        let x = i as f32 * p.col_w;
        let y = p.surface(i) + 3. * sc;
        let scale = sc * self.remaining.sqrt();
        if self.resting(t) {
            if let Some((bmp, _)) = &self.cache {
                let dst = D2D_RECT_F {
                    left: x - 22. * scale,
                    top: y - 42. * scale,
                    right: x + 22. * scale,
                    bottom: y + 4. * scale,
                };
                unsafe {
                    g.dc.DrawBitmap(
                        bmp,
                        Some(&dst),
                        1.,
                        D2D1_INTERPOLATION_MODE_LINEAR,
                        None,
                        None,
                    );
                }
                return;
            }
        }
        crate::snowman::draw(
            &Art {
                target: Target::Desktop(g),
                x,
                y,
                scale,
            },
            self.seed,
            ((t - born) / 3.2).min(1.),
            self.head.map(|h| t - h),
            self.blink(t),
            scarf,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waits_for_deep_snow_and_yields_to_taskbar_items() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 400,
            bottom: 200,
        };
        let work = RECT {
            bottom: 160,
            ..screen
        };
        let bar = RECT { top: 160, ..screen };
        let clock = RECT { left: 200, ..bar };
        let mut pile = Pile::new(400., 200., 1.);
        let mut visitor = Visitor::new();
        visitor.fast = false;
        let settings = Snow::default();
        let tick = |v: &mut Visitor, p: &mut Pile, t, items: Vec<RECT>| {
            v.step(
                p,
                screen,
                work,
                &[(bar, items)],
                &settings,
                1.,
                t,
                0.033,
                None,
                (0., 0.),
            )
        };
        tick(&mut visitor, &mut pile, 0., vec![clock]);
        assert!(visitor.column.is_none());
        pile.h.fill(16.);
        tick(&mut visitor, &mut pile, 5., vec![]);
        assert!(visitor.column.is_none());
        tick(&mut visitor, &mut pile, 10., vec![clock]);
        let i = visitor.column.unwrap();
        assert!((i as f32 * pile.col_w) + 19. < 200.);
        tick(&mut visitor, &mut pile, 40., vec![clock]);
        assert!(visitor.born.is_none());
        tick(&mut visitor, &mut pile, 62., vec![clock]);
        assert!(visitor.born.is_some());
        tick(&mut visitor, &mut pile, 66., vec![clock]);
        assert!(visitor.mass > 0.);
        let head_y = pile.surface(i) - 26.;
        visitor.step(
            &mut pile,
            screen,
            work,
            &[(bar, vec![clock])],
            &settings,
            1.,
            66.1,
            0.03,
            Some((i as f32 * 2. + 12., head_y)),
            (1100., 0.),
        );
        assert!(visitor.head.is_some());
        let packed = pile.h[i];
        tick(&mut visitor, &mut pile, 66.2, vec![clock]);
        assert!(pile.h[i] > packed);

        tick(&mut visitor, &mut pile, 67., vec![bar]);
        assert!(visitor.column.is_none());
    }
}
