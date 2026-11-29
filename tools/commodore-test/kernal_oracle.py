#!/usr/bin/env python3
"""Compare NightCarrier's PETSCII interpreter with the real KERNAL screen
editor of a Commodore machine, running in VICE: the VIC-20 (xvic), the
Plus/4 (xplus4), a BASIC 4 PET, 40 or 80 columns (xpet), or the C128's
80-column screen (x128 -80col).

For each case, a small routine prints the case's bytes with CHROUT ($FFD2)
after clearing the screen; the script then reads screen RAM, colour RAM
and the cursor through VICE's remote monitor, and compares them cell by
cell with `cargo run -p nightcarrier-c64 --example petscii_screen`.
Colours are compared only where a character is shown (VIC-20: the 3 text
colour bits; Plus/4: the whole attribute byte, including flash; the PET has
no colour RAM; C128: the VDC attribute byte, with colour, flash, underline
and character set). The VDC's memory isn't in the CPU's address space, so
on the C128 the routine copies screen and attributes into RAM first.

    python3 -I tools/commodore-test/kernal_oracle.py [--model vic20|plus4|pet|pet80|c128] [--keep-going]

Run it with cargo on PATH (see CLAUDE.md). Needs VICE with the machine's
ROMs. One monitor connection is held for the whole run, and VICE is told to
quit at the end.
"""
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time

MODELS = {
    # Unexpanded VIC-20: screen $1E00, colour $9600, cursor row $D6 and
    # column $D3 (a column in the logical line, so taken mod 22).
    "vic20": dict(vice="xvic", cols=22, rows=23, code=0x1300, screen=0x1E00,
                  colour=0x9600, row=0xD6, col=0xD3, colour_mask=0x07),
    # Plus/4: screen $0C00, attributes $0800 (hue, luminance, flash), cursor
    # row $CD and column $CA. Its cursor is drawn by the TED, so the screen
    # RAM needs no blink handling.
    "plus4": dict(vice="xplus4", cols=40, rows=25, code=0x3000, screen=0x0C00,
                  colour=0x0800, row=0xCD, col=0xCA, colour_mask=0xFF),
    # BASIC 4 PETs: screen $8000, no colour RAM. $D8 is the row where the
    # cursor's logical line starts and $C6 the column within it.
    "pet": dict(vice="xpet", args=["-model", "4032"], cols=40, rows=25, code=0x3000,
                screen=0x8000, colour=None, row=0xD8, col=0xC6, logical_row=True),
    "pet80": dict(vice="xpet", args=["-model", "8032"], cols=80, rows=25, code=0x3000,
                  screen=0x8000, colour=None, row=0xD8, col=0xC6, logical_row=True),
    # C128, 80 columns: the VDC's screen ($0000) and attributes ($0800) are
    # copied to $2000 and $2800. Cursor row $EB, column $EC.
    "c128": dict(vice="x128", args=["-80col"], cols=80, rows=25, code=0x1300,
                 screen=0x2000, colour=0x2800, row=0xEB, col=0xEC, colour_mask=0xFF,
                 vdc=True),
}
HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))

CASES = {
    "colours": b"".join(bytes([c]) + b"A" for c in
                        [0x90, 0x05, 0x1C, 0x9F, 0x9C, 0x1E, 0x1F, 0x9E,
                         0x81, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0x9B]),
    "wrap": b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123",
    "reverse": b"\x12REV\x92NORM\x12ON\rOFF",
    "cursor": b"AB\x11\x1d\x1dC\x91D\x13E\r\x9dF",
    "left-wraps-up": b"\r\r\x9dX",
    "delete-insert": b"ABCDEF\x9d\x9d\x14\x14X\x9d\x94Y",
    "graphics": bytes(range(0xA0, 0xC0)) + b"\r" + bytes(range(0xC0, 0xE0)) + b"\r"
                + bytes(range(0x60, 0x80)),
    "return-after-full-row": b"A" * 22 + b"\rB",
    "shifted-return": b"\x12AB\x8dC",
    "home-and-clear": b"XYZ\x13Q\x93R",
}

# Plus/4 only.
PLUS4_CASES = {
    "flash": b"X\x82FL\x84NO\x82F\rG\x82\x8dH",
    "esc-erase-start": b"ABCDEFGH\x9d\x9d\x9d\x1bP",
    "esc-erase-end": b"ABCDEFGH\x9d\x9d\x9d\x1bQ",
    "esc-lines": b"ABC\rDEF\rGHI\x91\x1bDX\x1bIY",
    "esc-start-end": b"AB  CD   \x1bJX\x1bKY",
    "esc-insert-mode": b"ABCDEF\x13\x1bAXY\x1bCZ",
    "esc-reverse-off": b"\x12AB\x1bOCD",
    "esc-scroll": b"ABC\rDEF\rGHI\x1bVX\x1bW\x1bWY",
    "esc-clear": b"ABC\r\rDEF\x1bNG",
    "esc-ignored": b"A\x1bXB\x1bZC\x1b@D\x1bEF",
}

# BASIC 4 PETs (40 and 80 columns).
PET_CASES = {
    "pet-erase-start": b"ABCDEFGH\x9d\x9d\x9d\x96",
    # Must stay the only case that sets tab stops: they outlast the case.
    "pet-tabs": b"AB\x89CD\x89\x13\x09\x09X\x9d\x9d\x09Y\x09Z\r\x9d\x09W\x89\x89",
}

# 8032 only.
PET80_CASES = {
    "pet80-erase-end": b"ABCDEFGH\x9d\x9d\x9d\x16",
    "pet80-delete-line": b"ABC\rDEF\rGHI\x91\x9d\x15X",
    "pet80-insert-line": b"ABC\rDEF\rGHI\x91\x9d\x95X",
    "pet80-scroll": b"ABC\rDEF\rGHI\x19X\x99\x99Y",
}

# C128 80 columns (with the Plus/4's ESC cases that apply to it too).
C128_CASES = {
    "c128-attributes": b"\x02UL\x82N\x0fFL\x8fN\x12RV\x92\x8eAb\x0eAb\r\x02\x0fX\rY",
    "c128-clear-to-end": b"ABC\rDEF\rGHI\x91\x9d\x1b@Z",
    "c128-line-feed": b"AB\x0aC\x13" + b"\x11" * 24 + b"DE\x0aF",
    "c128-esc-o": b"\x1bA\x02\x0f\x12AB\x13\x1bOCD",
    "c128-esc-ignored": b"A\x1bEB\x1bFC\x1bGD\x1bHE\x1bLF\x1bMG\x1bSH\x1bUI\x1bNJ\x1bRK",
    "c128-tabs": b"AB\x18CD\x18\x13\x09\x09X\x9d\x9d\x09Y\x09Z\r\x1bZ\x09W\x1bY\x09V",
}
PLUS4_ESC_FOR_C128 = ["esc-erase-start", "esc-erase-end", "esc-lines", "esc-start-end",
                      "esc-insert-mode", "esc-reverse-off", "esc-scroll"]

# Known, accepted differences: NightCarrier doesn't model the
# KERNAL's linked logical lines. On the PET it reads C64 PETSCII, which is
# what the boards send: $60-$7F as C64 characters (the PET editor prints
# them as $20-$3F), and $95/$96/$99 as colour codes (the PET editor's insert
# line, erase to start and scroll down).
PET_C64_CHARS = "$60-$7F print as on the C64 (the PET editor: as $20-$3F)"
PET_COLOUR_CODES = ("$95/$96/$99 are taken as C64 colour codes (the PET editor: "
                    "insert line, erase to start, scroll down)")
KNOWN = {
    ("c128", "cursor"): "printing in column 79 above an existing row makes "
                        "the KERNAL insert a line to extend the logical line",
    ("pet", "graphics"): PET_C64_CHARS,
    ("pet80", "graphics"): PET_C64_CHARS,
    ("pet", "colours"): PET_COLOUR_CODES,
    ("pet80", "colours"): PET_COLOUR_CODES,
    ("pet", "pet-erase-start"): PET_COLOUR_CODES,
    ("pet80", "pet-erase-start"): PET_COLOUR_CODES,
    ("pet80", "pet80-insert-line"): PET_COLOUR_CODES,
    ("pet80", "pet80-scroll"): PET_COLOUR_CODES,
    ("plus4", "cursor"): "printing in column 39 above an existing row makes "
                         "the KERNAL insert a line to extend the logical line",
}


def routine(model):
    """6502 at the model's code address: SEI; on the VIC-20 stop the cursor
    blink (restoring the cell under it); reset reverse, quote and insert
    modes and the colour (white) where the zero page is known; clear the
    screen; print LEN bytes from DATA with CHROUT; loop forever at END."""
    code = model["code"]
    data, length = code + 0x100, code + 0xFF
    c = [0x78]                    # SEI
    if model["vice"] == "xvic":
        c += [0xA9, 0x01, 0x85, 0xCC,  # LDA #1 / STA BLNSW
              0xA5, 0xCF, 0xF0, 0x0E,  # LDA BLNON / BEQ +14
              0xA4, 0xD3,              # LDY PNTR
              0xA5, 0xCE, 0x91, 0xD1,  # LDA GDBLN / STA (PNT),Y
              0xAD, 0x87, 0x02, 0x91, 0xF3,  # LDA GDCOL / STA (USER),Y
              0xA9, 0x00, 0x85, 0xCF,  # LDA #0 / STA BLNON
              0xA9, 0x00, 0x85, 0xC7, 0x85, 0xD4, 0x85, 0xD8,  # RVS, QTSW, INSRT
              0xA9, 0x01, 0x8D, 0x86, 0x02]  # COLOR = white
    elif model.get("vdc"):
        # Reverse, underline and flash off, white, lower-case set (as
        # NightCarrier starts), default tab stops (ESC Y), insert off (ESC C).
        for b in (0x92, 0x82, 0x8F, 0x05, 0x0E, 0x1B, 0x59, 0x1B, 0x43):
            c += [0xA9, b, 0x20, 0xD2, 0xFF]
    elif model["vice"] == "xpet":
        # BASIC 4: stop the cursor blink (BLNSW; the clear below wipes a
        # blinked cell), quote and insert modes off (QTSW, INSRT; on the
        # PET, $62 prints as a quote), reverse off.
        c += [0xA9, 0x01, 0x85, 0xA7,
              0xA9, 0x00, 0x85, 0xCD, 0x85, 0xDC, 0x85, 0x9F]
    else:
        # Reverse off, flash off, white, through CHROUT itself.
        for b in (0x92, 0x84, 0x05):
            c += [0xA9, b, 0x20, 0xD2, 0xFF]
    c += [0xA9, 0x93, 0x20, 0xD2, 0xFF,  # clear screen
          0xA2, 0x00]                    # LDX #0
    loop = code + len(c)
    c += [0xBD, data & 0xFF, data >> 8,  # LDA DATA,X
          0x20, 0xD2, 0xFF,              # JSR CHROUT
          0xE8,                          # INX
          0xEC, length & 0xFF, length >> 8]  # CPX LEN
    c += [0xD0, (loop - (code + len(c) + 2)) & 0xFF]  # BNE loop
    if model.get("vdc"):
        c, end = copy_vdc(c, code, model["screen"])
    else:
        end = code + len(c)
        c += [0x4C, end & 0xFF, end >> 8]    # JMP END
    return c, end, data, length


def copy_vdc(c, code, buf):
    """Append 6502 that copies VDC $0000-$0FFF (screen, then attributes at
    $0800) to BUF, then loops forever at END. VDC registers: 18/19 set the
    address, 31 reads data (auto-incrementing); bit 7 of $D600 = ready."""
    calls = []
    for reg in (18, 19):
        c += [0xA2, reg, 0xA9, 0x00]           # LDX #reg / LDA #0
        calls.append(len(c))
        c += [0x20, 0, 0]                      # JSR WRITE_REG
    c += [0xA9, buf & 0xFF, 0x85, 0xFB, 0xA9, buf >> 8, 0x85, 0xFC,  # ptr = BUF
          0xA2, 31, 0x8E, 0x00, 0xD6, 0xA0, 0x00]  # select reg 31 / LDY #0
    rd = code + len(c)
    c += [0x2C, 0x00, 0xD6, 0x10, 0xFB,         # wait until ready
          0xAD, 0x01, 0xD6, 0x91, 0xFB, 0xC8, 0xD0, 0]  # LDA data / STA (ptr),Y / INY / BNE
    c[-1] = (rd - (code + len(c))) & 0xFF
    c += [0xE6, 0xFC, 0xA5, 0xFC, 0xC9, (buf >> 8) + 0x10, 0xD0, 0]  # next page, 16 pages
    c[-1] = (rd - (code + len(c))) & 0xFF
    end = code + len(c)
    c += [0x4C, end & 0xFF, end >> 8]          # JMP END
    wr = code + len(c)
    c += [0x8E, 0x00, 0xD6, 0x2C, 0x00, 0xD6, 0x10, 0xFB, 0x8D, 0x01, 0xD6, 0x60]
    for at in calls:
        c[at + 1], c[at + 2] = wr & 0xFF, wr >> 8
    return c, end


class Monitor:
    PROMPT = re.compile(rb"\(C:\$[0-9a-f]{4}\) $")

    def __init__(self, port):
        for _ in range(100):
            try:
                self.s = socket.create_connection(("127.0.0.1", port))
                break
            except OSError:
                time.sleep(0.2)
        else:
            raise SystemExit("can't reach the VICE monitor")
        self.s.settimeout(30)
        self.cmd("")

    def cmd(self, line):
        self.s.sendall(line.encode() + b"\n")
        out = b""
        while not self.PROMPT.search(out):
            chunk = self.s.recv(65536)
            if not chunk:
                break
            out += chunk
        return out.decode("latin-1")

    def write(self, addr, data):
        for i in range(0, len(data), 16):
            part = " ".join(f"{b:02x}" for b in data[i:i + 16])
            self.cmd(f"> {addr + i:04x} {part}")

    def read(self, start, length):
        out = self.cmd(f"m {start:04x} {start + length - 1:04x}")
        mem = {}
        for m in re.finditer(r">C:([0-9a-f]{4})((?:\s+[0-9a-f]{2}(?![0-9a-f])){1,16})", out):
            a = int(m.group(1), 16)
            for i, b in enumerate(m.group(2).split()):
                mem[a + i] = int(b, 16)
        return [mem.get(start + i, 0) for i in range(length)]


def build_example():
    """Build petscii_screen (run this script with cargo on PATH) and return
    the binary's path."""
    subprocess.run(["cargo", "build", "-q", "-p", "nightcarrier-c64", "--example",
                    "petscii_screen"], cwd=REPO, check=True)
    target = os.environ.get("CARGO_TARGET_DIR", os.path.join(REPO, "target"))
    return os.path.join(REPO, target, "debug", "examples", "petscii_screen")


def ours(exe, name, model, data):
    with tempfile.NamedTemporaryFile(suffix=".seq", delete=False) as f:
        f.write(data)
    try:
        out = subprocess.run([exe, name, f.name], check=True, capture_output=True,
                             text=True).stdout.split("\n")
    finally:
        os.unlink(f.name)
    cols, rows = model["cols"], model["rows"]
    lines = [l.split() for l in out[:rows]]
    codes = [int(r[0][i:i + 2], 16) for r in lines for i in range(0, 2 * cols, 2)]
    colours = [int(r[1][i:i + 2], 16) for r in lines for i in range(0, 2 * cols, 2)]
    cur = tuple(int(x) for x in out[rows].split())
    return codes, colours, cur


def start_vice(model, port, tmp):
    """Start the emulator and connect to its monitor. VICE 3.10 sometimes
    aborts at startup ("free(): invalid size"), so retry a few times."""
    for _ in range(4):
        vice = subprocess.Popen(
            [model["vice"], "-default", *model.get("args", []), "-sounddev", "dummy", "-warp", "-remotemonitor",
             "-remotemonitoraddress", f"127.0.0.1:{port}",
             "-logfile", os.path.join(tmp, "vice.log")],
            stdout=open(os.path.join(tmp, "vice.out"), "w"), stderr=subprocess.STDOUT)
        time.sleep(5)  # let the KERNAL boot to READY.
        if vice.poll() is None:
            return vice, Monitor(port)
        print("VICE failed to start; retrying", file=sys.stderr)
    raise SystemExit("VICE would not start; see " + tmp)


def main():
    args = sys.argv[1:]
    keep_going = "--keep-going" in args
    name = args[args.index("--model") + 1] if "--model" in args else "vic20"
    model = MODELS[name]
    cases = dict(CASES)
    if name == "plus4":
        cases.update(PLUS4_CASES)
    if name == "c128":
        cases.update({k: PLUS4_CASES[k] for k in PLUS4_ESC_FOR_C128})
        cases.update(C128_CASES)
    if name in ("pet", "pet80"):
        cases.update(PET80_CASES if name == "pet80" else {})
        cases.update(PET_CASES)  # last: the tab stops outlast their case
    cols, rows = model["cols"], model["rows"]
    exe = build_example()
    port = 6599
    tmp = tempfile.mkdtemp(prefix="commodore-oracle-")
    failed = known = 0
    vice, mon = start_vice(model, port, tmp)
    try:
        code, end, data_at, len_at = routine(model)
        mon.write(model["code"], code)
        mon.cmd(f"break {end:04x}")
        for case, data in cases.items():
            assert 0 < len(data) < 256
            mon.write(data_at, list(data))
            mon.write(len_at, [len(data)])
            mon.cmd(f"g {model['code']:04x}")
            screen = mon.read(model["screen"], cols * rows)
            row, col = mon.read(model["row"], 1)[0], mon.read(model["col"], 1)[0]
            if model.get("logical_row"):
                real_cur = (row + col // cols, col % cols)
            else:
                real_cur = (row, col % cols)
            codes, colours, cur = ours(exe, name, model, data)
            if model["colour"] is None:
                colour = colours = [0] * (cols * rows)
            else:
                colour = [b & model["colour_mask"]
                          for b in mon.read(model["colour"], cols * rows)]
                colours = [c & model["colour_mask"] for c in colours]
            diffs = []
            for i in range(cols * rows):
                r, c = divmod(i, cols)
                if screen[i] != codes[i]:
                    diffs.append(f"({r},{c}) code real {screen[i]:02x} ours {codes[i]:02x}")
                elif screen[i] not in (0x20, 0xA0) and colour[i] != colours[i]:
                    diffs.append(f"({r},{c}) colour real {colour[i]:02x} ours {colours[i]:02x}")
            if real_cur != cur:
                diffs.append(f"cursor real {real_cur} ours {cur}")
            if diffs and (name, case) in KNOWN:
                known += 1
                print(f"known {case}: {KNOWN[(name, case)]}")
            elif diffs:
                failed += 1
                print(f"DIFF {case}: " + "; ".join(diffs[:8]) + (" …" if len(diffs) > 8 else ""))
                if not keep_going:
                    break
            else:
                print(f"ok   {case}")
        try:
            mon.s.sendall(b"quit\n")
        except OSError:
            pass
    finally:
        try:
            vice.wait(timeout=5)
        except subprocess.TimeoutExpired:
            vice.kill()
        shutil.rmtree(tmp, ignore_errors=True)
    total = len(cases)
    note = f" ({known} known difference{'s' if known > 1 else ''})" if known else ""
    print(f"{name}: {total - failed - known}/{total} match{note}" if keep_going or not failed
          else "stopped at first difference")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
