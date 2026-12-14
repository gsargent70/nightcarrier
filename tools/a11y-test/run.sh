#!/usr/bin/env bash
# Checks the screen reader (TERM-26) over real AT-SPI: a test-control
# build on an invisible desktop (the desktop-gui-testing skill's
# offscreen.sh --a11y: its own D-Bus session and accessibility bus, as if
# a screen reader were running), and listen.py hears what NightCarrier
# announces and reads its terminal's text. Never touches the desktop's own
# accessibility bus, and fails if anything AT-SPI starts outside the test.
# Build first: cargo build -p nightcarrier --features test-control.
# Needs at-spi2-core, python-gobject and dbus-python.
set -uo pipefail
cd "$(dirname "$0")/../.."
OFF=~/.claude/skills/desktop-gui-testing/scripts/offscreen.sh
[ -f /usr/share/defaults/at-spi2/accessibility.conf ] ||
    { echo "skipped: no at-spi2-core"; exit 0; }
python3 -c 'import dbus, gi; gi.require_version("Atspi", "2.0")' 2>/dev/null ||
    { echo "skipped: no Atspi or dbus-python"; exit 0; }
# AT-SPI processes outside the test before it starts: a new one after it
# means the test reached the desktop's own session (systemd activation).
outside() { ps -eo pid=,args= | grep -E '[a]t-spi(2-registryd|-bus-launcher)' | awk '{print $1}' | sort; }
before=$(outside)
S=$(mktemp -d)
export NC_TEST_DIR=$S XDG_CONFIG_HOME=$S/config NIGHTCARRIER_CONTROL=$S/nc.sock
mkdir -p "$S/config"
printf 'Welcome to the test board\r\nMain menu\r\n[G]oodbye\r\n' > "$S/board.ans"
# Inside the invisible desktop's private session (offscreen.sh --a11y
# gives it its own accessibility bus, as if a screen reader were
# running): the listener, then the app.
cat > "$S/start.sh" <<INNER
#!/bin/sh
python3 -I "$PWD/tools/a11y-test/listen.py" "$S/heard.log" 12 2>"$S/listen.err" &
sleep 1
exec "$PWD/target/debug/nightcarrier"
INNER
chmod +x "$S/start.sh"
"$OFF" --a11y --size 1100x760 --env-file "$S/env" "$S/start.sh" >"$S/app.log" 2>&1 </dev/null &
pid=$!
for _ in $(seq 100); do [ -S "$S/nc.sock" ] && [ -s "$S/env" ] && break; sleep 0.1; done
sleep 4
python3 -I tools/vice-test/ncctl.py art "$S/board.ans" >/dev/null
sleep 9
python3 -I tools/vice-test/ncctl.py quit >/dev/null 2>&1
for _ in $(seq 50); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null
fail=0
leaked=$(comm -13 <(echo "$before") <(outside))
if [ -n "$leaked" ]; then
    echo "FAIL started AT-SPI outside the test (stop them by hand): $leaked"
    fail=1
else
    echo "ok   nothing started outside the test"
fi
check() {
    if grep -qF -- "$2" "$S/heard.log"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi
}
check "the start screen is announced" "ANNOUNCE '  NightCarrier"
check "new text is announced" "ANNOUNCE 'Welcome to the test board\\nMain menu\\n[G]oodbye'"
check "the terminal's text reads" "TERMINAL 'Terminal (ANSI / PC)' 'Welcome to the test board\\nMain menu\\n[G]oodbye'"
if [ $fail = 0 ]; then rm -rf "$S"; else echo "what was heard is in $S/heard.log"; fi
exit $fail
