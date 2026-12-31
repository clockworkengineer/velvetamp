use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver},
};
use std::thread;
use std::time::Duration;

use eframe::egui::{
    self, Align, Button, Color32, ColorImage, ComboBox, CornerRadius, Frame, Key, Layout, Margin,
    ProgressBar, Rect, RichText, ScrollArea, Sense, Slider, Stroke, TextEdit, TextureHandle,
    TextureOptions, Vec2, ViewportCommand, pos2, vec2,
};
use velvetamp_audio::{RodioBackend, extract_cover_art, read_track_from_path};
use velvetamp_core::{
    EQ_BAND_LABELS, EQ_MAX_DB, EQ_MIN_DB, EqPreset, LibraryGroup, LibraryTrack, LibraryView,
    MusicLibrary, PlaybackState, PlayerCommand, PlayerController, PlayerSnapshot, PlaylistSortKey,
    RepeatMode, SUPPORTED_EXTENSIONS, SessionState, Track, TrackId, format_duration,
    format_file_size, is_m3u_path, is_supported_audio_path, load_m3u_file, save_m3u_file,
};

use crate::theme::{ThemeId, ThemePalette, apply_theme};
use crate::visualizer::{VisualizerMode, draw_visualizer};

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
enum MainTab {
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

/// Hierarchical navigation level inside the Windows Media Player–style Music Library.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum LibraryNavLevel {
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

/// Progress events emitted by the background folder scanner thread.
enum ScanEvent {
    Discovering {
        files_found: usize,
        current_dir: String,
    },
    Progress {
        completed: usize,
        total: usize,
        current_file: String,
    },
    Finished {
        tracks: Vec<Track>,
        prune_missing: bool,
        add_to_playlist: bool,
        autoplay_if_idle: bool,
        cancelled: bool,
    },
}

/// Active background scan job state tracked by the UI.
struct ActiveScan {
    rx: Receiver<ScanEvent>,
    cancel: Arc<AtomicBool>,
    discovering: bool,
    files_found: usize,
    completed: usize,
    total: usize,
    status_detail: String,
}

pub struct VelvetAmpApp {
    controller: PlayerController<RodioBackend>,
    library: MusicLibrary,
    active_tab: MainTab,
    library_view: LibraryView,
    library_nav: LibraryNavLevel,
    library_nav_history: Vec<LibraryNavLevel>,
    selected_library_keys: HashSet<String>,
    library_search_query: String,
    active_scan: Option<ActiveScan>,
    search_query: String,
    favorites_only: bool,
    seeking_secs: Option<f64>,
    theme_id: ThemeId,
    applied_theme: Option<ThemeId>,
    visualizer_mode: VisualizerMode,
    show_eq_drawer: bool,
    show_remaining_time: bool,
    compact_mode: bool,
    saved_full_window_size: [f32; 2],
    saved_window_pos: Option<[f32; 2]>,
    saved_full_maximized: bool,
    applied_window_mode: Option<(bool, bool)>,
    show_shortcuts_modal: bool,
    inspector_track_idx: Option<usize>,
    status_toast: Option<String>,
    last_window_title: String,
    last_played_track_id: Option<TrackId>,
    cover_cache_track_id: Option<TrackId>,
    cover_texture: Option<TextureHandle>,
    focus_search_next_frame: bool,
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

        let library = MusicLibrary::default_path()
            .and_then(|p| MusicLibrary::load_from_path(&p).ok())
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
            active_tab,
            library_view,
            library_nav: LibraryNavLevel::Root,
            library_nav_history: Vec::new(),
            selected_library_keys: HashSet::new(),
            library_search_query: String::new(),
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
            // Restore tracks from the persistent library cache instantly when available.
            let mut restored_tracks = Vec::with_capacity(existing.len());
            for p in existing {
                let mut track = if let Some(lib_track) =
                    app.library.tracks.iter().find(|t| t.path == p)
                {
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

    fn save_library(&self) {
        if let Some(path) = MusicLibrary::default_path() {
            let _ = self.library.save_to_path(&path);
        }
    }

    fn save_session(&self) {
        self.save_library();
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
            self.save_library();

            self.controller.add_tracks(loaded_tracks);
            if autoplay_if_idle && was_empty {
                let _ = self.controller.execute(PlayerCommand::PlayIndex(0));
            }
        }

        if !folders_to_scan.is_empty() {
            self.save_library();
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

        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);

        thread::spawn(move || {
            let mut discovered: Vec<PathBuf> = Vec::new();
            for folder in &folders {
                if cancel_worker.load(Ordering::Relaxed) {
                    break;
                }
                discover_audio_files_with_progress(folder, &mut discovered, &tx, &cancel_worker);
            }
            discovered.sort();

            let total = discovered.len();
            let mut tracks = Vec::with_capacity(total);
            let mut cancelled = cancel_worker.load(Ordering::Relaxed);

            for (idx, file) in discovered.into_iter().enumerate() {
                if cancel_worker.load(Ordering::Relaxed) {
                    cancelled = true;
                    break;
                }
                let file_name = file
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("audio file")
                    .to_string();
                let _ = tx.send(ScanEvent::Progress {
                    completed: idx + 1,
                    total,
                    current_file: file_name,
                });
                tracks.push(read_track_from_path(&file));
            }

            let _ = tx.send(ScanEvent::Finished {
                tracks,
                prune_missing,
                add_to_playlist,
                autoplay_if_idle,
                cancelled,
            });
        });

        self.active_scan = Some(ActiveScan {
            rx,
            cancel,
            discovering: true,
            files_found: 0,
            completed: 0,
            total: 0,
            status_detail: "Discovering audio files...".to_string(),
        });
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
            self.save_library();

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

    fn add_library_folder_dialog(&mut self) {
        #[cfg(not(target_os = "android"))]
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Add Music Folder to Persistent Library")
            .pick_folder()
        {
            self.library.add_watched_folder(folder.clone());
            self.save_library();
            self.start_folder_scan(vec![folder], false, false, false);
        }
        #[cfg(target_os = "android")]
        {
            self.open_folder_dialog();
        }
    }

    fn rescan_library_folders(&mut self) {
        let folders = self.library.watched_folders.clone();
        if folders.is_empty() {
            return;
        }
        self.start_folder_scan(folders, true, false, false);
    }

    fn play_library_tracks(&mut self, tracks: Vec<Track>) {
        if tracks.is_empty() {
            return;
        }
        self.controller.clear_playlist();
        self.controller.add_tracks(tracks);
        let _ = self.controller.execute(PlayerCommand::PlayIndex(0));
    }

    fn enqueue_library_tracks(&mut self, tracks: Vec<Track>, queue_next: bool) {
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

    fn sync_favorite_by_path(&mut self, path: &Path, fav: bool) {
        self.library.set_favorite(path, fav);
        for idx in 0..self.controller.playlist().len() {
            if let Some(t) = self.controller.playlist_mut().get_mut(idx)
                && t.path == path
            {
                t.favorite = fav;
            }
        }
        self.save_library();
    }

    fn navigate_library_to(&mut self, next: LibraryNavLevel) {
        self.library_nav_history.push(self.library_nav.clone());
        self.library_nav = next;
        self.selected_library_keys.clear();
    }

    fn navigate_library_back(&mut self) {
        if let Some(prev) = self.library_nav_history.pop() {
            self.library_nav = prev;
        } else {
            self.library_nav = LibraryNavLevel::Root;
        }
        self.selected_library_keys.clear();
    }

    fn reset_library_nav(&mut self) {
        self.library_nav = LibraryNavLevel::Root;
        self.library_nav_history.clear();
        self.selected_library_keys.clear();
    }

    #[cfg(not(target_os = "android"))]
    fn open_files_dialog(&mut self) {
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
    fn open_files_dialog(&mut self) {
        self.open_folder_dialog();
    }

    #[cfg(not(target_os = "android"))]
    fn open_folder_dialog(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Add Folder to VelvetAmp")
            .pick_folder()
        {
            self.ingest_paths(&[folder], true);
        }
    }

    #[cfg(target_os = "android")]
    fn open_folder_dialog(&mut self) {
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
    fn import_m3u_dialog(&mut self) {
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
    fn import_m3u_dialog(&mut self) {
        self.status_toast = Some("M3U import via file picker is available on desktop.".to_string());
    }

    #[cfg(not(target_os = "android"))]
    fn export_m3u_dialog(&mut self) {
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
    fn export_m3u_dialog(&mut self) {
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

    /// Captures live window size, outer position, and maximized state while in Full mode
    /// so the exact window layout can be restored after Mini mode or across app restarts.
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

    /// Applies OS window resizing and fixed-size locking when switching between
    /// Full mode and Mini window mode (or when toggling EQ inside Mini mode).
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

    fn render_now_playing_deck(
        &mut self,
        ui: &mut egui::Ui,
        snap: &PlayerSnapshot,
        p: ThemePalette,
    ) {
        Frame::new()
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0_f32, p.border_subtle))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                // Header row: Brand + stream badges + utility buttons
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("VELVETAMP")
                            .strong()
                            .size(14.5)
                            .color(p.accent_secondary),
                    );

                    if let Some(track) = self.controller.playlist().current_track() {
                        badge(ui, track.format.label(), p.accent_primary);
                        if let Some(br) = track.metadata.bitrate_kbps {
                            badge(ui, &format!("{br} kbps"), p.bg_elevated);
                        }
                        if let Some(sr) = track.metadata.sample_rate_hz {
                            badge(ui, &format!("{:.1} kHz", sr as f32 / 1000.0), p.bg_elevated);
                        }
                        if let Some(ch) = track.metadata.channels {
                            let ch_label = match ch {
                                1 => "MONO",
                                2 => "STEREO",
                                n => return_channel_label(n),
                            };
                            badge(ui, ch_label, p.bg_elevated);
                        }
                    } else {
                        ui.label(RichText::new("MPEG / AUDIO").size(10.5).color(p.text_muted));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(Button::new("?").min_size(vec2(24.0, 24.0)))
                            .on_hover_text("Keyboard Shortcuts (?)")
                            .clicked()
                        {
                            self.show_shortcuts_modal = !self.show_shortcuts_modal;
                        }

                        let mini_fill = if self.compact_mode {
                            p.accent_primary
                        } else {
                            p.bg_elevated
                        };
                        let mini_label = if self.compact_mode { "Full" } else { "Mini" };
                        if ui
                            .add(
                                Button::new(mini_label)
                                    .fill(mini_fill)
                                    .min_size(vec2(40.0, 24.0)),
                            )
                            .on_hover_text("Toggle Fixed-Size Mini Window / Full Window (C)")
                            .clicked()
                        {
                            self.compact_mode = !self.compact_mode;
                        }

                        // Sleep timer menu button
                        let sleep_label = if let Some(rem) = snap.sleep_remaining {
                            format!("💤 {}", format_duration(rem))
                        } else {
                            "💤".to_string()
                        };
                        ui.menu_button(
                            RichText::new(sleep_label).color(if snap.sleep_remaining.is_some() {
                                p.accent_secondary
                            } else {
                                p.text_primary
                            }),
                            |ui| {
                                ui.label(RichText::new("Sleep Timer").strong());
                                ui.separator();
                                for mins in [15_u64, 30, 45, 60, 90] {
                                    if ui.button(format!("{mins} minutes")).clicked() {
                                        let _ = self.controller.execute(
                                            PlayerCommand::SetSleepTimer(Some(Duration::from_secs(
                                                mins * 60,
                                            ))),
                                        );
                                        ui.close_menu();
                                    }
                                }
                                if snap.sleep_remaining.is_some() {
                                    ui.separator();
                                    if ui.button("Cancel Timer").clicked() {
                                        let _ = self
                                            .controller
                                            .execute(PlayerCommand::SetSleepTimer(None));
                                        ui.close_menu();
                                    }
                                }
                            },
                        );

                        // Theme menu button
                        ui.menu_button("🎨", |ui| {
                            ui.label(RichText::new("Theme").strong());
                            ui.separator();
                            for &tid in ThemeId::ALL {
                                if ui.selectable_label(self.theme_id == tid, tid.label()).clicked()
                                {
                                    self.theme_id = tid;
                                    ui.close_menu();
                                }
                            }
                        });

                        let eq_active = self.show_eq_drawer
                            || (snap.dsp.eq.enabled && !snap.dsp.eq.is_flat());
                        let eq_fill = if self.show_eq_drawer {
                            p.accent_primary
                        } else {
                            p.bg_elevated
                        };
                        if ui
                            .add(
                                Button::new(RichText::new("EQ").strong().color(if eq_active {
                                    Color32::WHITE
                                } else {
                                    p.text_muted
                                }))
                                .fill(eq_fill)
                                .min_size(vec2(36.0, 24.0)),
                            )
                            .on_hover_text("Toggle 10-Band Graphic Equalizer & FX (E)")
                            .clicked()
                        {
                            self.show_eq_drawer = !self.show_eq_drawer;
                        }

                        let (status_text, status_color) = match snap.state {
                            PlaybackState::Playing => ("● PLAY", p.accent_secondary),
                            PlaybackState::Paused => ("❚❚ PAUSE", p.accent_primary),
                            PlaybackState::Stopped => ("■ STOP", p.text_muted),
                        };
                        ui.label(
                            RichText::new(status_text)
                                .monospace()
                                .strong()
                                .size(10.5)
                                .color(status_color),
                        );
                    });
                });

                ui.add_space(10.0);

                // Main deck: Album Art + Track Metadata (left) + FFT/Scope Visualizer (right)
                ui.columns(2, |cols| {
                    cols[0].horizontal(|ui| {
                        // Album artwork or vinyl emblem
                        draw_cover_art(ui, self.cover_texture.as_ref(), snap.state, p);
                        ui.add_space(10.0);

                        ui.vertical(|ui| {
                            if let Some(track) = self.controller.playlist().current_track() {
                                let title_resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(track.display_title())
                                            .strong()
                                            .size(18.0)
                                            .color(p.text_primary),
                                    )
                                    .truncate()
                                    .sense(Sense::click()),
                                );
                                if title_resp
                                    .on_hover_text("Click to inspect track info (I)")
                                    .clicked()
                                {
                                    self.inspector_track_idx = snap.current_index;
                                }

                                ui.add_space(2.0);
                                let year_suffix = track
                                    .metadata
                                    .year
                                    .map(|y| format!(" ({y})"))
                                    .unwrap_or_default();
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{}  •  {}{year_suffix}",
                                            track.display_artist(),
                                            track.display_album()
                                        ))
                                        .size(12.5)
                                        .color(p.text_muted),
                                    )
                                    .truncate(),
                                );
                            } else {
                                ui.label(
                                    RichText::new("No Track Loaded")
                                        .strong()
                                        .size(18.0)
                                        .color(p.text_muted),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("Drop MP3, FLAC, WAV, OGG, M4A, or M3U here")
                                        .size(12.0)
                                        .color(p.text_muted),
                                );
                            }

                            ui.add_space(8.0);

                            // Clickable Digital Clock (Elapsed vs Remaining)
                            let elapsed = self
                                .seeking_secs
                                .map(Duration::from_secs_f64)
                                .unwrap_or(snap.position);
                            let total_str = snap
                                .duration
                                .map(format_duration)
                                .unwrap_or_else(|| "--:--".to_string());
                            let time_str = if self.show_remaining_time
                                && let Some(dur) = snap.duration
                            {
                                let rem = dur.saturating_sub(elapsed);
                                format!("-{} / {total_str}", format_duration(rem))
                            } else {
                                format!("{} / {total_str}", format_duration(elapsed))
                            };

                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(time_str)
                                            .monospace()
                                            .strong()
                                            .size(17.0)
                                            .color(p.accent_secondary),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_text("Click to toggle elapsed / remaining time")
                                .clicked()
                            {
                                self.show_remaining_time = !self.show_remaining_time;
                            }
                        });
                    });

                    cols[1].vertical(|ui| {
                        if draw_visualizer(ui, &snap.levels, self.visualizer_mode, p) {
                            self.visualizer_mode = self.visualizer_mode.cycle();
                        }
                    });
                });

                ui.add_space(8.0);

                // Seek scrubber with A-B loop overlay
                let total_secs = snap
                    .duration
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0)
                    .max(0.0);
                let mut pos_secs = self
                    .seeking_secs
                    .unwrap_or(snap.position.as_secs_f64())
                    .clamp(0.0, total_secs.max(1.0));

                let slider_rect = ui
                    .scope(|ui| {
                        ui.spacing_mut().slider_width = ui.available_width();
                        let slider = Slider::new(&mut pos_secs, 0.0..=total_secs.max(1.0))
                            .show_value(false)
                            .trailing_fill(true);
                        let resp = ui.add_enabled(total_secs > 0.0, slider);
                        if resp.dragged() {
                            self.seeking_secs = Some(pos_secs);
                        }
                        if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
                            self.seeking_secs = None;
                            let _ = self
                                .controller
                                .execute(PlayerCommand::Seek(Duration::from_secs_f64(pos_secs)));
                        }
                        resp.rect
                    })
                    .inner;

                // Paint A-B loop range indicators over the seek bar
                if total_secs > 0.0
                    && let Some(a) = snap.ab_loop.point_a
                {
                    let painter = ui.painter();
                    let frac_a = (a.as_secs_f64() / total_secs).clamp(0.0, 1.0) as f32;
                    let x_a = slider_rect.left() + slider_rect.width() * frac_a;
                    painter.line_segment(
                        [
                            pos2(x_a, slider_rect.top()),
                            pos2(x_a, slider_rect.bottom()),
                        ],
                        Stroke::new(2.0_f32, p.accent_secondary),
                    );
                    if let Some(b) = snap.ab_loop.point_b {
                        let frac_b = (b.as_secs_f64() / total_secs).clamp(0.0, 1.0) as f32;
                        let x_b = slider_rect.left() + slider_rect.width() * frac_b;
                        let range_rect = Rect::from_min_max(
                            pos2(x_a, slider_rect.top() + 3.0),
                            pos2(x_b, slider_rect.bottom() - 3.0),
                        );
                        painter.rect_filled(
                            range_rect,
                            CornerRadius::same(2),
                            Color32::from_rgba_unmultiplied(
                                p.accent_secondary.r(),
                                p.accent_secondary.g(),
                                p.accent_secondary.b(),
                                55,
                            ),
                        );
                        painter.line_segment(
                            [
                                pos2(x_b, slider_rect.top()),
                                pos2(x_b, slider_rect.bottom()),
                            ],
                            Stroke::new(2.0_f32, p.accent_secondary),
                        );
                    }
                }

                ui.add_space(8.0);

                // Transport controls + A-B loop + speed + volume
                ui.horizontal(|ui| {
                    if ui
                        .add(Button::new("⏮").min_size(vec2(34.0, 32.0)))
                        .on_hover_text("Previous (P)")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::Previous);
                    }

                    let play_label = if snap.state == PlaybackState::Playing {
                        "⏸  Pause"
                    } else {
                        "▶  Play"
                    };
                    let play_btn =
                        Button::new(RichText::new(play_label).strong().color(Color32::WHITE))
                            .fill(p.accent_primary)
                            .min_size(vec2(92.0, 32.0));
                    if ui
                        .add(play_btn)
                        .on_hover_text("Play / Pause (Space)")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::TogglePlayPause);
                    }

                    if ui
                        .add(Button::new("⏹").min_size(vec2(34.0, 32.0)))
                        .on_hover_text("Stop")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::Stop);
                    }

                    if ui
                        .add(Button::new("⏭").min_size(vec2(34.0, 32.0)))
                        .on_hover_text("Next (N)")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::Next);
                    }

                    ui.separator();

                    let shuffle_fill = if snap.shuffle {
                        p.accent_primary
                    } else {
                        p.bg_elevated
                    };
                    if ui
                        .add(Button::new("🔀").fill(shuffle_fill).min_size(vec2(34.0, 30.0)))
                        .on_hover_text("Toggle Shuffle (S)")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::ToggleShuffle);
                    }

                    let repeat_fill = if snap.repeat != RepeatMode::Off {
                        p.accent_primary
                    } else {
                        p.bg_elevated
                    };
                    if ui
                        .add(
                            Button::new(format!("🔁 {}", snap.repeat.label()))
                                .fill(repeat_fill)
                                .min_size(vec2(64.0, 30.0)),
                        )
                        .on_hover_text("Cycle Repeat Mode (R)")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::CycleRepeat);
                    }

                    // A-B Loop button
                    let (ab_label, ab_fill) = match (snap.ab_loop.point_a, snap.ab_loop.point_b) {
                        (None, _) => ("A-B".to_string(), p.bg_elevated),
                        (Some(a), None) => (format!("A {}", format_duration(a)), p.accent_low),
                        (Some(_), Some(_)) => ("A↔B".to_string(), p.accent_primary),
                    };
                    if ui
                        .add(Button::new(ab_label).fill(ab_fill).min_size(vec2(48.0, 30.0)))
                        .on_hover_text("Set / Cycle A-B Section Loop (A)")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::CycleAbLoop);
                    }

                    // Quick Speed badge
                    let speed_str = format!("{:.2}x", snap.dsp.speed);
                    let speed_fill = if (snap.dsp.speed - 1.0).abs() > 0.01 {
                        p.accent_primary
                    } else {
                        p.bg_elevated
                    };
                    if ui
                        .add(Button::new(speed_str).fill(speed_fill).min_size(vec2(46.0, 30.0)))
                        .on_hover_text("Click to reset speed to 1.0x (open EQ for fine control)")
                        .clicked()
                    {
                        if (snap.dsp.speed - 1.0).abs() > 0.01 {
                            let _ = self.controller.execute(PlayerCommand::SetSpeed(1.0));
                        } else {
                            self.show_eq_drawer = true;
                        }
                    }

                    // Volume controls aligned right
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut vol_pct = (snap.volume * 100.0).round();
                        ui.scope(|ui| {
                            ui.spacing_mut().slider_width = 90.0;
                            let resp = ui.add(
                                Slider::new(&mut vol_pct, 0.0..=100.0)
                                    .suffix("%")
                                    .trailing_fill(true),
                            );
                            if resp.changed() {
                                let _ = self
                                    .controller
                                    .execute(PlayerCommand::SetVolume(vol_pct / 100.0));
                            }
                        });

                        let mute_icon = if snap.muted || snap.volume == 0.0 {
                            "🔇"
                        } else {
                            "🔊"
                        };
                        if ui
                            .add(Button::new(mute_icon).min_size(vec2(30.0, 28.0)))
                            .on_hover_text("Toggle Mute (M)")
                            .clicked()
                        {
                            let _ = self.controller.execute(PlayerCommand::ToggleMute);
                        }
                    });
                });
            });
    }

    fn render_eq_drawer(&mut self, ui: &mut egui::Ui, snap: &PlayerSnapshot, p: ThemePalette) {
        Frame::new()
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0_f32, p.border_subtle))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                // EQ Header row
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("10-BAND GRAPHIC EQUALIZER & DSP")
                            .strong()
                            .size(12.0)
                            .color(p.accent_secondary),
                    );
                    ui.add_space(8.0);

                    let mut eq_enabled = snap.dsp.eq.enabled;
                    if ui.checkbox(&mut eq_enabled, "Enable EQ").changed() {
                        let _ = self
                            .controller
                            .execute(PlayerCommand::SetEqEnabled(eq_enabled));
                    }

                    ui.add_space(8.0);

                    ComboBox::from_id_salt("velvetamp_eq_preset")
                        .selected_text(snap.dsp.eq.preset.label())
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            for &preset in EqPreset::ALL_BUILTINS {
                                if ui
                                    .selectable_label(snap.dsp.eq.preset == preset, preset.label())
                                    .clicked()
                                {
                                    let _ = self
                                        .controller
                                        .execute(PlayerCommand::ApplyEqPreset(preset));
                                }
                            }
                        });

                    if ui.small_button("Reset Flat").clicked() {
                        let _ = self
                            .controller
                            .execute(PlayerCommand::ApplyEqPreset(EqPreset::Flat));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            self.show_eq_drawer = false;
                        }
                    });
                });

                ui.add_space(8.0);

                // 11 vertical sliders: Preamp + 10 EQ bands
                ui.horizontal(|ui| {
                    ui.spacing_mut().slider_width = 82.0;

                    // Preamp column
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(format!("{:+.0}", snap.dsp.eq.preamp_db))
                                .monospace()
                                .size(10.0)
                                .color(p.accent_secondary),
                        );
                        let mut preamp = snap.dsp.eq.preamp_db;
                        if ui
                            .add_enabled(
                                snap.dsp.eq.enabled,
                                Slider::new(&mut preamp, EQ_MIN_DB..=EQ_MAX_DB)
                                    .vertical()
                                    .show_value(false),
                            )
                            .changed()
                        {
                            let _ = self.controller.execute(PlayerCommand::SetEqPreamp(preamp));
                        }
                        ui.label(
                            RichText::new("PRE")
                                .monospace()
                                .strong()
                                .size(10.0)
                                .color(p.accent_secondary),
                        );
                    });

                    ui.separator();

                    // 10 frequency band sliders
                    for (i, &label) in EQ_BAND_LABELS.iter().enumerate() {
                        ui.vertical_centered(|ui| {
                            let val = snap.dsp.eq.bands_db[i];
                            ui.label(
                                RichText::new(format!("{val:+.0}"))
                                    .monospace()
                                    .size(10.0)
                                    .color(if val.abs() > 0.2 {
                                        p.accent_primary
                                    } else {
                                        p.text_muted
                                    }),
                            );
                            let mut gain = val;
                            if ui
                                .add_enabled(
                                    snap.dsp.eq.enabled,
                                    Slider::new(&mut gain, EQ_MIN_DB..=EQ_MAX_DB)
                                        .vertical()
                                        .show_value(false),
                                )
                                .changed()
                            {
                                let _ = self.controller.execute(PlayerCommand::SetEqBand {
                                    band: i,
                                    gain_db: gain,
                                });
                            }
                            ui.label(
                                RichText::new(label)
                                    .monospace()
                                    .size(10.0)
                                    .color(p.text_muted),
                            );
                        });
                    }

                    ui.separator();

                    // Right side: Balance + Playback Speed controls
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("STEREO BALANCE")
                                .strong()
                                .size(10.5)
                                .color(p.text_muted),
                        );
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("L").monospace().size(10.5).color(p.text_muted));
                            let mut bal = snap.dsp.balance;
                            ui.scope(|ui| {
                                ui.spacing_mut().slider_width = 96.0;
                                if ui
                                    .add(Slider::new(&mut bal, -1.0..=1.0).show_value(false))
                                    .changed()
                                {
                                    let _ =
                                        self.controller.execute(PlayerCommand::SetBalance(bal));
                                }
                            });
                            ui.label(RichText::new("R").monospace().size(10.5).color(p.text_muted));
                            if ui
                                .small_button("C")
                                .on_hover_text("Center balance")
                                .clicked()
                            {
                                let _ = self.controller.execute(PlayerCommand::SetBalance(0.0));
                            }
                        });

                        ui.add_space(6.0);

                        ui.label(
                            RichText::new(format!("PLAYBACK SPEED ({:.2}x)", snap.dsp.speed))
                                .strong()
                                .size(10.5)
                                .color(p.text_muted),
                        );
                        let mut speed = snap.dsp.speed;
                        ui.scope(|ui| {
                            ui.spacing_mut().slider_width = 136.0;
                            if ui
                                .add(
                                    Slider::new(&mut speed, 0.5..=2.0)
                                        .step_by(0.05)
                                        .show_value(false),
                                )
                                .changed()
                            {
                                let _ = self.controller.execute(PlayerCommand::SetSpeed(speed));
                            }
                        });
                        ui.horizontal(|ui| {
                            for preset_spd in [0.75_f32, 1.0, 1.25, 1.5] {
                                if ui.small_button(format!("{preset_spd}x")).clicked() {
                                    let _ = self
                                        .controller
                                        .execute(PlayerCommand::SetSpeed(preset_spd));
                                }
                            }
                        });
                    });
                });
            });
    }

    fn render_playlist(&mut self, ui: &mut egui::Ui, snap: &PlayerSnapshot, p: ThemePalette) {
        // Playlist toolbar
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
                    .add(
                        Button::new(format!("Queue: {} ✕", snap.queue_len))
                            .fill(p.accent_low),
                    )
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

        // Playlist list body
        Frame::new()
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0_f32, p.border_subtle))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                let filtered = self
                    .controller
                    .playlist()
                    .filtered_indices(&self.search_query, self.favorites_only);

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

                if filtered.is_empty() {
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

                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for idx in filtered {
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
                                                    .sense(Sense::click()),
                                                )
                                                .double_clicked()
                                            {
                                                play_clicked = Some(idx);
                                            }
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}  •  {}",
                                                    track.display_artist(),
                                                    track.display_album()
                                                ))
                                                .size(11.0)
                                                .color(p.text_muted),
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
                        self.save_library();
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

    fn render_library(&mut self, ui: &mut egui::Ui, p: ThemePalette) {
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
                        self.save_library();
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

        // Organization view pills: All | Artists | Albums | Genres | Years | Favorites | Most Played | Recent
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

        // Library body with WMP-style navigation bar + hierarchical drill-down + multi-select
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

                let nav_snapshot = self.library_nav.clone();
                let mut nav_back = false;
                let mut nav_reset = false;
                let mut nav_to: Option<LibraryNavLevel> = None;
                let mut play_batch: Option<Vec<Track>> = None;
                let mut add_batch: Option<(Vec<Track>, bool)> = None;
                let mut toggle_fav_path: Option<(PathBuf, bool)> = None;

                // Determine items for the current navigation level
                enum CurrentScreen {
                    RootGroups(Vec<LibraryGroup>),
                    Albums {
                        parent: Option<(LibraryView, String)>,
                        albums: Vec<LibraryGroup>,
                    },
                    Tracks(Vec<LibraryTrack>),
                }

                let screen = match &nav_snapshot {
                    LibraryNavLevel::Root => match self.library_view {
                        LibraryView::ByArtist | LibraryView::ByGenre | LibraryView::ByYear => {
                            CurrentScreen::RootGroups(
                                self.library
                                    .groups(self.library_view, &self.library_search_query),
                            )
                        }
                        LibraryView::ByAlbum => CurrentScreen::Albums {
                            parent: None,
                            albums: self
                                .library
                                .groups(LibraryView::ByAlbum, &self.library_search_query),
                        },
                        LibraryView::AllTracks
                        | LibraryView::Favorites
                        | LibraryView::MostPlayed
                        | LibraryView::RecentlyAdded => CurrentScreen::Tracks(
                            self.library
                                .query_tracks(self.library_view, None, &self.library_search_query)
                                .into_iter()
                                .cloned()
                                .collect(),
                        ),
                    },
                    LibraryNavLevel::GroupAlbums { view, group } => CurrentScreen::Albums {
                        parent: Some((*view, group.clone())),
                        albums: self
                            .library
                            .albums_in_group(*view, group, &self.library_search_query),
                    },
                    LibraryNavLevel::AlbumTracks { parent, album } => {
                        let parent_ref = parent.as_ref().map(|(v, g)| (*v, g.as_str()));
                        CurrentScreen::Tracks(
                            self.library
                                .tracks_for_album(parent_ref, album, &self.library_search_query)
                                .into_iter()
                                .cloned()
                                .collect(),
                        )
                    }
                };

                // Collect all visible selection keys on the current screen
                let all_visible_keys: Vec<String> = match &screen {
                    CurrentScreen::RootGroups(groups) => {
                        groups.iter().map(|g| g.key.clone()).collect()
                    }
                    CurrentScreen::Albums { albums, .. } => {
                        albums.iter().map(|g| g.key.clone()).collect()
                    }
                    CurrentScreen::Tracks(tracks) => tracks
                        .iter()
                        .map(|t| t.path.to_string_lossy().into_owned())
                        .collect(),
                };

                // Helper closure to resolve a slice of keys (or all visible) into concrete Tracks
                let resolve_tracks = |keys: Option<&HashSet<String>>| -> Vec<Track> {
                    match &screen {
                        CurrentScreen::RootGroups(groups) => {
                            let mut out = Vec::new();
                            for g in groups {
                                if keys.is_none_or(|set| set.contains(&g.key)) {
                                    out.extend(
                                        self.library
                                            .query_tracks(
                                                self.library_view,
                                                Some(&g.key),
                                                &self.library_search_query,
                                            )
                                            .into_iter()
                                            .map(LibraryTrack::to_track),
                                    );
                                }
                            }
                            out
                        }
                        CurrentScreen::Albums { parent, albums } => {
                            let parent_ref = parent.as_ref().map(|(v, g)| (*v, g.as_str()));
                            let mut out = Vec::new();
                            for alb in albums {
                                if keys.is_none_or(|set| set.contains(&alb.key)) {
                                    out.extend(
                                        self.library
                                            .tracks_for_album(
                                                parent_ref,
                                                &alb.key,
                                                &self.library_search_query,
                                            )
                                            .into_iter()
                                            .map(LibraryTrack::to_track),
                                    );
                                }
                            }
                            out
                        }
                        CurrentScreen::Tracks(tracks) => tracks
                            .iter()
                            .filter(|t| {
                                keys.is_none_or(|set| {
                                    set.contains(&t.path.to_string_lossy().into_owned())
                                })
                            })
                            .map(LibraryTrack::to_track)
                            .collect(),
                    }
                };

                // Navigation + Breadcrumb + Selection Action Bar
                let selected_count = all_visible_keys
                    .iter()
                    .filter(|k| self.selected_library_keys.contains(*k))
                    .count();
                let all_selected =
                    !all_visible_keys.is_empty() && selected_count == all_visible_keys.len();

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

                    // Clickable breadcrumbs: e.g. Artists › Miles Davis › Kind of Blue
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

                    // Selection & Add-to-Playlist actions aligned right
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if selected_count > 0 {
                            if ui
                                .small_button("Clear")
                                .on_hover_text("Clear selection")
                                .clicked()
                            {
                                self.selected_library_keys.clear();
                            }
                            if ui
                                .small_button(format!("+Q ({selected_count})"))
                                .on_hover_text("Queue selected items to Play Next")
                                .clicked()
                            {
                                let batch = resolve_tracks(Some(&self.selected_library_keys));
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
                                .on_hover_text("Add selected items to Playlist")
                                .clicked()
                            {
                                let batch = resolve_tracks(Some(&self.selected_library_keys));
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
                                .on_hover_text("Replace Playlist and play selected items")
                                .clicked()
                            {
                                let batch = resolve_tracks(Some(&self.selected_library_keys));
                                play_batch = Some(batch);
                                self.selected_library_keys.clear();
                            }
                        } else if !all_visible_keys.is_empty() {
                            if ui
                                .small_button("+ Add All")
                                .on_hover_text("Add all items in this view to Playlist")
                                .clicked()
                            {
                                add_batch = Some((resolve_tracks(None), false));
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
                                .on_hover_text("Replace Playlist and play all items in this view")
                                .clicked()
                            {
                                play_batch = Some(resolve_tracks(None));
                            }
                        }

                        if !all_visible_keys.is_empty() {
                            let mut sel_all = all_selected;
                            if ui
                                .checkbox(&mut sel_all, "Select All")
                                .on_hover_text("Select or deselect all items in this list")
                                .changed()
                            {
                                if sel_all {
                                    self.selected_library_keys =
                                        all_visible_keys.iter().cloned().collect();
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

                // Main scrollable list for the current level
                match &screen {
                    CurrentScreen::RootGroups(groups) => {
                        if groups.is_empty() {
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    RichText::new("No matching items found.")
                                        .color(p.text_muted)
                                        .size(13.5),
                                );
                            });
                        } else {
                            let icon = match self.library_view {
                                LibraryView::ByArtist => "🎤",
                                LibraryView::ByGenre => "🎵",
                                LibraryView::ByYear => "📅",
                                _ => "📁",
                            };
                            ScrollArea::vertical()
                                .id_salt(("velvetamp_lib_root", self.library_view.label()))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for (i, group) in groups.iter().enumerate() {
                                        let is_checked =
                                            self.selected_library_keys.contains(&group.key);
                                        let bg = if is_checked {
                                            p.bg_row_active
                                        } else if i % 2 == 0 {
                                            p.bg_surface
                                        } else {
                                            p.bg_row_alt
                                        };

                                        let mut open_group = false;
                                        Frame::new()
                                            .fill(bg)
                                            .corner_radius(CornerRadius::same(6))
                                            .inner_margin(Margin::symmetric(10, 7))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    let mut checked = is_checked;
                                                    if ui.checkbox(&mut checked, "").changed() {
                                                        if checked {
                                                            self.selected_library_keys
                                                                .insert(group.key.clone());
                                                        } else {
                                                            self.selected_library_keys
                                                                .remove(&group.key);
                                                        }
                                                    }

                                                    let label_resp = ui
                                                        .vertical(|ui| {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "{icon}  {}",
                                                                    group.key
                                                                ))
                                                                .strong()
                                                                .size(13.5)
                                                                .color(p.text_primary),
                                                            );
                                                            let sub = group
                                                                .subtitle
                                                                .as_deref()
                                                                .unwrap_or("");
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "{sub}  •  {} {}  •  {}",
                                                                    group.track_count,
                                                                    if group.track_count == 1 {
                                                                        "track"
                                                                    } else {
                                                                        "tracks"
                                                                    },
                                                                    format_duration(
                                                                        group.total_duration
                                                                    )
                                                                ))
                                                                .size(11.0)
                                                                .color(p.text_muted),
                                                            );
                                                        })
                                                        .response
                                                        .interact(Sense::click());
                                                    if label_resp
                                                        .on_hover_text("Click to view albums")
                                                        .clicked()
                                                    {
                                                        open_group = true;
                                                    }

                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            if ui
                                                                .small_button("Albums ›")
                                                                .on_hover_text("View albums")
                                                                .clicked()
                                                            {
                                                                open_group = true;
                                                            }
                                                            if ui
                                                                .small_button("+Q")
                                                                .on_hover_text("Queue all Play Next")
                                                                .clicked()
                                                            {
                                                                let batch: Vec<Track> = self
                                                                    .library
                                                                    .query_tracks(
                                                                        self.library_view,
                                                                        Some(&group.key),
                                                                        &self.library_search_query,
                                                                    )
                                                                    .into_iter()
                                                                    .map(LibraryTrack::to_track)
                                                                    .collect();
                                                                add_batch = Some((batch, true));
                                                            }
                                                            if ui
                                                                .small_button("+")
                                                                .on_hover_text(
                                                                    "Add all to Playlist",
                                                                )
                                                                .clicked()
                                                            {
                                                                let batch: Vec<Track> = self
                                                                    .library
                                                                    .query_tracks(
                                                                        self.library_view,
                                                                        Some(&group.key),
                                                                        &self.library_search_query,
                                                                    )
                                                                    .into_iter()
                                                                    .map(LibraryTrack::to_track)
                                                                    .collect();
                                                                add_batch = Some((batch, false));
                                                            }
                                                            if ui
                                                                .small_button("▶")
                                                                .on_hover_text("Play all")
                                                                .clicked()
                                                            {
                                                                let batch: Vec<Track> = self
                                                                    .library
                                                                    .query_tracks(
                                                                        self.library_view,
                                                                        Some(&group.key),
                                                                        &self.library_search_query,
                                                                    )
                                                                    .into_iter()
                                                                    .map(LibraryTrack::to_track)
                                                                    .collect();
                                                                play_batch = Some(batch);
                                                            }
                                                        },
                                                    );
                                                });
                                            });

                                        if open_group {
                                            nav_to = Some(LibraryNavLevel::GroupAlbums {
                                                view: self.library_view,
                                                group: group.key.clone(),
                                            });
                                        }
                                    }
                                });
                        }
                    }

                    CurrentScreen::Albums { parent, albums } => {
                        if albums.is_empty() {
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    RichText::new("No albums found.")
                                        .color(p.text_muted)
                                        .size(13.5),
                                );
                            });
                        } else {
                            let parent_ref = parent.as_ref().map(|(v, g)| (*v, g.as_str()));
                            ScrollArea::vertical()
                                .id_salt("velvetamp_lib_albums")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for (i, alb) in albums.iter().enumerate() {
                                        let is_checked =
                                            self.selected_library_keys.contains(&alb.key);
                                        let bg = if is_checked {
                                            p.bg_row_active
                                        } else if i % 2 == 0 {
                                            p.bg_surface
                                        } else {
                                            p.bg_row_alt
                                        };

                                        let mut open_album = false;
                                        Frame::new()
                                            .fill(bg)
                                            .corner_radius(CornerRadius::same(6))
                                            .inner_margin(Margin::symmetric(10, 7))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    let mut checked = is_checked;
                                                    if ui.checkbox(&mut checked, "").changed() {
                                                        if checked {
                                                            self.selected_library_keys
                                                                .insert(alb.key.clone());
                                                        } else {
                                                            self.selected_library_keys
                                                                .remove(&alb.key);
                                                        }
                                                    }

                                                    let label_resp = ui
                                                        .vertical(|ui| {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "💿  {}",
                                                                    alb.key
                                                                ))
                                                                .strong()
                                                                .size(13.5)
                                                                .color(p.text_primary),
                                                            );
                                                            let meta = match alb.subtitle.as_deref()
                                                            {
                                                                Some(s) if !s.is_empty() => format!(
                                                                    "{s}  •  {} {}  •  {}",
                                                                    alb.track_count,
                                                                    if alb.track_count == 1 {
                                                                        "track"
                                                                    } else {
                                                                        "tracks"
                                                                    },
                                                                    format_duration(
                                                                        alb.total_duration
                                                                    )
                                                                ),
                                                                _ => format!(
                                                                    "{} {}  •  {}",
                                                                    alb.track_count,
                                                                    if alb.track_count == 1 {
                                                                        "track"
                                                                    } else {
                                                                        "tracks"
                                                                    },
                                                                    format_duration(
                                                                        alb.total_duration
                                                                    )
                                                                ),
                                                            };
                                                            ui.label(
                                                                RichText::new(meta)
                                                                    .size(11.0)
                                                                    .color(p.text_muted),
                                                            );
                                                        })
                                                        .response
                                                        .interact(Sense::click());
                                                    if label_resp
                                                        .on_hover_text("Click to view tracks")
                                                        .clicked()
                                                    {
                                                        open_album = true;
                                                    }

                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            if ui
                                                                .small_button("Tracks ›")
                                                                .on_hover_text("View tracks")
                                                                .clicked()
                                                            {
                                                                open_album = true;
                                                            }
                                                            if ui
                                                                .small_button("+Q")
                                                                .on_hover_text(
                                                                    "Queue album Play Next",
                                                                )
                                                                .clicked()
                                                            {
                                                                let batch: Vec<Track> = self
                                                                    .library
                                                                    .tracks_for_album(
                                                                        parent_ref,
                                                                        &alb.key,
                                                                        &self.library_search_query,
                                                                    )
                                                                    .into_iter()
                                                                    .map(LibraryTrack::to_track)
                                                                    .collect();
                                                                add_batch = Some((batch, true));
                                                            }
                                                            if ui
                                                                .small_button("+")
                                                                .on_hover_text(
                                                                    "Add album to Playlist",
                                                                )
                                                                .clicked()
                                                            {
                                                                let batch: Vec<Track> = self
                                                                    .library
                                                                    .tracks_for_album(
                                                                        parent_ref,
                                                                        &alb.key,
                                                                        &self.library_search_query,
                                                                    )
                                                                    .into_iter()
                                                                    .map(LibraryTrack::to_track)
                                                                    .collect();
                                                                add_batch = Some((batch, false));
                                                            }
                                                            if ui
                                                                .small_button("▶")
                                                                .on_hover_text("Play album")
                                                                .clicked()
                                                            {
                                                                let batch: Vec<Track> = self
                                                                    .library
                                                                    .tracks_for_album(
                                                                        parent_ref,
                                                                        &alb.key,
                                                                        &self.library_search_query,
                                                                    )
                                                                    .into_iter()
                                                                    .map(LibraryTrack::to_track)
                                                                    .collect();
                                                                play_batch = Some(batch);
                                                            }
                                                        },
                                                    );
                                                });
                                            });

                                        if open_album {
                                            nav_to = Some(LibraryNavLevel::AlbumTracks {
                                                parent: parent.clone(),
                                                album: alb.key.clone(),
                                            });
                                        }
                                    }
                                });
                        }
                    }

                    CurrentScreen::Tracks(tracks) => {
                        if tracks.is_empty() {
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    RichText::new("No tracks in this view yet.")
                                        .color(p.text_muted)
                                        .size(13.5),
                                );
                            });
                        } else {
                            render_selectable_library_tracks(
                                ui,
                                tracks,
                                &mut self.selected_library_keys,
                                p,
                                &mut play_batch,
                                &mut add_batch,
                                &mut toggle_fav_path,
                            );
                        }
                    }
                }

                // Apply navigation & playlist mutations after rendering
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

    fn render_modals(&mut self, ctx: &egui::Context, p: ThemePalette) {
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
                                ("C", "Toggle Compact Mini-Player"),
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

impl eframe::App for VelvetAmpApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let palette = self.theme_id.palette();
        if self.applied_theme != Some(self.theme_id) {
            apply_theme(ctx, palette);
            self.applied_theme = Some(self.theme_id);
        }

        // Advance playback state (sleep timer, A-B loop, auto-next) and poll background scans.
        self.track_window_geometry(ctx);
        self.controller.tick();
        self.poll_active_scan();
        self.handle_dropped_files(ctx);
        self.handle_shortcuts(ctx);
        self.refresh_cover_art(ctx);

        let snap = self.controller.snapshot();
        self.update_window_title(ctx, &snap);

        // Record play count in persistent library when a new track starts playing.
        if snap.state == PlaybackState::Playing
            && let Some(track) = self.controller.playlist().current_track()
            && self.last_played_track_id != Some(track.id)
        {
            let id = track.id;
            let path = track.path.clone();
            self.last_played_track_id = Some(id);
            self.library.record_play(&path);
            self.save_library();
        }

        // Smooth 30fps repaint during playback, active sleep timer, or background folder scan.
        if snap.state == PlaybackState::Playing
            || snap.sleep_remaining.is_some()
            || self.active_scan.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(33));
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(palette.bg_deep).inner_margin(Margin::same(14)))
            .show(ctx, |ui| {
                // Error banner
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

                // Live background folder scan progress banner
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
                                let frac = (scan.completed as f32 / scan.total as f32).clamp(0.0, 1.0);
                                ProgressBar::new(frac).show_percentage()
                            };
                            ui.add(bar.desired_height(10.0).fill(palette.accent_primary));
                        });
                    if cancel_clicked {
                        scan.cancel.store(true, Ordering::Relaxed);
                    }
                    ui.add_space(8.0);
                }

                // Info toast banner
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

                    // Main tab switcher: Playlist vs Persistent Music Library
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
                            .on_hover_text("Persistent Music Library organized by Artist, Album, Genre, Year (L)")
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
        self.save_session();
    }
}

#[allow(clippy::too_many_arguments)]
fn render_selectable_library_tracks(
    ui: &mut egui::Ui,
    tracks: &[LibraryTrack],
    selected_keys: &mut HashSet<String>,
    p: ThemePalette,
    play_batch: &mut Option<Vec<Track>>,
    add_batch: &mut Option<(Vec<Track>, bool)>,
    toggle_fav_path: &mut Option<(PathBuf, bool)>,
) {
    ScrollArea::vertical()
        .id_salt("velvetamp_lib_tracks")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (i, track) in tracks.iter().enumerate() {
                let key = track.path.to_string_lossy().into_owned();
                let is_checked = selected_keys.contains(&key);
                let row_bg = if is_checked {
                    p.bg_row_active
                } else if i % 2 == 0 {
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
                                .unwrap_or_else(|| format!("{:02}", i + 1));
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
                                    egui::Label::new(
                                        RichText::new(star).size(13.5).color(star_col),
                                    )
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
                                if ui
                                    .small_button("▶")
                                    .on_hover_text("Play Now")
                                    .clicked()
                                {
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

fn draw_cover_art(
    ui: &mut egui::Ui,
    texture: Option<&TextureHandle>,
    state: PlaybackState,
    p: ThemePalette,
) {
    let size = Vec2::splat(82.0);
    if let Some(tex) = texture {
        ui.add(
            egui::Image::new((tex.id(), size))
                .corner_radius(CornerRadius::same(8)),
        );
        return;
    }

    // Stylized vinyl disc fallback when track has no cover art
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

fn info_row(ui: &mut egui::Ui, label: &str, value: &str, p: ThemePalette) {
    ui.label(RichText::new(label).strong().color(p.text_muted));
    ui.label(RichText::new(value).color(p.text_primary));
    ui.end_row();
}

fn badge(ui: &mut egui::Ui, label: &str, fill: Color32) {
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

fn return_channel_label(ch: u8) -> &'static str {
    match ch {
        6 => "5.1 CH",
        8 => "7.1 CH",
        _ => "MULTI",
    }
}

fn discover_audio_files_with_progress(
    dir: &Path,
    out: &mut Vec<PathBuf>,
    tx: &mpsc::Sender<ScanEvent>,
    cancel: &AtomicBool,
) {
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let dir_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| dir.to_string_lossy().into_owned());
    let _ = tx.send(ScanEvent::Discovering {
        files_found: out.len(),
        current_dir: dir_name,
    });

    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let path = entry.path();
        if path.is_dir() {
            discover_audio_files_with_progress(&path, out, tx, cancel);
        } else if path.is_file() && is_supported_audio_path(&path) {
            out.push(path);
            if out.len().is_multiple_of(16) {
                let _ = tx.send(ScanEvent::Discovering {
                    files_found: out.len(),
                    current_dir: dir.to_string_lossy().into_owned(),
                });
            }
        }
    }
}

pub fn collect_cli_paths(args: impl Iterator<Item = String>) -> Vec<PathBuf> {
    args.skip(1)
        .map(PathBuf::from)
        .filter(|p| Path::new(p).exists())
        .collect()
}
