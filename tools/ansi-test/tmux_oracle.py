#!/usr/bin/env python3
"""Compare NightCarrier's ANSI interpreter with tmux, a VT100/xterm-style
terminal, on scroll-region and line-editing cases.

    python3 -I tools/ansi-test/tmux_oracle.py [CASE...]

Each case is rendered on an 80x25 tmux pane (a private tmux server, so the
user's own sessions are never touched) and by the `ansi_screen` example; the
screen text and the cursor must match. Cases stick to plain ASCII and avoid
ANSI.SYS-only behaviour (e.g. ESC[2J homing the cursor), where a BBS
terminal and tmux are meant to differ.
"""
import os
import shutil
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SOCKET = f"nc-ansi-oracle-{os.getpid()}"
E = "\x1b["


def fill(rows=25):
    """Rows labelled L01..L25, cursor left on the last row."""
    return "\r\n".join(f"L{r:02d}" for r in range(1, rows + 1))


CASES = {
    # DECSTBM: LF at the bottom margin scrolls only the region.
    "region_lf_scrolls_region": fill() + f"{E}5;10r{E}10;1HX\nA\nB\n",
    # Text wrapping past the bottom margin scrolls the region.
    "region_wrap": fill() + f"{E}3;6r{E}6;75H" + "abcdefghijklmnop",
    # Reverse index at the top margin scrolls the region down.
    "region_reverse_index": fill() + f"{E}4;8r{E}4;1H\x1bMR\x1bMS",
    # Cursor below the region: LF stops at the last screen row, no scroll.
    "below_region_no_scroll": fill() + f"{E}2;5r{E}24;1H\n\n\nZ",
    # Cursor above the region: LF at row 1 just moves down.
    "above_region_moves": fill() + f"{E}10;20r{E}1;1H\nY",
    # IL / DL limited to the region.
    "insert_lines_in_region": fill() + f"{E}5;12r{E}7;1H{E}3L",
    "delete_lines_in_region": fill() + f"{E}5;12r{E}7;1H{E}2M",
    # SU / SD scroll the region.
    "scroll_up_region": fill() + f"{E}3;9r{E}2S",
    "scroll_down_region": fill() + f"{E}3;9r{E}2T",
    # CUU / CUD stop at the margins from inside the region.
    "cursor_stops_at_margins": fill() + f"{E}5;15r{E}10;10H{E}20AU{E}30BD",
    # ...but not from outside it.
    "cursor_outside_region": fill() + f"{E}5;15r{E}2;10H{E}30BD{E}24;10H{E}30AU",
    # DECSTBM homes the cursor.
    "decstbm_homes": fill() + f"{E}5;15rH",
    # Origin mode: CUP counts from the region top and is clamped to it.
    "origin_mode": fill() + f"{E}5;15r{E}?6h{E}1;1HO{E}20;5HP{E}?6lQ",
    # Resetting the region (ESC[r) restores full-screen scrolling.
    "reset_region": fill() + f"{E}5;10r{E}r{E}25;1H\nEND",
    # Invalid regions are ignored.
    "invalid_region": fill() + f"{E}10;5r{E}25;1H\nEND",
    # A one-line region at the bottom (status bars).
    "status_line": fill() + f"{E}1;24r{E}24;1H\nA\nB\n{E}25;1HSTATUS",
    # Without a region: IL / DL / RI / SU / SD on the whole screen.
    "full_screen_il_dl": fill() + f"{E}3;1H{E}2L{E}10;1H{E}M",
    "full_screen_ri": fill() + f"{E}1;1H\x1bMTOP",
    "full_screen_su_sd": fill() + f"{E}2S{E}1T",
    # Control strings (TERM-23) print nothing: OSC ended by BEL and by ST,
    # a DCS, and an APC.
    "control_strings": "a\x1b]0;title\x07b\x1b]2;t\x1b\\c\x1bP1$r\x1b\\d\x1b_x\x1b\\e",
}


# Where tmux departs from the VT100 (and xterm) rules NightCarrier follows.
# Kept for reference; run them by name to see the difference.
TMUX_DIFFERS = {
    # VT100: IL/DL with the cursor outside the region are ignored. tmux
    # instead moves the rows from the cursor to the screen's bottom.
    "insert_line_outside_region": fill() + f"{E}5;12r{E}20;1H{E}2L",
}


# Each case gets its own server: starting one on the socket of a server
# that is still shutting down fails now and then.
CASE = [0]


def tmux(*args, capture=False):
    r = subprocess.run(["tmux", "-L", f"{SOCKET}-{CASE[0]}", "-f", "/dev/null",
                        *args],
                       capture_output=True, text=True, check=True)
    return r.stdout if capture else None


def tmux_screen(path):
    CASE[0] += 1
    tmux("new-session", "-d", "-x", "80", "-y", "25", "-s", "o",
         f"stty raw -echo; cat '{path}'; sleep 30", ";",
         "set", "-g", "status", "off")
    try:
        time.sleep(0.6)
        text = tmux("capture-pane", "-p", "-t", "o", capture=True)
        cur = tmux("display", "-p", "-t", "o", "#{cursor_y} #{cursor_x}",
                   capture=True)
    finally:
        tmux("kill-server")
    lines = [l.rstrip() for l in text.split("\n")][:25]
    lines += [""] * (25 - len(lines))
    return lines, cur.strip()


def ours(path, binary):
    out = subprocess.run([binary, path], capture_output=True, text=True,
                         check=True).stdout.split("\n")
    return [l.rstrip() for l in out[:25]], out[25].strip()


def main():
    CASES.update({k: v for k, v in TMUX_DIFFERS.items() if k in sys.argv[1:]})
    names = sys.argv[1:] or [k for k in CASES if k not in TMUX_DIFFERS]
    env = dict(os.environ)
    subprocess.run(["cargo", "build", "-q", "-p", "nightcarrier-ansi",
                    "--example", "ansi_screen"], cwd=ROOT, check=True, env=env)
    target = env.get("CARGO_TARGET_DIR", os.path.join(ROOT, "target"))
    binary = os.path.join(ROOT, target, "debug", "examples", "ansi_screen")
    work = tempfile.mkdtemp(prefix="ansi-oracle-")
    failed = 0
    try:
        for name in names:
            path = os.path.join(work, name + ".ans")
            with open(path, "wb") as f:
                f.write(CASES[name].encode("ascii"))
            want, want_cur = tmux_screen(path)
            got, got_cur = ours(path, binary)
            if want == got and want_cur == got_cur:
                print(f"ok    {name}")
                continue
            failed += 1
            print(f"FAIL  {name}: cursor tmux {want_cur} / ours {got_cur}")
            for r, (a, b) in enumerate(zip(want, got)):
                if a != b:
                    print(f"  row {r:2}: tmux {a!r}\n          ours {b!r}")
    finally:
        shutil.rmtree(work)
    print(f"{len(names) - failed}/{len(names)} match")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
