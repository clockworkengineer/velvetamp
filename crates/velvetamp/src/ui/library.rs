use std::collections::HashSet;
use std::path::PathBuf;

use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, TextEdit, vec2,
};
use velvetamp_core::{
    LibraryGroup, LibraryTrack, LibraryView, MusicLibrary, Track, format_duration,
};

use crate::app::VelvetAmpApp;
use crate::theme::ThemePalette;

/// Hierarchical navigation level inside the Windows Media Player–style Music Library.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LibraryNavLevel {
    #[default]
    Root,
    GroupAlbums {
        view: LibraryView,
        group: String,
    },
    AlbumTracks {
        parent: Option<(LibraryView, String)>,
        album: String,
    },
}

/// Cached screen items computed only when library version, view, nav, or search query changes.
pub enum CachedLibraryScreen {
    RootGroups(Vec<LibraryGroup>),
    Albums {
        parent: Option<(LibraryView, String)>,
        albums: Vec<LibraryGroup>,
    },
    TrackIndices(Vec<usize>),
}

impl Default for CachedLibraryScreen {
    fn default() -> Self {
        Self::TrackIndices(Vec::new())
    }
}

#[derive(Default)]
pub struct LibraryScreenCache {
    version: u64,
    view: LibraryView,
    nav: LibraryNavLevel,
    query: String,
    initialized: bool,
    pub screen: CachedLibraryScreen,
    pub visible_keys: Vec<String>,
}

impl LibraryScreenCache {
    pub fn ensure_fresh(
        &mut self,
        library: &MusicLibrary,
        view: LibraryView,
        nav: &LibraryNavLevel,
        query: &str,
    ) {
        let ver = library.version();
        if self.initialized
            && self.version == ver
            && self.view == view
            && &self.nav == nav
            && self.query == query
        {
            return;
        }
        self.version = ver;
        self.view = view;
        self.nav = nav.clone();
        self.query.clear();
        self.query.push_str(query);
        self.initialized = true;

        self.screen = match nav {
            LibraryNavLevel::Root => match view {
                LibraryView::ByArtist | LibraryView::ByGenre | LibraryView::ByYear => {
                    CachedLibraryScreen::RootGroups(library.groups(view, query))
                }
                LibraryView::ByAlbum => CachedLibraryScreen::Albums {
                    parent: None,
                    albums: library.groups(LibraryView::ByAlbum, query),
                },
                LibraryView::AllTracks
                | LibraryView::Favorites
                | LibraryView::MostPlayed
                | LibraryView::RecentlyAdded => {
                    CachedLibraryScreen::TrackIndices(library.query_track_indices(view, None, query))
                }
            },
            LibraryNavLevel::GroupAlbums {
                view: gv,
                group,
            } => CachedLibraryScreen::Albums {
                parent: Some((*gv, group.clone())),
                albums: library.albums_in_group(*gv, group, query),
            },
            LibraryNavLevel::AlbumTracks { parent, album } => {
                let parent_ref = parent.as_ref().map(|(v, g)| (*v, g.as_str()));
                CachedLibraryScreen::TrackIndices(
                    library.track_indices_for_album(parent_ref, album, query),
                )
            }
        };

        self.visible_keys = match &self.screen {
            CachedLibraryScreen::RootGroups(groups) => {
                groups.iter().map(|g| g.key.clone()).collect()
            }
            CachedLibraryScreen::Albums { albums, .. } => {
                albums.iter().map(|g| g.key.clone()).collect()
            }
            CachedLibraryScreen::TrackIndices(indices) => indices
                .iter()
                .filter_map(|&i| library.tracks.get(i))
                .map(|t| t.path.to_string_lossy().into_owned())
                .collect(),
        };
    }

    pub fn resolve_tracks(
        &self,
        library: &MusicLibrary,
        keys: Option<&HashSet<String>>,
    ) -> Vec<Track> {
        match &self.screen {
            CachedLibraryScreen::RootGroups(groups) => {
                let mut out = Vec::new();
                for g in groups {
                    if keys.is_none_or(|set| set.contains(&g.key)) {
                        out.extend(
                            library
                                .query_tracks(self.view, Some(&g.key), &self.query)
                                .into_iter()
                                .map(LibraryTrack::to_track),
                        );
                    }
                }
                out
            }
            CachedLibraryScreen::Albums { parent, albums } => {
                let parent_ref = parent.as_ref().map(|(v, g)| (*v, g.as_str()));
                let mut out = Vec::new();
                for alb in albums {
                    if keys.is_none_or(|set| set.contains(&alb.key)) {
                        out.extend(
                            library
                                .tracks_for_album(parent_ref, &alb.key, &self.query)
                                .into_iter()
                                .map(LibraryTrack::to_track),
                        );
                    }
                }
                out
            }
            CachedLibraryScreen::TrackIndices(indices) => indices
                .iter()
                .filter_map(|&i| library.tracks.get(i))
                .filter(|t| {
                    keys.is_none_or(|set| set.contains(&t.path.to_string_lossy().into_owned()))
                })
                .map(LibraryTrack::to_track)
                .collect(),
        }
    }
}

impl VelvetAmpApp {
    pub(crate) fn render_library(&mut self, ui: &mut egui::Ui, p: ThemePalette) {
        // Library toolbar: folder management, rescan, search, stats
        ui.horizontal(|ui| {
            if ui
                .button("+ Music Folder")
                .on_hover_text("Add a folder to your persistent Music Library")
                .clicked()
            {
                self.add_library_folder_dialog();
            }

            if ui
                .add_enabled(
                    !self.library.watched_folders.is_empty() && self.active_scan.is_none(),
                    Button::new("↻ Rescan"),
                )
                .on_hover_text("Rescan watched folders and remove missing files")
                .clicked()
            {
                self.rescan_library_folders();
            }

            let folder_count = self.library.watched_folders.len();
            ui.menu_button(format!("Folders ({folder_count})"), |ui| {
                if self.library.watched_folders.is_empty() {
                    ui.label(
                        RichText::new("No watched folders yet.")
                            .size(12.0)
                            .color(p.text_muted),
                    );
                } else {
                    let mut remove_folder: Option<PathBuf> = None;
                    for folder in &self.library.watched_folders {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(folder.to_string_lossy()).size(11.5));
                            if ui.small_button("✕").clicked() {
                                remove_folder = Some(folder.clone());
                            }
                        });
                    }
                    if let Some(f) = remove_folder {
                        self.library.remove_watched_folder(&f);
                        self.save_library_async();
                    }
                }
            });

            ui.separator();

            let search_resp = ui.add(
                TextEdit::singleline(&mut self.library_search_query)
                    .hint_text("Search artists, albums, tracks (F)...")
                    .desired_width(210.0),
            );
            if self.focus_search_next_frame {
                search_resp.request_focus();
                self.focus_search_next_frame = false;
            }
            if !self.library_search_query.is_empty() && ui.small_button("✕").clicked() {
                self.library_search_query.clear();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let count = self.library.len();
                let total = format_duration(self.library.total_duration());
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

        ui.add_space(6.0);

        // Organization view pills
        ui.horizontal_wrapped(|ui| {
            for &view in LibraryView::ALL {
                let selected = self.library_view == view;
                let fill = if selected {
                    p.accent_primary
                } else {
                    p.bg_elevated
                };
                if ui
                    .add(
                        Button::new(RichText::new(view.label()).size(11.5).color(if selected {
                            Color32::WHITE
                        } else {
                            p.text_primary
                        }))
                        .fill(fill)
                        .min_size(vec2(0.0, 22.0)),
                    )
                    .clicked()
                    && (self.library_view != view || self.library_nav != LibraryNavLevel::Root)
                {
                    self.library_view = view;
                    self.reset_library_nav();
                }
            }
        });

        ui.add_space(8.0);

        Frame::new()
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0_f32, p.border_subtle))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                if self.library.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new(
                                "Your persistent Music Library is empty.\nClick \"+ Music Folder\" or drag and drop folders onto VelvetAmp to build your library.",
                            )
                            .color(p.text_muted)
                            .size(13.5),
                        );
                    });
                    return;
                }

                // Refresh cached screen data only when library version/view/nav/query changed.
                self.library_cache.ensure_fresh(
                    &self.library,
                    self.library_view,
                    &self.library_nav,
                    &self.library_search_query,
                );

                let nav_snapshot = self.library_nav.clone();
                let mut nav_back = false;
                let mut nav_reset = false;
                let mut nav_to: Option<LibraryNavLevel> = None;
                let mut play_batch: Option<Vec<Track>> = None;
                let mut add_batch: Option<(Vec<Track>, bool)> = None;
                let mut toggle_fav_path: Option<(PathBuf, bool)> = None;

                let visible_len = self.library_cache.visible_keys.len();
                let selected_count = self
                    .library_cache
                    .visible_keys
                    .iter()
                    .filter(|k| self.selected_library_keys.contains(*k))
                    .count();
                let all_selected = visible_len > 0 && selected_count == visible_len;

                // Navigation + Breadcrumb + Selection Action Bar
                ui.horizontal(|ui| {
                    let can_go_back = nav_snapshot != LibraryNavLevel::Root;
                    if ui
                        .add_enabled(
                            can_go_back,
                            Button::new(RichText::new("← Back").strong()).min_size(vec2(64.0, 24.0)),
                        )
                        .on_hover_text("Go back to previous level (Backspace / Alt+Left)")
                        .clicked()
                    {
                        nav_back = true;
                    }

                    ui.separator();

                    let root_label = self.library_view.label();
                    if nav_snapshot == LibraryNavLevel::Root {
                        ui.label(
                            RichText::new(root_label)
                                .strong()
                                .size(13.5)
                                .color(p.accent_secondary),
                        );
                    } else {
                        if ui
                            .add(
                                egui::Label::new(
                                    RichText::new(root_label)
                                        .strong()
                                        .size(13.0)
                                        .color(p.text_muted),
                                )
                                .sense(Sense::click()),
                            )
                            .on_hover_text("Return to top level")
                            .clicked()
                        {
                            nav_reset = true;
                        }
                        ui.label(RichText::new("›").color(p.text_muted));

                        match &nav_snapshot {
                            LibraryNavLevel::GroupAlbums { group, .. } => {
                                ui.label(
                                    RichText::new(group)
                                        .strong()
                                        .size(13.5)
                                        .color(p.accent_secondary),
                                );
                            }
                            LibraryNavLevel::AlbumTracks { parent, album } => {
                                if let Some((pv, pg)) = parent {
                                    if ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(pg)
                                                    .strong()
                                                    .size(13.0)
                                                    .color(p.text_muted),
                                            )
                                            .sense(Sense::click()),
                                        )
                                        .on_hover_text("Back to albums")
                                        .clicked()
                                    {
                                        nav_to = Some(LibraryNavLevel::GroupAlbums {
                                            view: *pv,
                                            group: pg.clone(),
                                        });
                                    }
                                    ui.label(RichText::new("›").color(p.text_muted));
                                }
                                ui.label(
                                    RichText::new(album)
                                        .strong()
                                        .size(13.5)
                                        .color(p.accent_secondary),
                                );
                            }
                            LibraryNavLevel::Root => {}
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if selected_count > 0 {
                            if ui.small_button("Clear").clicked() {
                                self.selected_library_keys.clear();
                            }
                            if ui
                                .small_button(format!("+Q ({selected_count})"))
                                .on_hover_text("Queue selected items to Play Next")
                                .clicked()
                            {
                                let batch = self
                                    .library_cache
                                    .resolve_tracks(&self.library, Some(&self.selected_library_keys));
                                add_batch = Some((batch, true));
                                self.selected_library_keys.clear();
                            }
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(format!("+ Add Selected ({selected_count})"))
                                            .strong()
                                            .size(11.5)
                                            .color(Color32::WHITE),
                                    )
                                    .fill(p.accent_low)
                                    .min_size(vec2(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                let batch = self
                                    .library_cache
                                    .resolve_tracks(&self.library, Some(&self.selected_library_keys));
                                add_batch = Some((batch, false));
                                self.selected_library_keys.clear();
                            }
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(format!("▶ Play Selected ({selected_count})"))
                                            .strong()
                                            .size(11.5)
                                            .color(Color32::WHITE),
                                    )
                                    .fill(p.accent_primary)
                                    .min_size(vec2(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                let batch = self
                                    .library_cache
                                    .resolve_tracks(&self.library, Some(&self.selected_library_keys));
                                play_batch = Some(batch);
                                self.selected_library_keys.clear();
                            }
                        } else if visible_len > 0 {
                            if ui.small_button("+ Add All").clicked() {
                                add_batch = Some((
                                    self.library_cache.resolve_tracks(&self.library, None),
                                    false,
                                ));
                            }
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("▶ Play All")
                                            .size(11.5)
                                            .color(Color32::WHITE),
                                    )
                                    .fill(p.accent_primary)
                                    .min_size(vec2(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                play_batch =
                                    Some(self.library_cache.resolve_tracks(&self.library, None));
                            }
                        }

                        if visible_len > 0 {
                            let mut sel_all = all_selected;
                            if ui.checkbox(&mut sel_all, "Select All").changed() {
                                if sel_all {
                                    self.selected_library_keys =
                                        self.library_cache.visible_keys.iter().cloned().collect();
                                } else {
                                    self.selected_library_keys.clear();
                                }
                            }
                        }
                    });
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                if visible_len == 0 {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("No matching items found.")
                                .color(p.text_muted)
                                .size(13.5),
                        );
                    });
                } else {
                    match &self.library_cache.screen {
                        CachedLibraryScreen::RootGroups(groups) => {
                            let icon = match self.library_view {
                                LibraryView::ByArtist => "🎤",
                                LibraryView::ByGenre => "🎵",
                                LibraryView::ByYear => "📅",
                                _ => "📁",
                            };
                            render_virtualized_groups(
                                ui,
                                ("velvetamp_lib_root", self.library_view.label()),
                                groups,
                                icon,
                                "Albums ›",
                                &mut self.selected_library_keys,
                                p,
                                |key| {
                                    self.library
                                        .query_tracks(
                                            self.library_view,
                                            Some(key),
                                            &self.library_search_query,
                                        )
                                        .into_iter()
                                        .map(LibraryTrack::to_track)
                                        .collect()
                                },
                                |key| {
                                    nav_to = Some(LibraryNavLevel::GroupAlbums {
                                        view: self.library_view,
                                        group: key.to_string(),
                                    });
                                },
                                &mut play_batch,
                                &mut add_batch,
                            );
                        }
                        CachedLibraryScreen::Albums { parent, albums } => {
                            let parent_clone = parent.clone();
                            let parent_ref = parent.as_ref().map(|(v, g)| (*v, g.as_str()));
                            render_virtualized_groups(
                                ui,
                                "velvetamp_lib_albums",
                                albums,
                                "💿",
                                "Tracks ›",
                                &mut self.selected_library_keys,
                                p,
                                |key| {
                                    self.library
                                        .tracks_for_album(
                                            parent_ref,
                                            key,
                                            &self.library_search_query,
                                        )
                                        .into_iter()
                                        .map(LibraryTrack::to_track)
                                        .collect()
                                },
                                |key| {
                                    nav_to = Some(LibraryNavLevel::AlbumTracks {
                                        parent: parent_clone.clone(),
                                        album: key.to_string(),
                                    });
                                },
                                &mut play_batch,
                                &mut add_batch,
                            );
                        }
                        CachedLibraryScreen::TrackIndices(indices) => {
                            render_virtualized_tracks(
                                ui,
                                &self.library,
                                indices,
                                &mut self.selected_library_keys,
                                p,
                                &mut play_batch,
                                &mut add_batch,
                                &mut toggle_fav_path,
                            );
                        }
                    }
                }

                if nav_reset {
                    self.reset_library_nav();
                } else if nav_back {
                    self.navigate_library_back();
                } else if let Some(next) = nav_to {
                    self.navigate_library_to(next);
                }

                if let Some(batch) = play_batch {
                    self.play_library_tracks(batch);
                }
                if let Some((batch, queue_next)) = add_batch {
                    let count = batch.len();
                    self.enqueue_library_tracks(batch, queue_next);
                    if count > 0 {
                        self.status_toast = Some(if queue_next {
                            format!("Queued {count} track(s) to Play Next.")
                        } else {
                            format!("Added {count} track(s) to Playlist.")
                        });
                    }
                }
                if let Some((path, fav)) = toggle_fav_path {
                    self.sync_favorite_by_path(&path, fav);
                }
            });
    }
}

#[allow(clippy::too_many_arguments)]
fn render_virtualized_groups<Id: std::hash::Hash>(
    ui: &mut egui::Ui,
    id_salt: Id,
    groups: &[LibraryGroup],
    icon: &str,
    drill_label: &str,
    selected_keys: &mut HashSet<String>,
    p: ThemePalette,
    resolve_group: impl Fn(&str) -> Vec<Track>,
    mut on_open: impl FnMut(&str),
    play_batch: &mut Option<Vec<Track>>,
    add_batch: &mut Option<(Vec<Track>, bool)>,
) {
    let row_height = 48.0;
    ScrollArea::vertical()
        .id_salt(id_salt)
        .auto_shrink([false, false])
        .show_rows(ui, row_height, groups.len(), |ui, row_range| {
            for i in row_range {
                let group = &groups[i];
                let is_checked = selected_keys.contains(&group.key);
                let bg = if is_checked {
                    p.bg_row_active
                } else if i % 2 == 0 {
                    p.bg_surface
                } else {
                    p.bg_row_alt
                };

                let mut open_clicked = false;
                Frame::new()
                    .fill(bg)
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let mut checked = is_checked;
                            if ui.checkbox(&mut checked, "").changed() {
                                if checked {
                                    selected_keys.insert(group.key.clone());
                                } else {
                                    selected_keys.remove(&group.key);
                                }
                            }

                            let label_resp = ui
                                .vertical(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!("{icon}  {}", group.key))
                                                .strong()
                                                .size(13.5)
                                                .color(p.text_primary),
                                        )
                                        .truncate(),
                                    );
                                    let meta = match group.subtitle.as_deref() {
                                        Some(s) if !s.is_empty() => format!(
                                            "{s}  •  {} {}  •  {}",
                                            group.track_count,
                                            if group.track_count == 1 {
                                                "track"
                                            } else {
                                                "tracks"
                                            },
                                            format_duration(group.total_duration)
                                        ),
                                        _ => format!(
                                            "{} {}  •  {}",
                                            group.track_count,
                                            if group.track_count == 1 {
                                                "track"
                                            } else {
                                                "tracks"
                                            },
                                            format_duration(group.total_duration)
                                        ),
                                    };
                                    ui.label(RichText::new(meta).size(11.0).color(p.text_muted));
                                })
                                .response
                                .interact(Sense::click());
                            if label_resp.clicked() {
                                open_clicked = true;
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button(drill_label).clicked() {
                                    open_clicked = true;
                                }
                                if ui
                                    .small_button("+Q")
                                    .on_hover_text("Queue all Play Next")
                                    .clicked()
                                {
                                    *add_batch = Some((resolve_group(&group.key), true));
                                }
                                if ui
                                    .small_button("+")
                                    .on_hover_text("Add all to Playlist")
                                    .clicked()
                                {
                                    *add_batch = Some((resolve_group(&group.key), false));
                                }
                                if ui.small_button("▶").on_hover_text("Play all").clicked() {
                                    *play_batch = Some(resolve_group(&group.key));
                                }
                            });
                        });
                    });

                if open_clicked {
                    on_open(&group.key);
                }
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn render_virtualized_tracks(
    ui: &mut egui::Ui,
    library: &MusicLibrary,
    indices: &[usize],
    selected_keys: &mut HashSet<String>,
    p: ThemePalette,
    play_batch: &mut Option<Vec<Track>>,
    add_batch: &mut Option<(Vec<Track>, bool)>,
    toggle_fav_path: &mut Option<(PathBuf, bool)>,
) {
    let row_height = 44.0;
    ScrollArea::vertical()
        .id_salt("velvetamp_lib_tracks")
        .auto_shrink([false, false])
        .show_rows(ui, row_height, indices.len(), |ui, row_range| {
            for pos in row_range {
                let Some(track) = library.tracks.get(indices[pos]) else {
                    continue;
                };
                let key = track.path.to_string_lossy().into_owned();
                let is_checked = selected_keys.contains(&key);
                let row_bg = if is_checked {
                    p.bg_row_active
                } else if pos % 2 == 0 {
                    p.bg_surface
                } else {
                    p.bg_row_alt
                };

                let resp = Frame::new()
                    .fill(row_bg)
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let mut checked = is_checked;
                            if ui.checkbox(&mut checked, "").changed() {
                                if checked {
                                    selected_keys.insert(key.clone());
                                } else {
                                    selected_keys.remove(&key);
                                }
                            }

                            let num = track
                                .track_number
                                .map(|n| format!("{n:02}"))
                                .unwrap_or_else(|| format!("{:02}", pos + 1));
                            ui.label(
                                RichText::new(num)
                                    .monospace()
                                    .size(11.5)
                                    .color(p.text_muted),
                            );

                            let star = if track.favorite { "★" } else { "☆" };
                            let star_col = if track.favorite {
                                p.accent_secondary
                            } else {
                                p.text_muted
                            };
                            if ui
                                .add(
                                    egui::Label::new(RichText::new(star).size(13.5).color(star_col))
                                        .sense(Sense::click()),
                                )
                                .on_hover_text("Toggle Favorite")
                                .clicked()
                            {
                                *toggle_fav_path = Some((track.path.clone(), !track.favorite));
                            }

                            ui.vertical(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(track.display_title())
                                            .strong()
                                            .size(12.5)
                                            .color(p.text_primary),
                                    )
                                    .truncate(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{}  •  {}",
                                            track.display_artist(),
                                            track.display_album()
                                        ))
                                        .size(10.5)
                                        .color(p.text_muted),
                                    )
                                    .truncate(),
                                );
                            });

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .small_button("+Q")
                                    .on_hover_text("Queue Play Next")
                                    .clicked()
                                {
                                    *add_batch = Some((vec![track.to_track()], true));
                                }
                                if ui
                                    .small_button("+")
                                    .on_hover_text("Add to Playlist")
                                    .clicked()
                                {
                                    *add_batch = Some((vec![track.to_track()], false));
                                }
                                if ui.small_button("▶").on_hover_text("Play Now").clicked() {
                                    *play_batch = Some(vec![track.to_track()]);
                                }

                                ui.add_space(4.0);
                                let dur_str = track
                                    .duration()
                                    .map(format_duration)
                                    .unwrap_or_else(|| "--:--".to_string());
                                ui.label(
                                    RichText::new(dur_str)
                                        .monospace()
                                        .size(11.0)
                                        .color(p.text_muted),
                                );
                                if track.play_count > 0 {
                                    ui.label(
                                        RichText::new(format!("{}×", track.play_count))
                                            .monospace()
                                            .size(10.5)
                                            .color(p.accent_secondary),
                                    );
                                }
                            });
                        });
                    });

                if resp.response.interact(Sense::click()).double_clicked() {
                    *play_batch = Some(vec![track.to_track()]);
                }
            }
        });
}
