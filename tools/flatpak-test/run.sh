#!/usr/bin/env bash
# Checks a NightCarrier .flatpak bundle the way a user meets it (SET-10):
# installs it into a throwaway Flatpak folder, checks the app-menu entry
# and icon it exports, starts it on an invisible desktop (the
# desktop-gui-testing skill's offscreen.sh) with a throwaway HOME, has it
# call a local board that starts a ZMODEM download (lrzsz's sz behind
# socat), and checks the file lands in that HOME's Downloads, through the
# sandbox. Never touches the user's own Flatpak installation.
#
#   tools/flatpak-test/run.sh BUNDLE [FLATPAK_USER_DIR]
#
# The Flatpak folder defaults to ~/.cache/nightcarrier-test/flatpak/user
# (on disk: the runtime is about 700 MB installed). Needs flatpak, socat
# and lrzsz.
set -uo pipefail
APP=io.github.gsargent70.NightCarrier
BUNDLE=$(realpath "$1")
export FLATPAK_USER_DIR=${2:-$HOME/.cache/nightcarrier-test/flatpak/user}
OFF=~/.claude/skills/desktop-gui-testing/scripts/offscreen.sh
SZ=$(command -v lrzsz-sz || command -v sz)
S=$(mktemp -d)
pid="" board=""
cleanup() {
    [ -n "$pid" ] && kill "$pid" 2>/dev/null && wait "$pid" 2>/dev/null
    [ -n "$board" ] && kill "$board" 2>/dev/null
    rm -rf "$S"
}
trap cleanup EXIT
fail=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }

mkdir -p "$FLATPAK_USER_DIR"
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user -y --noninteractive --reinstall "$BUNDLE" >/dev/null 2>&1
X=$FLATPAK_USER_DIR/exports/share
check "app-menu entry exported" "[ -f '$X/applications/$APP.desktop' ]"
check "it starts the app" "grep -q '^Exec=.*flatpak run .*$APP' '$X/applications/$APP.desktop'"
check "it names the exported icon" "grep -q '^Icon=$APP\$' '$X/applications/$APP.desktop'"
for s in 48 128 256; do
    check "${s}px icon exported" "[ -f '$X/icons/hicolor/${s}x${s}/apps/$APP.png' ]"
done
if grep -q '^MimeType=' "$X/applications/$APP.desktop"; then
    check "art file types exported" "[ -f '$X/mime/packages/$APP.xml' ]"
else
    echo "note no art file types in this bundle (added after v1.0.3)"
fi

# A board that sends a file with ZMODEM as soon as it's called.
# A home as a desktop sets it up: Flatpak finds Downloads through
# user-dirs.dirs, and shares it only if it exists.
mkdir -p "$S/home/Downloads" "$S/home/.config" "$S/board"
echo 'XDG_DOWNLOAD_DIR="$HOME/Downloads"' > "$S/home/.config/user-dirs.dirs"
head -c 40000 /dev/urandom > "$S/board/flatpak-check.bin"
port=$((20000 + RANDOM % 20000))
(cd "$S/board" && exec socat TCP-LISTEN:$port,reuseaddr EXEC:"$SZ -q flatpak-check.bin") &
board=$!
sleep 0.5

env -i PATH="$PATH" HOME="$S/home" FLATPAK_USER_DIR="$FLATPAK_USER_DIR" \
    XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" \
    "$OFF" --size 1600x1000 --env-file "$S/env" flatpak run "$APP" "127.0.0.1:$port" >"$S/app.log" 2>&1 &
pid=$!
got="$S/home/Downloads/flatpak-check.bin"
for _ in $(seq 300); do
    [ -f "$got" ] && cmp -s "$got" "$S/board/flatpak-check.bin" && break
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.1
done
check "it called the board and the ZMODEM download landed in Downloads" \
    "cmp -s '$got' '$S/board/flatpak-check.bin'"
check "the app's settings stay in its own sandbox folder" \
    "[ -d '$S/home/.var/app/$APP' ] && [ ! -e '$S/home/.config/nightcarrier' ]"
if [ $fail != 0 ]; then
    keep=$(mktemp -d)
    [ -s "$S/env" ] && (. "$S/env" && grim "$keep/screen.png")
    cp "$S/app.log" "$keep/"
    echo "app log and screenshot kept in $keep"
    tail -20 "$S/app.log"
fi
exit $fail
