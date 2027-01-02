# VelvetAmp

[![Crates.io](https://img.shields.io/crates/v/velvetamp.svg)](https://crates.io/crates/velvetamp)
[![CI](https://github.com/clockworkengineer/velvetamp/actions/workflows/ci.yml/badge.svg)](https://github.com/clockworkengineer/velvetamp/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](https://github.com/clockworkengineer/velvetamp)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-support-FFDD00?logo=buy-me-a-coffee&logoColor=black)](https://buymeacoffee.com/roberttizz1)

A sleek, native Rust MPEG & audio file player with stutter-free buffered playback, real-time 10-band audiophile DSP, SoundCloud-style waveform scrubbing, Internet Radio, synchronized lyrics, a persistent Windows Media Player–style Music Library, and cross-platform installers.

## Features

- **Stutter-Free Audio Engine (`rodio` + `symphonia`)**: Plays MP3, MP2, MP1, MPEG, FLAC, WAV, OGG, M4A, AAC, and `.cue` album sheets via a dedicated background pre-decoder thread with a **256 KB sequential file buffer** and a **2-second lock-free SPSC PCM ring buffer** so playback rides cleanly through heavy CPU or disk load.
- **Audio Output Device Selector**: Switch live between your system default output, USB DACs, headphones, or studio interfaces directly from the EQ & FX drawer.
- **Audiophile 10-Band EQ & DSP**: Live RBJ biquad peaking filters (`32 Hz`–`16 kHz`) + Preamp (`±12 dB`), 10 built-in presets, Stereo Balance (`L/R`), **Stereo M/S Width (`0%–200%`)**, **Meier Headphone Crossfeed**, **Track/Album ReplayGain**, **Gapless & Crossfade (`0–10s`)**, Playback Speed (`0.5x`–`2.0x`), fast-path flat bypass, and soft-clipping limiter.
- **Built-In ReplayGain 2.0 Loudness Scanner**: Scan individual tracks (Track Info → `📊 Scan ReplayGain`) or entire albums in batch (Library Album view → `📊 Scan Album RG`) using ITU-R BS.1770 gated RMS (`-18 dBFS` reference) and write `REPLAYGAIN_TRACK_GAIN` / `REPLAYGAIN_ALBUM_GAIN` tags to disk via `lofty`.
- **SoundCloud-Style Waveform Seek Bar & 512-Point FFT Visualizer**: Async background amplitude waveform scrubber with A-B loop overlay and hover timestamps, plus 4 interactive visualizer modes (`V`): **FFT Spectrum + Peak Hold**, **Mirror Bars**, **Oscilloscope Waveform**, and **Dual**, plus stereo L/R VU meters.
- **Internet Radio / Live Streams**: Stream HTTP/HTTPS MP3, AAC, and OGG Icecast/SHOUTcast stations, save favorites under **Library → Radio**, or load curated SomaFM starter stations with one click.
- **Synchronized Lyrics (`Y`) & Inline Tag Editor (`I`)**: Displays sidecar `.lrc` and embedded lyrics with clickable timestamp lines, edit ID3/Vorbis/MP4 tags directly to disk, and fetch missing album covers online from **MusicBrainz / Cover Art Archive** (`🖼 Fetch Cover Art`).
- **Podcast / Audiobook Bookmarks & Auto-Resume**: Save named timestamp bookmarks (`🔖`) per track and automatically save/restore resume positions for tracks `≥ 5 min`.
- **Persistent WMP-Style Music Library**: Saves indexed tracks, watched folders, saved custom playlists, smart views (*Recently Added*, *Never Played*, *Favorites*, *Most Played*, *Recent*), and play counts in `library.json`; drill down **Artists → Albums → Tracks** with **`← Back`** / breadcrumbs, multi-select checkboxes, and background folder scanning with live progress bar and Cancel.
- **System Tray, OS Media Keys, Global Hotkeys & Integrations**: Minimize-to-tray icon with quick transport menu, native Windows SMTC / macOS Now Playing / Linux MPRIS (`souvlaki`), background **Global Hotkeys** (`Ctrl+Alt+Space / Left / Right`), **Discord Rich Presence**, and **ListenBrainz** scrobbling (`⚙`).
- **8 Premium Themes & Fixed-Size Mini Window**: *Velvet Midnight*, *Classic Winamp*, *Obsidian Gold*, *Cyber Synth*, *Nordic Frost*, *Ember Vinyl*, *Emerald Studio*, and *Alabaster Light*; toggle fixed-size Mini mode (`C`) with full window geometry & session persistence.

## Workspace Layout

- `crates/velvetamp` — Native desktop/Android GUI (`eframe` / `egui`): `app.rs` coordinator, `window.rs`, `scanner.rs`, `tray.rs`, `media_controls.rs`, `hotkeys.rs`, `integrations.rs`, `theme.rs`, `visualizer.rs`, and modular `ui/` (`deck.rs`, `eq.rs`, `playlist.rs`, `library.rs`, `lyrics.rs`, `waveform.rs`, `modals.rs`, `cover.rs`)
- `crates/velvetamp-core` — Core domain models (`Track`, `TrackMetadata`, `Playlist`, `MusicLibrary`, `CueSheet`, `DspSettings`, `Lyrics`, `AbLoop`, `SleepTimer`, `SessionState`), segregated audio traits (`AudioTransport`, `AudioDspControl`, `AudioMetering`, `MetadataReader`), atomic `storage.rs`, M3U & CUE parsers, and `PlayerController`
- `crates/velvetamp-audio` — Real-time audio engine (`RodioBackend` with output device switching & HTTP streaming), lock-free `BufferedSource` pre-decoder, live 10-band biquad + M/S width + Meier crossfeed `DspSource`, `MeteringSource` + UI-thread `MeterAnalyzer` FFT, ReplayGain scanner, waveform peak extractor, MusicBrainz cover fetcher, and `LoftyMetadataReader`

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
| `Y` | Toggle Synchronized Lyrics Panel |
| `V` | Cycle Visualizer Mode |
| `T` | Cycle Color Theme |
| `C` | Toggle Fixed-Size Mini / Full Window |
| `L` | Toggle Persistent Music Library |
| `Backspace` / `Alt+Left` | Go Back in Library |
| `F` | Focus Search Filter |
| `I` | Inspect / Edit Track Tags & Fetch Cover Art |
| `Ctrl+Alt+Space / Left / Right` | Global Background Hotkeys (when enabled) |
| `?` | Show Shortcuts Help |

## Getting Started

```sh
cargo install velvetamp
# Or run from source:
cargo run -- path/to/song.mp3 path/to/album.cue path/to/music_folder
# Optional: enable OS screen-reader accessibility via accesskit:
cargo run --features accessibility
```

Run tests, lints, and API docs:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo doc --workspace --no-deps --open
```

## Building Cross-Platform Installers & Packages

VelvetAmp ships native packaging scripts, package manager manifests (`packaging/winget/`, `packaging/homebrew/`, `packaging/aur/`), and a 4-platform GitHub Actions release workflow (`.github/workflows/release.yml`):

| Platform | Output Formats | Local Build Command |
| :--- | :--- | :--- |
| **Windows** | Self-extracting `.exe` setup, Inno Setup `.exe`, portable `.zip`, WinGet manifest | `powershell -ExecutionPolicy Bypass -File .\scripts\build-installer.ps1 -Target windows` |
| **macOS** | Drag-to-Applications `.dmg` (native or Universal `arm64 + x86_64`), Homebrew Cask | `./scripts/build-installer.sh macos` (or `macos-universal`) |
| **Linux** | Debian `.deb`, portable `.AppImage`, Arch AUR `PKGBUILD` | `./scripts/build-installer.sh linux` |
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
