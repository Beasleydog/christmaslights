//! Small procedural illustrations shared by the overlay and the settings preview.
use crate::gfx::{self, Gpu};
use eframe::egui::{self, pos2, Color32, Painter};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::{Common::D2D_POINT_2F, D2D1_ELLIPSE};

pub type Ink = [f32; 4];
pub type Point = (f32, f32);
pub enum Target<'a> {
    Desktop(&'a Gpu),
    Preview(&'a Painter),
}
pub struct Art<'a> {
    pub target: Target<'a>,
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}
fn color(c: Ink) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (255. * c[0]) as u8,
        (255. * c[1]) as u8,
        (255. * c[2]) as u8,
        (255. * c[3]) as u8,
    )
}
impl Art<'_> {
    fn at(&self, p: Point) -> D2D_POINT_2F {
        D2D_POINT_2F {
            x: self.x + p.0 * self.scale,
            y: self.y + p.1 * self.scale,
        }
    }
    pub fn line(&self, a: Point, b: Point, w: f32, c: Ink) {
        let (a, b) = (self.at(a), self.at(b));
        match self.target {
            Target::Desktop(g) => unsafe {
                g.brush.SetColor(&gfx::color(c[0], c[1], c[2], c[3]));
                g.dc.DrawLine(a, b, &g.brush, w * self.scale, &g.round);
            },
            Target::Preview(p) => {
                p.line_segment([pos2(a.x, a.y), pos2(b.x, b.y)], (w * self.scale, color(c)));
            }
        }
    }
    pub fn oval(&self, at: Point, rx: f32, ry: f32, c: Ink) {
        let a = self.at(at);
        match self.target {
            Target::Desktop(g) => unsafe {
                g.brush.SetColor(&gfx::color(c[0], c[1], c[2], c[3]));
                g.dc.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: a,
                        radiusX: rx * self.scale,
                        radiusY: ry * self.scale,
                    },
                    &g.brush,
                );
            },
            Target::Preview(p) => {
                p.add(egui::Shape::ellipse_filled(
                    pos2(a.x, a.y),
                    egui::vec2(rx, ry) * self.scale,
                    color(c),
                ));
            }
        }
    }
    pub fn tri(&self, a: Point, b: Point, d: Point, c: Ink) {
        let (a, b, d) = (self.at(a), self.at(b), self.at(d));
        match self.target {
            Target::Desktop(g) => unsafe {
                if g.triangle.get().is_none() {
                    if let Ok(path) = g.polygon(&[(0., 0.), (1., 0.), (0., 1.)]) {
                        let _ = g.triangle.set(path);
                    }
                }
                if let Some(path) = g.triangle.get() {
                    g.dc.SetTransform(&Matrix3x2 {
                        M11: b.x - a.x,
                        M12: b.y - a.y,
                        M21: d.x - a.x,
                        M22: d.y - a.y,
                        M31: a.x,
                        M32: a.y,
                    });
                    g.brush.SetColor(&gfx::color(c[0], c[1], c[2], c[3]));
                    g.dc.FillGeometry(path, &g.brush, None);
                    g.dc.SetTransform(&gfx::identity());
                }
            },
            Target::Preview(p) => {
                p.add(egui::Shape::convex_polygon(
                    vec![pos2(a.x, a.y), pos2(b.x, b.y), pos2(d.x, d.y)],
                    color(c),
                    egui::Stroke::NONE,
                ));
            }
        }
    }
}
