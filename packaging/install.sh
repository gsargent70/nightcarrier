#!/usr/bin/env sh
# Build NightCarrier from source and install it for the current user — no root.
#
# Installs the program to ~/.local/bin, a desktop launcher and app icon, and
# the documentation. Honours PREFIX and XDG_DATA_HOME; everything lands under
# your home directory by default. Your settings and address book
# (~/.config/nightcarrier) are never touched.
#
#   sh packaging/install.sh                       # build + install
#   PREFIX=/tmp/nc sh packaging/install.sh        # install elsewhere
#
# Uninstall with packaging/uninstall.sh (same variables).
set -eu

cd "$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"

# Prefer the mise-pinned Rust 1.90 when present (as run.sh does).
if command -v mise >/dev/null 2>&1 && rust_dir=$(mise where rust@1.90.0 2>/dev/null); then
    PATH="$rust_dir:$PATH"
    export PATH
    unset CARGO_HOME RUSTUP_HOME
fi
if ! command -v cargo >/dev/null 2>&1; then
    echo "error: 'cargo' is not installed. Install Rust 1.90 or newer from https://rustup.rs" >&2
    exit 1
fi

PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
APPS="$DATA/applications"
ICONS="$DATA/icons/hicolor"
DOC="$DATA/doc/nightcarrier"

echo "Building (release)…"
cargo build --release --locked -p nightcarrier

echo "Installing to $BIN …"
mkdir -p "$BIN" "$APPS" "$DOC"

install -m755 target/release/nightcarrier "$BIN/nightcarrier"

# Desktop launcher (Exec points at the installed binary) and icons.
install -m644 packaging/nightcarrier.desktop "$APPS/nightcarrier.desktop"
sed -i "s|^Exec=.*|Exec=$BIN/nightcarrier %f|" "$APPS/nightcarrier.desktop"
# The art file types, so file managers offer "Open with NightCarrier".
install -Dm644 packaging/nightcarrier-mime.xml "$DATA/mime/packages/nightcarrier.xml"
# The app icon at each size, from the artwork in assets/icons (the PNG whose
# name ends in NxN.png).
for s in 16 32 48 64 128 256 512; do
    src=$(ls assets/icons/*"${s}x${s}.png" | head -n 1)
    install -Dm644 "$src" "$ICONS/${s}x${s}/apps/nightcarrier.png"
done
# 1.0.0 installed the original icon as an SVG, which would win over the PNGs.
rm -f "$ICONS/scalable/apps/nightcarrier.svg"

# Documentation.
install -m644 README.md LICENSE "$DOC/"
for f in docs/*.md; do
    install -m644 "$f" "$DOC/"
done

# Refresh the desktop/icon caches if the tools are present (non-fatal).
command -v update-desktop-database >/dev/null 2>&1 && \
    update-desktop-database "$APPS" >/dev/null 2>&1 || true
command -v update-mime-database >/dev/null 2>&1 && \
    update-mime-database "$DATA/mime" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && \
    gtk-update-icon-cache -q -t -f "$ICONS" >/dev/null 2>&1 || true

echo
echo "Installed:"
echo "  program: $BIN/nightcarrier   (also in your app launcher as \"NightCarrier\")"
echo "  docs   : $DOC"

# The C64 character ROM is copyrighted and never bundled. Say whether one
# was found (same search order as Settings → Find automatically) or the
# built-in font will be used.
rom=""
for p in "${NIGHTCARRIER_C64_CHARGEN:-}" \
         "$HOME/.local/share/nightcarrier/c64/chargen" \
         "$HOME/.local/share/vice/C64/chargen" \
         /usr/share/vice/C64/chargen-901225-01.bin /usr/share/vice/C64/chargen \
         /usr/lib/vice/C64/chargen-901225-01.bin /usr/lib/vice/C64/chargen \
         /usr/local/share/vice/C64/chargen-901225-01.bin /usr/local/share/vice/C64/chargen; do
    if [ -n "$p" ] && [ -f "$p" ] && [ "$(wc -c < "$p")" -eq 4096 ]; then
        rom="$p"
        break
    fi
done
if [ -n "$rom" ]; then
    echo "  C64 ROM: $rom"
else
    echo "  C64 font: built-in (no character ROM found; see Terminal → Settings…)"
fi

case ":$PATH:" in
    *":$BIN:"*) ;;
    *) echo
       echo "NOTE: $BIN is not on your PATH. Add it, e.g.:"
       echo "      echo 'export PATH=\"$BIN:\$PATH\"' >> ~/.profile" ;;
esac
