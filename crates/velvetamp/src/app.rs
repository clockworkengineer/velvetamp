use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use eframe::egui::{
    self, Align, Button, Color32, Frame, Key, Layout, Margin, ProgressBar, RichText,
    ViewportCommand, vec2,
};
use velvetamp_audio::{
    LoftyMetadataReader, RodioBackend, fetch_cover_art_online, scan_and_write_album_replaygain,
    scan_and_write_replaygain, write_track_tags,
};
#[cfg(not(target_os = "android"))]
use velvetamp_core::SUPPORTED_EXTENSIONS;
use velvetamp_core::{
    AudioDspControl, AudioTransport, CoreResult, JsonFileRepository, MetadataReader, MusicLibrary,
    PlaybackState, PlayerCommand, PlayerController, Repository, SessionState, Track, TrackId,
    TrackTagEdit, is_cue_path, is_m3u_path, is_supported_audio_path, load_cue_file, load_m3u_file,
    save_m3u_file,
};

use crate::hotkeys::GlobalHotkeys;
use crate::integrations::IntegrationsManager;
use crate::media_controls::OsMediaControls;
use crate::scanner::{ActiveScan, BackgroundLibrarySaver, ScanEvent, spawn_folder_scan};
use crate::theme::{ThemeId, apply_theme};
use crate::tray::{OsTray, TrayAction};
use crate::ui::cover::CoverArtCache;
use crate::ui::eq::render_eq_drawer;
use crate::ui::library::{LibraryNavLevel, LibraryUiState};
use crate::ui::lyrics::{LyricsCache, render_lyrics_panel};
use crate::ui::modals::{
    render_about_modal, render_integrations_modal, render_shortcuts_modal,
    render_track_inspector_modal,
};
use crate::ui::playlist::PlaylistFilterCache;
use crate::ui::waveform::WaveformCache;
use crate::ui::{banner_frame, toggle_fill};
use crate::visualizer::VisualizerMode;
use crate::window::WindowManager;

type AlbumRgScanResult = CoreResult<(f32, Vec<(PathBuf, f32)>)>;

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
    metadata_reader: Arc<dyn MetadataReader>,
    pub(crate) library_ui: LibraryUiState,
    library_saver: BackgroundLibrarySaver,
    pub(crate) window: WindowManager,
    pub(crate) cover_cache: CoverArtCache,
    pub(crate) lyrics_cache: LyricsCache,
    pub(crate) waveform_cache: WaveformCache,
    media_controls: OsMediaControls,
    tray: OsTray,
    global_hotkeys: GlobalHotkeys,
    integrations: IntegrationsManager,
    output_devices: Vec<String>,
    window_visible: bool,
    rg_scan_rx: Option<Receiver<(PathBuf, CoreResult<f32>)>>,
    pub(crate) album_rg_scan_rx: Option<Receiver<AlbumRgScanResult>>,
    cover_fetch_rx: Option<Receiver<CoreResult<PathBuf>>>,
    pub(crate) playlist_cache: PlaylistFilterCache,
    pub(crate) active_tab: MainTab,
    pub(crate) active_scan: Option<ActiveScan>,
    pub(crate) search_query: String,
    pub(crate) new_playlist_name: String,
    pub(crate) bookmark_label: String,
    pub(crate) radio_name: String,
    pub(crate) radio_url: String,
    pub(crate) radio_genre: String,
    pub(crate) favorites_only: bool,
    pub(crate) seeking_secs: Option<f64>,
    pub(crate) theme_id: ThemeId,
    applied_theme: Option<ThemeId>,
    pub(crate) visualizer_mode: VisualizerMode,
    pub(crate) show_eq_drawer: bool,
    pub(crate) show_lyrics: bool,
    pub(crate) show_remaining_time: bool,
    pub(crate) show_shortcuts_modal: bool,
    pub(crate) show_about_modal: bool,
    pub(crate) show_integrations_modal: bool,
    pub(crate) inspector_track_idx: Option<usize>,
    pub(crate) editing_tags: Option<TrackTagEdit>,
    pub(crate) status_toast: Option<String>,
    last_played_track_id: Option<TrackId>,
    last_track_pos: Option<(PathBuf, Duration, Duration)>,
    last_state: PlaybackState,
    pub(crate) focus_search_next_frame: bool,
}

impl VelvetAmpApp {
    pub fn new(initial_paths: Vec<PathBuf>) -> Self {
        Self::new_with_cc(initial_paths, None)
    }

    pub fn new_with_cc(
        initial_paths: Vec<PathBuf>,
        cc: Option<&eframe::CreationContext<'_>>,
    ) -> Self {
        let backend = RodioBackend::new();
        let mut controller = PlayerController::new(backend);
        let metadata_reader: Arc<dyn MetadataReader> = Arc::new(LoftyMetadataReader);

        let library_repo: Option<Box<dyn Repository<MusicLibrary>>> = MusicLibrary::default_path()
            .map(|p| Box::new(JsonFileRepository::new(p, "library")) as Box<dyn Repository<_>>);
        let library = library_repo
            .as_ref()
            .and_then(|r| r.load().ok())
            .unwrap_or_default();

        let session = SessionState::default_path()
            .and_then(|p| SessionState::load_from_path(&p).ok())
            .unwrap_or_default();

        let _ = controller.execute(PlayerCommand::SetVolume(session.volume));
        if session.muted {
            let _ = controller.execute(PlayerCommand::ToggleMute);
        }
        let _ = controller.execute(PlayerCommand::SetRepeat(session.repeat));
        if session.shuffle {
            let _ = controller.execute(PlayerCommand::ToggleShuffle);
        }
        let _ = controller.execute(PlayerCommand::SetDsp(session.dsp));
        if let Some(dev) = session.output_device.as_deref() {
            let _ = controller.backend_mut().set_output_device(Some(dev));
        }
        let output_devices = controller.backend().list_output_devices();

        let theme_id = ThemeId::from_id_str(&session.theme_id);
        let visualizer_mode = VisualizerMode::from_id_str(&session.visualizer_mode);
        let active_tab = MainTab::from_id_str(&session.active_tab);
        let window = WindowManager::from_session(&session);
        let library_ui = LibraryUiState::new(library, session.library_view);
        let restored_favorites: HashSet<PathBuf> = session.favorite_paths.into_iter().collect();

        let mut app = Self {
            controller,
            metadata_reader,
            library_ui,
            library_saver: BackgroundLibrarySaver::new(library_repo),
            window,
            cover_cache: CoverArtCache::default(),
            lyrics_cache: LyricsCache::default(),
            waveform_cache: WaveformCache::default(),
            media_controls: OsMediaControls::new(cc),
            tray: OsTray::new(),
            global_hotkeys: GlobalHotkeys::new(session.global_hotkeys),
            integrations: IntegrationsManager::new(
                session.discord_rpc,
                session.listenbrainz_token,
            ),
            output_devices,
            window_visible: true,
            rg_scan_rx: None,
            album_rg_scan_rx: None,
            cover_fetch_rx: None,
            playlist_cache: PlaylistFilterCache::default(),
            active_tab,
            active_scan: None,
            search_query: String::new(),
            new_playlist_name: String::new(),
            bookmark_label: String::new(),
            radio_name: String::new(),
            radio_url: String::new(),
            radio_genre: String::new(),
            favorites_only: false,
            seeking_secs: None,
            theme_id,
            applied_theme: None,
            visualizer_mode,
            show_eq_drawer: session.show_eq_drawer,
            show_lyrics: false,
            show_remaining_time: session.show_remaining_time,
            show_shortcuts_modal: false,
            show_about_modal: false,
            show_integrations_modal: false,
            inspector_track_idx: None,
            editing_tags: None,
            status_toast: None,
            last_played_track_id: None,
            last_track_pos: None,
            last_state: PlaybackState::Stopped,
            focus_search_next_frame: false,
        };

        if !initial_paths.is_empty() {
            app.ingest_paths(&initial_paths, true);
        } else if !session.playlist_paths.is_empty() {
            let existing: Vec<PathBuf> = session
                .playlist_paths
                .into_iter()
                .filter(|p| p.exists())
                .collect();
            let mut restored_tracks = Vec::with_capacity(existing.len());
            for p in existing {
                let mut track = if let Some(lib_track) = app.library_ui.library.get_by_path(&p) {
                    lib_track.to_track()
                } else {
                    app.metadata_reader.read_track(&p)
                };
                if restored_favorites.contains(&track.path)
                    || app.library_ui.library.is_favorite(&track.path)
                {
                    track.favorite = true;
                }
                restored_tracks.push(track);
            }
            if !restored_tracks.is_empty() {
                app.controller.add_tracks(restored_tracks);
            }
            if let Some(idx) = session.current_index
                && idx < app.controller.playlist().len()
            {
                let _ = app.controller.playlist_mut().select(idx);
            }
        }

        app
    }

    pub(crate) fn save_library_async(&self) {
        self.library_saver.enqueue(&self.library_ui.library);
    }

    fn save_session_sync(&self) {
        if let Some(path) = MusicLibrary::default_path() {
            let _ = self.library_ui.library.save_to_path(&path);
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
            compact_mode: self.window.compact_mode,
            window_size: Some(self.window.saved_full_size),
            window_pos: self.window.saved_pos,
            window_maximized: self.window.saved_full_maximized,
            active_tab: self.active_tab.id_str().to_string(),
            library_view: self.library_ui.view,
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
            output_device: self.controller.backend().output_device(),
            global_hotkeys: self.global_hotkeys.is_enabled(),
            discord_rpc: self.integrations.discord_enabled,
            listenbrainz_token: self.integrations.listenbrainz_token.clone(),
        };
        let _ = session.save_to_path(&path);
    }

    pub(crate) fn start_album_replaygain_scan(&mut self, paths: Vec<PathBuf>) {
        if self.album_rg_scan_rx.is_some() || paths.is_empty() {
            return;
        }
        let count = paths.len();
        self.status_toast = Some(format!("Scanning album ReplayGain ({count} tracks)..."));
        let (tx, rx) = mpsc::channel();
        self.album_rg_scan_rx = Some(rx);
        thread::spawn(move || {
            let res = scan_and_write_album_replaygain(&paths);
            let _ = tx.send(res);
        });
    }

    fn ingest_paths(&mut self, paths: &[PathBuf], autoplay_if_idle: bool) {
        let was_empty = self.controller.playlist().is_empty();
        let mut loaded_tracks = Vec::new();
        let mut folders_to_scan = Vec::new();

        for path in paths {
            if path.is_dir() {
                self.library_ui.library.add_watched_folder(path.clone());
                folders_to_scan.push(path.clone());
            } else if path.is_file() && is_cue_path(path) {
                if let Ok(sheet) = load_cue_file(path) {
                    loaded_tracks.extend(sheet.into_tracks());
                }
            } else if path.is_file() && is_m3u_path(path) {
                if let Ok(entries) = load_m3u_file(path) {
                    for entry in entries {
                        if entry.is_file() && is_supported_audio_path(&entry) {
                            loaded_tracks.push(self.metadata_reader.read_track(&entry));
                        }
                    }
                }
            } else if path.is_file() && is_supported_audio_path(path) {
                loaded_tracks.push(self.metadata_reader.read_track(path));
            }
        }

        if !loaded_tracks.is_empty() {
            for track in &mut loaded_tracks {
                if self.library_ui.library.is_favorite(&track.path) {
                    track.favorite = true;
                }
            }
            self.library_ui.library.upsert_tracks(loaded_tracks.iter());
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
            Arc::clone(&self.metadata_reader),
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
                if self.library_ui.library.is_favorite(&track.path) {
                    track.favorite = true;
                }
            }
            let scanned_count = tracks.len();
            let added = self.library_ui.library.upsert_tracks(tracks.iter());
            let removed = if prune_missing && !cancelled {
                self.library_ui.library.prune_missing()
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
                    self.library_ui.library.len()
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
            self.library_ui.library.add_watched_folder(folder.clone());
            self.save_library_async();
            self.start_folder_scan(vec![folder], false, false, false);
        }
        #[cfg(target_os = "android")]
        {
            self.open_folder_dialog();
        }
    }

    pub(crate) fn rescan_library_folders(&mut self) {
        let folders = self.library_ui.library.watched_folders.clone();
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
        self.library_ui.library.set_favorite(path, fav);
        for idx in 0..self.controller.playlist().len() {
            if let Some(t) = self.controller.playlist_mut().get_mut(idx)
                && t.path == path
            {
                t.favorite = fav;
            }
        }
        self.save_library_async();
    }

    #[cfg(not(target_os = "android"))]
    pub(crate) fn open_files_dialog(&mut self) {
        let mut exts: Vec<&str> = SUPPORTED_EXTENSIONS.to_vec();
        exts.push("m3u");
        exts.push("m3u8");
        exts.push("cue");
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
            if i.key_pressed(Key::Y) {
                self.show_lyrics = !self.show_lyrics;
            }
            if i.key_pressed(Key::V) {
                self.visualizer_mode = self.visualizer_mode.cycle();
            }
            if i.key_pressed(Key::T) {
                self.theme_id = self.theme_id.cycle();
            }
            if i.key_pressed(Key::C) {
                self.window.toggle_compact();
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
                && self.library_ui.nav != LibraryNavLevel::Root
            {
                self.library_ui.navigate_back();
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

        self.window.track_geometry(ctx);
        for cmd in self.media_controls.poll_commands() {
            let _ = self.controller.execute(cmd);
        }
        for cmd in self.global_hotkeys.poll_commands() {
            let _ = self.controller.execute(cmd);
        }
        for action in self.tray.poll_actions() {
            match action {
                TrayAction::TogglePlayPause => {
                    let _ = self.controller.execute(PlayerCommand::TogglePlayPause);
                }
                TrayAction::Next => {
                    let _ = self.controller.execute(PlayerCommand::Next);
                }
                TrayAction::Previous => {
                    let _ = self.controller.execute(PlayerCommand::Previous);
                }
                TrayAction::ToggleWindow => {
                    self.window_visible = !self.window_visible;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(self.window_visible));
                    if self.window_visible {
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                    }
                }
                TrayAction::Quit => {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        self.controller.tick();
        self.poll_active_scan();
        if let Some(rx) = &self.rg_scan_rx
            && let Ok((path, result)) = rx.try_recv()
        {
            self.rg_scan_rx = None;
            match result {
                Ok(gain_db) => {
                    for i in 0..self.controller.playlist().len() {
                        if let Some(t) = self.controller.playlist_mut().get_mut(i)
                            && t.path == path
                        {
                            t.metadata.replaygain_track_db = Some(gain_db);
                            let cloned = t.clone();
                            self.library_ui.library.upsert_track(&cloned);
                        }
                    }
                    if let Some(cur) = self
                        .controller
                        .playlist()
                        .current_track()
                        .filter(|t| t.path == path)
                    {
                        let album_rg = cur.metadata.replaygain_album_db;
                        self.controller
                            .backend_mut()
                            .set_track_replaygain(Some(gain_db), album_rg);
                    }
                    self.save_library_async();
                    self.status_toast = Some(format!(
                        "ReplayGain scanned & saved: {gain_db:+.2} dB"
                    ));
                }
                Err(e) => {
                    self.status_toast = Some(format!("ReplayGain scan failed: {e}"));
                }
            }
        }
        if let Some(rx) = &self.album_rg_scan_rx
            && let Ok(result) = rx.try_recv()
        {
            self.album_rg_scan_rx = None;
            match result {
                Ok((album_db, per_track)) => {
                    let count = per_track.len();
                    for (path, track_db) in per_track {
                        for i in 0..self.controller.playlist().len() {
                            if let Some(t) = self.controller.playlist_mut().get_mut(i)
                                && t.path == path
                            {
                                t.metadata.replaygain_track_db = Some(track_db);
                                t.metadata.replaygain_album_db = Some(album_db);
                                let cloned = t.clone();
                                self.library_ui.library.upsert_track(&cloned);
                            }
                        }
                    }
                    self.save_library_async();
                    self.status_toast = Some(format!(
                        "Album ReplayGain saved for {count} track(s): {album_db:+.2} dB"
                    ));
                }
                Err(e) => {
                    self.status_toast = Some(format!("Album ReplayGain scan failed: {e}"));
                }
            }
        }
        if let Some(rx) = &self.cover_fetch_rx
            && let Ok(result) = rx.try_recv()
        {
            self.cover_fetch_rx = None;
            match result {
                Ok(saved_path) => {
                    self.cover_cache.invalidate();
                    self.status_toast = Some(format!(
                        "Saved album cover art to {}",
                        saved_path.display()
                    ));
                }
                Err(e) => {
                    self.status_toast = Some(format!("Cover art lookup failed: {e}"));
                }
            }
        }
        self.handle_dropped_files(ctx);
        self.handle_shortcuts(ctx);

        let current_track_ref = self
            .controller
            .playlist()
            .current_track()
            .map(|t| (t.id, t.path.as_path()));
        self.cover_cache.sync_for_track(ctx, current_track_ref);
        self.lyrics_cache.sync_for_track(current_track_ref);
        self.waveform_cache.sync_for_track(current_track_ref);

        let snap = self.controller.snapshot();
        self.window
            .update_title(ctx, self.controller.playlist().current_track(), snap.state);
        self.media_controls.sync(
            self.controller.playlist().current_track(),
            snap.state,
            snap.position,
        );
        self.integrations.sync(
            self.controller.playlist().current_track(),
            snap.active_stream_name.as_deref(),
            snap.state,
            snap.position,
        );

        // Auto-save podcast/audiobook resume position for tracks >= 5 minutes when pausing or switching tracks.
        let cur_path = self
            .controller
            .playlist()
            .current_track()
            .map(|t| t.path.clone());
        let switched_track = self
            .last_track_pos
            .as_ref()
            .is_some_and(|(p, _, _)| cur_path.as_ref() != Some(p));
        let just_paused =
            self.last_state == PlaybackState::Playing && snap.state != PlaybackState::Playing;
        if (switched_track || just_paused)
            && let Some((prev_path, prev_pos, prev_dur)) = self.last_track_pos.as_ref()
            && prev_dur.as_secs() >= 300
        {
            let save_pos = if prev_pos.as_secs() >= 5
                && *prev_pos + Duration::from_secs(15) < *prev_dur
            {
                Some(*prev_pos)
            } else {
                None
            };
            self.library_ui
                .library
                .set_resume_position(prev_path, save_pos);
            self.save_library_async();
        }
        self.last_state = snap.state;
        if let (Some(path), Some(dur)) = (cur_path, snap.duration) {
            self.last_track_pos = Some((path, snap.position, dur));
        } else {
            self.last_track_pos = None;
        }

        if snap.state == PlaybackState::Playing
            && let Some(track) = self.controller.playlist().current_track()
            && self.last_played_track_id != Some(track.id)
        {
            let id = track.id;
            let path = track.path.clone();
            self.last_played_track_id = Some(id);
            self.library_ui.library.record_play(&path);
            self.save_library_async();
        }

        if snap.state == PlaybackState::Playing
            || snap.sleep_remaining.is_some()
            || self.active_scan.is_some()
            || self.rg_scan_rx.is_some()
            || self.album_rg_scan_rx.is_some()
            || self.cover_fetch_rx.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            // Keep polling system tray menu events even while idle/hidden.
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(palette.bg_deep).inner_margin(Margin::same(14)))
            .show(ctx, |ui| {
                if let Some(err) = &snap.last_error {
                    banner_frame(palette.error_bg, palette.accent_primary, 10, 6).show(ui, |ui| {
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
                    banner_frame(palette.bg_elevated, palette.accent_primary, 12, 8).show(
                        ui,
                        |ui| {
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
                        },
                    );
                    if cancel_clicked {
                        scan.cancel.store(true, Ordering::Relaxed);
                    }
                    ui.add_space(8.0);
                }

                if let Some(msg) = self.status_toast.clone() {
                    banner_frame(palette.bg_elevated, palette.accent_secondary, 10, 5).show(
                        ui,
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(msg).color(palette.text_primary));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("✕").clicked() {
                                        self.status_toast = None;
                                    }
                                });
                            });
                        },
                    );
                    ui.add_space(8.0);
                }

                self.render_now_playing_deck(ui, &snap, palette);

                if self.show_eq_drawer {
                    ui.add_space(10.0);
                    let current_dev = self.controller.backend().output_device();
                    let eq_action = render_eq_drawer(
                        ui,
                        &snap.dsp,
                        &self.output_devices,
                        current_dev.as_deref(),
                        &mut self.show_eq_drawer,
                        palette,
                    );
                    for cmd in eq_action.commands {
                        let _ = self.controller.execute(cmd);
                    }
                    if eq_action.refresh_devices {
                        self.output_devices = self.controller.backend().list_output_devices();
                    }
                    if let Some(target_dev) = eq_action.select_device {
                        let was_playing = snap.state == PlaybackState::Playing;
                        let resume_pos = snap.position;
                        let cur_idx = snap.current_index;
                        match self
                            .controller
                            .backend_mut()
                            .set_output_device(target_dev.as_deref())
                        {
                            Ok(()) => {
                                let label = target_dev
                                    .clone()
                                    .unwrap_or_else(|| "System Default".to_string());
                                self.status_toast =
                                    Some(format!("Switched audio output to: {label}"));
                                if was_playing && let Some(idx) = cur_idx {
                                    let _ = self
                                        .controller
                                        .execute(PlayerCommand::PlayIndex(idx));
                                    let _ = self
                                        .controller
                                        .execute(PlayerCommand::Seek(resume_pos));
                                }
                            }
                            Err(e) => {
                                self.status_toast = Some(format!("Output switch failed: {e}"));
                            }
                        }
                    }
                }

                if self.show_lyrics && !self.window.compact_mode {
                    ui.add_space(10.0);
                    if let Some(seek_pos) = render_lyrics_panel(
                        ui,
                        self.lyrics_cache.lyrics(),
                        snap.position,
                        &mut self.show_lyrics,
                        palette,
                    ) {
                        let _ = self.controller.execute(PlayerCommand::Seek(seek_pos));
                    }
                }

                if !self.window.compact_mode {
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        let pl_label = format!("📋 Playlist ({})", self.controller.playlist().len());
                        let lib_label = format!("📚 Library ({})", self.library_ui.library.len());
                        let pl_fill = toggle_fill(self.active_tab == MainTab::Playlist, palette);
                        let lib_fill = toggle_fill(self.active_tab == MainTab::Library, palette);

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

        if let Some(idx) = self.inspector_track_idx {
            let mut open = true;
            let action = render_track_inspector_modal(
                ctx,
                self.controller.playlist().get(idx),
                &mut open,
                &mut self.editing_tags,
                self.rg_scan_rx.is_some(),
                self.cover_fetch_rx.is_some(),
                palette,
            );
            if let Some(edit) = action.saved_edit
                && let Some(track) = self.controller.playlist_mut().get_mut(idx)
            {
                let path = track.path.clone();
                match write_track_tags(&path, &edit) {
                    Ok(()) => {
                        edit.apply_to(&mut track.metadata);
                        let updated_track = track.clone();
                        self.library_ui.library.upsert_track(&updated_track);
                        self.save_library_async();
                        self.status_toast = Some("Saved updated tags to audio file.".to_string());
                    }
                    Err(e) => {
                        self.status_toast = Some(format!("Tag save failed: {e}"));
                    }
                }
            }
            if action.scan_replaygain
                && self.rg_scan_rx.is_none()
                && let Some(path) = self.controller.playlist().get(idx).map(|t| t.path.clone())
            {
                let (tx, rx) = mpsc::channel();
                self.rg_scan_rx = Some(rx);
                thread::spawn(move || {
                    let res = scan_and_write_replaygain(&path);
                    let _ = tx.send((path, res));
                });
            }
            if action.fetch_cover_art
                && self.cover_fetch_rx.is_none()
                && let Some(t) = self.controller.playlist().get(idx)
                && let Some(parent) = t.path.parent()
            {
                let artist = t.display_artist().to_string();
                let album = t.display_album().to_string();
                let dest_dir = parent.to_path_buf();
                let (tx, rx) = mpsc::channel();
                self.cover_fetch_rx = Some(rx);
                thread::spawn(move || {
                    let res = fetch_cover_art_online(&artist, &album, &dest_dir);
                    let _ = tx.send(res);
                });
            }
            if !open {
                self.inspector_track_idx = None;
                self.editing_tags = None;
            }
        }
        render_shortcuts_modal(ctx, &mut self.show_shortcuts_modal, palette);
        render_about_modal(ctx, &mut self.show_about_modal, palette);
        {
            let mut hk_enabled = self.global_hotkeys.is_enabled();
            let mut discord_enabled = self.integrations.discord_enabled;
            render_integrations_modal(
                ctx,
                &mut self.show_integrations_modal,
                &mut hk_enabled,
                &mut discord_enabled,
                &mut self.integrations.listenbrainz_token,
                palette,
            );
            self.global_hotkeys.set_enabled(hk_enabled);
            self.integrations.set_discord_enabled(discord_enabled);
        }

        self.window.sync_viewport_mode(ctx, self.show_eq_drawer);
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
