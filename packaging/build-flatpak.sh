#!/bin/sh
# Build dist/nightcarrier-<ver>-x86_64.flatpak from the release tarball
# (SET-10). Needs flatpak; it downloads Flathub's flatpak-builder
# (org.flatpak.Builder, current, unlike many distributions') and the
# freedesktop runtime and SDK, so run it in CI (release.yml), not on a
# desktop where that would be unexpected.
set -eu
cd "$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
APP=io.github.gsargent70.NightCarrier
VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
TAR="dist/nightcarrier-$VER-x86_64-linux.tar.gz"
[ -f "$TAR" ] || { echo "error: $TAR missing; run packaging/build-linux.sh first" >&2; exit 1; }
WORK=dist/flatpak
rm -rf "$WORK"
mkdir -p "$WORK"
cp packaging/flatpak/* "$WORK/"
cp "$TAR" "$WORK/nightcarrier-linux.tar.gz"
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
RUNTIME=$(sed -n "s/^runtime-version: '\(.*\)'/\1/p" "packaging/flatpak/$APP.yml")
flatpak install --user -y --noninteractive flathub org.flatpak.Builder \
    "org.freedesktop.Platform//$RUNTIME" "org.freedesktop.Sdk//$RUNTIME"
# The builder runs in its own sandbox and talks to the host's flatpak over
# the session bus, which CI machines don't have: give it one.
dbus-run-session -- flatpak run --filesystem="$PWD" org.flatpak.Builder --user \
    --force-clean --repo="$PWD/$WORK/repo" "$PWD/$WORK/build" "$PWD/$WORK/$APP.yml"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    "$WORK/repo" "dist/nightcarrier-$VER-x86_64.flatpak" "$APP"
echo "Built dist/nightcarrier-$VER-x86_64.flatpak"
