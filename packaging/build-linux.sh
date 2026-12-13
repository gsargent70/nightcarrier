#!/usr/bin/env sh
# Build NightCarrier for x86_64 Linux and package the prebuilt release
# tarball: the program, a desktop launcher and icons, the docs, and
# install/uninstall scripts.
#
#   sh packaging/build-linux.sh      # -> dist/nightcarrier-<ver>-x86_64-linux.tar.gz
#
# The binary links dynamically against the build machine's glibc (and loads
# the graphics libraries at run time), so build on the oldest distribution
# you want to support; the release workflow uses Ubuntu 22.04.
set -eu

cd "$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"

# Prefer the mise-pinned Rust 1.90 when present (as run.sh does).
if command -v mise >/dev/null 2>&1 && rust_dir=$(mise where rust@1.90.0 2>/dev/null); then
    PATH="$rust_dir:$PATH"
    export PATH
    unset CARGO_HOME RUSTUP_HOME
fi
for tool in cargo tar; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "error: '$tool' not found" >&2
        exit 1
    fi
done

VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
NAME="nightcarrier-$VER-x86_64-linux"
OUT="dist/$NAME"

echo "Building $NAME (release)…"
RUSTFLAGS="${RUSTFLAGS:-} -C strip=symbols" cargo build --release --locked -p nightcarrier

REL="${CARGO_TARGET_DIR:-target}/release"
rm -rf "$OUT" "dist/$NAME.tar.gz"
mkdir -p "$OUT/bin" "$OUT/doc" "$OUT/share/applications"

install -m755 "$REL/nightcarrier" "$OUT/bin/"
install -m644 packaging/nightcarrier.desktop "$OUT/share/applications/"
install -Dm644 packaging/nightcarrier-mime.xml "$OUT/share/mime/packages/nightcarrier.xml"
# The app icon at each size, from the artwork in assets/icons (the PNG whose
# name ends in NxN.png).
for s in 16 32 48 64 128 256 512; do
    src=$(ls assets/icons/*"${s}x${s}.png" | head -n 1)
    install -Dm644 "$src" "$OUT/share/icons/hicolor/${s}x${s}/apps/nightcarrier.png"
done
install -m644 README.md LICENSE "$OUT/doc/"
[ -f CHANGELOG.md ] && install -m644 CHANGELOG.md "$OUT/doc/"
# The user-facing docs (not the developer notes: testing, fuzzing, plans).
for f in docs/*.md; do
    case "$(basename "$f")" in
        testing-*|fuzzing.md|FEATURES.md|machines-roadmap.md) ;;
        *) install -m644 "$f" "$OUT/doc/" ;;
    esac
done
install -m755 packaging/prebuilt-install.sh "$OUT/install.sh"
install -m755 packaging/uninstall.sh "$OUT/uninstall.sh"

cat > "$OUT/INSTALL.txt" <<TXT
NightCarrier $VER: prebuilt x86_64 Linux build
$(printf '%s' "NightCarrier $VER: prebuilt x86_64 Linux build" | sed 's/./=/g')

Run it without installing:
    ./bin/nightcarrier

Install for your user (no root): the program to ~/.local/bin, a launcher
and icon in your app menu, and the documentation:
    sh install.sh
Remove it again with:
    sh uninstall.sh
Your settings and address book (~/.config/nightcarrier) are never touched.

No ROMs are needed: every machine has a built-in font. For a machine's
original font, choose its ROM in Terminal → Settings… (see doc/README.md).

The program needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36
and later) and a graphical desktop (Wayland or X11, with OpenGL). On older
systems, build from source: see doc/README.md.
TXT

tar -C dist -czf "dist/$NAME.tar.gz" "$NAME"
echo "Done: dist/$NAME.tar.gz"
