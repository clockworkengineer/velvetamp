use std::collections::HashSet;
use std::path::PathBuf;

use eframe::egui::{
    self, Align, Button, Color32, Layout, RichText, ScrollArea, Sense, TextEdit, vec2,
};
use velvetamp_core::{
    LibraryGroup, LibraryTrack, LibraryView, MusicLibrary, PlayerCommand, RadioStation, Track,
    format_duration,
};

use crate::app::VelvetAmpApp;
use crate::theme::ThemePalette;
use crate::ui::{
    card_frame, favorite_star_button, format_track_summary, list_row_frame, toggle_fill,
};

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
    SavedPlaylistTracks {
        name: String,
    },
}

/// Cached screen items computed only when library version, view, nav, or search query changes.
pub enum CachedLibraryScreen {
    RootGroups(Vec<LibraryGroup>),
    Albums {
        parent: Option<(LibraryView, String)>,
        albums: Vec<LibraryGroup>,
    },
    SavedPlaylists(Vec<LibraryGroup>),
    RadioStations,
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
                LibraryView::Playlists => {
                    CachedLibraryScreen::SavedPlaylists(library.saved_playlist_groups(query))
                }
                LibraryView::Radio => CachedLibraryScreen::RadioStations,
                LibraryView::AllTracks
                | LibraryView::Favorites
                | LibraryView::MostPlayed
                | LibraryView::RecentlyPlayed
                | LibraryView::RecentlyAdded
                | LibraryView::NeverPlayed => {
                    CachedLibraryScreen::TrackIndices(library.query_track_indices(view, None, query))
                }
            },
            LibraryNavLevel::GroupAlbums { view: gv, group } => CachedLibraryScreen::Albums {
                parent: Some((*gv, group.clone())),
                albums: library.albums_in_group(*gv, group, query),
            },
            LibraryNavLevel::AlbumTracks { parent, album } => {
                let parent_ref = parent.as_ref().map(|(v, g)| (*v, g.as_str()));
                CachedLibraryScreen::TrackIndices(
                    library.track_indices_for_album(parent_ref, album, query),
                )
            }
            LibraryNavLevel::SavedPlaylistTracks { name } => CachedLibraryScreen::TrackIndices(
                library.saved_playlist_track_indices(name, query),
            ),
        };

        self.visible_keys = match &self.screen {
            CachedLibraryScreen::RootGroups(groups) => {
                groups.iter().map(|g| g.key.clone()).collect()
            }
            CachedLibraryScreen::Albums { albums, .. } => {
                albums.iter().map(|g| g.key.clone()).collect()
            }
            CachedLibraryScreen::SavedPlaylists(playlists) => {
                playlists.iter().map(|g| g.key.clone()).collect()
            }
            CachedLibraryScreen::RadioStations => Vec::new(),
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
            CachedLibraryScreen::SavedPlaylists(playlists) => {
                let mut out = Vec::new();
                for pl in playlists {
                    if keys.is_none_or(|set| set.contains(&pl.key)) {
                        for idx in library.saved_playlist_track_indices(&pl.key, &self.query) {
                            if let Some(t) = library.tracks.get(idx) {
                                out.push(t.to_track());
                            }
                        }
                    }
                }
                out
            }
            CachedLibraryScreen::RadioStations => Vec::new(),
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

/// Cohesive state owner for the persistent Music Library browser (SRP).
pub struct LibraryUiState {
    pub library: MusicLibrary,
    pub view: LibraryView,
    pub nav: LibraryNavLevel,
    nav_history: Vec<LibraryNavLevel>,
    pub selected_keys: HashSet<String>,
    pub search_query: String,
    pub cache: LibraryScreenCache,
}

impl LibraryUiState {
    pub fn new(library: MusicLibrary, initial_view: LibraryView) -> Self {
        Self {
            library,
            view: initial_view,
            nav: LibraryNavLevel::Root,
            nav_history: Vec::new(),
            selected_keys: HashSet::new(),
            search_query: String::new(),
            cache: LibraryScreenCache::default(),
        }
    }

    pub fn navigate_to(&mut self, next: LibraryNavLevel) {
        self.nav_history.push(self.nav.clone());
        self.nav = next;
        self.selected_keys.clear();
    }

    pub fn navigate_back(&mut self) {
        if let Some(prev) = self.nav_history.pop() {
            self.nav = prev;
        } else {
            self.nav = LibraryNavLevel::Root;
        }
        self.selected_keys.clear();
    }

    pub fn reset_nav(&mut self) {
        self.nav = LibraryNavLevel::Root;
        self.nav_history.clear();
        self.selected_keys.clear();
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
                    !self.library_ui.library.watched_folders.is_empty()
                        && self.active_scan.is_none(),
                    Button::new("↻ Rescan"),
                )
                .on_hover_text("Rescan watched folders and remove missing files")
                .clicked()
            {
                self.rescan_library_folders();
            }

            let folder_count = self.library_ui.library.watched_folders.len();
            ui.menu_button(format!("Folders ({folder_count})"), |ui| {
                if self.library_ui.library.watched_folders.is_empty() {
                    ui.label(
                        RichText::new("No watched folders yet.")
                            .size(12.0)
                            .color(p.text_muted),
                    );
                } else {
                    let mut remove_folder: Option<PathBuf> = None;
                    for folder in &self.library_ui.library.watched_folders {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(folder.to_string_lossy()).size(11.5));
                            if ui.small_button("✕").clicked() {
                                remove_folder = Some(folder.clone());
                            }
                        });
                    }
                    if let Some(f) = remove_folder {
                        self.library_ui.library.remove_watched_folder(&f);
                        self.save_library_async();
                    }
                }
            });

            ui.separator();

            let search_resp = ui.add(
                TextEdit::singleline(&mut self.library_ui.search_query)
                    .hint_text("Search artists, albums, tracks (F)...")
                    .desired_width(210.0),
            );
            if self.focus_search_next_frame {
                search_resp.request_focus();
                self.focus_search_next_frame = false;
            }
            if !self.library_ui.search_query.is_empty() && ui.small_button("✕").clicked() {
                self.library_ui.search_query.clear();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let summary = format_track_summary(
                    self.library_ui.library.len(),
                    self.library_ui.library.total_duration(),
                );
                ui.label(RichText::new(summary).size(12.0).color(p.text_muted));
            });
        });

        ui.add_space(6.0);

        // Organization view pills
        ui.horizontal_wrapped(|ui| {
            for &view in LibraryView::ALL {
                let selected = self.library_ui.view == view;
                let fill = toggle_fill(selected, p);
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
                    && (self.library_ui.view != view || self.library_ui.nav != LibraryNavLevel::Root)
                {
                    self.library_ui.view = view;
                    self.library_ui.reset_nav();
                }
            }
        });

        ui.add_space(8.0);

        if self.library_ui.view == LibraryView::Playlists
            && self.library_ui.nav == LibraryNavLevel::Root
        {
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.new_playlist_name)
                        .hint_text("New playlist name...")
                        .desired_width(180.0),
                );
                let can_save = !self.new_playlist_name.trim().is_empty()
                    && !self.controller.playlist().is_empty();
                if ui
                    .add_enabled(can_save, Button::new("💾 Save Current Queue"))
                    .on_hover_text("Save current Playlist tracks as a named Library playlist")
                    .clicked()
                {
                    let name = self.new_playlist_name.trim().to_string();
                    let paths: Vec<PathBuf> = self
                        .controller
                        .playlist()
                        .tracks()
                        .iter()
                        .map(|t| t.path.clone())
                        .collect();
                    self.library_ui.library.save_named_playlist(&name, paths);
                    self.save_library_async();
                    self.new_playlist_name.clear();
                    self.status_toast = Some(format!("Saved playlist \"{name}\"."));
                }
            });
            ui.add_space(6.0);
        }

        if self.library_ui.view == LibraryView::Radio {
            self.render_radio_panel(ui, p);
            return;
        }

        card_frame(p, 10).show(ui, |ui| {
            if self.library_ui.library.is_empty() {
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

            let lib_state = &mut self.library_ui;
            lib_state.cache.ensure_fresh(
                &lib_state.library,
                lib_state.view,
                &lib_state.nav,
                &lib_state.search_query,
            );

            let nav_snapshot = lib_state.nav.clone();
            let mut nav_back = false;
            let mut nav_reset = false;
            let mut nav_to: Option<LibraryNavLevel> = None;
            let mut play_batch: Option<Vec<Track>> = None;
            let mut add_batch: Option<(Vec<Track>, bool)> = None;
            let mut toggle_fav_path: Option<(PathBuf, bool)> = None;
            let mut delete_saved_playlist: Option<String> = None;
            let mut scan_album_rg_paths: Option<Vec<PathBuf>> = None;

            let visible_len = lib_state.cache.visible_keys.len();
            let selected_count = lib_state
                .cache
                .visible_keys
                .iter()
                .filter(|k| lib_state.selected_keys.contains(*k))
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

                let root_label = lib_state.view.label();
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
                        LibraryNavLevel::SavedPlaylistTracks { name } => {
                            ui.label(
                                RichText::new(name)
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
                            lib_state.selected_keys.clear();
                        }
                        if ui
                            .small_button(format!("+Q ({selected_count})"))
                            .on_hover_text("Queue selected items to Play Next")
                            .clicked()
                        {
                            let batch = lib_state
                                .cache
                                .resolve_tracks(&lib_state.library, Some(&lib_state.selected_keys));
                            add_batch = Some((batch, true));
                            lib_state.selected_keys.clear();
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
                            let batch = lib_state
                                .cache
                                .resolve_tracks(&lib_state.library, Some(&lib_state.selected_keys));
                            add_batch = Some((batch, false));
                            lib_state.selected_keys.clear();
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
                            let batch = lib_state
                                .cache
                                .resolve_tracks(&lib_state.library, Some(&lib_state.selected_keys));
                            play_batch = Some(batch);
                            lib_state.selected_keys.clear();
                        }
                    } else if visible_len > 0 {
                        if matches!(nav_snapshot, LibraryNavLevel::AlbumTracks { .. })
                            && ui
                                .add_enabled(
                                    self.album_rg_scan_rx.is_none(),
                                    Button::new("📊 Scan Album RG").min_size(vec2(0.0, 22.0)),
                                )
                                .on_hover_text(
                                    "Batch-scan this album's tracks and write REPLAYGAIN_TRACK_GAIN & REPLAYGAIN_ALBUM_GAIN tags",
                                )
                                .clicked()
                        {
                            let paths: Vec<PathBuf> = lib_state
                                .cache
                                .resolve_tracks(&lib_state.library, None)
                                .into_iter()
                                .map(|t| t.path)
                                .collect();
                            if !paths.is_empty() {
                                scan_album_rg_paths = Some(paths);
                            }
                        }
                        if ui.small_button("+ Add All").clicked() {
                            add_batch = Some((
                                lib_state.cache.resolve_tracks(&lib_state.library, None),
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
                                Some(lib_state.cache.resolve_tracks(&lib_state.library, None));
                        }
                    }

                    if visible_len > 0 {
                        let mut sel_all = all_selected;
                        if ui.checkbox(&mut sel_all, "Select All").changed() {
                            if sel_all {
                                lib_state.selected_keys =
                                    lib_state.cache.visible_keys.iter().cloned().collect();
                            } else {
                                lib_state.selected_keys.clear();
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
                match &lib_state.cache.screen {
                    CachedLibraryScreen::RootGroups(groups) => {
                        let icon = match lib_state.view {
                            LibraryView::ByArtist => "🎤",
                            LibraryView::ByGenre => "🎵",
                            LibraryView::ByYear => "📅",
                            _ => "📁",
                        };
                        render_virtualized_groups(
                            ui,
                            ("velvetamp_lib_root", lib_state.view.label()),
                            groups,
                            icon,
                            "Albums ›",
                            &mut lib_state.selected_keys,
                            p,
                            |key| {
                                lib_state
                                    .library
                                    .query_tracks(
                                        lib_state.view,
                                        Some(key),
                                        &lib_state.search_query,
                                    )
                                    .into_iter()
                                    .map(LibraryTrack::to_track)
                                    .collect()
                            },
                            |key| {
                                nav_to = Some(LibraryNavLevel::GroupAlbums {
                                    view: lib_state.view,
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
                            &mut lib_state.selected_keys,
                            p,
                            |key| {
                                lib_state
                                    .library
                                    .tracks_for_album(parent_ref, key, &lib_state.search_query)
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
                    CachedLibraryScreen::SavedPlaylists(playlists) => {
                        let row_height = 48.0;
                        ScrollArea::vertical()
                            .id_salt("velvetamp_lib_saved_playlists")
                            .auto_shrink([false, false])
                            .show_rows(ui, row_height, playlists.len(), |ui, row_range| {
                                for i in row_range {
                                    let pl = &playlists[i];
                                    let is_checked = lib_state.selected_keys.contains(&pl.key);
                                    let mut open_clicked = false;
                                    list_row_frame(is_checked, i, 10, 6, p).show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let mut checked = is_checked;
                                            if ui.checkbox(&mut checked, "").changed() {
                                                if checked {
                                                    lib_state.selected_keys.insert(pl.key.clone());
                                                } else {
                                                    lib_state.selected_keys.remove(&pl.key);
                                                }
                                            }
                                            let label_resp = ui
                                                .vertical(|ui| {
                                                    ui.label(
                                                        RichText::new(format!("🎶  {}", pl.key))
                                                            .strong()
                                                            .size(13.5)
                                                            .color(p.text_primary),
                                                    );
                                                    let summary = format_track_summary(
                                                        pl.track_count,
                                                        pl.total_duration,
                                                    );
                                                    ui.label(
                                                        RichText::new(summary)
                                                            .size(11.0)
                                                            .color(p.text_muted),
                                                    );
                                                })
                                                .response
                                                .interact(Sense::click());
                                            if label_resp.clicked() {
                                                open_clicked = true;
                                            }

                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if ui
                                                        .small_button("✕")
                                                        .on_hover_text("Delete saved playlist")
                                                        .clicked()
                                                    {
                                                        delete_saved_playlist =
                                                            Some(pl.key.clone());
                                                    }
                                                    if ui.small_button("Tracks ›").clicked() {
                                                        open_clicked = true;
                                                    }
                                                    if ui
                                                        .small_button("+")
                                                        .on_hover_text("Add to Playlist")
                                                        .clicked()
                                                    {
                                                        let batch: Vec<Track> = lib_state
                                                            .library
                                                            .saved_playlist_track_indices(
                                                                &pl.key,
                                                                &lib_state.search_query,
                                                            )
                                                            .into_iter()
                                                            .filter_map(|idx| {
                                                                lib_state.library.tracks.get(idx)
                                                            })
                                                            .map(LibraryTrack::to_track)
                                                            .collect();
                                                        add_batch = Some((batch, false));
                                                    }
                                                    if ui
                                                        .small_button("▶")
                                                        .on_hover_text("Play saved playlist")
                                                        .clicked()
                                                    {
                                                        let batch: Vec<Track> = lib_state
                                                            .library
                                                            .saved_playlist_track_indices(
                                                                &pl.key,
                                                                &lib_state.search_query,
                                                            )
                                                            .into_iter()
                                                            .filter_map(|idx| {
                                                                lib_state.library.tracks.get(idx)
                                                            })
                                                            .map(LibraryTrack::to_track)
                                                            .collect();
                                                        play_batch = Some(batch);
                                                    }
                                                },
                                            );
                                        });
                                    });
                                    if open_clicked {
                                        nav_to = Some(LibraryNavLevel::SavedPlaylistTracks {
                                            name: pl.key.clone(),
                                        });
                                    }
                                }
                            });
                    }
                    CachedLibraryScreen::RadioStations => {}
                    CachedLibraryScreen::TrackIndices(indices) => {
                        render_virtualized_tracks(
                            ui,
                            &lib_state.library,
                            indices,
                            &mut lib_state.selected_keys,
                            p,
                            &mut play_batch,
                            &mut add_batch,
                            &mut toggle_fav_path,
                        );
                    }
                }
            }

            if nav_reset {
                self.library_ui.reset_nav();
            } else if nav_back {
                self.library_ui.navigate_back();
            } else if let Some(next) = nav_to {
                self.library_ui.navigate_to(next);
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
            if let Some(name) = delete_saved_playlist
                && self.library_ui.library.delete_named_playlist(&name)
            {
                self.save_library_async();
                self.status_toast = Some(format!("Deleted saved playlist \"{name}\"."));
            }
            if let Some(paths) = scan_album_rg_paths {
                self.start_album_replaygain_scan(paths);
            }
        });
    }

    fn render_radio_panel(&mut self, ui: &mut egui::Ui, p: ThemePalette) {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.radio_name)
                    .hint_text("Station name...")
                    .desired_width(140.0),
            );
            ui.add(
                TextEdit::singleline(&mut self.radio_url)
                    .hint_text("https://stream-url/...")
                    .desired_width(240.0),
            );
            ui.add(
                TextEdit::singleline(&mut self.radio_genre)
                    .hint_text("Genre (optional)")
                    .desired_width(110.0),
            );
            let can_add =
                !self.radio_name.trim().is_empty() && !self.radio_url.trim().is_empty();
            if ui
                .add_enabled(can_add, Button::new("+ Add Station"))
                .clicked()
            {
                let name = self.radio_name.trim().to_string();
                let url = self.radio_url.trim().to_string();
                let genre = {
                    let g = self.radio_genre.trim();
                    if g.is_empty() {
                        None
                    } else {
                        Some(g.to_string())
                    }
                };
                self.library_ui
                    .library
                    .add_radio_station(name, url, genre);
                self.save_library_async();
                self.radio_name.clear();
                self.radio_url.clear();
                self.radio_genre.clear();
            }
            if ui
                .button("+ Load Starter Radio")
                .on_hover_text("Add curated free SomaFM Icecast MP3 stations")
                .clicked()
            {
                for (name, url, genre) in [
                    (
                        "SomaFM: Groove Salad",
                        "https://ice1.somafm.com/groovesalad-128-mp3",
                        "Ambient / Downtempo",
                    ),
                    (
                        "SomaFM: Drone Zone",
                        "https://ice1.somafm.com/dronezone-128-mp3",
                        "Ambient Space",
                    ),
                    (
                        "SomaFM: Space Station",
                        "https://ice1.somafm.com/spacestation-128-mp3",
                        "Spaced-Out Electronica",
                    ),
                ] {
                    self.library_ui.library.add_radio_station(
                        name,
                        url,
                        Some(genre.to_string()),
                    );
                }
                self.save_library_async();
                self.status_toast = Some("Added SomaFM starter radio stations.".to_string());
            }
        });

        ui.add_space(6.0);

        card_frame(p, 10).show(ui, |ui| {
            let query = self.library_ui.search_query.trim().to_lowercase();
            let stations: Vec<RadioStation> = self
                .library_ui
                .library
                .radio_stations
                .iter()
                .filter(|s| {
                    query.is_empty()
                        || s.name.to_lowercase().contains(&query)
                        || s.url.to_lowercase().contains(&query)
                        || s.genre
                            .as_deref()
                            .is_some_and(|g| g.to_lowercase().contains(&query))
                })
                .cloned()
                .collect();

            if stations.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new(
                            "No Internet Radio stations saved yet.\nAdd any HTTP/HTTPS MP3/OGG/AAC stream URL above or click \"+ Load Starter Radio\".",
                        )
                        .color(p.text_muted)
                        .size(13.0),
                    );
                });
                return;
            }

            let mut tune_in: Option<(String, String)> = None;
            let mut remove_url: Option<String> = None;

            ScrollArea::vertical()
                .id_salt("velvetamp_radio_stations")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (i, st) in stations.iter().enumerate() {
                        list_row_frame(false, i, 10, 6, p).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(format!("📻  {}", st.name))
                                            .strong()
                                            .size(13.5)
                                            .color(p.text_primary),
                                    );
                                    let sub = match st.genre.as_deref() {
                                        Some(g) if !g.is_empty() => format!("{g}  •  {}", st.url),
                                        _ => st.url.clone(),
                                    };
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(sub).size(11.0).color(p.text_muted),
                                        )
                                        .truncate(),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .small_button("✕")
                                        .on_hover_text("Remove station")
                                        .clicked()
                                    {
                                        remove_url = Some(st.url.clone());
                                    }
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("▶ Tune In")
                                                    .strong()
                                                    .size(11.5)
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(p.accent_primary)
                                            .min_size(vec2(74.0, 24.0)),
                                        )
                                        .clicked()
                                    {
                                        tune_in = Some((st.name.clone(), st.url.clone()));
                                    }
                                });
                            });
                        });
                    }
                });

            if let Some((name, url)) = tune_in {
                match self
                    .controller
                    .execute(PlayerCommand::PlayStream { name: name.clone(), url })
                {
                    Ok(()) => {
                        self.status_toast = Some(format!("Tuned in to {name}."));
                    }
                    Err(e) => {
                        self.status_toast = Some(format!("Stream error: {e}"));
                    }
                }
            }
            if let Some(url) = remove_url
                && self.library_ui.library.remove_radio_station(&url)
            {
                self.save_library_async();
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
                let mut open_clicked = false;
                list_row_frame(is_checked, i, 10, 6, p).show(ui, |ui| {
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
                                    let count_dur = format_track_summary(
                                        group.track_count,
                                        group.total_duration,
                                    );
                                    let meta = match group.subtitle.as_deref() {
                                        Some(s) if !s.is_empty() => format!("{s}  •  {count_dur}"),
                                        _ => count_dur,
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

                let resp = list_row_frame(is_checked, pos, 8, 5, p).show(ui, |ui| {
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
                                .metadata
                                .track_number
                                .map(|n| format!("{n:02}"))
                                .unwrap_or_else(|| format!("{:02}", pos + 1));
                            ui.label(
                                RichText::new(num)
                                    .monospace()
                                    .size(11.5)
                                    .color(p.text_muted),
                            );

                            if favorite_star_button(ui, track.favorite, 13.5, p) {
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
