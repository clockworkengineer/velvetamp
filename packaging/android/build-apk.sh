#!/usr/bin/env bash
set -euo pipefail

VERSION="${VERSION:-0.3.0}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
DIST_DIR="$REPO_ROOT/dist"
RES_DIR="$SCRIPT_DIR/res/mipmap-xxxhdpi"

mkdir -p "$DIST_DIR" "$RES_DIR"
cp "$REPO_ROOT/assets/velvetamp.png" "$RES_DIR/ic_launcher.png"

if ! command -v cargo-apk >/dev/null 2>&1; then
    echo "[Android] cargo-apk not found. Install it with: cargo install cargo-apk"
    exit 1
fi

cd "$REPO_ROOT"
rustup target add aarch64-linux-android x86_64-linux-android

KEYSTORE="$SCRIPT_DIR/velvetamp-release.keystore"
if [ ! -f "$KEYSTORE" ]; then
    echo "[Android] Generating release signing keystore..."
    keytool -genkeypair -v \
        -keystore "$KEYSTORE" \
        -alias velvetamp \
        -keyalg RSA -keysize 2048 -validity 10000 \
        -storepass velvetamp-release-store \
        -keypass velvetamp-release-store \
        -dname "CN=VelvetAmp, OU=Release, O=VelvetAmp, L=Internet, S=NA, C=US"
fi

echo "[Android] Building VelvetAmp release APK via cargo-apk..."
cargo apk build --release -p velvetamp --lib

APK_SRC="$(find target/release/apk -maxdepth 2 -name '*.apk' | head -n 1 || true)"
if [ -z "$APK_SRC" ]; then
    echo "[Android] ERROR: Built APK not found under target/release/apk"
    exit 1
fi

APK_OUT="$DIST_DIR/VelvetAmp-${VERSION}-android-arm64.apk"
cp "$APK_SRC" "$APK_OUT"
echo "[Android] Created APK: $APK_OUT"
