# VelvetAmp

A sleek, native Rust MPEG & audio file player with real-time DSP, FFT visualization, album artwork, and pro-grade playlist tools.

## Features

- **Real-Time Audio Engine (`rodio` + `symphonia`)**: Plays MP3, MP2, MP1, MPEG, FLAC, WAV, OGG, M4A, and AAC.
- **10-Band Graphic Equalizer & DSP**: Live RBJ biquad peaking filters (`32Hz`–`16kHz`) + Preamp (`±12 dB`), 10 built-in presets (`Flat`, `Bass Boost`, `Vocal`, `Rock`, `Electronic`, `Jazz`, `Classical`, `Acoustic`, `Late Night`, `Club`), Stereo Balance (`L/R`), Playback Speed (`0.5x`–`2.0x`), and soft-clipping limiter.
- **Real 512-Point FFT Visualizer**: 4 interactive modes (click visualizer or press `V`): **FFT Spectrum + Peak Hold**, **Mirror Bars**, **Oscilloscope Waveform**, and **Dual**, plus stereo L/R VU meters with peak-hold ticks.
- **Album Artwork**: Extracts embedded cover art via `lofty` (with fallback to `cover.jpg` / `folder.jpg` / `album.jpg` in the track folder) and a stylized vinyl disc emblem when absent.
- **A-B Section Loop**: Mark points A and B to loop any passage, visualized directly on the seek bar.
- **Sleep Timer**: Countdown timer (`15`–`90` min) that automatically pauses playback.
- **Persistent Music Library**: Automatically saves your indexed tracks, watched music folders, favorites, and play counts in `library.json` across launches; browse & organize by **Artists**, **Albums**, **Genres**, **Years**, **Favorites**, **Most Played**, or **Recently Added**, with one-click *Play All*, *Add to Playlist*, *Queue Next*, and folder *Rescan*.
- **Playlist Power Tools**: Drag-and-drop files/folders/playlists, **M3U / M3U8 Import & Export**, **Up Next Play Queue** (`+Q`), **Favorites (`★`)** with filter toggle, **Sort** (Title, Artist, Album, Duration, Format, Track #, Reverse), **Remove Duplicates**, live search, and **Track Technical Info Inspector**.
- **8 Premium Themes**: *Velvet Midnight*, *Classic Winamp*, *Obsidian Gold*, *Cyber Synth*, *Nordic Frost*, *Ember Vinyl*, *Emerald Studio*, and *Alabaster Light*.
- **Compact Mini-Player & Session Persistence**: Toggle compact deck view (`C`), dynamic window title (`▶ Title — Artist | VelvetAmp`), clickable Elapsed/Remaining clock, and automatic session save/restore.

## Workspace Layout

- `crates/velvetamp` — Native desktop GUI (`eframe` / `egui`) with multi-theme engine, FFT visualizer, EQ drawer, album art, and playlist tools
- `crates/velvetamp-core` — Core domain models (`Track`, `TrackMetadata`, `Playlist`, `DspSettings`, `AbLoop`, `SleepTimer`, `SessionState`), M3U parser/exporter, `AudioBackend` trait, and `PlayerController`
- `crates/velvetamp-audio` — Real audio playback (`rodio` + `symphonia`), live 10-band biquad `DspSource`, 512-point FFT `MeteringSource`, and `lofty` metadata + cover art extraction

## Keyboard Shortcuts

- `Space` — Play / Pause
- `Left` / `Right` — Seek -5s / +5s (`Shift` for ±15s)
- `Up` / `Down` — Volume +5% / -5%
- `N` / `P` — Next / Previous track
- `M` — Mute / Unmute
- `S` — Toggle Shuffle
- `R` — Cycle Repeat (`Off` / `All` / `One`)
- `A` — Cycle A-B Section Loop
- `E` — Toggle 10-Band EQ & FX Drawer
- `V` — Cycle Visualizer Mode
- `T` — Cycle Color Theme
- `C` — Toggle Compact Mini-Player
- `L` — Toggle Persistent Music Library
- `F` — Focus Search Filter
- `I` — Inspect Current Track Info
- `?` — Show Shortcuts Help

## Getting Started

```sh
cargo run
# Or launch directly with files, folders, or .m3u/.m3u8 playlists:
cargo run -- path/to/song.mp3 path/to/music_folder
```

Run tests:

```sh
cargo test
```

## Building Cross-Platform Installers

VelvetAmp ships native packaging scripts and a 4-platform GitHub Actions release workflow (`.github/workflows/release.yml`):

| Platform | Output Formats | Local Build Command |
| :--- | :--- | :--- |
| **Windows** | Self-extracting `.exe` setup, Inno Setup `.exe`, portable `.zip` | `.\scripts\build-installer.ps1 -Target windows` |
| **macOS** | Drag-to-Applications `.dmg` (native or Universal `arm64 + x86_64`) | `./scripts/build-installer.sh macos` (or `macos-universal`) |
| **Linux** | Debian `.deb` + portable `.AppImage` | `./scripts/build-installer.sh linux` |
| **Android** | Native `.apk` (`arm64` + `x86_64` via `cargo-apk`) | `./scripts/build-installer.sh android` (or `.\scripts\build-installer.ps1 -Target android`) |

All built installers are placed in `dist/`. Tagging a commit with `v*` (e.g. `v0.1.0`) automatically builds and publishes installers for all 4 platforms via GitHub Actions.
