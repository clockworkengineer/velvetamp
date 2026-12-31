use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use eframe::egui::{
    self, Align, Button, Color32, ColorImage, CornerRadius, Frame, Key, Layout, Margin,
    ProgressBar, RichText, Stroke, TextureHandle, TextureOptions, ViewportCommand, vec2,
};
use velvetamp_audio::{RodioBackend, extract_cover_art, read_track_from_path};
use velvetamp_core::{
    LibraryView, MusicLibrary, PlaybackState, PlayerCommand, PlayerController, PlayerSnapshot,
    SUPPORTED_EXTENSIONS, SessionState, Track, TrackId, is_m3u_path, is_supported_audio_path,
    load_m3u_file, save_m3u_file,
};

use crate::scanner::{ActiveScan, BackgroundLibrarySaver, ScanEvent, spawn_folder_scan};
use crate::theme::{ThemeId, apply_theme};
use crate::ui::library::{LibraryNavLevel, LibraryScreenCache};
use crate::ui::playlist::PlaylistFilterCache;
use crate::visualizer::VisualizerMode;

pub const DEFAULT_FULL_WINDOW_SIZE: [f32; 2] = [860.0, 680.0];
pub const MIN_FULL_WINDOW_SIZE: [f32; 2] = [640.0, 320.0];
pub const MINI_WINDOW_WIDTH: f32 = 680.0;
pub const MINI_WINDOW_HEIGHT: f32 = 272.0;
pub const MINI_WINDOW_EQ_HEIGHT: f32 = 468.0;

pub fn mini_window_size(eq_open: bool) -> [f32; 2] {
    [
        MINI_WINDOW_WIDTH,
        if eq_open {
            MINI_WINDOW_EQ_HEIGHT
        } else {
            MINI_WINDOW_HEIGHT
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum MainTab {
    #[default]
    Playlist,
    Library,
}

impl MainTab {
    fn id_str(self) -> &'static str {
        match self {
            Self::Playlist => "playlist",
            Self::Library => "library",
        }
    }

    fn from_id_str(s: &str) -> Self {
        match s {
            "library" => Self::Library,
            _ => Self::Playlist,
        }
    }
}

pub struct VelvetAmpApp {
    pub(crate) controller: PlayerController<RodioBackend>,
    pub(crate) library: MusicLibrary,
    library_saver: BackgroundLibrarySaver,
    pub(crate) active_tab: MainTab,
    pub(crate) library_view: LibraryView,
    pub(crate) library_nav: LibraryNavLevel,
    library_nav_history: Vec<LibraryNavLevel>,
    pub(crate) selected_library_keys: HashSet<String>,
    pub(crate) library_search_query: String,
    pub(crate) library_cache: LibraryScreenCache,
    pub(crate) playlist_cache: PlaylistFilterCache,
    pub(crate) active_scan: Option<ActiveScan>,
    pub(crate) search_query: String,
    pub(crate) favorites_only: bool,
    pub(crate) seeking_secs: Option<f64>,
    pub(crate) theme_id: ThemeId,
    applied_theme: Option<ThemeId>,
    pub(crate) visualizer_mode: VisualizerMode,
    pub(crate) show_eq_drawer: bool,
    pub(crate) show_remaining_time: bool,
    pub(crate) compact_mode: bool,
    saved_full_window_size: [f32; 2],
    saved_window_pos: Option<[f32; 2]>,
    saved_full_maximized: bool,
    applied_window_mode: Option<(bool, bool)>,
    pub(crate) show_shortcuts_modal: bool,
    pub(crate) inspector_track_idx: Option<usize>,
    pub(crate) status_toast: Option<String>,
    last_window_title: String,
    last_played_track_id: Option<TrackId>,
    cover_cache_track_id: Option<TrackId>,
    pub(crate) cover_texture: Option<TextureHandle>,
    pub(crate) focus_search_next_frame: bool,
}

impl VelvetAmpApp {
    pub fn new(initial_paths: Vec<PathBuf>) -> Self {
        let backend = RodioBackend::new();
        let mut controller = PlayerController::new(backend);

        let mut theme_id = ThemeId::VelvetMidnight;
        let mut visualizer_mode = VisualizerMode::Spectrum;
        let mut show_remaining_time = false;
        let mut show_eq_drawer = false;
        let mut compact_mode = false;
        let mut saved_full_window_size = DEFAULT_FULL_WINDOW_SIZE;
        let mut saved_window_pos = None;
        let mut saved_full_maximized = false;
        let mut active_tab = MainTab::Playlist;
        let mut library_view = LibraryView::ByArtist;
        let mut restored_favorites: HashSet<PathBuf> = HashSet::new();
        let mut restored_paths: Vec<PathBuf> = Vec::new();
        let mut restored_index: Option<usize> = None;

        let library_path = MusicLibrary::default_path();
        let library = library_path
            .as_deref()
            .and_then(|p| MusicLibrary::load_from_path(p).ok())
            .unwrap_or_default();

        if let Some(path) = SessionState::default_path()
            && let Ok(session) = SessionState::load_from_path(&path)
        {
            let _ = controller.execute(PlayerCommand::SetVolume(session.volume));
            if session.muted {
                let _ = controller.execute(PlayerCommand::ToggleMute);
            }
            let _ = controller.execute(PlayerCommand::SetRepeat(session.repeat));
            if session.shuffle {
                let _ = controller.execute(PlayerCommand::ToggleShuffle);
            }
            let _ = controller.execute(PlayerCommand::SetDsp(session.dsp));

            theme_id = ThemeId::from_id_str(&session.theme_id);
            visualizer_mode = VisualizerMode::from_id_str(&session.visualizer_mode);
            show_remaining_time = session.show_remaining_time;
            show_eq_drawer = session.show_eq_drawer;
            compact_mode = session.compact_mode;
            if let Some([w, h]) = session.window_size {
                saved_full_window_size = [
                    w.max(MIN_FULL_WINDOW_SIZE[0]),
                    h.max(MIN_FULL_WINDOW_SIZE[1]),
                ];
            }
            saved_window_pos = session.window_pos;
            saved_full_maximized = session.window_maximized;
            active_tab = MainTab::from_id_str(&session.active_tab);
            library_view = session.library_view;
            restored_favorites = session.favorite_paths.into_iter().collect();
            restored_paths = session.playlist_paths;
            restored_index = session.current_index;
        }

        let mut app = Self {
            controller,
            library,
            library_saver: BackgroundLibrarySaver::new(library_path),
            active_tab,
            library_view,
            library_nav: LibraryNavLevel::Root,
            library_nav_history: Vec::new(),
            selected_library_keys: HashSet::new(),
            library_search_query: String::new(),
            library_cache: LibraryScreenCache::default(),
            playlist_cache: PlaylistFilterCache::default(),
            active_scan: None,
            search_query: String::new(),
            favorites_only: false,
            seeking_secs: None,
            theme_id,
            applied_theme: None,
            visualizer_mode,
            show_eq_drawer,
            show_remaining_time,
            compact_mode,
            saved_full_window_size,
            saved_window_pos,
            saved_full_maximized,
            applied_window_mode: Some((compact_mode, show_eq_drawer)),
            show_shortcuts_modal: false,
            inspector_track_idx: None,
            status_toast: None,
            last_window_title: String::from("VelvetAmp"),
            last_played_track_id: None,
            cover_cache_track_id: None,
            cover_texture: None,
            focus_search_next_frame: false,
        };

        if !initial_paths.is_empty() {
            app.ingest_paths(&initial_paths, true);
        } else if !restored_paths.is_empty() {
            let existing: Vec<PathBuf> = restored_paths.into_iter().filter(|p| p.exists()).collect();
            let mut restored_tracks = Vec::with_capacity(existing.len());
            for p in existing {
                let mut track = if let Some(lib_track) = app.library.get_by_path(&p) {
                    lib_track.to_track()
                } else {
                    read_track_from_path(&p)
                };
                if restored_favorites.contains(&track.path) || app.library.is_favorite(&track.path) {
                    track.favorite = true;
                }
                restored_tracks.push(track);
            }
            if !restored_tracks.is_empty() {
                app.controller.add_tracks(restored_tracks);
            }
            if let Some(idx) = restored_index
                && idx < app.controller.playlist().len()
            {
                let _ = app.controller.playlist_mut().select(idx);
            }
        }

        app
    }

    pub(crate) fn save_library_async(&self) {
        self.library_saver.enqueue(&self.library);
    }

    fn save_session_sync(&self) {
        if let Some(path) = MusicLibrary::default_path() {
            let _ = self.library.save_to_path(&path);
        }
        let Some(path) = SessionState::default_path() else {
            return;
        };
        let session = SessionState {
            volume: self.controller.volume(),
            muted: self.controller.is_muted(),
            repeat: self.controller.playlist().repeat_mode(),
            shuffle: self.controller.playlist().is_shuffle(),
            dsp: self.controller.dsp(),
            theme_id: self.theme_id.id_str().to_string(),
            visualizer_mode: self.visualizer_mode.id_str().to_string(),
            show_remaining_time: self.show_remaining_time,
            show_eq_drawer: self.show_eq_drawer,
            compact_mode: self.compact_mode,
            window_size: Some(self.saved_full_window_size),
            window_pos: self.saved_window_pos,
            window_maximized: self.saved_full_maximized,
            active_tab: self.active_tab.id_str().to_string(),
            library_view: self.library_view,
            playlist_paths: self
                .controller
                .playlist()
                .tracks()
                .iter()
                .map(|t| t.path.clone())
                .collect(),
            favorite_paths: self
                .controller
                .playlist()
                .tracks()
                .iter()
                .filter(|t| t.favorite)
                .map(|t| t.path.clone())
                .collect(),
            current_index: self.controller.playlist().current_index(),
        };
        let _ = session.save_to_path(&path);
    }

    fn ingest_paths(&mut self, paths: &[PathBuf], autoplay_if_idle: bool) {
        let was_empty = self.controller.playlist().is_empty();
        let mut loaded_tracks = Vec::new();
        let mut folders_to_scan = Vec::new();

        for path in paths {
            if path.is_dir() {
                self.library.add_watched_folder(path.clone());
                folders_to_scan.push(path.clone());
            } else if path.is_file() && is_m3u_path(path) {
                if let Ok(entries) = load_m3u_file(path) {
                    for entry in entries {
                        if entry.is_file() && is_supported_audio_path(&entry) {
                            loaded_tracks.push(read_track_from_path(&entry));
                        }
                    }
                }
            } else if path.is_file() && is_supported_audio_path(path) {
                loaded_tracks.push(read_track_from_path(path));
            }
        }

        if !loaded_tracks.is_empty() {
            for track in &mut loaded_tracks {
                if self.library.is_favorite(&track.path) {
                    track.favorite = true;
                }
            }
            self.library.upsert_tracks(loaded_tracks.iter());
            self.save_library_async();

            self.controller.add_tracks(loaded_tracks);
            if autoplay_if_idle && was_empty {
                let _ = self.controller.execute(PlayerCommand::PlayIndex(0));
            }
        }

        if !folders_to_scan.is_empty() {
            self.save_library_async();
            self.start_folder_scan(folders_to_scan, false, true, autoplay_if_idle);
        }
    }

    fn start_folder_scan(
        &mut self,
        folders: Vec<PathBuf>,
        prune_missing: bool,
        add_to_playlist: bool,
        autoplay_if_idle: bool,
    ) {
        if folders.is_empty() {
            return;
        }
        if self.active_scan.is_some() {
            self.status_toast = Some("A folder scan is already in progress.".to_string());
            return;
        }
        self.active_scan = Some(spawn_folder_scan(
            folders,
            prune_missing,
            add_to_playlist,
            autoplay_if_idle,
        ));
    }

    fn poll_active_scan(&mut self) {
        let mut finished_payload: Option<(Vec<Track>, bool, bool, bool, bool)> = None;

        if let Some(scan) = &mut self.active_scan {
            while let Ok(ev) = scan.rx.try_recv() {
                match ev {
                    ScanEvent::Discovering {
                        files_found,
                        current_dir,
                    } => {
                        scan.discovering = true;
                        scan.files_found = files_found;
                        scan.status_detail = current_dir;
                    }
                    ScanEvent::Progress {
                        completed,
                        total,
                        current_file,
                    } => {
                        scan.discovering = false;
                        scan.completed = completed;
                        scan.total = total;
                        scan.status_detail = current_file;
                    }
                    ScanEvent::Finished {
                        tracks,
                        prune_missing,
                        add_to_playlist,
                        autoplay_if_idle,
                        cancelled,
                    } => {
                        finished_payload = Some((
                            tracks,
                            prune_missing,
                            add_to_playlist,
                            autoplay_if_idle,
                            cancelled,
                        ));
                    }
                }
            }
        }

        if let Some((mut tracks, prune_missing, add_to_playlist, autoplay_if_idle, cancelled)) =
            finished_payload
        {
            self.active_scan = None;
            for track in &mut tracks {
                if self.library.is_favorite(&track.path) {
                    track.favorite = true;
                }
            }
            let scanned_count = tracks.len();
            let added = self.library.upsert_tracks(tracks.iter());
            let removed = if prune_missing && !cancelled {
                self.library.prune_missing()
            } else {
                0
            };
            self.save_library_async();

            if add_to_playlist && !tracks.is_empty() {
                let was_empty = self.controller.playlist().is_empty();
                self.controller.add_tracks(tracks);
                if autoplay_if_idle && was_empty {
                    let _ = self.controller.execute(PlayerCommand::PlayIndex(0));
                }
            }

            self.status_toast = Some(if cancelled {
                format!(
                    "Scan cancelled after {scanned_count} track(s) ({added} added to Library)."
                )
            } else if prune_missing {
                format!(
                    "Library synced: {} total ({added} added, {removed} removed).",
                    self.library.len()
                )
            } else {
                format!(
                    "Scan complete: {scanned_count} track(s) scanned ({added} new in Library)."
                )
            });
        }
    }

    pub(crate) fn add_library_folder_dialog(&mut self) {
        #[cfg(not(target_os = "android"))]
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Add Music Folder to Persistent Library")
            .pick_folder()
        {
            self.library.add_watched_folder(folder.clone());
            self.save_library_async();
            self.start_folder_scan(vec![folder], false, false, false);
        }
        #[cfg(target_os = "android")]
        {
            self.open_folder_dialog();
        }
    }

    pub(crate) fn rescan_library_folders(&mut self) {
        let folders = self.library.watched_folders.clone();
        if !folders.is_empty() {
            self.start_folder_scan(folders, true, false, false);
        }
    }

    pub(crate) fn play_library_tracks(&mut self, tracks: Vec<Track>) {
        if tracks.is_empty() {
            return;
        }
        self.controller.clear_playlist();
        self.controller.add_tracks(tracks);
        let _ = self.controller.execute(PlayerCommand::PlayIndex(0));
    }

    pub(crate) fn enqueue_library_tracks(&mut self, tracks: Vec<Track>, queue_next: bool) {
        if tracks.is_empty() {
            return;
        }
        let start_idx = self.controller.playlist().len();
        let count = tracks.len();
        self.controller.add_tracks(tracks);
        if queue_next {
            for offset in 0..count {
                let _ = self
                    .controller
                    .execute(PlayerCommand::EnqueueNext(start_idx + offset));
            }
        }
    }

    pub(crate) fn sync_favorite_by_path(&mut self, path: &Path, fav: bool) {
        self.library.set_favorite(path, fav);
        for idx in 0..self.controller.playlist().len() {
            if let Some(t) = self.controller.playlist_mut().get_mut(idx)
                && t.path == path
            {
                t.favorite = fav;
            }
        }
        self.save_library_async();
    }

    pub(crate) fn navigate_library_to(&mut self, next: LibraryNavLevel) {
        self.library_nav_history.push(self.library_nav.clone());
        self.library_nav = next;
        self.selected_library_keys.clear();
    }

    pub(crate) fn navigate_library_back(&mut self) {
        if let Some(prev) = self.library_nav_history.pop() {
            self.library_nav = prev;
        } else {
            self.library_nav = LibraryNavLevel::Root;
        }
        self.selected_library_keys.clear();
    }

    pub(crate) fn reset_library_nav(&mut self) {
        self.library_nav = LibraryNavLevel::Root;
        self.library_nav_history.clear();
        self.selected_library_keys.clear();
    }

    #[cfg(not(target_os = "android"))]
    pub(crate) fn open_files_dialog(&mut self) {
        let mut exts: Vec<&str> = SUPPORTED_EXTENSIONS.to_vec();
        exts.push("m3u");
        exts.push("m3u8");
        if let Some(files) = rfd::FileDialog::new()
            .set_title("Add Audio Files or Playlists to VelvetAmp")
            .add_filter("Audio & Playlists", &exts)
            .pick_files()
        {
            self.ingest_paths(&files, true);
        }
    }

    #[cfg(target_os = "android")]
    pub(crate) fn open_files_dialog(&mut self) {
        self.open_folder_dialog();
    }

    #[cfg(not(target_os = "android"))]
    pub(crate) fn open_folder_dialog(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Add Folder to VelvetAmp")
            .pick_folder()
        {
            self.ingest_paths(&[folder], true);
        }
    }

    #[cfg(target_os = "android")]
    pub(crate) fn open_folder_dialog(&mut self) {
        let mut scanned = Vec::new();
        for dir in [
            "/storage/emulated/0/Music",
            "/storage/emulated/0/Download",
            "/sdcard/Music",
        ] {
            let p = PathBuf::from(dir);
            if p.is_dir() {
                scanned.push(p);
            }
        }
        if scanned.is_empty() {
            self.status_toast =
                Some("Grant audio storage permission to scan /sdcard/Music.".to_string());
        } else {
            self.ingest_paths(&scanned, true);
        }
    }

    #[cfg(not(target_os = "android"))]
    pub(crate) fn import_m3u_dialog(&mut self) {
        if let Some(file) = rfd::FileDialog::new()
            .set_title("Import M3U / M3U8 Playlist")
            .add_filter("M3U Playlists", &["m3u", "m3u8"])
            .pick_file()
        {
            self.ingest_paths(&[file], false);
            self.status_toast = Some("Imported M3U playlist.".to_string());
        }
    }

    #[cfg(target_os = "android")]
    pub(crate) fn import_m3u_dialog(&mut self) {
        self.status_toast = Some("M3U import via file picker is available on desktop.".to_string());
    }

    #[cfg(not(target_os = "android"))]
    pub(crate) fn export_m3u_dialog(&mut self) {
        if let Some(file) = rfd::FileDialog::new()
            .set_title("Export Playlist as M3U8")
            .set_file_name("velvetamp_playlist.m3u8")
            .add_filter("M3U8 Playlist", &["m3u8"])
            .save_file()
        {
            match save_m3u_file(&file, self.controller.playlist().tracks()) {
                Ok(()) => {
                    self.status_toast = Some(format!("Saved playlist to {}", file.display()));
                }
                Err(e) => {
                    self.status_toast = Some(format!("Export failed: {e}"));
                }
            }
        }
    }

    #[cfg(target_os = "android")]
    pub(crate) fn export_m3u_dialog(&mut self) {
        let out = PathBuf::from("/storage/emulated/0/Music/velvetamp_playlist.m3u8");
        match save_m3u_file(&out, self.controller.playlist().tracks()) {
            Ok(()) => self.status_toast = Some(format!("Saved playlist to {}", out.display())),
            Err(e) => self.status_toast = Some(format!("Export failed: {e}")),
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.ingest_paths(&dropped, true);
        }
    }

    fn refresh_cover_art(&mut self, ctx: &egui::Context) {
        let current = self
            .controller
            .playlist()
            .current_track()
            .map(|t| (t.id, t.path.clone()));

        match current {
            None => {
                self.cover_cache_track_id = None;
                self.cover_texture = None;
            }
            Some((id, path)) if self.cover_cache_track_id != Some(id) => {
                self.cover_cache_track_id = Some(id);
                self.cover_texture = extract_cover_art(&path, 256).map(|art| {
                    let img = ColorImage::from_rgba_unmultiplied(
                        [art.width, art.height],
                        &art.rgba,
                    );
                    ctx.load_texture("velvetamp_cover_art", img, TextureOptions::LINEAR)
                });
            }
            _ => {}
        }
    }

    fn update_window_title(&mut self, ctx: &egui::Context, snap: &PlayerSnapshot) {
        let desired = if let Some(track) = self.controller.playlist().current_track() {
            let prefix = match snap.state {
                PlaybackState::Playing => "▶ ",
                PlaybackState::Paused => "❚❚ ",
                PlaybackState::Stopped => "",
            };
            format!(
                "{prefix}{} — {}  |  VelvetAmp",
                track.display_title(),
                track.display_artist()
            )
        } else {
            "VelvetAmp".to_string()
        };

        if desired != self.last_window_title {
            self.last_window_title = desired.clone();
            ctx.send_viewport_cmd(ViewportCommand::Title(desired));
        }
    }

    fn track_window_geometry(&mut self, ctx: &egui::Context) {
        ctx.input(|i| {
            let vp = i.viewport();
            if vp.minimized == Some(true) {
                return;
            }
            if let Some(outer) = vp.outer_rect {
                let x = outer.min.x;
                let y = outer.min.y;
                if x.is_finite() && y.is_finite() && x > -4000.0 && y > -4000.0 {
                    self.saved_window_pos = Some([x, y]);
                }
            }
            if !self.compact_mode {
                let maximized = vp.maximized.unwrap_or(false);
                self.saved_full_maximized = maximized;
                if !maximized
                    && let Some(inner) = vp.inner_rect
                {
                    let w = inner.width();
                    let h = inner.height();
                    if w >= MIN_FULL_WINDOW_SIZE[0] && h >= MIN_FULL_WINDOW_SIZE[1] {
                        self.saved_full_window_size = [w, h];
                    }
                }
            }
        });
    }

    fn sync_window_mode(&mut self, ctx: &egui::Context) {
        let desired = (self.compact_mode, self.show_eq_drawer);
        if self.applied_window_mode == Some(desired) {
            return;
        }
        let was_compact = self.applied_window_mode.is_some_and(|(c, _)| c);
        self.applied_window_mode = Some(desired);

        if self.compact_mode {
            let mini = mini_window_size(self.show_eq_drawer);
            let mini_vec = vec2(mini[0], mini[1]);
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(ViewportCommand::Resizable(false));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(mini_vec));
            ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(mini_vec));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(mini_vec));
        } else if was_compact {
            ctx.send_viewport_cmd(ViewportCommand::Resizable(true));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(
                MIN_FULL_WINDOW_SIZE[0],
                MIN_FULL_WINDOW_SIZE[1],
            )));
            ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(vec2(10_000.0, 10_000.0)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(
                self.saved_full_window_size[0],
                self.saved_full_window_size[1],
            )));
            if self.saved_full_maximized {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }

        let mut commands = Vec::new();
        ctx.input(|i| {
            let shift = i.modifiers.shift;
            if i.key_pressed(Key::Space) {
                commands.push(PlayerCommand::TogglePlayPause);
            }
            if i.key_pressed(Key::ArrowRight) {
                commands.push(PlayerCommand::SeekRelativeSecs(if shift { 15 } else { 5 }));
            }
            if i.key_pressed(Key::ArrowLeft) {
                commands.push(PlayerCommand::SeekRelativeSecs(if shift { -15 } else { -5 }));
            }
            if i.key_pressed(Key::ArrowUp) {
                let vol = (self.controller.volume() + 0.05).min(1.0);
                commands.push(PlayerCommand::SetVolume(vol));
            }
            if i.key_pressed(Key::ArrowDown) {
                let vol = (self.controller.volume() - 0.05).max(0.0);
                commands.push(PlayerCommand::SetVolume(vol));
            }
            if i.key_pressed(Key::N) {
                commands.push(PlayerCommand::Next);
            }
            if i.key_pressed(Key::P) {
                commands.push(PlayerCommand::Previous);
            }
            if i.key_pressed(Key::M) {
                commands.push(PlayerCommand::ToggleMute);
            }
            if i.key_pressed(Key::S) {
                commands.push(PlayerCommand::ToggleShuffle);
            }
            if i.key_pressed(Key::R) {
                commands.push(PlayerCommand::CycleRepeat);
            }
            if i.key_pressed(Key::A) {
                commands.push(PlayerCommand::CycleAbLoop);
            }
            if i.key_pressed(Key::E) {
                self.show_eq_drawer = !self.show_eq_drawer;
            }
            if i.key_pressed(Key::V) {
                self.visualizer_mode = self.visualizer_mode.cycle();
            }
            if i.key_pressed(Key::T) {
                self.theme_id = self.theme_id.cycle();
            }
            if i.key_pressed(Key::C) {
                self.compact_mode = !self.compact_mode;
            }
            if i.key_pressed(Key::F) {
                self.focus_search_next_frame = true;
            }
            if i.key_pressed(Key::L) {
                self.active_tab = match self.active_tab {
                    MainTab::Playlist => MainTab::Library,
                    MainTab::Library => MainTab::Playlist,
                };
            }
            if self.active_tab == MainTab::Library
                && (i.key_pressed(Key::Backspace)
                    || (i.modifiers.alt && i.key_pressed(Key::ArrowLeft)))
                && self.library_nav != LibraryNavLevel::Root
            {
                self.navigate_library_back();
            }
            if i.key_pressed(Key::I) {
                if self.inspector_track_idx.is_some() {
                    self.inspector_track_idx = None;
                } else {
                    self.inspector_track_idx = self.controller.playlist().current_index();
                }
            }
            if i.key_pressed(Key::Slash) && shift {
                self.show_shortcuts_modal = !self.show_shortcuts_modal;
            }
        });

        for cmd in commands {
            let _ = self.controller.execute(cmd);
        }
    }
}

impl eframe::App for VelvetAmpApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let palette = self.theme_id.palette();
        if self.applied_theme != Some(self.theme_id) {
            apply_theme(ctx, palette);
            self.applied_theme = Some(self.theme_id);
        }

        self.track_window_geometry(ctx);
        self.controller.tick();
        self.poll_active_scan();
        self.handle_dropped_files(ctx);
        self.handle_shortcuts(ctx);
        self.refresh_cover_art(ctx);

        let snap = self.controller.snapshot();
        self.update_window_title(ctx, &snap);

        if snap.state == PlaybackState::Playing
            && let Some(track) = self.controller.playlist().current_track()
            && self.last_played_track_id != Some(track.id)
        {
            let id = track.id;
            let path = track.path.clone();
            self.last_played_track_id = Some(id);
            self.library.record_play(&path);
            self.save_library_async();
        }

        if snap.state == PlaybackState::Playing
            || snap.sleep_remaining.is_some()
            || self.active_scan.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(33));
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(palette.bg_deep).inner_margin(Margin::same(14)))
            .show(ctx, |ui| {
                if let Some(err) = &snap.last_error {
                    Frame::new()
                        .fill(palette.error_bg)
                        .stroke(Stroke::new(1.0_f32, palette.accent_primary))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("⚠ {err}")).color(Color32::WHITE));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Dismiss").clicked() {
                                        self.controller.clear_error();
                                    }
                                });
                            });
                        });
                    ui.add_space(8.0);
                }

                if let Some(scan) = &self.active_scan {
                    let mut cancel_clicked = false;
                    Frame::new()
                        .fill(palette.bg_elevated)
                        .stroke(Stroke::new(1.0_f32, palette.accent_primary))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let header = if scan.discovering {
                                    format!(
                                        "Scanning folders... ({} audio files found)",
                                        scan.files_found
                                    )
                                } else {
                                    let pct = if scan.total > 0 {
                                        (scan.completed as f32 / scan.total as f32 * 100.0).round()
                                    } else {
                                        0.0
                                    };
                                    format!(
                                        "Indexing tags: {} / {} ({pct:.0}%)",
                                        scan.completed, scan.total
                                    )
                                };
                                ui.label(
                                    RichText::new(header)
                                        .strong()
                                        .size(12.0)
                                        .color(palette.accent_secondary),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&scan.status_detail)
                                            .size(11.0)
                                            .color(palette.text_muted),
                                    )
                                    .truncate(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Cancel").clicked() {
                                        cancel_clicked = true;
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            let bar = if scan.discovering || scan.total == 0 {
                                ProgressBar::new(0.0).animate(true)
                            } else {
                                let frac =
                                    (scan.completed as f32 / scan.total as f32).clamp(0.0, 1.0);
                                ProgressBar::new(frac).show_percentage()
                            };
                            ui.add(bar.desired_height(10.0).fill(palette.accent_primary));
                        });
                    if cancel_clicked {
                        scan.cancel.store(true, Ordering::Relaxed);
                    }
                    ui.add_space(8.0);
                }

                if let Some(msg) = self.status_toast.clone() {
                    Frame::new()
                        .fill(palette.bg_elevated)
                        .stroke(Stroke::new(1.0_f32, palette.accent_secondary))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(msg).color(palette.text_primary));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("✕").clicked() {
                                        self.status_toast = None;
                                    }
                                });
                            });
                        });
                    ui.add_space(8.0);
                }

                self.render_now_playing_deck(ui, &snap, palette);

                if self.show_eq_drawer {
                    ui.add_space(10.0);
                    self.render_eq_drawer(ui, &snap, palette);
                }

                if !self.compact_mode {
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        let pl_label = format!("📋 Playlist ({})", self.controller.playlist().len());
                        let lib_label = format!("📚 Library ({})", self.library.len());
                        let pl_fill = if self.active_tab == MainTab::Playlist {
                            palette.accent_primary
                        } else {
                            palette.bg_elevated
                        };
                        let lib_fill = if self.active_tab == MainTab::Library {
                            palette.accent_primary
                        } else {
                            palette.bg_elevated
                        };

                        if ui
                            .add(
                                Button::new(RichText::new(pl_label).strong().color(Color32::WHITE))
                                    .fill(pl_fill)
                                    .min_size(vec2(118.0, 26.0)),
                            )
                            .clicked()
                        {
                            self.active_tab = MainTab::Playlist;
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(lib_label).strong().color(Color32::WHITE),
                                )
                                .fill(lib_fill)
                                .min_size(vec2(118.0, 26.0)),
                            )
                            .on_hover_text(
                                "Persistent Music Library organized by Artist, Album, Genre, Year (L)",
                            )
                            .clicked()
                        {
                            self.active_tab = MainTab::Library;
                        }
                    });

                    ui.add_space(8.0);
                    match self.active_tab {
                        MainTab::Playlist => self.render_playlist(ui, &snap, palette),
                        MainTab::Library => self.render_library(ui, palette),
                    }
                }
            });

        self.render_modals(ctx, palette);
        self.sync_window_mode(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_session_sync();
    }
}

pub fn collect_cli_paths(args: impl Iterator<Item = String>) -> Vec<PathBuf> {
    args.skip(1)
        .map(PathBuf::from)
        .filter(|p| Path::new(p).exists())
        .collect()
}
