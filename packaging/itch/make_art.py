#!/usr/bin/env python3
"""Draws the pictures for NightCarrier's itch.io page from the official logo.

    python3 packaging/itch/make_art.py VT323-Regular.ttf [OUT_DIR]

  nightcarrier-itchio-banner.png      1920 x 620, shown at half that
  nightcarrier-itchio-background.png  2560 x 1440, centred and fixed

The tagline's font is VT323 (SIL Open Font License), from Google Fonts.
Needs rsvg-convert and Pillow. The same picture comes out every time.
"""
import io, random, re, subprocess, sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
LOGO = ROOT / "assets/logo/night carrier logo final.svg"
MINT, MAGENTA, PANEL = "#a8fad6", "#f044e6", "#0d0919"
TAGLINE = "Dial into today's retro BBSes like it's 1987."


def render(svg):
    png = subprocess.run(["rsvg-convert", "-f", "png"], input=svg.encode(),
                         stdout=subprocess.PIPE, check=True).stdout
    return Image.open(io.BytesIO(png)).convert("RGBA")


def stars(rng, w, h, count, top=0):
    out = []
    for _ in range(count):
        x, y = rng.randrange(w), top + int(rng.random() ** 1.4 * (h - top))
        size = rng.choice([2, 2, 2, 3, 4])
        colour = rng.choice(["#ffffff"] * 4 + [MINT, MAGENTA])
        out.append(f'<rect x="{x}" y="{y}" width="{size}" height="{size}" '
                   f'fill="{colour}" opacity="{rng.uniform(.2, .75):.2f}"/>')
    return "".join(out)


def skyline(rng, x, end, low, high, floor, stroke, line, lit, glow, fill):
    """Outlined buildings like the logo's, from x to end."""
    path, extras = [f"M{x} {floor}"], []
    last = None
    while x < end:
        w = min(rng.choice([70, 90, 110, 140]), end - x)
        if end - x - w < 50:
            w = end - x
        y = rng.randrange(high, low, 18)
        while last is not None and abs(y - last) < 30:
            y = rng.randrange(high, low, 18)
        path.append(f"L{x} {y} L{x + w} {y}")
        if w >= 90 and rng.random() < .45:
            mx = x + w // 2
            extras.append(f'<path d="M{mx} {y}v-34" stroke="{stroke}" stroke-width="{line}"/>'
                          f'<circle cx="{mx}" cy="{y - 36}" r="{line * 1.3}" fill="{stroke}"/>')
        for wy in range(y + 26, floor - 20, 30):
            for wx in range(x + 20, x + w - 26, 26):
                if rng.random() < lit:
                    extras.append(f'<rect x="{wx}" y="{wy}" width="13" height="13" rx="2" '
                                  f'fill="{MINT}" opacity="{rng.uniform(*glow):.2f}"/>')
        x, last = x + w, y
    path.append(f"L{end} {floor}")
    return (f'<path d="{" ".join(path)}" fill="{fill}" stroke="{stroke}" '
            f'stroke-width="{line}" stroke-linejoin="round"/>' + "".join(extras))


def banner(font):
    w, h, rng = 1920, 620, random.Random(1987)
    logo = re.search(r"<svg[^>]*>(.*)</svg>", LOGO.read_text(), re.S).group(1)
    scale = .56
    lx, ly = (w - 1731 * scale) / 2, 2
    floor = int(ly + 764 * scale)
    img = render(f'''<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}">
      <defs>
        <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#05030c"/><stop offset=".7" stop-color="#2a1245"/>
          <stop offset=".72" stop-color="{PANEL}"/><stop offset="1" stop-color="{PANEL}"/>
        </linearGradient>
        <radialGradient id="glow"><stop offset="0" stop-color="{MAGENTA}" stop-opacity=".38"/>
          <stop offset="1" stop-color="{MAGENTA}" stop-opacity="0"/></radialGradient>
      </defs>
      <rect width="{w}" height="{h}" fill="url(#sky)"/>
      {stars(rng, w, 300, 130)}
      <clipPath id="above"><rect width="{w}" height="{floor}"/></clipPath>
      <ellipse cx="{w / 2}" cy="{floor - 40}" rx="900" ry="330" fill="url(#glow)" clip-path="url(#above)"/>
      {skyline(rng, -10, int(lx) + 60, 400, 270, floor, "#a331a6", 6, .34, (.45, 1), "#07040f")}
      {skyline(rng, int(lx + 1731 * scale) - 40, w + 10, 400, 270, floor, "#a331a6", 6, .34, (.45, 1), "#07040f")}
      <path d="M0 {floor}H{w}" stroke="{MAGENTA}" stroke-width="6"/>
      <g transform="translate({lx} {ly}) scale({scale})">{logo}</g>
    </svg>''')
    draw = ImageDraw.Draw(img)
    f = ImageFont.truetype(font, 72)
    length = draw.textlength(TAGLINE, f)
    x = (w - length - 44) / 2
    draw.text((x, 518), TAGLINE, font=f, fill=MINT)
    draw.rectangle((x + length + 12, 530, x + length + 40, 578), fill=MAGENTA)
    return img


def background():
    w, h, rng = 2560, 1440, random.Random(300)
    tower = re.search(r'<g id="radio-tower".*?</g>\s*<path d="M675',
                      LOGO.read_text(), re.S).group(0).rsplit("<path", 1)[0]
    arcs = re.search(r'<path id="wave-arcs"[^>]*/>', LOGO.read_text()).group(0)
    bars = "".join(f'<rect x="1800" y="{y}" width="440" height="13"/>' for y in range(400, 860, 24))
    roof = "".join(f'<rect x="{x}" y="{y}" width="13" height="13" rx="2" fill="{MINT}" opacity=".5"/>'
                   for x, y in [(442, 662), (468, 662), (546, 692), (494, 722), (520, 722), (442, 752)])
    return render(f'''<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}">
      <defs>
        <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#05030c"/><stop offset=".35" stop-color="#140a2a"/>
          <stop offset=".62" stop-color="#36165a"/><stop offset="1" stop-color="#36165a"/>
        </linearGradient>
        <clipPath id="sun"><circle cx="2000" cy="640" r="190"/></clipPath>{arcs}
      </defs>
      <rect width="{w}" height="{h}" fill="url(#sky)"/>
      {stars(rng, w, 760, 420)}
      <g clip-path="url(#sun)" fill="{MAGENTA}" opacity=".62">{bars}</g>
      <path d="M418 {h + 20}V630H584V{h + 20}" fill="#0c0718" stroke="#6f2478" stroke-width="7" stroke-linejoin="round"/>
      {roof}
      <g transform="translate(-6 338) scale(.58)" opacity=".8">{tower}</g></g>
      {skyline(rng, -10, w + 10, 860, 700, h + 20, "#8f2c93", 7, .17, (.2, .6), "#07040f")}
    </svg>''')


def save(img, path, colours):
    img.convert("RGB").quantize(colours, dither=Image.Dither.NONE if colours < 256
                                else Image.Dither.FLOYDSTEINBERG).save(path, optimize=True)
    print(path, img.size, path.stat().st_size)


if __name__ == "__main__":
    out = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(__file__).parent
    save(banner(sys.argv[1]), out / "nightcarrier-itchio-banner.png", 256)
    save(background(), out / "nightcarrier-itchio-background.png", 256)
