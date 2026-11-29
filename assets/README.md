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
| [`favicons/`](favicons/) | Website favicons, with the Start-menu tiles Windows uses for pinned sites (see below) |

## Website favicons

Copy everything in `favicons/` to the root of the website and put this in
each page's `<head>`:

```html
<link rel="icon" href="/favicon.ico" sizes="16x16 32x32 48x48">
<link rel="icon" type="image/png" sizes="32x32" href="/favicon-32x32.png">
<link rel="icon" type="image/png" sizes="16x16" href="/favicon-16x16.png">
<link rel="icon" type="image/png" sizes="192x192" href="/favicon-192x192.png">
<meta name="msapplication-TileColor" content="#101a3c">
<meta name="msapplication-TileImage" content="/mstile-144x144.png">
<meta name="msapplication-config" content="/browserconfig.xml">
```

- `favicon.ico` holds 16, 32 and 48 pixel images in the classic format that
  every Windows version and browser reads (48 is the size Windows uses for
  desktop shortcuts to the site).
- `favicon-16x16.png` to `favicon-192x192.png` are for modern browsers.
- The `mstile-*.png` files and `browserconfig.xml` are the Windows Start
  tiles for a pinned site, at Microsoft's recommended image sizes, on the
  night-sky tile colour `#101a3c`.

## Colours

| | |
|---|---|
| Night sky | `#101a3c` to `#232f6b` |
| Carrier green | `#5cf07a` (`#16803a` on light backgrounds) |
| Moon | `#f3e6a6` |
| Stars and "Night" on dark | `#e8ecff` |

## Changing them

Regenerate the favicons after changing the icon:

    python3 -I tools/assets/make_assets.py                        # from nightcarrier.svg
    python3 -I tools/assets/make_assets.py --from icons/my-icon.png  # or from a square PNG, 512 px or more

`python3 -I tools/assets/make_assets.py artwork` rebuilds the original
placeholder icons, logos and banners, and the window icon
`app/assets/icon-256.png`, from `nightcarrier.svg`. It overwrites the files
in `icons/`, `logo/` and `banners/`.

The script needs `rsvg-convert` (librsvg) and ImageMagick.
