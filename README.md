# VelvetAmp

A sleek, Rust-powered MPEG & audio file player.

## Workspace Layout

- `crates/velvetamp` — Main player binary / CLI entry point
- `crates/velvetamp-core` — Core domain models (tracks, playlists, playback state)
- `crates/velvetamp-audio` — Audio decoding and output backend abstractions

## Getting Started

```sh
cargo run
cargo test
```
