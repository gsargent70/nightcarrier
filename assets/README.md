# NightCarrier logo and icons

The official NightCarrier artwork. It's original, and licensed like the rest
of the project under [Apache-2.0](../LICENSE). The lettering is drawn from
[Unscii](http://viznut.fi/unscii/)'s 8 × 16 font, which its author, Viznut,
put in the public domain.

| File | What it is |
|---|---|
| [`nightcarrier.svg`](nightcarrier.svg) | The icon: a crescent moon over a modem carrier wave and a block cursor. The source of everything else here |
| [`icons/nightcarrier-16.png` … `nightcarrier-1024.png`](icons/) | The icon at 16, 24, 32, 48, 64, 128, 256, 512 and 1024 pixels |
| [`icons/nightcarrier.ico`](icons/nightcarrier.ico) | The icon for Windows and favicons (16 to 256 pixels) |
| [`logo/nightcarrier-logo.svg`](logo/nightcarrier-logo.svg) (and `.png`) | Icon and name, for light backgrounds |
| [`logo/nightcarrier-logo-on-dark.svg`](logo/nightcarrier-logo-on-dark.svg) (and `.png`) | Icon and name, for dark backgrounds |
| [`banners/nightcarrier-cover-630x500.png`](banners/nightcarrier-cover-630x500.png) (and `.svg`) | A cover image: icon, name and tagline on the night sky (itch.io's cover size) |
| [`banners/nightcarrier-social-1280x640.png`](banners/nightcarrier-social-1280x640.png) (and `.svg`) | The same for link previews (GitHub's social preview size) |

## Colours

| | |
|---|---|
| Night sky | `#101a3c` to `#232f6b` |
| Carrier green | `#5cf07a` (`#16803a` on light backgrounds) |
| Moon | `#f3e6a6` |
| Stars and "Night" on dark | `#e8ecff` |

## Changing them

Edit only `nightcarrier.svg`. Everything else, including the window icon
`app/assets/icon-256.png`, is generated:

    python3 -I tools/assets/make_assets.py

It needs `rsvg-convert` (librsvg).
