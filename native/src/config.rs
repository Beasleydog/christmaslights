//! Settings model, palettes and persistence (%APPDATA%\HolidayLights\settings.json).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Placement {
    Top,
    Sides,
    Frame,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum BulbStyle {
    Classic,
    Mini,
    Globe,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Pattern {
    Steady,
    Twinkle,
    Sparkle,
    Chase,
    Alternate,
    Wave,
    Breathe,
    Blink,
}

impl Pattern {
    pub const ALL: [Pattern; 8] = [
        Pattern::Steady,
        Pattern::Twinkle,
        Pattern::Sparkle,
        Pattern::Chase,
        Pattern::Alternate,
        Pattern::Wave,
        Pattern::Breathe,
        Pattern::Blink,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Pattern::Steady => "Steady",
            Pattern::Twinkle => "Twinkle",
            Pattern::Sparkle => "Sparkle",
            Pattern::Chase => "Chase",
            Pattern::Alternate => "Alternate",
            Pattern::Wave => "Wave",
            Pattern::Breathe => "Breathe",
            Pattern::Blink => "Blink",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PaletteId {
    Classic,
    WarmWhite,
    CoolWhite,
    CandyCane,
    Rainbow,
    Frost,
    Hanukkah,
    Golden,
    Pastel,
    Custom,
}

impl PaletteId {
    pub const ALL: [PaletteId; 10] = [
        PaletteId::Classic,
        PaletteId::WarmWhite,
        PaletteId::CoolWhite,
        PaletteId::CandyCane,
        PaletteId::Rainbow,
        PaletteId::Frost,
        PaletteId::Hanukkah,
        PaletteId::Golden,
        PaletteId::Pastel,
        PaletteId::Custom,
    ];
    pub fn label(self) -> &'static str {
        match self {
            PaletteId::Classic => "Classic",
            PaletteId::WarmWhite => "Warm White",
            PaletteId::CoolWhite => "Cool White",
            PaletteId::CandyCane => "Candy Cane",
            PaletteId::Rainbow => "Rainbow",
            PaletteId::Frost => "Frost",
            PaletteId::Hanukkah => "Hanukkah",
            PaletteId::Golden => "Golden",
            PaletteId::Pastel => "Pastel",
            PaletteId::Custom => "Custom",
        }
    }
    pub fn colors(self, custom: &[[u8; 3]]) -> Vec<[u8; 3]> {
        let v: &[[u8; 3]] = match self {
            PaletteId::Classic => &[
                [255, 38, 28],   // cherry red
                [24, 214, 72],   // emerald
                [36, 96, 255],   // cobalt
                [255, 168, 20],  // amber
                [255, 52, 170],  // rose
            ],
            PaletteId::WarmWhite => &[[255, 214, 150], [255, 200, 128], [255, 222, 168]],
            PaletteId::CoolWhite => &[[226, 240, 255], [205, 228, 255], [240, 248, 255]],
            PaletteId::CandyCane => &[[255, 30, 40], [255, 246, 240]],
            PaletteId::Rainbow => &[
                [255, 32, 32],
                [255, 140, 0],
                [255, 230, 30],
                [30, 220, 60],
                [30, 120, 255],
                [170, 50, 255],
            ],
            PaletteId::Frost => &[[120, 200, 255], [235, 248, 255], [60, 140, 255], [150, 240, 255]],
            PaletteId::Hanukkah => &[[255, 255, 255], [20, 100, 230], [90, 160, 255], [200, 222, 255]],
            PaletteId::Golden => &[[255, 196, 60], [255, 160, 30], [255, 222, 120]],
            PaletteId::Pastel => &[
                [255, 150, 190],
                [150, 230, 200],
                [170, 190, 255],
                [255, 225, 150],
                [215, 170, 255],
            ],
            PaletteId::Custom => custom,
        };
        if v.is_empty() {
            vec![[255, 214, 150]]
        } else {
            v.to_vec()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum WireColor {
    Green,
    Black,
    White,
    Copper,
}

impl WireColor {
    pub const ALL: [WireColor; 4] = [WireColor::Green, WireColor::Black, WireColor::White, WireColor::Copper];
    pub fn label(self) -> &'static str {
        match self {
            WireColor::Green => "Pine",
            WireColor::Black => "Black",
            WireColor::White => "Snow",
            WireColor::Copper => "Copper",
        }
    }
    /// Base plastic / wire colour in linear-ish 0..1 sRGB.
    pub fn rgb(self) -> [f32; 3] {
        match self {
            WireColor::Green => [0.10, 0.22, 0.12],
            WireColor::Black => [0.07, 0.07, 0.075],
            WireColor::White => [0.86, 0.87, 0.84],
            WireColor::Copper => [0.62, 0.36, 0.20],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub placement: Placement,
    pub all_monitors: bool,
    pub palette: PaletteId,
    pub custom_colors: Vec<[u8; 3]>,
    pub shuffle: bool,
    pub bulb_style: BulbStyle,
    pub bulb_size: f32,
    pub spacing: f32,
    pub brightness: f32,
    pub pattern: Pattern,
    pub speed: f32,
    pub color_flow: bool,
    pub sag: f32,
    pub swag_width: f32,
    pub wire_color: WireColor,
    pub physics: bool,
    pub fade_near_cursor: bool,
    pub hide_fullscreen: bool,
    pub smooth: bool,
    pub start_with_windows: bool,
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: true,
            placement: Placement::Top,
            all_monitors: false,
            palette: PaletteId::Classic,
            custom_colors: vec![[255, 60, 60], [255, 200, 90], [80, 200, 255]],
            shuffle: false,
            bulb_style: BulbStyle::Classic,
            bulb_size: 1.0,
            spacing: 44.0,
            brightness: 1.0,
            pattern: Pattern::Twinkle,
            speed: 1.0,
            color_flow: false,
            sag: 26.0,
            swag_width: 260.0,
            wire_color: WireColor::Green,
            physics: true,
            fade_near_cursor: false,
            hide_fullscreen: true,
            smooth: false,
            start_with_windows: false,
            auto_update: true,
        }
    }
}

impl Settings {
    pub fn sanitized(mut self) -> Self {
        self.bulb_size = self.bulb_size.clamp(0.5, 2.0);
        self.spacing = self.spacing.clamp(20.0, 120.0);
        self.brightness = self.brightness.clamp(0.1, 1.6);
        self.speed = self.speed.clamp(0.1, 4.0);
        self.sag = self.sag.clamp(0.0, 120.0);
        self.swag_width = self.swag_width.clamp(80.0, 900.0);
        self.custom_colors.truncate(8);
        self
    }
    /// True when nothing on screen changes over time, so we can draw once and sleep.
    pub fn is_static(&self) -> bool {
        self.pattern == Pattern::Steady && !self.color_flow
    }
}

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("HolidayLights")
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

/// Returns (settings, existed_on_disk).
pub fn load() -> (Settings, bool) {
    match std::fs::read_to_string(settings_path()) {
        Ok(s) => (
            serde_json::from_str::<Settings>(s.trim_start_matches('\u{feff}')).unwrap_or_default().sanitized(),
            true,
        ),
        Err(_) => (Settings::default(), false),
    }
}

pub fn save(s: &Settings) {
    let dir = config_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let tmp = dir.join("settings.json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, settings_path());
        }
    }
}
