#!/usr/bin/env sh
# Publish a GitHub release of NightCarrier to itch.io with butler.
#
#   sh packaging/itch-publish.sh              # the version in Cargo.toml
#   sh packaging/itch-publish.sh 1.0.2        # a specific release
#   sh packaging/itch-publish.sh --dry-run    # check, but push nothing
#
# It downloads the release's Linux tarball, AppImage, Flatpak bundle, Windows
# zip and macOS zip, checks them against SHA256SUMS and pushes each to its own
# channel with --userversion set to the release version:
#
#   linux           the unpacked tarball (the itch app launches bin/nightcarrier)
#   windows         the unpacked zip (nightcarrier.exe)
#   mac             the unpacked zip (NightCarrier.app; from 1.0.3)
#   linux-appimage  the AppImage itself, so it downloads as one file
#   linux-flatpak   the .flatpak bundle itself (from 1.0.3)
#
# Butler pushes folders, not archives, so later releases upload only what
# changed. Each folder gets an `.itch.toml` naming the program to launch. A
# channel whose files haven't changed is skipped (--if-changed), so
# re-running is harmless.
#
# Needs: curl, sha256sum, tar, unzip and butler (on PATH or $BUTLER; from
# https://itchio.itch.io/butler), logged in once with `butler login` or given
# $BUTLER_API_KEY. The page defaults to gsargent/night-carrier; override it
# with $ITCH_TARGET.
set -eu

cd "$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"

REPO=gsargent70/nightcarrier
TARGET="${ITCH_TARGET:-gsargent/night-carrier}"
BUTLER="${BUTLER:-butler}"

dry_run=
version=
for arg in "$@"; do
    case "$arg" in
        --dry-run) dry_run=--dry-run ;;
        -h|--help) sed -n '2,26p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        -*) echo "error: unknown option '$arg'" >&2; exit 2 ;;
        *) version="${arg#v}" ;;
    esac
done
if [ -z "$version" ]; then
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
fi

for tool in curl sha256sum tar unzip; do
    command -v "$tool" >/dev/null 2>&1 || { echo "error: '$tool' not found" >&2; exit 1; }
done
command -v "$BUTLER" >/dev/null 2>&1 || {
    echo "error: butler not found. Install it from https://itchio.itch.io/butler," >&2
    echo "       or point \$BUTLER at the binary." >&2
    exit 1
}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT INT TERM

tarball="nightcarrier-$version-x86_64-linux.tar.gz"
appimage="nightcarrier-$version-x86_64.AppImage"
zip="nightcarrier-$version-x86_64-windows.zip"
mac="nightcarrier-$version-universal-macos.zip"
flatpak="nightcarrier-$version-x86_64.flatpak"
url="https://github.com/$REPO/releases/download/v$version"

echo "Downloading the v$version release from GitHub…"
for f in SHA256SUMS "$tarball" "$appimage" "$zip"; do
    curl -fsSL -o "$work/$f" "$url/$f" || {
        echo "error: couldn't download $url/$f (is v$version released?)" >&2
        exit 1
    }
done
# Releases before 1.0.3 have no macOS zip or Flatpak.
extras=
for f in "$mac" "$flatpak"; do
    if grep -qF "$f" "$work/SHA256SUMS"; then
        curl -fsSL -o "$work/$f" "$url/$f"
        extras="$extras $f"
    fi
done
(cd "$work" && sha256sum -c SHA256SUMS)

mkdir "$work/linux" "$work/windows" "$work/unzip" "$work/linux-appimage"
tar -xzf "$work/$tarball" -C "$work/linux" --strip-components=1
unzip -q "$work/$zip" -d "$work/unzip"
mv "$work"/unzip/*/* "$work/windows/"
mv "$work/$appimage" "$work/linux-appimage/"
chmod +x "$work/linux-appimage/$appimage"

printf '[[actions]]\nname = "NightCarrier"\npath = "bin/nightcarrier"\n' >"$work/linux/.itch.toml"
printf '[[actions]]\nname = "NightCarrier"\npath = "nightcarrier.exe"\n' >"$work/windows/.itch.toml"

push() { # push <path> <channel>
    echo "Pushing $2 to $TARGET:$2 (v$version)…"
    "$BUTLER" push "$1" "$TARGET:$2" --userversion "$version" --if-changed $dry_run
}
for channel in linux windows; do
    "$BUTLER" validate "$work/$channel" >/dev/null
    push "$work/$channel" "$channel"
done
push "$work/linux-appimage/$appimage" linux-appimage
channels="linux windows linux-appimage"
case "$extras" in *"$mac"*)
    mkdir "$work/mac" "$work/unzipmac"
    unzip -q "$work/$mac" -d "$work/unzipmac"
    mv "$work"/unzipmac/*/* "$work/mac/"
    printf '[[actions]]\nname = "NightCarrier"\npath = "NightCarrier.app"\n' >"$work/mac/.itch.toml"
    "$BUTLER" validate "$work/mac" >/dev/null
    push "$work/mac" mac
    channels="$channels mac"
    ;;
esac
case "$extras" in *"$flatpak"*)
    mkdir "$work/linux-flatpak"
    mv "$work/$flatpak" "$work/linux-flatpak/"
    push "$work/linux-flatpak/$flatpak" linux-flatpak
    channels="$channels linux-flatpak"
    ;;
esac

if [ -z "$dry_run" ]; then
    for channel in $channels; do
        "$BUTLER" status "$TARGET:$channel"
    done
fi
