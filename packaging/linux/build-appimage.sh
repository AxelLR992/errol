#!/usr/bin/env bash
# Builds Errol-<version>-x86_64.AppImage from target/release/errol.
# Usage: packaging/linux/build-appimage.sh <version>
set -euo pipefail
version="${1:?usage: build-appimage.sh <version>}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$root/target/appimage"
rm -rf "$work" && mkdir -p "$work/AppDir/usr/bin" "$work/AppDir/usr/share/metainfo" "$root/dist"

install -m755 "$root/target/release/errol" "$work/AppDir/usr/bin/errol"
install -m644 "$root/packaging/linux/errol.metainfo.xml" "$work/AppDir/usr/share/metainfo/"

cd "$work"
tool="appimagetool-x86_64.AppImage"
if ! command -v appimagetool >/dev/null; then
  curl -fsSL -o "$tool" "https://github.com/AppImage/appimagetool/releases/download/continuous/$tool"
  chmod +x "$tool"
  appimagetool="./$tool"
else
  appimagetool=appimagetool
fi

cp "$root/packaging/linux/errol.desktop" AppDir/errol.desktop
cp "$root/assets/errol.png" AppDir/errol.png
cp "$root/assets/errol.png" AppDir/.DirIcon
ln -sf usr/bin/errol AppDir/AppRun

# --appimage-extract-and-run: works without FUSE (CI containers).
ARCH=x86_64 "$appimagetool" --appimage-extract-and-run AppDir "$root/dist/Errol-$version-x86_64.AppImage"
