#!/usr/bin/env sh
# Check a macOS package on a Mac: the release workflow runs this on GitHub's
# Apple Silicon and Intel machines.
#
#   sh packaging/check-macos.sh <package.zip> <output folder>
#
# It unpacks the zip, checks the signature and architectures, starts the
# app, takes a screenshot into the output folder, asks it to quit, and checks
# it saved its settings in ~/Library/Application Support/NightCarrier.
set -eu

zip=$1
mkdir -p "$2"
out=$(CDPATH= cd -- "$2" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT INT TERM

unzip -q "$zip" -d "$work"
pkg=$(echo "$work"/nightcarrier-*-universal-macos)
app="$pkg/NightCarrier.app"

echo "== package"
codesign --verify --strict --deep --verbose "$app"
case "$(lipo -archs "$app/Contents/MacOS/NightCarrier")" in
    *x86_64*arm64* | *arm64*x86_64*) ;;
    *) echo "error: not universal" >&2; exit 1 ;;
esac

echo "== app ($(uname -m))"
open "$app"
sleep 15
pid=$(pgrep -x NightCarrier) || { echo "error: the app isn't running" >&2; exit 1; }
screencapture -x "$out/nightcarrier-$(uname -m).png" || echo "(no screenshot)"
sleep 3
kill -0 "$pid"
echo "running as $pid; asking it to quit"
osascript -e 'tell application "NightCarrier" to quit' || echo "(osascript failed)"
i=0
while kill -0 "$pid" 2>/dev/null; do
    i=$((i + 1))
    if [ $i -gt 20 ]; then
        echo "error: it didn't quit" >&2
        kill "$pid"
        exit 1
    fi
    sleep 1
done
ls -l "$HOME/Library/Application Support/NightCarrier"
test -f "$HOME/Library/Application Support/NightCarrier/config.json"
echo "All good."
