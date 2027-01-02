#!/usr/bin/env bash
# Packages target/release/codeatlas as an AppImage. Usage: build-appimage.sh OUTPUT
set -euo pipefail

TOOL_VERSION=1.9.1
TOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
RUNTIME_VERSION=20251108
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

output=$1
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fetch() { # URL SHA256 DESTINATION
    curl -fsSL --retry 3 -o "$3" "$1"
    echo "$2  $3" | sha256sum -c -
}
releases=https://github.com/AppImage
fetch "$releases/appimagetool/releases/download/$TOOL_VERSION/appimagetool-x86_64.AppImage" \
    "$TOOL_SHA256" "$work/appimagetool"
fetch "$releases/type2-runtime/releases/download/$RUNTIME_VERSION/runtime-x86_64" \
    "$RUNTIME_SHA256" "$work/runtime"
chmod +x "$work/appimagetool"

app=$work/CodeAtlas.AppDir
install -Dm755 target/release/codeatlas "$app/usr/bin/codeatlas"
install -Dm644 LICENSE "$app/usr/share/licenses/codeatlas/LICENSE"
install -Dm644 NOTICE "$app/usr/share/licenses/codeatlas/NOTICE"
install -Dm644 "$here/codeatlas.desktop" "$app/usr/share/applications/codeatlas.desktop"
install -Dm644 "$here/codeatlas.svg" "$app/usr/share/icons/hicolor/scalable/apps/codeatlas.svg"
cp "$here/codeatlas.desktop" "$here/codeatlas.svg" "$app/"
ln -s codeatlas.svg "$app/.DirIcon"
ln -s usr/bin/codeatlas "$app/AppRun"

# Extract-and-run works where FUSE is unavailable, as in CI containers.
ARCH=x86_64 "$work/appimagetool" --appimage-extract-and-run \
    --no-appstream --runtime-file "$work/runtime" "$app" "$output"
