#!/usr/bin/env bash
# Checks Edit → Save screen as PNG (EDIT-10): the saved picture must match
# the screen as drawn, pixel for pixel. Opens a colourful ANSI screen and a
# C64 one (each at 1× and 2×) in a test-control build on an invisible
# desktop (the desktop-gui-testing skill's offscreen.sh), saves the PNG,
# screenshots the window with grim and finds the PNG in it (compare.py).
# Build first: cargo build -p nightcarrier --features test-control.
set -uo pipefail
cd "$(dirname "$0")/../.."
OFF=~/.claude/skills/desktop-gui-testing/scripts/offscreen.sh
S=$(mktemp -d)
export NC_TEST_DIR=$S XDG_CONFIG_HOME=$S/config
mkdir -p "$S/config/nightcarrier"
python3 -I tools/png-test/make_art.py "$S"
ctl() { python3 -I tools/vice-test/ncctl.py "$@"; }
fail=0
for scale in 1 2 3; do
    printf '{"scales":{"ansi":%s,"c64":%s}}' "$scale" "$scale" > "$S/config/nightcarrier/config.json"
    NIGHTCARRIER_CONTROL=$S/nc.sock "$OFF" --size 3840x2160 --env-file "$S/env" \
        target/debug/nightcarrier >"$S/app.log" 2>&1 &
    pid=$!
    for _ in $(seq 100); do [ -S "$S/nc.sock" ] && [ -s "$S/env" ] && break; sleep 0.1; done
    # Cell sizes at 1× (ANSI 8 × 16, C64 8 × 8); both screens leave the
    # cursor at column 0, row 17.
    for art in test.ans test.seq; do
        case $art in *.ans) cw=8 ch=16 ;; *) cw=8 ch=8 ;; esac
        ctl art "$S/$art" >/dev/null
        sleep 1
        ctl png "$S/saved.png" >/dev/null
        sleep 0.5
        (. "$S/env" && grim "$S/shot.png")
        if out=$(python3 -I tools/png-test/compare.py "$S/saved.png" "$S/shot.png" \
            $((cw * scale)) $((ch * scale)) 0 17); then
            echo "ok   $art at ${scale}x: $out"
        else
            echo "FAIL $art at ${scale}x: $out"
            cp "$S/saved.png" "$S/fail-$art-$scale-saved.png"
            cp "$S/shot.png" "$S/fail-$art-$scale-shot.png"
            fail=1
        fi
    done
    ctl quit >/dev/null 2>&1
    for _ in $(seq 50); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
    kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null
    rm -f "$S/nc.sock" "$S/env"
done
if [ $fail = 0 ]; then rm -rf "$S"; else echo "pictures kept in $S"; fi
exit $fail
