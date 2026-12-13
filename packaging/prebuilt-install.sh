#!/usr/bin/env sh
# Install a prebuilt NightCarrier (from the release tarball) for the current
# user, no root: the program to ~/.local/bin, a launcher and icons, and the
# docs. Honours PREFIX and XDG_DATA_HOME. Your settings and address book
# (~/.config/nightcarrier) are never touched. Remove it with uninstall.sh.
set -eu

cd "$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"

PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
APPS="$DATA/applications"
ICONS="$DATA/icons/hicolor"
DOC="$DATA/doc/nightcarrier"

echo "Installing to $BIN …"
mkdir -p "$BIN" "$APPS" "$DOC"
install -m755 bin/nightcarrier "$BIN/nightcarrier"
install -m644 share/applications/nightcarrier.desktop "$APPS/nightcarrier.desktop"
sed -i "s|^Exec=.*|Exec=$BIN/nightcarrier %f|" "$APPS/nightcarrier.desktop"
# The art file types, so file managers offer "Open with NightCarrier".
install -Dm644 share/mime/packages/nightcarrier.xml "$DATA/mime/packages/nightcarrier.xml"
for f in share/icons/hicolor/*/apps/nightcarrier.png; do
    install -Dm644 "$f" "$ICONS/${f#share/icons/hicolor/}"
done
# 1.0.0 installed the original icon as an SVG, which would win over the PNGs.
rm -f "$ICONS/scalable/apps/nightcarrier.svg"
for f in doc/*; do
    install -m644 "$f" "$DOC/"
done

command -v update-desktop-database >/dev/null 2>&1 && \
    update-desktop-database "$APPS" >/dev/null 2>&1 || true
command -v update-mime-database >/dev/null 2>&1 && \
    update-mime-database "$DATA/mime" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && \
    gtk-update-icon-cache -q -t -f "$ICONS" >/dev/null 2>&1 || true

echo "Done. Start NightCarrier from your app menu, or run: $BIN/nightcarrier"
case ":$PATH:" in
    *":$BIN:"*) ;;
    *) echo "Note: $BIN is not on your PATH." ;;
esac
