#!/usr/bin/env bash
set -euo pipefail

TARGET="${1:-auto}"
VERSION="${VERSION:-0.2.0}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

if [ "$TARGET" = "auto" ]; then
    case "$(uname -s)" in
        Darwin) TARGET="macos" ;;
        Linux)  TARGET="linux" ;;
        *)
            echo "Unsupported host OS for shell script. Use scripts/build-installer.ps1 on Windows."
            exit 1
            ;;
    esac
fi

case "$TARGET" in
    macos)
        VERSION="$VERSION" bash "$REPO_ROOT/packaging/macos/build-dmg.sh"
        ;;
    macos-universal)
        VERSION="$VERSION" UNIVERSAL=1 bash "$REPO_ROOT/packaging/macos/build-dmg.sh"
        ;;
    linux)
        VERSION="$VERSION" bash "$REPO_ROOT/packaging/linux/build-deb.sh"
        VERSION="$VERSION" bash "$REPO_ROOT/packaging/linux/build-appimage.sh"
        ;;
    linux-deb)
        VERSION="$VERSION" bash "$REPO_ROOT/packaging/linux/build-deb.sh"
        ;;
    linux-appimage)
        VERSION="$VERSION" bash "$REPO_ROOT/packaging/linux/build-appimage.sh"
        ;;
    android)
        VERSION="$VERSION" bash "$REPO_ROOT/packaging/android/build-apk.sh"
        ;;
    *)
        echo "Usage: $0 [auto|macos|macos-universal|linux|linux-deb|linux-appimage|android]"
        exit 1
        ;;
esac

echo ""
echo "Artifacts in dist/:"
ls -lh "$REPO_ROOT/dist"
