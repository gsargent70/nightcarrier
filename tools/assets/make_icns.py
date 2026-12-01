#!/usr/bin/env python3
"""Make app/assets/nightcarrier.icns, the macOS app icon, from the official
artwork in assets/icons/ (which this never changes).

An .icns file is a list of PNGs, each behind a four-letter type code and a
length, so the icon PNGs go in as they are; no image tools are needed.

    python3 -I tools/assets/make_icns.py
"""
import glob
import os
import re
import struct

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT = os.path.join(ROOT, "app", "assets", "nightcarrier.icns")

# Type code and pixel size (the @2x types hold the size doubled).
TYPES = [
    ("icp4", 16), ("icp5", 32), ("ic11", 32), ("ic12", 64), ("ic07", 128),
    ("ic13", 256), ("ic08", 256), ("ic14", 512), ("ic09", 512), ("ic10", 1024),
]


def icons():
    """The artwork's PNGs by pixel size ("... 256x256.png")."""
    found = {}
    for path in glob.glob(os.path.join(ROOT, "assets", "icons", "*.png")):
        m = re.search(r"(\d+)x\1\.png$", path)
        if m:
            found[int(m.group(1))] = path
    return found


def main():
    found = icons()
    missing = sorted({s for _, s in TYPES} - found.keys())
    if missing:
        raise SystemExit(f"assets/icons has no PNG at {missing}")
    body = b""
    for code, size in TYPES:
        data = open(found[size], "rb").read()
        assert data.startswith(b"\x89PNG"), found[size]
        body += code.encode() + struct.pack(">I", len(data) + 8) + data
    with open(OUT, "wb") as f:
        f.write(b"icns" + struct.pack(">I", len(body) + 8) + body)
    print(f"wrote {os.path.relpath(OUT, ROOT)} ({len(body) + 8} bytes)")


if __name__ == "__main__":
    main()
