#!/usr/bin/env bash
set -euo pipefail

VERSION="${VERSION:-0.2.0}"
UNIVERSAL="${UNIVERSAL:-0}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
DIST_DIR="$REPO_ROOT/dist"
APP_BUNDLE="$DIST_DIR/VelvetAmp.app"
DMG_STAGE="$DIST_DIR/dmg-stage"

mkdir -p "$DIST_DIR"
rm -rf "$APP_BUNDLE" "$DMG_STAGE"

cd "$REPO_ROOT"

if [ "$UNIVERSAL" = "1" ]; then
    echo "[macOS] Building universal binary (arm64 + x86_64)..."
    rustup target add aarch64-apple-darwin x86_64-apple-darwin
    cargo build --release --bin velvetamp --target aarch64-apple-darwin
    cargo build --release --bin velvetamp --target x86_64-apple-darwin
    BIN_PATH="$DIST_DIR/velvetamp-universal"
    lipo -create \
        target/aarch64-apple-darwin/release/velvetamp \
        target/x86_64-apple-darwin/release/velvetamp \
        -output "$BIN_PATH"
    ARCH_LABEL="universal"
else
    echo "[macOS] Building native release binary..."
    cargo build --release --bin velvetamp
    BIN_PATH="$REPO_ROOT/target/release/velvetamp"
    ARCH_LABEL="$(uname -m)"
fi

# Assemble VelvetAmp.app bundle
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"
cp "$BIN_PATH" "$APP_BUNDLE/Contents/MacOS/velvetamp"
chmod +x "$APP_BUNDLE/Contents/MacOS/velvetamp"
cp "$SCRIPT_DIR/Info.plist" "$APP_BUNDLE/Contents/Info.plist"

# Generate velvetamp.icns from assets/velvetamp.png
ICONSET="$DIST_DIR/velvetamp.iconset"
rm -rf "$ICONSET"
mkdir -p "$ICONSET"
PNG_SRC="$REPO_ROOT/assets/velvetamp.png"
for sz in 16 32 128 256 512; do
    sips -z "$sz" "$sz" "$PNG_SRC" --out "$ICONSET/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    sips -z "$sz2" "$sz2" "$PNG_SRC" --out "$ICONSET/icon_${sz}x${sz}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP_BUNDLE/Contents/Resources/velvetamp.icns"
rm -rf "$ICONSET"

# Ad-hoc code sign for smooth local launch on Apple Silicon
codesign --force --deep --sign - "$APP_BUNDLE" || true

# Create drag-to-Applications DMG
mkdir -p "$DMG_STAGE"
cp -R "$APP_BUNDLE" "$DMG_STAGE/"
ln -s /Applications "$DMG_STAGE/Applications"

DMG_OUT="$DIST_DIR/VelvetAmp-${VERSION}-macos-${ARCH_LABEL}.dmg"
rm -f "$DMG_OUT"
hdiutil create \
    -volname "VelvetAmp $VERSION" \
    -srcfolder "$DMG_STAGE" \
    -ov -format UDZO \
    "$DMG_OUT"

rm -rf "$DMG_STAGE" "$DIST_DIR/velvetamp-universal"
echo "[macOS] Created installer DMG: $DMG_OUT"
