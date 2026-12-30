#!/usr/bin/env bash
set -euo pipefail

VERSION="${VERSION:-0.1.0}"
ARCH="${ARCH:-amd64}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
DIST_DIR="$REPO_ROOT/dist"
PKG_ROOT="$DIST_DIR/deb-stage/velvetamp_${VERSION}_${ARCH}"

mkdir -p "$DIST_DIR"
rm -rf "$DIST_DIR/deb-stage"

cd "$REPO_ROOT"
echo "[Linux .deb] Building VelvetAmp release binary..."
cargo build --release --bin velvetamp

mkdir -p \
    "$PKG_ROOT/DEBIAN" \
    "$PKG_ROOT/usr/bin" \
    "$PKG_ROOT/usr/share/applications" \
    "$PKG_ROOT/usr/share/icons/hicolor/512x512/apps" \
    "$PKG_ROOT/usr/share/icons/hicolor/scalable/apps" \
    "$PKG_ROOT/usr/share/metainfo"

cp "$REPO_ROOT/target/release/velvetamp" "$PKG_ROOT/usr/bin/velvetamp"
chmod 0755 "$PKG_ROOT/usr/bin/velvetamp"
cp "$SCRIPT_DIR/velvetamp.desktop" "$PKG_ROOT/usr/share/applications/velvetamp.desktop"
cp "$REPO_ROOT/assets/velvetamp.png" "$PKG_ROOT/usr/share/icons/hicolor/512x512/apps/velvetamp.png"
cp "$REPO_ROOT/assets/velvetamp.svg" "$PKG_ROOT/usr/share/icons/hicolor/scalable/apps/velvetamp.svg"
cp "$SCRIPT_DIR/io.velvetamp.VelvetAmp.metainfo.xml" "$PKG_ROOT/usr/share/metainfo/"

cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: velvetamp
Version: ${VERSION}
Section: sound
Priority: optional
Architecture: ${ARCH}
Maintainer: VelvetAmp <maintainers@velvetamp.io>
Depends: libasound2 | libasound2t64, libgtk-3-0 | libgtk-3-0t64, libxkbcommon0, libgl1
Description: Sleek native Rust MPEG and audio file player
 VelvetAmp features a real-time 10-band biquad graphic equalizer, 512-point FFT
 spectrum and oscilloscope visualizer, embedded album artwork, A-B looping,
 sleep timer, M3U playlists, and 4 built-in themes.
EOF

DEB_OUT="$DIST_DIR/velvetamp_${VERSION}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "$PKG_ROOT" "$DEB_OUT"
rm -rf "$DIST_DIR/deb-stage"
echo "[Linux .deb] Created package: $DEB_OUT"
