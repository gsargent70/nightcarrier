#!/usr/bin/env python3
"""Generate NightCarrier's favicons, window icon and banners from the artwork.

    python3 -I tools/assets/make_assets.py

The official artwork is in `assets/icons/` (the icon, as square PNGs) and
`assets/logo/` (the logo). This script only reads those; it makes:

- `assets/favicons/`: the website favicons, with the Windows Start tiles and
  `browserconfig.xml`;
- `app/assets/icon-256.png`: the icon the program shows on its window;
- `app/assets/nightcarrier.ico`: the icon built into the Windows `.exe`;
- `assets/banners/`: a 630 x 500 cover (itch.io) and a 1280 x 640 social
  preview (GitHub), the logo over a tagline on black.

Where `assets/icons/` has a PNG at exactly the size needed (its name ends in
`16x16.png`, say), that one is used as drawn; other sizes are scaled down from
the largest icon. The tagline is drawn as pixels from Unscii's 8 x 16 font
(public domain), read from `crates/ansi/src/unscii.rs`, so no installed font
is needed. Needs ImageMagick (`magick`) and `rsvg-convert`.
"""

import glob
import os
import re
import struct
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ASSETS = os.path.join(ROOT, "assets")

TAGLINE = "Dial into today's retro BBSes like it's 1987."

# Colours from the logo.
BLACK, MINT, MAGENTA = "#010101", "#a8fad6", "#f044e6"

FAVICON_PNGS = [16, 32, 48, 96, 192]
FAVICON_ICO = [16, 32, 48]
# The Windows program icon: what Explorer, the taskbar and Alt-Tab use.
EXE_ICO = [16, 24, 32, 48, 64, 128, 256]
# Windows Start tiles at Microsoft's recommended image sizes; the icon sits in
# the middle with room around it, over the tile colour.
TILES = [("mstile-70x70.png", 128, 128), ("mstile-144x144.png", 144, 144),
         ("mstile-150x150.png", 270, 270), ("mstile-310x150.png", 558, 270),
         ("mstile-310x310.png", 558, 558)]
TILE_ICON_SCALE = 0.7
BROWSERCONFIG = f"""<?xml version="1.0" encoding="utf-8"?>
<browserconfig>
  <msapplication>
    <tile>
      <square70x70logo src="/mstile-70x70.png"/>
      <square150x150logo src="/mstile-150x150.png"/>
      <wide310x150logo src="/mstile-310x150.png"/>
      <square310x310logo src="/mstile-310x310.png"/>
      <TileColor>{BLACK}</TileColor>
    </tile>
  </msapplication>
</browserconfig>
"""

# (file, width, height, logo width, tagline pixel scale, tagline lines)
BANNERS = [("nightcarrier-cover-630x500.png", 630, 500, 540, 2,
            ["Dial into today's retro BBSes", "like it's 1987."]),
           ("nightcarrier-social-1280x640.png", 1280, 640, 880, 3, [TAGLINE])]


def magick(*args):
    """Run ImageMagick; the last argument is the output, written reproducibly."""
    subprocess.run(["magick", *args[:-1], "-strip", "-define", "png:exclude-chunks=date,time",
                    args[-1]], check=True)


def size_of(path):
    out = subprocess.run(["magick", "identify", "-format", "%w %h", path + "[0]"],
                         check=True, capture_output=True, text=True).stdout
    w, h = map(int, out.split())
    return w, h


def largest(folder):
    pngs = glob.glob(os.path.join(ASSETS, folder, "*.png"))
    if not pngs:
        sys.exit(f"no PNGs in assets/{folder}")
    return max(pngs, key=lambda p: size_of(p)[0] * size_of(p)[1])


def drawn_sizes():
    """The icon PNGs drawn at a particular size, by size."""
    sizes = {}
    for path in glob.glob(os.path.join(ASSETS, "icons", "*.png")):
        m = re.search(r"(\d+)x(\d+)\.png$", path)
        if m and m.group(1) == m.group(2) and size_of(path) == (int(m.group(1)),) * 2:
            sizes[int(m.group(1))] = path
    return sizes


def icon_at(size, dst, drawn, master):
    """The icon at `size`: as drawn if there is one, else scaled from `master`."""
    magick(drawn.get(size, master), "-resize", f"{size}x{size}", dst)


# --- Pixel lettering from Unscii -------------------------------------------

def load_font():
    path = os.path.join(ROOT, "crates", "ansi", "src", "unscii.rs")
    glyphs = {}
    row = re.compile(r"^\s*\[((?:0x[0-9A-F]{2},?\s*){16})\],\s*// \$([0-9A-F]{2})")
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line.startswith("pub const LATIN1"):
                break
            m = row.match(line)
            if m:
                glyphs[int(m.group(2), 16)] = [int(b, 16) for b in re.findall(r"0x[0-9A-F]{2}", m.group(1))]
    assert len(glyphs) == 256, len(glyphs)
    return glyphs


def text_svg(text, scale, colour):
    """`text` in Unscii's 8 x 16 cells, as an SVG of pixel rectangles."""
    font = load_font()
    d = []
    for i, ch in enumerate(text):
        assert 0x20 <= ord(ch) < 0x7F, ch
        for r, bits in enumerate(font[ord(ch)]):
            c = 0
            while c < 8:
                if bits & (0x80 >> c):
                    start = c
                    while c < 8 and bits & (0x80 >> c):
                        c += 1
                    w = (c - start) * scale
                    d.append(f"M{(i * 8 + start) * scale} {r * scale}h{w}v{scale}h{-w}z")
                else:
                    c += 1
    width, height = len(text) * 8 * scale, 16 * scale
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}">'
            f'<path fill="{colour}" d="{"".join(d)}"/></svg>\n')


# --- Outputs ---------------------------------------------------------------

def favicons(tmp, drawn, master):
    out = os.path.join(ASSETS, "favicons")
    os.makedirs(out, exist_ok=True)
    for size in FAVICON_PNGS:
        icon_at(size, os.path.join(out, f"favicon-{size}x{size}.png"), drawn, master)
    small = []
    for size in FAVICON_ICO:
        path = os.path.join(tmp, f"ico-{size}.png")
        icon_at(size, path, drawn, master)
        small.append(path)
    # Classic BMP images, which every Windows and browser reads.
    magick(*small, os.path.join(out, "favicon.ico"))
    for name, width, height in TILES:
        icon = round(min(width, height) * TILE_ICON_SCALE)
        magick(drawn.get(icon, master), "-resize", f"{icon}x{icon}", "-background", "none",
               "-gravity", "center", "-extent", f"{width}x{height}", os.path.join(out, name))
    with open(os.path.join(out, "browserconfig.xml"), "w", encoding="utf-8") as f:
        f.write(BROWSERCONFIG)


def window_icon(drawn, master):
    icon_at(256, os.path.join(ROOT, "app", "assets", "icon-256.png"), drawn, master)


def exe_icon(tmp, drawn, master):
    """An ICO with PNG images (Windows Vista and later), for the `.exe`."""
    images = []
    for size in EXE_ICO:
        path = os.path.join(tmp, f"exe-{size}.png")
        icon_at(size, path, drawn, master)
        with open(path, "rb") as f:
            images.append((size, f.read()))
    out = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    for size, data in images:
        dim = 0 if size >= 256 else size
        out += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    with open(os.path.join(ROOT, "app", "assets", "nightcarrier.ico"), "wb") as f:
        f.write(out + b"".join(data for _, data in images))


def banners(tmp, logo):
    out = os.path.join(ASSETS, "banners")
    os.makedirs(out, exist_ok=True)
    lw, lh = size_of(logo)
    for name, width, height, logo_w, scale, lines in BANNERS:
        assert " ".join(lines) == TAGLINE, lines
        logo_h = round(lh * logo_w / lw)
        line_h, gap = 16 * scale, round(height * 0.06)
        top = (height - (logo_h + gap + line_h * len(lines))) // 2
        args = ["-size", f"{width}x{height}", f"xc:{BLACK}",
                "(", logo, "-resize", f"{logo_w}x{logo_h}", ")",
                "-gravity", "north", "-geometry", f"+0+{top}", "-composite"]
        for i, line in enumerate(lines):
            assert len(line) * 8 * scale <= width, line
            stem = os.path.join(tmp, f"tag-{scale}-{i}")
            with open(stem + ".svg", "w", encoding="utf-8") as f:
                f.write(text_svg(line, scale, MINT))
            subprocess.run(["rsvg-convert", stem + ".svg", "-o", stem + ".png"], check=True)
            y = top + logo_h + gap + i * line_h
            args += [stem + ".png", "-gravity", "north", "-geometry", f"+0+{y}", "-composite"]
        magick(*args, os.path.join(out, name))


def main():
    drawn = drawn_sizes()
    master = largest("icons")
    logo = largest("logo")
    with tempfile.TemporaryDirectory() as tmp:
        favicons(tmp, drawn, master)
        window_icon(drawn, master)
        exe_icon(tmp, drawn, master)
        banners(tmp, logo)
    print(f"icon: {os.path.relpath(master, ROOT)}; drawn sizes: {sorted(drawn)}")
    print(f"logo: {os.path.relpath(logo, ROOT)}")


if __name__ == "__main__":
    sys.exit(main())
