#!/usr/bin/env sh
# Check a prebuilt release tarball or AppImage on a clean system: install what
# a desktop would already have (an X server, OpenGL), unpack it, start
# NightCarrier with an empty home folder (no settings, no ROMs, no Rust),
# check its window opens and save a screenshot.
#
#   sh packaging/check-linux.sh dist/nightcarrier-*.tar.gz [SCREENSHOT_DIR]
#   sh packaging/check-linux.sh dist/nightcarrier-*.AppImage [SCREENSHOT_DIR]
#
# Containers have no FUSE, so the AppImage runs with
# APPIMAGE_EXTRACT_AND_RUN=1 (its runtime unpacks it to a temporary folder).
#
# Used by the release workflow on Ubuntu, Debian, Fedora and Arch. Needs
# root, or sudo, to install the X server and Mesa.
set -eu

PKG=$(realpath "$1")
SHOTS=$(mkdir -p "${2:-screenshots}" && realpath "${2:-screenshots}")
SUDO=""
[ "$(id -u)" -eq 0 ] || SUDO=sudo

echo "Installing an X server and OpenGL…"
if command -v apt-get >/dev/null 2>&1; then
    $SUDO apt-get update -qq
    DEBIAN_FRONTEND=noninteractive $SUDO apt-get install -y -qq --no-install-recommends \
        xvfb x11-utils imagemagick libgl1-mesa-dri libgl1 libegl1 \
        libxkbcommon-x11-0 libxcursor1 libxrandr2 libxi6 libx11-xcb1 >/dev/null
elif command -v dnf >/dev/null 2>&1; then
    $SUDO dnf install -y -q xorg-x11-server-Xvfb xwininfo ImageMagick mesa-dri-drivers \
        mesa-libGL mesa-libEGL libxkbcommon-x11 libXcursor libXrandr libXi findutils tar gzip >/dev/null
elif command -v pacman >/dev/null 2>&1; then
    $SUDO pacman -Sy --noconfirm --needed xorg-server-xvfb xorg-xwininfo imagemagick mesa \
        libxkbcommon-x11 libxcursor libxrandr libxi tar gzip >/dev/null
else
    echo "error: no apt-get, dnf or pacman" >&2
    exit 1
fi

WORK=$(mktemp -d)
echo "Glibc: $(ldd --version | head -n1)"
case "$PKG" in
*.AppImage)
    APP="$WORK/NightCarrier.AppImage"
    cp "$PKG" "$APP"
    chmod +x "$APP"
    export APPIMAGE_EXTRACT_AND_RUN=1
    SHOT=nightcarrier-appimage.png
    ;;
*)
    tar -C "$WORK" -xzf "$PKG"
    APP=$(find "$WORK" -maxdepth 3 -name nightcarrier -type f -path '*/bin/*')
    echo "Libraries:"
    ldd "$APP"
    SHOT=nightcarrier.png
    ;;
esac

# --version and --help answer without a display (SET-20; 1.5 and later).
VER=$(basename "$PKG" | sed -n 's/^nightcarrier-\([0-9.]*[0-9]\)-x86_64.*/\1/p')
said=$(env -u DISPLAY -u WAYLAND_DISPLAY timeout 60 "$APP" --version)
[ "$said" = "NightCarrier $VER" ] || { echo "error: --version said '$said', not '$VER'" >&2; exit 1; }

mkdir -p "$WORK/home"
Xvfb :99 -screen 0 1280x960x24 >/dev/null 2>&1 &
XVFB=$!
sleep 2
env -u WAYLAND_DISPLAY HOME="$WORK/home" XDG_CONFIG_HOME="$WORK/home/.config" \
    DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 "$APP" >"$WORK/app.log" 2>&1 &
PID=$!

ok=""
for _ in $(seq 30); do
    if ! kill -0 "$PID" 2>/dev/null; then
        break
    fi
    if DISPLAY=:99 xwininfo -root -tree | grep -q '"NightCarrier"'; then
        ok=1
        break
    fi
    sleep 1
done
sleep 3 # let it draw
DISPLAY=:99 import -window root "$SHOTS/$SHOT" || true
kill "$PID" 2>/dev/null || true
kill "$XVFB" 2>/dev/null || true

if [ -z "$ok" ]; then
    echo "error: NightCarrier's window didn't appear. Its output:" >&2
    cat "$WORK/app.log" >&2
    exit 1
fi
echo "OK: $(basename "$PKG") started and opened its window (screenshot $SHOTS/$SHOT)."
