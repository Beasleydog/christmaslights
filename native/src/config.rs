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
    ColorShift,
    Twinkle,
    Sparkle,
    Chase,
    Alternate,
    Wave,
    Breathe,
    Blink,
}

impl Pattern {
    pub const ALL: [Pattern; 9] = [
        Pattern::Steady,
        Pattern::ColorShift,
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
            Pattern::ColorShift => "Color shift",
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
    pub backdrop: Backdrop,
    pub smooth: bool,
    pub start_with_windows: bool,
    pub auto_update: bool,
    pub twinkle: Twinkle,
    pub sparkles: Sparkles,
    pub snow: Snow,
    pub yard: Yard,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Backdrop {
    pub enabled: bool,
    pub minutes: u32,
    pub opacity: f32,
    pub fade_seconds: f32,
}

impl Default for Backdrop {
    fn default() -> Self {
        Self { enabled: false, minutes: 5, opacity: 0.85, fade_seconds: 3.0 }
    }
}

/// The yard along the bottom of the screen: snowballs to push into snowmen, a sleigh
/// that drops presents now and then, and the animals found in them. It works with or
/// without the snow, and what's in it is kept (in yard.json) while it's off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Yard {
    pub enabled: bool,
    pub big_tree: bool,
    pub tree_height: f32,
    /// Presents wait unopened once the yard holds `YARD_LIMIT` things, so it can't
    /// grow until it slows the computer down.
    pub limit: bool,
    /// The present reel's ticks and chimes.
    pub sounds: bool,
}

/// How many things (snowmen, animals, decorations) the yard holds with the limit on.
pub const YARD_LIMIT: usize = 60;

impl Default for Yard {
    fn default() -> Self {
        Yard { enabled: true, big_tree: false, tree_height: 2.0 / 3.0, limit: true, sounds: true }
    }
}

/// Where the overlay leaves word for the settings window to show the yard limit (a
/// present was clicked in a full yard). The window takes it whenever it looks, open
/// already or just starting.
pub fn yard_full_flag() -> PathBuf {
    config_dir().join("yard-full")
}

pub fn tree_help_flag() -> PathBuf {
    config_dir().join("tree-help")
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
            pattern: Pattern::ColorShift,
            speed: 1.0,
            color_flow: false,
            sag: 26.0,
            swag_width: 260.0,
            wire_color: WireColor::Green,
            physics: true,
            fade_near_cursor: false,
            hide_fullscreen: true,
            backdrop: Backdrop::default(),
            smooth: false,
            start_with_windows: false,
            auto_update: true,
            twinkle: Twinkle::default(),
            sparkles: Sparkles::default(),
            snow: Snow::default(),
            yard: Yard::default(),
        }
    }
}

impl Settings {
    /// What the snow windows run with. They're there for the snow, the yard or both;
    /// with only the yard on there's no snowfall, just the ground for it to stand on
    /// (the taskbar, and whatever snow the yard itself throws up).
    pub fn snow_layer(&self) -> Snow {
        if self.snow.enabled || !self.yard.enabled {
            return self.snow.clone();
        }
        Snow { enabled: true, amount: 0.0, pile: true, cutouts: true, settle_on_windows: false, cursor_push: false, cursor_sweep: false, yard_only: true, ..self.snow.clone() }
    }

    pub fn sanitized(mut self) -> Self {
        self.yard.tree_height = self.yard.tree_height.clamp(0.25, 0.90);
        self.backdrop.minutes = self.backdrop.minutes.clamp(1, 120);
        self.backdrop.opacity = self.backdrop.opacity.clamp(0.0, 1.0);
        self.backdrop.fade_seconds = self.backdrop.fade_seconds.clamp(0.5, 15.0);
        self.bulb_size = self.bulb_size.clamp(0.5, 2.0);
        self.spacing = self.spacing.clamp(20.0, 120.0);
        self.brightness = self.brightness.clamp(0.1, 1.6);
        self.speed = self.speed.clamp(0.1, 4.0);
        self.sag = self.sag.clamp(0.0, 120.0);
        self.swag_width = self.swag_width.clamp(80.0, 900.0);
        self.custom_colors.truncate(8);
        self.twinkle = self.twinkle.sanitized();
        self.sparkles = self.sparkles.sanitized();
        self.snow = self.snow.sanitized();
        self
    }
    /// True when the lights don't change over time, so they can be drawn once and left alone.
    pub fn is_static(&self) -> bool {
        self.pattern == Pattern::Steady && !self.color_flow && !self.twinkle.active() && !self.sparkles.enabled
    }
    /// Fast-moving shows that need the full frame rate; everything else is drawn at a
    /// lower rate (and only when something visibly changed) to keep the overlay light.
    pub fn needs_full_rate(&self) -> bool {
        matches!(self.pattern, Pattern::Chase | Pattern::Wave | Pattern::Sparkle | Pattern::Blink)
            || self.speed > 1.6
            || (self.twinkle.active() && self.twinkle.duration < 0.4)
            || self.sparkles.enabled
    }
    /// Whether the overlay process has anything to show at all.
    pub fn anything_on(&self) -> bool {
        self.enabled || self.snow.enabled || self.yard.enabled
    }

    pub fn reset_lights(&mut self) {
        let keep = self.clone();
        *self = Settings {
            enabled: keep.enabled,
            snow: keep.snow,
            yard: keep.yard,
            start_with_windows: keep.start_with_windows,
            auto_update: keep.auto_update,
            all_monitors: keep.all_monitors,
            hide_fullscreen: keep.hide_fullscreen,
            backdrop: keep.backdrop,
            smooth: keep.smooth,
            ..Settings::default()
        };
    }

    pub fn reset_yard(&mut self) {
        self.yard = Yard { enabled: self.yard.enabled, ..Yard::default() };
    }
}

// ---- twinkle ------------------------------------------------------------------------

/// Random twinkling layered on top of whatever pattern is playing: now and then a
/// bulb briefly dips (or flashes), like a real string with a loose filament.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Twinkle {
    pub enabled: bool,
    /// Average twinkles per bulb per minute.
    pub rate: f32,
    /// Seconds a single twinkle lasts.
    pub duration: f32,
    /// How far a twinkle dims the bulb (0..1).
    pub depth: f32,
    /// Constant subtle flicker on every bulb (0..1).
    pub shimmer: f32,
    /// Share of twinkles that flash brighter instead of dimming (0..1).
    pub sparkle: f32,
}

impl Default for Twinkle {
    fn default() -> Self {
        Twinkle { enabled: true, rate: 4.0, duration: 0.9, depth: 0.65, shimmer: 0.10, sparkle: 0.15 }
    }
}

impl Twinkle {
    fn sanitized(mut self) -> Self {
        self.rate = self.rate.clamp(0.2, 60.0);
        self.duration = self.duration.clamp(0.1, 4.0);
        self.depth = self.depth.clamp(0.0, 1.0);
        self.shimmer = self.shimmer.clamp(0.0, 1.0);
        self.sparkle = self.sparkle.clamp(0.0, 1.0);
        self
    }
    pub fn active(&self) -> bool {
        self.enabled && (self.depth > 0.0 || self.shimmer > 0.0 || self.sparkle > 0.0)
    }
}

// ---- sparkles ----------------------------------------------------------------------

/// Little star glints that pop on the glass and in the air around the bulbs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sparkles {
    pub enabled: bool,
    /// Average sparkles per bulb per minute.
    pub rate: f32,
    /// Size multiplier.
    pub size: f32,
    /// 0 = only on the glass, 1 = mostly in the air around the bulb.
    pub spread: f32,
    /// How much of the bulb's colour they pick up (0 = pure white).
    pub tint: f32,
    /// Seconds one sparkle lasts.
    pub duration: f32,
}

impl Default for Sparkles {
    fn default() -> Self {
        Sparkles { enabled: true, rate: 8.0, size: 1.2, spread: 0.5, tint: 0.3, duration: 0.8 }
    }
}

impl Sparkles {
    fn sanitized(mut self) -> Self {
        self.rate = self.rate.clamp(0.5, 60.0);
        self.size = self.size.clamp(0.4, 2.5);
        self.spread = self.spread.clamp(0.0, 1.0);
        self.tint = self.tint.clamp(0.0, 1.0);
        self.duration = self.duration.clamp(0.2, 2.5);
        self
    }
}

// ---- snow ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SnowTint {
    White,
    Ice,
    Silver,
    Gold,
    Custom,
}

impl SnowTint {
    pub const ALL: [SnowTint; 5] = [SnowTint::White, SnowTint::Ice, SnowTint::Silver, SnowTint::Gold, SnowTint::Custom];
    pub fn label(self) -> &'static str {
        match self {
            SnowTint::White => "White",
            SnowTint::Ice => "Ice blue",
            SnowTint::Silver => "Silver",
            SnowTint::Gold => "Gold",
            SnowTint::Custom => "Custom",
        }
    }
    pub fn rgb8(self, custom: [u8; 3]) -> [u8; 3] {
        match self {
            SnowTint::White => [255, 255, 255],
            SnowTint::Ice => [210, 234, 255],
            SnowTint::Silver => [218, 222, 230],
            SnowTint::Gold => [255, 230, 170],
            SnowTint::Custom => custom,
        }
    }
    pub fn rgb(self, custom: [u8; 3]) -> [f32; 3] {
        let c = self.rgb8(custom);
        [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snow {
    pub enabled: bool,
    // -- the fall
    /// Flakes on screen per megapixel.
    pub amount: f32,
    /// Size multiplier.
    pub size: f32,
    /// Fall speed multiplier.
    pub speed: f32,
    /// Steady wind, -1 (blowing left) .. 1 (blowing right).
    pub wind: f32,
    /// How much the wind gusts and swirls (0..1).
    pub gusts: f32,
    /// Side-to-side drift of each flake (0..1).
    pub sway: f32,
    /// Share of flakes drawn as six-sided crystals instead of soft dots (0..1).
    pub crystals: f32,
    /// How big crystals are compared to dots.
    pub crystal_size: f32,
    /// How many different crystal designs to use (1..24).
    pub variety: u32,
    /// Crystals tumble as they fall.
    pub spin: bool,
    /// Crystals catch the light now and then.
    pub glint: bool,
    /// Near flakes bigger and faster, far ones small and faint (0..1).
    pub depth: f32,
    pub opacity: f32,
    pub tint: SnowTint,
    pub custom_tint: [u8; 3],
    // -- accumulation
    /// Snow piles up along the bottom of the screen.
    pub pile: bool,
    /// Tallest the pile may get, in DIPs.
    pub pile_depth: f32,
    /// How quickly it builds up (multiplier).
    pub pile_rate: f32,
    /// How quickly the pile melts away (0 = never).
    pub melt: f32,
    /// Keep taskbar buttons, search, tray icons and clock clear.
    pub cutouts: bool,
    /// Flakes may come to rest on the top edges of windows for a moment.
    pub settle_on_windows: bool,
    /// Seconds a flake rests on a window before melting.
    pub settle_time: f32,
    // -- interaction
    /// The cursor pushes flakes aside.
    pub cursor_push: bool,
    /// The cursor sweeps through the pile.
    pub cursor_sweep: bool,
    /// Soft dark edge around each flake so snow shows on white backgrounds.
    pub edge: bool,
    /// How dark that edge is (0..1).
    pub edge_strength: f32,
    /// Snow is off and this layer is only there for the yard to stand on: nothing in
    /// the yard may throw or leave snow. Never saved; set by `Settings::snow_layer`.
    #[serde(skip)]
    pub yard_only: bool,
}

impl Default for Snow {
    fn default() -> Self {
        let mut s = Snow {
            enabled: false,
            amount: 0.0,
            size: 1.0,
            speed: 1.0,
            wind: 0.0,
            gusts: 0.0,
            sway: 0.0,
            crystals: 0.0,
            crystal_size: 1.0,
            variety: 12,
            spin: true,
            glint: true,
            depth: 0.0,
            opacity: 1.0,
            tint: SnowTint::White,
            custom_tint: [220, 235, 255],
            pile: true,
            pile_depth: 24.0,
            pile_rate: 1.0,
            melt: 0.4,
            cutouts: true,
            settle_on_windows: false,
            settle_time: 6.0,
            cursor_push: true,
            cursor_sweep: true,
            edge: true,
            edge_strength: 0.6,
            yard_only: false,
        };
        SNOW_PRESETS[1].apply(&mut s);
        s
    }
}

impl Snow {
    fn sanitized(mut self) -> Self {
        self.amount = self.amount.clamp(2.0, 600.0);
        self.size = self.size.clamp(0.3, 3.0);
        self.speed = self.speed.clamp(0.1, 4.0);
        self.wind = self.wind.clamp(-1.0, 1.0);
        self.gusts = self.gusts.clamp(0.0, 1.0);
        self.sway = self.sway.clamp(0.0, 1.0);
        self.crystals = self.crystals.clamp(0.0, 1.0);
        self.crystal_size = self.crystal_size.clamp(0.5, 3.0);
        self.variety = self.variety.clamp(1, 24);
        self.depth = self.depth.clamp(0.0, 1.0);
        self.opacity = self.opacity.clamp(0.1, 1.0);
        self.edge_strength = self.edge_strength.clamp(0.1, 1.0);
        self.pile_depth = self.pile_depth.clamp(4.0, 160.0);
        self.pile_rate = self.pile_rate.clamp(0.1, 10.0);
        self.melt = self.melt.clamp(0.0, 4.0);
        self.settle_time = self.settle_time.clamp(1.0, 60.0);
        self
    }
}

/// Ready-made snowfalls. Each only sets the "how it falls" knobs; build-up and
/// interaction settings stay as the user left them.
pub struct SnowPreset {
    pub name: &'static str,
    pub blurb: &'static str,
    pub amount: f32,
    pub size: f32,
    pub speed: f32,
    pub wind: f32,
    pub gusts: f32,
    pub sway: f32,
    pub crystals: f32,
    pub crystal_size: f32,
    pub depth: f32,
    pub opacity: f32,
}

pub const SNOW_PRESETS: [SnowPreset; 6] = [
    SnowPreset { name: "Flurries", blurb: "A few lazy flakes", amount: 16.0, size: 0.9, speed: 0.7, wind: 0.1, gusts: 0.3, sway: 0.7, crystals: 0.2, crystal_size: 1.0, depth: 0.6, opacity: 0.85 },
    SnowPreset { name: "Gentle", blurb: "Soft and steady", amount: 60.0, size: 1.0, speed: 1.0, wind: 0.15, gusts: 0.35, sway: 0.5, crystals: 0.25, crystal_size: 1.0, depth: 0.6, opacity: 0.9 },
    SnowPreset { name: "Snow day", blurb: "Properly coming down", amount: 150.0, size: 1.1, speed: 1.2, wind: 0.2, gusts: 0.4, sway: 0.4, crystals: 0.2, crystal_size: 1.0, depth: 0.7, opacity: 0.9 },
    SnowPreset { name: "Blizzard", blurb: "Sideways and relentless", amount: 420.0, size: 0.8, speed: 2.4, wind: 0.85, gusts: 0.9, sway: 0.2, crystals: 0.05, crystal_size: 0.9, depth: 0.9, opacity: 0.8 },
    SnowPreset { name: "Storybook", blurb: "Big, slow, perfect crystals", amount: 24.0, size: 1.3, speed: 0.55, wind: 0.0, gusts: 0.15, sway: 0.6, crystals: 0.9, crystal_size: 1.7, depth: 0.5, opacity: 0.95 },
    SnowPreset { name: "Stardust", blurb: "Fine glittering powder", amount: 240.0, size: 0.5, speed: 0.6, wind: -0.1, gusts: 0.5, sway: 0.8, crystals: 0.0, crystal_size: 1.0, depth: 1.0, opacity: 0.75 },
];

impl SnowPreset {
    pub fn apply(&self, s: &mut Snow) {
        s.amount = self.amount;
        s.size = self.size;
        s.speed = self.speed;
        s.wind = self.wind;
        s.gusts = self.gusts;
        s.sway = self.sway;
        s.crystals = self.crystals;
        s.crystal_size = self.crystal_size;
        s.depth = self.depth;
        s.opacity = self.opacity;
    }
    pub fn matches(&self, s: &Snow) -> bool {
        let eq = |a: f32, b: f32| (a - b).abs() < 0.005;
        eq(s.amount, self.amount)
            && eq(s.size, self.size)
            && eq(s.speed, self.speed)
            && eq(s.wind, self.wind)
            && eq(s.gusts, self.gusts)
            && eq(s.sway, self.sway)
            && eq(s.crystals, self.crystals)
            && eq(s.crystal_size, self.crystal_size)
            && eq(s.depth, self.depth)
            && eq(s.opacity, self.opacity)
    }
}

/// Add a timestamped line to holidaylights.log beside the settings (for trouble
/// that would otherwise go unseen). The log starts over once it gets big.
pub fn log_line(text: &str) {
    use std::io::Write;
    let path = config_dir().join("holidaylights.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024) {
        let _ = std::fs::remove_file(&path);
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let _ = std::fs::create_dir_all(config_dir());
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "[{secs}] {text}");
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

/// Apply only the fields that changed in Settings to the overlay's current state.
pub fn merge_edits(current: &Settings, before: &Settings, after: &Settings) -> Settings {
    fn merge(current: &mut serde_json::Value, before: &serde_json::Value, after: &serde_json::Value) {
        if before == after {
            return;
        }
        if let (Some(current), Some(before), Some(after)) =
            (current.as_object_mut(), before.as_object(), after.as_object())
        {
            for (key, value) in after {
                if let (Some(current), Some(before)) = (current.get_mut(key), before.get(key)) {
                    merge(current, before, value);
                }
            }
        } else {
            *current = after.clone();
        }
    }

    let mut value = serde_json::json!(current);
    merge(&mut value, &serde_json::json!(before), &serde_json::json!(after));
    serde_json::from_value(value).unwrap_or_else(|_| current.clone())
}

pub fn read() -> std::io::Result<Option<Settings>> {
    read_at(&settings_path())
}

fn read_at(path: &std::path::Path) -> std::io::Result<Option<Settings>> {
    for attempt in 0..=2 {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let settings = serde_json::from_str::<Settings>(text.trim_start_matches('\u{feff}'))
                    .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
                return Ok(Some(settings.sanitized()));
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) if attempt == 2 => return Err(err),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(25)),
        }
    }
    unreachable!()
}

/// Returns (settings, not known to be missing).
pub fn load() -> (Settings, bool) {
    match read() {
        Ok(Some(settings)) => (settings, true),
        Ok(None) => (Settings::default(), false),
        Err(_) => (Settings::default(), true),
    }
}

pub fn save(s: &Settings) -> bool {
    let dir = config_dir();
    let tmp = dir.join(format!("settings.{}.tmp", std::process::id()));
    let path = settings_path();
    let result = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(&tmp, serde_json::to_vec_pretty(s)?)?;
        for _ in 0..2 {
            match std::fs::rename(&tmp, &path) {
                Ok(()) => return Ok(()),
                Err(err) if matches!(err.raw_os_error(), Some(5 | 32)) => {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Err(err) => return Err(err),
            }
        }
        std::fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.is_ok()
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    #[test]
    fn truncated_settings_are_distinct_from_a_missing_profile() {
        let path = std::env::temp_dir().join(format!("HolidayLights.{}.settings-test.json", std::process::id()));
        assert!(read_at(&path).unwrap().is_none());
        std::fs::write(&path, b"{").unwrap();
        let result = read_at(&path);
        std::fs::remove_file(path).unwrap();
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    }

    #[test]
    fn yard_only_counts_as_active() {
        let mut settings = Settings { enabled: false, ..Settings::default() };
        settings.snow.enabled = false;
        settings.yard.enabled = true;
        assert!(settings.anything_on());
        settings.yard.enabled = false;
        assert!(!settings.anything_on());
    }

    #[test]
    fn settings_edits_preserve_concurrent_tray_toggles() {
        let before = Settings::default();
        let mut current = before.clone();
        current.enabled = !before.enabled;
        current.snow.enabled = !before.snow.enabled;
        current.yard.enabled = !before.yard.enabled;

        let mut after = before.clone();
        after.snow.amount = before.snow.amount / 2.0;
        after.yard.sounds = false;
        let merged = merge_edits(&current, &before, &after);
        assert_eq!(merged.enabled, current.enabled);
        assert_eq!(merged.snow.enabled, current.snow.enabled);
        assert_eq!(merged.yard.enabled, current.yard.enabled);
        assert_eq!(merged.snow.amount, after.snow.amount);
        assert_eq!(merged.yard.sounds, after.yard.sounds);
        assert_eq!(merge_edits(&current, &before, &before), current);
    }

    #[test]
    fn scoped_resets_preserve_other_effects_and_on_off_state() {
        let mut settings = Settings { enabled: false, brightness: 0.25, ..Settings::default() };
        settings.yard = Yard { enabled: false, big_tree: true, tree_height: 0.5, limit: false, sounds: false };
        settings.snow.amount /= 2.0;
        let customized = settings.clone();
        settings.reset_lights();
        assert!(!settings.enabled);
        assert_eq!(settings.brightness, Settings::default().brightness);
        assert_eq!(settings.snow, customized.snow);
        assert_eq!(settings.yard, customized.yard);
        settings.reset_yard();
        assert!(!settings.yard.enabled);
        assert!(settings.yard.limit && settings.yard.sounds);
        assert!(!settings.yard.big_tree);
        assert_eq!(settings.snow, customized.snow);
    }
}
