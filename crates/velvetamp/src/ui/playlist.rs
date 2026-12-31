use eframe::egui::{
    self, Align, Button, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke,
    TextEdit, vec2,
};
use velvetamp_core::{
    PlaybackState, PlayerCommand, PlayerSnapshot, Playlist, PlaylistSortKey, format_duration,
};

use crate::app::VelvetAmpApp;
use crate::theme::ThemePalette;
use crate::ui::badge;

/// Cached filtered playlist indices invalidated only when playlist data or filter changes.
#[derive(Default)]
pub struct PlaylistFilterCache {
    version: u64,
    query: String,
    favorites_only: bool,
    indices: Vec<usize>,
    initialized: bool,
}

impl PlaylistFilterCache {
    pub fn indices(&mut self, playlist: &Playlist, query: &str, favorites_only: bool) -> &[usize] {
        let ver = playlist.version();
        if !self.initialized
            || self.version != ver
            || self.favorites_only != favorites_only
            || self.query != query
        {
            self.version = ver;
            self.favorites_only = favorites_only;
            self.query.clear();
            self.query.push_str(query);
            self.indices = playlist.filtered_indices(query, favorites_only);
            self.initialized = true;
        }
        &self.indices
    }
}

impl VelvetAmpApp {
    pub(crate) fn render_playlist(
        &mut self,
        ui: &mut egui::Ui,
        snap: &PlayerSnapshot,
        p: ThemePalette,
    ) {
        ui.horizontal(|ui| {
            if ui.button("+ Files").clicked() {
                self.open_files_dialog();
            }
            if ui.button("+ Folder").clicked() {
                self.open_folder_dialog();
            }

            ui.menu_button("M3U", |ui| {
                if ui.button("Import .m3u / .m3u8...").clicked() {
                    ui.close_menu();
                    self.import_m3u_dialog();
                }
                if ui
                    .add_enabled(
                        !self.controller.playlist().is_empty(),
                        Button::new("Export .m3u8..."),
                    )
                    .clicked()
                {
                    ui.close_menu();
                    self.export_m3u_dialog();
                }
            });

            ui.menu_button("Sort", |ui| {
                for (label, key) in [
                    ("Title", PlaylistSortKey::Title),
                    ("Artist", PlaylistSortKey::Artist),
                    ("Album", PlaylistSortKey::Album),
                    ("Duration", PlaylistSortKey::Duration),
                    ("Format", PlaylistSortKey::Format),
                    ("Track #", PlaylistSortKey::TrackNumber),
                ] {
                    if ui.button(label).clicked() {
                        self.controller.sort_playlist(key);
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button("Reverse Order").clicked() {
                    self.controller.reverse_playlist();
                    ui.close_menu();
                }
                if ui.button("Remove Duplicates").clicked() {
                    let removed = self.controller.remove_duplicates();
                    self.status_toast = Some(if removed == 0 {
                        "No duplicate tracks found.".to_string()
                    } else {
                        format!("Removed {removed} duplicate track(s).")
                    });
                    ui.close_menu();
                }
            });

            if ui
                .add_enabled(!self.controller.playlist().is_empty(), Button::new("Clear"))
                .clicked()
            {
                self.controller.clear_playlist();
                self.inspector_track_idx = None;
            }

            ui.separator();

            let fav_fill = if self.favorites_only {
                p.accent_primary
            } else {
                p.bg_elevated
            };
            if ui
                .add(Button::new("★").fill(fav_fill).min_size(vec2(26.0, 24.0)))
                .on_hover_text("Filter Favorites Only")
                .clicked()
            {
                self.favorites_only = !self.favorites_only;
            }

            let search_resp = ui.add(
                TextEdit::singleline(&mut self.search_query)
                    .hint_text("Filter tracks (F)...")
                    .desired_width(160.0),
            );
            if self.focus_search_next_frame {
                search_resp.request_focus();
                self.focus_search_next_frame = false;
            }
            if !self.search_query.is_empty() && ui.small_button("✕").clicked() {
                self.search_query.clear();
            }

            if snap.queue_len > 0
                && ui
                    .add(Button::new(format!("Queue: {} ✕", snap.queue_len)).fill(p.accent_low))
                    .on_hover_text("Click to clear Up Next queue")
                    .clicked()
            {
                let _ = self.controller.execute(PlayerCommand::ClearQueue);
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let count = self.controller.playlist().len();
                let total = format_duration(self.controller.playlist().total_duration());
                ui.label(
                    RichText::new(format!(
                        "{count} {}  •  {total}",
                        if count == 1 { "track" } else { "tracks" }
                    ))
                    .size(12.0)
                    .color(p.text_muted),
                );
            });
        });

        ui.add_space(8.0);

        Frame::new()
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0_f32, p.border_subtle))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                if self.controller.playlist().is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new(
                                "Your playlist is empty.\nClick \"+ Files\" or drag and drop MP3, FLAC, WAV, OGG, M4A, or M3U files here.",
                            )
                            .color(p.text_muted)
                            .size(13.5),
                        );
                    });
                    return;
                }

                let filtered_len = self
                    .playlist_cache
                    .indices(
                        self.controller.playlist(),
                        &self.search_query,
                        self.favorites_only,
                    )
                    .len();

                if filtered_len == 0 {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("No tracks match your filter.")
                                .color(p.text_muted)
                                .size(13.5),
                        );
                    });
                    return;
                }

                let mut play_clicked: Option<usize> = None;
                let mut remove_clicked: Option<usize> = None;
                let mut move_request: Option<(usize, usize)> = None;
                let mut favorite_clicked: Option<usize> = None;
                let mut queue_clicked: Option<usize> = None;
                let mut inspect_clicked: Option<usize> = None;
                let total_len = self.controller.playlist().len();

                // Virtualized row scrolling: only lays out visible rows in O(1) frame time.
                let row_height = 44.0;
                ScrollArea::vertical()
                    .id_salt("velvetamp_playlist_rows")
                    .auto_shrink([false, false])
                    .show_rows(ui, row_height, filtered_len, |ui, row_range| {
                        let filtered = self.playlist_cache.indices(
                            self.controller.playlist(),
                            &self.search_query,
                            self.favorites_only,
                        );
                        for &idx in &filtered[row_range] {
                            let Some(track) = self.controller.playlist().get(idx) else {
                                continue;
                            };
                            let is_current = snap.current_index == Some(idx);
                            let queue_pos = self.controller.playlist().queue_position(idx);
                            let row_bg = if is_current {
                                p.bg_row_active
                            } else if idx % 2 == 0 {
                                p.bg_surface
                            } else {
                                p.bg_row_alt
                            };

                            let frame_resp = Frame::new()
                                .fill(row_bg)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(10, 5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let num_text = if is_current
                                            && snap.state == PlaybackState::Playing
                                        {
                                            "▶".to_string()
                                        } else {
                                            format!("{:02}", idx + 1)
                                        };
                                        ui.label(
                                            RichText::new(num_text)
                                                .monospace()
                                                .strong()
                                                .color(if is_current {
                                                    p.accent_secondary
                                                } else {
                                                    p.text_muted
                                                }),
                                        );

                                        let star = if track.favorite { "★" } else { "☆" };
                                        let star_color = if track.favorite {
                                            p.accent_secondary
                                        } else {
                                            p.text_muted
                                        };
                                        if ui
                                            .add(
                                                egui::Label::new(
                                                    RichText::new(star)
                                                        .size(14.0)
                                                        .color(star_color),
                                                )
                                                .sense(Sense::click()),
                                            )
                                            .on_hover_text("Toggle Favorite")
                                            .clicked()
                                        {
                                            favorite_clicked = Some(idx);
                                        }

                                        ui.add_space(4.0);

                                        ui.vertical(|ui| {
                                            let title_color = if is_current {
                                                p.accent_secondary
                                            } else {
                                                p.text_primary
                                            };
                                            if ui
                                                .add(
                                                    egui::Label::new(
                                                        RichText::new(track.display_title())
                                                            .strong()
                                                            .size(13.0)
                                                            .color(title_color),
                                                    )
                                                    .truncate()
                                                    .sense(Sense::click()),
                                                )
                                                .double_clicked()
                                            {
                                                play_clicked = Some(idx);
                                            }
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!(
                                                        "{}  •  {}",
                                                        track.display_artist(),
                                                        track.display_album()
                                                    ))
                                                    .size(11.0)
                                                    .color(p.text_muted),
                                                )
                                                .truncate(),
                                            );
                                        });

                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui
                                                .small_button("✕")
                                                .on_hover_text("Remove track")
                                                .clicked()
                                            {
                                                remove_clicked = Some(idx);
                                            }
                                            if idx + 1 < total_len
                                                && ui
                                                    .small_button("▼")
                                                    .on_hover_text("Move down")
                                                    .clicked()
                                            {
                                                move_request = Some((idx, idx + 1));
                                            }
                                            if idx > 0
                                                && ui
                                                    .small_button("▲")
                                                    .on_hover_text("Move up")
                                                    .clicked()
                                            {
                                                move_request = Some((idx, idx - 1));
                                            }
                                            if ui
                                                .small_button("ℹ")
                                                .on_hover_text("Inspect Track Info")
                                                .clicked()
                                            {
                                                inspect_clicked = Some(idx);
                                            }
                                            let q_label = match queue_pos {
                                                Some(pos) => format!("Q{pos}"),
                                                None => "+Q".to_string(),
                                            };
                                            if ui
                                                .small_button(q_label)
                                                .on_hover_text("Queue Play Next")
                                                .clicked()
                                            {
                                                queue_clicked = Some(idx);
                                            }
                                            if ui
                                                .small_button("▶")
                                                .on_hover_text("Play track")
                                                .clicked()
                                            {
                                                play_clicked = Some(idx);
                                            }

                                            ui.add_space(6.0);
                                            ui.label(
                                                RichText::new(track.formatted_duration())
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(p.text_muted),
                                            );
                                            ui.add_space(4.0);
                                            badge(ui, track.format.label(), p.bg_elevated);
                                        });
                                    });
                                });

                            if frame_resp.response.interact(Sense::click()).double_clicked() {
                                play_clicked = Some(idx);
                            }
                        }
                    });

                if let Some(idx) = play_clicked {
                    let _ = self.controller.execute(PlayerCommand::PlayIndex(idx));
                }
                if let Some(idx) = remove_clicked {
                    let _ = self.controller.remove_track(idx);
                    if self.inspector_track_idx == Some(idx) {
                        self.inspector_track_idx = None;
                    }
                }
                if let Some((from, to)) = move_request {
                    let _ = self.controller.move_track(from, to);
                }
                if let Some(idx) = favorite_clicked {
                    let _ = self.controller.execute(PlayerCommand::ToggleFavorite(idx));
                    if let Some(t) = self.controller.playlist().get(idx) {
                        let path = t.path.clone();
                        let fav = t.favorite;
                        self.library.set_favorite(&path, fav);
                        self.save_library_async();
                    }
                }
                if let Some(idx) = queue_clicked {
                    let _ = self.controller.execute(PlayerCommand::EnqueueNext(idx));
                }
                if let Some(idx) = inspect_clicked {
                    self.inspector_track_idx = Some(idx);
                }
            });
    }
}
