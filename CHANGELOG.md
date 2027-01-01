# Changelog

All notable changes to VelvetAmp are documented in this file.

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
