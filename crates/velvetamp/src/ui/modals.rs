use eframe::egui::{self, RichText};
use velvetamp_core::format_file_size;

use crate::app::VelvetAmpApp;
use crate::theme::ThemePalette;
use crate::ui::info_row;

impl VelvetAmpApp {
    pub(crate) fn render_modals(&mut self, ctx: &egui::Context, p: ThemePalette) {
        if let Some(idx) = self.inspector_track_idx {
            let mut open = true;
            if let Some(track) = self.controller.playlist().get(idx).cloned() {
                egui::Window::new("Track Technical Info")
                    .open(&mut open)
                    .resizable(false)
                    .collapsible(false)
                    .default_width(420.0)
                    .show(ctx, |ui| {
                        egui::Grid::new("track_info_grid")
                            .num_columns(2)
                            .spacing([14.0, 6.0])
                            .show(ui, |ui| {
                                info_row(ui, "Title", &track.display_title(), p);
                                info_row(ui, "Artist", track.display_artist(), p);
                                info_row(ui, "Album", track.display_album(), p);
                                info_row(ui, "Genre", track.display_genre(), p);
                                if let Some(y) = track.metadata.year {
                                    info_row(ui, "Year", &y.to_string(), p);
                                }
                                if let Some(n) = track.metadata.track_number {
                                    info_row(ui, "Track #", &n.to_string(), p);
                                }
                                info_row(ui, "Format", track.format.label(), p);
                                info_row(ui, "Duration", &track.formatted_duration(), p);
                                if let Some(br) = track.metadata.bitrate_kbps {
                                    info_row(ui, "Bitrate", &format!("{br} kbps"), p);
                                }
                                if let Some(sr) = track.metadata.sample_rate_hz {
                                    info_row(
                                        ui,
                                        "Sample Rate",
                                        &format!("{sr} Hz ({:.1} kHz)", sr as f32 / 1000.0),
                                        p,
                                    );
                                }
                                if let Some(ch) = track.metadata.channels {
                                    info_row(ui, "Channels", &ch.to_string(), p);
                                }
                                if let Some(sz) = track.metadata.file_size_bytes {
                                    info_row(ui, "File Size", &format_file_size(sz), p);
                                }
                                info_row(
                                    ui,
                                    "Embedded Art",
                                    if track.metadata.has_cover_art {
                                        "Yes"
                                    } else {
                                        "None"
                                    },
                                    p,
                                );
                                if let Some(comment) = track.metadata.comment.as_deref()
                                    && !comment.trim().is_empty()
                                {
                                    info_row(ui, "Comment", comment.trim(), p);
                                }
                                info_row(ui, "File Path", &track.path.to_string_lossy(), p);
                            });
                    });
            } else {
                open = false;
            }
            if !open {
                self.inspector_track_idx = None;
            }
        }

        if self.show_shortcuts_modal {
            let mut open = true;
            egui::Window::new("VelvetAmp Keyboard Shortcuts")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .default_width(340.0)
                .show(ctx, |ui| {
                    egui::Grid::new("shortcuts_grid")
                        .num_columns(2)
                        .spacing([18.0, 5.0])
                        .show(ui, |ui| {
                            for (key, desc) in [
                                ("Space", "Play / Pause"),
                                ("Left / Right", "Seek -5s / +5s (Shift: ±15s)"),
                                ("Up / Down", "Volume +5% / -5%"),
                                ("N / P", "Next / Previous Track"),
                                ("M", "Mute / Unmute"),
                                ("S", "Toggle Shuffle"),
                                ("R", "Cycle Repeat (Off / All / One)"),
                                ("A", "Cycle A-B Section Loop"),
                                ("E", "Toggle 10-Band EQ & FX Drawer"),
                                ("V", "Cycle Visualizer Mode"),
                                ("T", "Cycle Color Theme"),
                                ("C", "Toggle Mini / Full Window"),
                                ("L", "Toggle Persistent Music Library"),
                                ("Backspace / Alt+Left", "Go Back in Library"),
                                ("F", "Focus Search Filter"),
                                ("I", "Inspect Current Track Info"),
                                ("?", "Toggle This Help Window"),
                            ] {
                                ui.label(
                                    RichText::new(key)
                                        .monospace()
                                        .strong()
                                        .color(p.accent_secondary),
                                );
                                ui.label(RichText::new(desc).color(p.text_primary));
                                ui.end_row();
                            }
                        });
                });
            if !open {
                self.show_shortcuts_modal = false;
            }
        }
    }
}
