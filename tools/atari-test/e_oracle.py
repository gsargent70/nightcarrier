#!/usr/bin/env python3
"""Atari screen-editor oracle: print an ATASCII file through the real E:
device in atari800 and compare the resulting screen with NightCarrier's.

    python3 tools/atari-test/e_oracle.py FILE.ata [--keep DIR]

Builds a tiny XEX (hand-assembled 6502, below) that sets a 0 left margin,
hides the cursor, writes "clear screen + FILE" to IOCB 0 (E:) with one CIO
PUT CHARACTERS call, then executes BRK. atari800 runs headless with -bbrk,
so the BRK drops into its monitor, which dumps memory to a file. The
screen RAM (internal codes, bit 7 = inverse) and cursor (ROWCRS/COLCRS) are
then compared with `cargo run -p nightcarrier-atari --example atascii_screen`.

ROMs: set ATARI_ROMS to a folder holding ATARIXL.ROM (and optionally
ATARIBAS.ROM / ATARIOSB.ROM); it defaults to local/atari-roms in the repo
(git-excluded, never published). Without an XL ROM the built-in AltirraOS is
used (-xl-rev altirra). Either way the script writes a private config naming
the ROMs, which also stops atari800's first-run ROM *download* (an empty
config makes it fetch ROMs from the internet). ~/.atari800.cfg is never
touched. Exit status 0 = screens match.
"""
import os
import shlex
import subprocess
import sys
import tempfile

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CODE_ORG = 0x3000
DATA_ORG = 0x3100


def xex(data: bytes) -> bytes:
    n = len(data)
    lo, hi = DATA_ORG & 0xFF, DATA_ORG >> 8
    code = bytes([
        0xA9, 0x00, 0x85, 0x52,              # LDA #0 / STA LMARGN
        0xA9, 0x01, 0x8D, 0xF0, 0x02,        # LDA #1 / STA CRSINH
        0xA2, 0x00,                          # LDX #0 (IOCB 0 = E:)
        0xA9, 0x0B, 0x9D, 0x42, 0x03,        # LDA #PUTCHR / STA ICCOM,X
        0xA9, lo, 0x9D, 0x44, 0x03,          # buffer address
        0xA9, hi, 0x9D, 0x45, 0x03,
        0xA9, n & 0xFF, 0x9D, 0x48, 0x03,    # buffer length
        0xA9, n >> 8, 0x9D, 0x49, 0x03,
        0x20, 0x56, 0xE4,                    # JSR CIOV
        0x00, 0x00,                          # BRK -> monitor
    ])
    def seg(org, body):
        end = org + len(body) - 1
        return bytes([org & 0xFF, org >> 8, end & 0xFF, end >> 8]) + body
    run = seg(0x02E0, bytes([CODE_ORG & 0xFF, CODE_ORG >> 8]))
    return b"\xFF\xFF" + seg(CODE_ORG, code) + seg(DATA_ORG, data) + run


def atari_screen(stream: bytes, work: str):
    prog = os.path.join(work, "test.xex")
    mem = os.path.join(work, "mem.bin")
    cfg = os.path.join(work, "a8.cfg")
    open(prog, "wb").write(xex(stream))
    roms = os.environ.get("ATARI_ROMS", os.path.join(REPO, "local", "atari-roms"))
    lines = ["Atari 800 Emulator, Version 7.2.1"]
    for key, name in (("ROM_OS_BB01R2", "ATARIXL.ROM"), ("ROM_BASIC_C", "ATARIBAS.ROM"),
                      ("ROM_OS_B_NTSC", "ATARIOSB.ROM")):
        path = os.path.join(roms, name)
        lines.append(f"{key}={path if os.path.exists(path) else ''}")
    real_os = os.path.exists(os.path.join(roms, "ATARIXL.ROM"))
    open(cfg, "w").write("\n".join(lines) + "\n")
    # A relative name: the monitor's command line is short, and atari800
    # runs in `work`.
    cmds = "WRITE 0000 BFFF mem.bin\nQUIT\n"
    args = ["atari800", "-config", cfg, "-no-autosave-config", "-xl",
            "-xl-rev", "2" if real_os else "altirra", "-nobasic",
            "-nosound", "-turbo", "-bbrk", *shlex.split(os.environ.get("ATARI800_ARGS", "")),
            "-run", prog]
    env = dict(os.environ, SDL_VIDEODRIVER="dummy", SDL_AUDIODRIVER="dummy")
    subprocess.run(["timeout", "-s", "KILL", "60", *args], input=cmds.encode(),
                   env=env, cwd=work, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if os.path.isdir(os.path.join(work, "rom")):
        sys.exit("atari800 tried to download ROMs; check ATARI_ROMS")
    if not os.path.exists(mem):
        sys.exit("atari800 didn't reach the BRK (no memory dump)")
    m = open(mem, "rb").read()
    savmsc = m[0x58] | m[0x59] << 8
    return m[savmsc:savmsc + 960], (m[0x54], m[0x55] | m[0x56] << 8)


def nightcarrier_screen(stream: bytes, work: str):
    path = os.path.join(work, "stream.ata")
    open(path, "wb").write(stream)
    out = subprocess.run(["cargo", "run", "-q", "-p", "nightcarrier-atari", "--example",
                          "atascii_screen", "--", path], cwd=REPO, capture_output=True,
                         check=True).stdout.decode().split()
    cells = bytes.fromhex("".join(out[:-2]))
    return cells, (int(out[-2]), int(out[-1]))


def show(cells, r):
    def ch(b):
        c = b & 0x7F
        a = c + 0x20 if c < 0x40 else (c - 0x40 if c < 0x60 else c)
        s = chr(a) if 0x20 <= a < 0x7F else "·"
        return s
    return "".join(ch(b) for b in cells[r * 40:(r + 1) * 40])


def main():
    args = sys.argv[1:]
    keep = None
    if "--keep" in args:
        keep = args[args.index("--keep") + 1]
        args = args[: args.index("--keep")]
    stream = b"\x7d" + open(args[0], "rb").read()
    work = keep or tempfile.mkdtemp(prefix="atari-oracle-",
                                    dir=os.environ.get("TMPDIR"))
    os.makedirs(work, exist_ok=True)
    a, acur = atari_screen(stream, work)
    n, ncur = nightcarrier_screen(stream, work)
    diffs = [i for i in range(960) if a[i] != n[i]]
    rows = sorted({i // 40 for i in diffs})
    print(f"cells differing: {len(diffs)}/960; cursor atari={acur} nightcarrier={ncur}")
    for r in rows[:12]:
        print(f"row {r:2}  atari: {show(a, r)!r}")
        print(f"        night: {show(n, r)!r}")
        print("        cols:", [i % 40 for i in diffs if i // 40 == r][:20])
    sys.exit(0 if not diffs and acur == ncur else 1)


if __name__ == "__main__":
    main()
