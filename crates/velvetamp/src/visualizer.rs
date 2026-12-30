use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};
use velvetamp_core::AudioLevels;

use crate::theme::ThemePalette;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VisualizerMode {
    #[default]
    Spectrum,
    Mirror,
    Oscilloscope,
    Dual,
}

impl VisualizerMode {
    pub fn id_str(self) -> &'static str {
        match self {
            Self::Spectrum => "spectrum",
            Self::Mirror => "mirror",
            Self::Oscilloscope => "scope",
            Self::Dual => "dual",
        }
    }

    pub fn from_id_str(s: &str) -> Self {
        match s {
            "mirror" => Self::Mirror,
            "scope" => Self::Oscilloscope,
            "dual" => Self::Dual,
            _ => Self::Spectrum,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Spectrum => "FFT",
            Self::Mirror => "MIRROR",
            Self::Oscilloscope => "SCOPE",
            Self::Dual => "DUAL",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::Spectrum => Self::Mirror,
            Self::Mirror => Self::Oscilloscope,
            Self::Oscilloscope => Self::Dual,
            Self::Dual => Self::Spectrum,
        }
    }
}

/// Renders the interactive visualizer and returns `true` if the user clicked it to cycle modes.
pub fn draw_visualizer(
    ui: &mut egui::Ui,
    levels: &AudioLevels,
    mode: VisualizerMode,
    palette: ThemePalette,
) -> bool {
    let desired = Vec2::new(ui.available_width(), 92.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, CornerRadius::same(8), palette.bg_vis);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, palette.border_subtle),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink2(vec2(8.0, 8.0));
    let main_h = inner.height() - 14.0;
    let main_rect = Rect::from_min_size(inner.min, vec2(inner.width(), main_h));

    // Subtle horizontal grid lines
    let grid_color = Color32::from_rgba_unmultiplied(
        palette.border_subtle.r(),
        palette.border_subtle.g(),
        palette.border_subtle.b(),
        45,
    );
    for frac in [0.25_f32, 0.5, 0.75] {
        let y = main_rect.top() + main_rect.height() * frac;
        painter.line_segment(
            [pos2(main_rect.left(), y), pos2(main_rect.right(), y)],
            Stroke::new(1.0_f32, grid_color),
        );
    }

    match mode {
        VisualizerMode::Spectrum => draw_spectrum_bars(&painter, main_rect, levels, palette, false),
        VisualizerMode::Mirror => draw_mirror_bars(&painter, main_rect, levels, palette),
        VisualizerMode::Oscilloscope => draw_oscilloscope(&painter, main_rect, levels, palette),
        VisualizerMode::Dual => {
            draw_spectrum_bars(&painter, main_rect, levels, palette, true);
            draw_oscilloscope(&painter, main_rect, levels, palette);
        }
    }

    // Subtle mode badge in top-right corner
    painter.text(
        pos2(main_rect.right() - 2.0, main_rect.top() + 1.0),
        egui::Align2::RIGHT_TOP,
        mode.label(),
        FontId::monospace(9.0),
        palette.text_muted,
    );

    // Stereo L/R VU meters with peak-hold ticks at bottom
    let vu_y = inner.bottom() - 8.0;
    let half_w = (inner.width() - 8.0) * 0.5;
    draw_vu_bar(
        &painter,
        Rect::from_min_size(pos2(inner.left(), vu_y), vec2(half_w, 6.0)),
        levels.left,
        levels.left_peak,
        palette,
    );
    draw_vu_bar(
        &painter,
        Rect::from_min_size(pos2(inner.left() + half_w + 8.0, vu_y), vec2(half_w, 6.0)),
        levels.right,
        levels.right_peak,
        palette,
    );

    resp.on_hover_text("Click to cycle visualizer mode (V)").clicked()
}

fn draw_spectrum_bars(
    painter: &egui::Painter,
    rect: Rect,
    levels: &AudioLevels,
    palette: ThemePalette,
    dimmed: bool,
) {
    let bars = levels.bands.len();
    let gap = 3.5;
    let bar_w = ((rect.width() - gap * (bars as f32 - 1.0)) / bars as f32).max(2.0);

    for i in 0..bars {
        let val = levels.bands[i].clamp(0.0, 1.0);
        let peak = levels.peak_bands[i].clamp(0.0, 1.0);
        let h = (val * rect.height()).max(2.0);
        let x = rect.left() + i as f32 * (bar_w + gap);
        let bar_rect = Rect::from_min_max(pos2(x, rect.bottom() - h), pos2(x + bar_w, rect.bottom()));

        let mut col = palette.spectrum_color(val);
        if dimmed {
            col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 140);
        }
        painter.rect_filled(bar_rect, CornerRadius::same(2), col);

        // Peak-hold cap
        if peak > 0.04 {
            let peak_y = (rect.bottom() - peak * rect.height()).clamp(rect.top(), rect.bottom() - 2.0);
            let cap = Rect::from_min_size(pos2(x, peak_y), vec2(bar_w, 2.0));
            painter.rect_filled(cap, CornerRadius::same(1), palette.accent_secondary);
        }
    }
}

fn draw_mirror_bars(
    painter: &egui::Painter,
    rect: Rect,
    levels: &AudioLevels,
    palette: ThemePalette,
) {
    let bars = levels.bands.len();
    let gap = 3.5;
    let bar_w = ((rect.width() - gap * (bars as f32 - 1.0)) / bars as f32).max(2.0);
    let mid_y = rect.center().y;
    let half_h = rect.height() * 0.48;

    for i in 0..bars {
        let val = levels.bands[i].clamp(0.0, 1.0);
        let h = (val * half_h).max(2.0);
        let x = rect.left() + i as f32 * (bar_w + gap);
        let bar_rect = Rect::from_min_max(pos2(x, mid_y - h), pos2(x + bar_w, mid_y + h));
        painter.rect_filled(bar_rect, CornerRadius::same(2), palette.spectrum_color(val));
    }
}

fn draw_oscilloscope(
    painter: &egui::Painter,
    rect: Rect,
    levels: &AudioLevels,
    palette: ThemePalette,
) {
    let n = levels.waveform.len();
    if n < 2 {
        return;
    }
    let mid_y = rect.center().y;
    let amp = rect.height() * 0.44;
    let mut points: Vec<Pos2> = Vec::with_capacity(n);
    for (i, &sample) in levels.waveform.iter().enumerate() {
        let t = i as f32 / (n - 1) as f32;
        let x = rect.left() + t * rect.width();
        let y = (mid_y - sample.clamp(-1.0, 1.0) * amp).clamp(rect.top(), rect.bottom());
        points.push(pos2(x, y));
    }
    painter.add(egui::Shape::line(
        points,
        Stroke::new(1.8_f32, palette.accent_secondary),
    ));
}

fn draw_vu_bar(
    painter: &egui::Painter,
    rect: Rect,
    level: f32,
    peak: f32,
    palette: ThemePalette,
) {
    painter.rect_filled(rect, CornerRadius::same(3), palette.bg_elevated);
    let clamped = level.clamp(0.0, 1.0);
    if clamped > 0.01 {
        let fill = Rect::from_min_size(rect.min, vec2(rect.width() * clamped, rect.height()));
        painter.rect_filled(fill, CornerRadius::same(3), palette.spectrum_color(clamped));
    }
    let peak_clamped = peak.clamp(0.0, 1.0);
    if peak_clamped > 0.03 {
        let px = rect.left() + rect.width() * peak_clamped - 2.0;
        let tick = Rect::from_min_size(
            pos2(px.clamp(rect.left(), rect.right() - 2.0), rect.top()),
            vec2(2.0, rect.height()),
        );
        painter.rect_filled(tick, CornerRadius::same(1), palette.accent_secondary);
    }
}
