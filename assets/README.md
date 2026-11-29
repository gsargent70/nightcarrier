# NightCarrier logo and icons

The official NightCarrier artwork, licensed like the rest of the project
under [Apache-2.0](../LICENSE).

| Folder | What's in it |
|---|---|
| [`icons/`](icons/) | The icon: a radio tower over a city skyline and a striped sunset. PNGs at 16, 32, 48, 64, 128, 256, 512 and 1024 pixels, and the full-size original (`night carrier icon final.png`) |
| [`logo/`](logo/) | The logo with the name, as PNG (normal and 2×) and SVG. The SVG's lettering uses the Noto Sans font, so use a PNG where that font may not be installed |
| [`banners/`](banners/) | The logo over the tagline on black: a 630 × 500 cover (itch.io's cover size) and a 1280 × 640 social preview (GitHub's) |
| [`favicons/`](favicons/) | Website favicons, with the Start-menu tiles Windows uses for pinned sites (see below) |

The program uses the same icon: on its window (`app/assets/icon-256.png`),
and in the app menu at each size, installed by the packaging scripts from
`icons/`.

## Colours

| | |
|---|---|
| Black | `#010101` |
| Mint | `#a8fad6` |
| Magenta | `#f044e6` |

## Website favicons

Copy everything in `favicons/` to the root of the website and put this in
each page's `<head>`:

```html
<link rel="icon" href="/favicon.ico" sizes="16x16 32x32 48x48">
<link rel="icon" type="image/png" sizes="32x32" href="/favicon-32x32.png">
<link rel="icon" type="image/png" sizes="16x16" href="/favicon-16x16.png">
<link rel="icon" type="image/png" sizes="192x192" href="/favicon-192x192.png">
<meta name="msapplication-TileColor" content="#010101">
<meta name="msapplication-TileImage" content="/mstile-144x144.png">
<meta name="msapplication-config" content="/browserconfig.xml">
```

- `favicon.ico` holds the 16, 32 and 48 pixel icons in the classic format
  that every Windows version and browser reads (48 is the size Windows uses
  for desktop shortcuts to the site).
- `favicon-16x16.png` to `favicon-192x192.png` are for modern browsers.
- The `mstile-*.png` files and `browserconfig.xml` are the Windows Start
  tiles for a pinned site, at Microsoft's recommended image sizes, on black.

## Changing the artwork

Replace the files in `icons/` and `logo/` (keep the `NxN.png` endings on the
icon sizes), then regenerate the favicons, the window icon and the banners:

    python3 -I tools/assets/make_assets.py

It uses each icon size as drawn where there is one, scales the rest from the
largest icon, and builds the banners from the largest logo PNG. The
tagline's lettering is Unscii's 8 × 16 font (public domain). It needs
ImageMagick and `rsvg-convert` (librsvg).
