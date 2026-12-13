#!/bin/sh
# Run the keyring tests (app/src/app/gui_tests/keyring.rs) against a real
# Secret Service that isn't yours: a private session bus and a throwaway,
# unlocked GNOME Keyring in a scratch folder, removed afterwards. Your own
# keyring is never asked or touched.
#
#   sh tools/keyring-test/run.sh            (from the repository)
#
# Needs gnome-keyring, dbus (dbus-run-session) and libsecret (secret-tool).
set -eu
cd "$(dirname "$0")/../.."
real_home=$HOME
scratch=$(mktemp -d "${TMPDIR:-/tmp}/nc-keyring.XXXXXX")
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$scratch/data" "$scratch/config" "$scratch/run"
chmod 700 "$scratch/run"

# Build first, with the normal environment, so cargo finds its caches.
cargo test -p nightcarrier --no-run gui_tests::keyring 2>/dev/null
bin=$(cargo test -p nightcarrier --no-run --message-format=json 2>/dev/null |
    sed -n 's/.*"executable":"\([^"]*\)".*"fresh".*/\1/p' | grep nightcarrier | tail -n 1)
[ -x "$bin" ] || { echo "couldn't find the test binary" >&2; exit 1; }

env -i PATH="$PATH" HOME="$scratch" XDG_DATA_HOME="$scratch/data" \
    XDG_CONFIG_HOME="$scratch/config" XDG_RUNTIME_DIR="$scratch/run" \
    TMPDIR="$scratch" REAL_HOME="$real_home" BIN="$bin" \
    dbus-run-session -- sh -c '
        # A new "login" keyring, created and unlocked with a throwaway password.
        eval "$(printf test | gnome-keyring-daemon --unlock --components=secrets)"
        export GNOME_KEYRING_CONTROL
        NIGHTCARRIER_TEST_PRIVATE_KEYRING=1 "$BIN" gui_tests::keyring --test-threads=1 --nocapture
    '
