//! The settings window. Runs as a short-lived second process (`--settings`) so
//! the always-on lights process never carries a UI toolkit in memory.
//!
//! Layout: a sidebar with the three areas (Lights, Snow, General) and a
//! scrolling page of cards on the right, each page topped by a live preview.
//! The window resizes and maximizes freely; content reflows to fit.

use crate::gym::{self, Workout};
use crate::anim::{self, hash, Quirks};
use crate::config::{self, BulbStyle, PaletteId, Pattern, Placement, Settings, Snow, SnowTint, WireColor, SNOW_PRESETS};
use crate::flakes::{self, Seg};
use crate::platform;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};
use std::time::{Duration, Instant};

// ---- palette -------------------------------------------------------------------
const BG: Color32 = Color32::from_rgb(246, 245, 242);
const SIDEBAR: Color32 = Color32::from_rgb(237, 235, 230);
const SURFACE: Color32 = Color32::from_rgb(255, 255, 255);
const SURFACE2: Color32 = Color32::from_rgb(240, 238, 234);
const HOVER: Color32 = Color32::from_rgb(248, 247, 244);
const BORDER: Color32 = Color32::from_rgb(226, 223, 217);
const ACCENT: Color32 = Color32::from_rgb(28, 92, 58); // pine green
const ACCENT_SOFT: Color32 = Color32::from_rgb(228, 239, 231);
const BERRY: Color32 = Color32::from_rgb(176, 36, 44); // holly red
const ACCENT_INK: Color32 = Color32::from_rgb(255, 255, 255);
const TEXT: Color32 = Color32::from_rgb(30, 34, 31);
const MUTED: Color32 = Color32::from_rgb(106, 110, 105);
const FAINT: Color32 = Color32::from_rgb(156, 158, 153);
const NIGHT: Color32 = Color32::from_rgb(22, 26, 36);

const CONTENT_MAX: f32 = 780.0;

fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

// ---- light presets ---------------------------------------------------------------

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
    Preset { name: "Cozy Classic", blurb: "Old-fashioned bulbs, slowly changing colors", palette: PaletteId::Classic, pattern: Pattern::ColorShift, style: BulbStyle::Classic, size: 1.0, spacing: 44.0, sag: 26.0, swag: 260.0, wire: WireColor::Green, glow: 1.0, speed: 1.0, flow: false, shuffle: false },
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
    let deadline = Instant::now() + Duration::from_secs(2);
    let _instance = loop {
        if let Some(instance) = platform::SingleInstance::acquire(windows::core::w!("Local\\HolidayLights.Settings")) {
            break instance;
        }
        // The previous window can disappear before eframe releases the mutex.
        if platform::focus_settings_window() || Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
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
            .with_inner_size([940.0, 740.0])
            .with_min_inner_size([660.0, 480.0])
            .with_resizable(true)
            .with_maximize_button(true)
            .with_minimize_button(true)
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Lights,
    Snow,
    Yard,
    General,
}

struct SettingsApp {
    s: Settings,
    sent: Settings,
    active_effects: Option<[platform::EffectState; 3]>,
    running: bool,
    last_probe: Instant,
    last_spawn: Option<Instant>,
    start: Instant,
    quirks: Vec<Quirks>,
    designs: Vec<Vec<Seg>>,
    page: Page,
    twinkle_advanced: bool,
    sparkles_advanced: bool,
    snow_advanced: bool,
    titlebar_done: bool,
    yard: Option<YardView>,
    yard_trash_rect: Option<(Rect, platform::BoxGrid)>,
    sent_yard_trash: Option<(isize, Option<platform::YardTrash>)>,
    gym_rect: Option<(Rect, platform::BoxGrid)>,
    sent_gym: Option<(isize, Option<platform::YardTrash>)>,
    controller: Option<windows::Win32::Foundation::HWND>,
    settings_hwnd: Option<isize>,
    trash_feedback: usize,
    trash_poof: Option<Instant>,
    /// when the overlay's "yard is full" note was last looked for
    flag_check: Instant,
    /// the "yard is full" explanation is up
    limit_help: bool,
    tree_help: bool,
    /// bring the box into view on the next frame of the Yard page
    scroll_to_room: bool,
    /// the "Check for updates" button's progress, filled in by its thread
    update: std::sync::Arc<std::sync::Mutex<crate::updater::Manual>>,
    /// when a swapped-in update was handed to the app to restart into
    update_sent: Option<Instant>,
}

/// The Yard page's pictures and what it last read from yard.json.
struct YardView {
    painter: Option<crate::album::Painter>,
    pics: std::collections::HashMap<String, egui::TextureHandle>,
    /// what the Christmas clock read when `pics` were drawn
    clock: crate::advent::Left,
    inventory: crate::yard::Inventory,
    held: Option<u32>,
    positions: std::collections::HashMap<u32, Vec2>,
    withdrawing: std::collections::HashMap<u32, Instant>,
    gift_previews: std::collections::HashMap<&'static str, GiftPreview>,
    gift_start: Instant,
    gift_seed: u32,
    /// the admin panel (dev builds): which find is picked, and the day being pretended
    admin_pick: usize,
    stage_pick: usize,
    admin_day: u8,
    read_at: Instant,
    stamp: Option<std::time::SystemTime>,
    confirm_clear: bool,
    gym: GymView,
    /// a found one opened up big, moving
    zoom: Option<Zoom>,
}

impl YardView {
    fn new(inventory: crate::yard::Inventory, gift_seed: u32) -> Self {
        Self {
            painter: None,
            pics: Default::default(),
            clock: crate::advent::countdown(),
            inventory,
            held: None,
            positions: Default::default(),
            withdrawing: Default::default(),
            gift_previews: Default::default(),
            gift_start: Instant::now(),
            gift_seed,
            admin_pick: 0,
            stage_pick: 0,
            admin_day: crate::advent::pretend_day(),
            zoom: None,
            read_at: Instant::now(),
            stamp: yard_stamp(),
            confirm_clear: false,
            gym: GymView::default(),
        }
    }
}

/// The gym's pictures: the room (how wide, and without which machine), and whoever's
/// in it, drawn afresh each frame while there's someone.
#[derive(Default)]
struct GymView {
    room: Option<(RoomKey, egui::TextureHandle)>,
    stage: Option<egui::TextureHandle>,
    /// the machine somebody already small enough is held over, and since when
    turned_away: Option<(Workout, Instant)>,
}

/// What the picture of the room was drawn for: its width, the machine in use, and any
/// machine that's rocking.
type RoomKey = (u32, Option<Workout>, Option<(Workout, f32)>);

#[derive(Default)]
struct GiftPreview {
    start: Option<Instant>,
    delay_ms: u64,
    first_color: Option<u32>,
    cycle_color: Option<(u64, Option<u32>)>,
    bounds: std::collections::HashMap<Option<u32>, [f32; 4]>,
    last_frame: Option<(u32, Option<u64>, Option<u32>)>,
    tex: Option<egui::TextureHandle>,
}

/// Leave time for the full click reaction before changing colors.
const GIFT_CYCLE_MS: u64 = 4_067;
const TRASH_POOF_DURATION: Duration = Duration::from_millis(480);

fn color_seed(item: &crate::advent::Item, color: u32) -> Option<u32> {
    match item.find {
        crate::advent::Find::Thing(d) if d.colors() > 1 => Some(17 - 17 % d.colors() + color),
        _ => None,
    }
}

fn picture_image(mut picture: crate::album::Pic, grayscale: bool) -> egui::ColorImage {
    if grayscale {
        for pixel in picture.rgba.chunks_exact_mut(4) {
            let luma = (u16::from(pixel[0]) * 54 + u16::from(pixel[1]) * 183 + u16::from(pixel[2]) * 19) / 256;
            pixel[..3].fill(luma as u8);
        }
    }
    egui::ColorImage::from_rgba_premultiplied([picture.size as usize, picture.size as usize], &picture.rgba)
}

impl GiftPreview {
    fn color(&mut self, cycle: u64, colors: &[u32]) -> Option<u32> {
        if let Some((current, color)) = self.cycle_color {
            if current == cycle && color.is_none_or(|color| colors.contains(&color)) {
                return color;
            }
        }
        let first = self.first_color.and_then(|color| colors.iter().position(|&c| c == color)).unwrap_or(0);
        let color = colors.get((first + cycle as usize) % colors.len().max(1)).copied();
        self.cycle_color = Some((cycle, color));
        color
    }

    fn frame(
        &mut self, ctx: &egui::Context, painter: &mut crate::album::Painter,
        item: &crate::advent::Item, px: u32, colors: &[u32], frame_ms: u64,
    ) -> (Option<&egui::TextureHandle>, Option<u32>) {
        let age = self.start.get_or_insert_with(Instant::now).elapsed().as_millis() as u64;
        let playback = age.checked_sub(self.delay_ms);
        let elapsed = playback.unwrap_or(0);
        let cycle = elapsed / GIFT_CYCLE_MS;
        let color = self.color(cycle, colors);
        let seed = color.and_then(|color| color_seed(item, color));
        let cycle_ms = elapsed % GIFT_CYCLE_MS;
        let frame_ms_elapsed = cycle_ms - cycle_ms % frame_ms;
        let frame_key = (px, playback.map(|_| cycle * GIFT_CYCLE_MS + frame_ms_elapsed), seed);
        if self.last_frame != Some(frame_key) {
            let look = crate::album::Look { seed, ..Default::default() };
            if let std::collections::hash_map::Entry::Vacant(entry) = self.bounds.entry(seed) {
                if let Some(bounds) = painter.look_bounds(item.find, look) {
                    entry.insert(bounds);
                }
            }
            if let Some(&bounds) = self.bounds.get(&seed) {
                let t = (cycle * GIFT_CYCLE_MS + frame_ms_elapsed) as f32 / 1000.0;
                let look = crate::album::Look { reaction: playback.map(|_| frame_ms_elapsed as f32 / 1000.0), ..look };
                if let Some(picture) = painter.look_in(px, item.find, t, bounds, 0.8, look) {
                    let unknown = seed.is_none() && color_seed(item, 0).is_some();
                    let image = picture_image(picture, unknown);
                    match &mut self.tex {
                        Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                        None => self.tex = Some(ctx.load_texture(item.key, image, egui::TextureOptions::LINEAR)),
                    }
                    self.last_frame = Some(frame_key);
                }
            }
        }
        (self.tex.as_ref(), color)
    }
}

fn gift_delay(seed: u32, key: &str) -> u64 {
    (hash(seed, egui::Id::new(key).value() as u32) * GIFT_CYCLE_MS as f32) as u64
}

#[test]
fn gift_preview_keeps_its_color_when_a_new_color_is_found_mid_cycle() {
    let mut zoom = GiftPreview { first_color: Some(2), ..Default::default() };
    assert_eq!(zoom.color(0, &[2, 3]), Some(2));
    assert_eq!(zoom.color(1, &[2, 3]), Some(3));
    assert_eq!(zoom.color(1, &[0, 2, 3, 4]), Some(3));
    assert_eq!(zoom.color(2, &[0, 2, 3, 4]), Some(4));
    assert_ne!(gift_delay(45, "candycane"), gift_delay(45, "ornament"));
}

struct Zoom {
    item: &'static crate::advent::Item,
    day: usize,
    preview: GiftPreview,
}

/// A kraft box with folding flaps, red ribbon and a paper label.
fn paint_box(p: &egui::Painter, c: Pos2, open: bool) {
    let brown = Color32::from_rgb(129, 76, 40);
    let kraft = Color32::from_rgb(227, 166, 94);
    let edge = Stroke::new(1.2_f32, brown);
    let body = Rect::from_center_size(c + vec2(0.0, 4.0), vec2(26.0, 18.0));
    p.rect(body, 2.0, kraft, edge, StrokeKind::Inside);
    p.rect_filled(Rect::from_center_size(c + vec2(0.0, 4.0), vec2(5.0, 16.0)), 0.0, BERRY);
    p.rect_filled(Rect::from_center_size(c + vec2(0.0, 5.0), vec2(13.0, 6.0)), 1.5, Color32::from_rgb(255, 242, 207));
    p.line_segment([c + vec2(-4.0, 5.0), c + vec2(4.0, 5.0)], Stroke::new(1.0_f32, brown));
    let lift = if open { 6.0 } else { 0.0 };
    p.rect_filled(Rect::from_center_size(c - vec2(0.0, 6.0), vec2(25.0, 4.0)), 1.0, brown);
    for side in [-1.0, 1.0] {
        let x = side * (5.0 + lift);
        p.circle_filled(c + vec2(x, -9.0 - lift), 4.5, BERRY);
        p.circle_filled(c + vec2(x - 1.2, -10.5 - lift), 1.1, Color32::WHITE);
        let flap = vec![c + vec2(0.0, -4.0), c + vec2(13.0 * side, -4.0),
            c + vec2(17.0 * side, -9.0 - lift), c + vec2((2.0 + lift) * side, -9.0 - lift)];
        p.add(Shape::convex_polygon(flap, Color32::from_rgb(249, 201, 135), edge));
    }
}

/// A shallow gift box lined with printed paper. Draw only the visible rows.
fn box_lining(p: &egui::Painter, bounds: Rect, armed: bool, pulse: f32) {
    let rim = if armed || pulse > 0.0 { ACCENT } else { Color32::from_rgb(161, 57, 54) };
    p.rect_filled(bounds.translate(vec2(0.0, 2.0)), 13.0, Color32::from_black_alpha(24));
    p.rect_filled(bounds, 13.0, rim);
    p.rect_stroke(bounds.shrink(2.0), 11.0, Stroke::new(1.0_f32, Color32::from_white_alpha(92)), StrokeKind::Inside);
    let paper = bounds.shrink(5.0);
    let fill = if armed { ACCENT_SOFT } else { Color32::from_rgb(255, 249, 235) };
    p.rect_filled(paper, 8.0, fill);
    p.rect_stroke(paper, 8.0, Stroke::new(1.5_f32, Color32::from_black_alpha(28)), StrokeKind::Inside);
    let rows = (paper.height() / 26.0).floor() as i32;
    let cols = (paper.width() / 44.0).floor() as i32;
    for row in 0..rows {
        let y = paper.center().y + (row as f32 - (rows - 1) as f32 * 0.5) * 26.0;
        if y < p.clip_rect().top() - 9.0 || y > p.clip_rect().bottom() + 9.0 { continue }
        for col in 0..cols - row % 2 {
            let x = paper.center().x + (col as f32 - (cols - 1 - row % 2) as f32 * 0.5) * 44.0;
            let c = pos2(x, y);
            let pine = Color32::from_rgba_unmultiplied(37, 106, 68, 65);
            let red = Color32::from_rgba_unmultiplied(173, 44, 48, 62);
            match (row + col) % 3 {
                0 => {
                    for h in [-3.0, 1.0, 5.0] {
                        let w = 4.0 + h * 0.25;
                        p.add(Shape::convex_polygon(vec![c + vec2(-w, h), c + vec2(0.0, h - 5.0), c + vec2(w, h)], pine, Stroke::NONE));
                    }
                    p.line_segment([c + vec2(0.0, 5.0), c + vec2(0.0, 7.0)], Stroke::new(1.6_f32, pine));
                }
                1 => {
                    for v in [vec2(0.0, 6.0), vec2(5.2, 3.0), vec2(-5.2, 3.0)] {
                        p.line_segment([c - v, c + v], Stroke::new(1.5_f32, red));
                    }
                }
                _ => {
                    for d in [vec2(-2.5, 0.0), vec2(2.5, 0.0), vec2(0.0, 4.0)] {
                        p.circle_filled(c + d, 2.3, red);
                    }
                    p.line_segment([c - vec2(1.0, 2.0), c - vec2(4.0, 5.0)], Stroke::new(2.6_f32, pine));
                }
            }
            if col + 1 < cols - row % 2 {
                p.circle_filled(c + vec2(22.0, 0.0), 1.4, Color32::from_rgb(230, 204, 155));
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum BoxAction {
    Pick(u32),
    Move(u32, u32),
}

/// One continuous drop surface. Every item gets its own drag handle, even
/// when its art and color match another one exactly.
fn decoration_box(ui: &mut Ui, view: &mut YardView, active: bool, feedback: usize, poof: Option<Instant>, mut send: impl FnMut(BoxAction)) -> Option<(Rect, platform::BoxGrid)> {
    let tiles = &mut view.inventory.packed;
    view.withdrawing.retain(|id, since| since.elapsed() < Duration::from_millis(600)
        && tiles.iter().any(|tile| tile.id == *id));
    view.positions.retain(|id, _| tiles.iter().any(|tile| tile.id == *id));
    if !active || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        view.held = None;
    }
    let width = ui.available_width();
    let cols = ((width - 20.0) / 70.0).floor().max(1.0) as usize;
    let pitch = (width - 20.0) / cols as f32;
    let size = pitch.min(74.0) - 8.0;
    let px = (size * ui.ctx().pixels_per_point()).round() as u32;
    let incoming = (feedback & 0xffff).checked_sub(1).filter(|_| active && view.held.is_none());
    let armed = incoming.is_some();
    let count = tiles.len() - view.withdrawing.len();
    let height = 32.0 + (count + usize::from(armed)).div_ceil(cols).max(1) as f32 * pitch;
    let (bounds, _) = ui.allocate_exact_size(vec2(width, height.max(104.0)), Sense::hover());
    let clipped = bounds.intersect(ui.clip_rect());
    if !clipped.is_positive() { return None }
    let scale = ui.ctx().pixels_per_point();
    let grid = platform::BoxGrid {
        origin: [((bounds.left() + 10.0) * scale).round() as i32, ((bounds.top() + 16.0) * scale).round() as i32],
        width: ((width - 20.0) * scale).round() as u32,
        cols: cols as u32,
    };
    let pulse = poof.map_or(0.0, |t| (1.0 - t.elapsed().as_secs_f32() / TRASH_POOF_DURATION.as_secs_f32()).max(0.0));
    let p = ui.painter().clone();
    box_lining(&p, bounds, armed, pulse);
    let slot = |i: usize| vec2(10.0 + (i % cols) as f32 * pitch + pitch * 0.5,
        16.0 + (i / cols) as f32 * pitch + pitch * 0.5);
    let mut order: Vec<_> = tiles.iter().filter(|tile| !view.withdrawing.contains_key(&tile.id))
        .map(|tile| tile.id).collect();
    let (press, pointer, released, down, dt) = ui.input(|i| (
        i.events.iter().find_map(|event| match event {
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. } => Some(*pos),
            _ => None,
        }),
        i.pointer.interact_pos(), i.pointer.primary_released(), i.pointer.primary_down(), i.stable_dt,
    ));
    if let Some(pos) = press.filter(|pos| active && clipped.contains(*pos)) {
        for (i, &id) in order.iter().enumerate() {
            let center = bounds.min + view.positions.get(&id).copied().unwrap_or_else(|| slot(i));
            if Rect::from_center_size(center, Vec2::splat(size)).contains(pos) {
                view.held = Some(id);
                send(BoxAction::Pick(id));
                break;
            }
        }
    }
    let draw_gap = |to: usize| {
        let gap = Rect::from_center_size(bounds.min + slot(to), Vec2::splat(size));
        p.rect(gap, 10.0, ACCENT_SOFT, Stroke::new(1.5_f32, ACCENT), StrokeKind::Inside);
    };
    let insertion = incoming.map(|i| i.min(order.len()));
    if let Some(to) = insertion {
        draw_gap(to);
        ui.ctx().request_repaint();
    }
    // Only commit on release. Leaving the box or cancelling restores the original order.
    if let Some(id) = view.held {
        ui.ctx().request_repaint();
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if let Some(from) = order.iter().position(|&item| item == id) {
            if let Some(pos) = pointer.filter(|pos| clipped.contains(*pos)) {
                let local = pos - bounds.min;
                let to = grid.slot((pos.x * scale).round() as i32, (pos.y * scale).round() as i32)
                    .min(order.len() - 1);
                let target = order[to];
                order.remove(from);
                order.insert(to, id);
                if released {
                    if from != to {
                        send(BoxAction::Move(id, target));
                        let src = tiles.iter().position(|t| t.id == id).unwrap();
                        let dst = tiles.iter().position(|t| t.id == target).unwrap();
                        let item = tiles.remove(src);
                        tiles.insert(dst, item);
                    }
                    view.positions.insert(id, local);
                } else {
                    draw_gap(to);
                    let edge = ui.clip_rect();
                    let speed = (pos.y - edge.bottom() + 32.0).max(0.0) - (edge.top() + 32.0 - pos.y).max(0.0);
                    if speed != 0.0 { ui.scroll_with_delta(vec2(0.0, -speed * dt * 14.0)); }
                }
            } else if released || down {
                order.remove(from);
                // Hide the stale ticket until the overlay saves, with a fallback for rejected drops.
                if released { view.withdrawing.insert(id, Instant::now()); }
            }
        }
        if released || !down { view.held = None; }
    }
    if tiles.is_empty() && !armed {
        let c = bounds.center();
        let label = if active { "Drag items here to store them" } else { "Your box is empty" };
        let tag = Rect::from_center_size(c, vec2(246.0, 46.0));
        p.rect(tag, 9.0, SURFACE, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
        paint_box(&p, c - vec2(95.0, 0.0), armed);
        p.text(c + vec2(16.0, 0.0), Align2::CENTER_CENTER, label, semibold(12.5), ACCENT);
    }
    for (i, id) in order.into_iter().enumerate() {
        if view.held == Some(id) { continue }
        let tile = tiles.iter().find(|t| t.id == id).unwrap();
        let key = format!("box-{px}-{}", tile.id);
        let dest = slot(i + usize::from(insertion.is_some_and(|to| i >= to)));
        let offset = view.positions.entry(id).or_insert(dest);
        if (*offset - dest).length_sq() > 0.04 {
            *offset += (dest - *offset) * (1.0 - (-24.0 * dt.min(0.05)).exp());
            ui.ctx().request_repaint();
        } else {
            *offset = dest;
        }
        let rect = Rect::from_center_size(bounds.min + *offset, Vec2::splat(size));
        if !ui.is_rect_visible(rect) { continue }
        let resp = ui.interact(rect, ui.id().with(("packed", id)), if active { Sense::drag() } else { Sense::hover() });
        if active && view.held.is_none() && resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            p.rect_filled(rect, 10.0, Color32::WHITE);
        }
        if let Some((find, look)) = tile.art {
            if !view.pics.contains_key(&key) {
                if let Some(pic) = view.painter.as_mut().and_then(|p| {
                    let bounds = p.look_bounds(find, look)?;
                    p.look_in(px, find, 0.75, bounds, 0.90, look)
                }) {
                    view.pics.insert(key.clone(), ui.ctx().load_texture(&key, picture_image(pic, false), egui::TextureOptions::LINEAR));
                }
            }
            if let Some(tex) = view.pics.get(&key) {
                p.image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
            } else {
                p.text(rect.center(), Align2::CENTER_CENTER, tile.name, FontId::proportional(10.0), TEXT);
            }
        } else {
            let c = rect.center();
            p.rect_filled(Rect::from_center_size(c, vec2(32.0, 28.0)), 3.0, BERRY);
            p.rect_filled(Rect::from_center_size(c - vec2(0.0, 10.0), vec2(36.0, 8.0)), 2.0, ACCENT);
            let gold = Color32::from_rgb(248, 196, 69);
            p.rect_filled(Rect::from_center_size(c, vec2(6.0, 28.0)), 1.0, gold);
            for x in [-5.0, 5.0] {
                p.circle_stroke(c + vec2(x, -18.0), 4.5, Stroke::new(3.0_f32, gold));
            }
        }
        resp.on_hover_text(tile.name);
    }
    active.then_some((clipped, grid))
}

/// The gym: one picture of a room, each machine in it a place to drop someone. `held`
/// is what the overlay says about what's being dragged over it (`platform::gym_feedback`).
fn gym_floor(ui: &mut Ui, view: &mut YardView, active: bool, held: usize, minimized: bool) -> Option<(Rect, platform::BoxGrid)> {
    let ppp = ui.ctx().pixels_per_point();
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, width * gym::ROOM.1 / gym::ROOM.0), Sense::hover());
    let guest = view.inventory.gym;
    let t = guest.map_or(gym::LEN, |g| gym::elapsed(g.since));
    let guest = guest.filter(|_| t < gym::LEN);
    let answer = held & 0xff;
    let over = (answer != 0).then(|| Workout::from_u8((held >> 8) as u8));
    let caption = match (answer, guest) {
        (2, _) => "That one can't work out. Bring an animal or a friend.".to_string(),
        (4, _) => "Small enough already! Feed them up first, then bring them back.".to_string(),
        (3, Some(g)) => format!("One at a time. The {} is almost done.", g.name.to_lowercase()),
        (1, _) => format!("Let go to start: {}.", over.map_or("", Workout::name).to_lowercase()),
        (_, Some(g)) => format!("The {} is working up a sweat. One size smaller coming up.", g.name.to_lowercase()),
        _ => "Each visit takes off one size, whichever machine you pick. They hop back out when they're done.".to_string(),
    };
    ui.add_space(4.0);
    // someone who's small enough already: the words pulse, and the machine rocks
    let small = over.filter(|_| answer == 4);
    if view.gym.turned_away.map(|r| r.0) != small {
        view.gym.turned_away = small.map(|w| (w, Instant::now()));
    }
    let (pulse, tilt) = view.gym.turned_away.map_or((0.0, 0.0), |(_, since)| gym::turned_away(since.elapsed().as_secs_f32()));
    let grow = 1.0 + 0.07 * pulse;
    let from = ui.cursor().left_top().to_vec2() + vec2(0.0, 8.0);
    ui.with_visual_transform(egui::emath::TSTransform::new(from * (1.0 - grow), grow), |ui| {
        ui.label(RichText::new(caption).size(12.0).color(MUTED.lerp_to_gamma(BERRY, pulse)));
    });
    let clipped = rect.intersect(ui.clip_rect());
    if !clipped.is_positive() || minimized {
        return None;
    }
    let p = ui.painter_at(rect);
    let px = (width * ppp).round().max(1.0) as u32;
    let busy = guest.map(|g| g.work);
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    let tilt = small.filter(|w| tilt != 0.0 && busy != Some(*w)).map(|w| (w, tilt));
    let key = (px, busy, tilt);
    if view.gym.room.as_ref().is_none_or(|(k, _)| *k != key) {
        if let Some((h, rgba)) = view.painter.as_mut().and_then(|painter| painter.gym_room(px, busy, tilt)) {
            let image = egui::ColorImage::from_rgba_premultiplied([px as usize, h as usize], &rgba);
            match &mut view.gym.room {
                Some((k, tex)) => {
                    tex.set(image, egui::TextureOptions::LINEAR);
                    *k = key;
                }
                none => *none = Some((key, ui.ctx().load_texture("gym-room", image, egui::TextureOptions::LINEAR))),
            }
        }
    }
    if let Some((.., tex)) = &view.gym.room {
        p.add(egui::epaint::RectShape::filled(rect, CornerRadius::same(12), Color32::WHITE).with_texture(tex.id(), uv));
    }
    let unit = width / gym::ROOM.0;
    let share = width / Workout::ALL.len() as f32;
    let zone = |w: Workout| Rect::from_min_size(rect.min + vec2(share * w as u8 as f32, 0.0), vec2(share, rect.height()));
    // the machine about to be dropped on lights up
    if let Some(w) = over {
        let z = zone(w).shrink(3.0);
        let (glow, edge) = match answer {
            1 => (Color32::from_rgba_premultiplied(52, 46, 26, 52), Stroke::new(3.0_f32, ACCENT)),
            _ => (Color32::from_rgba_premultiplied(34, 32, 30, 70), Stroke::new(2.0_f32, FAINT)),
        };
        p.rect(z, 10.0, glow, edge, StrokeKind::Inside);
        ui.ctx().request_repaint();
    }
    if let Some(g) = guest {
        if let Some((size, rgba)) = view.painter.as_mut().and_then(|painter| painter.gym_stage(px, &g, t)) {
            let image = egui::ColorImage::from_rgba_premultiplied([size[0] as usize, size[1] as usize], &rgba);
            match &mut view.gym.stage {
                Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                none => *none = Some(ui.ctx().load_texture("gym-stage", image, egui::TextureOptions::LINEAR)),
            }
            if let Some(tex) = &view.gym.stage {
                let x = rect.center().x + g.work.x() * unit;
                let at = Rect::from_min_max(pos2(x - gym::STAGE * 0.5 * unit, rect.top()), pos2(x + gym::STAGE * 0.5 * unit, rect.bottom()));
                p.image(tex.id(), at, uv, Color32::WHITE);
            }
        }
    } else {
        view.gym.stage = None;
    }
    // what each of them is, on the floor in front
    for w in Workout::ALL {
        let done = guest.filter(|g| g.work == w).map_or(0, |g| g.who.count(w, t));
        let label = if done > 0 { format!("{} · {done}", w.name()) } else { w.name().to_string() };
        let text = p.layout_no_wrap(label, semibold((unit * 6.6).clamp(9.0, 12.5)), Color32::from_rgb(88, 48, 22));
        let at = pos2(zone(w).center().x, rect.bottom() - 6.5 * unit);
        let plate = Rect::from_center_size(at, text.size() + vec2(12.0, 3.0));
        p.rect_filled(plate, 7.0, if over == Some(w) && answer == 1 { Color32::from_rgb(255, 236, 170) } else { Color32::from_rgba_unmultiplied(255, 246, 226, 215) });
        p.galley(at - text.size() * 0.5, text, Color32::BLACK);
    }
    p.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
    let grid = platform::BoxGrid {
        origin: [(rect.left() * ppp).round() as i32, (rect.top() * ppp).round() as i32],
        width: (width * ppp).round() as u32,
        cols: Workout::ALL.len() as u32,
    };
    active.then_some((clipped, grid))
}

#[test]
fn incoming_yard_item_opens_a_gap_without_mutating_inventory() {
    let mut view = YardView::new(Default::default(), 0);
    for id in [10, 11] {
        view.inventory.packed.push(crate::yard::BoxTile { id, name: "Present", art: None });
    }
    let ctx = egui::Context::default();
    let mut frame = |feedback| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 300.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                decoration_box(ui, &mut view, true, feedback, None, |_| panic!("unexpected pickup"));
            });
        });
        (view.positions[&10], view.positions[&11])
    };
    let initial = frame(0);
    let preview = frame(2); // slot 1, between the two copies
    assert_eq!(preview.0, initial.0);
    assert!(preview.1.x > initial.1.x);
    assert!(frame(0).1.x < preview.1.x);
    assert_eq!(view.inventory.packed.len(), 2);
}

#[test]
fn box_reorders_matching_copies_only_on_release() {
    use egui::{Event, PointerButton, RawInput};
    let mut view = YardView::new(Default::default(), 0);
    view.inventory.packed.push(crate::yard::BoxTile { id: 42, name: "Present", art: None });
    for id in [43, 44] {
        view.inventory.packed.push(crate::yard::BoxTile { id, name: "Present", art: None });
    }
    let ctx = egui::Context::default();
    let mut pickups = Vec::new();
    let mut frame = |events| {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 300.0))), events, ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                decoration_box(ui, &mut view, true, 0, None, |id| pickups.push(id));
            });
        });
    };
    let start = pos2(55.0, 58.0);
    let end = pos2(200.0, 58.0);
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(vec![]);
    frame(vec![Event::PointerMoved(start), button(start, true)]);
    frame(vec![Event::PointerMoved(end)]);
    frame(vec![button(end, false)]);
    assert_eq!(pickups, [BoxAction::Pick(42), BoxAction::Move(42, 44)]);
    assert_eq!(view.inventory.packed.iter().map(|t| t.id).collect::<Vec<_>>(), [43, 44, 42]);
    assert!(view.withdrawing.is_empty());
}

#[test]
fn box_gesture_hands_off_once_even_when_drag_leaves_settings() {
    use egui::{Event, PointerButton, RawInput};
    let mut view = YardView::new(Default::default(), 0);
    view.inventory.packed.push(crate::yard::BoxTile { id: 42, name: "Present", art: None });
    let ctx = egui::Context::default();
    let mut pickups = Vec::new();
    let mut frame = |events| {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 300.0))), events, ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                decoration_box(ui, &mut view, true, 0, None, |id| pickups.push(id));
            });
        });
    };
    let start = pos2(55.0, 58.0);
    let outside = pos2(720.0, 240.0);
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(vec![]);
    frame(vec![Event::PointerMoved(start), button(start, true), Event::PointerMoved(pos2(380.0, 180.0))]);
    frame(vec![Event::PointerMoved(pos2(240.0, 120.0))]);
    frame(vec![Event::PointerMoved(outside)]);
    frame(vec![button(outside, false), Event::PointerGone]);
    assert_eq!(pickups, [BoxAction::Pick(42)]);
    assert!(view.withdrawing.contains_key(&42));
}

/// A little padlock over a tile whose day hasn't come yet.
fn padlock(p: &egui::Painter, c: Pos2) {
    let col = Color32::from_rgb(120, 116, 108);
    let body = Rect::from_center_size(c + vec2(0.0, 5.0), vec2(20.0, 15.0));
    // the shackle: a half ring on two short legs
    let (r, top) = (6.0_f32, c.y - 2.0);
    let mut pts = vec![pos2(c.x - r, body.top())];
    for i in 0..=12 {
        let a = std::f32::consts::PI * (1.0 + i as f32 / 12.0);
        pts.push(pos2(c.x + r * a.cos(), top + r * a.sin()));
    }
    pts.push(pos2(c.x + r, body.top()));
    p.add(egui::Shape::line(pts, Stroke::new(2.6_f32, col)));
    p.rect_filled(body, CornerRadius::same(3), col);
    p.circle_filled(body.center() - vec2(0.0, 1.0), 2.0, SURFACE2);
    p.line_segment([body.center(), body.center() + vec2(0.0, 3.5)], Stroke::new(1.6_f32, SURFACE2));
}

fn yard_stamp() -> Option<std::time::SystemTime> {
    std::fs::metadata(config::config_dir().join("yard.json")).and_then(|m| m.modified()).ok()
}

fn trash_client_rect(rect: Rect, pixels_per_point: f32) -> Option<[i32; 4]> {
    let [l, t, r, b] = [
        (rect.left() * pixels_per_point).ceil() as i32,
        (rect.top() * pixels_per_point).ceil() as i32,
        (rect.right() * pixels_per_point).floor() as i32,
        (rect.bottom() * pixels_per_point).floor() as i32,
    ];
    (l < r && t < b).then_some([l, t, r, b])
}

#[test]
fn trash_bounds_use_only_visible_pixels_at_current_scale() {
    let target = Rect::from_min_max(pos2(40.0, 10.0), pos2(200.0, 75.0));
    let viewport = Rect::from_min_max(pos2(0.0, 34.5), pos2(300.0, 120.0));
    assert_eq!(trash_client_rect(target.intersect(viewport), 1.5), Some([60, 52, 300, 112]));
    assert_eq!(trash_client_rect(target.translate(vec2(0.0, -80.0)).intersect(viewport), 1.5), None);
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

        let (mut s, _) = config::load();
        let controller = platform::controller_hwnd();
        let active_effects = controller.and_then(platform::active_effects);
        if let Some([lights, snow, yard]) = active_effects {
            s.enabled = lights.on;
            s.snow.enabled = snow.on;
            s.yard.enabled = yard.on;
        }
        let settings_hwnd = cc.window_handle().ok().and_then(|handle| match handle.as_raw() {
            RawWindowHandle::Win32(handle) => {
                platform::mark_settings_window(windows::Win32::Foundation::HWND(handle.hwnd.get() as *mut _));
                Some(handle.hwnd.get())
            }
            _ => None,
        });
        SettingsApp {
            sent: s.clone(),
            s,
            active_effects,
            running: controller.is_some(),
            last_probe: Instant::now(),
            last_spawn: None,
            start: Instant::now(),
            quirks: (0..96).map(Quirks::new).collect(),
            designs: (0..24).map(|i| flakes::crystal(i * 31 + 7)).collect(),
            page: if crate::updater::dev_build() && std::env::args().any(|arg| arg == "--yard") { Page::Yard } else { Page::General },
            twinkle_advanced: false,
            sparkles_advanced: false,
            snow_advanced: false,
            yard: None,
            yard_trash_rect: None,
            sent_yard_trash: None,
            gym_rect: None,
            sent_gym: None,
            controller,
            settings_hwnd,
            trash_feedback: controller.map_or(0, platform::yard_trash_feedback),
            trash_poof: None,
            titlebar_done: false,
            flag_check: Instant::now() - Duration::from_secs(1),
            limit_help: false,
            tree_help: false,
            scroll_to_room: false,
            update: Default::default(),
            update_sent: None,
        }
    }

    fn push_changes(&mut self, start_overlay: bool) {
        if self.s == self.sent {
            return;
        }
        if let Some(controller) = platform::controller_hwnd() {
            let json = serde_json::to_vec(&(&self.sent, &self.s)).unwrap_or_default();
            if platform::send_copydata_to(controller, platform::COPY_SETTINGS_EDITS, &json, 500) {
                self.sent = self.s.clone();
            }
            return;
        }

        let current = match config::read() {
            Ok(settings) => settings.unwrap_or_default(),
            // An explicit edit can repair a corrupt file after loading defaults.
            Err(err) if err.kind() == std::io::ErrorKind::InvalidData => Settings::default(),
            Err(_) => return,
        };
        let merged = config::merge_edits(&current, &self.sent, &self.s);
        if !config::save(&merged) {
            return;
        }
        if merged.start_with_windows != current.start_with_windows {
            platform::set_autostart(merged.start_with_windows);
        }
        self.sent = merged.clone();
        self.s = merged;
        if start_overlay && self.s.anything_on() {
            let recently = self.last_spawn.is_some_and(|t| t.elapsed() < Duration::from_secs(3));
            if !recently {
                platform::spawn_self(&[]);
                self.last_spawn = Some(Instant::now());
            }
        }
    }

    fn sync_active_effects(&mut self) {
        let active = self.controller.and_then(platform::active_effects);
        if active == self.active_effects {
            return;
        }
        let previous = std::mem::replace(&mut self.active_effects, active);
        if let Some(active) = active {
            let switches = [&mut self.s.enabled, &mut self.s.snow.enabled, &mut self.s.yard.enabled];
            let sent = [&mut self.sent.enabled, &mut self.sent.snow.enabled, &mut self.sent.yard.enabled];
            for (index, (switch, sent)) in switches.into_iter().zip(sent).enumerate() {
                if *switch == *sent && previous.is_none_or(|old| old[index] != active[index]) {
                    *switch = active[index].on;
                    *sent = active[index].on;
                }
            }
        }
    }

    fn select_page(&mut self, page: Page) {
        if page == Page::Yard && self.page != page {
            if let Some(view) = &mut self.yard {
                view.gift_start = Instant::now();
                view.gift_seed = self.start.elapsed().as_micros() as u32;
                for (&key, preview) in &mut view.gift_previews {
                    preview.start = Some(view.gift_start);
                    preview.delay_ms = gift_delay(view.gift_seed, key);
                    preview.cycle_color = None;
                    preview.last_frame = None;
                }
            }
        }
        self.page = page;
    }

    fn publish_yard_trash(&mut self, pixels_per_point: f32) {
        let Some(controller) = self.controller else {
            self.sent_yard_trash = None;
            self.sent_gym = None;
            return;
        };
        let target = |area: Option<(Rect, platform::BoxGrid)>| area.and_then(|(rect, grid)| self.trash_target(rect, grid, pixels_per_point));
        let publish = |id: usize, area: Option<platform::YardTrash>, sent: &mut Option<(isize, Option<platform::YardTrash>)>| {
            let now = (controller.0 as isize, area);
            if *sent != Some(now) {
                if let Ok(bytes) = serde_json::to_vec(&area) {
                    if platform::send_copydata_to(controller, id, &bytes, 25) {
                        *sent = Some(now);
                    }
                }
            }
        };
        let (trash, gym) = (target(self.yard_trash_rect), target(self.gym_rect));
        publish(platform::COPY_YARD_TRASH, trash, &mut self.sent_yard_trash);
        publish(platform::COPY_GYM, gym, &mut self.sent_gym);
    }

    fn trash_target(&self, rect: Rect, grid: platform::BoxGrid, ppp: f32) -> Option<platform::YardTrash> {
        Some(platform::YardTrash {
            window: self.settings_hwnd?,
            process: std::process::id(),
            rect: trash_client_rect(rect, ppp)?,
            grid,
        })
    }

    fn current_preset(&self) -> Option<&'static Preset> {
        PRESETS.iter().find(|p| p.matches(&self.s))
    }

    fn t(&self) -> f32 {
        self.start.elapsed().as_secs_f32()
    }

    // ---- sidebar -------------------------------------------------------------------

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, CornerRadius::same(10), NIGHT);
            let on = self.s.enabled;
            let c = if on { [1.0, 0.70, 0.32] } else { [0.45, 0.40, 0.36] };
            if on {
                radial(p, r.center() + vec2(0.0, 3.0), 16.0, rgb(c), 0.35);
            }
            draw_bulb(p, r.center() + vec2(0.0, -8.0), vec2(0.0, 1.0), BulbStyle::Classic, 0.85, c, if on { 1.0 } else { 0.0 }, WireColor::Green);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("Holiday Lights").font(semibold(16.0)));
                let status = if !self.s.anything_on() {
                    "Everything is off"
                } else if !self.running {
                    if self.last_spawn.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
                        "Starting..."
                    } else {
                        "Stopped"
                    }
                } else {
                    "Running"
                };
                ui.label(RichText::new(status).size(12.0).color(MUTED));
            });
        });
        ui.add_space(18.0);

        let lights_sub = if self.s.enabled { "On" } else { "Off" };
        let snow_sub = if self.s.snow.enabled { "On" } else { "Off" };
        let yard_sub = if self.s.yard.enabled { "On" } else { "Off" };
        for (page, label, sub, icon) in [
            (Page::General, "General", None, Icon::Gear),
            (Page::Lights, "Lights", Some(lights_sub), Icon::Bulb),
            (Page::Snow, "Snow", Some(snow_sub), Icon::Flake),
            (Page::Yard, "Yard", Some(yard_sub), Icon::Snowman),
        ] {
            if nav_item(ui, label, sub, icon, self.page == page) {
                self.select_page(page);
            }
            ui.add_space(2.0);
        }

        // quick switches pinned to the bottom
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION"))).size(11.0).color(FAINT));
            ui.add_space(6.0);
            quick_switch(ui, "Yard", &mut self.s.yard.enabled);
            quick_switch(ui, "Snow", &mut self.s.snow.enabled);
            quick_switch(ui, "Lights", &mut self.s.enabled);
            ui.add_space(2.0);
            ui.label(RichText::new("QUICK SWITCHES").size(10.5).color(FAINT));
        });
    }

    // ---- pages -------------------------------------------------------------------------

    fn page_header(&mut self, ui: &mut Ui, title: &str, sub: &str, toggle: Option<bool>) -> Option<bool> {
        let mut out = None;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(title).font(semibold(24.0)));
                ui.label(RichText::new(sub).size(13.0).color(MUTED));
            });
            if let Some(mut on) = toggle {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if toggle_switch(ui, &mut on, 1.15).changed() {
                        out = Some(on);
                    }
                    ui.label(RichText::new(if on { "On" } else { "Off" }).size(13.0).color(if on { ACCENT } else { MUTED }));
                });
            }
        });
        ui.add_space(14.0);
        out
    }

    fn preview(&self, ui: &mut Ui, snow_first: bool) {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, 190.0), Sense::hover());
        let p = ui.painter_at(rect);
        let t = self.t();
        draw_backdrop(&p, rect);
        let bar = draw_taskbar(&p, rect);
        if self.s.snow.enabled || snow_first {
            let sn = if self.s.snow.enabled { self.s.snow.clone() } else { Snow { opacity: self.s.snow.opacity * 0.35, ..self.s.snow.clone() } };
            draw_snow(&p, rect, &sn, t, &self.designs, &bar);
        }
        if self.s.enabled || !snow_first {
            let mut ls = self.s.clone();
            if !self.s.enabled {
                ls.brightness *= 0.25;
            }
            draw_lights(&p, rect, &ls, t, &self.quirks, 1.0);
        }
        p.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
        // caption chip
        let what = match (self.s.enabled, self.s.snow.enabled) {
            (true, true) => "Live preview  ·  lights + snow",
            (true, false) => "Live preview  ·  lights",
            (false, true) => "Live preview  ·  snow",
            (false, false) if self.s.yard.enabled => "Preview  ·  only the yard is on",
            (false, false) => "Preview  ·  everything is off",
        };
        let font = FontId::proportional(11.5);
        let tw = ui.fonts(|f| f.layout_no_wrap(what.to_string(), font.clone(), TEXT).size().x);
        let chip = Rect::from_min_size(pos2(rect.right() - tw - 26.0, rect.bottom() - 52.0), vec2(tw + 16.0, 20.0));
        p.rect_filled(chip, CornerRadius::same(10), Color32::from_black_alpha(110));
        p.text(chip.center(), Align2::CENTER_CENTER, what, font, Color32::from_white_alpha(210));
    }

    fn lights_page(&mut self, ui: &mut Ui) {
        let sub = match self.current_preset() {
            Some(p) => format!("String lights along the edges of your screen  ·  {}", p.name),
            None => "String lights along the edges of your screen  ·  your own mix".to_string(),
        };
        if let Some(on) = self.page_header(ui, "Lights", &sub, Some(self.s.enabled)) {
            self.s.enabled = on;
        }
        self.preview(ui, false);

        section(ui, "Style", "Start from a look, then fine-tune anything below");
        self.presets(ui);

        section(ui, "Placement", "Where the string hangs");
        self.placement(ui);

        section(ui, "Colors", "");
        card(ui, |ui| {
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
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Your colors").size(13.0).color(MUTED));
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
            divider(ui);
            setting_row(ui, "Mix up the order", "Shuffle colors instead of repeating them in sequence", &mut self.s.shuffle);
            setting_row(ui, "Drifting colors", "Colors slowly travel along the string", &mut self.s.color_flow);
        });

        section(ui, "Animation", "");
        card(ui, |ui| {
            field_label(ui, "Pattern");
            let opts: Vec<(Pattern, &str)> = Pattern::ALL.iter().map(|p| (*p, p.label())).collect();
            let cols = if ui.available_width() > 640.0 { 9 } else { 5 };
            chip_grid(ui, &mut self.s.pattern, &opts, cols);
            ui.add_space(2.0);
            slider(ui, "Speed", &mut self.s.speed, 0.1..=4.0, false, |v| format!("{:.1}x", v));
            divider(ui);
            setting_row(ui, "Random twinkle", "Bulbs flicker now and then on their own, on top of any pattern", &mut self.s.twinkle.enabled);
            if self.s.twinkle.enabled {
                if advanced_toggle(ui, "Twinkle settings", &mut self.twinkle_advanced) {
                    let tw = &mut self.s.twinkle;
                    sub_panel(ui, |ui| {
                        slider(ui, "How often", &mut tw.rate, 0.2..=60.0, true, |v| format!("{:.1} / min", v));
                        hint(ui, "Average twinkles per bulb, per minute");
                        slider(ui, "Twinkle length", &mut tw.duration, 0.1..=4.0, true, |v| format!("{:.2} s", v));
                        hint(ui, "Short is a quick flicker, long is a slow fade out and back");
                        slider(ui, "Dim to", &mut tw.depth, 0.0..=1.0, false, |v| format!("{:.0}%", (1.0 - v) * 100.0));
                        hint(ui, "How dark a bulb gets at the bottom of a twinkle");
                        slider(ui, "Flashes", &mut tw.sparkle, 0.0..=1.0, false, |v| format!("{:.0}%", v * 100.0));
                        hint(ui, "Share of twinkles that flash brighter instead of dimming");
                        slider(ui, "Shimmer", &mut tw.shimmer, 0.0..=1.0, false, |v| format!("{:.0}%", v * 100.0));
                        hint(ui, "A constant, faint candle-like flicker on every bulb");
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Quick picks").size(12.5).color(MUTED));
                            for (name, rate, dur, depth, spark, shim) in [
                                ("Subtle", 2.0, 1.2, 0.4, 0.1, 0.05),
                                ("Classic", 4.0, 0.9, 0.65, 0.15, 0.10),
                                ("Lively", 14.0, 0.45, 0.8, 0.3, 0.15),
                                ("Candlelight", 6.0, 0.25, 0.35, 0.0, 0.6),
                            ] {
                                if small_button(ui, name) {
                                    tw.rate = rate;
                                    tw.duration = dur;
                                    tw.depth = depth;
                                    tw.sparkle = spark;
                                    tw.shimmer = shim;
                                }
                            }
                        });
                    });
                }
            }
            divider(ui);
            setting_row(ui, "Sparkles", "Little stars glint on the glass and in the air around the bulbs", &mut self.s.sparkles.enabled);
            if self.s.sparkles.enabled {
                if advanced_toggle(ui, "Sparkle settings", &mut self.sparkles_advanced) {
                    let sp = &mut self.s.sparkles;
                    sub_panel(ui, |ui| {
                        slider(ui, "How often", &mut sp.rate, 0.5..=60.0, true, |v| format!("{:.1} / min", v));
                        hint(ui, "Average sparkles per bulb, per minute");
                        slider(ui, "Size", &mut sp.size, 0.4..=2.5, false, |v| format!("{:.0}%", v * 100.0));
                        slider(ui, "Length", &mut sp.duration, 0.2..=2.5, true, |v| format!("{:.2} s", v));
                        hint(ui, "How long each sparkle stays lit");
                        slider(ui, "Around the bulb", &mut sp.spread, 0.0..=1.0, false, |v| format!("{:.0}%", v * 100.0));
                        hint(ui, "0% only on the glass, 100% mostly in the air around it");
                        slider(ui, "Bulb color", &mut sp.tint, 0.0..=1.0, false, |v| format!("{:.0}%", v * 100.0));
                        hint(ui, "How much of the bulb's color they pick up (0% is pure white)");
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Quick picks").size(12.5).color(MUTED));
                            for (name, rate, size, dur, spread, tint) in [
                                ("Subtle", 2.0, 0.8, 0.6, 0.3, 0.2),
                                ("Classic", 8.0, 1.2, 0.8, 0.5, 0.3),
                                ("Frosty", 10.0, 0.8, 0.5, 0.8, 0.0),
                                ("Dazzling", 20.0, 1.3, 0.6, 0.5, 0.4),
                            ] {
                                if small_button(ui, name) {
                                    sp.rate = rate;
                                    sp.size = size;
                                    sp.duration = dur;
                                    sp.spread = spread;
                                    sp.tint = tint;
                                }
                            }
                        });
                    });
                }
            }
        });

        section(ui, "Bulbs", "");
        card(ui, |ui| {
            field_label(ui, "Shape");
            chip_grid(ui, &mut self.s.bulb_style, &[(BulbStyle::Classic, "Classic"), (BulbStyle::Mini, "Mini"), (BulbStyle::Globe, "Globe")], 3);
            ui.add_space(2.0);
            slider(ui, "Size", &mut self.s.bulb_size, 0.5..=2.0, false, |v| format!("{:.0}%", v * 100.0));
            slider(ui, "Spacing", &mut self.s.spacing, 20.0..=120.0, false, |v| format!("{:.0} px", v));
            slider(ui, "Glow", &mut self.s.brightness, 0.1..=1.6, false, |v| format!("{:.0}%", v * 100.0));
        });

        section(ui, "Mouse", "");
        card(ui, |ui| {
            setting_row(ui, "Swing on touch", "Swipe through the string to make it sway and bounce", &mut self.s.physics);
            setting_row(ui, "Get out of the way", "Lights near your cursor fade out so you can see what's behind them", &mut self.s.fade_near_cursor);
        });

        section(ui, "Wire", "");
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(vec2(124.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_width(124.0);
                    ui.label(RichText::new("Color").size(13.0).color(MUTED));
                });
                ui.spacing_mut().item_spacing.x = 10.0;
                for wc in WireColor::ALL {
                    let c = wc.rgb();
                    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                    let sel = self.s.wire_color == wc;
                    let p = ui.painter();
                    if sel {
                        p.circle_stroke(rect.center(), 12.0, Stroke::new(2.0_f32, ACCENT));
                    } else if resp.hovered() {
                        p.circle_stroke(rect.center(), 12.0, Stroke::new(1.0_f32, MUTED));
                    }
                    p.circle_filled(rect.center(), 8.5, rgb(c));
                    p.circle_stroke(rect.center(), 8.5, Stroke::new(1.0_f32, Color32::from_black_alpha(30)));
                    if resp.on_hover_text(wc.label()).clicked() {
                        self.s.wire_color = wc;
                    }
                }
            });
            slider(ui, "Droop", &mut self.s.sag, 0.0..=120.0, false, |v| format!("{:.0} px", v));
            slider(ui, "Loop width", &mut self.s.swag_width, 80.0..=900.0, false, |v| format!("{:.0} px", v));
        });
    }

    fn presets(&mut self, ui: &mut Ui) {
        let t = self.t();
        let gap = 10.0;
        let avail = ui.available_width();
        let cols = (((avail + gap) / (190.0 + gap)).floor() as usize).clamp(1, 4);
        let w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let mut clicked = None;
        for row in PRESETS.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for p in row {
                    let selected = p.matches(&self.s);
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, 126.0), Sense::click());
                    let hovered = resp.hovered();
                    if hovered {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let painter = ui.painter();
                    let fill = if selected { ACCENT_SOFT } else if hovered { HOVER } else { SURFACE };
                    painter.rect_filled(rect, CornerRadius::same(12), fill);
                    let stroke = if selected { Stroke::new(1.5_f32, ACCENT) } else { Stroke::new(1.0_f32, BORDER) };
                    painter.rect_stroke(rect, CornerRadius::same(12), stroke, StrokeKind::Inside);
                    let thumb = Rect::from_min_size(rect.min + vec2(7.0, 7.0), vec2(rect.width() - 14.0, 62.0));
                    let live = selected || hovered;
                    let ps = p.settings(&self.s);
                    let tp = ui.painter_at(thumb);
                    tp.rect_filled(thumb, CornerRadius::same(8), NIGHT);
                    draw_lights(&tp, thumb, &ps, if live { t } else { 1.7 }, &self.quirks, 0.62);
                    // name on one line, the blurb on up to two, cut short with … rather than spilling out
                    let text_w = (rect.width() - 24.0).max(10.0);
                    let fit = |text: &str, font: FontId, col: Color32, rows: usize| {
                        let mut job = egui::text::LayoutJob::simple(text.to_string(), font, col, text_w);
                        job.wrap.max_rows = rows;
                        job.wrap.overflow_character = Some('…');
                        ui.fonts(|f| f.layout_job(job))
                    };
                    let name_col = if selected { ACCENT } else { TEXT };
                    painter.galley(pos2(rect.left() + 12.0, rect.top() + 75.0), fit(p.name, semibold(13.5), name_col, 1), name_col);
                    painter.galley(pos2(rect.left() + 12.0, rect.top() + 94.0), fit(p.blurb, FontId::proportional(11.5), MUTED, 2), MUTED);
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
    }

    fn placement(&mut self, ui: &mut Ui) {
        let gap = 10.0;
        let w = ((ui.available_width() - gap * 2.0) / 3.0).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (pl, label) in [(Placement::Top, "Top"), (Placement::Sides, "Sides"), (Placement::Frame, "All around")] {
                let sel = self.s.placement == pl;
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 90.0), Sense::click());
                let p = ui.painter();
                let fill = if sel { ACCENT_SOFT } else if resp.hovered() { HOVER } else { SURFACE };
                p.rect_filled(rect, CornerRadius::same(12), fill);
                p.rect_stroke(rect, CornerRadius::same(12), if sel { Stroke::new(1.5_f32, ACCENT) } else { Stroke::new(1.0_f32, BORDER) }, StrokeKind::Inside);
                let mon = Rect::from_center_size(pos2(rect.center().x, rect.top() + 34.0), vec2(62.0, 38.0));
                p.rect_filled(mon, CornerRadius::same(4), NIGHT);
                p.rect_stroke(mon, CornerRadius::same(4), Stroke::new(1.5_f32, Color32::from_rgb(70, 74, 80)), StrokeKind::Outside);
                p.rect_filled(Rect::from_center_size(pos2(mon.center().x, mon.bottom() + 5.0), vec2(14.0, 3.0)), CornerRadius::same(1), Color32::from_rgb(150, 150, 146));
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
                p.text(pos2(rect.center().x, rect.bottom() - 15.0), Align2::CENTER_CENTER, label, FontId::proportional(13.0), if sel { ACCENT } else { TEXT });
                if resp.clicked() {
                    self.s.placement = pl;
                }
            }
        });
    }

    fn snow_page(&mut self, ui: &mut Ui) {
        let preset = SNOW_PRESETS.iter().find(|p| p.matches(&self.s.snow));
        let sub = match preset {
            Some(p) => format!("Snowfall across your whole screen  ·  {}", p.name),
            None => "Snowfall across your whole screen  ·  your own mix".to_string(),
        };
        if let Some(on) = self.page_header(ui, "Snow", &sub, Some(self.s.snow.enabled)) {
            self.s.snow.enabled = on;
        }
        self.preview(ui, true);
        if !self.s.snow.enabled {
            ui.add_space(8.0);
            note(ui, "Snow is off. Turn it on above. It works with or without the lights.");
        }

        section(ui, "Snowfall", "Ready-made weather; everything stays adjustable below");
        self.snow_presets(ui);

        let sn = &mut self.s.snow;
        section(ui, "Flakes", "");
        card(ui, |ui| {
            slider(ui, "Amount", &mut sn.amount, 2.0..=600.0, true, |v| format!("{:.0}", v));
            hint(ui, "Flakes on screen at once, per million pixels");
            slider(ui, "Size", &mut sn.size, 0.3..=3.0, false, |v| format!("{:.0}%", v * 100.0));
            slider(ui, "Fall speed", &mut sn.speed, 0.1..=4.0, false, |v| format!("{:.1}x", v));
            divider(ui);
            slider(ui, "Crystals", &mut sn.crystals, 0.0..=1.0, false, |v| format!("{:.0}%", v * 100.0));
            hint(ui, "Share of flakes drawn as six-sided snowflakes instead of soft particles");
            slider(ui, "Crystal size", &mut sn.crystal_size, 0.5..=3.0, false, |v| format!("{:.0}%", v * 100.0));
            divider(ui);
            field_label(ui, "Color");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for tnt in SnowTint::ALL {
                    let c = tnt.rgb8(sn.custom_tint);
                    if palette_pill(ui, tnt.label(), &[c], sn.tint == tnt) {
                        sn.tint = tnt;
                    }
                }
                if sn.tint == SnowTint::Custom {
                    ui.color_edit_button_srgb(&mut sn.custom_tint);
                }
            });
            ui.add_space(2.0);
            setting_row(ui, "Show on light backgrounds", "A soft shadow around each flake so snow stays visible over white pages", &mut sn.edge);
            if sn.edge {
                slider(ui, "Shadow strength", &mut sn.edge_strength, 0.1..=1.0, false, |v| format!("{:.0}%", v * 100.0));
            }
        });

        section(ui, "Wind", "");
        card(ui, |ui| {
            slider_wide(ui, "Direction", &mut sn.wind, -1.0..=1.0, |v| {
                if v.abs() < 0.03 {
                    "Calm".to_string()
                } else if v < 0.0 {
                    format!("← {:.0}%", -v * 100.0)
                } else {
                    format!("{:.0}% →", v * 100.0)
                }
            });
            slider(ui, "Gusts", &mut sn.gusts, 0.0..=1.0, false, |v| format!("{:.0}%", v * 100.0));
            hint(ui, "How much the wind swirls and changes over time");
            slider(ui, "Flutter", &mut sn.sway, 0.0..=1.0, false, |v| format!("{:.0}%", v * 100.0));
            hint(ui, "Each flake's own side-to-side drift as it falls");
        });

        section(ui, "Build-up", "");
        card(ui, |ui| {
            setting_row(ui, "Snow piles up", "Flakes collect into drifts along the bottom of the screen", &mut sn.pile);
            if sn.pile {
                sub_panel(ui, |ui| {
                    slider(ui, "Max depth", &mut sn.pile_depth, 4.0..=160.0, true, |v| format!("{:.0} px", v));
                    slider(ui, "Build-up speed", &mut sn.pile_rate, 0.1..=10.0, true, |v| format!("{:.1}x", v));
                    slider(ui, "Melting", &mut sn.melt, 0.0..=4.0, false, |v| if v < 0.01 { "Never".to_string() } else { format!("{:.1}x", v) });
                    ui.add_space(4.0);
                    setting_row(
                        ui,
                        "Keep taskbar icons clear",
                        "Snow stays off your app buttons, search, tray icons and clock (their exact positions come from Windows accessibility, so it follows your real taskbar)",
                        &mut sn.cutouts,
                    );
                });
            }
            divider(ui);
            setting_row(ui, "Settle on windows", "Flakes land on the top edges of open windows and melt after a while", &mut sn.settle_on_windows);
            if sn.settle_on_windows {
                sub_panel(ui, |ui| {
                    slider(ui, "Melts after", &mut sn.settle_time, 1.0..=60.0, true, |v| format!("{:.0} s", v));
                });
            }
        });

        section(ui, "Mouse", "");
        card(ui, |ui| {
            setting_row(ui, "Blow flakes away", "Flakes swirl out of your cursor's way", &mut sn.cursor_push);
            setting_row(ui, "Sweep the snow", "Drag through the pile to plough it aside", &mut sn.cursor_sweep);
        });

        section(ui, "Advanced", "");
        card(ui, |ui| {
            if advanced_toggle(ui, "Fine-tune the look", &mut self.snow_advanced) {
                ui.add_space(2.0);
                let mut variety = sn.variety as f32;
                slider(ui, "Crystal designs", &mut variety, 1.0..=24.0, false, |v| format!("{:.0}", v));
                sn.variety = variety.round() as u32;
                hint(ui, "How many different snowflake patterns fall (each one is generated, no two alike)");
                slider(ui, "Depth", &mut sn.depth, 0.0..=1.0, false, |v| format!("{:.0}%", v * 100.0));
                hint(ui, "Far flakes smaller, slower and fainter for a sense of distance");
                slider(ui, "Opacity", &mut sn.opacity, 0.1..=1.0, false, |v| format!("{:.0}%", v * 100.0));
                setting_row(ui, "Tumbling crystals", "Snowflakes slowly spin as they fall", &mut sn.spin);
                setting_row(ui, "Glints", "Crystals catch the light now and then", &mut sn.glint);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if small_button(ui, "Restore snow defaults") {
                        let on = sn.enabled;
                        *sn = Snow { enabled: on, ..Snow::default() };
                    }
                });
            }
        });
    }

    fn snow_presets(&mut self, ui: &mut Ui) {
        let t = self.t();
        let gap = 10.0;
        let avail = ui.available_width();
        let cols = (((avail + gap) / (170.0 + gap)).floor() as usize).clamp(2, 3);
        let w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let mut clicked = None;
        for row in SNOW_PRESETS.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for p in row {
                    let selected = p.matches(&self.s.snow);
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, 112.0), Sense::click());
                    let hovered = resp.hovered();
                    if hovered {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let painter = ui.painter();
                    let fill = if selected { ACCENT_SOFT } else if hovered { HOVER } else { SURFACE };
                    painter.rect_filled(rect, CornerRadius::same(12), fill);
                    painter.rect_stroke(rect, CornerRadius::same(12), if selected { Stroke::new(1.5_f32, ACCENT) } else { Stroke::new(1.0_f32, BORDER) }, StrokeKind::Inside);
                    let thumb = Rect::from_min_size(rect.min + vec2(7.0, 7.0), vec2(rect.width() - 14.0, 58.0));
                    let tp = ui.painter_at(thumb);
                    tp.rect_filled(thumb, CornerRadius::same(8), NIGHT);
                    let mut ps = self.s.snow.clone();
                    p.apply(&mut ps);
                    ps.pile = false;
                    let live = selected || hovered;
                    draw_snow(&tp, thumb, &ps, if live { t } else { 4.0 }, &self.designs, &None);
                    painter.text(pos2(rect.left() + 12.0, rect.top() + 80.0), Align2::LEFT_CENTER, p.name, semibold(13.5), if selected { ACCENT } else { TEXT });
                    painter.text(pos2(rect.left() + 12.0, rect.top() + 97.0), Align2::LEFT_CENTER, p.blurb, FontId::proportional(11.5), MUTED);
                    if resp.clicked() {
                        clicked = Some(p);
                    }
                }
            });
            ui.add_space(gap - 6.0);
        }
        if let Some(p) = clicked {
            p.apply(&mut self.s.snow);
        }
    }

    fn yard_page(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        // the page's width, before anything on it can stretch it
        let page_w = ui.available_width();
        if let Some(on) = self.page_header(ui, "Yard", "Collect presents and decorate your desktop", Some(self.s.yard.enabled)) {
            self.s.yard.enabled = on;
        }
        if !self.s.yard.enabled {
            note(ui, "The yard is off. Everything in it is kept for when you turn it back on.");
        }
        if self.controller.is_some_and(platform::save_trouble) {
            note(ui, "Your yard isn't being saved. Holiday Lights can't write its save file, so recent changes, including what you put in the box, will be lost when it closes. Restarting your computer often clears this up.");
        }

        // what's been found, re-read whenever the yard writes it down
        let view = self.yard.get_or_insert_with(|| YardView::new(
            crate::yard::inventory().unwrap_or_default(), self.start.elapsed().as_micros() as u32,
        ));
        if view.read_at.elapsed() > Duration::from_millis(120) {
            view.read_at = Instant::now();
            // the Christmas clock ticked over: its saved pictures are out of date
            let clock = crate::advent::countdown();
            if clock != view.clock {
                view.clock = clock;
                view.pics.clear();
            }
            let st = yard_stamp();
            if st != view.stamp {
                if let Some(inventory) = crate::yard::inventory() {
                    view.stamp = st;
                    // Tickets keep their appearance across moves. Retain their textures
                    // so a save during a drag does not rerender the entire box.
                    view.pics.retain(|key, _| !key.starts_with("box-") || key.rsplit('-').next()
                        .and_then(|id| id.parse::<u32>().ok())
                        .is_some_and(|id| inventory.packed.iter().any(|tile| tile.id == id)));
                    view.inventory = inventory;
                }
            }
        }
        if view.painter.is_none() {
            view.painter = crate::album::Painter::new(&self.s.palette.colors(&self.s.custom_colors));
        }
        let ppp = ctx.pixels_per_point();
        let minimized = ctx.input(|input| input.viewport().minimized == Some(true));

        // Keep the play instructions and the box together, above the calendar.
        card(ui, |ui| {
            ui.label(RichText::new("How it works").font(semibold(14.0)).color(TEXT));
            ui.add_space(3.0);
            para(ui, "Every few hours the sleigh drops presents. Click one to unwrap it. Your first gift holds a tree. More finds join the mix each day through December 25.");
            para(ui, "Click a decoration to see what it does. Drag it into the box to store it, move it within the box to reorder, or drag it out to play.");
        });

        let total = view.inventory.total;
        let limit = &mut self.s.yard.limit;
        if self.scroll_to_room {
            self.scroll_to_room = false;
            ui.scroll_to_rect(Rect::from_min_size(ui.cursor().min, Vec2::splat(1.0)), Some(egui::Align::TOP));
        }
        let count = if *limit { format!("{total} of {} in yard", config::YARD_LIMIT) } else { format!("{total} in yard") };
        section(ui, "Decoration box", &count);
        let active = self.running && self.s.yard.enabled && self.settings_hwnd.is_some() && !self.limit_help && !self.tree_help && view.zoom.is_none();
        self.yard_trash_rect = decoration_box(ui, view, active, self.trash_feedback, self.trash_poof, |action| {
            match action {
                BoxAction::Pick(id) => { platform::send_copydata(platform::COPY_BOX_DRAG, &id.to_le_bytes()); }
                BoxAction::Move(id, target) => {
                    platform::send_copydata(platform::COPY_BOX_MOVE, &serde_json::to_vec(&(id, target)).unwrap());
                }
            }
        });
        if *limit && total >= config::YARD_LIMIT {
            note(ui, "Your yard is full. Drag something into the box to make room.");
        }

        // ---- the gym, once there's somebody to work it off
        if view.inventory.gym_open {
            section(ui, "Gym", "Drop someone on a machine to work off a snack");
            let held = self.controller.map_or(0, platform::gym_feedback);
            self.gym_rect = gym_floor(ui, view, active, held, minimized);
        }

        // ---- the calendar, a card for each day: found ones in full, the rest as
        // shadows, days still to come locked
        let days = crate::advent::days(crate::advent::season_year());
        let tree = [&crate::advent::TREE];
        let mut cal = days.concat();
        cal.push(tree[0]);
        let open = crate::advent::open_days().clamp(1, days.len());
        let have = |key: &str| view.inventory.found.iter().any(|f| f == key);
        let n_found = cal.iter().filter(|it| have(it.key)).count();
        let today = &days[open - 1];
        let today_found = today.iter().filter(|it| have(it.key)).count();
        let in_season = crate::advent::today().1 == 12 && crate::advent::today().2 <= 25;
        let sub = if in_season {
            format!("{} of {} found · today {} of {}", n_found, cal.len(), today_found, today.len())
        } else {
            format!("{} of {} found", n_found, cal.len())
        };
        section(ui, "Gifts", &sub);
        let gap = 10.0;
        let (pad, head, tgap) = (8.0, 24.0, 4.0);
        let min_card = pad * 2.0 + 58.0 * 3.0 + tgap * 2.0;
        let cols = (((page_w + gap) / (min_card + gap)).floor() as usize).clamp(1, 5);
        let card_w = ((page_w - gap * (cols - 1) as f32) / cols as f32).floor();
        let tile = ((card_w - pad * 2.0 - tgap * 2.0) / crate::advent::PER_DAY as f32).floor().min(84.0);
        let card_h = head + tile + pad;
        // A separate row for the first gift, then the regular December grid.
        let mut days_iter = std::iter::once((0, tree.as_slice()))
            .chain(days.iter().enumerate().map(|(i, items)| (i + 1, items.as_slice())))
            .peekable();
        while let Some(&(first, _)) = days_iter.peek() {
          ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for (day, items) in days_iter.by_ref().take(if first == 0 { 1 } else { cols }) {
                let first_gift = day == 0;
                let grey = first_gift && !have(tree[0].key);
                let locked = day > open;
                let is_today = in_season && day == open;
                let card_w = if first_gift { tile + 2.0 * pad } else { card_w };
                let (card, card_resp) = ui.allocate_exact_size(vec2(card_w, card_h), Sense::hover());
                let pt = ui.painter().clone();
                pt.rect_filled(card, CornerRadius::same(12), if locked || grey { SURFACE2 } else { SURFACE });
                pt.rect_stroke(card, CornerRadius::same(12), if is_today { Stroke::new(1.5_f32, ACCENT) } else { Stroke::new(1.0_f32, BORDER) }, StrokeKind::Inside);
                // the header: the date, and how many of the day's finds you have
                let got = items.iter().filter(|it| have(it.key)).count();
                let title = card.left_top() + vec2(pad + 2.0, 6.0);
                let right = card.right_top() + vec2(-pad - 2.0, 7.0);
                let (title, align, label) = if first_gift {
                    (card.center_top() + vec2(0.0, 6.0), egui::Align2::CENTER_TOP, tree[0].name.to_string())
                } else {
                    (title, egui::Align2::LEFT_TOP, format!("Dec {day}"))
                };
                pt.text(title, align, label, semibold(12.5), if locked || grey { FAINT } else { TEXT });
                if locked {
                    pt.text(right, egui::Align2::RIGHT_TOP, "Locked", egui::FontId::proportional(11.0), FAINT);
                } else if is_today {
                    let g = pt.layout_no_wrap(format!("Today · {got}/{}", items.len()), egui::FontId::proportional(11.0), ACCENT_INK);
                    let chip = Rect::from_min_size(right - vec2(g.size().x + 12.0, 2.0), g.size() + vec2(12.0, 4.0));
                    pt.rect_filled(chip, CornerRadius::same(8), ACCENT);
                    pt.galley(chip.min + vec2(6.0, 2.0), g, ACCENT_INK);
                } else if !first_gift {
                    let done = got == items.len();
                    pt.text(right, egui::Align2::RIGHT_TOP, format!("{got}/{}", items.len()), egui::FontId::proportional(11.0), if done { ACCENT } else { MUTED });
                }
                let offset = (card_w - items.len() as f32 * (tile + tgap) + tgap) * 0.5;
                for (k, &item) in items.iter().enumerate() {
                    let r = Rect::from_min_size(card.left_top() + vec2(offset + k as f32 * (tile + tgap), head), vec2(tile, tile));
                    if locked {
                        pt.rect_stroke(r, CornerRadius::same(10), Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
                        continue;
                    }
                    let state = if have(item.key) { 0 } else { 1 };
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let key = format!("find-{}-{}", item.key, state);
                    let px = ((tile - 8.0) * ppp).round() as u32;
                    let mut color = None;
                    let tex = if state == 0 && (view.zoom.is_some() || minimized) {
                        view.gift_previews.get(item.key).and_then(|preview| preview.tex.clone())
                    } else if state == 0 {
                        view.painter.as_mut().and_then(|painter| {
                            let colors = view.inventory.colors.get(item.key).map_or(&[][..], Vec::as_slice);
                            let preview = view.gift_previews.entry(item.key).or_insert_with(|| GiftPreview {
                                start: Some(view.gift_start),
                                delay_ms: gift_delay(view.gift_seed, item.key),
                                ..Default::default()
                            });
                            let (tex, shown_color) = preview.frame(ctx, painter, item, px, colors, 83);
                            color = shown_color;
                            tex.cloned()
                        })
                    } else { match view.pics.get(&key) {
                        Some(t) => Some(t.clone()),
                        None => (|| {
                            let _t = crate::timing::span("settings.yard_tile");
                            let painter = view.painter.as_mut()?;
                            let p = crate::album::hidden(painter, px, item.find, crate::album::UNFOUND)?;
                            let t = ctx.load_texture(key.clone(), picture_image(p, false), egui::TextureOptions::LINEAR);
                            view.pics.insert(key, t.clone());
                            Some(t)
                        })(),
                    }};
                    let resp = ui.interact(r, ui.id().with(("gift", item.key)), if state == 0 { Sense::click() } else { Sense::hover() });
                    let lit = state == 0 && resp.hovered();
                    pt.rect_filled(r, CornerRadius::same(10), if state == 0 { if lit { ACCENT_SOFT } else { HOVER } } else { SURFACE2 });
                    if let Some(t) = &tex {
                        pt.image(t.id(), r.shrink(4.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    if state == 0 {
                        if resp.clicked() {
                            let preview = GiftPreview { first_color: color, ..Default::default() };
                            view.zoom = Some(Zoom { item, day, preview });
                        }
                        if lit {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                    }
                    resp.on_hover_text(if state == 0 { format!("{} (click to see it bigger)", item.name) } else if first_gift { "Open your first present to unlock the tree".to_string() } else { "Not found yet".to_string() });
                }
                if locked {
                    padlock(&pt, card.left_top() + vec2(card_w * 0.5, head + tile * 0.5 - 4.0));
                    card_resp.on_hover_text(format!("Opens December {day}"));
                }
            }
          });
          ui.add_space(gap - ui.spacing().item_spacing.y);
        }

        section(ui, "Yard options", "");
        card(ui, |ui| {
            para(ui, "Food can be pulled off bigger things: drag just the pear, cookie or candy. Hold Alt and drop food on an animal or a friend to feed them (or feed them another animal, if you must: they grow by how big it was, and it's gone for good). Hold Ctrl to stack things, or to put food back.");
            divider(ui);
            setting_row(ui, "Big tree", "Click to shrink or grow the tree. Ctrl-hover opens it until 3 seconds after you move away.", &mut self.s.yard.big_tree);
            if self.s.yard.big_tree {
                slider(ui, "Screen height", &mut self.s.yard.tree_height, 0.25..=0.90, false, |v| format!("{:.0}%", v * 100.0));
            }
            divider(ui);
            setting_row(ui, "Present sounds", "Play ticks and chimes when you unwrap a present", &mut self.s.yard.sounds);
            divider(ui);
            setting_row(ui, &format!("Limit the yard to {} items", config::YARD_LIMIT),
                "Keep things running smoothly. Stored items don't count toward the limit.", limit);
        });

        // ---- admin, for trying things out (only in builds run from cargo's target folder)
        if crate::updater::dev_build() {
            section(ui, "Admin", "Dev build only");
            let send = |cmd: String| {
                platform::send_copydata(platform::COPY_ADMIN, cmd.as_bytes());
            };
            card(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                // the date
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Pretend it's December").size(13.0));
                    // starts from today when it's December, so the first drag is gentle
                    let real = view.admin_day == 0;
                    let shown = if real { crate::advent::today().2.clamp(1, 25) as i32 } else { view.admin_day as i32 };
                    let mut d = shown;
                    let dragged = ui.add(egui::Slider::new(&mut d, 1..=25)).changed();
                    let mut use_real = real;
                    let toggled = ui.checkbox(&mut use_real, "Real date").changed();
                    if dragged {
                        use_real = false;
                    }
                    if dragged || toggled {
                        let nd = if use_real { 0 } else { d as u8 };
                        view.admin_day = nd;
                        crate::advent::pretend(nd);
                        send(format!("day {nd}"));
                    }
                });
                let (_, m, day) = crate::advent::today();
                para(ui, &format!("{} of 25 days open, {} candles tonight ({}/{})", crate::advent::open_days(), crate::advent::candles(), m, day));

                // one find
                let items: Vec<(String, &'static str)> = days
                    .iter()
                    .enumerate()
                    .flat_map(|(i, d)| d.iter().map(move |it| (format!("{:>2}  {}", i + 1, it.name), it.key)))
                    .chain(std::iter::once((crate::advent::TREE.name.to_string(), crate::advent::TREE.key)))
                    .chain(std::iter::once(("Snowman".to_string(), crate::advent::SNOWMAN.key)))
                    .collect();
                view.admin_pick = view.admin_pick.min(items.len() - 1);
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("admin-find").width(190.0).selected_text(items[view.admin_pick].0.clone()).show_ui(ui, |ui| {
                        for (i, (name, _)) in items.iter().enumerate() {
                            ui.selectable_value(&mut view.admin_pick, i, name.as_str());
                        }
                    });
                    let key = items[view.admin_pick].1;
                    if ui.button("Drop in a present").on_hover_text("A present holding it falls from the sky; click it to open").clicked() {
                        send(format!("gift {key}"));
                    }
                    if ui.button("Unwrap it").on_hover_text("Shown off big, then put down").clicked() {
                        send(format!("show {key}"));
                    }
                    if ui.button("Put it down").clicked() {
                        send(format!("place {key}"));
                    }
                });

                // the scene stage: every interaction, one after another, with captions
                let scenes = crate::yard::stage_scenes();
                view.stage_pick = view.stage_pick.min(scenes.len() - 1);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Combos").size(13.0));
                    egui::ComboBox::from_id_salt("admin-stage").width(260.0).selected_text(scenes[view.stage_pick].1).show_ui(ui, |ui| {
                        for (i, (_, cap)) in scenes.iter().enumerate() {
                            ui.selectable_value(&mut view.stage_pick, i, *cap);
                        }
                    });
                    if ui.button("Stage it").on_hover_text("Hides the yard and shows this one with its own little cast, over and over").clicked() {
                        send(format!("stage {}", scenes[view.stage_pick].0));
                    }
                    if ui.button("Play all").on_hover_text("Every way of putting things together, in turn, with captions").clicked() {
                        send("stage all".into());
                    }
                    if ui.button("Skip").clicked() {
                        send("stage next".into());
                    }
                    if ui.button("Stop").clicked() {
                        send("stage stop".into());
                    }
                });

                // everything else
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Send the sleigh").clicked() {
                        send("sleigh".into());
                    }
                    if ui.button("Put every find down").clicked() {
                        send("placeall".into());
                    }
                    if ui.button("Find everything").clicked() {
                        send("findall".into());
                    }
                    if ui.button("Forget everything found").clicked() {
                        send("forget".into());
                    }
                    if ui.button("Clear the yard now").clicked() {
                        platform::send_copydata(platform::COPY_CLEAR_YARD, &[]);
                    }
                });
            });
        }

        // ---- a found one, up close
        let mut close = false;
        if let (Some(z), Some(painter)) = (view.zoom.as_mut(), view.painter.as_mut()) {
            let screen = ctx.screen_rect();
            let side = (screen.width().min(screen.height() - 90.0) * 0.7).clamp(120.0, 520.0);
            let px = (side * ppp).round() as u32;
            let colors = view.inventory.colors.get(z.item.key).map_or(&[][..], Vec::as_slice);
            let tex = if minimized {
                z.preview.tex.as_ref()
            } else {
                let _t = crate::timing::span("settings.zoom_frame");
                z.preview.frame(ctx, painter, z.item, px, colors, 33).0
            };
            egui::Area::new(egui::Id::new("yard-zoom")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                let pt = ui.painter();
                pt.rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(140));
                let card = Rect::from_center_size(rect.center(), vec2(side + 48.0, side + 92.0));
                pt.rect_filled(card, CornerRadius::same(18), SURFACE);
                let pic = Rect::from_min_size(card.min + vec2(24.0, 24.0), vec2(side, side));
                if let Some(tex) = tex {
                    pt.image(tex.id(), pic, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                pt.text(pos2(card.center().x, pic.bottom() + 14.0), Align2::CENTER_TOP, z.item.name, FontId::proportional(20.0), TEXT);
                pt.text(pos2(card.center().x, pic.bottom() + 42.0), Align2::CENTER_TOP, if z.day == 0 { "First gift".to_string() } else { format!("December {}", z.day) }, FontId::proportional(13.0), MUTED);
                if resp.clicked() {
                    close = true;
                }
            });
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
        }
        if close {
            view.zoom = None;
        }

        // ---- start over
        section(ui, "Start over", "");
        card(ui, |ui| {
            if !view.confirm_clear {
                para(ui, "Clear away every snowman, present and find in the yard. Packed items and your collection stay safe.");
                if ui.button("Clear the yard").clicked() {
                    view.confirm_clear = true;
                }
            } else {
                ui.label(RichText::new("Clear the whole yard? This can't be undone.").size(13.0));
                ui.horizontal(|ui| {
                    if ui.button("Clear it").clicked() {
                        platform::send_copydata(platform::COPY_CLEAR_YARD, &[]);
                        view.confirm_clear = false;
                    }
                    if ui.button("Keep it").clicked() {
                        view.confirm_clear = false;
                    }
                });
            }
        });
    }

    fn tree_popup(&mut self, ctx: &egui::Context) {
        let modal = egui::Modal::new(egui::Id::new("first-tree"))
            .frame(Frame::new().fill(SURFACE).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(24)))
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.spacing_mut().item_spacing.y = 12.0;
                ui.label(RichText::new("Your tree is ready to decorate").font(semibold(19.0)).color(TEXT));
                para(ui, "Hold Ctrl and drag a decoration onto a branch. When the tree lights up, let go to hang it there.");
                divider(ui);
                setting_row(ui, "Big tree", "Grow your tree to make room for more decorations.", &mut self.s.yard.big_tree);
                if self.s.yard.big_tree {
                    slider(ui, "Screen height", &mut self.s.yard.tree_height, 0.25..=0.90, false, |v| format!("{:.0}%", v * 100.0));
                }
                para(ui, "Click the big tree to shrink it or grow it back. You can change its size anytime in Yard options.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    pill_button(ui, "Done", ACCENT, true)
                }).inner
            });
        if modal.inner || modal.should_close() {
            self.tree_help = false;
        }
    }

    /// Why a present wouldn't open: the yard is full. Make room, or lift the limit.
    fn yard_full_popup(&mut self, ctx: &egui::Context) {
        let modal = egui::Modal::new(egui::Id::new("yard-full"))
            .frame(Frame::new().fill(SURFACE).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(24)))
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.label(RichText::new("Your yard is full").font(semibold(19.0)));
                para(ui, "Too much in the yard can slow your computer down. Pack something away or turn off the limit.");
                ui.add_space(6.0);
                let mut out = None;
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pill_button(ui, "Make some room", ACCENT, true) {
                            out = Some(true);
                        }
                        if pill_button(ui, "Turn off the limit", TEXT, false) {
                            out = Some(false);
                        }
                    });
                });
                out
            });
        match modal.inner {
            Some(keep) => {
                if !keep {
                    self.s.yard.limit = false;
                }
                self.limit_help = false;
                self.scroll_to_room = true;
            }
            None if modal.should_close() => self.limit_help = false,
            None => {}
        }
    }

    /// "Check for updates": looks now, and if there's a newer version swaps it
    /// in, hands the app over to restart into it, and closes this (old) window.
    fn update_row(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        use crate::updater::Manual;
        let state = self.update.lock().unwrap().clone();
        let ver = env!("CARGO_PKG_VERSION");
        let (hint, button) = match &state {
            _ if crate::updater::dev_build() => ("Dev build: it never updates itself".to_string(), "Check now"),
            Manual::Idle => (format!("You're on version {ver}"), "Check now"),
            Manual::Checking => ("Looking for a newer version…".to_string(), "Checking…"),
            Manual::UpToDate => (format!("You're on the newest version ({ver})"), "Check again"),
            Manual::Failed => ("Couldn't reach the internet. Try again in a bit".to_string(), "Try again"),
            Manual::Updating(v) => (format!("Updating to {v}. Holiday Lights will restart in a moment"), "Updating…"),
        };
        let busy = matches!(state, Manual::Checking | Manual::Updating(_));
        section(ui, "", "");
        card(ui, |ui| {
            if action_row(ui, "Check for updates", &hint, button) && !busy {
                let c = ctx.clone();
                crate::updater::check_now(self.update.clone(), move || c.request_repaint());
            }
        });
    }

    /// Once "Check for updates" has swapped in a newer exe: save, have the app
    /// restart into it, and close this window (it's the old version). Runs every
    /// frame so leaving the General page doesn't stall it.
    fn finish_update(&mut self, ctx: &egui::Context) {
        if !matches!(*self.update.lock().unwrap(), crate::updater::Manual::Updating(_)) {
            return;
        }
        match self.update_sent {
            None => {
                self.push_changes(false);
                if !platform::send_copydata(platform::COPY_UPDATED, &[]) {
                    platform::spawn_self(&["--updated", "--open-settings"]);
                }
                self.update_sent = Some(Instant::now());
                ctx.request_repaint_after(Duration::from_millis(1200));
            }
            Some(t) if t.elapsed() >= Duration::from_millis(1200) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Some(_) => ctx.request_repaint_after(Duration::from_millis(100)),
        }
    }

    fn general_page(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        self.page_header(ui, "General", "How Holiday Lights behaves on your PC", None);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(RichText::new("Quit Holiday Lights").size(13.5));
                    ui.label(RichText::new("Closes Holiday Lights and removes its tray icon").size(11.5).color(MUTED));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill_button(ui, "Quit", BERRY, true) {
                        self.push_changes(false);
                        platform::send_copydata(platform::COPY_QUIT, &[]);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        });

        section(ui, "Display", "Applies to both lights and snow");
        card(ui, |ui| {
            setting_row(ui, "Every monitor", "Lights and snow on each display, not just the main one", &mut self.s.all_monitors);
            setting_row(ui, "Hide for fullscreen", "Step aside for games, movies and slideshows", &mut self.s.hide_fullscreen);
            setting_row(ui, "Extra smooth", "60 fps instead of 30; uses a little more power", &mut self.s.smooth);
        });

        section(ui, "Idle backdrop", "Always off in fullscreen");
        card(ui, |ui| {
            let bg = &mut self.s.backdrop;
            setting_row(ui, "Dim the desktop", "Fade to black behind the decorations until you move the mouse or type", &mut bg.enabled);
            if bg.enabled {
                let mut minutes = bg.minutes as f32;
                slider(ui, "Idle for", &mut minutes, 1.0..=120.0, true, |v| format!("{v:.0} min"));
                bg.minutes = minutes.round() as u32;
                slider(ui, "Opacity", &mut bg.opacity, 0.0..=1.0, false, |v| format!("{:.0}%", v * 100.0));
                slider(ui, "Fade in", &mut bg.fade_seconds, 0.5..=15.0, false, |v| format!("{v:.1} s"));
            }
        });

        section(ui, "System", "");
        card(ui, |ui| {
            setting_row(ui, "Start with Windows", "Come on automatically when you sign in", &mut self.s.start_with_windows);
            setting_row(ui, "Update automatically", "Quietly install new versions when they're released", &mut self.s.auto_update);
        });

        section(ui, "Reset", "");
        card(ui, |ui| {
            if action_row(ui, "Reset lights", "Back to Cozy Classic with the default twinkle", "Reset") {
                self.s.reset_lights();
            }
            if action_row(ui, "Reset snow", "Gentle snowfall with build-up and taskbar cut-outs", "Reset") {
                let on = self.s.snow.enabled;
                self.s.snow = Snow { enabled: on, ..Snow::default() };
            }
            if action_row(ui, "Reset yard", "Restore the default yard limit and sounds", "Reset") {
                self.s.reset_yard();
            }
            if action_row(ui, "Reset everything", "Every setting back to how it started", "Reset all") {
                let keep = self.s.start_with_windows;
                self.s = Settings { start_with_windows: keep, ..Settings::default() };
            }
        });

        self.update_row(ui, ctx);
        ui.add_space(10.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(format!("Holiday Lights {}  ·  closing this window keeps everything running", env!("CARGO_PKG_VERSION"))).size(11.0).color(FAINT));
        });
    }
}

// ---- preview drawing ---------------------------------------------------------------------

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
    let v = v.min(1.2);
    let lit = |x: f32| x * 0.26 + 0.035 + (x * 1.02 - (x * 0.26 + 0.035)) * v;
    p.add(Shape::convex_polygon(poly, rgb([lit(c[0]), lit(c[1]), lit(c[2])]), Stroke::NONE));
    if v > 0.05 {
        radial(p, center + dir * (r * 0.25), r * 1.0, Color32::from_rgb(255, 248, 230), (0.5 * v).min(0.7));
    }
    p.circle_filled(center - perp * (r * 0.42) - dir * (r * 0.30), r * 0.20, Color32::from_white_alpha(140));
    let wc = wire.rgb();
    let a = at - perp * (sock_w * 0.42);
    let b = at + perp * (sock_w * 0.42);
    let c2 = at + dir * sock_len + perp * (sock_w * 0.5);
    let d = at + dir * sock_len - perp * (sock_w * 0.5);
    let sc = |m: f32| rgb([wc[0] * m + 0.04, wc[1] * m + 0.04, wc[2] * m + 0.04]);
    p.add(Shape::convex_polygon(vec![a, b, c2, d], sc(1.1), Stroke::NONE));
    p.line_segment([a + dir * 1.0 + perp * (sock_w * 0.12), d + perp * (sock_w * 0.14)], Stroke::new(1.0_f32, sc(1.9)));
}

/// Night-time backdrop for the big previews.
fn draw_backdrop(p: &egui::Painter, rect: Rect) {
    p.rect_filled(rect, CornerRadius::same(12), NIGHT);
    radial(p, pos2(rect.center().x, rect.top()), rect.width() * 0.6, Color32::from_rgb(70, 80, 110), 0.25);
    // a soft "window" on the desktop so settling snow has something to land on
    let wr = Rect::from_min_size(pos2(rect.left() + rect.width() * 0.56, rect.top() + 70.0), vec2(rect.width() * 0.3, 72.0));
    p.rect_filled(wr, CornerRadius::same(6), Color32::from_rgb(44, 50, 64));
    p.rect_filled(Rect::from_min_size(wr.min, vec2(wr.width(), 12.0)), CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, Color32::from_rgb(58, 64, 80));
}

/// A miniature taskbar along the bottom; returns its rect and item rects for the snow preview.
fn draw_taskbar(p: &egui::Painter, rect: Rect) -> Option<(Rect, Vec<Rect>)> {
    let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 26.0), rect.max);
    p.rect_filled(bar, CornerRadius { nw: 0, ne: 0, sw: 12, se: 12 }, Color32::from_rgb(34, 38, 50));
    let mut items = Vec::new();
    let n = 6;
    let iw = 18.0;
    let gap = 6.0;
    let total = n as f32 * iw + (n - 1) as f32 * gap;
    let x0 = bar.center().x - total * 0.5;
    let cols = [
        Color32::from_rgb(90, 150, 255),
        Color32::from_rgb(220, 220, 225),
        Color32::from_rgb(255, 190, 70),
        Color32::from_rgb(90, 200, 120),
        Color32::from_rgb(230, 90, 90),
        Color32::from_rgb(170, 130, 255),
    ];
    for i in 0..n {
        let r = Rect::from_min_size(pos2(x0 + i as f32 * (iw + gap), bar.top() + 4.0), vec2(iw, iw));
        p.rect_filled(r.shrink(2.0), CornerRadius::same(4), cols[i]);
        items.push(r);
    }
    // clock
    let clock = Rect::from_min_size(pos2(bar.right() - 52.0, bar.top() + 4.0), vec2(40.0, 18.0));
    p.text(clock.center(), Align2::CENTER_CENTER, "12:24", FontId::proportional(10.5), Color32::from_white_alpha(200));
    items.push(clock);
    Some((bar, items))
}

/// String of lights across the top of `rect`.
fn draw_lights(p: &egui::Painter, rect: Rect, s: &Settings, t: f32, quirks: &[Quirks], k: f32) {
    radial(p, pos2(rect.center().x, rect.top()), rect.width() * 0.5, Color32::from_rgb(70, 76, 96), 0.12);
    let palette = s.palette.colors(&s.custom_colors);
    let wire = rgb(s.wire_color.rgb());
    let wire = if s.wire_color == WireColor::Black { Color32::from_rgb(40, 40, 42) } else { wire };
    let left = rect.left() - 4.0;
    let right = rect.right() + 4.0;
    let y0 = rect.top() + 4.0;
    let sag = (4.0 + s.sag * 0.16) * (k / 0.62).min(1.4);
    let swags = ((right - left) / (s.swag_width * 0.35 * k / 0.62).max(40.0)).round().max(1.0);
    let wy = |x: f32| {
        let t = ((x - left) / (right - left) * swags).fract();
        y0 + sag * 4.0 * t * (1.0 - t)
    };
    let pts: Vec<Pos2> = (0..=120).map(|i| {
        let x = left + (right - left) * i as f32 / 120.0;
        pos2(x, wy(x))
    }).collect();
    p.add(Shape::line(pts, Stroke::new(1.2_f32 * (k / 0.62).min(1.3), wire)));
    let spacing = (s.spacing * 0.42 * k / 0.62).max(10.0);
    let n = ((rect.width() / spacing) as usize).clamp(3, quirks.len());
    let size = k * s.bulb_size.clamp(0.6, 1.5) * 1.15;
    let mut bulbs = Vec::new();
    for i in 0..n {
        let x = rect.left() + (i as f32 + 0.5) * rect.width() / n as f32;
        let q = &quirks[i % quirks.len()];
        let c = anim::color(s, &palette, t, i as u32, q);
        let v = anim::level(s, t, i as u32, q);
        let dir = vec2(-(q.tilt * 0.8).sin(), (q.tilt * 0.8).cos());
        bulbs.push((pos2(x, wy(x)), dir, c, v));
    }
    for (at, dir, c, v) in &bulbs {
        let glow = v * v * s.brightness;
        if glow > 0.02 {
            radial(p, *at + *dir * (8.5 * size), 11.0 * size, rgb(*c), (0.30 * glow).min(0.6));
        }
    }
    for (at, dir, c, v) in &bulbs {
        draw_bulb(p, *at, *dir, s.bulb_style, size, *c, *v, s.wire_color);
    }
}

/// Stateless snowfall for previews: every flake's position is a function of time.
fn draw_snow(p: &egui::Painter, rect: Rect, s: &Snow, t: f32, designs: &[Vec<Seg>], bar: &Option<(Rect, Vec<Rect>)>) {
    let tint = rgb(s.tint.rgb(s.custom_tint));
    let (w, h) = (rect.width(), rect.height());
    let n = ((s.amount * w * h / 1_000_000.0 * 3.2) as usize).clamp(3, 420);
    let wind_px = s.wind * 70.0 * (0.6 + 0.4 * s.speed);
    for i in 0..n as u32 {
        let z = hash(i, 1);
        let dz = 1.0 + (0.35 + z - 1.0) * s.depth;
        let crystal = hash(i, 2) < s.crystals;
        let r = if crystal {
            s.size * s.crystal_size * (2.6 + 2.8 * hash(i, 3)) * dz
        } else {
            s.size * (0.7 + 1.2 * hash(i, 3)) * dz
        };
        let vy = s.speed * (if crystal { 14.0 } else { 18.0 } + 18.0 * dz) * (0.85 + 0.3 * hash(i, 4));
        let span = h + r * 4.0;
        let y = (hash(i, 5) * span + t * vy).rem_euclid(span) - r * 2.0;
        let gust = s.gusts * 18.0 * (t * 0.5 + hash(i, 6) * 6.0).sin();
        let sway = s.sway * 8.0 * dz * (t * (0.6 + hash(i, 7)) + hash(i, 8) * 6.28).sin();
        let x = (hash(i, 9) * (w + 40.0) + (wind_px * (0.55 + 0.45 * dz)) * t + gust + sway).rem_euclid(w + 40.0) - 20.0;
        let a = s.opacity * (1.0 + (0.35 + 0.65 * z - 1.0) * s.depth) * (0.75 + 0.25 * hash(i, 10));
        let col = Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), (a.clamp(0.0, 1.0) * 255.0) as u8);
        let at = pos2(rect.left() + x, rect.top() + y);
        if crystal {
            let d = &designs[(hash(i, 11) * s.variety as f32) as usize % designs.len()];
            let rot = if s.spin { t * (hash(i, 12) - 0.5) * 1.2 } else { 0.0 } + hash(i, 13) * 6.28;
            let (sn, cs) = rot.sin_cos();
            let tf = |(x, y): (f32, f32)| at + vec2((x * cs - y * sn) * r, (x * sn + y * cs) * r);
            for sg in d {
                p.line_segment([tf(sg.a), tf(sg.b)], Stroke::new((sg.w * r).max(0.7), col));
            }
            if s.glint {
                let g = (t * 0.8 + hash(i, 14) * 18.0).sin().max(0.0).powi(24);
                if g > 0.05 {
                    radial(p, at, r * 1.4, Color32::WHITE, g * 0.8);
                }
            }
        } else {
            p.circle_filled(at, r.max(0.6), col);
            if r > 1.6 {
                p.circle_filled(at, r * 1.6, Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), (a * 40.0) as u8));
            }
        }
    }

    // a settled drift along the bottom, kept off the taskbar items
    if s.pile {
        let ground = rect.bottom();
        let depth = (s.pile_depth * 0.55).clamp(3.0, 30.0);
        let fill = rgb([s.tint.rgb(s.custom_tint)[0] * 0.92 + 0.02, s.tint.rgb(s.custom_tint)[1] * 0.94 + 0.02, s.tint.rgb(s.custom_tint)[2] * 0.97 + 0.02]);
        let items: Vec<Rect> = if s.cutouts { bar.as_ref().map(|(_, v)| v.clone()).unwrap_or_default() } else { vec![] };
        let blocked = |x: f32| items.iter().find(|r| x >= r.left() - 2.0 && x <= r.right() + 2.0);
        let hx = |x: f32| depth * (0.72 + 0.16 * (x * 0.045).sin() + 0.1 * (x * 0.13 + 1.0).sin());
        let step = 3.0;
        let mut x = rect.left();
        let mut run: Vec<Pos2> = Vec::new();
        let flush = |run: &mut Vec<Pos2>| {
            if run.len() >= 2 {
                let mut poly = run.clone();
                poly.push(pos2(run[run.len() - 1].x, ground));
                poly.push(pos2(run[0].x, ground));
                // drift body as a strip of quads (polygon may be concave)
                for k in 0..run.len() - 1 {
                    let (a, b) = (run[k], run[k + 1]);
                    p.add(Shape::convex_polygon(vec![a, b, pos2(b.x, ground), pos2(a.x, ground)], fill, Stroke::NONE));
                }
                p.add(Shape::line(run.clone(), Stroke::new(1.6_f32, Color32::WHITE)));
            }
            run.clear();
        };
        while x <= rect.right() {
            if let Some(it) = blocked(x) {
                flush(&mut run);
                // little cap of snow on top of the icon
                let cap = (depth * 0.25).min(3.5);
                let y = it.top() + 1.0;
                p.add(Shape::convex_polygon(
                    vec![pos2(it.left() + 2.0, y), pos2(it.left() + 5.0, y - cap), pos2(it.right() - 5.0, y - cap), pos2(it.right() - 2.0, y)],
                    fill,
                    Stroke::NONE,
                ));
                x = it.right() + 2.5;
                continue;
            }
            run.push(pos2(x, ground - hx(x)));
            x += step;
        }
        flush(&mut run);
    }
}

// ---- widgets -------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Icon {
    Bulb,
    Flake,
    Snowman,
    Gear,
}

fn draw_icon(p: &egui::Painter, c: Pos2, icon: Icon, col: Color32) {
    let st = Stroke::new(1.6_f32, col);
    match icon {
        Icon::Bulb => {
            p.circle_stroke(c + vec2(0.0, -1.5), 5.0, st);
            p.line_segment([c + vec2(-2.5, 4.5), c + vec2(2.5, 4.5)], st);
            p.line_segment([c + vec2(-2.0, 7.0), c + vec2(2.0, 7.0)], st);
        }
        Icon::Flake => {
            for k in 0..3 {
                let a = k as f32 * std::f32::consts::PI / 3.0 + std::f32::consts::FRAC_PI_2;
                let d = vec2(a.cos(), a.sin()) * 7.0;
                p.line_segment([c - d, c + d], st);
                for sgn in [-1.0f32, 1.0] {
                    let tip = c + d * sgn;
                    let back = d * sgn * 0.4;
                    let perp = vec2(-d.y, d.x) * 0.3;
                    p.line_segment([tip - back + perp, tip - back * 0.2], Stroke::new(1.2_f32, col));
                    p.line_segment([tip - back - perp, tip - back * 0.2], Stroke::new(1.2_f32, col));
                }
            }
        }
        Icon::Snowman => {
            p.circle_stroke(c + vec2(0.0, 3.4), 4.4, st);
            p.circle_stroke(c + vec2(0.0, -4.4), 3.2, st);
        }
        Icon::Gear => {
            p.circle_stroke(c, 4.6, st);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * 5.6, c + d * 7.8], Stroke::new(2.2_f32, col));
            }
            p.circle_filled(c, 1.6, col);
        }
    }
}

fn nav_item(ui: &mut Ui, label: &str, sub: Option<&str>, icon: Icon, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, CornerRadius::same(8), SURFACE);
        p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
        p.rect_filled(Rect::from_min_size(pos2(rect.left() + 1.0, rect.center().y - 9.0), vec2(3.0, 18.0)), CornerRadius::same(2), ACCENT);
    } else if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(229, 227, 221));
    }
    let col = if selected { ACCENT } else { TEXT };
    draw_icon(p, pos2(rect.left() + 22.0, rect.center().y), icon, col);
    p.text(pos2(rect.left() + 42.0, rect.center().y), Align2::LEFT_CENTER, label, semibold(14.0), col);
    if let Some(sub) = sub {
        let on = sub == "On";
        let font = FontId::proportional(11.0);
        let r = Rect::from_center_size(pos2(rect.right() - 24.0, rect.center().y), vec2(30.0, 18.0));
        p.rect_filled(r, CornerRadius::same(9), if on { ACCENT_SOFT } else { SURFACE2 });
        p.text(r.center(), Align2::CENTER_CENTER, sub, font, if on { ACCENT } else { MUTED });
    }
    resp.clicked()
}

fn quick_switch(ui: &mut Ui, label: &str, on: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            toggle_switch(ui, on, 0.9);
        });
    });
}

fn section(ui: &mut Ui, title: &str, sub: &str) {
    ui.add_space(20.0);
    if !title.is_empty() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).font(semibold(15.0)).color(TEXT));
            if !sub.is_empty() {
                ui.label(RichText::new(sub).size(12.0).color(FAINT));
            }
        });
        ui.add_space(4.0);
    }
}

fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(13.0).color(MUTED));
}

fn hint(ui: &mut Ui, text: &str) {
    ui.horizontal_top(|ui| {
        ui.add_space(132.0);
        // wraps to what's left of the row, never wider
        let w = ui.available_width().max(60.0);
        ui.vertical(|ui| {
            ui.set_max_width(w);
            ui.add(egui::Label::new(RichText::new(text).size(11.5).color(FAINT)).wrap());
        });
    });
    ui.add_space(2.0);
}

/// A plain wrapped paragraph across the whole card.
fn para(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.5).color(MUTED)).wrap());
    ui.add_space(2.0);
}

fn note(ui: &mut Ui, text: &str) {
    Frame::new()
        .fill(Color32::from_rgb(252, 246, 232))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(238, 222, 186)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).size(12.5).color(Color32::from_rgb(110, 84, 30)));
        });
}

fn divider(ui: &mut Ui) {
    ui.add_space(8.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::ZERO, BORDER);
    ui.add_space(8.0);
}

fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        });
}

fn sub_panel(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    ui.add_space(2.0);
    Frame::new()
        .fill(Color32::from_rgb(249, 248, 246))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(236, 233, 228)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        });
    ui.add_space(4.0);
}

/// Small "Advanced" disclosure link with a chevron. Returns whether it's open.
fn advanced_toggle(ui: &mut Ui, label: &str, open: &mut bool) -> bool {
    let font = semibold(12.5);
    let tw = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font.clone(), TEXT).size().x);
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 26.0, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *open = !*open;
    }
    let k = ui.ctx().animate_bool(resp.id, *open);
    let p = ui.painter();
    let c = pos2(rect.left() + 7.0, rect.center().y);
    let ang = k * std::f32::consts::FRAC_PI_2;
    let rot = |v: Vec2| vec2(v.x * ang.cos() - v.y * ang.sin(), v.x * ang.sin() + v.y * ang.cos());
    p.add(Shape::line(vec![c + rot(vec2(-2.0, -4.0)), c + rot(vec2(2.0, 0.0)), c + rot(vec2(-2.0, 4.0))], Stroke::new(1.6_f32, ACCENT)));
    p.text(pos2(rect.left() + 18.0, rect.center().y), Align2::LEFT_CENTER, label, font, ACCENT);
    *open
}

fn toggle_switch(ui: &mut Ui, on: &mut bool, scale: f32) -> egui::Response {
    let size = vec2(40.0, 22.0) * scale;
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let k = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let p = ui.painter();
    let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k) as u8;
    let off = Color32::from_rgb(204, 201, 195);
    let bg = Color32::from_rgb(lerp(off.r(), ACCENT.r()), lerp(off.g(), ACCENT.g()), lerp(off.b(), ACCENT.b()));
    let rad = rect.height() / 2.0;
    p.rect_filled(rect, CornerRadius::same(rad as u8), bg);
    let cx = rect.left() + rad + k * (rect.width() - 2.0 * rad);
    p.circle_filled(pos2(cx, rect.center().y + 0.5), rad - 2.5, Color32::from_black_alpha(40));
    p.circle_filled(pos2(cx, rect.center().y), rad - 3.0, Color32::WHITE);
    resp
}

fn setting_row(ui: &mut Ui, label: &str, hint: &str, on: &mut bool) {
    let toggle_w = 52.0;
    ui.horizontal(|ui| {
        let text_w = (ui.available_width() - toggle_w).max(120.0);
        ui.allocate_ui_with_layout(vec2(text_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_max_width(text_w);
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(label).size(13.5));
            ui.add(egui::Label::new(RichText::new(hint).size(11.5).color(MUTED)).wrap());
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            toggle_switch(ui, on, 1.0);
        });
    });
    ui.add_space(6.0);
}

/// A row with a label, description and a button on the right. Returns true when clicked.
fn action_row(ui: &mut Ui, label: &str, hint: &str, button: &str) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(label).size(13.5));
            ui.label(RichText::new(hint).size(11.5).color(MUTED));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            clicked = pill_button(ui, button, TEXT, false);
        });
    });
    ui.add_space(6.0);
    clicked
}

fn pill_button(ui: &mut Ui, text: &str, col: Color32, filled: bool) -> bool {
    let font = semibold(13.0);
    let tw = ui.fonts(|f| f.layout_no_wrap(text.to_string(), font.clone(), TEXT).size().x);
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 28.0, 30.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    if filled {
        let c = if resp.hovered() { col.linear_multiply(0.9) } else { col };
        p.rect_filled(rect, CornerRadius::same(8), c);
        p.text(rect.center(), Align2::CENTER_CENTER, text, font, ACCENT_INK);
    } else {
        p.rect_filled(rect, CornerRadius::same(8), if resp.hovered() { Color32::from_rgb(232, 229, 224) } else { SURFACE2 });
        p.text(rect.center(), Align2::CENTER_CENTER, text, font, col);
    }
    resp.clicked()
}

fn small_button(ui: &mut Ui, text: &str) -> bool {
    let font = FontId::proportional(12.5);
    let tw = ui.fonts(|f| f.layout_no_wrap(text.to_string(), font.clone(), TEXT).size().x);
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 20.0, 26.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(13), if resp.hovered() { Color32::from_rgb(228, 225, 220) } else { SURFACE2 });
    p.text(rect.center(), Align2::CENTER_CENTER, text, font, TEXT);
    resp.clicked()
}

fn slider(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, log: bool, fmt: impl Fn(f32) -> String) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(vec2(124.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(124.0);
            ui.label(RichText::new(label).size(13.0).color(MUTED));
        });
        let txt = fmt(*value);
        ui.spacing_mut().slider_width = (ui.available_width() - 82.0).max(60.0);
        ui.add(egui::Slider::new(value, range).show_value(false).logarithmic(log));
        ui.add_sized([72.0, 24.0], egui::Label::new(RichText::new(txt).size(12.5).color(TEXT)).halign(egui::Align::Max));
    });
}

/// Slider centred on zero (e.g. wind direction), with a centre tick.
fn slider_wide(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, fmt: impl Fn(f32) -> String) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(vec2(124.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(124.0);
            ui.label(RichText::new(label).size(13.0).color(MUTED));
        });
        let txt = fmt(*value);
        ui.spacing_mut().slider_width = (ui.available_width() - 82.0).max(60.0);
        let r = ui.add(egui::Slider::new(value, range).show_value(false).trailing_fill(false));
        let c = r.rect.center();
        ui.painter().line_segment([pos2(c.x, c.y - 7.0), pos2(c.x, c.y - 4.0)], Stroke::new(1.5_f32, FAINT));
        if r.double_clicked() {
            *value = 0.0;
        }
        ui.add_sized([72.0, 24.0], egui::Label::new(RichText::new(txt).size(12.5).color(TEXT)).halign(egui::Align::Max));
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
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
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
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    let fill = if selected { ACCENT_SOFT } else if resp.hovered() { Color32::from_rgb(228, 225, 220) } else { SURFACE2 };
    p.rect_filled(rect, CornerRadius::same(15), fill);
    if selected {
        p.rect_stroke(rect, CornerRadius::same(15), Stroke::new(1.5_f32, ACCENT), StrokeKind::Inside);
    }
    for (i, c) in colors.iter().take(n).enumerate() {
        let at = pos2(rect.left() + 13.0 + i as f32 * 9.0, rect.center().y);
        p.circle_filled(at, 5.0, Color32::from_rgb(c[0], c[1], c[2]));
        p.circle_stroke(at, 5.0, Stroke::new(1.0_f32, Color32::from_black_alpha(25)));
    }
    p.text(pos2(rect.left() + 14.0 + n as f32 * 9.0 + 4.0, rect.center().y), Align2::LEFT_CENTER, label, font, if selected { ACCENT } else { TEXT });
    resp.clicked()
}

/// Title bar that matches the window instead of the system accent colour.
fn style_titlebar(hwnd: isize) -> bool {
    use windows::Win32::Foundation::{BOOL, HWND};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    unsafe {
        let h = HWND(hwnd as *mut _);
        let dark = BOOL(0);
        let set = |attr, v: &u32| {
            let _ = DwmSetWindowAttribute(h, attr, v as *const u32 as *const _, 4);
        };
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const _, 4);
        let cref = |c: Color32| c.r() as u32 | (c.g() as u32) << 8 | (c.b() as u32) << 16;
        set(DWMWA_CAPTION_COLOR, &cref(SIDEBAR));
        set(DWMWA_BORDER_COLOR, &cref(BORDER));
        set(DWMWA_TEXT_COLOR, &cref(TEXT));
        true
    }
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.yard_trash_rect = None;
        self.gym_rect = None;
        let _t = crate::timing::span("settings.frame");
        self.finish_update(ctx);
        if !self.titlebar_done {
            self.titlebar_done = self.settings_hwnd.is_some_and(style_titlebar);
        }
        if self.last_probe.elapsed() > Duration::from_millis(1000) {
            let controller = platform::controller_hwnd();
            if controller != self.controller {
                self.controller = controller;
                self.trash_feedback = controller.map_or(0, platform::yard_trash_feedback);
            }
            self.running = controller.is_some();
            self.last_probe = Instant::now();
        }
        self.sync_active_effects();
        let feedback = self.controller.map_or(0, platform::yard_trash_feedback);
        if feedback >> 16 != self.trash_feedback >> 16 && feedback >> 16 != 0 {
            self.trash_poof = Some(Instant::now());
        } else if self.trash_poof.is_some_and(|start| start.elapsed() >= TRASH_POOF_DURATION) {
            self.trash_poof = None;
        }
        // The overlay saves before clearing the hover slot. Read that save
        // immediately so the preview gap never closes between those frames.
        if self.trash_feedback & 0xffff != 0 && feedback & 0xffff == 0 {
            if let Some(view) = &mut self.yard {
                view.read_at = Instant::now() - Duration::from_secs(1);
            }
        }
        self.trash_feedback = feedback;
        // a present was clicked in a full yard: show the box and explain why
        if self.flag_check.elapsed() > Duration::from_millis(250) {
            self.flag_check = Instant::now();
            if std::fs::remove_file(config::tree_help_flag()).is_ok() {
                self.select_page(Page::Yard);
                self.tree_help = true;
            }
            let flag = config::yard_full_flag();
            if flag.exists() {
                let _ = std::fs::remove_file(&flag);
                self.select_page(Page::Yard);
                self.limit_help = true;
                self.scroll_to_room = true;
            }
        }

        egui::SidePanel::left("nav")
            .exact_width(216.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(SIDEBAR).inner_margin(Margin { left: 14, right: 14, top: 16, bottom: 14 }))
            .show(ctx, |ui| self.sidebar(ui));

        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 0, right: 0, top: 0, bottom: 0 }))
            .show(ctx, |ui| {
                // hairline between sidebar and content
                let r = ui.max_rect();
                ui.painter().line_segment([r.left_top(), r.left_bottom()], Stroke::new(1.0_f32, BORDER));
                egui::ScrollArea::vertical()
                    .id_salt(self.page as u8)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                    .show(ui, |ui| {
                        let avail = ui.available_width();
                        let w = (avail - 64.0).min(CONTENT_MAX).max(300.0);
                        let side = ((avail - w) * 0.5).max(16.0);
                        ui.add_space(26.0);
                        ui.horizontal(|ui| {
                            ui.add_space(side);
                            ui.vertical(|ui| {
                                ui.set_width(w);
                                match self.page {
                                    Page::Lights => self.lights_page(ui),
                                    Page::Snow => self.snow_page(ui),
                                    Page::Yard => self.yard_page(ui, ctx),
                                    Page::General => self.general_page(ui, ctx),
                                }
                                ui.add_space(30.0);
                            });
                        });
                    });
            });

        if self.tree_help {
            self.tree_popup(ctx);
            self.yard_trash_rect = None;
            self.gym_rect = None;
        } else if self.limit_help {
            self.yard_full_popup(ctx);
            self.yard_trash_rect = None;
            self.gym_rect = None;
        }
        if self.yard.as_ref().is_some_and(|view| view.zoom.is_some()) {
            self.yard_trash_rect = None;
            self.gym_rect = None;
        }

        self.push_changes(true);
        self.publish_yard_trash(ctx.pixels_per_point());
        // Keep polling the overlay and yard notifications on static pages.
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let refresh_ms = if minimized || self.page == Page::General { 250 } else { 33 };
        ctx.request_repaint_after(Duration::from_millis(refresh_ms));
    }

    fn on_exit(&mut self) {
        if let Some(controller) = self.controller {
            if self.sent_yard_trash.is_some_and(|(_, target)| target.is_some()) {
                platform::send_copydata_to(controller, platform::COPY_YARD_TRASH, b"null", 25);
            }
            if self.sent_gym.is_some_and(|(_, target)| target.is_some()) {
                platform::send_copydata_to(controller, platform::COPY_GYM, b"null", 25);
            }
        }
        self.push_changes(false);
    }
}
