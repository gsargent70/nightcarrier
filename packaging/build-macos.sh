#!/usr/bin/env sh
# Build NightCarrier for macOS (on a Mac) and package it as a zip:
# NightCarrier.app (universal: Apple Silicon and Intel) and the docs.
#
# Needs the Xcode command-line tools and both Rust targets:
#   xcode-select --install
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
#
#   sh packaging/build-macos.sh        # -> dist/nightcarrier-<ver>-universal-macos.zip
#
# Nothing is signed with an Apple Developer ID or notarized. The ad-hoc
# signature only lets it run at all (Apple Silicon refuses unsigned code);
# Gatekeeper still blocks a download until the user allows it, as
# README-MACOS.txt explains. The release workflow runs this (SET-12).
set -eu

cd "$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"

ARM=aarch64-apple-darwin
INTEL=x86_64-apple-darwin
# The oldest macOS to support: the first that runs on both kinds of Mac.
MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"
export MACOSX_DEPLOYMENT_TARGET

for tool in cargo lipo codesign plutil zip; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "error: '$tool' not found (see the header of this script)" >&2
        exit 1
    fi
done

VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
NAME="nightcarrier-$VER-universal-macos"
OUT="dist/$NAME"

echo "Building $NAME (release)…"
for target in $ARM $INTEL; do
    RUSTFLAGS="${RUSTFLAGS:-} -C strip=symbols" \
        cargo build --release --locked --target "$target" -p nightcarrier
done

TARGET_DIR="${CARGO_TARGET_DIR:-target}"
APP="$OUT/NightCarrier.app/Contents"
rm -rf "$OUT" "dist/$NAME.zip"
mkdir -p "$APP/MacOS" "$APP/Resources" "$OUT/doc"

lipo -create -output "$APP/MacOS/NightCarrier" \
    "$TARGET_DIR/$ARM/release/nightcarrier" "$TARGET_DIR/$INTEL/release/nightcarrier"
chmod 755 "$APP/MacOS/NightCarrier"

cp app/assets/nightcarrier.icns "$APP/Resources/"
printf 'APPL????' >"$APP/PkgInfo"
cat >"$APP/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>NightCarrier</string>
    <key>CFBundleExecutable</key>
    <string>NightCarrier</string>
    <key>CFBundleIconFile</key>
    <string>nightcarrier</string>
    <key>CFBundleIdentifier</key>
    <string>io.github.gsargent70.NightCarrier</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>NightCarrier</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$VER</string>
    <key>CFBundleVersion</key>
    <string>$VER</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.utilities</string>
    <key>LSMinimumSystemVersion</key>
    <string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST
plutil -lint "$APP/Info.plist"
codesign --force --sign - "$OUT/NightCarrier.app"
codesign --verify --strict --deep "$OUT/NightCarrier.app"

cp README.md LICENSE "$OUT/doc/"
[ -f CHANGELOG.md ] && cp CHANGELOG.md "$OUT/doc/"
cp docs/manual.md "$OUT/doc/"
cat >"$OUT/README-MACOS.txt" <<'TXT'
NightCarrier for macOS
======================

EXPERIMENTAL. GitHub's build machines compile it, run its tests and check
that it starts on Apple Silicon and Intel Macs, but nobody has used it by
hand on a Mac yet. If something doesn't work (or does!), please say so:
https://github.com/gsargent70/nightcarrier/issues

It's built for macOS 11 or newer.

Opening it the first time
-------------------------

The app isn't signed with an Apple Developer ID, so macOS blocks it until
you allow it. Either:

  - Open NightCarrier.app, dismiss the warning, then go to System Settings >
    Privacy & Security, scroll down to the message about NightCarrier and
    click Open Anyway. (On macOS 14 or older, you can also right-click the
    app and choose Open.)

  - Or, in Terminal, clear the download mark from this folder:

        xattr -dr com.apple.quarantine /path/to/this/folder

You only need to do this once per download. You can move NightCarrier.app
to Applications.

Good to know
------------

  - The manual's Alt shortcuts (Alt+C copy, Alt+V paste to BBS, Alt+R and
    the other transfers) use the Option key. Ctrl is the Control key, which
    is the C64's C= key and sends control codes, as on Linux and Windows.
  - Settings, the address book, session logs and your ROMs live in
    ~/Library/Application Support/NightCarrier.
TXT

(cd dist && zip -qryX "$NAME.zip" "$NAME")
echo "Done: dist/$NAME.zip"
