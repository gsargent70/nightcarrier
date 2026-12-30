<h1 align="center">
  <img src="assets/logo/night%20carrier%20logo%20final.png" alt="NightCarrier" width="520">
</h1>

A terminal for the BBSes of classic home computers, for Linux and Windows.
Each address-book entry picks its machine, and NightCarrier shows the board
as that machine would: its screen size, colours, character set, control
codes and keys.

![A Commodore 64 board in NightCarrier](docs/screenshots/c64.png)

## Machines

- **Commodore 64** (PETSCII), **VIC-20**, **Plus/4 / C16**, **PET** (40 or 80
  columns) and the **C128**'s 80-column screen
- **Atari 8-bit** (ATASCII)
- **Apple II** (40 or 80 columns, inverse and MouseText)
- **VT52** and **CP/M** (ADM-3A / Kaypro codes), 80×24
- **Atari ST** (VT52 with the ST's colours and character set) and **MSX**
  (40 or 80 columns)
- **ANSI / PC** (CP437) and **Amiga ANSI**
- **Viewdata / Videotex** (Prestel-style teletext pages) and **Minitel**
  (the French Télétel services)
- **Tandy Color Computer** (the CoCo's 32×16 screen)

The Commodore and Atari screens are checked against the machines' real ROMs
running in emulators; the ANSI screen against tmux.

| ANSI / PC | Viewdata |
|---|---|
| ![An ANSI menu](docs/screenshots/ansi.png) | ![A Viewdata page](docs/screenshots/viewdata.png) |

## Features

- **No ROMs needed:** every machine has a built-in font. Your own character
  ROMs (for example VICE's) or font files can be chosen in Settings for the
  original look.
- **File transfers:** XMODEM (CRC, checksum and 1K), YMODEM and YMODEM-G,
  Punter and Multi-Punter for the C64, ZMODEM and Kermit; ZMODEM, Kermit
  and Multi-Punter downloads start by themselves.
- **Address book** with screenshot previews, one group per machine, a
  filter, and import/export of one entry, a machine's group or the whole
  book (NightCarrier's `.ncbook` files, or `.ccgbbs` for C64 entries).
- **Raw, Telnet or SSH** per entry: raw by default, as PETSCII boards
  expect; Telnet with binary mode, terminal type and window size; SSH for
  boards that offer it, with host-key checks and a password that's never
  saved.
- **Auto-login and macros:** an entry can log you in, with the password
  kept in the desktop keyring; Alt+1 … Alt+0 type your own texts; desktop
  notifications for finished downloads and words you choose.
- **Board status and BBS lists:** check which boards answer, see when you
  last called each, and import boards from SyncTERM-format lists such as
  the Telnet BBS Guide's.
- **Scrollback** of the last 100,000 rows, mouse selection, **copy** as text
  or as the machine's own bytes, and paced **Paste to BBS**.
- **Settings** per machine (scale, keyboard map, font), System, Dark and Light
  themes.

![The address book](docs/screenshots/book.png)

![A ZMODEM download, with the CRT look on](docs/screenshots/download.png)

## Install

### Download (x86_64 Linux)

Each release on the GitHub **Releases** page has an AppImage, a Flatpak and
a tarball, with `SHA256SUMS`. Both need glibc 2.35 or newer (Ubuntu 22.04, Debian 12,
Fedora 36 and later) and a Wayland or X11 desktop. No ROMs or Rust are
needed.

**AppImage** (`nightcarrier-<version>-x86_64.AppImage`): one file, nothing
to install.

```sh
chmod +x nightcarrier-*-x86_64.AppImage
./nightcarrier-*-x86_64.AppImage
```

It needs FUSE, which most desktops have; without it, run it with
`--appimage-extract-and-run`. To add it to your app menu, use a tool such
as Gear Lever or AppImageLauncher, or install the tarball instead.

**Flatpak** (`nightcarrier-<version>-x86_64.flatpak`): installs into
Flatpak, sandboxed, with an app-menu entry; Flatpak fetches the freedesktop
runtime from Flathub the first time.

```sh
flatpak install --user nightcarrier-*-x86_64.flatpak
flatpak run io.github.gsargent70.NightCarrier
```

In the Flatpak, ROMs and fonts are chosen in Settings (NightCarrier can't
look in your home folder for them), and downloads go to your Downloads
folder.

**Tarball** (`nightcarrier-<version>-x86_64-linux.tar.gz`): installs for
your user, with an app-menu entry and icon.

```sh
tar -xzf nightcarrier-*-x86_64-linux.tar.gz
cd nightcarrier-*-x86_64-linux
./bin/nightcarrier          # run it straight away, or
sh install.sh               # install it for your user (no root); sh uninstall.sh removes it
```

### Download (Windows)

Each release also has `nightcarrier-<version>-x86_64-windows.zip`, for 64-bit
Windows 10 and 11. Unzip it anywhere and run `nightcarrier.exe`; nothing is
installed. Settings and the address book are kept in
`%APPDATA%\NightCarrier`. To carry it on a USB stick instead, make an
empty file named `portable` beside `nightcarrier.exe`: everything then
stays in a `data` folder beside it (see the manual's *Portable copy*).

The program isn't signed, so the first time Windows may say "Windows
protected your PC": choose **More info**, then **Run anyway**.

### Download (macOS, experimental)

Each release also has `nightcarrier-<version>-universal-macos.zip`, for
macOS 11 or newer on Apple Silicon and Intel Macs. Unzip it and open
`NightCarrier.app`. It isn't signed with an Apple Developer ID, so the first
time, allow it in **System Settings → Privacy & Security → Open Anyway**
(`README-MACOS.txt` in the zip explains). The Alt shortcuts use the Option
key. Settings and the address book are kept in
`~/Library/Application Support/NightCarrier`.

### From source

```sh
sh packaging/install.sh      # build and install for your user (no root)
sh packaging/uninstall.sh    # remove it again
```

The installer builds a release binary and puts it in `~/.local/bin`. It adds
**NightCarrier** to your app launcher, with its icon, and copies the docs to
`~/.local/share/doc/nightcarrier`. It also reports whether a C64 character ROM was
found or the built-in font will be used. `PREFIX` and `XDG_DATA_HOME` change
where things go. Neither script touches your settings and address book in
`~/.config/nightcarrier`.

To update, `git pull` and run the installer again.

## Using it

Start NightCarrier from your app menu (or run `nightcarrier`), open
**Terminal → Address Book…**, pick a board and **Connect**. From a shell,
`nightcarrier host:port` connects straight away, and
`nightcarrier telnet://host:port` uses Telnet and
`nightcarrier ssh://user@host:port` uses SSH. **Help → Keyboard** lists the
current machine's keys.

The [manual](docs/manual.md) covers everything else: each machine's keys
and fonts, transfers, copying and pasting, the address book and Settings.
The machine notes describe each screen in detail:
[Commodore](docs/commodore-variants.md), [Atari](docs/atari-atascii-spec.md),
[Apple II](docs/apple2-spec.md), [VT52, CP/M, Atari ST and MSX](docs/vt52-spec.md),
[ANSI / PC](docs/ansi-bbs-spec.md), [Amiga](docs/amiga-ansi-spec.md),
[Viewdata](docs/viewdata-spec.md), [Minitel](docs/minitel-spec.md),
[Color Computer](docs/coco-spec.md).

## Building and developing


The quick way is `./run.sh`. It builds the release binary if needed and uses
the mise-installed Rust 1.90 when present.

```sh
./run.sh                    # start NightCarrier
./run.sh host:port          # connect straight to a BBS (raw)
./run.sh telnet://host:port # … using Telnet
./run.sh ssh://user@host    # … using SSH (port 22 unless given)
./run.sh file.seq           # replay a PETSCII .seq file
./run.sh peer send FILE --punter   # local test BBS (see File transfers)
```

Or with cargo directly:

```sh
cargo build --release -p nightcarrier
./target/release/nightcarrier                 # banner; Terminal → Address Book…
./target/release/nightcarrier host:port       # connect directly
./target/release/nightcarrier file.seq        # replay a PETSCII .seq file
cargo run -p nightcarrier-c64 --example seq2txt -- file.seq   # .seq → text
cargo run -p nightcarrier-transfer --example transfer_peer -- send FILE [--1k|--punter] [--telnet] [PORT]
cargo run -p nightcarrier-transfer --example transfer_peer -- recv OUTFILE [--punter] [--telnet] [PORT]
cargo test --workspace
```

MSRV is Rust 1.90; eframe is held at 0.33 for that reason.

### Workspace


| Crate | Purpose | Deps |
|---|---|---|
| `crates/core` (`nightcarrier-core`) | `Screen` scrollback model, `Cell`/`Row`, `Machine` trait, physical `KeyEvent`, `BitmapFont` | none |
| `crates/c64` (`nightcarrier-c64`) | C64 profile: PETSCII interpreter, Colodore palette, Positional/Hybrid keymaps, PETSCII/text export, char-ROM loading | core |
| `crates/ansi` (`nightcarrier-ansi`) | ANSI-BBS / PC profile: CP437, VGA palette, ANSI escape parser with cursor reports, keymap, ANSI/text export, PSF console-font loading (`docs/ansi-bbs-spec.md`); and the Amiga ANSI profile: Latin-1, 8 pens, Topaz from a Kickstart ROM (`docs/amiga-ansi-spec.md`) | core, flate2 |
| `crates/atari` (`nightcarrier-atari`) | Atari 8-bit profile: ATASCII screen-editor interpreter, computed 256-colour palette, keymap, ATASCII/text export, font loading (`docs/atari-atascii-spec.md`) | core |
| `crates/vt52` (`nightcarrier-vt52`) | VT52, CP/M (ADM-3A / Kaypro), Atari ST and MSX profiles: one interpreter with flavours, keymaps, text export, TOS and MSX BIOS font loading (`docs/vt52-spec.md`) | core |
| `crates/apple2` (`nightcarrier-apple2`) | Apple II profile (40 and 80 columns): IIe / IIc firmware text output with inverse and MouseText, keymap, text export, video-ROM loading (`docs/apple2-spec.md`) | core |
| `crates/viewdata` (`nightcarrier-viewdata`) | Viewdata / Videotex profile: teletext pages, mosaics, double height, the built-in SAA5050 font (`docs/viewdata-spec.md`) | core |
| `crates/minitel` (`nightcarrier-minitel`) | Minitel profile: French Télétel pages, zones and four sizes of text, commands and answers, the built-in font (`docs/minitel-spec.md`) | core, viewdata (letters and mosaics) |
| `crates/coco` (`nightcarrier-coco`) | Tandy Color Computer profile: 32×16 text and block graphics, keymap, the built-in font (`docs/coco-spec.md`) | core, apple2 (letters) |
| `crates/transfer` (`nightcarrier-transfer`) | Sans-IO XMODEM (CRC/checksum/1K), YMODEM / YMODEM-G, Punter, Multi-Punter, ZMODEM (batch receive, send) and Kermit | none |
| `crates/sound` (`nightcarrier-sound`) | Sounds worked out as samples, and their mixer; no sound device | none |
| `crates/telnet` (`nightcarrier-telnet`) | Sans-IO Telnet client codec: IAC escaping, option negotiation (BINARY, SGA, ECHO, TTYPE, NAWS) | none |
| `crates/book` (`nightcarrier-book`) | Address book (`.ccgbbs`-compatible, and `.ncbook` files of many entries), config | serde, base64 |
| `crates/fuzz` (`nightcarrier-fuzz`) | Fuzzer for everything that reads BBS data or files (`docs/fuzzing.md`) | all of the above |
| `app` (`nightcarrier`) | egui/eframe GUI: raw TCP and SSH sessions, terminal view, address book, replay | eframe, russh (SSH, with ring), tokio |

### Adding a machine

1. Create `crates/<machine>` implementing `nightcarrier_core::Machine`. That means a
   byte interpreter, keymap, palette, font and export.
2. Register it in `app/src/machines.rs` (`AVAILABLE`, `new_machine`,
   `load_font`) and give it a font path in `Config::font_path`.
3. Address-book entries select it with `"machine": "<id>"`.

Every change runs `cargo fmt`, `cargo clippy` and the tests on GitHub,
including a short [fuzzing](docs/fuzzing.md) run. The machine screens are
checked against real ROMs in emulators: see
[testing with VICE](docs/testing-with-vice.md) and
[testing with atari800](docs/testing-with-atari800.md).

## What's done and what's coming

See [docs/FEATURES.md](docs/FEATURES.md) for every feature, built or
planned, and [CHANGELOG.md](CHANGELOG.md) for what changed in each release.
Things that still need checking by hand are in
[docs/HAND-TESTING.md](docs/HAND-TESTING.md).

## Credits

- Built-in fonts: [Unscii](http://viznut.fi/unscii/) by Viznut (public
  domain) and [Bedstead](https://bjh21.me.uk/bedstead/) by Ben Harris and
  others (CC0), with a few glyphs of NightCarrier's own.
- Colours: the Colodore palette by Philip "Pepto" Timmermann for the
  Commodores, and the PET, TED and VDC palettes from the
  [VICE](https://vice-emu.sourceforge.io/) emulator project.
- The interface is built with [egui](https://github.com/emilk/egui).
- Machine behaviour was checked against the real ROMs in VICE and atari800,
  and transfers against CCGMS 2017 and lrzsz.

## License

Apache-2.0: see [LICENSE](LICENSE).
