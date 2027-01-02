pub mod cover;
pub mod deck;
pub mod eq;
pub mod library;
pub mod lyrics;
pub mod modals;
pub mod playlist;
pub mod waveform;

use std::time::Duration;

use eframe::egui::{
    self, Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, TextureHandle, Vec2,
};
use velvetamp_core::{PlaybackState, format_duration};

use crate::theme::ThemePalette;

/// Standard surface card container used by deck, EQ drawer, playlist, and library panels.
pub fn card_frame(p: ThemePalette, margin: i8) -> Frame {
    Frame::new()
        .fill(p.bg_surface)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(margin))
}

/// Top status banner container used by error, scan progress, and toast banners.
pub fn banner_frame(fill: Color32, stroke_color: Color32, pad_x: i8, pad_y: i8) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke_color))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(pad_x, pad_y))
}

/// Alternating/highlighted list row container used in Playlist and Library lists.
pub fn list_row_frame(highlighted: bool, index: usize, pad_x: i8, pad_y: i8, p: ThemePalette) -> Frame {
    let bg = if highlighted {
        p.bg_row_active
    } else if index.is_multiple_of(2) {
        p.bg_surface
    } else {
        p.bg_row_alt
    };
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(pad_x, pad_y))
}

/// Returns active/inactive button fill color from the current theme palette.
#[inline]
pub fn toggle_fill(active: bool, p: ThemePalette) -> Color32 {
    if active {
        p.accent_primary
    } else {
        p.bg_elevated
    }
}

/// Clickable favorite star button (`★` / `☆`); returns `true` when clicked.
pub fn favorite_star_button(ui: &mut egui::Ui, is_favorite: bool, size: f32, p: ThemePalette) -> bool {
    let (star, color) = if is_favorite {
        ("★", p.accent_secondary)
    } else {
        ("☆", p.text_muted)
    };
    ui.add(egui::Label::new(RichText::new(star).size(size).color(color)).sense(Sense::click()))
        .on_hover_text("Toggle Favorite")
        .clicked()
}

/// Formats `"1 track"` / `"N tracks"` + total duration.
pub fn format_track_summary(count: usize, total: Duration) -> String {
    format!(
        "{count} {}  •  {}",
        if count == 1 { "track" } else { "tracks" },
        format_duration(total)
    )
}

pub fn badge(ui: &mut egui::Ui, label: &str, fill: Color32) {
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .monospace()
                    .strong()
                    .size(10.0)
                    .color(Color32::WHITE),
            );
        });
}

pub fn draw_cover_art(
    ui: &mut egui::Ui,
    texture: Option<&TextureHandle>,
    state: PlaybackState,
    p: ThemePalette,
) {
    let size = Vec2::splat(82.0);
    if let Some(tex) = texture {
        ui.add(egui::Image::new((tex.id(), size)).corner_radius(CornerRadius::same(8)));
        return;
    }

    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(8), p.bg_vis);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, p.border_subtle),
        egui::StrokeKind::Inside,
    );

    let center = rect.center();
    painter.circle_filled(center, 31.0, p.bg_elevated);
    painter.circle_stroke(center, 31.0, Stroke::new(1.2_f32, p.border_subtle));
    painter.circle_stroke(center, 22.0, Stroke::new(0.8_f32, p.border_subtle));
    let label_color = if state == PlaybackState::Playing {
        p.accent_primary
    } else {
        p.accent_low
    };
    painter.circle_filled(center, 11.0, label_color);
    painter.circle_filled(center, 3.0, p.bg_vis);
}

pub fn info_row(ui: &mut egui::Ui, label: &str, value: &str, p: ThemePalette) {
    ui.label(RichText::new(label).strong().color(p.text_muted));
    ui.label(RichText::new(value).color(p.text_primary));
    ui.end_row();
}

pub fn channel_label(ch: u8) -> &'static str {
    match ch {
        1 => "MONO",
        2 => "STEREO",
        6 => "5.1 CH",
        8 => "7.1 CH",
        _ => "MULTI",
    }
}
