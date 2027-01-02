#!/usr/bin/env bash
set -euo pipefail

VERSION="${VERSION:-0.2.0}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
DIST_DIR="$REPO_ROOT/dist"
APPDIR="$DIST_DIR/VelvetAmp.AppDir"

mkdir -p "$DIST_DIR"
rm -rf "$APPDIR"

cd "$REPO_ROOT"
echo "[Linux AppImage] Building VelvetAmp release binary..."
cargo build --release --bin velvetamp

mkdir -p \
    "$APPDIR/usr/bin" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/512x512/apps" \
    "$APPDIR/usr/share/metainfo"

cp "$REPO_ROOT/target/release/velvetamp" "$APPDIR/usr/bin/velvetamp"
chmod +x "$APPDIR/usr/bin/velvetamp"
cp "$SCRIPT_DIR/velvetamp.desktop" "$APPDIR/velvetamp.desktop"
cp "$SCRIPT_DIR/velvetamp.desktop" "$APPDIR/usr/share/applications/velvetamp.desktop"
cp "$REPO_ROOT/assets/velvetamp.png" "$APPDIR/velvetamp.png"
cp "$REPO_ROOT/assets/velvetamp.png" "$APPDIR/usr/share/icons/hicolor/512x512/apps/velvetamp.png"
cp "$SCRIPT_DIR/io.velvetamp.VelvetAmp.metainfo.xml" "$APPDIR/usr/share/metainfo/"

cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "${0}")")"
exec "${HERE}/usr/bin/velvetamp" "$@"
EOF
chmod +x "$APPDIR/AppRun"

APPIMAGE_OUT="$DIST_DIR/VelvetAmp-${VERSION}-linux-x86_64.AppImage"
if command -v appimagetool >/dev/null 2>&1; then
    ARCH=x86_64 appimagetool "$APPDIR" "$APPIMAGE_OUT"
    echo "[Linux AppImage] Created AppImage: $APPIMAGE_OUT"
else
    echo "[Linux AppImage] appimagetool not found; creating portable tar.gz instead..."
    TAR_OUT="$DIST_DIR/VelvetAmp-${VERSION}-linux-x86_64.tar.gz"
    tar -czf "$TAR_OUT" -C "$DIST_DIR" "VelvetAmp.AppDir"
    echo "[Linux AppImage] Created archive: $TAR_OUT"
fi
rm -rf "$APPDIR"
