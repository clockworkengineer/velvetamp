# VelvetAmp

[![Crates.io](https://img.shields.io/crates/v/velvetamp.svg)](https://crates.io/crates/velvetamp)
[![CI](https://github.com/clockworkengineer/velvetamp/actions/workflows/ci.yml/badge.svg)](https://github.com/clockworkengineer/velvetamp/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](https://github.com/clockworkengineer/velvetamp)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-support-FFDD00?logo=buy-me-a-coffee&logoColor=black)](https://buymeacoffee.com/roberttizz1)

A sleek, native Rust MPEG & audio file player with stutter-free buffered playback, real-time 10-band DSP, 512-point FFT visualization, album artwork, a persistent Windows Media Player–style Music Library, and cross-platform installers.

## Features

- **Stutter-Free Audio Engine (`rodio` + `symphonia`)**: Plays MP3, MP2, MP1, MPEG, FLAC, WAV, OGG, M4A, and AAC via a dedicated background pre-decoder thread with a **256 KB sequential file buffer** and a **2-second lock-free SPSC PCM ring buffer** so playback rides cleanly through heavy CPU or disk load.
- **10-Band Graphic Equalizer & DSP**: Live RBJ biquad peaking filters (`32 Hz`–`16 kHz`) + Preamp (`±12 dB`), 10 built-in presets (*Flat, Bass Boost, Vocal, Rock, Electronic, Jazz, Classical, Acoustic, Late Night, Club*), Stereo Balance (`L/R`), Playback Speed (`0.5x`–`2.0x`), fast-path flat bypass, and soft-clipping limiter.
- **UI-Offloaded 512-Point FFT Visualizer**: 4 interactive modes (click visualizer or press `V`): **FFT Spectrum + Peak Hold**, **Mirror Bars**, **Oscilloscope Waveform**, and **Dual**, plus stereo L/R VU meters with peak-hold ticks.
- **Album Artwork**: Extracts embedded cover art via `lofty` (with fallback to `cover.jpg` / `folder.jpg` / `album.jpg` / `front.jpg` in the track folder) and a stylized vinyl disc emblem when absent.
- **Persistent WMP-Style Music Library**: Saves indexed tracks, watched folders, favorites, and play counts in `library.json` across launches; drill down **Artists → Albums → Tracks** (plus **Genres**, **Years**, **Favorites**, **Most Played**, and **Recent**) with **`← Back`** / clickable breadcrumbs, multi-select checkboxes at every level, and **non-blocking background folder scanning/rescanning with live progress bar and Cancel**.
- **Playlist Power Tools**: Drag-and-drop files/folders/playlists, **M3U / M3U8 Import & Export**, **Up Next Play Queue** (`+Q`), **Favorites (`★`)** with filter toggle, **Sort** (Title, Artist, Album, Duration, Format, Track #, Reverse), **Remove Duplicates**, virtualized O(1) scrolling, live search, and **Track Technical Info Inspector**.
- **A-B Section Loop & Sleep Timer**: Mark points A and B to loop any passage (visualized on the seek bar), and set a countdown sleep timer (`15`–`90` min) that automatically pauses playback.
- **8 Premium Themes**: *Velvet Midnight*, *Classic Winamp*, *Obsidian Gold*, *Cyber Synth*, *Nordic Frost*, *Ember Vinyl*, *Emerald Studio*, and *Alabaster Light*.
- **Fixed-Size Mini Window & Session Persistence**: Toggle between your saved Full window and a fixed-size Mini window (`680×272`, or `680×468` with EQ open) with `C`; window size, position, maximized state, active tab, library view, EQ, and playlist restore automatically on launch.

## Workspace Layout

- `crates/velvetamp` — Native desktop/Android GUI (`eframe` / `egui`): `app.rs` coordinator, `window.rs` (`WindowManager`), `scanner.rs` (async folder scanner + coalescing `BackgroundLibrarySaver`), `theme.rs` (8 OCP themes), `visualizer.rs` (4 OCP visualizer strategies), and modular `ui/` (`deck.rs`, `eq.rs`, `playlist.rs`, `library.rs`, `modals.rs`, `cover.rs`)
- `crates/velvetamp-core` — Core domain models (`Track`, `TrackMetadata`, `Playlist`, `MusicLibrary`, `DspSettings`, `AbLoop`, `SleepTimer`, `SessionState`), segregated audio traits (`AudioTransport`, `AudioDspControl`, `AudioMetering`, `MetadataReader`), atomic `storage.rs` (`Repository<T>`, `JsonFileRepository<T>`, `walk_audio_directory`), M3U parser/exporter, and `PlayerController`
- `crates/velvetamp-audio` — Real-time audio engine (`RodioBackend`), lock-free `BufferedSource` pre-decoder, live 10-band biquad `DspSource`, raw tap `MeteringSource` + UI-thread `MeterAnalyzer` FFT, and `LoftyMetadataReader` + cover art extraction

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Space` | Play / Pause |
| `Left` / `Right` | Seek -5s / +5s (`Shift` for ±15s) |
| `Up` / `Down` | Volume +5% / -5% |
| `N` / `P` | Next / Previous track |
| `M` | Mute / Unmute |
| `S` | Toggle Shuffle |
| `R` | Cycle Repeat (`Off` / `All` / `One`) |
| `A` | Cycle A-B Section Loop |
| `E` | Toggle 10-Band EQ & FX Drawer |
| `V` | Cycle Visualizer Mode |
| `T` | Cycle Color Theme |
| `C` | Toggle Fixed-Size Mini / Full Window |
| `L` | Toggle Persistent Music Library |
| `Backspace` / `Alt+Left` | Go Back in Library |
| `F` | Focus Search Filter |
| `I` | Inspect Current Track Info |
| `?` | Show Shortcuts Help |

## Getting Started

```sh
cargo run
# Launch directly with files, folders, or .m3u/.m3u8 playlists:
cargo run -- path/to/song.mp3 path/to/music_folder
# Optional: enable OS screen-reader accessibility via accesskit:
cargo run --features accessibility
```

Run tests, lints, and API docs:

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo doc --workspace --no-deps --open
```

## Building Cross-Platform Installers

VelvetAmp ships native packaging scripts and a 4-platform GitHub Actions release workflow (`.github/workflows/release.yml`):

| Platform | Output Formats | Local Build Command |
| :--- | :--- | :--- |
| **Windows** | Self-extracting `.exe` setup, Inno Setup `.exe`, portable `.zip` | `powershell -ExecutionPolicy Bypass -File .\scripts\build-installer.ps1 -Target windows` |
| **macOS** | Drag-to-Applications `.dmg` (native or Universal `arm64 + x86_64`) | `./scripts/build-installer.sh macos` (or `macos-universal`) |
| **Linux** | Debian `.deb` + portable `.AppImage` | `./scripts/build-installer.sh linux` |
| **Android** | Native `.apk` (`arm64` + `x86_64` via `cargo-apk`) | `./scripts/build-installer.sh android` |

All built installers are placed in `dist/`. See [docs/PACKAGING.md](docs/PACKAGING.md) for prerequisites and release details.

## Documentation

- [User Guide](docs/USER_GUIDE.md) — Walkthrough of Library organization, EQ, A-B loop, Mini window, and shortcuts
- [Architecture](docs/ARCHITECTURE.md) — Crate boundaries, SOLID design, stutter-free audio pipeline, and UI caching
- [Packaging & Releases](docs/PACKAGING.md) — Building installers for Windows, macOS, Linux, and Android
- [Contributing](CONTRIBUTING.md) — Dev setup, coding standards, and extension recipes
- [Changelog](CHANGELOG.md) — Release history and optimization milestones

## Support VelvetAmp

If you enjoy VelvetAmp, you can support development here:

[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-roberttizz1-FFDD00?style=for-the-badge&logo=buy-me-a-coffee&logoColor=black)](https://buymeacoffee.com/roberttizz1)
