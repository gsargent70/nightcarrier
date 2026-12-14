#!/usr/bin/env bash
# Checks portable mode (SET-19) with the real program: a copy in a
# release-shaped folder (bin/nightcarrier) with a `portable` file keeps its
# settings in the folder's `data`, and the same copy without the file uses
# the usual folders. Runs on the invisible desktop (the desktop-gui-testing
# skill's offscreen.sh), with throwaway XDG folders, never the user's.
# Build first: cargo build -p nightcarrier --features test-control.
set -uo pipefail
cd "$(dirname "$0")/../.."
OFF=~/.claude/skills/desktop-gui-testing/scripts/offscreen.sh
[ -x target/debug/nightcarrier ] || { echo "build first"; exit 2; }
S=$(mktemp -d)
mkdir -p "$S/release/bin"
cp target/debug/nightcarrier "$S/release/bin/"
export NC_TEST_DIR=$S XDG_CONFIG_HOME=$S/xdg-config XDG_DATA_HOME=$S/xdg-data
export NIGHTCARRIER_CONTROL=$S/nc.sock

# Start the copy, save a setting through the control socket, ask where
# its C64 font came from (into $S/font.txt), quit.
run_once() {
    rm -f "$S/nc.sock"
    "$OFF" "$S/release/bin/nightcarrier" </dev/null >>"$S/app.log" 2>&1 &
    local pid=$!
    for _ in $(seq 100); do [ -S "$S/nc.sock" ] && break; sleep 0.1; done
    python3 -I tools/vice-test/ncctl.py setting notify-words "$1" >/dev/null
    python3 -I tools/vice-test/ncctl.py font c64 auto >"$S/font.txt"
    python3 -I tools/vice-test/ncctl.py quit >/dev/null 2>&1
    for _ in $(seq 50); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
    kill "$pid" 2>/dev/null
    wait "$pid" 2>/dev/null
}

fail=0
check() {
    if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi
}
touch "$S/release/portable"
# A stand-in C64 character ROM (4 KiB of zeros) in the portable data
# folder, where NightCarrier looks first.
mkdir -p "$S/release/data/c64"
head -c 4096 /dev/zero >"$S/release/data/c64/chargen"
run_once portable-word
check "a portable copy saves in its folder" \
    'grep -q portable-word "$S/release/data/config.json" 2>/dev/null'
check "and not in the usual settings folder" '[ ! -e "$S/xdg-config/nightcarrier" ]'
check "nor the usual data folder" '[ ! -e "$S/xdg-data/nightcarrier" ]'
check "ROMs are found in its data folder" 'grep -qF "$S/release/data/c64/chargen" "$S/font.txt"'

rm "$S/release/portable"
run_once installed-word
check "without the file, the usual settings folder" \
    'grep -q installed-word "$S/xdg-config/nightcarrier/config.json" 2>/dev/null'
check "and its ROMs aren't looked for there" '! grep -qF "$S/release/data" "$S/font.txt"'
check "and the portable settings are left alone" \
    'grep -q portable-word "$S/release/data/config.json" && ! grep -q installed-word "$S/release/data/config.json"'

if [ $fail = 0 ]; then rm -rf "$S"; else echo "files kept in $S"; fi
exit $fail
