# Changelog

All notable changes to VelvetAmp are documented in this file.

## [0.3.0] - 2027-01-02

### Added
- **Audio Output Device Selector**: Enumerate and hot-switch OS audio output devices (USB DACs, headphones, speakers) directly from the EQ & FX drawer with session persistence.
- **Audiophile DSP Upgrades**: Real-time **Stereo M/S Width** (`0%–200%`), **Meier Headphone Crossfeed** (`700 Hz` low-pass cross-channel blend), and **Batch Album ReplayGain Scanner** (`📊 Scan Album RG` in Library Album view writing both `REPLAYGAIN_TRACK_GAIN` and `REPLAYGAIN_ALBUM_GAIN`).
- **CUE Sheet Support**: Parse `.cue` album sheets (`parse_cue_str`, `load_cue_file`) to play single-file FLAC/MP3/WAV album rips as individual virtual tracks with accurate `INDEX 01` start offsets and durations.
- **Online Cover Art Fetcher**: One-click `🖼 Fetch Cover Art` in Track Info queries MusicBrainz & Cover Art Archive and saves `cover.jpg` directly into the track folder.
- **Global Background Hotkeys**: System-wide `Ctrl+Alt+Space`, `Ctrl+Alt+Left`, and `Ctrl+Alt+Right` shortcuts (`global-hotkey`) when minimized to tray.
- **Discord Rich Presence & ListenBrainz Scrobbling**: Optional Discord "Now Playing" status and background ListenBrainz `playing_now` / `single` scrobbling configured in the Integrations modal (`⚙`).
- **Package Manager Manifests**: Added WinGet (`packaging/winget/`), Homebrew Cask (`packaging/homebrew/velvetamp.rb`), and Arch AUR (`packaging/aur/PKGBUILD`) manifests.

### Fixed
- **CI & 4-Platform Release Workflow**: Fixed `iscc` `CommandInfo.Source` invocation in `packaging/windows/build-windows.ps1`, fixed Android `winit::platform::android::activity::AndroidApp` import in `crates/velvetamp/src/lib.rs`, and resolved Linux/Rust 1.101 clippy lints in `media_controls.rs` and `visualizer.rs`.

## [0.2.0] - 2027-01-02

### Added
- **System Tray & Minimize-to-Tray**: Cross-platform OS system tray icon (`tray-icon`) with quick Play/Pause, Next, Previous, Show/Hide window, and Quit controls.
- **SoundCloud-Style Waveform Seek Bar**: Asynchronous background PCM peak extraction (`compute_waveform_peaks`) driving an interactive click/drag amplitude waveform scrubber with A-B loop range overlay and hover timestamp preview.
- **Internet Radio / Live Stream Player**: Stream HTTP/HTTPS MP3, AAC, and OGG live audio stations (`ureq` + `StreamReadSeek`), manage favorite stations under `Library → Radio`, and load curated SomaFM starter stations.
- **Built-In ReplayGain Loudness Scanner**: One-click `📊 Scan ReplayGain` in Track Info that computes ITU-R BS.1770 / ReplayGain 2.0 gated RMS track gain (`-18 dBFS` reference) and writes `REPLAYGAIN_TRACK_GAIN` directly to disk via `lofty`.
- **Podcast / Audiobook Bookmarks & Auto-Resume**: Save named timestamp bookmarks (`🔖`) per track in `MusicLibrary`, click to jump, and automatically save/restore resume positions for long tracks (`≥ 5 min`).
- **Synchronized Lyrics Panel (`Y`)**: Displays sidecar `.lrc` and embedded audio lyrics with clickable timestamp lines and active-line highlighting.
- **Inline Audio Tag Editor**: Edit Title, Artist, Album, Genre, Year, Track #, and Comment directly in the Track Info modal and save to disk via `lofty`.
- **OS Media Keys & Now Playing Integration**: Native Windows SMTC, macOS Now Playing, and Linux MPRIS media control support (`souvlaki`).
- **ReplayGain, Crossfade & Gapless Playback**: Overlapping crossfade transitions, gapless queuing, and Track/Album ReplayGain normalization.
- **Saved Custom & Smart Library Playlists**: Save/delete named playlists and browse Smart views (`Recently Added`, `Never Played`).
- **About Dialog & Support Link**: Added About VelvetAmp dialog (`ℹ`) with version info, GitHub/crates.io links, and Buy Me a Coffee support button.

## [0.1.0] - 2027-01-01

### Added
- **Core Audio Player**: Native Rust desktop player (`eframe`/`egui` + `rodio` + `symphonia` + `lofty`) supporting MP3, MP2, MP1, MPEG, FLAC, WAV, OGG, M4A, and AAC.
- **Stutter-Free Buffered Playback**: Dedicated background pre-decoder thread with a 256 KB sequential file read buffer, 2-second zero-`unsafe` lock-free SPSC atomic PCM ring buffer (`BufferedSource`) with instant seek support, and UI-offloaded 512-point FFT metering (`MeterAnalyzer`).
- **Real-Time 10-Band Graphic EQ & DSP**: Cascaded RBJ biquad peaking filters (`32 Hz`–`16 kHz`), `±12 dB` preamp, 10 built-in presets, stereo balance (`L/R`), playback speed (`0.5x`–`2.0x`), fast-path flat bypass, and soft-clipping limiter.
- **4 Interactive Visualizer Modes**: FFT Spectrum + Peak Hold, Mirror Bars, Oscilloscope Waveform, and Dual, plus stereo L/R VU meters with peak ticks.
- **Persistent WMP-Style Music Library**: Persisted in `library.json` with O(1) path indexing; hierarchical drill-down (**Artists → Albums → Tracks**, plus Genres, Years, Favorites, Most Played, Recent), `← Back` / breadcrumb navigation, multi-select checkboxes at every level, watched folders, and non-blocking background folder scanning/rescanning with live progress bar and Cancel.
- **Playlist & Playback Power Tools**: M3U/M3U8 import & export, Up Next play queue (`+Q`), synced favorites (`★`), sorting & deduplication, A-B section loop with seek-bar markers, countdown sleep timer, embedded/sidecar album artwork, clickable elapsed/remaining clock, and Track Technical Info inspector.
- **8 Curated Themes**: Velvet Midnight, Classic Winamp, Obsidian Gold, Cyber Synth, Nordic Frost, Ember Vinyl, Emerald Studio, and Alabaster Light.
- **Fixed-Size Mini Window & Session Persistence**: Automatic save/restore of window size, position, maximized state, Mini mode (`680×272` / `680×468` with EQ), EQ/DSP settings, theme, visualizer mode, and playlist.
- **Cross-Platform Installers & CI**: Native packaging scripts and GitHub Actions release workflow for Windows (`.exe` setup, Inno Setup, portable `.zip`), macOS (Universal `.dmg`), Linux (`.deb`, `.AppImage`), and Android (`.apk`).

### Optimized & Refactored
- **Binary Size (−38.9%)**: Enabled LTO, symbol stripping, `opt-level = "s"`, `panic = "abort"`, removed duplicate `rodio` decoders in favor of `symphonia-*`, trimmed `image` codecs, and made `eframe/accesskit` an optional `accessibility` feature (`velvetamp.exe`: `10.04 MB → 6.14 MB`; Windows `setup.exe`: `4.08 MB → 2.84 MB`).
- **UI & Library Performance**: Added version-keyed `LibraryScreenCache` & `PlaylistFilterCache`, virtualized `ScrollArea::show_rows` rendering, allocation-free ASCII case-insensitive search/sort, and coalescing background `library.json` persistence.
- **DRY & SOLID Architecture**: Unified `TrackMetadata` and `LibraryTrack` via `serde(flatten)`, extracted atomic `storage.rs` (`Repository<T>`), segregated `AudioBackend` into `AudioTransport` / `AudioDspControl` / `AudioMetering`, introduced `MetadataReader`, converted themes & visualizers to OCP descriptor tables, and split `app.rs` into `window.rs`, `scanner.rs`, and `ui/{deck,eq,playlist,library,modals,cover}.rs`.
