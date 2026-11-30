#!/usr/bin/env bash
# Build the Windows zip: dist/nightcarrier-<ver>-x86_64-windows.zip with
# nightcarrier.exe and the docs. Run on Windows with Rust (MSVC) and Git
# Bash, as the release workflow does; 7-Zip makes the zip.
set -eu

cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
NAME="nightcarrier-$VERSION-x86_64-windows"
OUT="dist/$NAME"

echo "Building $NAME (release)…"
RUSTFLAGS="${RUSTFLAGS:-} -C strip=symbols" cargo build --release --locked -p nightcarrier

REL="${CARGO_TARGET_DIR:-target}/release"
rm -rf "$OUT" "dist/$NAME.zip"
mkdir -p "$OUT/doc"
cp "$REL/nightcarrier.exe" "$OUT/"
cp README.md LICENSE CHANGELOG.md "$OUT/doc/"
# The user-facing docs (not the developer notes: testing, fuzzing, plans).
for f in docs/*.md; do
    case "$(basename "$f")" in
        testing-*|fuzzing.md|FEATURES.md|machines-roadmap.md) ;;
        *) cp "$f" "$OUT/doc/" ;;
    esac
done

(cd dist && 7z a -tzip -mx=9 "$NAME.zip" "$NAME" >/dev/null)
echo "Done: dist/$NAME.zip"
