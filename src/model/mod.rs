//! Strongly typed unified RGB domain model across HID and OpenRGB backends.

use serde::{Deserialize, Serialize};

/// USB Vendor ID for ASUSTeK Computer Inc.
pub const ASUS_VID: u16 = 0x0B05;

/// Standard 24-bit sRGB color value.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct RgbColor {
    /// Red channel (`0..=255`).
    pub r: u8,
    /// Green channel (`0..=255`).
    pub g: u8,
    /// Blue channel (`0..=255`).
    pub b: u8,
}

impl RgbColor {
    /// Constructs an [`RgbColor`] from channels.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Scales brightness (`0..=100` percent) cleanly using integer arithmetic.
    ///
    /// # Examples
    ///
    /// ```
    /// use rog_aura_core::model::RgbColor;
    /// let c = RgbColor::new(200, 100, 50).scaled(50);
    /// assert_eq!(c, RgbColor::new(100, 50, 25));
    /// ```
    #[must_use]
    pub const fn scaled(self, brightness_pct: u8) -> Self {
        let p = if brightness_pct > 100 {
            100
        } else {
            brightness_pct
        } as u16;
        Self {
            r: ((self.r as u16 * p) / 100) as u8,
            g: ((self.g as u16 * p) / 100) as u8,
            b: ((self.b as u16 * p) / 100) as u8,
        }
    }

    /// Packs RGB to `0xRRGGBB` `u32` for GPUI rendering.
    #[must_use]
    pub const fn to_u32(self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    /// Formats color as `#RRGGBB` uppercase hex string.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Converts HSV (`hue: 0..=359`, `sat: 0..=100`, `val: 0..=100`) to full sRGB.
    #[must_use]
    pub fn from_hsv(hue: u16, sat_pct: u8, val_pct: u8) -> Self {
        let h = f32::from(hue % 360);
        let s = f32::from(sat_pct.min(100)) / 100.0;
        let v = f32::from(val_pct.min(100)) / 100.0;

        let c = v * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = v - c;

        let (r1, g1, b1) = match hue % 360 {
            0..=59 => (c, x, 0.0),
            60..=119 => (x, c, 0.0),
            120..=179 => (0.0, c, x),
            180..=239 => (0.0, x, c),
            240..=299 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };

        Self {
            r: ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            g: ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            b: ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        }
    }

    /// Converts RGB to HSV (`hue: 0..=359`, `sat_pct: 0..=100`, `val_pct: 0..=100`).
    #[must_use]
    pub fn to_hsv(self) -> (u16, u8, u8) {
        let r = f32::from(self.r) / 255.0;
        let g = f32::from(self.g) / 255.0;
        let b = f32::from(self.b) / 255.0;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;

        let hue = if delta < 1e-6 {
            0.0
        } else if (max - r).abs() < 1e-6 {
            60.0 * (((g - b) / delta).rem_euclid(6.0))
        } else if (max - g).abs() < 1e-6 {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };

        let sat = if max < 1e-6 { 0.0 } else { (delta / max) * 100.0 };
        let val = max * 100.0;
        (
            hue.round().clamp(0.0, 359.0) as u16,
            sat.round().clamp(0.0, 100.0) as u8,
            val.round().clamp(0.0, 100.0) as u8,
        )
    }
}

/// High-saturation LED-calibrated preset swatches (`100%` chroma for hardware RGB diodes).
pub const PRESET_SWATCHES: [([u8; 3], &str); 8] = [
    ([0xFF, 0x00, 0x00], "Чистый красный"),
    ([0xFF, 0x00, 0x3C], "ROG Неон"),
    ([0xFF, 0x45, 0x00], "Оранжевый"),
    ([0xFF, 0xD0, 0x00], "Жёлтый"),
    ([0x00, 0xFF, 0x00], "Зелёный"),
    ([0x00, 0xFF, 0xFF], "Голубой"),
    ([0x00, 0x28, 0xFF], "Синий"),
    ([0x9D, 0x00, 0xFF], "Фиолетовый"),
];

/// Cross-device lighting effect applied in Unified Aura Sync, 2D Case Canvas, GPU, RAM, and HID.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum UnifiedEffect {
    /// Solid static color.
    Static,
    /// Smooth breathing pulse.
    Breathing,
    /// Smooth spectrum color cycle.
    ColorCycle,
    /// Flowing rainbow gradient across components.
    Rainbow,
    /// Multi-hue prism shimmer across 2D coordinates.
    Prism,
    /// Flashing strobe pulse.
    Flashing,
    /// Directional wave sweeping smoothly across the PC layout.
    Slide,
    /// Fast wind streaks sweeping across the case.
    Wind,
    /// Meteor comet with glowing white core and fading tail.
    Comet,
    /// Vertical rain drops falling top-to-bottom across components.
    Rain,
    /// Expanding radial firework rings from center & bursts.
    Firework,
    /// Rising ember flame flickering upward from GPU/bottom.
    Flame,
    /// Drifting indigo-violet-magenta twilight aurora.
    Twilight,
    /// Electric cyan/white voltage arcs flashing between zones.
    Voltage,
    /// Dual-beat rhythmic pulse surging outward.
    Rhythm,
    /// Multi-color smooth morphing pulse across components.
    Dynamic,
    /// Two-segment glowing snake winding back and forth across X/Y.
    Slither,
    /// Bright glowing pulse jumping cleanly from component to component.
    Teleport,
    /// High-energy ROG crimson-amber aggressive diagonal surge.
    Fury,
    /// Turn LEDs off.
    Off,
}

impl UnifiedEffect {
    /// All 20 unified spatial effects paired with Russian UI labels.
    pub const ALL: [(Self, &str); 20] = [
        (Self::Static, "Статичный"),
        (Self::Breathing, "Дыхание"),
        (Self::ColorCycle, "Спектр"),
        (Self::Rainbow, "Радуга"),
        (Self::Prism, "Призма"),
        (Self::Flashing, "Мерцание"),
        (Self::Slide, "Волна"),
        (Self::Wind, "Ветер"),
        (Self::Comet, "Комета"),
        (Self::Rain, "Дождь"),
        (Self::Firework, "Фейерверк"),
        (Self::Flame, "Пламя"),
        (Self::Twilight, "Сумерки"),
        (Self::Voltage, "Молния"),
        (Self::Rhythm, "Ритм"),
        (Self::Dynamic, "Динамика"),
        (Self::Slither, "Змейка"),
        (Self::Teleport, "Телепорт"),
        (Self::Fury, "Ярость"),
        (Self::Off, "Выключена"),
    ];

    /// Returns the Russian UI label for this effect.
    #[must_use]
    pub fn label_ru(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(e, _)| *e == self)
            .map_or("Статичный", |(_, l)| *l)
    }

    /// Maps this effect to ASUS Aura USB `0xEC 0x35` hardware mode byte (used on per-channel static/hw writes).
    #[must_use]
    pub const fn to_aura_usb_mode(self) -> u8 {
        match self {
            Self::Off => 0x00,
            Self::Static => 0x01,
            Self::Breathing | Self::Twilight | Self::Rhythm | Self::Dynamic => 0x02,
            Self::Flashing | Self::Voltage | Self::Comet | Self::Teleport => 0x03,
            Self::ColorCycle | Self::Slide | Self::Flame | Self::Fury => 0x04,
            Self::Rainbow | Self::Prism | Self::Wind | Self::Rain | Self::Firework | Self::Slither => 0x05,
        }
    }

    /// Maps this effect to ROG Keris mouse `0x51 0x28` mode byte.
    #[must_use]
    pub const fn to_keris_mode(self) -> u8 {
        match self {
            Self::Static => 0x00,
            Self::Breathing | Self::Twilight | Self::Rhythm | Self::Slide | Self::Dynamic => 0x01,
            Self::ColorCycle | Self::Rainbow | Self::Prism | Self::Firework | Self::Flame | Self::Wind | Self::Rain | Self::Slither | Self::Fury => 0x02,
            Self::Flashing | Self::Voltage | Self::Comet | Self::Teleport => 0x04,
            Self::Off => 0xF0,
        }
    }
}

/// Translates raw English OpenRGB controller mode names into Russian UI labels.
#[must_use]
pub fn translate_orgb_mode_name(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "direct" => "Прямой".to_owned(),
        "off" => "Выключена".to_owned(),
        "static" => "Статичный".to_owned(),
        "breath" | "breathing" => "Дыхание".to_owned(),
        "flashing" | "strobe" => "Мерцание".to_owned(),
        "spectrum" | "spectrum cycle" | "color cycle" => "Спектр".to_owned(),
        "rainbow" => "Радуга".to_owned(),
        "rainbow breathing" | "spectrum cycle breathing" => "Радужное дыхание".to_owned(),
        "prism" => "Призма".to_owned(),
        "rhythm" => "Ритм".to_owned(),
        "dynamic" => "Динамика".to_owned(),
        "slide" => "Волна".to_owned(),
        "slither" => "Змейка".to_owned(),
        "teleport" => "Телепорт".to_owned(),
        "wind" => "Ветер".to_owned(),
        "comet" => "Комета".to_owned(),
        "rain" => "Дождь".to_owned(),
        "firework" => "Фейерверк".to_owned(),
        "voltage" => "Молния".to_owned(),
        "flame" => "Пламя".to_owned(),
        "twilight" => "Сумерки".to_owned(),
        "fury" => "Ярость".to_owned(),
        "reactive" => "Отклик клика".to_owned(),
        "battery" => "Индикатор заряда".to_owned(),
        "chase" | "spectrum cycle chase" => "Бегущий огонь".to_owned(),
        "chase fade" | "spectrum cycle chase fade" => "Затухающий след".to_owned(),
        "spectrum cycle wave" | "wave propagation" => "Волна спектра".to_owned(),
        "wave propagation pause" => "Волна с паузой".to_owned(),
        "chase rainbow pulse" => "Радужный импульс".to_owned(),
        "random flicker" => "Случайное мерцание".to_owned(),
        "gentle transition" => "Мягкий переход".to_owned(),
        "red pulse" => "Красная пульсация".to_owned(),
        _ => raw.to_owned(),
    }
}

/// Direction of spatial 2D sweeps across components inside the PC case map.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum SpatialDirection {
    #[default]
    TopToBottom,
    LeftToRight,
    BottomToTop,
    RadialOut,
}

impl SpatialDirection {
    /// All spatial sweep directions paired with Russian labels.
    pub const ALL: [(Self, &str); 4] = [
        (Self::TopToBottom, "Сверху вниз"),
        (Self::LeftToRight, "Слева направо"),
        (Self::BottomToTop, "Снизу вверх"),
        (Self::RadialOut, "От центра"),
    ];
}

/// Logical hardware zones positioned on the interactive 2D PC case picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum CaseNodeKind {
    TopArgb,
    Motherboard,
    Ram,
    FrontArgb,
    Gpu,
    BottomArgb,
    Mouse,
}

impl CaseNodeKind {
    /// Stable slot order matching [`CaseLayout::atx_preset`].
    pub const ALL: [Self; 7] = [
        Self::TopArgb,
        Self::Motherboard,
        Self::Ram,
        Self::FrontArgb,
        Self::Gpu,
        Self::BottomArgb,
        Self::Mouse,
    ];

    /// Array index (`0..7`) for indexing per-device override tables.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::TopArgb => 0,
            Self::Motherboard => 1,
            Self::Ram => 2,
            Self::FrontArgb => 3,
            Self::Gpu => 4,
            Self::BottomArgb => 5,
            Self::Mouse => 6,
        }
    }

    /// Maps an ASUS Aura HID channel ID (`0..=2` ARGB, `4` Mainboard) to its logical zone.
    #[must_use]
    pub const fn from_aura_channel(channel_id: u8) -> Self {
        match channel_id {
            0 => Self::TopArgb,
            1 => Self::FrontArgb,
            2 => Self::BottomArgb,
            _ => Self::Motherboard,
        }
    }

    /// Default Russian component display name.
    #[must_use]
    pub const fn default_label(self) -> &'static str {
        match self {
            Self::TopArgb => "Верх ARGB #1",
            Self::Motherboard => "Плата B650E",
            Self::Ram => "ОЗУ DDR5 ×4",
            Self::FrontArgb => "Фронт ARGB #2",
            Self::Gpu => "RTX 4060 Ti",
            Self::BottomArgb => "Низ ARGB #3",
            Self::Mouse => "ROG Keris",
        }
    }
}

/// Synchronization mode for an individual component on the 2D PC layout.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum DeviceSyncMode {
    /// Follows global Aura Sync 2D spatial effect, color, and brightness.
    #[default]
    FollowSync,
    /// Runs an independent per-device effect, hue/saturation color, and brightness.
    Custom,
    /// Forces this component completely off (dark).
    Off,
}

/// Individual override settings for one [`CaseNodeKind`] device on the 2D PC layout.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DeviceOverride {
    pub mode: DeviceSyncMode,
    pub effect: UnifiedEffect,
    pub hue: u16,
    pub saturation: u8,
    pub brightness: u8,
}

impl Default for DeviceOverride {
    fn default() -> Self {
        Self {
            mode: DeviceSyncMode::FollowSync,
            effect: UnifiedEffect::Static,
            hue: 0,
            saturation: 100,
            brightness: 100,
        }
    }
}

impl DeviceOverride {
    /// Returns the unscaled RGB color derived from `hue` and `saturation`.
    #[must_use]
    pub fn color(&self) -> RgbColor {
        RgbColor::from_hsv(self.hue, self.saturation, 100)
    }

    /// Updates HSV color while preserving valid hue at zero saturation/brightness.
    pub fn set_from_hsv(&mut self, hue: u16, sat: u8, br: u8) {
        self.hue = hue % 360;
        self.saturation = sat.min(100);
        self.brightness = br.min(100);
    }
}

/// Fixed-size per-device configuration table indexed by [`CaseNodeKind`].
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct CaseOverrides {
    pub items: [DeviceOverride; 7],
}

impl CaseOverrides {
    /// Returns the override record for `kind`.
    #[must_use]
    pub fn get(&self, kind: CaseNodeKind) -> DeviceOverride {
        self.items[kind.index()]
    }

    /// Returns a mutable reference to the override record for `kind`.
    pub fn get_mut(&mut self, kind: CaseNodeKind) -> &mut DeviceOverride {
        &mut self.items[kind.index()]
    }

    /// Resolves effective `(effect, base_color, brightness_pct)` for `kind`.
    #[must_use]
    pub fn resolve_params(
        &self,
        kind: CaseNodeKind,
        global_effect: UnifiedEffect,
        global_color: RgbColor,
        global_brightness: u8,
    ) -> (UnifiedEffect, RgbColor, u8) {
        let ov = self.get(kind);
        match ov.mode {
            DeviceSyncMode::FollowSync => (global_effect, global_color, global_brightness.min(100)),
            DeviceSyncMode::Off => (UnifiedEffect::Off, RgbColor::new(0, 0, 0), 0),
            DeviceSyncMode::Custom => (ov.effect, ov.color(), ov.brightness.min(100)),
        }
    }

    /// Returns `true` if at least one component resolves to an animated effect.
    #[must_use]
    pub fn any_animated(&self, global_effect: UnifiedEffect, global_brightness: u8) -> bool {
        CaseNodeKind::ALL.into_iter().any(|kind| {
            let (eff, _, br) = self.resolve_params(kind, global_effect, RgbColor::new(255, 0, 0), global_brightness);
            br > 0 && !matches!(eff, UnifiedEffect::Static | UnifiedEffect::Off)
        })
    }
}

const fn default_case_node_label() -> &'static str {
    ""
}

/// Normalized 2D coordinate (`0.0..=1.0`) and strip span of one hardware component on the PC map.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct CaseNode {
    pub kind: CaseNodeKind,
    #[serde(skip, default = "default_case_node_label")]
    pub label: &'static str,
    pub x: f32,
    pub y: f32,
    pub span_x: f32,
    pub span_y: f32,
}

impl CaseNode {
    /// Returns the effective Russian label for this component.
    #[must_use]
    pub fn label(&self) -> &'static str {
        if !self.label.is_empty() {
            self.label
        } else {
            self.kind.default_label()
        }
    }
}

/// Complete draggable 2D component layout of the PC case + desk mouse.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct CaseLayout {
    pub nodes: [CaseNode; 7],
}

impl CaseLayout {
    /// Ensures all nodes have valid Russian label pointers after deserialization.
    pub fn ensure_labels(&mut self) {
        for node in &mut self.nodes {
            if node.label.is_empty() {
                node.label = node.kind.default_label();
            }
        }
    }
}

impl Default for CaseLayout {
    fn default() -> Self {
        Self::atx_preset()
    }
}

impl CaseLayout {
    /// Realistic ATX mid-tower PC layout (`ROG STRIX B650E-E`, `4x Kingston DDR5`, `Palit RTX 4060 Ti`, `3x ARGB`, `Keris`).
    #[must_use]
    pub const fn atx_preset() -> Self {
        Self {
            nodes: [
                CaseNode {
                    kind: CaseNodeKind::TopArgb,
                    label: "Верх ARGB #1",
                    x: 0.44,
                    y: 0.14,
                    span_x: 0.28,
                    span_y: 0.0,
                },
                CaseNode {
                    kind: CaseNodeKind::Motherboard,
                    label: "Плата B650E",
                    x: 0.28,
                    y: 0.43,
                    span_x: 0.10,
                    span_y: 0.16,
                },
                CaseNode {
                    kind: CaseNodeKind::Ram,
                    label: "ОЗУ DDR5 ×4",
                    x: 0.50,
                    y: 0.36,
                    span_x: 0.08,
                    span_y: 0.0,
                },
                CaseNode {
                    kind: CaseNodeKind::FrontArgb,
                    label: "Фронт ARGB #2",
                    x: 0.74,
                    y: 0.45,
                    span_x: 0.0,
                    span_y: 0.28,
                },
                CaseNode {
                    kind: CaseNodeKind::Gpu,
                    label: "RTX 4060 Ti",
                    x: 0.45,
                    y: 0.65,
                    span_x: 0.0,
                    span_y: 0.0,
                },
                CaseNode {
                    kind: CaseNodeKind::BottomArgb,
                    label: "Низ ARGB #3",
                    x: 0.44,
                    y: 0.87,
                    span_x: 0.28,
                    span_y: 0.0,
                },
                CaseNode {
                    kind: CaseNodeKind::Mouse,
                    label: "ROG Keris",
                    x: 0.90,
                    y: 0.84,
                    span_x: 0.0,
                    span_y: 0.0,
                },
            ],
        }
    }

    /// Returns node for `kind`.
    #[must_use]
    pub fn node(&self, kind: CaseNodeKind) -> CaseNode {
        self.nodes
            .iter()
            .copied()
            .find(|n| n.kind == kind)
            .unwrap_or(self.nodes[0])
    }

    /// Maps Aura channel ID (`0..=2` ARGB, `4` Mainboard) to its spatial node on the PC layout.
    #[must_use]
    pub fn node_for_aura_channel(&self, channel_id: u8) -> CaseNode {
        self.node(CaseNodeKind::from_aura_channel(channel_id))
    }
}

/// Maps `smoothness_pct` (`0..=100`) to animation frame interval (`90 ms`..`35 ms`, ~`11..28.5 Hz`).
#[must_use]
pub fn animation_frame_ms(smoothness_pct: u8) -> u64 {
    let s = u64::from(smoothness_pct.min(100));
    90u64.saturating_sub((s * 55) / 100)
}

/// Computes animation cycle duration in seconds from `effect` and `speed_pct` (`10..=100`).
#[must_use]
pub fn animation_cycle_secs(effect: UnifiedEffect, speed_pct: u8) -> f32 {
    let sp = f32::from(speed_pct.clamp(10, 100)) / 100.0;
    let base = match effect {
        UnifiedEffect::Flashing => 1.0,
        UnifiedEffect::Wind | UnifiedEffect::Voltage | UnifiedEffect::Teleport => 1.6,
        UnifiedEffect::Comet | UnifiedEffect::Rain | UnifiedEffect::Rhythm | UnifiedEffect::Slither => 2.2,
        UnifiedEffect::Slide | UnifiedEffect::Firework | UnifiedEffect::Flame | UnifiedEffect::Fury => 2.8,
        UnifiedEffect::Breathing | UnifiedEffect::ColorCycle | UnifiedEffect::Rainbow | UnifiedEffect::Prism | UnifiedEffect::Twilight | UnifiedEffect::Dynamic => 3.8,
        UnifiedEffect::Static | UnifiedEffect::Off => 1.0,
    };
    base / (0.2 + 2.0 * sp)
}

fn spatial_proj(dir: SpatialDirection, x: f32, y: f32) -> f32 {
    let cx = x.clamp(0.0, 1.0);
    let cy = y.clamp(0.0, 1.0);
    match dir {
        SpatialDirection::TopToBottom => cy,
        SpatialDirection::LeftToRight => cx,
        SpatialDirection::BottomToTop => 1.0 - cy,
        SpatialDirection::RadialOut => (((cx - 0.5).powi(2) + (cy - 0.5).powi(2)).sqrt() * 1.42).min(1.0),
    }
}

fn lerp_rgb(a: RgbColor, b: RgbColor, t: f32) -> RgbColor {
    let k = t.clamp(0.0, 1.0);
    RgbColor::new(
        (f32::from(a.r) * (1.0 - k) + f32::from(b.r) * k).round() as u8,
        (f32::from(a.g) * (1.0 - k) + f32::from(b.g) * k).round() as u8,
        (f32::from(a.b) * (1.0 - k) + f32::from(b.b) * k).round() as u8,
    )
}

fn clamp_brightness(raw: f32, floor: u8, target_brightness: u8) -> u8 {
    if target_brightness == 0 || !raw.is_finite() {
        return 0;
    }
    let min_b = floor.min(target_brightness);
    let max_f = f32::from(target_brightness);
    (raw.round().clamp(f32::from(min_b), max_f) as u8).clamp(min_b, target_brightness)
}

/// Evaluates the 2D lighting field `(color, brightness_pct, is_off, hue)` at PC case point `(x, y)`.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn eval_spatial_color(
    effect: UnifiedEffect,
    base_color: RgbColor,
    target_brightness: u8,
    phase: f32,
    smoothness_pct: u8,
    direction: SpatialDirection,
    x: f32,
    y: f32,
) -> (RgbColor, u8, bool, u16) {
    if target_brightness == 0 || effect == UnifiedEffect::Off {
        return (RgbColor::new(0, 0, 0), 0, true, 0);
    }
    let safe_phase = if phase.is_finite() { phase } else { 0.0 };
    let p = safe_phase.rem_euclid(1.0);
    let smooth_t = f32::from(smoothness_pct.min(100)) / 100.0;
    let proj = spatial_proj(direction, x, y);

    match effect {
        UnifiedEffect::Static => (base_color, target_brightness, false, 0),
        UnifiedEffect::Off => (RgbColor::new(0, 0, 0), 0, true, 0),
        UnifiedEffect::Breathing => {
            let tri = if p < 0.5 { p * 2.0 } else { (1.0 - p) * 2.0 };
            let eased = 0.5 - 0.5 * (tri * std::f32::consts::PI).cos();
            let raw = tri * (1.0 - smooth_t) + eased * smooth_t;
            let gamma = 1.0 + 0.75 * smooth_t;
            let shaped = if smoothness_pct < 15 {
                (raw * 10.0).round() / 10.0
            } else {
                raw.powf(gamma)
            };
            let br = clamp_brightness(
                f32::from(target_brightness) * (0.04 + 0.96 * shaped),
                1,
                target_brightness,
            );
            (base_color, br, false, 0)
        }
        UnifiedEffect::Flashing => {
            if smoothness_pct <= 25 {
                if p < 0.5 {
                    (base_color, target_brightness, false, 0)
                } else {
                    (RgbColor::new(0, 0, 0), 0, true, 0)
                }
            } else {
                let edge = 0.08 + 0.16 * smooth_t;
                let env = if p < edge {
                    p / edge
                } else if p < 0.5 - edge {
                    1.0
                } else if p < 0.5 {
                    (0.5 - p) / edge
                } else {
                    0.0
                };
                if env <= 0.02 {
                    (RgbColor::new(0, 0, 0), 0, true, 0)
                } else {
                    let br = clamp_brightness(
                        f32::from(target_brightness) * env,
                        1,
                        target_brightness,
                    );
                    (base_color, br, false, 0)
                }
            }
        }
        UnifiedEffect::ColorCycle => {
            let deg = p * 360.0;
            let q = if smoothness_pct < 35 {
                let steps = 12.0 + 12.0 * (smooth_t / 0.35);
                ((deg / 360.0) * steps).floor() * (360.0 / steps)
            } else {
                deg
            };
            let hue = (q.round() as u16) % 360;
            (RgbColor::from_hsv(hue, 100, 100), target_brightness, false, hue)
        }
        UnifiedEffect::Rainbow => {
            let hue = ((p * 360.0 + proj * 240.0).round() as u16) % 360;
            (RgbColor::from_hsv(hue, 100, 100), target_brightness, false, hue)
        }
        UnifiedEffect::Prism => {
            let hue = ((p * 360.0 + x * 180.0 + y * 150.0).round() as u16) % 360;
            let shimmer = 0.72 + 0.28 * (2.0 * std::f32::consts::PI * (p * 2.0 - x + y)).sin();
            let br = clamp_brightness(
                f32::from(target_brightness) * shimmer,
                8,
                target_brightness,
            );
            (RgbColor::from_hsv(hue, 92, 100), br, false, hue)
        }
        UnifiedEffect::Slide => {
            let wave = 0.5 + 0.5 * (2.0 * std::f32::consts::PI * (p - proj)).cos();
            let shaped = wave.powf(1.2 + 0.8 * smooth_t);
            let br = clamp_brightness(
                f32::from(target_brightness) * (0.08 + 0.92 * shaped),
                2,
                target_brightness,
            );
            (base_color, br, false, 0)
        }
        UnifiedEffect::Wind => {
            let d = (p * 1.4 - proj).rem_euclid(1.0);
            let gust = if d < 0.38 { (1.0 - d / 0.38).powf(1.6) } else { 0.05 };
            let br = clamp_brightness(
                f32::from(target_brightness) * gust,
                2,
                target_brightness,
            );
            (base_color, br, false, 0)
        }
        UnifiedEffect::Comet => {
            let d = (p - proj).rem_euclid(1.0);
            if d < 0.08 {
                let core = lerp_rgb(base_color, RgbColor::new(255, 255, 255), 0.75 * (1.0 - d / 0.08));
                (core, target_brightness, false, 0)
            } else if d < 0.45 {
                let tail = (1.0 - (d - 0.08) / 0.37).powf(2.0);
                let br = clamp_brightness(
                    f32::from(target_brightness) * (0.04 + 0.96 * tail),
                    1,
                    target_brightness,
                );
                (base_color, br, false, 0)
            } else {
                let br = clamp_brightness(f32::from(target_brightness) * 0.04, 1, target_brightness);
                (base_color, br, false, 0)
            }
        }
        UnifiedEffect::Rain => {
            let col_shift = ((x * 5.0).floor() * 0.31).rem_euclid(1.0);
            let drop_p = (p + col_shift).rem_euclid(1.0);
            let d = (drop_p - y).rem_euclid(1.0);
            let drop_col = if base_color == RgbColor::new(255, 0, 0) {
                RgbColor::new(0, 195, 255)
            } else {
                base_color
            };
            let intensity = if d < 0.28 { (1.0 - d / 0.28).powf(1.8) } else { 0.06 };
            let br = clamp_brightness(
                f32::from(target_brightness) * intensity,
                2,
                target_brightness,
            );
            (drop_col, br, false, 0)
        }
        UnifiedEffect::Firework => {
            let r = (((x - 0.48).powi(2) + (y - 0.48).powi(2)).sqrt() * 1.45).min(1.0);
            let diff = (p * 1.15 - r).abs();
            let ring = (1.0 - (diff / 0.22).min(1.0)).powf(1.7);
            let hue = ((p * 180.0 + r * 140.0).round() as u16) % 360;
            let col = lerp_rgb(base_color, RgbColor::from_hsv(hue, 100, 100), 0.7);
            let br = clamp_brightness(
                f32::from(target_brightness) * (0.05 + 0.95 * ring),
                2,
                target_brightness,
            );
            (col, br, false, hue)
        }
        UnifiedEffect::Flame => {
            let flicker = 0.5 + 0.5 * (2.0 * std::f32::consts::PI * (p * 3.0 + x * 1.7 - y * 0.9)).sin();
            let height_heat = (1.15 - y * 0.75).clamp(0.15, 1.0);
            let energy = (height_heat * (0.55 + 0.45 * flicker)).clamp(0.1, 1.0);
            let flame_hue = (energy * 38.0).round() as u16; // deep red -> fiery orange -> bright amber
            let col = RgbColor::from_hsv(flame_hue, 100, 100);
            let br = clamp_brightness(
                f32::from(target_brightness) * energy,
                4,
                target_brightness,
            );
            (col, br, false, flame_hue)
        }
        UnifiedEffect::Twilight => {
            let drift = 0.5 + 0.5 * (2.0 * std::f32::consts::PI * (p + x * 0.6 + y * 0.4)).sin();
            let hue = (240.0 + drift * 95.0).round() as u16 % 360; // 240..335 indigo -> violet -> magenta
            let glow = 0.45 + 0.55 * (2.0 * std::f32::consts::PI * (p * 2.0 - proj)).cos().abs();
            let br = clamp_brightness(
                f32::from(target_brightness) * glow,
                5,
                target_brightness,
            );
            (RgbColor::from_hsv(hue, 95, 100), br, false, hue)
        }
        UnifiedEffect::Voltage => {
            let arc = (p * 2.0 - proj).rem_euclid(1.0);
            if arc < 0.10 {
                (RgbColor::new(190, 248, 255), target_brightness, false, 195)
            } else if arc < 0.25 {
                let decay = 1.0 - (arc - 0.10) / 0.15;
                let br = clamp_brightness(
                    f32::from(target_brightness) * (0.15 + 0.85 * decay),
                    4,
                    target_brightness,
                );
                (RgbColor::new(0, 210, 255), br, false, 195)
            } else {
                let idle = clamp_brightness(f32::from(target_brightness) * 0.12, 2, target_brightness);
                (RgbColor::new(0, 90, 200), idle, false, 215)
            }
        }
        UnifiedEffect::Rhythm => {
            let b1 = (-((p - 0.16) / 0.10).powi(2)).exp();
            let b2 = 0.75 * (-((p - 0.38) / 0.12).powi(2)).exp();
            let r = (((x - 0.45).powi(2) + (y - 0.5).powi(2)).sqrt() * 1.4).min(1.0);
            let beat = ((b1 + b2) * (1.0 - 0.35 * r)).clamp(0.06, 1.0);
            let br = clamp_brightness(
                f32::from(target_brightness) * beat,
                2,
                target_brightness,
            );
            (base_color, br, false, 0)
        }
        UnifiedEffect::Dynamic => {
            let hue = ((p * 360.0 + proj * 90.0).round() as u16) % 360;
            let pulse = 0.55 + 0.45 * (2.0 * std::f32::consts::PI * p * 2.0).sin().abs();
            let br = clamp_brightness(
                f32::from(target_brightness) * pulse,
                6,
                target_brightness,
            );
            (RgbColor::from_hsv(hue, 100, 100), br, false, hue)
        }
        UnifiedEffect::Slither => {
            let row = (y * 3.0).floor() as i32;
            let snake_pos = if row % 2 == 0 { x } else { 1.0 - x };
            let s_coord = ((row as f32).clamp(0.0, 2.0) + snake_pos) / 3.0;
            let d = (p - s_coord).rem_euclid(1.0);
            let head = if d < 0.25 { (1.0 - d / 0.25).powf(1.4) } else { 0.05 };
            let br = clamp_brightness(
                f32::from(target_brightness) * head,
                2,
                target_brightness,
            );
            let hue = ((p * 120.0 + s_coord * 180.0).round() as u16) % 360;
            let col = lerp_rgb(base_color, RgbColor::from_hsv(hue, 100, 100), 0.45);
            (col, br, false, hue)
        }
        UnifiedEffect::Teleport => {
            let slot = ((p * 6.0).floor() as usize) % 6;
            let local_p = (p * 6.0).fract();
            let targets = [(0.44, 0.14), (0.50, 0.36), (0.45, 0.65), (0.28, 0.43), (0.74, 0.45), (0.44, 0.87)];
            let (tx, ty) = targets[slot];
            let dist = ((x - tx).powi(2) + (y - ty).powi(2)).sqrt();
            let hit = (1.0 - (dist / 0.28).min(1.0)) * (1.0 - local_p * 0.55);
            let br = clamp_brightness(
                f32::from(target_brightness) * hit.max(0.05),
                2,
                target_brightness,
            );
            (base_color, br, false, 0)
        }
        UnifiedEffect::Fury => {
            let diag = (x * 0.6 + y * 0.4).clamp(0.0, 1.0);
            let surge = (p * 1.6 - diag).rem_euclid(1.0);
            let e = if surge < 0.35 { (1.0 - surge / 0.35).powf(1.3) } else { 0.12 };
            let col = lerp_rgb(RgbColor::new(255, 0, 24), RgbColor::new(255, 165, 0), e);
            let br = clamp_brightness(
                f32::from(target_brightness) * e,
                4,
                target_brightness,
            );
            (col, br, false, 0)
        }
    }
}

/// Evaluates one unified frame at center `(0.5, 0.5)` for backwards compatibility & non-spatial tests.
#[must_use]
pub fn eval_effect_wave(
    effect: UnifiedEffect,
    base_color: RgbColor,
    target_brightness: u8,
    phase: f32,
    smoothness_pct: u8,
) -> (RgbColor, u8, bool, u16) {
    eval_spatial_color(
        effect,
        base_color,
        target_brightness,
        phase,
        smoothness_pct,
        SpatialDirection::TopToBottom,
        0.5,
        0.5,
    )
}

/// Decoded hardware descriptor of one Aura motherboard ARGB / RGB channel.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AuraChannelInfo {
    /// Direct HID channel ID (`0..=2` ARGB Gen2 headers, `4` Onboard + 12V RGB).
    pub channel_id: u8,
    /// Effect channel index in `0xEC 0x35` (`0..num_addressable` for ARGB on `AULA3-AR32`, `num_addressable` for Mainboard).
    pub effect_channel: u8,
    /// Starting bit/slot index in `0xEC 0x36` mask & color table (`0` Mainboard, `mb_leds + i` ARGB).
    pub effect_start_led: u8,
    /// Number of LED slots in `0xEC 0x36` for this channel (`mb_leds` Mainboard, `1` per ARGB header).
    pub effect_led_count: u8,
    /// Human-readable Russian channel name.
    pub name: String,
    /// Active/configured LED count (ARGB header strip length or onboard zones).
    pub led_count: u16,
    /// Maximum supported LEDs on this channel.
    pub max_leds: u16,
}

/// Parsed configuration from ASUS Aura USB Motherboard (`0B05:19AF`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AuraBoardState {
    /// True if `0B05:19AF` was detected on USB HID.
    pub connected: bool,
    /// Firmware string reported by `0xEC 0x82` (e.g. `AULA3-AR32-0304`).
    pub firmware: String,
    /// Detected motherboard & ARGB channels.
    pub channels: Vec<AuraChannelInfo>,
    /// Optional status/error message.
    pub error: Option<String>,
}

/// Snapshot of ROG Keris Wireless AimPoint mouse telemetry & lighting.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KerisState {
    /// True if mouse responded over RF/USB-C.
    pub ready: bool,
    /// `USB-C` or `2.4 GHz RF`.
    pub transport: String,
    /// Battery charge percentage (`0..=100`).
    pub battery: u8,
    /// Current active color.
    pub color: RgbColor,
    /// Current brightness percentage (`0..=100`).
    pub brightness: u8,
    /// Optional sleeping/disconnected message.
    pub error: Option<String>,
}

/// OpenRGB device category mirroring OpenRGB `device_type`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OrgbDeviceKind {
    Motherboard,
    Dram,
    Gpu,
    Cooler,
    LedStrip,
    Keyboard,
    Mouse,
    Headset,
    Other(i32),
}

impl OrgbDeviceKind {
    /// Converts raw `i32` from OpenRGB SDK data stream.
    #[must_use]
    pub const fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Motherboard,
            1 => Self::Dram,
            2 => Self::Gpu,
            3 => Self::Cooler,
            4 => Self::LedStrip,
            5 => Self::Keyboard,
            6 => Self::Mouse,
            8 => Self::Headset,
            other => Self::Other(other),
        }
    }

    /// Russian UI category badge label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Motherboard => "Материнская плата",
            Self::Dram => "Оперативная память",
            Self::Gpu => "Видеокарта",
            Self::Cooler => "Охлаждение",
            Self::LedStrip => "Лента / Хаб ARGB",
            Self::Keyboard => "Клавиатура",
            Self::Mouse => "Мышь",
            Self::Headset => "Гарнитура",
            Self::Other(_) => "Устройство",
        }
    }
}

/// Lighting mode exposed by an OpenRGB controller.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OrgbMode {
    pub name: String,
    pub value: i32,
    pub flags: u32,
    pub speed_min: u32,
    pub speed_max: u32,
    pub brightness_min: u32,
    pub brightness_max: u32,
    pub colors_min: u32,
    pub colors_max: u32,
    pub speed: u32,
    pub brightness: u32,
    pub direction: u32,
    pub color_mode: u32,
    pub colors: Vec<RgbColor>,
}

/// Zone exposed by an OpenRGB controller.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OrgbZone {
    pub name: String,
    pub zone_type: i32,
    pub leds_min: u32,
    pub leds_max: u32,
    pub leds_count: u32,
}

/// Full controller entry discovered from OpenRGB SDK (`127.0.0.1:6742`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OrgbDevice {
    pub index: u32,
    pub kind: OrgbDeviceKind,
    pub name: String,
    pub vendor: String,
    pub description: String,
    pub active_mode: i32,
    pub modes: Vec<OrgbMode>,
    pub zones: Vec<OrgbZone>,
    pub led_count: usize,
    pub current_color: RgbColor,
}

/// Native NVIDIA Illumination (`nvapi64.dll`) state for discrete GPUs (e.g. Palit RTX 4060 Ti).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GpuIllumState {
    pub ready: bool,
    pub name: String,
    pub zone_count: u32,
    pub color: RgbColor,
    pub brightness: u8,
    pub error: Option<String>,
}

/// System diagnostic snapshot (detected hardware + LightingService + OpenRGB Server).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SystemSnapshot {
    pub motherboard_name: String,
    pub gpu_name: String,
    pub ram_summary: String,
    pub lighting_service_running: bool,
    pub openrgb_exe_path: Option<String>,
    pub openrgb_connected: bool,
    pub openrgb_error: Option<String>,
}
