# The itch.io page

What goes on NightCarrier's itch.io page
(<https://gsargent.itch.io/night-carrier>), kept here so it changes with the
program. `packaging/itch-publish.sh` uploads the files; the page itself is
edited on itch.io. When a release adds something worth a line, change the
description here first, then paste it in.

## Theme (Edit theme on the page)

| Setting | Value |
|---|---|
| BG | `#07050f` |
| BG 2 | `#0d0919`, alpha 100 |
| Text | `#dcd8ea` |
| Link | `#ff8af6` |
| Headers, Buttons | `#a8fad6` (the logo's mint) |
| Font | Chakra Petch, Large |
| Header font | Orbitron |
| Screenshots | Auto |
| Banner | `nightcarrier-itchio-banner.png`, centred |
| Background | `nightcarrier-itchio-background.png`, repeated horizontally, centred, fixed |

The banner carries the name and the tagline, so the description doesn't
repeat them. In the background, the tower and the sun stand clear of the
text column on a window about 1,900 pixels wide.

## Pictures

    python3 packaging/itch/make_art.py VT323-Regular.ttf

draws the banner and the background from the official logo in
`assets/logo/`. The tagline's font, VT323, is on Google Fonts (SIL Open Font
License) and isn't kept here.

The five screenshots are in `docs/screenshots/`, in this order on the page:
`c64`, `ansi`, `viewdata`, `book`, `download`. The README uses the same
files. To take them again:

    cargo build --release -p nightcarrier --features test-control
    OFFSCREEN=path/to/offscreen.sh python3 packaging/itch/make_screenshots.py target/release/nightcarrier

`OFFSCREEN` is a script that runs a command on an invisible desktop, so no
window opens on yours. The boards are made up (`make_demo.py`) and answer on
this computer only, every address ends in `.example`, and the settings are
scratch ones that use the built-in fonts, so no ROM's characters are shown.
On itch.io, add the new pictures before deleting the old ones, then count
them: one of several uploads can go missing without a message.

## Description

NightCarrier is a terminal for the bulletin board systems still running for classic home computers. Each board in your address book gets its machine, and NightCarrier shows it as that machine would: its screen size, colours, character set, control codes and keys.

### Machines

- **Commodore 64** (PETSCII), **VIC-20**, **Plus/4 / C16**, **PET** (40 or 80 columns) and the **C128**'s 80-column screen
- **Atari 8-bit** (ATASCII) and **Atari ST**
- **Apple II** (40 or 80 columns, with MouseText)
- **MSX** (40 or 80 columns)
- **CP/M** (ADM-3A / Kaypro) and **VT52**
- **ANSI / PC** (CP437) and **Amiga ANSI**
- **Viewdata / Videotex** (Prestel-style teletext pages) and **Minitel** (the French Télétel services)
- **Tandy Color Computer** (the CoCo's 32×16 screen)

The Commodore and Atari 8-bit screens are checked against the real machines' ROMs running in emulators, and the ANSI screen against tmux.

### Features

- **No ROMs needed:** every machine has a built-in font. For the original look, choose your own character ROMs (for example VICE's) in Settings.
- **Telnet, raw or SSH** per board, plus **Telnet over TLS** and **WebSocket** for boards that offer them: raw by default, as PETSCII boards expect; Telnet with binary mode, terminal type and window size; SSH with host keys checked.
- **File transfers:** XMODEM (CRC, checksum and 1K), YMODEM and YMODEM-G, Punter and Multi-Punter for the C64, ZMODEM and Kermit. Batch downloads start by themselves; drag a file onto the window to upload it.
- **Offline mail (QWK):** download a board's mail packet, read it and write replies off line, then send them on your next call.
- **Open a download in another program:** C64 files in VICE, Atari files in atari800 or Altirra, with one click (not in the Flatpak).
- **Auto-login and macros:** an entry can answer its board's prompts with your name and password, kept in the desktop keyring. Macros on Alt+1 … Alt+0.
- **Address book** with screenshot previews, your own notes, one group per machine, a filter, which boards answer, and how often you've called. Import public BBS lists (SyncTERM's, guessing each board's machine), and import or export `.ncbook` and `.ccgbbs` files.
- **Dial queue:** tick several boards and NightCarrier calls them in turn until one answers.
- **Bigger ANSI screens** up to 132×52, and SyncTERM's fonts for Synchronet boards that switch them.
- **Screen readers and comfort:** works with Orca, NVDA, Narrator and VoiceOver, with reduced motion, larger menu text and full screen (F11).
- **Character palette** and **Session Text:** click any character to send it, or read, copy and save the whole session as plain text.
- **Art viewer** for `.seq`, `.ans` (with SAUCE and iCE colours) and `.vdt` files, and **Save screen as PNG**.
- **The old feel:** a CRT look (scanlines, glow, darker edges), modem-speed emulation from 300 baud, a blinking cursor and a bell that flashes and beeps.
- **Sound:** the ANSI music some PC boards and door games send plays as they meant it, and calls can sound like a modem, with a dial tone, ringing and a handshake or a busy signal.
- **Scrollback** of the last 100,000 rows with **Find**, mouse selection, **copy** as text or as the machine's own bytes, paced **Paste to BBS**, and optional session logs.
- **Desktop notifications** in the background: a download finished, or a board sent words you chose.
- **Settings** per machine (scale up to 8×, keyboard map, font), and a theme that's dark, light or follows your desktop.
- **Updates and portable copies:** NightCarrier can check for new versions if you say yes, and can run from a USB stick with its settings beside it (Windows and Linux).

### Downloads

- **Windows** (64-bit Windows 10 and 11): unzip anywhere and run `nightcarrier.exe`; nothing else needs installing. It isn't signed, so Windows may say "Windows protected your PC": choose **More info**, then **Run anyway**. The Windows version is new, so please report any problems on GitHub.
- **macOS** (experimental, Apple Silicon and Intel): unzip and open `NightCarrier.app`. It isn't signed, so macOS blocks it the first time; `README-MACOS.txt` in the download shows how to allow it.
- **Linux tarball:** unpack it and run `sh install.sh` to add NightCarrier to your app menu (no root needed), or run `bin/nightcarrier` straight away.
- **Linux AppImage:** one file. Make it executable (`chmod +x`) and run it.
- **Linux Flatpak:** `flatpak install --user` the `.flatpak` file (its runtime comes from Flathub).
- Or install it with the **itch app**, which keeps it up to date.

The Linux builds need glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and later) and a Wayland or X11 desktop.

### Getting started

Open **Terminal → Address Book…**, pick a board and **Connect**. **Help → Keyboard** lists the current machine's keys. The manual covers the rest: <https://github.com/gsargent70/nightcarrier/blob/main/docs/manual.md>

### Free and open source

NightCarrier is free, under the Apache-2.0 licence. The source code, the full manual and the issue tracker are on GitHub: <https://github.com/gsargent70/nightcarrier>
