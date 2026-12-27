#!/bin/sh
# Checks the QWK code against packets written and read by a separate
# Python program (oracle.py), and has unzip test a reply packet.
# usage: tools/qwk-test/run.sh [ROUNDS]     (cargo on PATH)
set -eu
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo build -q -p nightcarrier-qwk --example qwk_peer
peer="${CARGO_TARGET_DIR:-target}/debug/examples/qwk_peer"
python3 -I tools/qwk-test/oracle.py "$peer" "$work" "${1:-60}"
if command -v unzip >/dev/null; then
    unzip -tq "$work/VERT.REP"
fi
