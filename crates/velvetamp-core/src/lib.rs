//! Core domain models, segregated audio traits, playlist/library engines,
//! atomic JSON persistence, and playback controller for VelvetAmp.
//!
//! This crate intentionally has zero GUI or OS audio-device dependencies so
//! all business logic remains fast, portable, and unit-testable with mocks.

pub mod backend;
pub mod controller;
pub mod cue;
pub mod dsp;
pub mod error;
pub mod library;
pub mod lyrics;
pub mod m3u;
pub mod playlist;
pub mod session;
pub mod state;
pub mod storage;
pub mod track;

pub use backend::{
    AudioBackend, AudioDspControl, AudioMetering, AudioTransport, MetadataReader,
};
pub use controller::PlayerController;
pub use cue::{CueSheet, CueTrack, is_cue_path, load_cue_file, parse_cue_str};
pub use dsp::{
    DspSettings, EQ_BAND_FREQS, EQ_BAND_LABELS, EQ_MAX_DB, EQ_MIN_DB, EqPreset, EqualizerSettings,
    ReplayGainMode,
};
pub use error::{CoreError, CoreResult};
pub use library::{
    LibraryGroup, LibraryTrack, LibraryView, MusicLibrary, RadioStation, SavedPlaylist,
    TrackBookmark,
};
pub use lyrics::{LyricLine, Lyrics, parse_lyrics};
pub use m3u::{export_m3u_string, is_m3u_path, load_m3u_file, parse_m3u_str, save_m3u_file};
pub use playlist::{Playlist, PlaylistSortKey, RepeatMode, remap_moved_index};
pub use session::SessionState;
pub use state::{AbLoop, AudioLevels, PlaybackState, PlayerCommand, PlayerSnapshot, SleepTimer};
pub use storage::{JsonFileRepository, Repository, scan_audio_directory, walk_audio_directory};
pub use track::{
    AudioFormat, SUPPORTED_EXTENSIONS, Track, TrackId, TrackMetadata, TrackTagEdit, cmp_ascii_ci,
    format_duration, format_file_size, is_supported_audio_path, parse_replaygain_db,
};

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use super::*;

    #[derive(Default)]
    struct MockBackend {
        loaded_path: Option<PathBuf>,
        loaded_url: Option<String>,
        playing: bool,
        position: Duration,
        volume: f32,
        dsp: DspSettings,
        levels: AudioLevels,
        finished: bool,
        default_duration: Option<Duration>,
    }

    impl AudioTransport for MockBackend {
        fn load(&mut self, path: &Path) -> CoreResult<Option<Duration>> {
            self.loaded_path = Some(path.to_path_buf());
            self.loaded_url = None;
            self.position = Duration::ZERO;
            self.finished = false;
            self.playing = false;
            Ok(self.default_duration)
        }

        fn load_url(&mut self, url: &str) -> CoreResult<()> {
            self.loaded_path = None;
            self.loaded_url = Some(url.to_string());
            self.position = Duration::ZERO;
            self.finished = false;
            self.playing = false;
            Ok(())
        }

        fn play(&mut self) -> CoreResult<()> {
            self.playing = true;
            Ok(())
        }

        fn pause(&mut self) -> CoreResult<()> {
            self.playing = false;
            Ok(())
        }

        fn stop(&mut self) -> CoreResult<()> {
            self.playing = false;
            self.position = Duration::ZERO;
            self.finished = false;
            Ok(())
        }

        fn seek(&mut self, position: Duration) -> CoreResult<()> {
            self.position = position;
            Ok(())
        }

        fn set_volume(&mut self, volume: f32) {
            self.volume = volume;
        }

        fn position(&self) -> Duration {
            self.position
        }

        fn is_finished(&self) -> bool {
            self.finished
        }
    }

    impl AudioDspControl for MockBackend {
        fn set_dsp(&mut self, settings: DspSettings) {
            self.dsp = settings;
        }
    }

    impl AudioMetering for MockBackend {
        fn levels(&self) -> AudioLevels {
            self.levels
        }
    }

    fn make_track(name: &str, secs: u64) -> Track {
        Track::with_metadata(
            format!("music/{name}.mp3"),
            TrackMetadata {
                title: Some(name.to_string()),
                artist: Some("Velvet Artist".to_string()),
                album: Some("Midnight Sessions".to_string()),
                duration: Some(Duration::from_secs(secs)),
                ..Default::default()
            },
        )
    }

    #[test]
    fn format_duration_formats_minutes_and_hours() {
        assert_eq!(format_duration(Duration::from_secs(65)), "01:05");
        assert_eq!(format_duration(Duration::from_secs(3661)), "01:01:01");
    }

    #[test]
    fn track_display_title_falls_back_to_file_stem() {
        let track = Track::from_path("music/midnight_groove.mp3");
        assert_eq!(track.display_title(), "midnight_groove");
        assert_eq!(track.format, AudioFormat::Mp3);
    }

    #[test]
    fn playlist_reorder_updates_current_index() {
        let mut pl = Playlist::new();
        pl.add_tracks([make_track("A", 100), make_track("B", 200), make_track("C", 300)]);
        pl.select(1).unwrap();
        assert_eq!(pl.current_track().unwrap().display_title(), "B");

        pl.move_track(1, 0).unwrap();
        assert_eq!(pl.current_index(), Some(0));
        assert_eq!(pl.current_track().unwrap().display_title(), "B");
    }

    #[test]
    fn controller_auto_advances_and_respects_repeat_modes() {
        let backend = MockBackend {
            default_duration: Some(Duration::from_secs(180)),
            ..Default::default()
        };
        let mut ctrl = PlayerController::new(backend);
        ctrl.add_tracks([make_track("Track 1", 180), make_track("Track 2", 200)]);

        ctrl.execute(PlayerCommand::Play).unwrap();
        assert_eq!(ctrl.state(), PlaybackState::Playing);
        assert_eq!(ctrl.playlist().current_index(), Some(0));

        // Finish Track 1 -> advances to Track 2
        ctrl.backend_mut().finished = true;
        ctrl.tick();
        assert_eq!(ctrl.playlist().current_index(), Some(1));
        assert_eq!(ctrl.state(), PlaybackState::Playing);

        // RepeatMode::One keeps playing Track 2
        ctrl.execute(PlayerCommand::SetRepeat(RepeatMode::One)).unwrap();
        ctrl.backend_mut().finished = true;
        ctrl.tick();
        assert_eq!(ctrl.playlist().current_index(), Some(1));
        assert_eq!(ctrl.state(), PlaybackState::Playing);

        // RepeatMode::Off stops at end of playlist
        ctrl.execute(PlayerCommand::SetRepeat(RepeatMode::Off)).unwrap();
        ctrl.backend_mut().finished = true;
        ctrl.tick();
        assert_eq!(ctrl.state(), PlaybackState::Stopped);
    }

    #[test]
    fn previous_restarts_track_when_past_three_seconds() {
        let mut ctrl = PlayerController::new(MockBackend::default());
        ctrl.add_tracks([make_track("Track 1", 180), make_track("Track 2", 200)]);
        ctrl.execute(PlayerCommand::PlayIndex(1)).unwrap();

        ctrl.backend_mut().position = Duration::from_secs(10);
        ctrl.execute(PlayerCommand::Previous).unwrap();
        assert_eq!(ctrl.playlist().current_index(), Some(1));
        assert_eq!(ctrl.backend().position(), Duration::ZERO);

        // Pressing previous again at 0s jumps to Track 1
        ctrl.execute(PlayerCommand::Previous).unwrap();
        assert_eq!(ctrl.playlist().current_index(), Some(0));
    }

    #[test]
    fn volume_and_mute_control_effective_backend_gain() {
        let mut ctrl = PlayerController::new(MockBackend::default());
        ctrl.execute(PlayerCommand::SetVolume(0.6)).unwrap();
        assert!((ctrl.backend().volume - 0.6).abs() < f32::EPSILON);

        ctrl.execute(PlayerCommand::ToggleMute).unwrap();
        assert!(ctrl.is_muted());
        assert_eq!(ctrl.backend().volume, 0.0);

        ctrl.execute(PlayerCommand::ToggleMute).unwrap();
        assert!(!ctrl.is_muted());
        assert!((ctrl.backend().volume - 0.6).abs() < f32::EPSILON);
    }

    #[test]
    fn ab_loop_seeks_back_to_point_a_on_tick() {
        let mut ctrl = PlayerController::new(MockBackend {
            default_duration: Some(Duration::from_secs(180)),
            ..Default::default()
        });
        ctrl.add_track(make_track("Loopable", 180));
        ctrl.execute(PlayerCommand::Play).unwrap();

        ctrl.backend_mut().position = Duration::from_secs(10);
        ctrl.execute(PlayerCommand::CycleAbLoop).unwrap();
        assert_eq!(ctrl.ab_loop().point_a, Some(Duration::from_secs(10)));
        assert_eq!(ctrl.ab_loop().point_b, None);

        ctrl.backend_mut().position = Duration::from_secs(20);
        ctrl.execute(PlayerCommand::CycleAbLoop).unwrap();
        assert!(ctrl.ab_loop().is_active());

        // Reaching point B triggers seek back to point A
        ctrl.backend_mut().position = Duration::from_secs(21);
        ctrl.tick();
        assert_eq!(ctrl.backend().position(), Duration::from_secs(10));

        // Cycling a third time clears the A-B loop
        ctrl.execute(PlayerCommand::CycleAbLoop).unwrap();
        assert!(!ctrl.ab_loop().is_active());
    }

    #[test]
    fn up_next_queue_takes_priority_on_next_and_auto_advance() {
        let mut ctrl = PlayerController::new(MockBackend::default());
        ctrl.add_tracks([
            make_track("One", 100),
            make_track("Two", 100),
            make_track("Three", 100),
        ]);
        ctrl.execute(PlayerCommand::PlayIndex(0)).unwrap();
        ctrl.execute(PlayerCommand::EnqueueNext(2)).unwrap();
        assert_eq!(ctrl.playlist().queue_position(2), Some(1));

        ctrl.execute(PlayerCommand::Next).unwrap();
        assert_eq!(ctrl.playlist().current_index(), Some(2));
        assert!(ctrl.playlist().up_next().is_empty());
    }

    #[test]
    fn playlist_sort_dedup_and_favorites_filter() {
        let mut pl = Playlist::new();
        pl.add_tracks([
            make_track("Charlie", 300),
            make_track("Alpha", 120),
            make_track("Bravo", 200),
            make_track("Alpha", 120), // duplicate path
        ]);
        assert_eq!(pl.remove_duplicates(), 1);
        assert_eq!(pl.len(), 3);

        pl.select(0).unwrap(); // Charlie
        pl.sort_by(PlaylistSortKey::Title);
        assert_eq!(pl.tracks()[0].display_title(), "Alpha");
        assert_eq!(pl.tracks()[1].display_title(), "Bravo");
        assert_eq!(pl.tracks()[2].display_title(), "Charlie");
        assert_eq!(pl.current_track().unwrap().display_title(), "Charlie");

        pl.toggle_favorite(1).unwrap(); // Bravo
        assert_eq!(pl.filtered_indices("", true), vec![1]);
    }

    #[test]
    fn eq_presets_and_band_clamping() {
        let mut eq = EqualizerSettings::default();
        assert!(eq.is_flat());

        eq.apply_preset(EqPreset::BassBoost);
        assert_eq!(eq.preset, EqPreset::BassBoost);
        assert!(!eq.is_flat());
        assert!(eq.bands_db[0] > 5.0);

        eq.set_band(0, 99.0);
        assert_eq!(eq.bands_db[0], EQ_MAX_DB);
        assert_eq!(eq.preset, EqPreset::Custom);
    }

    #[test]
    fn m3u_export_and_parse_round_trip() {
        let tracks = vec![make_track("First", 125), make_track("Second", 240)];
        let m3u = export_m3u_string(&tracks);
        assert!(m3u.starts_with("#EXTM3U"));
        assert!(m3u.contains("#EXTINF:125,Velvet Artist - First"));

        let parsed = parse_m3u_str(&m3u, None);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0], PathBuf::from("music/First.mp3"));
        assert_eq!(parsed[1], PathBuf::from("music/Second.mp3"));
    }

    #[test]
    fn session_state_round_trip_json() {
        let mut session = SessionState {
            volume: 0.72,
            theme_id: "cyber".to_string(),
            show_eq_drawer: true,
            compact_mode: true,
            window_size: Some([1024.0, 720.0]),
            window_pos: Some([120.0, 80.0]),
            window_maximized: false,
            ..Default::default()
        };
        session.dsp.speed = 1.25;
        session.dsp.eq.apply_preset(EqPreset::Rock);

        let json = serde_json::to_string(&session).unwrap();
        let restored: SessionState = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, session);
    }

    #[test]
    fn music_library_groups_by_artist_album_year_and_persists_state() {
        let mut lib = MusicLibrary::new();
        let t1 = Track::with_metadata(
            "music/track2.mp3",
            TrackMetadata {
                title: Some("Song Two".into()),
                artist: Some("Miles Davis".into()),
                album: Some("Kind of Blue".into()),
                genre: Some("Jazz".into()),
                year: Some(1959),
                track_number: Some(2),
                duration: Some(Duration::from_secs(300)),
                ..Default::default()
            },
        );
        let t2 = Track::with_metadata(
            "music/track1.mp3",
            TrackMetadata {
                title: Some("Song One".into()),
                artist: Some("Miles Davis".into()),
                album: Some("Kind of Blue".into()),
                genre: Some("Jazz".into()),
                year: Some(1959),
                track_number: Some(1),
                duration: Some(Duration::from_secs(240)),
                ..Default::default()
            },
        );
        let t3 = Track::with_metadata(
            "music/daft.mp3",
            TrackMetadata {
                title: Some("Giorgio".into()),
                artist: Some("Daft Punk".into()),
                album: Some("Random Access Memories".into()),
                genre: Some("Electronic".into()),
                year: Some(2013),
                track_number: Some(3),
                duration: Some(Duration::from_secs(544)),
                ..Default::default()
            },
        );

        assert_eq!(lib.upsert_tracks([&t1, &t2, &t3]), 3);
        lib.set_favorite(Path::new("music/track1.mp3"), true);
        lib.record_play(Path::new("music/daft.mp3"));
        lib.record_play(Path::new("music/daft.mp3"));

        // Upserting again preserves favorite & play_count
        assert_eq!(lib.upsert_tracks([&t1, &t2, &t3]), 0);
        assert!(lib.is_favorite(Path::new("music/track1.mp3")));
        assert_eq!(
            lib.query_tracks(LibraryView::MostPlayed, None, "")[0].play_count,
            2
        );

        // Artist grouping sorted alphabetically
        let artists = lib.groups(LibraryView::ByArtist, "");
        assert_eq!(artists.len(), 2);
        assert_eq!(artists[0].key, "Daft Punk");
        assert_eq!(artists[1].key, "Miles Davis");
        assert_eq!(artists[1].track_count, 2);

        // Album tracks sorted by track_number (Track 1 before Track 2)
        let album_tracks = lib.query_tracks(LibraryView::ByAlbum, Some("Kind of Blue"), "");
        assert_eq!(album_tracks.len(), 2);
        assert_eq!(album_tracks[0].display_title(), "Song One");
        assert_eq!(album_tracks[1].display_title(), "Song Two");

        // Year grouping sorted newest first (2013 before 1959)
        let years = lib.groups(LibraryView::ByYear, "");
        assert_eq!(years[0].key, "2013");
        assert_eq!(years[1].key, "1959");

        // WMP-style hierarchical drill-down: Artist -> Albums -> Tracks
        let miles_albums = lib.albums_in_group(LibraryView::ByArtist, "Miles Davis", "");
        assert_eq!(miles_albums.len(), 1);
        assert_eq!(miles_albums[0].key, "Kind of Blue");
        assert_eq!(miles_albums[0].subtitle.as_deref(), Some("1959"));

        let drill_tracks =
            lib.tracks_for_album(Some((LibraryView::ByArtist, "Miles Davis")), "Kind of Blue", "");
        assert_eq!(drill_tracks.len(), 2);
        assert_eq!(drill_tracks[0].display_title(), "Song One");
        assert_eq!(drill_tracks[1].display_title(), "Song Two");

        // JSON persistence round-trip
        let json = serde_json::to_string(&lib).unwrap();
        let restored: MusicLibrary = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, lib);
    }

    #[test]
    fn music_library_o1_index_scales_to_10000_tracks() {
        let mut lib = MusicLibrary::new();
        let tracks: Vec<Track> = (0..10_000)
            .map(|i| {
                Track::with_metadata(
                    format!("music/artist_{}/album_{}/track_{i}.mp3", i % 200, i % 500),
                    TrackMetadata {
                        title: Some(format!("Track {i}")),
                        artist: Some(format!("Artist {}", i % 200)),
                        album: Some(format!("Album {}", i % 500)),
                        genre: Some(format!("Genre {}", i % 20)),
                        year: Some(1980 + (i % 45) as u32),
                        track_number: Some((i % 15 + 1) as u32),
                        duration: Some(Duration::from_secs(210)),
                        ..Default::default()
                    },
                )
            })
            .collect();

        let start = std::time::Instant::now();
        assert_eq!(lib.upsert_tracks(tracks.iter()), 10_000);
        // Re-upserting all 10,000 tracks must stay fast via O(1) path_index
        assert_eq!(lib.upsert_tracks(tracks.iter()), 0);
        let groups = lib.groups(LibraryView::ByArtist, "");
        assert_eq!(groups.len(), 200);
        let elapsed = start.elapsed();
        assert!(
            elapsed < Duration::from_secs(2),
            "10k-track upsert + re-upsert + grouping took too long: {elapsed:?}"
        );
    }

    #[test]
    fn controller_propagates_dsp_commands_to_backend() {
        let mut ctrl = PlayerController::new(MockBackend::default());
        ctrl.execute(PlayerCommand::ApplyEqPreset(EqPreset::Rock))
            .unwrap();
        ctrl.execute(PlayerCommand::SetBalance(-0.5)).unwrap();
        ctrl.execute(PlayerCommand::SetSpeed(1.5)).unwrap();
        ctrl.execute(PlayerCommand::SetReplayGain(ReplayGainMode::Track))
            .unwrap();
        ctrl.execute(PlayerCommand::SetCrossfadeSecs(3.5)).unwrap();
        ctrl.execute(PlayerCommand::SetGapless(false)).unwrap();

        assert_eq!(ctrl.backend().dsp.eq.preset, EqPreset::Rock);
        assert!((ctrl.backend().dsp.balance - (-0.5)).abs() < f32::EPSILON);
        assert!((ctrl.backend().dsp.speed - 1.5).abs() < f32::EPSILON);
        assert_eq!(ctrl.backend().dsp.replaygain, ReplayGainMode::Track);
        assert!((ctrl.backend().dsp.crossfade_secs - 3.5).abs() < f32::EPSILON);
        assert!(!ctrl.backend().dsp.gapless);
    }

    #[test]
    fn parse_lrc_lyrics_and_find_active_line() {
        let lrc = "\
[ar:Velvet Artist]
[00:05.00]First line
[00:12.50][01:00.00]Chorus line
[00:20.00]Second verse
";
        let lyrics = parse_lyrics(lrc);
        assert!(lyrics.synced);
        assert_eq!(lyrics.lines.len(), 4);
        assert_eq!(lyrics.lines[0].text, "First line");
        assert_eq!(lyrics.lines[1].text, "Chorus line");
        assert_eq!(lyrics.lines[2].text, "Second verse");
        assert_eq!(lyrics.lines[3].text, "Chorus line");

        assert_eq!(lyrics.active_line_index(Duration::from_secs(2)), None);
        assert_eq!(lyrics.active_line_index(Duration::from_secs(6)), Some(0));
        assert_eq!(lyrics.active_line_index(Duration::from_secs(15)), Some(1));
        assert_eq!(lyrics.active_line_index(Duration::from_secs(65)), Some(3));
    }

    #[test]
    fn replaygain_parser_and_tag_editor_work() {
        assert!((parse_replaygain_db("-6.50 dB").unwrap() - (-6.5)).abs() < 1e-4);
        assert!((parse_replaygain_db("+2.25db").unwrap() - 2.25).abs() < 1e-4);
        assert!(parse_replaygain_db("invalid").is_none());

        let mut meta = TrackMetadata::default();
        let edit = TrackTagEdit {
            title: " Midnight ".into(),
            artist: "Velvet".into(),
            album: "Sessions".into(),
            genre: "Jazz".into(),
            year: "2027".into(),
            track_number: "4".into(),
            comment: "Mastered".into(),
        };
        edit.apply_to(&mut meta);
        assert_eq!(meta.title.as_deref(), Some("Midnight"));
        assert_eq!(meta.year, Some(2027));
        assert_eq!(meta.track_number, Some(4));
    }

    #[test]
    fn saved_playlists_crud_and_persistence() {
        let mut lib = MusicLibrary::new();
        let t1 = make_track("One", 120);
        let t2 = make_track("Two", 180);
        lib.upsert_tracks([&t1, &t2]);

        lib.save_named_playlist("Chill Mix", vec![t1.path.clone(), t2.path.clone()]);
        assert_eq!(lib.saved_playlist_groups("").len(), 1);
        assert_eq!(lib.saved_playlist_track_indices("Chill Mix", "").len(), 2);

        let json = serde_json::to_string(&lib).unwrap();
        let restored: MusicLibrary = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.saved_playlists.len(), 1);

        assert!(lib.delete_named_playlist("Chill Mix"));
        assert!(lib.saved_playlists.is_empty());
    }

    #[test]
    fn bookmarks_resume_position_and_radio_stations_persist() {
        let mut lib = MusicLibrary::new();
        let track = make_track("Podcast Episode 1", 3600);
        lib.upsert_track(&track);

        // Bookmarks sorted by timestamp
        lib.add_bookmark(&track.path, Duration::from_secs(600), "Chapter 2");
        lib.add_bookmark(&track.path, Duration::from_secs(30), "Intro");
        let bms = lib.bookmarks_for(&track.path);
        assert_eq!(bms.len(), 2);
        assert_eq!(bms[0].label, "Intro");
        assert_eq!(bms[1].label, "Chapter 2");

        // Resume position
        lib.set_resume_position(&track.path, Some(Duration::from_secs(1234)));
        assert_eq!(
            lib.resume_position(&track.path),
            Some(Duration::from_secs(1234))
        );

        // Radio stations CRUD
        lib.add_radio_station(
            "Groove Salad",
            "https://ice1.somafm.com/groovesalad-128-mp3",
            Some("Ambient".into()),
        );
        assert_eq!(lib.radio_stations.len(), 1);

        // JSON round-trip
        let json = serde_json::to_string(&lib).unwrap();
        let restored: MusicLibrary = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.bookmarks_for(&track.path).len(), 2);
        assert_eq!(
            restored.resume_position(&track.path),
            Some(Duration::from_secs(1234))
        );
        assert_eq!(restored.radio_stations.len(), 1);

        assert!(lib.remove_bookmark(&track.path, 0));
        assert_eq!(lib.bookmarks_for(&track.path).len(), 1);
        assert!(lib.remove_radio_station("https://ice1.somafm.com/groovesalad-128-mp3"));
        assert!(lib.radio_stations.is_empty());
    }

    #[test]
    fn controller_plays_internet_radio_stream() {
        let mut ctrl = PlayerController::new(MockBackend::default());
        ctrl.execute(PlayerCommand::PlayStream {
            name: "Groove Salad".into(),
            url: "https://ice1.somafm.com/groovesalad-128-mp3".into(),
        })
        .unwrap();
        let snap = ctrl.snapshot();
        assert_eq!(snap.state, PlaybackState::Playing);
        assert_eq!(snap.active_stream_name.as_deref(), Some("Groove Salad"));
        assert_eq!(
            ctrl.backend().loaded_url.as_deref(),
            Some("https://ice1.somafm.com/groovesalad-128-mp3")
        );

        ctrl.execute(PlayerCommand::Stop).unwrap();
        assert_eq!(ctrl.snapshot().active_stream_name, None);
    }

    #[test]
    fn cue_sheet_parser_extracts_tracks_and_durations() {
        let cue = r#"
REM GENRE Jazz
REM DATE 1959
PERFORMER "Miles Davis"
TITLE "Kind of Blue"
FILE "kind_of_blue.flac" WAVE
  TRACK 01 AUDIO
    TITLE "So What"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    TITLE "Freddie Freeloader"
    INDEX 01 09:22:37
"#;
        let sheet = parse_cue_str(cue, Some(Path::new("albums")));
        assert_eq!(sheet.album_title.as_deref(), Some("Kind of Blue"));
        assert_eq!(sheet.album_performer.as_deref(), Some("Miles Davis"));
        assert_eq!(sheet.year, Some(1959));
        assert_eq!(sheet.tracks.len(), 2);

        let tracks = sheet.into_tracks();
        assert_eq!(tracks[0].display_title(), "So What");
        assert_eq!(tracks[0].metadata.cue_start_ms, Some(0));
        assert!(tracks[0].metadata.duration.unwrap().as_secs() == 9 * 60 + 22);
        assert_eq!(tracks[1].display_title(), "Freddie Freeloader");
        assert!(tracks[1].metadata.cue_start_ms.unwrap() > 562_000);
        assert!(tracks[0].path.ends_with("kind_of_blue.flac"));
    }

    #[test]
    fn controller_propagates_stereo_width_and_crossfeed() {
        let mut ctrl = PlayerController::new(MockBackend::default());
        ctrl.execute(PlayerCommand::SetStereoWidth(1.6)).unwrap();
        ctrl.execute(PlayerCommand::SetCrossfeed(true)).unwrap();
        assert!((ctrl.backend().dsp.stereo_width - 1.6).abs() < f32::EPSILON);
        assert!(ctrl.backend().dsp.crossfeed);
    }
}
