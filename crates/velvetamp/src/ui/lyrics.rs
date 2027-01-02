use std::path::Path;
use std::time::Duration;

use eframe::egui::{self, Align, Layout, RichText, ScrollArea, Sense};
use velvetamp_audio::load_lyrics_for_track;
use velvetamp_core::{Lyrics, TrackId, format_duration};

use crate::theme::ThemePalette;
use crate::ui::card_frame;

/// Lazily loads and caches parsed `.lrc` / embedded lyrics per `TrackId` (SRP).
#[derive(Default)]
pub struct LyricsCache {
    cached_track_id: Option<TrackId>,
    lyrics: Option<Lyrics>,
}

impl LyricsCache {
    pub fn lyrics(&self) -> Option<&Lyrics> {
        self.lyrics.as_ref()
    }

    pub fn sync_for_track(&mut self, current: Option<(TrackId, &Path)>) {
        match current {
            None => {
                self.cached_track_id = None;
                self.lyrics = None;
            }
            Some((id, path)) if self.cached_track_id != Some(id) => {
                self.cached_track_id = Some(id);
                self.lyrics = load_lyrics_for_track(path);
            }
            _ => {}
        }
    }
}

/// Renders the synchronized / unsynced lyrics panel.
/// Returns `Some(Duration)` if the user clicks a timestamped lyric line to seek to it.
pub fn render_lyrics_panel(
    ui: &mut egui::Ui,
    lyrics: Option<&Lyrics>,
    position: Duration,
    show_lyrics: &mut bool,
    p: ThemePalette,
) -> Option<Duration> {
    let mut seek_target = None;

    card_frame(p, 12).show(ui, |ui| {
        ui.horizontal(|ui| {
            let mode_badge = match lyrics {
                Some(l) if l.synced => "SYNCED .LRC",
                Some(_) => "UNSYNCED",
                None => "NO LYRICS",
            };
            ui.label(
                RichText::new(format!("LYRICS  •  {mode_badge}"))
                    .strong()
                    .size(11.5)
                    .color(p.accent_secondary),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("✕").clicked() {
                    *show_lyrics = false;
                }
            });
        });

        ui.add_space(6.0);

        let Some(lyrics) = lyrics else {
            ui.label(
                RichText::new(
                    "No lyrics found for this track.\nPlace a matching .lrc file beside the audio file or embed Lyrics tags.",
                )
                .size(12.0)
                .color(p.text_muted),
            );
            return;
        };

        let active_idx = lyrics.active_line_index(position);

        ScrollArea::vertical()
            .id_salt("velvetamp_lyrics_scroll")
            .max_height(150.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, line) in lyrics.lines.iter().enumerate() {
                    let is_active = active_idx == Some(i);
                    let display = if line.text.is_empty() { "♪" } else { &line.text };
                    let text = if is_active {
                        RichText::new(display)
                            .strong()
                            .size(14.5)
                            .color(p.accent_secondary)
                    } else {
                        RichText::new(display).size(12.5).color(p.text_muted)
                    };

                    let resp = ui.horizontal(|ui| {
                        if let Some(ts) = line.timestamp {
                            ui.label(
                                RichText::new(format_duration(ts))
                                    .monospace()
                                    .size(10.0)
                                    .color(p.text_muted),
                            );
                        }
                        ui.add(egui::Label::new(text).sense(Sense::click()))
                    });

                    if is_active {
                        resp.response.scroll_to_me(Some(Align::Center));
                    }
                    if resp.inner.clicked()
                        && let Some(ts) = line.timestamp
                    {
                        seek_target = Some(ts);
                    }
                }
            });
    });

    seek_target
}
