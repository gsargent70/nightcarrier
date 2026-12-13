#!/usr/bin/env sh
# Remove a per-user NightCarrier install (the inverse of install.sh).
# Honours the same PREFIX and XDG_DATA_HOME variables.
set -eu

PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
APPS="$DATA/applications"
ICONS="$DATA/icons/hicolor"
DOC="$DATA/doc/nightcarrier"

echo "Removing NightCarrier from $BIN and $DATA …"
rm -f "$BIN/nightcarrier"
rm -f "$APPS/nightcarrier.desktop"
rm -f "$DATA/mime/packages/nightcarrier.xml"
rm -f "$ICONS/scalable/apps/nightcarrier.svg" "$ICONS"/*/apps/nightcarrier.png
rm -rf "$DOC"

command -v update-desktop-database >/dev/null 2>&1 && \
    update-desktop-database "$APPS" >/dev/null 2>&1 || true
command -v update-mime-database >/dev/null 2>&1 && \
    update-mime-database "$DATA/mime" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && \
    gtk-update-icon-cache -q -t -f "$ICONS" >/dev/null 2>&1 || true

echo "Done. Your settings and address book in ~/.config/nightcarrier are left untouched."
