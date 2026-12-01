//! The settings window. Runs as a short-lived second process (`--settings`) so
//! the always-on lights process never carries a UI toolkit in memory.
//!
//! Layout: presets with little live previews up front, placement as picture
//! buttons, and every fiddly knob tucked away under "Customize".

use crate::anim::{self, Quirks};
use crate::config::{self, BulbStyle, PaletteId, Pattern, Placement, Settings, WireColor};
use crate::platform;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};
use std::time::{Duration, Instant};

// ---- palette -------------------------------------------------------------------
const BG: Color32 = Color32::from_rgb(244, 243, 240);
const SURFACE: Color32 = Color32::from_rgb(255, 255, 255);
const SURFACE2: Color32 = Color32::from_rgb(238, 236, 232);
const HOVER: Color32 = Color32::from_rgb(248, 247, 245);
const BORDER: Color32 = Color32::from_rgb(224, 221, 215);
const ACCENT: Color32 = Color32::from_rgb(28, 92, 58); // pine green
const ACCENT_SOFT: Color32 = Color32::from_rgb(230, 240, 233);
const BERRY: Color32 = Color32::from_rgb(176, 36, 44); // holly red
const ACCENT_INK: Color32 = Color32::from_rgb(255, 255, 255);
const TEXT: Color32 = Color32::from_rgb(30, 34, 31);
const MUTED: Color32 = Color32::from_rgb(108, 112, 107);
const FAINT: Color32 = Color32::from_rgb(158, 160, 155);
const NIGHT: Color32 = Color32::from_rgb(24, 27, 34);

fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

// ---- presets ---------------------------------------------------------------------

struct Preset {
    name: &'static str,
    blurb: &'static str,
    palette: PaletteId,
    pattern: Pattern,
    style: BulbStyle,
    size: f32,
    spacing: f32,
    sag: f32,
    swag: f32,
    wire: WireColor,
    glow: f32,
    speed: f32,
    flow: bool,
    shuffle: bool,
}

const PRESETS: [Preset; 8] = [
    Preset { name: "Cozy Classic", blurb: "Old-fashioned bulbs, soft twinkle", palette: PaletteId::Classic, pattern: Pattern::Twinkle, style: BulbStyle::Classic, size: 1.0, spacing: 44.0, sag: 26.0, swag: 260.0, wire: WireColor::Green, glow: 1.0, speed: 1.0, flow: false, shuffle: false },
    Preset { name: "Warm Glow", blurb: "Tiny warm-white lights that breathe", palette: PaletteId::WarmWhite, pattern: Pattern::Breathe, style: BulbStyle::Mini, size: 0.9, spacing: 26.0, sag: 18.0, swag: 220.0, wire: WireColor::Black, glow: 1.2, speed: 0.6, flow: false, shuffle: false },
    Preset { name: "Candy Cane", blurb: "Red and white, chasing along", palette: PaletteId::CandyCane, pattern: Pattern::Chase, style: BulbStyle::Globe, size: 0.9, spacing: 38.0, sag: 22.0, swag: 240.0, wire: WireColor::White, glow: 1.0, speed: 0.8, flow: false, shuffle: false },
    Preset { name: "Winter Frost", blurb: "Icy blues with a little sparkle", palette: PaletteId::Frost, pattern: Pattern::Sparkle, style: BulbStyle::Mini, size: 1.0, spacing: 30.0, sag: 20.0, swag: 200.0, wire: WireColor::White, glow: 1.1, speed: 1.0, flow: false, shuffle: true },
    Preset { name: "Rainbow Party", blurb: "Every color, rolling in waves", palette: PaletteId::Rainbow, pattern: Pattern::Wave, style: BulbStyle::Classic, size: 1.0, spacing: 40.0, sag: 30.0, swag: 280.0, wire: WireColor::Black, glow: 1.1, speed: 1.2, flow: true, shuffle: false },
    Preset { name: "Golden Hour", blurb: "Big amber globes, perfectly still", palette: PaletteId::Golden, pattern: Pattern::Steady, style: BulbStyle::Globe, size: 1.2, spacing: 56.0, sag: 44.0, swag: 340.0, wire: WireColor::Copper, glow: 1.0, speed: 1.0, flow: false, shuffle: true },
    Preset { name: "Festival of Lights", blurb: "Blue and white, gently twinkling", palette: PaletteId::Hanukkah, pattern: Pattern::Twinkle, style: BulbStyle::Globe, size: 0.95, spacing: 40.0, sag: 24.0, swag: 260.0, wire: WireColor::White, glow: 1.0, speed: 0.8, flow: false, shuffle: false },
    Preset { name: "Pastel Dream", blurb: "Soft sherbet colors drifting by", palette: PaletteId::Pastel, pattern: Pattern::Breathe, style: BulbStyle::Classic, size: 0.85, spacing: 36.0, sag: 28.0, swag: 260.0, wire: WireColor::White, glow: 0.9, speed: 0.7, flow: true, shuffle: false },
];

impl Preset {
    fn apply(&self, s: &mut Settings) {
        s.palette = self.palette;
        s.pattern = self.pattern;
        s.bulb_style = self.style;
        s.bulb_size = self.size;
        s.spacing = self.spacing;
        s.sag = self.sag;
        s.swag_width = self.swag;
        s.wire_color = self.wire;
        s.brightness = self.glow;
        s.speed = self.speed;
        s.color_flow = self.flow;
        s.shuffle = self.shuffle;
    }
    fn matches(&self, s: &Settings) -> bool {
        let eq = |a: f32, b: f32| (a - b).abs() < 0.01;
        s.palette == self.palette
            && s.pattern == self.pattern
            && s.bulb_style == self.style
            && eq(s.bulb_size, self.size)
            && eq(s.spacing, self.spacing)
            && eq(s.sag, self.sag)
            && eq(s.swag_width, self.swag)
            && s.wire_color == self.wire
            && eq(s.brightness, self.glow)
            && eq(s.speed, self.speed)
            && s.color_flow == self.flow
            && s.shuffle == self.shuffle
    }
    fn settings(&self, base: &Settings) -> Settings {
        let mut s = base.clone();
        self.apply(&mut s);
        s
    }
}

// ---- entry -------------------------------------------------------------------------

pub fn run() {
    // Only one settings window at a time.
    if platform::focus_settings_window() {
        return;
    }
    let icon = egui::IconData {
        rgba: crate::sprites::icon_rgba(64, [1.0, 0.62, 0.22]),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(platform::SETTINGS_TITLE)
            .with_inner_size([452.0, 720.0])
            .with_min_inner_size([452.0, 420.0])
            .with_max_inner_size([452.0, 2000.0])
            .with_resizable(true)
            .with_maximize_button(false)
            .with_icon(icon),
        centered: true,
        wgpu_options: wgpu_options(),
        ..Default::default()
    };
    let _ = eframe::run_native(
        platform::SETTINGS_TITLE,
        options,
        Box::new(|cc| Ok(Box::new(SettingsApp::new(cc)))),
    );
}

/// Prefer a real GPU (integrated is plenty), but happily fall back to
/// Microsoft's WARP software rasterizer on machines without a usable driver.
fn wgpu_options() -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
    use eframe::wgpu;
    let force_cpu = crate::gfx::force_cpu();
    let mut create = WgpuSetupCreateNew::default();
    create.instance_descriptor.backends = wgpu::Backends::DX12 | wgpu::Backends::VULKAN;
    create.native_adapter_selector = Some(std::sync::Arc::new(move |adapters, surface| {
        let ok = |a: &&wgpu::Adapter| surface.map(|s| a.is_surface_supported(s)).unwrap_or(true);
        let is_cpu = |a: &&wgpu::Adapter| a.get_info().device_type == wgpu::DeviceType::Cpu;
        let hw = adapters.iter().filter(ok).filter(|a| !is_cpu(a));
        let cpu = adapters.iter().filter(ok).filter(|a| is_cpu(a));
        let pick = if force_cpu { cpu.clone().next() } else { None }
            .or_else(|| {
                // integrated first: settings UI is light, save the battery
                let mut v: Vec<_> = hw.collect();
                v.sort_by_key(|a| match a.get_info().device_type {
                    wgpu::DeviceType::IntegratedGpu => 0,
                    wgpu::DeviceType::DiscreteGpu => 1,
                    _ => 2,
                });
                v.into_iter().next()
            })
            .or_else(|| cpu.clone().next())
            .or_else(|| adapters.first());
        pick.cloned().ok_or_else(|| "no graphics adapter".to_string())
    }));
    WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(create), ..Default::default() }
}

struct SettingsApp {
    s: Settings,
    sent: Settings,
    save_at: Option<Instant>,
    running: bool,
    last_probe: Instant,
    last_spawn: Option<Instant>,
    start: Instant,
    quirks: Vec<Quirks>,
    show_custom: bool,
    show_general: bool,
    titlebar_done: bool,
}

fn load_font(path: &str) -> Option<Vec<u8>> {
    std::fs::read(path).ok()
}

impl SettingsApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        let mut fonts = FontDefinitions::default();
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let f = |n: &str| load_font(&format!("{windir}\\Fonts\\{n}"));
        if let Some(b) = f("segoeui.ttf") {
            fonts.font_data.insert("ui".into(), FontData::from_owned(b).into());
            fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "ui".into());
        }
        let mut sb = vec![];
        if let Some(b) = f("seguisb.ttf") {
            fonts.font_data.insert("ui-sb".into(), FontData::from_owned(b).into());
            sb.push("ui-sb".to_string());
        }
        sb.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
        fonts.families.insert(FontFamily::Name("semibold".into()), sb);
        ctx.set_fonts(fonts);

        let mut v = egui::Visuals::light();
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.extreme_bg_color = SURFACE2;
        v.faint_bg_color = SURFACE;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.handle_shape = egui::style::HandleShape::Circle;
        v.slider_trailing_fill = true;
        let r = CornerRadius::same(8);
        for (w, fill) in [
            (&mut v.widgets.noninteractive, SURFACE),
            (&mut v.widgets.inactive, SURFACE2),
            (&mut v.widgets.hovered, HOVER),
            (&mut v.widgets.active, HOVER),
            (&mut v.widgets.open, SURFACE2),
        ] {
            w.corner_radius = r;
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke = Stroke::new(1.0_f32, TEXT);
            w.expansion = 0.0;
        }
        // slider knob
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, ACCENT);
        v.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, ACCENT);
        v.widgets.active.fg_stroke = Stroke::new(1.5_f32, ACCENT);
        v.widgets.inactive.bg_fill = SURFACE2;
        v.widgets.hovered.bg_fill = Color32::from_rgb(228, 225, 220);
        v.widgets.active.bg_fill = Color32::from_rgb(220, 217, 211);
        ctx.set_visuals(v);
        ctx.style_mut(|st| {
            st.spacing.item_spacing = vec2(8.0, 6.0);
            st.spacing.button_padding = vec2(12.0, 6.0);
            st.spacing.interact_size.y = 24.0;
            st.spacing.slider_rail_height = 4.0;
            st.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
            st.text_styles.insert(egui::TextStyle::Button, FontId::proportional(13.5));
            st.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.0));
            st.interaction.selectable_labels = false;
        });

        let (s, _) = config::load();
        SettingsApp {
            sent: s.clone(),
            s,
            save_at: None,
            running: platform::controller_hwnd().is_some(),
            last_probe: Instant::now(),
            last_spawn: None,
            start: Instant::now(),
            quirks: (0..64).map(Quirks::new).collect(),
            show_custom: false,
            show_general: false,
            titlebar_done: false,
        }
    }

    fn push_changes(&mut self) {
        if self.s == self.sent {
            return;
        }
        let json = serde_json::to_vec(&self.s).unwrap_or_default();
        let delivered = platform::send_copydata(platform::COPY_SETTINGS, &json);
        if self.s.start_with_windows != self.sent.start_with_windows {
            platform::set_autostart(self.s.start_with_windows);
        }
        self.sent = self.s.clone();
        self.save_at = Some(Instant::now() + Duration::from_millis(350));
        if !delivered && self.s.enabled {
            // lights process isn't running: save now and start it
            config::save(&self.s);
            self.save_at = None;
            let recently = self.last_spawn.map(|t| t.elapsed() < Duration::from_secs(3)).unwrap_or(false);
            if !recently {
                platform::spawn_self(&[]);
                self.last_spawn = Some(Instant::now());
            }
        }
    }

    fn current_preset(&self) -> Option<&'static Preset> {
        PRESETS.iter().find(|p| p.matches(&self.s))
    }

    // ---- sections ----------------------------------------------------------------

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            // little lit bulb badge
            let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, CornerRadius::same(12), NIGHT);
            let c = if self.s.enabled { [1.0, 0.70, 0.32] } else { [0.45, 0.40, 0.36] };
            if self.s.enabled {
                radial(p, r.center() + vec2(0.0, 3.0), 18.0, rgb(c), 0.35);
            }
            draw_bulb(p, r.center() + vec2(0.0, -9.0), vec2(0.0, 1.0), BulbStyle::Classic, 0.95, c, if self.s.enabled { 1.0 } else { 0.0 }, WireColor::Green);

            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.add_space(1.0);
                ui.label(RichText::new("Holiday Lights").font(semibold(19.0)));
                let sub = if !self.s.enabled {
                    "Off".to_string()
                } else if !self.running {
                    "Starting...".to_string()
                } else {
                    match self.current_preset() {
                        Some(p) => format!("On  ·  {}", p.name),
                        None => "On  ·  Your own mix".to_string(),
                    }
                };
                ui.label(RichText::new(sub).color(MUTED).size(12.5));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                toggle(ui, &mut self.s.enabled, 1.15);
            });
        });
    }

    fn presets(&mut self, ui: &mut Ui) {
        section_label(ui, "Style");
        let t = self.start.elapsed().as_secs_f32();
        let gap = 10.0;
        let w = ((ui.available_width() - gap) / 2.0).floor();
        let mut clicked = None;
        let mut animate = false;
        for row in PRESETS.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for p in row {
                    let selected = p.matches(&self.s);
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, 118.0), Sense::click());
                    let hovered = resp.hovered();
                    let painter = ui.painter();
                    let fill = if selected { ACCENT_SOFT } else if hovered { HOVER } else { SURFACE };
                    painter.rect_filled(rect, CornerRadius::same(12), fill);
                    let stroke = if selected { Stroke::new(1.5_f32, ACCENT) } else { Stroke::new(1.0_f32, BORDER) };
                    painter.rect_stroke(rect, CornerRadius::same(12), stroke, StrokeKind::Inside);
                    // preview window
                    let thumb = Rect::from_min_size(rect.min + vec2(7.0, 7.0), vec2(rect.width() - 14.0, 62.0));
                    let live = selected || hovered;
                    animate |= live;
                    let ps = p.settings(&self.s);
                    draw_scene(&ui.painter_at(thumb), thumb, &ps, if live { t } else { 1.7 }, &self.quirks, 0.62);
                    painter.text(
                        pos2(rect.left() + 12.0, rect.top() + 84.0),
                        Align2::LEFT_CENTER,
                        p.name,
                        semibold(13.5),
                        if selected { ACCENT } else { TEXT },
                    );
                    painter.text(
                        pos2(rect.left() + 12.0, rect.top() + 102.0),
                        Align2::LEFT_CENTER,
                        p.blurb,
                        FontId::proportional(11.5),
                        MUTED,
                    );
                    if resp.clicked() {
                        clicked = Some(p);
                    }
                }
            });
            ui.add_space(gap - 6.0);
        }
        if let Some(p) = clicked {
            p.apply(&mut self.s);
        }
        let _ = animate;
    }

    fn placement(&mut self, ui: &mut Ui) {
        section_label(ui, "Where");
        let gap = 10.0;
        let w = ((ui.available_width() - gap * 2.0) / 3.0).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (pl, label) in [(Placement::Top, "Top"), (Placement::Sides, "Sides"), (Placement::Frame, "All around")] {
                let sel = self.s.placement == pl;
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 84.0), Sense::click());
                let p = ui.painter();
                let fill = if sel { ACCENT_SOFT } else if resp.hovered() { HOVER } else { SURFACE };
                p.rect_filled(rect, CornerRadius::same(12), fill);
                p.rect_stroke(
                    rect,
                    CornerRadius::same(12),
                    if sel { Stroke::new(1.5_f32, ACCENT) } else { Stroke::new(1.0_f32, BORDER) },
                    StrokeKind::Inside,
                );
                // mini monitor
                let mon = Rect::from_center_size(pos2(rect.center().x, rect.top() + 32.0), vec2(58.0, 36.0));
                p.rect_filled(mon, CornerRadius::same(4), NIGHT);
                p.rect_stroke(mon, CornerRadius::same(4), Stroke::new(1.5_f32, Color32::from_rgb(70, 74, 80)), StrokeKind::Outside);
                p.rect_filled(
                    Rect::from_center_size(pos2(mon.center().x, mon.bottom() + 5.0), vec2(14.0, 3.0)),
                    CornerRadius::same(1),
                    Color32::from_rgb(150, 150, 146),
                );
                let cols = [[1.0, 0.3, 0.25], [0.3, 0.9, 0.4], [1.0, 0.75, 0.2], [0.35, 0.55, 1.0]];
                let dot = |p: &egui::Painter, at: Pos2, i: usize| {
                    let c = cols[i % 4];
                    radial(p, at, 4.5, rgb(c), if sel { 0.7 } else { 0.4 });
                    p.circle_filled(at, 1.6, rgb(c));
                };
                let top = matches!(pl, Placement::Top | Placement::Frame);
                let sides = matches!(pl, Placement::Sides | Placement::Frame);
                if top {
                    for i in 0..7 {
                        let x = mon.left() + 5.0 + i as f32 * (mon.width() - 10.0) / 6.0;
                        let sag = ((i as f32 / 6.0 * 2.0).fract() - 0.5).abs();
                        dot(p, pos2(x, mon.top() + 6.0 - sag * 4.0), i);
                    }
                }
                if sides {
                    let y0 = if top { mon.top() + 12.0 } else { mon.top() + 5.0 };
                    for i in 0..4 {
                        let y = y0 + i as f32 * (mon.bottom() - 5.0 - y0) / 3.0;
                        dot(p, pos2(mon.left() + 5.0, y), i + 1);
                        dot(p, pos2(mon.right() - 5.0, y), i + 2);
                    }
                }
                p.text(
                    pos2(rect.center().x, rect.bottom() - 14.0),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(12.5),
                    if sel { ACCENT } else { TEXT },
                );
                if resp.clicked() {
                    self.s.placement = pl;
                }
            }
        });
    }

    fn customize(&mut self, ui: &mut Ui) {
        if disclosure(ui, "Customize", "Colors, motion, bulbs and wire", &mut self.show_custom) {
            ui.add_space(4.0);
            panel(ui, |ui| {
                field_label(ui, "Colors");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for id in PaletteId::ALL {
                        let cols = id.colors(&self.s.custom_colors);
                        if palette_pill(ui, id.label(), &cols, self.s.palette == id) {
                            self.s.palette = id;
                        }
                    }
                });
                if self.s.palette == PaletteId::Custom {
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        let mut remove = None;
                        let n = self.s.custom_colors.len();
                        for (i, c) in self.s.custom_colors.iter_mut().enumerate() {
                            let r = ui.color_edit_button_srgb(c);
                            if n > 1 && r.secondary_clicked() {
                                remove = Some(i);
                            }
                            r.on_hover_text("Click to change, right-click to remove");
                        }
                        if let Some(i) = remove {
                            self.s.custom_colors.remove(i);
                        }
                        if self.s.custom_colors.len() < 8 && ui.button("+").on_hover_text("Add a color").clicked() {
                            self.s.custom_colors.push([255, 220, 150]);
                        }
                    });
                }
                small_toggle(ui, "Mix up the order", &mut self.s.shuffle);
                small_toggle(ui, "Let colors drift along the string", &mut self.s.color_flow);

                divider(ui);
                field_label(ui, "Motion");
                let opts: Vec<(Pattern, &str)> = Pattern::ALL.iter().map(|p| (*p, p.label())).collect();
                chip_grid(ui, &mut self.s.pattern, &opts, 4);
                slider(ui, "Speed", &mut self.s.speed, 0.1..=4.0, |v| format!("{:.1}x", v));

                divider(ui);
                field_label(ui, "Bulbs");
                chip_grid(
                    ui,
                    &mut self.s.bulb_style,
                    &[(BulbStyle::Classic, "Classic"), (BulbStyle::Mini, "Mini"), (BulbStyle::Globe, "Globe")],
                    3,
                );
                slider(ui, "Size", &mut self.s.bulb_size, 0.5..=2.0, |v| format!("{:.0}%", v * 100.0));
                slider(ui, "Spacing", &mut self.s.spacing, 20.0..=120.0, |v| format!("{:.0}", v));
                slider(ui, "Glow", &mut self.s.brightness, 0.1..=1.6, |v| format!("{:.0}%", v * 100.0));

                divider(ui);
                field_label(ui, "Wire");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for wc in WireColor::ALL {
                        let c = wc.rgb();
                        let (rect, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                        let sel = self.s.wire_color == wc;
                        let p = ui.painter();
                        if sel {
                            p.circle_stroke(rect.center(), 11.5, Stroke::new(2.0_f32, ACCENT));
                        } else if resp.hovered() {
                            p.circle_stroke(rect.center(), 11.5, Stroke::new(1.0_f32, MUTED));
                        }
                        p.circle_filled(rect.center(), 8.0, rgb(c));
                        p.circle_stroke(rect.center(), 8.0, Stroke::new(1.0_f32, Color32::from_white_alpha(30)));
                        let resp = resp.on_hover_text(wc.label());
                        if resp.clicked() {
                            self.s.wire_color = wc;
                        }
                    }
                });
                slider(ui, "Droop", &mut self.s.sag, 0.0..=120.0, |v| format!("{:.0}", v));
                slider(ui, "Loop width", &mut self.s.swag_width, 80.0..=900.0, |v| format!("{:.0}", v));
            });
        }
    }

    fn general(&mut self, ui: &mut Ui) {
        if disclosure(ui, "Settings", "Physics, mouse, monitors, startup, updates", &mut self.show_general) {
            ui.add_space(4.0);
            panel(ui, |ui| {
                setting_row(ui, "Physics", "Swipe through the string to make it swing", &mut self.s.physics);
                setting_row(ui, "Get out of the way", "Lights near your cursor fade out so you can see what's behind", &mut self.s.fade_near_cursor);
                setting_row(ui, "Every monitor", "Hang lights on each display", &mut self.s.all_monitors);
                setting_row(ui, "Hide for fullscreen", "Step aside for games, movies and slideshows", &mut self.s.hide_fullscreen);
                setting_row(ui, "Extra smooth", "60 fps instead of 30, uses a little more power", &mut self.s.smooth);
                setting_row(ui, "Start with Windows", "Lights come on when you sign in", &mut self.s.start_with_windows);
                setting_row(ui, "Update automatically", "Quietly installs new versions when they're released", &mut self.s.auto_update);
            });
        }
    }

    fn footer(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if link_button(ui, "Reset everything").clicked() {
                let keep = self.s.start_with_windows;
                self.s = Settings { start_with_windows: keep, ..Settings::default() };
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if link_button_col(ui, "Quit Holiday Lights", BERRY).on_hover_text("Turns the lights off and removes the tray icon").clicked() {
                    config::save(&self.s);
                    platform::send_copydata(platform::COPY_QUIT, &[]);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
        ui.add_space(2.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(format!("v{}  ·  closing this window keeps your lights on", env!("CARGO_PKG_VERSION")))
                    .size(11.0)
                    .color(FAINT),
            );
        });
    }
}

// ---- drawing helpers ------------------------------------------------------------------

fn rgb(c: [f32; 3]) -> Color32 {
    Color32::from_rgb((c[0].clamp(0.0, 1.0) * 255.0) as u8, (c[1].clamp(0.0, 1.0) * 255.0) as u8, (c[2].clamp(0.0, 1.0) * 255.0) as u8)
}

/// Soft radial glow (bright centre fading to nothing) as a triangle fan.
fn radial(p: &egui::Painter, c: Pos2, r: f32, col: Color32, strength: f32) {
    let a = (strength.clamp(0.0, 1.0) * 255.0) as u8;
    let mut m = Mesh::default();
    let center = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), a);
    let mid = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (a as f32 * 0.28) as u8);
    let n = 28;
    m.colored_vertex(c, center);
    for i in 0..n {
        let ang = std::f32::consts::TAU * i as f32 / n as f32;
        let d = vec2(ang.cos(), ang.sin());
        m.colored_vertex(c + d * r * 0.42, mid);
        m.colored_vertex(c + d * r, Color32::TRANSPARENT);
    }
    for i in 0..n as u32 {
        let j = (i + 1) % n as u32;
        let (mi, oi, mj, oj) = (1 + i * 2, 2 + i * 2, 1 + j * 2, 2 + j * 2);
        m.add_triangle(0, mi, mj);
        m.add_triangle(mi, oi, oj);
        m.add_triangle(mi, oj, mj);
    }
    p.add(Shape::mesh(m));
}

/// Vector bulb: socket + glass + filament + highlight. `at` = clip point, `dir` = hang direction.
#[allow(clippy::too_many_arguments)]
fn draw_bulb(p: &egui::Painter, at: Pos2, dir: Vec2, style: BulbStyle, k: f32, c: [f32; 3], v: f32, wire: WireColor) {
    let perp = vec2(dir.y, -dir.x);
    let (sock_len, sock_w, r, tip) = match style {
        BulbStyle::Classic => (6.0, 4.6, 4.4, 1.9),
        BulbStyle::Mini => (5.0, 3.6, 2.8, 1.8),
        BulbStyle::Globe => (5.5, 4.4, 4.8, 1.0),
    };
    let (sock_len, sock_w, r) = (sock_len * k, sock_w * k, r * k);
    let center = at + dir * (sock_len + r * 0.75);
    // glass outline
    let mut poly = Vec::with_capacity(40);
    let steps = 16;
    for s in 0..=steps {
        let a = std::f32::consts::PI * s as f32 / steps as f32;
        poly.push(center + perp * (a.cos() * r) - dir * (a.sin() * r * 0.95));
    }
    for s in 1..steps {
        let a = std::f32::consts::PI * s as f32 / steps as f32;
        let along = a.sin().powf(if tip > 1.2 { 0.8 } else { 1.0 }) * r * tip;
        let across = a.cos() * r * if tip > 1.2 { (1.0 - (s as f32 / steps as f32 - 0.5).abs()).max(0.6) } else { 1.0 };
        poly.push(center - perp * across + dir * along);
    }
    let lit = |x: f32| x * 0.26 + 0.035 + (x * 1.02 - (x * 0.26 + 0.035)) * v;
    p.add(Shape::convex_polygon(poly, rgb([lit(c[0]), lit(c[1]), lit(c[2])]), Stroke::NONE));
    if v > 0.05 {
        radial(p, center + dir * (r * 0.25), r * 1.0, Color32::from_rgb(255, 248, 230), 0.5 * v);
    }
    // specular
    p.circle_filled(center - perp * (r * 0.42) - dir * (r * 0.30), r * 0.20, Color32::from_white_alpha(140));
    // socket
    let wc = wire.rgb();
    let a = at - perp * (sock_w * 0.42);
    let b = at + perp * (sock_w * 0.42);
    let c2 = at + dir * sock_len + perp * (sock_w * 0.5);
    let d = at + dir * sock_len - perp * (sock_w * 0.5);
    let sc = |m: f32| rgb([wc[0] * m + 0.04, wc[1] * m + 0.04, wc[2] * m + 0.04]);
    p.add(Shape::convex_polygon(vec![a, b, c2, d], sc(1.1), Stroke::NONE));
    p.line_segment([a + dir * 1.0 + perp * (sock_w * 0.12), d + perp * (sock_w * 0.14)], Stroke::new(1.0_f32, sc(1.9)));
}

/// A tiny night-time window with a string of lights, used for preset previews.
fn draw_scene(p: &egui::Painter, rect: Rect, s: &Settings, t: f32, quirks: &[Quirks], k: f32) {
    p.rect_filled(rect, CornerRadius::same(8), NIGHT);
    // faint wall texture / vignette so the glow has something to land on
    radial(p, pos2(rect.center().x, rect.top()), rect.width() * 0.7, Color32::from_rgb(70, 76, 96), 0.22);
    let palette = s.palette.colors(&s.custom_colors);
    let wire = rgb(s.wire_color.rgb());
    let wire = if s.wire_color == WireColor::Black { Color32::from_rgb(40, 40, 42) } else { wire };
    let left = rect.left() - 4.0;
    let right = rect.right() + 4.0;
    let y0 = rect.top() + 4.0;
    let sag = 4.0 + s.sag * 0.16;
    let swags = ((right - left) / (s.swag_width * 0.35).max(40.0)).round().max(1.0);
    let wy = |x: f32| {
        let t = ((x - left) / (right - left) * swags).fract();
        y0 + sag * 4.0 * t * (1.0 - t)
    };
    let pts: Vec<Pos2> = (0..=80).map(|i| {
        let x = left + (right - left) * i as f32 / 80.0;
        pos2(x, wy(x))
    }).collect();
    p.add(Shape::line(pts, Stroke::new(1.2_f32, wire)));
    let spacing = (s.spacing * 0.42 * k / 0.62).max(10.0);
    let n = ((rect.width() / spacing) as usize).max(3);
    let size = k * s.bulb_size.clamp(0.6, 1.5) * 1.15;
    let mut bulbs = Vec::new();
    for i in 0..n {
        let x = rect.left() + (i as f32 + 0.5) * rect.width() / n as f32;
        let q = &quirks[i % quirks.len()];
        let c = anim::color(s, &palette, t, i as u32, q);
        let v = anim::intensity(s.pattern, s.speed, t, i as u32, q);
        let dir = vec2(-(q.tilt * 0.8).sin(), (q.tilt * 0.8).cos());
        bulbs.push((pos2(x, wy(x)), dir, c, v));
    }
    for (at, dir, c, v) in &bulbs {
        let glow = v * v * s.brightness;
        if glow > 0.02 {
            radial(p, *at + *dir * (8.5 * size), 11.0 * size, rgb(*c), (0.30 * glow).min(0.5));
        }
    }
    for (at, dir, c, v) in &bulbs {
        draw_bulb(p, *at, *dir, s.bulb_style, size, *c, *v, s.wire_color);
    }
}

// ---- widgets -------------------------------------------------------------------------

fn section_label(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).font(semibold(13.0)).color(ACCENT));
    ui.add_space(2.0);
}

fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(semibold(13.0)).color(TEXT));
}

fn divider(ui: &mut Ui) {
    ui.add_space(6.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::ZERO, BORDER);
    ui.add_space(6.0);
}

fn panel(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        });
}

/// Full-width clickable row with a chevron. Returns whether it's open.
fn disclosure(ui: &mut Ui, title: &str, hint: &str, open: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    if resp.clicked() {
        *open = !*open;
    }
    let k = ui.ctx().animate_bool(resp.id, *open);
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(12), if resp.hovered() { HOVER } else { SURFACE });
    p.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
    p.text(pos2(rect.left() + 14.0, rect.center().y - 7.5), Align2::LEFT_CENTER, title, semibold(14.0), TEXT);
    p.text(pos2(rect.left() + 14.0, rect.center().y + 9.0), Align2::LEFT_CENTER, hint, FontId::proportional(11.5), MUTED);
    // chevron
    let c = pos2(rect.right() - 20.0, rect.center().y);
    let ang = k * std::f32::consts::FRAC_PI_2;
    let rot = |v: Vec2| vec2(v.x * ang.cos() - v.y * ang.sin(), v.x * ang.sin() + v.y * ang.cos());
    let pts = [c + rot(vec2(-2.5, -5.0)), c + rot(vec2(2.5, 0.0)), c + rot(vec2(-2.5, 5.0))];
    p.add(Shape::line(pts.to_vec(), Stroke::new(1.8_f32, MUTED)));
    *open
}

fn toggle(ui: &mut Ui, on: &mut bool, scale: f32) -> egui::Response {
    let size = vec2(40.0, 22.0) * scale;
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let k = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let p = ui.painter();
    let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k) as u8;
    let off = Color32::from_rgb(206, 203, 197);
    let bg = Color32::from_rgb(lerp(off.r(), ACCENT.r()), lerp(off.g(), ACCENT.g()), lerp(off.b(), ACCENT.b()));
    let rad = rect.height() / 2.0;
    p.rect_filled(rect, CornerRadius::same(rad as u8), bg);
    let cx = rect.left() + rad + k * (rect.width() - 2.0 * rad);
    p.circle_filled(pos2(cx, rect.center().y + 0.5), rad - 2.5, Color32::from_black_alpha(40));
    p.circle_filled(pos2(cx, rect.center().y), rad - 3.0, Color32::WHITE);
    resp
}

fn setting_row(ui: &mut Ui, label: &str, hint: &str, on: &mut bool) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(label).size(13.5));
            ui.label(RichText::new(hint).size(11.5).color(MUTED));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            toggle(ui, on, 1.0);
        });
    });
    ui.add_space(4.0);
}

fn small_toggle(ui: &mut Ui, label: &str, on: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            toggle(ui, on, 0.9);
        });
    });
}

fn slider(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, fmt: impl Fn(f32) -> String) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(vec2(78.0, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(78.0);
            ui.label(RichText::new(label).size(13.0).color(MUTED));
        });
        let txt = fmt(*value);
        ui.spacing_mut().slider_width = (ui.available_width() - 48.0).max(60.0);
        ui.add(egui::Slider::new(value, range).show_value(false));
        ui.add_sized([40.0, 22.0], egui::Label::new(RichText::new(txt).size(12.5).color(TEXT)).halign(egui::Align::Max));
    });
}

/// Equal-width option chips in a grid.
fn chip_grid<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, options: &[(T, &str)], cols: usize) {
    let gap = 6.0;
    let w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    for row in options.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (opt, label) in row {
                let sel = *value == *opt;
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
                let p = ui.painter();
                let fill = if sel { ACCENT } else if resp.hovered() { Color32::from_rgb(228, 225, 220) } else { SURFACE2 };
                p.rect_filled(rect, CornerRadius::same(8), fill);
                p.text(rect.center(), Align2::CENTER_CENTER, *label, FontId::proportional(13.0), if sel { ACCENT_INK } else { TEXT });
                if resp.clicked() {
                    *value = *opt;
                }
            }
        });
    }
    ui.add_space(2.0);
}

fn palette_pill(ui: &mut Ui, label: &str, colors: &[[u8; 3]], selected: bool) -> bool {
    let n = colors.len().min(6);
    let font = FontId::proportional(12.5);
    let tw = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font.clone(), TEXT).size().x);
    let w = 14.0 + n as f32 * 9.0 + 6.0 + tw + 12.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    let p = ui.painter();
    let fill = if selected { ACCENT_SOFT } else if resp.hovered() { Color32::from_rgb(228, 225, 220) } else { SURFACE2 };
    p.rect_filled(rect, CornerRadius::same(14), fill);
    if selected {
        p.rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.5_f32, ACCENT), StrokeKind::Inside);
    }
    for (i, c) in colors.iter().take(n).enumerate() {
        let at = pos2(rect.left() + 13.0 + i as f32 * 9.0, rect.center().y);
        p.circle_filled(at, 5.0, Color32::from_rgb(c[0], c[1], c[2]));
        p.circle_stroke(at, 5.0, Stroke::new(1.0_f32, fill));
    }
    p.text(
        pos2(rect.left() + 14.0 + n as f32 * 9.0 + 4.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        if selected { ACCENT } else { TEXT },
    );
    resp.clicked()
}

fn link_button(ui: &mut Ui, text: &str) -> egui::Response {
    link_button_col(ui, text, MUTED)
}

fn link_button_col(ui: &mut Ui, text: &str, col: Color32) -> egui::Response {
    let resp = ui.add(egui::Label::new(RichText::new(text).size(12.5).color(col)).sense(Sense::click()));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Dark title bar that matches the window instead of the system accent colour.
fn style_titlebar() -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{BOOL, COLORREF};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId};
    unsafe {
        let title = HSTRING::from(platform::SETTINGS_TITLE);
        let Ok(h) = FindWindowW(windows::core::PCWSTR::null(), &title) else { return false };
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid != std::process::id() {
            return false;
        }
        let dark = BOOL(0);
        let set = |attr, v: &u32| {
            let _ = DwmSetWindowAttribute(h, attr, v as *const u32 as *const _, 4);
        };
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const _, 4);
        let cref = |c: Color32| c.r() as u32 | (c.g() as u32) << 8 | (c.b() as u32) << 16;
        set(DWMWA_CAPTION_COLOR, &cref(BG));
        set(DWMWA_BORDER_COLOR, &cref(BORDER));
        set(DWMWA_TEXT_COLOR, &cref(TEXT));
        let _ = COLORREF(0);
        true
    }
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.titlebar_done {
            self.titlebar_done = style_titlebar();
        }
        if self.last_probe.elapsed() > Duration::from_millis(1000) {
            self.running = platform::controller_hwnd().is_some();
            self.last_probe = Instant::now();
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 18, right: 18, top: 14, bottom: 10 }))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 10.0);
                    self.header(ui);
                    ui.add_space(10.0);
                    self.presets(ui);
                    self.placement(ui);
                    ui.add_space(14.0);
                    self.customize(ui);
                    ui.add_space(8.0);
                    self.general(ui);
                    self.footer(ui, ctx);
                });
            });

        self.push_changes();
        if let Some(at) = self.save_at {
            if Instant::now() >= at {
                config::save(&self.s);
                self.save_at = None;
            }
        }
        // the selected / hovered preview animates, gently
        ctx.request_repaint_after(Duration::from_millis(40));
    }

    fn on_exit(&mut self) {
        config::save(&self.s);
    }
}
