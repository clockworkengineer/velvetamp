# VelvetAmp Architecture

VelvetAmp is structured as a 3-crate Rust workspace following **SOLID** and **DRY** principles so core domain logic, real-time audio DSP, and GUI presentation remain cleanly decoupled and independently testable.

## Workspace & Dependency Graph

```mermaid
flowchart TD
    GUI["velvetamp (eframe / egui GUI & Android cdylib)"]
    AUDIO["velvetamp-audio (rodio + symphonia + lofty + image)"]
    CORE["velvetamp-core (domain models, traits, storage, controller)"]

    GUI --> CORE
    GUI --> AUDIO
    AUDIO --> CORE
```

- **`velvetamp-core`**: Zero GUI or audio-device dependencies. Defines domain models (`Track`, `TrackMetadata`, `Playlist`, `MusicLibrary`, `DspSettings`, `SessionState`), segregated backend traits (`AudioTransport`, `AudioDspControl`, `AudioMetering`, `AudioBackend`, `MetadataReader`), generic persistence (`Repository<T>`, `JsonFileRepository<T>`), M3U support, and `PlayerController<B: AudioBackend>`.
- **`velvetamp-audio`**: Implements `RodioBackend` (satisfying `AudioBackend`), `LoftyMetadataReader` (satisfying `MetadataReader`), lock-free `BufferedSource`, 10-band biquad `DspSource`, lightweight `MeteringSource` + UI-side `MeterAnalyzer`, and embedded/sidecar cover art extraction.
- **`velvetamp`**: Desktop binary (`src/main.rs`) and `velvetamp_app` library (`src/lib.rs`, also exposing `android_main` on Android). Coordinates state in `app.rs` and delegates to focused modules: `window.rs`, `scanner.rs`, `theme.rs`, `visualizer.rs`, and `ui/{deck,eq,playlist,library,modals,cover}.rs`.

---

## Stutter-Free Real-Time Audio Pipeline

To prevent audio dropouts under heavy CPU or disk load, disk I/O, decoding, and FFT analysis are completely decoupled from the real-time OS audio callback (`cpal` / WASAPI / CoreAudio / ALSA):

```mermaid
flowchart LR
    subgraph BG["Background Thread (velvetamp-decoder)"]
        FILE["File + 256 KB BufReader"] --> DEC["Symphonia Decoder (f32)"]
    end
    subgraph RING["Lock-Free SPSC Ring Buffer (~2.0s PCM)"]
        BUF["Box<[AtomicU32]> (Acquire/Release)"]
    end
    subgraph RT["Real-Time OS Audio Callback"]
        DSP["DspSource (10-Band Biquad EQ + Balance + Fast Bypass)"]
        TAP["MeteringSource (Raw 512-Frame Tap via try_lock)"]
        OUT["Speaker Output"]
    end
    subgraph UI["UI Thread (~30 fps)"]
        FFT["MeterAnalyzer (512-pt Hann FFT + Peak Hold + Scope)"]
    end

    DEC --> BUF
    BUF --> DSP --> TAP --> OUT
    TAP -. "try_lock snapshot" .-> FFT
```

Key properties:
- **Zero `unsafe` lock-free ring buffer** (`buffer.rs`): Uses `Box<[AtomicU32]>` storing `f32::to_bits()` with power-of-two masking and `Acquire`/`Release` cursors.
- **Instant EQ & Balance**: `DspSource` runs on the consumer side of the ring buffer, so EQ/balance changes take effect immediately (no 2-second latency) while flat/bypassed playback takes a zero-cost fast path.
- **Instant Seeking**: `BufferedSource::try_seek()` signals the producer thread, flushes the ring buffer, repositions the decoder, and pre-fills before resuming.
- **Zero-jitter metering**: `MeteringSource` performs no trig, FFT, or `log10` on the audio callback; `MeterAnalyzer` computes the 512-point FFT lazily on the UI thread only when a new window arrives.

---

## UI Performance & State Ownership

- **SRP State Owners**:
  - `WindowManager` (`window.rs`): Tracks full-mode size, screen position, maximized state, fixed-size Mini window transitions (`680×272` / `680×468`), startup `ViewportBuilder`, and OS window title.
  - `LibraryUiState` (`ui/library.rs`): Owns `MusicLibrary`, WMP-style hierarchical navigation (`Root → GroupAlbums → AlbumTracks`), back stack, multi-select keys, and `LibraryScreenCache`.
  - `CoverArtCache` (`ui/cover.rs`): Lazily decodes and uploads album art textures once per track ID.
- **O(1) Rendering & Caching**:
  - `MusicLibrary` maintains an internal `HashMap<PathBuf, usize>` (`path_index`) for O(1) upserts, play-count updates, and favorite lookups, plus a monotonic `version: u64`.
  - `LibraryScreenCache` and `PlaylistFilterCache` recompute only when `version`, view/nav, or search query changes, storing lightweight `Vec<usize>` indices instead of cloning `LibraryTrack`s.
  - Both Playlist and Library lists use `egui::ScrollArea::show_rows` virtualization for constant O(1) frame times regardless of collection size.
- **OCP Descriptor Tables**:
  - `THEME_SPECS` (`theme.rs`) and `VISUALIZER_SPECS` (`visualizer.rs`) centralize all themes and visualizer strategies into single data tables.

---

## Persistence & Storage

Both configuration and library files are written as compact JSON atomically (`*.json.tmp` → `fs::rename`) via `velvetamp_core::storage::save_json_atomic`:

| File | Contents | Location |
| :--- | :--- | :--- |
| `session.json` | Volume, mute, shuffle, repeat, DSP/EQ settings, theme, visualizer mode, window size/pos/maximized, Mini mode, active tab, library view, last playlist | `%APPDATA%\VelvetAmp\` (Windows) / `~/.config/VelvetAmp/` (macOS & Linux) |
| `library.json` | Watched music folders, indexed `LibraryTrack` metadata (flattened `TrackMetadata` with `duration_ms`), favorites, play counts, timestamps | Same config directory |

During runtime, `BackgroundLibrarySaver` (`scanner.rs`) coalesces bursts of library updates onto a background thread so disk writes never stall the UI; `on_exit` performs a final synchronous flush.
