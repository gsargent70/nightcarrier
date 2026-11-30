#!/usr/bin/env sh
# Point the AUR packages at a release: set pkgver (pkgrel back to 1), fill in
# the SHA-256 sums of its downloads and regenerate .SRCINFO. Needs makepkg
# (Arch). The release must already be published on GitHub.
#
#   sh packaging/aur/update.sh 1.0.2
set -eu

VERSION=${1:?usage: update.sh VERSION}
HERE=$(cd "$(dirname "$0")" && pwd)
SRC=$(mktemp -d)
trap 'rm -rf "$SRC"' EXIT

for pkg in nightcarrier nightcarrier-bin; do
    dir="$HERE/$pkg"
    sed -i -e "s/^pkgver=.*/pkgver=$VERSION/" -e "s/^pkgrel=.*/pkgrel=1/" \
        -e "s/^sha256sums=.*/sha256sums=('SKIP')/" "$dir/PKGBUILD"
    sum=$(cd "$dir" && SRCDEST="$SRC" makepkg -g 2>/dev/null | sed -n "s/^sha256sums=('\(.*\)')$/\1/p")
    [ -n "$sum" ] || { echo "error: couldn't download $pkg's sources for $VERSION" >&2; exit 1; }
    sed -i "s/^sha256sums=.*/sha256sums=('$sum')/" "$dir/PKGBUILD"
    (cd "$dir" && makepkg --printsrcinfo >.SRCINFO)
    echo "$pkg $VERSION: $sum"
done
