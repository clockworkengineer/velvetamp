use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeId {
    #[default]
    VelvetMidnight,
    ClassicWinamp,
    ObsidianGold,
    CyberSynth,
    NordicFrost,
    EmberVinyl,
    EmeraldStudio,
    AlabasterLight,
}

impl ThemeId {
    pub const ALL: &'static [Self] = &[
        Self::VelvetMidnight,
        Self::ClassicWinamp,
        Self::ObsidianGold,
        Self::CyberSynth,
        Self::NordicFrost,
        Self::EmberVinyl,
        Self::EmeraldStudio,
        Self::AlabasterLight,
    ];

    pub fn id_str(self) -> &'static str {
        match self {
            Self::VelvetMidnight => "velvet",
            Self::ClassicWinamp => "winamp",
            Self::ObsidianGold => "obsidian",
            Self::CyberSynth => "cyber",
            Self::NordicFrost => "nordic",
            Self::EmberVinyl => "ember",
            Self::EmeraldStudio => "emerald",
            Self::AlabasterLight => "alabaster",
        }
    }

    pub fn from_id_str(s: &str) -> Self {
        match s {
            "winamp" => Self::ClassicWinamp,
            "obsidian" => Self::ObsidianGold,
            "cyber" => Self::CyberSynth,
            "nordic" => Self::NordicFrost,
            "ember" => Self::EmberVinyl,
            "emerald" => Self::EmeraldStudio,
            "alabaster" => Self::AlabasterLight,
            _ => Self::VelvetMidnight,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::VelvetMidnight => "Velvet Midnight",
            Self::ClassicWinamp => "Classic Winamp",
            Self::ObsidianGold => "Obsidian Gold",
            Self::CyberSynth => "Cyber Synth",
            Self::NordicFrost => "Nordic Frost",
            Self::EmberVinyl => "Ember Vinyl",
            Self::EmeraldStudio => "Emerald Studio",
            Self::AlabasterLight => "Alabaster Light",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::VelvetMidnight => Self::ClassicWinamp,
            Self::ClassicWinamp => Self::ObsidianGold,
            Self::ObsidianGold => Self::CyberSynth,
            Self::CyberSynth => Self::NordicFrost,
            Self::NordicFrost => Self::EmberVinyl,
            Self::EmberVinyl => Self::EmeraldStudio,
            Self::EmeraldStudio => Self::AlabasterLight,
            Self::AlabasterLight => Self::VelvetMidnight,
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            Self::VelvetMidnight => ThemePalette {
                is_light: false,
                bg_deep: Color32::from_rgb(16, 13, 24),
                bg_surface: Color32::from_rgb(26, 21, 38),
                bg_elevated: Color32::from_rgb(38, 31, 56),
                bg_row_alt: Color32::from_rgb(31, 25, 45),
                bg_row_active: Color32::from_rgb(56, 36, 68),
                bg_vis: Color32::from_rgb(13, 10, 20),
                border_subtle: Color32::from_rgb(56, 46, 78),
                accent_primary: Color32::from_rgb(224, 79, 123),
                accent_secondary: Color32::from_rgb(242, 184, 75),
                accent_low: Color32::from_rgb(150, 92, 224),
                text_primary: Color32::from_rgb(244, 241, 248),
                text_muted: Color32::from_rgb(158, 149, 179),
                error_bg: Color32::from_rgb(92, 28, 42),
            },
            Self::ClassicWinamp => ThemePalette {
                is_light: false,
                bg_deep: Color32::from_rgb(18, 20, 24),
                bg_surface: Color32::from_rgb(28, 31, 37),
                bg_elevated: Color32::from_rgb(42, 46, 56),
                bg_row_alt: Color32::from_rgb(33, 36, 44),
                bg_row_active: Color32::from_rgb(32, 62, 46),
                bg_vis: Color32::from_rgb(8, 12, 10),
                border_subtle: Color32::from_rgb(66, 72, 86),
                accent_primary: Color32::from_rgb(42, 186, 98),
                accent_secondary: Color32::from_rgb(96, 255, 130),
                accent_low: Color32::from_rgb(32, 132, 210),
                text_primary: Color32::from_rgb(232, 244, 236),
                text_muted: Color32::from_rgb(142, 158, 150),
                error_bg: Color32::from_rgb(96, 30, 34),
            },
            Self::ObsidianGold => ThemePalette {
                is_light: false,
                bg_deep: Color32::from_rgb(11, 11, 13),
                bg_surface: Color32::from_rgb(20, 20, 24),
                bg_elevated: Color32::from_rgb(32, 32, 38),
                bg_row_alt: Color32::from_rgb(25, 25, 30),
                bg_row_active: Color32::from_rgb(54, 44, 24),
                bg_vis: Color32::from_rgb(8, 8, 10),
                border_subtle: Color32::from_rgb(54, 50, 42),
                accent_primary: Color32::from_rgb(212, 166, 74),
                accent_secondary: Color32::from_rgb(250, 218, 132),
                accent_low: Color32::from_rgb(122, 92, 44),
                text_primary: Color32::from_rgb(246, 242, 234),
                text_muted: Color32::from_rgb(156, 150, 138),
                error_bg: Color32::from_rgb(90, 28, 30),
            },
            Self::CyberSynth => ThemePalette {
                is_light: false,
                bg_deep: Color32::from_rgb(12, 10, 28),
                bg_surface: Color32::from_rgb(20, 17, 44),
                bg_elevated: Color32::from_rgb(32, 28, 68),
                bg_row_alt: Color32::from_rgb(25, 21, 54),
                bg_row_active: Color32::from_rgb(34, 48, 88),
                bg_vis: Color32::from_rgb(8, 7, 20),
                border_subtle: Color32::from_rgb(58, 52, 104),
                accent_primary: Color32::from_rgb(255, 56, 168),
                accent_secondary: Color32::from_rgb(56, 232, 255),
                accent_low: Color32::from_rgb(112, 74, 255),
                text_primary: Color32::from_rgb(238, 246, 255),
                text_muted: Color32::from_rgb(142, 154, 196),
                error_bg: Color32::from_rgb(96, 24, 52),
            },
            Self::NordicFrost => ThemePalette {
                is_light: false,
                bg_deep: Color32::from_rgb(17, 22, 31),
                bg_surface: Color32::from_rgb(26, 33, 46),
                bg_elevated: Color32::from_rgb(37, 47, 64),
                bg_row_alt: Color32::from_rgb(31, 39, 54),
                bg_row_active: Color32::from_rgb(36, 62, 86),
                bg_vis: Color32::from_rgb(12, 16, 24),
                border_subtle: Color32::from_rgb(58, 72, 94),
                accent_primary: Color32::from_rgb(94, 168, 232),
                accent_secondary: Color32::from_rgb(136, 226, 242),
                accent_low: Color32::from_rgb(76, 110, 178),
                text_primary: Color32::from_rgb(234, 241, 248),
                text_muted: Color32::from_rgb(144, 162, 184),
                error_bg: Color32::from_rgb(98, 34, 44),
            },
            Self::EmberVinyl => ThemePalette {
                is_light: false,
                bg_deep: Color32::from_rgb(22, 15, 12),
                bg_surface: Color32::from_rgb(34, 24, 19),
                bg_elevated: Color32::from_rgb(50, 36, 28),
                bg_row_alt: Color32::from_rgb(41, 29, 23),
                bg_row_active: Color32::from_rgb(74, 44, 26),
                bg_vis: Color32::from_rgb(16, 10, 8),
                border_subtle: Color32::from_rgb(78, 56, 44),
                accent_primary: Color32::from_rgb(232, 108, 48),
                accent_secondary: Color32::from_rgb(252, 196, 92),
                accent_low: Color32::from_rgb(164, 62, 36),
                text_primary: Color32::from_rgb(248, 238, 228),
                text_muted: Color32::from_rgb(178, 152, 136),
                error_bg: Color32::from_rgb(104, 30, 26),
            },
            Self::EmeraldStudio => ThemePalette {
                is_light: false,
                bg_deep: Color32::from_rgb(11, 20, 18),
                bg_surface: Color32::from_rgb(18, 32, 29),
                bg_elevated: Color32::from_rgb(28, 48, 43),
                bg_row_alt: Color32::from_rgb(23, 39, 35),
                bg_row_active: Color32::from_rgb(26, 68, 56),
                bg_vis: Color32::from_rgb(8, 15, 13),
                border_subtle: Color32::from_rgb(44, 74, 66),
                accent_primary: Color32::from_rgb(36, 196, 146),
                accent_secondary: Color32::from_rgb(138, 245, 202),
                accent_low: Color32::from_rgb(24, 128, 118),
                text_primary: Color32::from_rgb(232, 248, 242),
                text_muted: Color32::from_rgb(138, 174, 162),
                error_bg: Color32::from_rgb(96, 30, 38),
            },
            Self::AlabasterLight => ThemePalette {
                is_light: true,
                bg_deep: Color32::from_rgb(242, 240, 246),
                bg_surface: Color32::from_rgb(252, 251, 254),
                bg_elevated: Color32::from_rgb(232, 228, 240),
                bg_row_alt: Color32::from_rgb(245, 243, 249),
                bg_row_active: Color32::from_rgb(236, 214, 226),
                bg_vis: Color32::from_rgb(26, 22, 36),
                border_subtle: Color32::from_rgb(206, 200, 218),
                accent_primary: Color32::from_rgb(198, 48, 96),
                accent_secondary: Color32::from_rgb(196, 130, 24),
                accent_low: Color32::from_rgb(118, 72, 196),
                text_primary: Color32::from_rgb(28, 24, 38),
                text_muted: Color32::from_rgb(104, 96, 124),
                error_bg: Color32::from_rgb(176, 42, 62),
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_light: bool,
    pub bg_deep: Color32,
    pub bg_surface: Color32,
    pub bg_elevated: Color32,
    pub bg_row_alt: Color32,
    pub bg_row_active: Color32,
    pub bg_vis: Color32,
    pub border_subtle: Color32,
    pub accent_primary: Color32,
    pub accent_secondary: Color32,
    pub accent_low: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub error_bg: Color32,
}

impl ThemePalette {
    /// Interpolates a spectrum bar color from low accent through primary accent to secondary highlight.
    pub fn spectrum_color(self, intensity: f32) -> Color32 {
        let t = intensity.clamp(0.0, 1.0);
        if t < 0.55 {
            lerp_color(self.accent_low, self.accent_primary, t / 0.55)
        } else {
            lerp_color(self.accent_primary, self.accent_secondary, (t - 0.55) / 0.45)
        }
    }
}

pub fn apply_theme(ctx: &egui::Context, p: ThemePalette) {
    let mut visuals = if p.is_light {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    visuals.window_fill = p.bg_deep;
    visuals.panel_fill = p.bg_deep;
    visuals.extreme_bg_color = p.bg_vis;
    visuals.faint_bg_color = p.bg_surface;
    visuals.code_bg_color = p.bg_surface;

    visuals.widgets.noninteractive.bg_fill = p.bg_surface;
    visuals.widgets.noninteractive.weak_bg_fill = p.bg_surface;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(7);

    visuals.widgets.inactive.bg_fill = p.bg_elevated;
    visuals.widgets.inactive.weak_bg_fill = p.bg_elevated;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);

    let hover_bg = lerp_color(p.bg_elevated, p.accent_primary, 0.22);
    visuals.widgets.hovered.bg_fill = hover_bg;
    visuals.widgets.hovered.weak_bg_fill = hover_bg;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, p.text_primary);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);

    visuals.widgets.active.bg_fill = p.accent_primary;
    visuals.widgets.active.weak_bg_fill = p.accent_primary;
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent_secondary);
    visuals.widgets.active.corner_radius = CornerRadius::same(7);

    visuals.selection.bg_fill = p.accent_primary;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent_secondary);

    ctx.set_visuals(visuals);
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8;
    Color32::from_rgb(r, g, bl)
}
