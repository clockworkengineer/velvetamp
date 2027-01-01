# Contributing to VelvetAmp

Thank you for your interest in VelvetAmp!

## Development Setup

- **Rust**: Stable toolchain supporting **Rust Edition 2024** (`rustup update stable`).
- **Linux system libraries** (Ubuntu/Debian):
  ```bash
  sudo apt-get install -y libasound2-dev libgtk-3-dev libxkbcommon-dev libgl1-mesa-dev
  ```
- **Windows / macOS**: No extra system libraries are required for desktop builds.

## Quality Checks

Before submitting a PR, verify all three checks pass with zero warnings:

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo doc --workspace --no-deps
```

## Architectural Guidelines

VelvetAmp follows **SOLID**, **DRY**, and **zero-`unsafe` audio** principles (see [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)):

- Keep `velvetamp-core` free of GUI and OS audio-device dependencies so domain logic stays fast and testable with mocks.
- Never perform blocking disk I/O, audio decoding, heap allocations, or FFT math inside the real-time OS audio callback (`cpal`).
- Keep UI panels virtualized (`ScrollArea::show_rows`) and backed by version-invalidated caches so large libraries remain O(1) per frame.

## Common Extension Recipes

### Adding a New Theme (OCP)
1. Add a variant to `ThemeId` in `crates/velvetamp/src/theme.rs`.
2. Append one `ThemeSpec { id, key, label, palette }` entry to `THEME_SPECS`.
3. `id_str()`, `from_id_str()`, `label()`, `cycle()`, `palette()`, and the `🎨` menu pick it up automatically.

### Adding a New Visualizer Mode (OCP)
1. Add a variant to `VisualizerMode` in `crates/velvetamp/src/visualizer.rs`.
2. Write a `fn(&egui::Painter, Rect, &AudioLevels, ThemePalette)` renderer function.
3. Append one `VisualizerSpec` entry to `VISUALIZER_SPECS`.

### Adding a New EQ Preset
1. Add a variant to `EqPreset` in `crates/velvetamp-core/src/dsp.rs` and include it in `EqPreset::ALL_BUILTINS`.
2. Define its `label()` and `(preamp_db, [f32; 10])` gain curve in `gains()`.

### Implementing a Custom Backend, Metadata Reader, or Repository
- **Audio backend**: Implement `AudioTransport`, `AudioDspControl`, and `AudioMetering` (from `velvetamp_core::backend`) — `AudioBackend` is automatically satisfied via blanket impl.
- **Metadata reader**: Implement `velvetamp_core::MetadataReader`.
- **Persistence backend**: Implement `velvetamp_core::Repository<T>`.
