#!/usr/bin/env bash
# Checks the Kermit engine (XFER-14) against real Kermits, both ways and in
# many settings; every file must arrive byte for byte.
#
#   GKERMIT_BIN=path/to/gkermit CKERMIT_BIN=path/to/kermit tools/kermit-test/run.sh
#
# Either may be left out (default: from PATH). G-Kermit builds from
# kermitproject.org's source with: make posix CC="cc -std=gnu89 -w -fcommon".
# (G-Kermit reads options from a variable named GKERMIT: hence the _BIN.)
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
GK=${GKERMIT_BIN:-$(command -v gkermit || true)}
CK=${CKERMIT_BIN:-$(command -v kermit || command -v ckermit || true)}
[ -n "$GK$CK" ] || { echo "no gkermit or kermit found: skipped"; exit 0; }
PEER=${PEER:-$root/target/debug/examples/kermit_peer}
[ -x "$PEER" ] || { echo "build it first: cargo build -p nightcarrier-transfer --example kermit_peer"; exit 2; }

S=$(mktemp -d)
trap 'rm -rf "$S"' EXIT
export HOME=$S # no settings files of the user's
mkdir "$S/in"
python3 -I - "$S/in" <<'PY'
import random, sys
d = sys.argv[1]
random.seed(36)
w = lambda n, b: open(f"{d}/{n}", "wb").write(b)
w("RAND.BIN", random.randbytes(60000))
w("RUNS.DAT", bytes(range(256)) * 8 + b"\0" * 5000 + b"#&~~~~~~" * 100 + b"\xff" * 3000)
w("EMPTY.DAT", b"")
w("ONE.DAT", b"\x01")
w("TEXT.TXT", b"A line of text\n" * 500)
PY
files=(RAND.BIN RUNS.DAT EMPTY.DAT ONE.DAT TEXT.TXT)
paths=("${files[@]/#/$S/in/}")
fail=0
check() { # NAME DIR STATUS FILE...
    local name=$1 dir=$2 status=$3 f ok=1
    shift 3
    [ "$status" = 0 ] || ok=0
    for f in "$@"; do cmp -s "$S/in/$f" "$dir/$f" || { ok=0; echo "  $f differs"; }; done
    if [ $ok = 1 ]; then echo "ok   $name: $(tail -n 1 "$S/log")"; else echo "FAIL $name"; tail -n 5 "$S/log"; fail=1; fi
}
from() { # NAME COMMAND...: it sends, we receive
    local name=$1 dir; shift; dir=$(mktemp -d -p "$S")
    timeout "${LIMIT:-30}" "$PEER" recv "$dir" "$@" >"$S/log" 2>&1
    check "$name" "$dir" $? "${files[@]}"
}
to() { # NAME COMMAND...: we send, it receives
    local name=$1 dir; shift; dir=$(mktemp -d -p "$S")
    (cd "$dir" && timeout "${LIMIT:-30}" "$PEER" send "${paths[@]}" -- "$@") >"$S/log" 2>&1
    check "$name" "$dir" $? "${files[@]}"
}
if [ -n "$GK" ]; then
    from "G-Kermit sends" "$GK" -X -q -i -s "${paths[@]}"
    from "G-Kermit sends, 7 bits" "$GK" -X -q -i -p s -s "${paths[@]}"
    from "G-Kermit sends, no streaming" "$GK" -X -q -i -S -s "${paths[@]}"
    to "G-Kermit receives" "$GK" -X -q -i -P -w -r
    to "G-Kermit receives short packets" "$GK" -X -q -i -P -w -e 94 -r
    to "G-Kermit receives, 7 bits" "$GK" -X -q -i -P -w -p s -r
    export KNOISE=13 LIMIT=150
    from "G-Kermit sends, noisy line" "$GK" -X -q -i -S -b 2 -s "${paths[@]}"
    to "G-Kermit receives, noisy line" "$GK" -X -q -i -P -w -S -b 2 -r
    unset KNOISE LIMIT
fi
if [ -n "$CK" ]; then
    # C-Kermit's own defaults, then one setting changed at a time.
    ck() { "$1" "C-Kermit $2" python3 -I "$root/tools/kermit-test/on_pty.py" "$CK" -Y -q -H -C "set quiet on, set file type binary, set transfer mode manual, set file collision overwrite, set file names literal, $3, exit"; }
    for opt in "" "set block 1" "set block 2" "set block 3" "set repeat counts off" \
        "set send packet-length 80" "set control unprefixed all" "set window 8" \
        "set attributes off" "set parity space" "set prefixing all"; do
        ck from "sends${opt:+, $opt}" "${opt:-set delay 0}, set delay 0, msend ${paths[*]}"
        case $opt in *"send packet"*) opt="set receive packet-length 80" ;; esac
        ck to "receives${opt:+, $opt}" "${opt:-set delay 0}, receive"
    done
    export KNOISE=13 LIMIT=150
    ck from "sends, noisy line" "set delay 0, msend ${paths[*]}"
    ck to "receives, noisy line" "receive"
    unset KNOISE LIMIT
fi
exit $fail
