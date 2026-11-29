"""Drive the emulated C64 through vice_bridge.py (no desktop keystrokes).

usage:
  c64.py shot PATH            screenshot (PNG)
  c64.py screen               dump the 40x25 text screen as text
  c64.py keys HEX [HEX...]    type PETSCII bytes via the keyboard buffer
  c64.py text STRING          type a string (letters sent as PETSCII unshifted)
  c64.py cmd 'monitor cmd'    raw monitor command(s), prints the reply

The bridge socket defaults to $NC_TEST_DIR/vice.sock (NC_TEST_DIR defaults
to /tmp/nightcarrier-test).
"""
import os
import socket
import sys
import time


SOCK = os.path.join(os.environ.get("NC_TEST_DIR", "/tmp/nightcarrier-test"), "vice.sock")


def session(commands):
    c = socket.socket(socket.AF_UNIX)
    c.connect(SOCK)
    c.sendall(("\n".join(commands) + "\n.\n").encode())
    out = b""
    while True:
        chunk = c.recv(65536)
        if not chunk:
            break
        out += chunk
    return [out]


def screen_text():
    import re
    r = session(["m 0400 07e7"])[0].decode("latin-1")
    mem = {}
    for m in re.finditer(r">C:([0-9a-f]{4})((?:  ?[0-9a-f]{2}(?![0-9a-f])){1,16})", r):
        addr = int(m.group(1), 16)
        for i, h in enumerate(m.group(2).split()):
            mem[addr + i] = int(h, 16)
    data = [mem.get(0x400 + i, 0x20) for i in range(1000)]
    def ch(sc):
        sc &= 0x7F
        if sc == 0:
            return "@"
        if 1 <= sc <= 26:
            return chr(ord("a") + sc - 1)
        if 0x41 <= sc <= 0x5A:
            return chr(sc)
        if 0x20 <= sc <= 0x3F:
            return chr(sc)
        return "."
    data = data[:1000]
    return "\n".join("".join(ch(b) for b in data[r * 40:(r + 1) * 40]) for r in range(25))


def type_bytes(bs):
    for i in range(0, len(bs), 8):
        chunk = bs[i:i + 8]
        hexs = " ".join("%02x" % b for b in chunk)
        session(["> 0277 " + hexs, "> 00c6 %02x" % len(chunk)])
        time.sleep(0.4)


def main():
    op = sys.argv[1]
    if op == "shot":
        session(['screenshot "%s" 2' % sys.argv[2]])
    elif op == "screen":
        print(screen_text())
    elif op == "keys":
        type_bytes([int(h, 16) for h in sys.argv[2:]])
    elif op == "text":
        type_bytes([ord(c.upper()) if c.isalpha() else ord(c) for c in sys.argv[2]])
    elif op == "cmd":
        for r in session(sys.argv[2:]):
            print(r.decode("latin-1"))


main()
