# Changelog

All notable changes to NightCarrier. Versions follow
[Semantic Versioning](https://semver.org/).

## Unreleased

- **Minitel:** a new machine for the French videotex services that are
  running again. 40×25 pages with colours, mosaics, accents and text in
  four sizes; the named keys (Envoi, Suite, Retour, Sommaire, Guide…) are
  on Enter, Page Down, Page Up, Home, F1 and their neighbours. New address
  books start with MiniPAVI, the way in to most of the services; to add it
  yourself: `go.minipavi.fr`, port 516, raw. `wss://` services work too.
- **Tandy Color Computer (CoCo):** a new machine with the CoCo 1 and 2's
  32×16 green screen, block graphics and keys. Lower case shows as inverse
  capitals, or as real lower case if the entry's character set says so.
  New address books start with COCONet, a board that lays itself out for
  this screen; to add it yourself: `coconet.ddns.net`, port 6809, Telnet.
- **Offline mail knows its board:** a packet you download belongs to the
  address-book entry you called, so when a board asks for an upload you're
  offered only the replies meant for it. The mail window shows the entry,
  lets you choose another, and **Call** calls it. Mail you already have
  finds its board the first time you send replies.
- **Open `.qwk` files directly:** double-click a mail packet in your file
  manager, or `nightcarrier BOARD.QWK`.
- **Fixed:** with NightCarrier open twice, one copy could lose replies
  written in the other.
- **Fixed:** with NightCarrier open twice, one copy could undo what you did
  to the address book or settings in the other. Each now saves only its
  own changes.
- **Fixed:** closing Offline Mail or quitting in the middle of a message
  threw it away. It's now there when you come back.
- **Fixed:** a download that couldn't be saved (a full disk, a name too
  long) was lost. NightCarrier keeps it and asks where to put it. Names
  Windows doesn't allow, such as `WHAT?.PRG`, are saved as `WHAT_.PRG`
  there.
- **Fixed:** deleting an address-book entry also deleted its password from
  the keyring when another entry for the same board still used it.
  Changing an entry's user name to one another entry has no longer replaces
  that one's password.
- **Fixed:** double-click took the whole line instead of a word on PC,
  Amiga, Atari, Viewdata and Minitel screens.
- **Fixed:** Session Text could begin with lines of the session or art file
  before.
- **Fixed:** with one board in the address book twice, notes and the preview
  offer during a call went to the first entry instead of the one called.
- **Fixed:** on PC screens, lines scrolled or inserted into view now take
  the current background colour; they left black stripes in coloured pages.
- **Fixed:** underlining on the CP/M (Kaypro) screen showed only in saved
  pictures.
- **Fixed:** the delete code a board sends to an MSX now rubs out the
  character to the left; it did nothing.
- **Fixed:** on a Mac, Cmd+C and Cmd+V sent control codes to the board. They
  copy and paste.
- **Fixed:** mail replies the board refused over Kermit were marked as
  sent. They stay under To Send.
- **Fixed:** a board that stopped reading what NightCarrier sent froze the
  window, and Alt+H with it. A board that sends faster than NightCarrier
  can show, or one enormous WebSocket message, could fill the computer's
  memory.
- **Fixed:** YMODEM-G uploads failed on slow lines when the last of the
  file took more than about 12 seconds to leave.
- **Fixed:** a Kermit or Multi-Punter download could start while a paste
  was still being typed, which then typed into it.
- **Fixed:** a copy started from inside another AppImage (a file manager or
  editor, say) took that program's file for its own, and an update could
  have replaced it.
- **Fixed:** a mail packet with tens of thousands of conferences could hold
  the window up for a long time.
- **Fixed:** a power cut just after a save could leave the settings file
  empty.

## 1.6.0 — 2026-12-29

- **Fixed on Windows:** NightCarrier didn't start on a PC without
  Microsoft's Visual C++ runtime ("VCRUNTIME140.dll was not found"). Every
  Windows version before this one has the fault; if yours doesn't start,
  download this one. It needs nothing installed.
- **Fixed on Windows:** a window closed maximised comes back filling the
  screen, not at its old size.
- **Offline mail (QWK):** download a board's mail packet and read it off
  line in **Terminal → Offline Mail** (Alt+O): mail to you first, then
  each conference with what's new, and the board's bulletins. For a
  minute after the download the status bar offers **Read Mail in
  BOARD.QWK**. Packets are kept, so older mail stays. ZIP packets only.
  **Reply** and **New Message** write answers that wait under **To Send**;
  when the board asks for a ZMODEM upload NightCarrier offers to send
  them, and other protocols work from the mail window.
- **Kermit transfers:** start a board's Kermit download and NightCarrier
  receives it by itself, into your Downloads folder; **Transfer → Kermit
  Send…** uploads one file or several. Long packets are used when the
  board can, and 7-bit lines work. Checked against C-Kermit and G-Kermit,
  both ways. Settings → Transfers can turn the automatic start off.
- **Open a download in another program:** when a download finishes and
  you have a program for it, the status bar offers it for a minute, such
  as **Open GAME.D64 in VICE**, and **Transfer → Open Downloaded File**
  lists the files from the last download. C64 programs and disks open in
  VICE, C64 archives in Sector64, Atari programs and disks in atari800 or
  Altirra; Settings → Transfers lets you choose others. Nothing opens
  without a click. Not in the Flatpak, which can't start other programs.

## 1.5.0 — 2026-12-26

- **ANSI music:** the tunes some PC boards and door games send now play,
  instead of showing as letters on the screen. **♪ Stop music** in the
  status bar ends a tune, and Settings → Sound can turn them off.
- **Modem sounds:** Settings → Sound → **Sound like a modem** gives
  calls a dial tone, ringing and a handshake, or a busy signal. Off until
  you turn it on, and the call never waits for it.
- **The bell beeps:** when a board rings the bell, you hear a short beep
  as well as seeing the flash. Settings has a new **Sound** section with
  the volume and a switch for the beep. If you had turned the bell off,
  it stays off.
- **A mistake in the settings file no longer costs your address book:**
  NightCarrier used to start afresh if one value in `config.json` was
  wrong, and then save over it. Now it uses everything it can read, tells
  you what it couldn't, and keeps your file beside the new one.
- **Windows:** Alt+Enter switches full screen on and off, as F11 does.
- **Command line:** `nightcarrier --version` and `nightcarrier --help`
  print and end without opening a window, and a mistyped option is
  refused instead of being taken for a file.

## 1.4.0 — 2026-12-19

- **Portable copy:** an empty file named `portable` beside the program
  keeps settings, the address book and ROMs in a `data` folder beside
  it, for carrying NightCarrier on a USB stick. Passwords stay on each
  computer.

- **Session text:** **View → Session Text** (Alt+E) opens the whole
  session as plain text in its own window beside the terminal, to
  select, copy or save as a text file.

- **Character palette:** **View → Character Palette** (Alt+G) shows
  every character the machine can show, in its own font. Click one to
  send it, or point at it to see which key types it.

- **Screen readers:** NightCarrier now works with Orca, NVDA, Narrator
  and VoiceOver. What a board sends is read aloud as it arrives, **View →
  Read Screen Aloud** (Alt+L) reads the whole screen, and every button
  and field has a name.

- **Reduced motion:** when your desktop asks for less motion, or you
  choose Settings → Display → Motion → Reduce, flashing text and the
  cursor stay steady, windows don't animate, and the bell shows a bell
  in the status bar instead of flashing the screen.

- **System theme:** Settings → Display → Theme can follow your desktop's
  light or dark setting, and changes with it straight away. New
  installations start on it; a theme you already chose stays.

- **SyncTERM fonts:** Synchronet boards that switch fonts by escape
  sequence (Commodore 64 and 128, Atari, Amiga Topaz, Prestel, Atari ST)
  or send their own now show them, and NightCarrier answers as CTerm
  does when a board asks what it supports. Boards' title and palette
  strings no longer print as stray text.
- **Fixed:** choosing a different font in Settings now shows straight
  away; the old drawing used to stay until NightCarrier was restarted.

- **Bigger ANSI screens:** an ANSI / PC entry can choose a screen size in
  its editor: 80×30, 80×43, 80×50, 80×60, 132×25, 132×37 or 132×52 as
  well as the usual 80×25. Boards are told the size when they ask, so
  Synchronet and Mystic menus fill the screen.

- **WebSocket** addresses, for boards that can only be reached through
  the web port their browser terminal uses: choose the WebSocket
  protocol, or call `wss://host:port/` (or `ws://`) from the command
  line. `wss://` uses the same certificate questions as Telnet over TLS.

- **Telnet over TLS:** a new protocol for boards that offer an encrypted
  Telnet line, usually on port 992 (also `nightcarrier telnets://host`).
  Boards that make their own certificate are asked about once, as SSH
  host keys are, and remembered.

- When you hang up on an address-book board that has no preview yet,
  NightCarrier offers the screen you're looking at as its preview, once
  per board.
- **Online** in the status bar times the current call, and each board's
  details in the address book count your calls to it and the time spent
  (**Calls**: "7 calls, 3 hours 5 minutes in all").
- The status bar no longer runs its items into each other in a small
  window or at a large text size: the message on the left is cut short
  (hover for all of it) and the least useful items on the right are left
  out when there's no room.
- A new address book now has a board to try for each of the main
  machines, besides the four C64 boards: Vertrauen (ANSI / PC), Atari
  BBS Gateway (Atari 8-bit), Digital Highway (Amiga), Captain's
  Quarters BBS (Apple II), DarkForce! BBS (Atari ST) and Telstar
  (Viewdata). Existing address books don't change.
- **Import BBS list** guesses far more boards' machines. With the Telnet
  BBS Guide's full listing beside its `syncterm.lst` (both come in the
  same zip), it goes by the software each board runs: of the December
  2026 list's 1,169 boards, 84 now come in as Commodore 64, 39 as Amiga,
  14 as Atari 8-bit, 9 as Apple II and a few as Atari ST and VIC-20,
  where before every one came in as ANSI.
- A call that gets no answer gives up after 30 seconds instead of two
  minutes. **Settings → Calls → Give up after** changes it (5 seconds to 5
  minutes). Over SSH it also covers a board that takes the call but never
  starts SSH.
- **Check for Updates** (Help menu): asks GitHub and itch.io for the newest
  version and shows its notes and where to get it. On the first run
  NightCarrier asks whether to check by itself (weekly, or set daily,
  monthly or at each start); it never checks until you say so, and never
  interrupts a call.
- **Download and Install** in Check for Updates, for the Linux release
  folder, the AppImage, the Windows folder and the Mac app: it checks the download's
  signature, and the new version takes the old one's place when
  NightCarrier quits (**Restart Now** does it at once). Release files now
  come with minisign signatures (`.minisig`).
- **Transfer → Open Download Folder**, and an **Open** button beside the
  download and log folders in Settings, show them in your file manager.
  After a batch download (ZMODEM, YMODEM, Multi-Punter), the "Download
  finished" notice says where the files went.
- The dial queue no longer calls a board again when it sent you a file
  and hung up within 10 seconds (that's an answer, not a busy board), and
  a desktop notification now says when no board answered.
- In the Light theme, the address book's "Answers" and "No answer" text,
  and warning and error messages, are darker and easier to read.
- Five hints showed a box instead of an arrow (such as "Terminal →
  Settings → Macros"); they use ">" now, as the menus' own fonts lack the
  arrow.

- Right-clicking an art file (`.ans`, `.seq`, `.vdt`, `.ata` and their
  kin) in the file manager now offers **Open with NightCarrier**: the
  packages register the art file types.
- **Esc** closes the Find bar (it used to send Esc to the board).
- Cancelling an SSH login, or not trusting a host key, hangs up quietly
  instead of showing the "couldn't connect" notice.
- The address book fits a small window (800 × 600).
- Settings no longer grows wider than the screen when the download folder
  is deep: it shows the folder's last part, and the full path on hover.
- **Dial queue** (Terminal → Dial queue…, or under the address book's
  list): tick several boards and NightCarrier calls them in turn until one
  answers, counting "all nodes busy" hang-ups as no answer, for as many
  rounds as you choose. **Keep trying** on the failed-call notice redials
  one board the same way.
- **My notes** on each address-book entry, for your handle, login hints and
  favourite doors: shown in the details and the list, searched by the
  filter, and open beside the terminal during a call (Terminal → Board
  notes…, or Notes in the status bar).
- **Full screen** with F11 (or View → Full screen), hiding the menu and
  status bars.
- When a call doesn't get through, a notice says why in plain words (the
  address wasn't found, the board didn't answer, or it isn't taking calls
  on that port) with **Try again** and **Address Book**.
- New shortcuts: **Alt+D** opens the address book, **Alt+H** hangs up (or
  stops a call that's still connecting).
- **Help → Manual** opens the manual.
- A new look in the logo's colours: night-blue panels, magenta selections
  and a mint button for the main action on each screen.
- Settings → Display → **Text size** (Normal, Large, Larger) for menus and
  windows, and **Reset appearance**, which puts the look back without
  touching the address book, folders, transfers, macros or fonts.
- The terminal sits in the middle of the window when it's narrower.
- Settings is as tall as the window, with a visible scroll bar, so the
  Paste, Macros, Notifications and Session logs sections are easy to find.
- Address book: **Check all**, **Import file…**, **Export…** and **Import
  BBS list…** say what they do; Quick connect's **Connect** waits for a
  host name and port.
- Ctrl+Minus and Ctrl+Plus no longer shrink or grow the whole window
  while they're also sent to the board.
- The welcome screen lists the first keys to know, without the stray line
  above it.

## 1.0.3 — 2026-12-01

- An experimental macOS build with each release (a universal app for Apple
  Silicon and Intel Macs, unsigned). Settings live in
  `~/Library/Application Support/NightCarrier`.
- A Flatpak bundle with each release (`flatpak install --user …`).
- A CRT look in Settings: scanlines, phosphor glow and darker edges.
- Art viewer: **Terminal → Open art file…** (or Open with NightCarrier, or
  the command line) shows `.seq`, `.ans` and `.vdt` art on the right
  machine at once, with ANSI art's SAUCE title, author, group and date, and
  its iCE colours.
- **Edit → Save screen as PNG…**: the screen as a picture, in the
  machine's own colours and font.
- Modem-speed emulation (300–19200 baud) in Settings, for the original
  feel.
- 5× and 8× display scales.
- VT52 family: reverse video now shows (Kaypro and Atari ST).
- New machines: **MSX (40 columns)** and **MSX (80 columns)**, with the
  international MSX character set and your BIOS ROM's font or a built-in
  one.
- New machine: **Atari ST**, the ST's VT52 with its colours and character
  set, using your TOS ROM's font or a built-in one.
- Two new machines: **VT52**, and **CP/M (ADM-3A / Kaypro)** for CP/M
  boards, both 80×24.
- YMODEM and YMODEM-G: batch downloads into the Downloads folder, and
  batch uploads (Transfer → Ymodem Send…).
- A transfer that finishes just as the board hangs up now reports what it
  did, instead of "transfer aborted".
- Auto-login: an address-book entry can wait for its board's prompts and
  send your user name and password, with the password kept in the desktop
  keyring (never in NightCarrier's files).
- Macros on Alt+1 … Alt+0.
- Desktop notifications while NightCarrier is in the background: when a
  download finishes, or a board sends words you choose.
- Linux: the terminal keeps reading the connection while its window is
  covered. On NVIDIA with Wayland it used to stop until the window was
  visible again, which could stall a transfer.
- Multi-Punter for C64 boards: batch downloads start by themselves and
  save every file in the Downloads folder; **Multi-Punter Send…** uploads
  several files at once.
- Find in the scrollback: **Edit → Find…** (Alt+F) searches everything
  kept, newest first, and selects each match.
- Session logs: turn them on in Settings to save everything each board
  sends to a file, ready to replay.
- Drag a file onto the window to upload it (Windows and X11; not yet under
  Wayland).
- The bell flashes the screen, and asks for attention when NightCarrier is
  in the background. It can be turned off in Settings.
- The cursor blinks (it can be turned off in Settings).
- The window opens at the size it had last time.
- Address-book files for every machine: **Export** can now save one entry,
  all the entries for a machine (such as all your Amiga boards) or the whole
  address book to a NightCarrier address book (`.ncbook`), and **Import**
  reads those as well as `.ccgbbs` entries. Imports leave out boards that
  are already in the address book.
- Apple II: two new machines, **Apple II (40 columns)** and **Apple II (80
  columns)**, for GBBS, Warp Six and ProLine boards. High-bit text, inverse
  video and MouseText show as on a IIe or IIc, with a built-in font or the
  Apple's own video ROM.
- SSH connections: choose **SSH** as an entry's protocol (or use
  `ssh://user@host:port`). The board's host key is checked (trusted on first
  use, with a warning if it changes); the password is asked for when needed
  and never saved. Imported BBS lists now include their SSH boards.

- Board status in the address book: **Check** shows which boards answer,
  with a green or red dot by each name, and each entry shows when you last
  called it.
- Import public BBS lists into the address book: **Import list…** reads a
  SyncTERM dialing directory (`syncterm.lst`), such as the one in the Telnet
  BBS Guide's monthly download, and lets you tick boards and choose each
  one's machine.

## 1.0.2 — 2026-11-30

- A Windows version: a zip with `nightcarrier.exe` for 64-bit Windows 10
  and 11. Settings, the address book and your own ROMs live in
  `%APPDATA%\NightCarrier`.
- An AppImage: one file that runs on most x86_64 Linux systems, attached to
  each release next to the tarball.

## 1.0.1 — 2026-11-29

- A new icon and logo: a radio tower over a city skyline at sunset. The
  window and the app menu use the new icon (at every size from 16 to 512
  pixels), replacing the moon and carrier wave.
- The official artwork is in `assets/`, with cover and social banners and
  website favicons with Windows tiles.

## 1.0.0 — 2026-11-29

The first public release.

### Machines

- **Commodore 64** (PETSCII): 40×25, the Colodore palette, scrollback with
  a separator at each clear-screen, Positional and Hybrid keyboard maps.
- **Commodore VIC-20** (22×23), **Plus/4 / C16** (121 colours, flashing, ESC
  sequences), **PET** (40 or 80 columns, green, white or amber) and
  **C128** 80-column (RGBI colours, underline, flashing), each checked
  against its real ROMs in VICE.
- **Atari 8-bit** (ATASCII): the screen editor's logical lines, tabs and
  insert/delete, checked against the Atari OS in atari800.
- **ANSI / PC** (CP437): colours, iCE colours, cursor reports, scroll
  regions, checked against tmux.
- **Amiga ANSI**: Latin-1, 8 pens, real bold, italic and underline, Topaz
  from your Kickstart ROM, and an IBM PC character option.
- **Viewdata / Videotex**: 40×24 teletext pages, mosaics, double height,
  hold, flash and Reveal.

### Connecting and transfers

- Raw TCP by default, opt-in Telnet (binary mode, terminal type, window
  size).
- XMODEM (CRC, checksum, 1K), Punter (C64) and ZMODEM (batch downloads that
  start by themselves, uploads), checked against CCGMS 2017 in VICE and
  against lrzsz.
- Received files up to 256 MiB; ZMODEM file names are made safe.

### The terminal

- Address book in the `.ccgbbs` format, with screenshot previews, groups
  per machine, a filter and import/export.
- Mouse selection; copy as text or as the machine's own bytes; save as a
  file; paced Paste to BBS.
- Built-in fonts for every machine (from Unscii and Bedstead), so no ROMs
  are needed; your own ROMs and fonts can be chosen in Settings.
- Settings per machine (scale, keyboard, font), Dark and Light themes, a
  fixed-screen option, and scrollback of the last 100,000 rows.

### Packaging and quality

- A prebuilt x86_64 Linux tarball with install and uninstall scripts,
  checked on clean Ubuntu, Debian, Fedora and Arch; or build from source.
- Tests on every change, including a fuzzer for everything that reads BBS
  data or files.
