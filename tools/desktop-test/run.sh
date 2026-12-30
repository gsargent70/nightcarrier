#!/usr/bin/env sh
# Checks "Open with NightCarrier" (EDIT-11, MAIL-05): builds a release tree the way
# build-linux.sh lays it out (with a stand-in program that records what it
# was asked to open), installs it with its install.sh into a throwaway
# HOME and XDG_DATA_HOME, and asks the desktop's own tools (xdg-mime, gio)
# which program opens each art file and mail packet (gio, as GNOME's and most file managers do) and what it is passed. Then
# uninstall.sh must take it all away. Never touches the real ~/.local.
# Needs glib2 (gio) and shared-mime-info.
set -eu
cd "$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)"
S=$(mktemp -d)
trap 'rm -rf "$S"' EXIT
T="$S/tree"
mkdir -p "$T/bin" "$T/share/applications" "$T/doc" "$S/home" "$S/config"
cat > "$T/bin/nightcarrier" <<'STUB'
#!/bin/sh
printf '%s\n' "$@" >> "$OPENED"
STUB
chmod +x "$T/bin/nightcarrier"
install -m644 packaging/nightcarrier.desktop "$T/share/applications/"
install -Dm644 packaging/nightcarrier-mime.xml "$T/share/mime/packages/nightcarrier.xml"
for s in 16 32 48 64 128 256 512; do
    src=$(ls assets/icons/*"${s}x${s}.png" | head -n 1)
    install -Dm644 "$src" "$T/share/icons/hicolor/${s}x${s}/apps/nightcarrier.png"
done
install -m644 README.md "$T/doc/"
install -m755 packaging/prebuilt-install.sh "$T/install.sh"
install -m755 packaging/uninstall.sh "$T/uninstall.sh"

# Only the scratch data folder, so nothing installed on this machine
# (a real NightCarrier, other art viewers) can answer instead.
E="env -i PATH=$PATH HOME=$S/home XDG_DATA_HOME=$S/data XDG_DATA_DIRS=$S/data:/usr/share
    XDG_CONFIG_HOME=$S/config XDG_CURRENT_DESKTOP=X-Generic OPENED=$S/opened
    PREFIX=$S/prefix"
$E sh "$T/install.sh" >/dev/null
desktop-file-validate "$S/data/applications/nightcarrier.desktop"

fail=0
mkdir -p "$S/art"
for f in logo.ans logo.ice menu.seq menu.pet page.vdt page.vtx pic.ata mail.qwk VERT.QWK; do
    case $f in
    # A packet's contents are a ZIP's: its name must still win.
    *.qwk | *.QWK) printf 'PK\005\006\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0' > "$S/art/$f" ;;
    *) printf 'x' > "$S/art/$f" ;;
    esac
    type=$($E gio info -a standard::content-type "$S/art/$f" | sed -n 's/^ *standard::content-type: //p')
    app=$($E gio mime "$type" | sed -n 's/^Default application for .*: //p')
    : > "$S/opened"
    $E gio open "$S/art/$f" 2>/dev/null || true
    i=0; while [ ! -s "$S/opened" ] && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
    got=$(cat "$S/opened")
    if [ "$app" = nightcarrier.desktop ] && [ "$got" = "$S/art/$f" ]; then
        echo "ok   $f: $type -> $app, opened"
    else
        echo "FAIL $f: type $type, default '$app', program got '$got'"
        fail=1
    fi
done

$E sh "$T/uninstall.sh" >/dev/null
left=$(find "$S/data" "$S/prefix" -name 'nightcarrier*' | grep -v '/mime/' || true)
mime_left=$(find "$S/data/mime/packages" -name 'nightcarrier*' 2>/dev/null || true)
type=$($E gio info -a standard::content-type "$S/art/logo.ans" | sed -n 's/^ *standard::content-type: //p')
if [ -n "$left$mime_left" ] || [ "$type" = text/x-ansi ]; then
    echo "FAIL uninstall left: $left $mime_left (logo.ans is still $type)"
    fail=1
else
    echo "ok   uninstall removed everything"
fi
exit $fail
