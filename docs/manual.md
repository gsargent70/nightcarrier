# NightCarrier manual

How to use NightCarrier: connecting, the address book, each machine's
screen and keys, fonts, file transfers, copying and pasting, and Settings.
For what each machine's screen does in detail, see the machine notes:
[Commodore variants](commodore-variants.md), [Atari 8-bit](atari-atascii-spec.md),
[Apple II](apple2-spec.md),
[ANSI / PC](ansi-bbs-spec.md), [Amiga ANSI](amiga-ansi-spec.md),
[Viewdata](viewdata-spec.md), [Minitel](minitel-spec.md), [Color Computer](coco-spec.md) and [ZMODEM](zmodem.md).

## Getting started

- Start NightCarrier from your app menu, or run `nightcarrier`.
- **Terminal → Address Book…** (Alt+D) lists your BBSes. Pick one and
  **Connect** (or double-click it). **Quick connect** dials a host and port
  without saving an entry. **Terminal → Disconnect** (Alt+H) hangs up, or
  stops a call that's still connecting.
- If a call doesn't get through, a notice says why (the address wasn't
  found, the board didn't answer within 30 seconds, or it isn't taking
  calls on that port) and offers **Try again**, or **Keep trying** to redial until it answers.
- Busy board? **Terminal → Dial queue…** calls several boards in turn
  until one answers (see [Dial queue](#dial-queue)).
- The status bar along the bottom shows messages on the left and, on
  the right, the machine, **Online** time during a call, bytes received
  and sent, the line mode and more. In a narrow window the least useful
  items are left out.
- **F11** (or **View → Full screen**) fills the screen with the terminal,
  hiding the menu and status bars; F11 again brings them back.
- From the command line: `nightcarrier host:port` connects straight away
  (raw), `nightcarrier telnet://host:port` uses Telnet,
  `nightcarrier telnets://host:port` Telnet over TLS,
  `nightcarrier wss://host:port/path` a WebSocket,
  `nightcarrier ssh://user@host:port` uses SSH, and
  `nightcarrier file.seq` replays a saved PETSCII stream. If an address-book
  entry has the same host and port, its machine and colours are used.
  `nightcarrier --help` lists all this, and `nightcarrier --version` prints
  the version (on Windows, both show a message box).
- Each entry picks its **machine**: Commodore 64, VIC-20, Plus/4, PET (40 or
  80 columns), C128 (80 columns), Atari 8-bit, Atari ST, Apple II (40 or
  80 columns), MSX (40 or 80 columns), CP/M, VT52, ANSI / PC, Amiga ANSI,
  Viewdata, Minitel or Tandy Color Computer. The menus, keys, colours and fonts follow the machine.
- **Help → Keyboard** lists the current machine's keys, and **Help →
  Manual** opens this manual.

## Fonts

Every machine works without ROMs or font files: NightCarrier has built-in
fonts, made from [Unscii](http://viznut.fi/unscii/) (public domain), with a
few glyphs of its own. Each machine's font in **Terminal → Settings…** can be
**Find automatically** (the default: a ROM or font file if one is found,
else the built-in font), **Built-in**, or a **Specific file**.

### Commodore fonts

The Commodore machines (C64, VIC-20, Plus/4, PET, C128) work without any
ROMs. NightCarrier has a **built-in font** with every PETSCII character, based
on [Unscii](http://viznut.fi/unscii/) (public domain). For a machine's
authentic look it can use your own character ROM instead; those are
copyrighted, so they are **not bundled**. **Terminal → Settings…** offers, for
each machine:

- **Find automatically** (the default): a ROM if one is found, else the
  built-in font.
- **Built-in**: always the built-in font.
- **Specific file**: a ROM you choose.

For the C64, the search looks in this order:

1. `$NIGHTCARRIER_C64_CHARGEN`
2. `~/.local/share/nightcarrier/c64/chargen` (on Windows,
   `%APPDATA%\NightCarrier\c64\chargen`)
3. On Linux, VICE's copy (`/usr/share/vice/C64/chargen-901225-01.bin`, or
   `~/.local/share/vice/C64/chargen`). On Windows, choose VICE's ROM in
   Settings, or use the built-in font.

A file chosen in Settings must be a 4 KiB C64 character ROM; anything else is
refused. If a chosen file later stops loading, NightCarrier falls back to the
automatic search and Settings says why.

## Atari 8-bit

Pick **Atari 8-bit** as an entry's machine. NightCarrier then behaves like
the Atari's screen editor in graphics mode 0 (details and sources in
[docs/atari-atascii-spec.md](atari-atascii-spec.md)):

- 40×24 screen; bytes `$80`–`$FF` show in inverse video; the control-key
  graphics, card suits and ESC-printed control characters display.
- Cursor keys wrap round the screen; EOL, clear, backspace, tabs, insert/delete
  line and character, and set/clear tab work as on the Atari.
- Text takes the background's hue with the foreground's luminance, like
  graphics mode 0. The colour pickers show the 16 × 8 Atari palette; try
  background `$94` and text `$0A` for the classic blue screen.
- **Logical lines:** like the real screen editor, up to three rows wrap
  into one line that scrolls, deletes and inserts as a unit.
- **Checked against the real Atari OS:** 35 test streams match the Atari
  XL OS's screen cell for cell in atari800 (see
  [docs/testing-with-atari800.md](testing-with-atari800.md)).
- **Font:** a built-in font (from Unscii, public domain) works out of the
  box. The Atari's own font is in its copyrighted OS ROM, so it isn't
  bundled; for the authentic look, choose a 1 KiB `.fnt` font or an OS ROM
  image (`ATARIXL.ROM`) in **Terminal → Settings…**, or let NightCarrier
  find atari800's.

**Help → Keyboard** lists each machine's keys. Atari keys: Enter = EOL, Backspace = backspace (Shift: delete line, Ctrl: delete
character), Delete/Insert = delete/insert character (Shift: line), Tab = tab
(Shift: set, Ctrl: clear), Home = clear screen, arrows = cursor, Ctrl+letter =
graphics, **F1 = Inverse** (typed characters in inverse video).

## Apple II

Pick **Apple II (40 columns)** or **Apple II (80 columns)** for Apple II
boards (GBBS Pro, Warp Six, ProLine, …). NightCarrier then behaves like
the IIe / IIc's 80-column firmware (details in
[docs/apple2-spec.md](apple2-spec.md)):

- 24 rows of upper- and lower-case text in one colour: green, white or
  amber on black.
- Text with the high bit set (as Apples send it) shows as normal text.
- **Inverse video** and **MouseText** (the IIe and IIc's symbols for
  windows, folders, arrows and checkmarks) work as on the Apple.
- The firmware's control codes for clearing, scrolling and moving the
  cursor work; a CR starts a new line by itself, and a CR LF does too.
- **Font:** a built-in font works out of the box (Unscii letters with
  NightCarrier's own MouseText). For the Apple's own characters, choose a
  video ROM (2, 4 or 8 KiB) in **Terminal → Settings…**, or unpack MAME's
  `apple2ee` set where NightCarrier looks for it.
- **Keys:** Enter = RETURN, Backspace and ← = Ctrl-H, → = Ctrl-U,
  ↑ / ↓ = Ctrl-K / Ctrl-J, Delete = DELETE, Ctrl+letter = control codes.

Boards that offer ANSI menus work best with the ANSI / PC profile.

## VT52 and CP/M

**VT52** is for boards that offer DEC VT52 codes (many CP/M and Atari
boards do, and some others as a plain option). **CP/M (ADM-3A / Kaypro)**
is for CP/M boards (BYE5 with RBBS or CBBS, Citadel, RC2014 and Kaypro
boards) that use the ADM-3A's codes, as most CP/M software does. If a
CP/M board asks which terminal you have, answer VT52 or ADM-3A / Kaypro to
match the profile.

- 80×24 plain ASCII in one colour (white for the VT52, green for the
  Kaypro; choose another in the entry), drawn with the ANSI / PC profile's
  font: changing that font in Settings changes these too.
- The VT52 doesn't wrap at the right edge, like the real terminal; the
  CP/M profile does.
- The VT52's graphics characters are drawn with the nearest PC shapes.
- **Keys:** the arrows send `ESC A`–`ESC D` on the VT52 and Ctrl-K /
  Ctrl-J / Ctrl-H / Ctrl-L (the ADM-3A's) on CP/M.

Every code each profile follows is in [docs/vt52-spec.md](vt52-spec.md).

## Atari ST

**Atari ST** is for Atari ST boards (FoReM ST, Michtron, STadel) in their
"Atari ST" or "VT52" mode:

- 80×25 in the ST's own character set (accented letters, Greek, Hebrew),
  black text on white with the ST's red and green, as TOS shows them.
- The ST's VT52 codes: colours, reverse video, inserting and deleting
  lines, erasing and a hideable cursor. Lines don't wrap unless the board
  turns wrapping on, as on the ST.
- **Font:** for the ST's own look, choose a TOS ROM (or EmuTOS) in
  **Terminal → Settings…**; NightCarrier also finds Hatari's `tos.img`.
  The built-in font draws most characters; the Hebrew letters and a few
  symbols show as boxes, though copying them gives the right text.
- **Keys:** the arrows send `ESC A`–`ESC D`.

## MSX

**MSX (40 columns)** and **MSX (80 columns)** are for MSX boards (Sotano
MSX BBS, and boards in Brazil and Europe):

- White text on dark blue, or the entry's colours from the MSX's 16.
- The international MSX character set: accented letters, Greek, block
  graphics and the box-drawing characters boards send with `$01`.
- **Font:** for the MSX's own look, choose your MSX BIOS ROM (or a 2 KiB
  MSX font) in **Terminal → Settings…**; NightCarrier also looks in
  openMSX's `systemroms`. The built-in font draws all but ten rare
  characters, which show as boxes.
- **Keys:** the arrows send the MSX's cursor codes.

## ANSI / PC

Pick **ANSI / PC** as an entry's machine for PC-style BBSes (Synchronet,
Mystic, Renegade, …). NightCarrier then shows an 80×25 screen (or a bigger
one, below) in the PC's CP437 character set with the 16 VGA colours. It handles the ANSI escape
sequences BBSes use (colours, cursor movement, erasing, insert/delete,
blink or iCE colours, scroll regions) and answers the cursor-position
queries many BBSes use to detect ANSI. ZMODEM downloads start by themselves
(see File transfers). It has been tested by hand on about six live ANSI
BBSes. Details are in
[docs/ansi-bbs-spec.md](ansi-bbs-spec.md).

- **Font.** The PC font comes from your system's console font
  (`default8x16` from kbd) when it's installed, else a built-in 8×16 font
  (from Unscii, public domain). Settings can pick either, or any
  8-pixel-wide PSF font.
- **Scale.** The display scale is per machine (View or Settings); ANSI
  starts at 1× so 80 columns fit.
- **Screen size.** An entry can ask for a bigger screen: **Screen size** in
  its editor offers 80×25 (the usual), 80×30, 80×43, 80×50, 80×60, 132×25,
  132×37 and 132×52. NightCarrier builds the screen at that size and tells
  the board when it asks (over Telnet, SSH, and the cursor-position check
  Synchronet and Mystic use), so boards that fit their menus to the screen
  use the room. A wide screen may need a smaller scale, or the window
  scrolls sideways. Art files and boards without a choice stay 80×25.
- **SyncTERM fonts.** NightCarrier understands SyncTERM's CTerm
  additions, so Synchronet boards can switch fonts with an escape
  sequence: the Commodore 64 and 128, Atari, Amiga Topaz, Prestel and
  Atari ST fonts (each the one that machine uses in NightCarrier, so a
  ROM you chose in Settings is used here too), or a font the board sends
  itself. Other fonts SyncTERM has (the code pages, MicroKnight, P0T
  NOoDLE) aren't included; text in them stays in the PC font. 24-bit
  colours are drawn with the nearest of the 16.
- **Keys.** Arrows, Home/End, Page Up/Down and Insert send the usual ANSI
  key codes. Ctrl+letters send control codes (Ctrl+C included). See
  **Help → Keyboard**.

## Keyboard (C64)

| Host | C64 |
|---|---|
| Shift | SHIFT |
| **Left Ctrl** | **C=** |
| **Tab (held)** | **CTRL** |
| Ctrl+Shift | SHIFT+C= (toggle character set) |
| Esc | RUN/STOP |
| F1–F8 | F1–F8 (F2/F4/F6/F8 = shifted) |
| Home | CLR/HOME |

There are two keymaps (Terminal → Keyboard):

- **Positional** maps by physical key position, like VICE.
- **Hybrid** maps by the character you type, so it works with any keyboard
  layout. C= and CTRL combinations still map by position.

Alt is reserved for application shortcuts.

## Amiga ANSI

Pick **Amiga ANSI** for Amiga BBSes (AmiExpress, /X, …). It's the ANSI
screen with the Amiga console's rules:

- **Latin-1** text, and the single-byte CSI (`$9B`).
- **8 pens.** Bold is a heavier font, not a brighter colour.
- **Real styles:** italic and underline.
- **Form Feed** clears the screen.
- **Cursor control:** the Amiga's cursor on/off codes work.

- **Font.** **Topaz** comes from your own Kickstart ROM and is never
  bundled. NightCarrier looks in the usual WinUAE, FS-UAE and Amiberry
  Kickstart folders. Without one it uses a built-in Latin-1 font (from
  Unscii, public domain). Settings can also take an Amiga bitmap font file
  (e.g. `MicroKnight/8`) or a Latin-1 console font.
- **Shape.** Topaz rows are doubled, because Amiga pixels are tall.
- **IBM PC characters.** Some Amiga boards draw their menus with PC box
  lines. If one shows É Í º » instead of ╔ ═ ║ ╗, set the entry's
  **Characters** to **IBM PC (CP437)** in the address book.

Details are in [docs/amiga-ansi-spec.md](amiga-ansi-spec.md).

## Minitel

The Minitel was France's videotex terminal, and services for it are running
again. The screen is 40 columns by 25 rows, with its own font built
in: there's nothing to choose in Settings.

- **MiniPAVI**, in a new address book, is the way in to most of today's
  services: type a service's code and press **Enter**, or press **F1** for
  the list. To add it to an address book you already have: address
  `go.minipavi.fr`, port 516, raw, machine **Minitel**.
- A Minitel is worked by its named keys, and pages tell you which to press:

| Page says | Press | What it does |
|---|---|---|
| Envoi | Enter or F8 | Send what you typed |
| Suite / Retour | Page Down / Page Up, or F4 / F3 | Next / previous page or field |
| Sommaire | Home or F2 | Contents |
| Guide | F1 | Help |
| Correction | Backspace or F7 | Rub out a character |
| Annulation | Esc or F6 | Clear what you typed |
| Répétition | F5 | Draw the page again |
| Connexion/Fin | End or F9 | Leave the service |

- Letters come out as capitals, as on a Minitel, until the service asks for
  small ones.
- The arrow keys work only in services that turn them on.
- Services with a `wss://` address work too (see [WebSocket](#websocket)).
- The screen shows the eight colours, which a real Minitel showed as greys.
- File transfers aren't something Minitel services offer.

## Tandy Color Computer

**Tandy Color Computer** is the CoCo 1 and 2's screen: 32 columns by 16
rows, dark green on green, with its own font built in.

- **COCONet**, in a new address book, lays itself out for this screen: when
  it asks for your screen size, choose **32 X 16**. To add it to an address
  book you already have: address `coconet.ddns.net`, port 6809, Telnet,
  machine **Tandy Color Computer**. Other boards usually send wider lines,
  which wrap.
- **Lower case** shows as light capitals on dark, as on most CoCos. For
  real small letters, as on later ones, edit the entry and choose **Real
  lower case** as its character set. What you type and copy is the same
  either way.
- The CoCo's coloured block graphics show if a board sends them.
- **Keys:** Backspace and ← are the CoCo's left arrow, Esc is BREAK, Home
  is CLEAR and Shift+← is its "rub out the line". The up arrow types `^`,
  as on a CoCo.

Details are in [docs/coco-spec.md](coco-spec.md).

## File transfers

Use the **Transfer** menu, or these shortcuts:

| Shortcut | Action |
|---|---|
| Alt+R | Xmodem Receive (tries CRC, falls back to checksum; accepts 1K blocks) |
| Alt+P | Punter Receive (C64 only) |
| Alt+S | Xmodem Send… |
| Alt+K | Xmodem-1k Send… |
| Alt+U | Punter Send… (C64 only; `.seq` files are sent as SEQ, everything else as PRG) |
| Alt+M | Multi-Punter Receive (C64 only; usually starts by itself; see below) |
| Alt+N | Multi-Punter Send… (C64 only; choose several files) |
| Alt+B | Ymodem Receive (**Ymodem-G Receive** is in the menu) |
| Alt+T | Ymodem Send… (choose one or more files) |
| Alt+Z | Zmodem Receive (usually starts by itself; see below) |
| Alt+Y | Zmodem Send… |
| (menu only) | Kermit Receive (usually starts by itself; see below) |
| (menu only) | Kermit Send… (choose one or more files) |
| Alt+X or Esc | Cancel transfer |
| Alt+W | Save received file… |

A received file can be up to 256 MiB; a larger one stops the transfer.

While a transfer runs, the connection belongs to the protocol. Keystrokes
aren't sent and nothing is drawn on screen. After a cancelled or failed
transfer, input is discarded for two seconds so packets still in flight don't
appear as garbage. A received file stays in memory until you save it. Turn on
**Prompt after receive** to open the save dialog automatically. Trailing
`$1A` padding is stripped from received files unless you turn that off.
Punter keeps exact file lengths, and its PRG/SEQ type sets the suggested
extension when you save.

**ZMODEM**, used by PC BBSes, starts by itself. When the BBS begins a
download, NightCarrier receives it. Every file in a batch goes straight into
your Downloads folder (or another folder chosen in Settings → Transfers), and
existing files are never overwritten. A name your system doesn't allow is
changed (`WHAT?.PRG` becomes `WHAT_.PRG` on Windows), and a very long one is
cut. If a file can't be saved, because the disk is full, say, NightCarrier
keeps it and a window offers **Save In…**, **Try Again** and **Discard**;
save it before you quit. **Transfer → Open Download Folder**
opens that folder in your file manager, and the notice NightCarrier shows
when a download finishes in the background says where the files went.
When the BBS waits for an upload, the
file chooser opens. Turn this off in Settings → Transfers if you prefer
Alt+Z / Alt+Y. ZMODEM has been checked against `lrzsz` (`sz`/`rz`) in both
directions; see [docs/zmodem.md](zmodem.md).

All transfer directions (Punter and XMODEM, both ways) have been verified
against CCGMS 2017 running in VICE. See
[docs/testing-with-vice.md](testing-with-vice.md).

**Opening a download in another program:** when a download finishes and
you have a program for it, the status bar offers it for a minute, such as
**Open GAME.D64 in VICE**. **Transfer → Open Downloaded File** lists every
such file from the last download. A file is only ever opened when you
click, never by itself. NightCarrier looks for these programs, and
Settings → Transfers lets you choose others:

| Files | Program |
|---|---|
| C64 programs and disks: `.prg` `.p00` `.d64` `.d71` `.d81` `.g64` `.x64` `.t64` `.tap` `.crt` | VICE (`x64sc` or `x64`) |
| C64 archives: `.arc` `.sda` `.sfx` `.lnx` `.lbr` `.lha` `.lzh` `.wr3` | Sector64 |
| Atari programs and disks: `.atr` `.xex` `.xfd` `.atx` `.cas` | atari800 or Altirra |

On Windows and the Mac you'll usually have to choose them, as emulators
there are seldom where a program can find them. The Flatpak can't start
other programs: use **Open Download Folder** instead.

**YMODEM** sends several files in one go, each with its name and size, in
1K blocks. Start the board's YMODEM download, then **Ymodem Receive**
(Alt+B): every file goes into your Downloads folder like ZMODEM's. Over
Telnet or SSH, **Ymodem-G Receive** is faster: it streams without waiting
for each block to be acknowledged, so a damaged block stops the transfer
instead of being sent again. To upload, start the board's YMODEM upload,
then **Ymodem Send…** (Alt+T) and pick the files; NightCarrier follows the
board's choice of YMODEM or YMODEM-G. At the end of a YMODEM-G upload it
may wait a while on a slow line, until the board has all of it. YMODEM has been checked against
`lrzsz` (`sb` / `rb`), both ways and in both modes.

**Kermit** is offered by many CP/M, Atari ST, Apple and Unix boards. Start
the board's Kermit download and NightCarrier receives it by itself: every
file goes into your Downloads folder like ZMODEM's. Turn this off in
Settings → Transfers to start it yourself with **Kermit Receive**. To
upload, start the board's Kermit upload (often `RECEIVE`), then choose
**Kermit Send…** and pick the files. If the board refuses a file, the rest
still go, and the status bar says how many it took. Files travel exactly as
they are, so if the board asks, choose **binary** rather than text; a text
file sent as text arrives with CR LF line ends. NightCarrier uses long
packets when the board can, and copes with 7-bit lines. Kermit has been
checked against C-Kermit and G-Kermit, both ways.

**Multi-Punter**, the batch version of Punter that many C64 boards' file
sections use, sends several files in one go. When a C64 board starts a
batch download, NightCarrier sees the batch's first file name and receives
the files by itself. Every file goes straight into your Downloads folder
(or the folder chosen in Settings → Transfers), named as on the board with
`.prg`, `.seq` or `.usr` added, and existing files are never overwritten.
Turn this off in Settings → Transfers to start it yourself with Alt+M.
To upload a batch, start the board's Multi-Punter upload, then choose
**Multi-Punter Send…** (Alt+N) and pick the files. Each is sent under its
name in capitals (up to 16 characters); a `.seq` or `.usr` extension makes
it a SEQ or USR file, anything else a PRG. Multi-Punter can't resend a
file, so a file that fails stops the batch.

**Drag and drop:** drop a file on the window to upload it. If the board is
already waiting for a ZMODEM upload, it goes straight away; otherwise
NightCarrier asks which protocol to send it with (start the upload on the
board first). Dropping files works on Windows and on X11 desktops, but not
under Wayland (Hyprland, GNOME or KDE on Wayland), because the windowing
library NightCarrier uses doesn't receive dropped files there yet.

To test locally, `transfer_peer` (see above) acts as a minimal BBS that sends
or receives one file over XMODEM or Punter on `127.0.0.1:6465`.

## Offline mail (QWK)

Many PC boards (Synchronet, Mystic, WWIV and others) can pack your new
messages into a **QWK packet**: one file to download, so you can hang up
and read at your own pace. On the board, look for *QWK*, *offline mail* or
a mail door in the message menu, and choose **ZIP** as the packer if it
asks.

1. Download the packet (`BOARD.QWK`). With ZMODEM it lands in your
   download folder by itself.
2. For a minute the status bar offers **Read Mail in BOARD.QWK**. Click
   it, or open **Terminal → Offline Mail** (Alt+O) and choose **Open
   Packet…** for a packet you already have. A packet also opens from your
   file manager (**Open with NightCarrier**) or the command line
   (`nightcarrier BOARD.QWK`). On Windows and the Mac, use the command
   line or Open Packet…, unless you set `.qwk` files to open with
   NightCarrier yourself.

The mail window lists, at the left, **To You** (messages addressed to you,
from every conference), each conference that has messages with how many
are new, and the board's own text files (welcome, news, bulletins).
Click a message to read it; it counts as read from then on. **Next
Unread** (or N) goes to the next message you haven't read, yours first;
the arrow keys walk the list. **Copy** puts the message on the clipboard
as text, and **Mark Unread** keeps it for later.

Each packet you open is kept, and a board's packets are shown together, so
older mail is still there after the next download. **Delete Mail…**
removes a board's mail from NightCarrier (the files in your download
folder are yours to keep or delete). Mail is kept in `mail` in
NightCarrier's data folder.

### Which board it's from

A packet you open just after downloading it belongs to the address-book
entry you called. **In the address book**, at the top of the mail window,
shows that entry; choose another there if it's wrong or says *Not known*
(a packet opened from a file). **Call** calls the board.

When a board asks for an upload, NightCarrier offers only the replies
that belong to it. Replies whose board isn't known are offered on calls to
boards that have no mail of their own, and once sent, they belong to the
board that took them. A board you reach in several ways (Telnet and SSH,
say) counts as one if the host is the same.

To fetch new mail with less typing, add steps to the entry's auto-login
that go on to the board's QWK download: **Call** then logs in and starts
it.

### Replying

With a message showing, **Reply** opens a form below the list: who it goes
to, the subject and the conference are filled in, and the message is
quoted with its writer's initials. Write your answer and choose **Keep to
Send**. **New Message** starts an empty one in the conference you're
looking at. Names and subjects hold 25 characters, or 70 on boards whose
packets carry long ones (Synchronet's do). Tick **Private** for a message
only its reader should see, where the board allows that.

You can close the window or quit in the middle of a message: it's there
again when you next open Offline Mail, until you keep or **Discard** it.

What you keep waits under **To Send** at the left, through restarts, until
it reaches the board; **Edit Reply** and **Delete Reply** change or drop
one. To send them:

1. Call the board and choose its upload of a reply packet (often *Upload
   REP* in the QWK menu).
2. With ZMODEM the board asks NightCarrier for a file, and NightCarrier
   offers **Send 2 replies to BOARD**: click it. (**Choose a File…** there
   uploads something else instead.)
   With another protocol, open Offline Mail, choose **To Send**, then
   **Upload to the Board** and the protocol the board is waiting with.

When the upload finishes, the replies move to **Sent**. One you write or
change while the packet is on its way stays in To Send for next time, and
so do all of them if the board skips the file or the call drops. **Save Reply
Packet…** writes `BOARD.REP` as a file, for a board you reach some other
way; **Mark as Sent** then clears the list.

Replies are stamped with the time in UTC; boards put their own time on
what they take in.

### Limits

Packets packed with ARJ, LHA or another packer aren't read: choose ZIP on
the board. Colours in messages are left out. Messages are shown and sent
in the PC character set: a character it lacks is sent as `?`, and one the
window's font lacks (some drawing characters, Asian scripts in UTF-8
messages) shows as a box.

## Raw, Telnet, Telnet over TLS, WebSocket or SSH

Each address-book entry, and Quick connect, has a **Protocol**: Raw, Telnet,
Telnet over TLS, WebSocket or SSH. Changing it moves the port to the new
protocol's usual one (23, 992, 443 or 22) if the port was still the old
one's.

Connections are **raw** by default: bytes pass through untouched. That's
what C64 BBSes behind tcpser and most PETSCII boards expect, and PETSCII uses
`$FF` (π), which Telnet treats as a command byte. Choose **Telnet**, or use
`telnet://host:port`, for boards that speak Telnet. NightCarrier then:

- negotiates **8-bit binary mode** both ways, so PETSCII and XMODEM/Punter
  transfers pass through intact (`$FF` is escaped on the wire);
- reports its terminal type (`PETSCII` for the C64, `ATASCII` for the Atari)
  and window size (40×25 or 40×24);
- lets the server echo, and refuses options it doesn't support.

The status bar shows the line mode: `raw`, `telnet`, `telnet 8-bit` once
binary mode is agreed, `telnet+tls 8-bit` over TLS, `telnet+wss 8-bit`
(or `+ws`) over a WebSocket, or `ssh`.

### Telnet over TLS

Synchronet and some other boards also take Telnet inside an encrypted TLS
line ("telnets"), usually on port 992. Choose **Telnet over TLS**, or use
`telnets://host:port` (port 992 when left out). Everything about Telnet
above still applies; only the line is encrypted.

- **Certificates:** a board whose certificate comes from an authority your
  computer would trust (as a web site's does), for the name you dialled,
  connects straight away. Most boards make their own certificate instead.
  The first time you call one of those, NightCarrier shows the
  certificate's fingerprint and asks whether to trust it, as it does with
  SSH host keys. It's then remembered (in the settings file, by address and
  port, apart from SSH keys) and checked on every later call; if it
  changes, you get a warning and the choice to stop or trust the new one.
- Nothing is sent to the board until the certificate is trusted.
- A board that doesn't speak TLS on that port fails with `Connection failed
  (TLS: …)`: check the port, or use plain Telnet.

### WebSocket

Some boards can now only be reached through a web port, the one their
"telnet in your browser" page (fTelnet) uses. Synchronet's and ENiGMA's
WebSocket services work this way. Choose **WebSocket**: the address
becomes a URL such as `wss://bbs.example.org/`, which you can edit, and the
**Port** is the web port (443 unless the board lists another; Synchronet
often uses 11235 for `wss://` and 1123 for `ws://`). A port written in
the URL itself (`wss://bbs.example.org:11235/`) wins over the Port box.

- `wss://` runs inside TLS, with the same certificate questions as Telnet
  over TLS; `ws://` isn't encrypted.
- Telnet runs inside the WebSocket, as these services expect, so it all
  works as plain Telnet does, file transfers included.
- If the board's web server has no WebSocket at that address, the call
  fails with what the server answered (for example `HTTP 404`): check
  the path and port on the board's web page.

With the **Minitel** machine there's no Telnet inside: those services send
their pages as they are.

### SSH

Many Synchronet, Mystic and ENiGMA boards also take SSH, usually on port 22
or a port the board lists. Choose **SSH**, or use
`ssh://user@host:port` (port 22 when left out).

- **User name:** an entry can keep one (**SSH user**). Leave it empty to be
  asked each time. Some boards let anyone in and run their own login screen;
  most want your BBS user name and password.
- **Password:** asked for when the board wants one, in a small window, and
  never saved. A refused password lets you try again (three times).
  NightCarrier tries, in order, no password, then the password, then
  keyboard-interactive, using only the methods the board offers.
- **Host key:** the first time you connect to a board, NightCarrier shows
  its key fingerprint and asks whether to trust it. The key is then
  remembered (in the settings file, by address and port) and checked on every
  later connection. If it ever changes, you get a warning and the choice to
  stop (the default) or trust the new key: boards do change keys when they're
  reinstalled, but so would someone listening in.
- The board gets a terminal of the machine's size and its terminal type
  (`ANSI` for ANSI / PC boards). SSH carries every byte unchanged, so file
  transfers work as they do on raw connections.
- SSH needs a board that offers it; older BBS SSH servers often use older
  algorithms, which NightCarrier still accepts after the modern ones.
  Logging in with SSH keys isn't supported.

## Selecting and copying

- **Drag** across the terminal to select. It works across rows and in the
  scrollback history, and snaps at character centres.
- **Double-click** selects a word; a plain click clears the selection.
- **Right-click**, or use the **Edit** menu:
  - **Copy as text** (Alt+C; Cmd+C works on a Mac too)
  - **Copy as PETSCII (base64)**: the same encoding as `.ccgbbs` screenshots
  - **Save selection as SEQ…**: the raw PETSCII bytes
  - **Select screen** (Alt+A)
  - **Clear selection**

## Viewing art files

**Terminal → Open art file…** shows a BBS art file at once, on the machine
its extension names: `.seq` (C64 PETSCII), `.ans` / `.asc` / `.ice` /
`.diz` / `.nfo` (ANSI), `.vdt` / `.vtx` (Viewdata or Minitel, whichever the page is) or `.ata` (Atari);
other files open on the current machine. You can also open one from your
file manager (**Open with NightCarrier**) or the command line
(`nightcarrier picture.ans`).

ANSI art's **SAUCE** record (title, author, group, date and width) is read
instead of being drawn, shown in the status bar and an **Art** window, and
art marked for iCE colours gets its bright backgrounds. **Replay at modem
speed** in that window draws it again the way it arrived over a modem
(the file is also in the Buffer). Art wider than the screen wraps.

## Saving the screen as a picture

**Edit → Save screen as PNG…** saves what's on the screen as a PNG image in
the machine's own colours and font, at the display scale, without the
cursor: handy for sharing BBS art.

## Finding text

**Edit → Find…** (Alt+F) opens a find bar above the terminal. It searches
everything in the scrollback, ignoring case, and starts at the newest
match. **Enter** (or **Older**) goes to the match before; **Shift+Enter**
(or **Newer**) to the one after. Each match is selected, so Alt+C copies it.
**Esc** or **Close** closes the bar. Text is matched as **Copy as text**
would show it, and a match can't run on from one row to the next.

## Session text

**View → Session Text** (Alt+E) opens the whole session as plain text in
a window of its own, beside the terminal: everything in the scrollback
and on the screen, oldest first, the same text **Copy as text** gives.
It follows the board as new lines arrive. Drag across lines to select
and copy them, use **Copy all** for the lot, or **Save as text…** to
write it to a `.txt` file named after the board. A screen reader can
read it line by line. Close the window, or press Alt+E again, to put it
away. Like the scrollback, it holds the last 100,000 lines.

## Character palette

**View → Character Palette** (Alt+G) shows every character the machine
can show, in its own font and in the character set on screen now (the
C64's upper-case or lower-case set, for example). While you're on line,
click one to send it to the board. Point at a character to see its byte
and the key that types it, such as **Shift+A** for the C64's ♠ or
**Ctrl+,** for the Atari's ♥; **Keyboard** in the Help menu says what
those keys stand for on that machine. Some characters have no key (the
PC's shading blocks on an ANSI board, for example): click them instead.
A character the machine draws for two bytes is shown once. Press Alt+G
again, or close the window, to put it away; typing still goes to the
board while it's open.

## Screen readers

NightCarrier works with a screen reader (Orca on Linux, NVDA or Narrator
on Windows, VoiceOver on the Mac). When a board stops sending for a
moment, the screen reader reads what's new: the lines that arrived, not
the whole screen again. If a board sends a lot at once, you hear the
newest part (about the last 4,000 characters). **View → Read Screen
Aloud** (Alt+L) reads the whole screen. The terminal also gives the
screen reader its text, so you can move through it row by row with the
screen reader's own review keys, and every button and field has a name.
Nothing of this runs unless a screen reader is on.

## Pasting to the BBS

**Edit → Paste to BBS** (Alt+V, or Cmd+V on a Mac) types the clipboard into the connection:

- Text is converted to PETSCII. Letter case follows the character set on
  screen, line breaks become RETURN, typographic quotes and dashes are
  simplified, and box-drawing characters from **Copy as text** become the
  matching PETSCII graphics. Characters with no PETSCII equivalent are left
  out, and the status bar says how many.
- It's paced like fast typing (10 ms per character, plus 250 ms after each
  RETURN), so slow boards and modem bridges don't drop input. Change this in
  **Terminal → Settings…**.
- The status bar shows progress; **Esc** stops the paste. Keystrokes are
  ignored while it runs, and transfers can't start.

Ctrl+V doesn't paste: Ctrl is the C= key, so Ctrl+V sends C=+V like on a
C64 (as do Ctrl+C and Ctrl+X).

## Address book

A new address book starts with a few boards to try, one or more for each
of the machines most boards are for: Antidote, Boar's Head Tavern,
RetroCampus and The Hidden (Commodore 64), Vertrauen (ANSI / PC),
Atari BBS Gateway (Atari 8-bit), Digital Highway (Amiga ANSI),
Captain's Quarters BBS (Apple II, 80 columns), DarkForce! BBS (Atari ST),
Telstar (Viewdata), MiniPAVI (Minitel) and COCONet (Tandy Color Computer). Delete any you don't want; [Import BBS
list…](#importing-a-public-bbs-list) adds hundreds more.

Terminal → Address Book… lists your BBSes:
- **New / Edit / Delete** manage entries.
- **Up / Down** reorder them.
- **Connect** (or double-click) dials.

The editor covers:
- name, address, port and description
- **My notes**: your own notes on the board, such as your handle, login
  hints or doors worth trying (see [Notes](#notes))
- machine (switching it resets the colours to that machine's defaults)
- background and text colour, with a preview. The C64 shows its 16
  colours; the Atari's background opens a 16 hue × 8 luminance grid, and its
  text colour offers the 8 luminances shown in the background's hue, because
  that's how the Atari draws text.

The list is grouped by machine (Commodore 64, Atari 8-bit, …) under
collapsible headings with a count; **Up / Down** move an entry within its
group. Type in **Filter…** to narrow it by name, address, description or notes;
groups with matches open automatically. Quick connect has its own machine choice.
- local echo
- a **screenshot**: *Use current screen* stores the terminal's visible 40×25
  screen in the entry, shown as its preview.

You don't have to do that by hand. When you hang up (Alt+H or **Terminal →
Disconnect**) after at least 10 seconds on a board in the address book
that has no preview yet, a small **Board preview** window in the corner
asks whether to use the screen you're looking at. **Use it** stores it;
**No thanks** (or closing the window) doesn't. Either way that board isn't
asked again. Nothing is asked when the board hangs up on you, since its
goodbye screen is rarely the one you'd want.

Changes apply on **Save** (or **Save & Connect**). Closing the window with
unsaved edits asks Save / Discard / Cancel. Entries are checked before
saving: a name, an address without spaces, and a port of 1–65535.

### Auto-login

The editor's **Auto-login** section logs you in by itself. Each step waits
for a prompt, then sends a reply: **Name and password** fills in the usual
two (wait for `name`, send your user; wait for `password`, send your
password), and **Add step** adds more, such as answering a "Use ANSI?"
question. In a reply, `{user}` is the **User** field, `{password}` your
password, and a line break is RETURN; a step with nothing to wait for is
sent as soon as you're connected. Prompts are matched ignoring case,
colours and cursor codes, whichever machine the board is for.

Type the password in **Password** and tick **Keep it in the desktop
keyring**: it goes into your system keyring (GNOME Keyring, KWallet or
KeePassXC on Linux; the Credential Manager on Windows), never into
NightCarrier's settings or exported address-book files. The keyring may
ask you to unlock it the first time. Leave the field empty to keep the
saved password; untick the box to forget it. Two entries for the same
address and port with the same user share one saved password, which stays
until neither uses it.

If a prompt doesn't appear within two minutes, auto-login stops and the
status bar says which one it was waiting for.

### Importing a public BBS list

**Import BBS list…** under the list adds boards from a BBS list in SyncTERM's
dialing-directory format (`syncterm.lst`). To use the
[Telnet BBS Guide](https://www.telnetbbsguide.com/)'s list, download its
monthly zip, unzip it (keep its files together), and choose the
`syncterm.lst` inside. SyncTERM's own
directory file works too.

A window lists every board in the file:
- **Tick** the boards you want, one by one or with **Tick all shown**;
  **Filter…** narrows the list by name, address or comment.
- **Choose the machine** for each ticked board. NightCarrier guesses it:
  first from the list's own screen mode (C64, C128, Atari or Prestel),
  then, when the Telnet BBS Guide's full listing (`full_Dec_26.txt` or
  the like, in the same zip) sits in the same folder as `syncterm.lst`,
  from the software each board runs. Image BBS, Color 64 and C-Base
  boards come in as Commodore 64, AmiExpress and CNet as Amiga, BBS
  Express and Forem XE as Atari 8-bit, GBBS Pro as Apple II, and so on;
  for software that runs on more than one machine, or custom software,
  the board's name and description decide. Everything else is ANSI / PC.
  Hold the pointer over a board's name to see its comment and software.
  **Machine for the ticked boards** sets them all at once (tick the C64
  boards, choose Commodore 64, **Set**).
- Boards reached over RLogin, and boards already in your address book (same
  address and port), are shown but can't be ticked. SSH boards are added
  with the SSH protocol.

**Add N boards** adds them at the end of the address book, with Telnet on
for boards the list marks as Telnet, the list's comment as the
description, and the machine's usual colours. The Telnet BBS Guide marks
every board as Telnet, even raw PETSCII boards; if a board shows a few
stray characters when you connect, edit it and turn **Telnet** off.

### Board status

**Check all** under the list checks every board in the address book;
**Check** next to an entry's Connect button checks just that one. NightCarrier opens a
connection to each board and hangs up at once, without sending anything,
eight boards at a time, waiting up to 8 seconds for each. A dot in front of
each name then shows the result: green if the board answered, red if it
didn't (hover over the dot for the reason: refused, timed out or host name
not found). The line above the list counts how many answered, and the
entry's details show its **Status**. Results last until you quit.

The details also show when you **last called** each board ("3 hours ago",
"yesterday", or the date for older calls). It's noted when a connection is
made, by address and port, so it survives editing the entry, and it's kept
in the settings file, not in the entry, so exported entries don't change.

**Calls** in the details counts the calls that got through to the board
and the time spent on them ("7 calls, 3 hours 5 minutes in all"), kept
the same way. During a call, **Online** in the status bar shows how long
you've been on (`4:07`, then `1:02:09` after an hour). A call's time is
counted when it ends, whoever hangs up, and when you quit during a call.
Calls made with earlier versions aren't counted.

### Notes

**My notes** in the editor is for you: your handle on the board, login
hints, which doors are worth a try. Notes show in the entry's details and
when you hover over its name in the list. During a call, **Terminal →
Board notes…** (or **Notes** in the status bar) opens them beside the
terminal to read or add to; they're saved when you click away or close
the window. Notes are part of the entry, so they go with it when you
export it: leave out anything private before sharing an address-book file.

The **Description** says what the board is, and lists you import fill it
in; notes are never touched by an import.

### Dial queue

Many boards have only a node or two, and they're often busy. The dial
queue calls for you: **Dial queue…** under the address book's list (or in
the Terminal menu) opens a list of your boards. Tick the ones to call
(**Filter…** and **Tick all shown** help with a long book), then **Dial**.

NightCarrier calls each board in turn and stops at the first one that
answers. A board counts as not answering if it doesn't connect within 30
seconds, refuses the call, or hangs up within 10 seconds of answering (the
"all nodes are busy" message), unless a file transfer started: a board
that sends you a file and hangs up has answered. After the last board, it waits (**Wait
between rounds**, 30 seconds unless you change it) and starts again from the
top, up to **Tries per board** times (10 unless you change it). The status
bar shows which board it's calling and the round; **Alt+H** stops it, and
so does connecting to a board yourself. If NightCarrier is in the
background when a board answers, a desktop notification says which; if
none answers, a notification says that too.

To redial a single board, use **Keep trying** on the notice that appears
when a call doesn't get through.

## Buffer and address book files

- **Buffer → Load… / Save…** loads a PETSCII `.seq` file into the Buffer (then
  *Replay* it), or saves the Buffer, e.g. after *Stash*, to a file.
- **Address Book → Export…** writes entries to a file:
  - **This entry…**: the selected entry. A C64 entry is saved as a
    `.ccgbbs` file by default, a format other C64 terminal programs use
    too (imported C64 entries are written back out byte for byte). Other
    machines' entries are saved as a NightCarrier address book
    (`.ncbook`); you can pick either in the save dialog.
  - **All *machine* entries…**: every entry in the selected entry's group,
    such as all your Apple II boards, as one `.ncbook` file.
  - **The whole address book…**: every entry, as one `.ncbook` file. Use it
    to back up the address book or move it to another computer.
- **Address Book → Import file…** reads an `.ncbook` file or a `.ccgbbs` entry
  and adds its boards to the end of the address book. Boards already in the
  book (the same address and port) are left out, so importing the same file
  twice adds nothing; the status bar says how many were added and skipped.

An `.ncbook` file keeps everything about each entry: its machine, colours,
screenshot, protocol (raw, Telnet or SSH, with the SSH user name) and
character set. Passwords are never in it, as NightCarrier never saves them.
It's a JSON file, `{"nightcarrierAddressBook": 1, "entries": [...]}`, with
each entry in the same layout as a `.ccgbbs` file.

## Settings

**Terminal → Settings…** holds everything apart from the address book:
the theme and fixed screen, each machine's scale, keyboard map and font, the
received-file options, and the paste speed. The **Machine** section shows one
machine at a time, starting with the one in use; pick another from **Settings
for**. Changes apply and save immediately; **Reset to defaults** keeps the
address book and keyboard choices.

**Theme** is **System** (the default), Dark or Light, both looks in the
logo's colours. System follows your desktop's light or dark setting and
changes with it while NightCarrier is open; on a desktop that doesn't say,
it's Dark. Settings saved by an older version keep the theme they had.
**Text size** makes menus and windows Large or Larger; the terminal has
its own **Scale**. The terminal itself always
uses the machine's own colours. **Reset appearance** puts the theme, text
size, scales, CRT look, modem speed, cursor, bell and motion back as they
started,
and keeps everything else (address book, folders, transfers, macros,
fonts).

**CRT look**: **Scanlines** (dark lines between pixel rows, from 2× up),
**Glow** (a soft halo around text, like phosphor) and **Darker edges**
(the picture darkens towards its corners, like a curved tube). They only
change what you see; copies and saved pictures stay clean.

**Modem speed**: choose 300 to 19200 baud to see incoming text arrive as
it did over a modem (a tenth of the baud rate in characters a second);
**Off** shows it as fast as it arrives. File transfers always run at full
speed.

**Calls → Give up after**: how long to wait for a board to answer before
saying it didn't, from 5 seconds to 5 minutes (30 by default). Raise it
for boards on slow or distant links. Over SSH it counts until the board
shows its host key, so you can take your time with that question; the
dial queue moves on to the next board after the same time.

**Scale**: each machine can be shown at 1×, 2×, 3×, 4×, 5× or 8× (View
menu or Settings), for small screens on large monitors.

**Full screen**: **F11** or **View → Full screen** fills the screen with
the terminal and hides the menu and status bars (the status bar comes back
while a transfer or dial queue is running). The keyboard shortcuts still
work, so Alt+D opens the address book and Alt+H hangs up. F11 again leaves
full screen. On Windows, **Alt+Enter** does the same as F11. A larger **Scale** makes the most of it.

**Cursor**: the cursor blinks unless you untick **Blinking**. It stays
visible while text arrives or you type, and starts blinking again
afterwards.

**Bell**: when a board rings the bell (`$07`, or `$FD` on the Atari;
Viewdata has none), the screen flashes. If NightCarrier is in the
background, the taskbar asks for attention too. It beeps as well: see
Sound below. Choose **Off** to ignore the bell altogether.

**Motion**: **Follow desktop** (the default) keeps things still when your
desktop asks for reduced motion; **Reduce** always does, and **Full**
never does. With reduced motion, flashing and blinking text (ANSI blink,
Viewdata, Minitel and Commodore flashing) stays lit, the cursor doesn't blink,
windows and menus don't animate, and the bell shows **🔔 Bell** in the
status bar for two seconds instead of flashing the screen (in full
screen, the status bar comes back while it shows). On Linux NightCarrier
follows the desktop's reduced-motion or animations setting (GNOME, KDE
and others through the desktop portal) as it changes, and on the Mac
**Accessibility → Display → Reduce motion**. On Windows, choose
**Reduce** here: NightCarrier can't read Windows' own setting yet.

**Sound**: the **Volume** of everything NightCarrier plays (**Test** beeps
at that volume; 0% is silent). If sound can't be played, the reason shows
here and everything else carries on.

- **Beep when the board rings it**: bells close together give one beep.
- **Play the tunes boards send**: ANSI music, from some PC boards and door
  games. A tune plays while you carry on reading and typing; **♪ Stop
  music** in the status bar ends it (in full screen, press F11 first),
  and so does hanging up. Turned off,
  the tunes' codes still don't clutter the screen.
- **Sound like a modem** (off to start with): a dial tone, the number,
  ringing and a handshake while a board is called, or a busy signal if it
  can't be reached. The call doesn't wait for them.

**Session logs**: turn on **Save everything each board sends to a file** to
keep a log of every session. Each log is named after the board and the time
it started (in UTC), such as `Antidote_2026-12-01_143005.seq`, with the
machine's own file extension. Logs go in the `logs` folder of NightCarrier's
data folder (`~/.local/share/nightcarrier/logs`, or
`%APPDATA%\NightCarrier\logs` on Windows) unless you choose another;
**Open** beside the folder in Settings shows it in your file manager. The
log holds exactly what was drawn on screen, so files received with a
transfer aren't in it. To watch a session again, choose its machine, then
**Buffer → Load…** the log and **Replay**.

**Macros**: Alt+1 … Alt+0 type the texts set under **Macros**, paced like
**Paste to BBS** (a line break is RETURN), such as a command you use on
every board.

**Notifications**: while NightCarrier is in the background, it can tell
you through the desktop's notifications when a download finishes, and when
a board sends any of the **Words** you list (separated by commas; case
doesn't matter), such as your name or "page". Each word notifies at most
once every 30 seconds.

**Window size**: NightCarrier opens at the size it had when you last closed
it (and maximised, on Windows, if it was). Tiling window managers such as
Hyprland choose the size themselves.

Everything is stored in
`$XDG_CONFIG_HOME/nightcarrier/config.json` (default `~/.config/nightcarrier/`),
or on Windows in `%APPDATA%\NightCarrier\config.json`. NightCarrier may be
open more than once: each copy saves only what you changed in it, and shows
what you changed in another the next time it starts.

**If something is wrong in that file** (after editing it by hand, say),
NightCarrier uses everything it can read, and a window at the start names
what it left out or put back to normal. Your file is kept beside it as
`config-kept-` with the date and time, so nothing is lost. A mistake in the
file's punctuation, such as a missing comma, means none of it can be read;
the window then says which line to look at. To use a kept file again, close
NightCarrier, correct it and rename it to `config.json`. Two things are left
out rather than guessed: a board whose way of connecting (`ssh`, `tls` or
`telnet`) can't be read, so it's never called without its encryption, and a
board's auto-login steps when one of them (or the user name they send) is
wrong, so a password is never sent at the wrong moment. On that
start, `nightcarrier host:port` doesn't call a board that isn't in the
address book, as it may be one that was left out; naming the protocol
(`telnet://host:port`) does.

**Portable copy:** to carry NightCarrier on a USB stick, unpack the
Windows zip (or the Linux release; not the Mac app) onto it and make an empty file named
`portable` (no extension) beside `nightcarrier.exe` (in the Linux release,
beside `INSTALL.txt`). NightCarrier then keeps its settings, address book,
session logs and ROMs in a `data` folder beside it instead, and
**Help → About** says so. Put ROMs and fonts in `data` (for example
`data\c64\chargen`) so every computer finds them. Saved passwords stay
in each computer's own password store, never on the stick: on another
computer NightCarrier asks for them again. Downloads still go to each
computer's Downloads folder unless you choose a folder on the stick in
Settings. Download and Install keeps `portable` and `data` as they are.
Address-book entries use the `.ccgbbs` format, so entries can be shared with
other C64 terminal programs. Entries for machines other than the C64 add a
`machine` field; to share those, export them as an `.ncbook` file.

## Updates

On its first run NightCarrier asks whether to look for a new version by
itself: **Check weekly** or **Don't check**. Nothing is checked until you
answer, and the question waits while a call is on.

**Help → Check for Updates…** checks at once and shows what it found: the
new version's notes and where to get it, or that you have the newest. **Check
by itself** sets how often it looks: never, each time it starts, once a day,
a week or a month. It asks GitHub and itch.io for the newest version number;
nothing about you or your boards is sent.

When a check it made by itself finds a new version, the window opens once no
call or transfer is running. **Skip This Version** stops it offering that
version (Check Now still shows it). Where to get it depends on how
NightCarrier was installed:

- installed by the itch app: update it there (**Open itch.io Page**);
- a Flatpak: from your software centre, or `flatpak update`;
- from the AUR or another package manager: with that;
- the Linux release folder, the AppImage, the Windows folder or the Mac
  app, where NightCarrier can write: **Download and Install** (below);
- anything else (built from source, or a folder it can't write to):
  **Open Download Page**.

**Download and Install** fetches the new version from GitHub, checks its
signature (every release is signed, and NightCarrier has the key built in,
so a damaged or altered download is refused) and unpacks it beside this
copy. Nothing changes until NightCarrier quits: then the new files take the
old ones' place, and if anything goes wrong the old copy stays as it was.
**Restart Now** quits and starts the new version. Both wait while a call or
transfer is running. Files of your own in the folder are left alone. On a
Mac the whole app is replaced, under the name you gave it.

## Known limitations

- egui doesn't tell Left from Right Ctrl, so either Ctrl acts as the C64's
  C= key.
- For the same reason, copy and paste use Alt+C / Alt+V rather than Ctrl+C /
  Ctrl+V. (On a Mac, Cmd+C and Cmd+V work as well: Cmd is never sent.)
