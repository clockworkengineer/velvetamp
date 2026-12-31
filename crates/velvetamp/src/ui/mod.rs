pub mod deck;
pub mod eq;
pub mod library;
pub mod modals;
pub mod playlist;

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, TextureHandle, Vec2};
use velvetamp_core::PlaybackState;

use crate::theme::ThemePalette;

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
