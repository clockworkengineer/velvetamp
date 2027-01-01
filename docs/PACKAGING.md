# Packaging & Cross-Platform Installers

VelvetAmp provides native installer scripts for **Windows, macOS, Linux, and Android** under `packaging/` and unified entry points under `scripts/`, plus an automated 4-platform GitHub Actions workflow in `.github/workflows/release.yml`.

All locally built artifacts are written to `dist/`.

---

## Windows (`.exe` Setup + Inno Setup + Portable `.zip`)

### Prerequisites
- Rust toolchain (`x86_64-pc-windows-msvc`).
- Built-in Windows `.NET Framework` (`csc.exe`, preinstalled on Windows 10/11) for the standalone GUI `.exe` setup.
- *(Optional)* [Inno Setup 6](https://jrsoftware.org/isinfo.php) (`iscc`) to additionally generate `VelvetAmp-<ver>-windows-x86_64-inno-setup.exe`.

### Build Command
```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-installer.ps1 -Target windows
```

### Outputs
- `dist/VelvetAmp-<ver>-windows-x86_64-setup.exe` — Standalone self-extracting GUI installer with embedded app icon (`assets/velvetamp.ico`). Installs to `%LOCALAPPDATA%\VelvetAmp`, creates Start Menu & Desktop shortcuts, registers user-level audio file associations (`MP3`, `MP2`, `MP1`, `MPEG`, `FLAC`, `WAV`, `OGG`, `M4A`, `AAC`, `M3U`, `M3U8`), adds to user `PATH`, and registers an Add/Remove Programs uninstaller (`uninstall.ps1`).
- `dist/VelvetAmp-<ver>-windows-x86_64-portable.zip` — Self-contained portable archive.

---

## macOS (`.app` Bundle + `.dmg`)

### Prerequisites
- macOS with Xcode Command Line Tools (`sips`, `iconutil`, `hdiutil`, `lipo`, `codesign`).
- For Universal binaries: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.

### Build Commands
```bash
# Native architecture (Apple Silicon or Intel):
./scripts/build-installer.sh macos

# Universal binary (Apple Silicon + Intel):
./scripts/build-installer.sh macos-universal
```

### Outputs
- `dist/VelvetAmp-<ver>-macos-<arch>.dmg` — Drag-to-Applications DMG containing `VelvetAmp.app` (configured with `packaging/macos/Info.plist`, generated `.icns`, HiDPI support, and audio file associations).

---

## Linux (`.deb` + `.AppImage`)

### Prerequisites
Install audio and GUI development libraries (Debian/Ubuntu):
```bash
sudo apt-get install -y libasound2-dev libgtk-3-dev libxkbcommon-dev libgl1-mesa-dev
```
*(Optional)* Install `appimagetool` on `PATH` to produce a `.AppImage` (otherwise `build-appimage.sh` falls back to a portable `.tar.gz`).

### Build Commands
```bash
./scripts/build-installer.sh linux          # builds both .deb and .AppImage
./scripts/build-installer.sh linux-deb      # Debian package only
./scripts/build-installer.sh linux-appimage # AppImage / tar.gz only
```

### Outputs
- `dist/velvetamp_<ver>_amd64.deb` — Standard Debian package with `/usr/bin/velvetamp`, FreeDesktop launcher (`velvetamp.desktop`), icons, and AppStream metadata (`io.velvetamp.VelvetAmp.metainfo.xml`).
- `dist/VelvetAmp-<ver>-linux-x86_64.AppImage` (or `.tar.gz` fallback).

---

## Android (`.apk`)

### Prerequisites
- Android SDK (`ANDROID_HOME`) + Android NDK (`ANDROID_NDK_ROOT`).
- Rust Android targets: `rustup target add aarch64-linux-android x86_64-linux-android`.
- `cargo-apk`: `cargo install cargo-apk --locked`.

### Build Commands
```bash
# macOS / Linux:
./scripts/build-installer.sh android

# Windows:
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-installer.ps1 -Target android
```

### Outputs
- `dist/VelvetAmp-<ver>-android-arm64.apk` — Built from `crates/velvetamp`'s `cdylib` (`android_main`) with `READ_MEDIA_AUDIO` / `READ_EXTERNAL_STORAGE` permissions configured in `crates/velvetamp/Cargo.toml` and `packaging/android/AndroidManifest.xml`.

---

## Automated GitHub Actions Releases

Pushing a semantic version tag (e.g., `git tag v0.1.0 && git push origin v0.1.0`) or manually triggering **Release Cross-Platform Installers** in GitHub Actions runs `.github/workflows/release.yml`, which builds and attaches Windows, macOS Universal, Linux, and Android installers to a GitHub Release automatically.
