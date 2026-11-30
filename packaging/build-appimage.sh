#!/usr/bin/env sh
# Build the AppImage: one file that runs on most x86_64 Linux systems.
#
#   sh packaging/build-linux.sh      # first: makes dist/nightcarrier-<ver>-x86_64-linux
#   sh packaging/build-appimage.sh   # then:  dist/nightcarrier-<ver>-x86_64.AppImage
#
# It packs the program, launcher and icons from the tarball's folder, so the
# AppImage needs the same system libraries as the tarball (glibc 2.35 or newer,
# OpenGL, Wayland or X11). appimagetool and the AppImage runtime are
# downloaded at pinned versions and checked against their SHA-256 sums; they
# are cached in $TOOLS (default ~/.cache/nightcarrier-build).
set -eu

cd "$(dirname "$0")/.."

APPIMAGETOOL_URL=https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
APPIMAGETOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
TREE="dist/nightcarrier-$VERSION-x86_64-linux"
OUT="dist/nightcarrier-$VERSION-x86_64.AppImage"
TOOLS="${TOOLS:-${XDG_CACHE_HOME:-$HOME/.cache}/nightcarrier-build}"

[ -x "$TREE/bin/nightcarrier" ] || {
    echo "error: $TREE not found; run packaging/build-linux.sh first" >&2
    exit 1
}

# fetch URL SHA256 FILE: download once, and always check the sum.
fetch() {
    if [ ! -f "$3" ] || ! echo "$2  $3" | sha256sum -c --status; then
        echo "Downloading $(basename "$1")…"
        curl -fsSL -o "$3.part" "$1"
        mv "$3.part" "$3"
    fi
    echo "$2  $3" | sha256sum -c --status || {
        echo "error: $3 doesn't match its SHA-256 sum" >&2
        rm -f "$3"
        exit 1
    }
}
mkdir -p "$TOOLS"
fetch "$APPIMAGETOOL_URL" "$APPIMAGETOOL_SHA256" "$TOOLS/appimagetool-1.9.1-x86_64.AppImage"
fetch "$RUNTIME_URL" "$RUNTIME_SHA256" "$TOOLS/runtime-20251108-x86_64"
chmod +x "$TOOLS/appimagetool-1.9.1-x86_64.AppImage"

APPDIR=$(mktemp -d)/NightCarrier.AppDir
trap 'rm -rf "$(dirname "$APPDIR")"' EXIT
mkdir -p "$APPDIR/usr"
cp -r "$TREE/bin" "$TREE/share" "$APPDIR/usr/"
cp "$TREE/share/applications/nightcarrier.desktop" "$APPDIR/"
cp "$TREE/share/icons/hicolor/256x256/apps/nightcarrier.png" "$APPDIR/nightcarrier.png"
ln -s nightcarrier.png "$APPDIR/.DirIcon"
cat >"$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE=$(dirname "$(readlink -f "$0")")
exec "$HERE/usr/bin/nightcarrier" "$@"
EOF
chmod +x "$APPDIR/AppRun"

rm -f "$OUT"
# appimagetool is itself an AppImage; extracting it avoids needing FUSE.
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$TOOLS/appimagetool-1.9.1-x86_64.AppImage" \
    --no-appstream --runtime-file "$TOOLS/runtime-20251108-x86_64" "$APPDIR" "$OUT"
echo "Done: $OUT"
