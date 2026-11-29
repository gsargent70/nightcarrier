#!/usr/bin/env bash
# Build (if needed) and run NightCarrier.
#
#   ./run.sh                     start NightCarrier
#   ./run.sh host:port           connect straight to a BBS
#   ./run.sh file.seq            replay a PETSCII .seq file
#   ./run.sh peer ARGS...        run the local test BBS (transfer_peer example)
#
# Uses the mise-installed Rust 1.90.0 when available, otherwise whatever
# cargo is on PATH.
set -euo pipefail
cd "$(dirname "$0")"

if command -v mise >/dev/null 2>&1 && rust_dir=$(mise where rust@1.90.0 2>/dev/null); then
    export PATH="$rust_dir:$PATH"
    unset CARGO_HOME RUSTUP_HOME
fi
command -v cargo >/dev/null 2>&1 || { echo "run.sh: cargo not found (install Rust 1.90+)" >&2; exit 1; }

if [[ "${1:-}" == "peer" ]]; then
    shift
    exec cargo run --quiet --release -p nightcarrier-transfer --example transfer_peer -- "$@"
fi
exec cargo run --quiet --release -p nightcarrier -- "$@"
