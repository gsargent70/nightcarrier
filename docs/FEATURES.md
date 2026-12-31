# NightCarrier feature list

NightCarrier is a Linux-native terminal for retro-computer BBSes. Each
address-book entry picks a machine profile (C64, Atari 8-bit, ANSI / PC,
Amiga, Viewdata and more). This is the project's single list of features:
what's built, what's planned, and ideas for later.

**Scope:** NightCarrier calls boards and makes the most of them. It does
not run or serve one: tools for sysops and for hosting a board stay out
of this list (decided 2026-12-27).

## How to use this list

- Pick features by ID (e.g. `MACH-10`). Each ID is one implementable,
  testable unit, and IDs never change.
- New ideas go in the **Ideas inbox** as soon as they come up, then move
  into a section once discussed.
- A feature's row is updated in the same change that builds it.

**Status:** `Idea` (captured) · `Planned` (wanted) · `Doing` (on a branch,
PR in Notes) · `Done vX.Y.Z` (shipped; `Done (unreleased, #PR)` until the
release) · `Dropped` (reason in Notes)

**Size:** `S` an afternoon · `M` a day or two · `L` several PRs

Released: 1.0.0 (2026-11-29), the first public release, then 1.0.1, 1.0.2,
1.0.3 (2026-12-01), 1.4.0 (2026-12-19), 1.5.0 (2026-12-26) and 1.6.0 (2026-12-29). 1.0.0's features were built before this repository was published, so they have no PR number.

---

## Ideas inbox

| ID | Idea | Notes |
|---|---|---|
| IDEA-32 | True CRT screen curvature (barrel distortion) | From TERM-18 (#25). Needs a post-process shader through eframe's paint callbacks, for both the OpenGL (Linux) and wgpu (Windows) back ends |
| IDEA-31 | Drag-and-drop uploads under Wayland | From XFER-12 (#16). winit 0.30 only delivers dropped files on Windows, X11 and macOS; revisit when eframe moves to a winit that has Wayland drops |
| IDEA-49 | Export a session log or art file as an animated GIF, APNG or video, played at modem speed | For sharing BBS screens; uses EDIT-10's renderer and TERM-17's pacing |
| IDEA-55 | Import the Commodore BBS Outpost list | A C64 list with PETSCII boards SyncTERM's list misses. **Checked 2026-12-13:** it's now a web app at commodorebbs.com with no download file (the page loads the list from the site's own server), and its terms (section 5) forbid copying or distributing its content without written consent. Waiting (decided 2026-12-13): picked up only if the site offers an export or gives consent; meanwhile BOOK-16 finds about 85 C64 boards in the Telnet BBS Guide |
| IDEA-57 | Translations of the interface | Menus and windows only; the screens are the boards' own |
| IDEA-60 | SyncTERM's code-page fonts (CTerm fonts 0–31: Cyrillic, Greek, Eastern European and others), built from the public-domain Unscii font by matching each byte of a code page to its character | From TERM-23 (#46). Today a board that picks one gets the PC font. Mainly for non-English boards; check Unscii covers every character of each code page |
| IDEA-61 | Your own font files for SyncTERM's Amiga scene fonts (CTerm 37 P0T NOoDLE, 38 mO'sOul, 39 MicroKnight Plus, 41 MicroKnight), chosen in Settings like the Amiga font | From TERM-23 (#46). Nothing bundled: their licences are unchecked, and copies in other terminals' source can't be used (clean room). Without a file, the PC font as now |
| IDEA-62 | Follow Windows' own **Show animations** setting for reduced motion | From TERM-25. Reading it needs `SystemParametersInfoW`, an `unsafe` call the app forbids (`#![forbid(unsafe_code)]`); needs a safe crate that wraps it, or the user's OK for one small exception. Until then Windows users choose Reduce in Settings |
| IDEA-63 | Character palette: a **display only** section for characters a board can show but no key sends (the Apple II's MouseText, inverse and flashing letters), for reference | From KEY-04 (2026-12-14). The palette offers what one byte sends; MouseText needs the board to switch modes, so it isn't there |
| IDEA-64 | Character palette: name keys by the user's own keyboard layout (it names US-layout keys, so on a UK or German layout in the Hybrid keymap "Shift+2" for `@` types something else) | From the wave 3 review (2026-12-14). egui doesn't say which character a key gives on the user's layout |
| IDEA-68 | Open with: the emulator that suits the board's machine (`xvic`, `xplus4`, `xpet`, `x128`, fs-uae for the Amiga, Hatari for the ST) | From XFER-13. Today every `.prg` and Commodore disk goes to one program |
| IDEA-69 | Open with: look inside a downloaded `.zip` for a file that opens | From XFER-13. Many boards zip their files; it means unpacking somewhere |
| IDEA-70 | Kermit sliding windows: send the next packets before the answers to the last arrive | From XFER-14. Only faster on a line with a long delay; today each packet (up to 9,000 characters) waits for its answer |
| IDEA-71 | Offline mail: packets packed with ARJ, LHA or another packer | From MAIL-01. ZIP only today, with a message that says to choose ZIP on the board; each packer is its own unpacking code |
| IDEA-72 | Offline mail: search the messages, and show replies as threads | From MAIL-02. Today a conference is one list by date |
| IDEA-73 | Offline mail: colours in messages (ANSI and Synchronet's Ctrl-A codes) drawn rather than left out | From MAIL-02. Could reuse the ANSI machine's renderer |
| IDEA-75 | Offline mail: choose which conferences a board packs, from the mail window (the mail door's ADD and DROP messages) | From MAIL-02. Done on the board itself today |
| IDEA-76 | Offline mail: replies in UTF-8 on boards that say they take it, and the PC's time rather than UTC on replies | From MAIL-03. Today replies are in the PC character set with `?` for what it lacks; the program has no time-zone code yet |
| IDEA-77 | Offline mail: a signature or tagline added to replies, and a spelling check | From MAIL-03 |
| IDEA-79 | A ZMODEM upload the board skips says so, where today the status bar says the file was sent | Found reviewing MAIL-03, which already says so for reply packets (`Transfer::skipped`) |
| IDEA-80 | A mail run: one click (or a set time) calls a board, downloads its new QWK packet, uploads the waiting replies and hangs up | Asked for ideas 2026-12-26. Builds on auto-login macros and MAIL-04; each mail door's menu keys differ, so it's a recorded macro per board |
| IDEA-81 | Blue Wave mail packets, the other common offline mail format | Asked for ideas 2026-12-26. Same window as QWK; a reader and a reply writer of its own |
| IDEA-82 | Web addresses on the screen open in the browser on Ctrl+click | Asked for ideas 2026-12-26. Nothing opens without the click; shows the address first |
| IDEA-83 | Mouse clicks sent to boards that ask for them (xterm mouse reporting), for the clickable menus of Synchronet and Mystic | Asked for ideas 2026-12-26. Must not get in the way of selecting text: only while the board has turned it on, Shift still selects |
| IDEA-84 | UTF-8 on ANSI boards that send it (newer Mystic and Synchronet boards), chosen per entry | Asked for ideas 2026-12-26. Today ANSI / PC is CP437 only, so such a board shows accents as pairs of odd characters |
| IDEA-85 | Pictures in the terminal: Sixel graphics, which Synchronet and SyncTERM boards use for logos and photos | Asked for ideas 2026-12-26. Large: pixels drawn over the character grid |
| IDEA-86 | RLogin connections, used by Synchronet boards and door-game servers | Asked for ideas 2026-12-26. The BBS-list import skips RLogin boards today |
| IDEA-87 | AVATAR (AVT/0) and PCBoard `@X` colour codes on ANSI boards | Asked for ideas 2026-12-26. First record which boards still send them |
| IDEA-88 | Address book: favourites, your own tags, and a **Recent** list in the menu | Asked for ideas 2026-12-26. BOOK-18 already keeps when each board was last called |
| IDEA-89 | A chat line: type and correct a whole line in a box under the screen, sent on Enter | Asked for ideas 2026-12-26. For chat and message writing on slow boards; a history of lines sent |
| IDEA-90 | A row of buttons under the screen for a board's macros (and the machine's function keys) | Asked for ideas 2026-12-26. Macros are in a menu today |
| IDEA-91 | Carry on a ZMODEM download that was cut off, from where it stopped | Asked for ideas 2026-12-26. First check what happens today when the half file is still in the folder |
| IDEA-92 | A Linux build for ARM (Raspberry Pi 4 and 5): tarball and AppImage | Asked for ideas 2026-12-26. Many retro set-ups are a Pi beside the real machine; needs an ARM runner in CI |
| IDEA-93 | Save the session or the selection as a web page (HTML) in the machine's colours and font | Asked for ideas 2026-12-26. Beside the PNG (EDIT-10) and the text; for posting a screen where it stays selectable |
| IDEA-94 | Host mode: NightCarrier answers one incoming call and shows a small menu (chat, send and receive files) | **Dropped 2026-12-27:** out of scope, NightCarrier calls boards and does not serve one. (Asked for ideas 2026-12-26) |
| IDEA-95 | VT100 / VT220 profile: DEC line-drawing characters, 80 and 132 columns, the keypad and function keys, for boards and public systems run on Unix | Asked about more machines 2026-12-26. ANSI / PC draws these boards with PC characters today; shares the ANSI interpreter |
| IDEA-96 | PLATO terminal: the 512×512 graphics screen of the PLATO services still running on the internet | Asked about more machines 2026-12-26. Large: vector and character graphics, a touch screen, its own keys. First record what the services send |
| IDEA-97 | Bildschirmtext (CEPT): the German videotex standard, for the services that have been brought back | Asked about more machines 2026-12-26. Large: close to Viewdata and Minitel but with redefinable characters and more colours. First find which services are reachable |
| IDEA-98 | NAPLPS: the North American videotex graphics (Telidon, early Prodigy-style pages) | Asked about more machines 2026-12-26. Large, like RIPscrip: drawn shapes. First find boards that send it |
| IDEA-99 | Heath H19 / Z19: VT52 plus its own graphics characters and extra codes, used by CP/M and HDOS boards | Asked about more machines 2026-12-26. A flavour of the VT52 interpreter |
| IDEA-100 | Tandy Model 100: the 40×8 laptop screen and its codes | Asked about more machines 2026-12-26. Small; a few boards keep a Model 100 door. First record what they send |
| IDEA-101 | Teletype: plain upper-case ASCII on an endless roll, 72 columns, with the slow speed to match | Asked about more machines 2026-12-26. Small: the scrollback is the paper; pairs with baud-rate emulation (TERM-17) |
| IDEA-102 | MEGA65: 80×50 PETSCII with its larger palette | Asked about more machines 2026-12-26. Another Commodore model; first check what boards written for it send |
| IDEA-103 | A scripting language for sessions (wait for text, send, branch, notify), and triggers: text from the board runs a macro or sends a reply | Survey of other terminal programs 2026-12-26: Qodem, ZOC (REXX), Icy Term (Lua), BadTerm (Rhai), SyncTERM (Wren), NetRunner. Today: auto-login steps and macros. Large |
| IDEA-104 | ANSI boards in all 256 colours and in 24-bit colour | Survey of other terminal programs 2026-12-26: NetRunner, Icy Term, BadTerm, SyncTERM. Today these are drawn with the nearest of the 16 |
| IDEA-105 | Pictures and sounds a board sends through SyncTERM's extensions (JPEG XL and PPM pictures, sampled sound), kept per board | Survey of other terminal programs 2026-12-26: SyncTERM, Icy Term, BadTerm. Large; goes with IDEA-85 (Sixel) |
| IDEA-106 | IEMSI auto-login: name and password given to boards that ask the IEMSI way | Survey of other terminal programs 2026-12-26: Icy Term. Beside the auto-login steps |
| IDEA-107 | A SOCKS5 proxy per entry, for boards reached through Tor or I2P | Survey of other terminal programs 2026-12-26: Icy Term; Qodem by command line |
| IDEA-108 | SSH sign-in with a key file or the SSH agent | Survey of other terminal programs 2026-12-26: BadTerm, ZOC, SyncTERM. Today: password and keyboard-interactive |
| IDEA-109 | SkyPix: the Amiga boards' graphics and fonts | Survey of other terminal programs 2026-12-26: Icy Term, BadTerm. First find boards that send it |
| IDEA-110 | IGS (Instant Graphics and Sound) on Atari ST boards | Survey of other terminal programs 2026-12-26: Icy Term, BadTerm, SyncTERM. On top of the Atari ST profile |
| IDEA-111 | Atari XEP80: 80-column ATASCII | Survey of other terminal programs 2026-12-26: SyncTERM, Icy Term. Another size of the Atari profile |
| IDEA-112 | BBC Micro Mode 7 as a choice of its own (its keys and font) beside Viewdata | Survey of other terminal programs 2026-12-26: SyncTERM, BadTerm, Icy Term. The screen is Viewdata's; first check what differs |
| IDEA-113 | Doorway mode: every key, function and Alt keys too, sent as PC scan codes for door programs | Survey of other terminal programs 2026-12-26: Qodem, SyncTERM. Needs a key to leave it |
| IDEA-114 | The special screens of door games that have their own terminals (Operation Overkill II and others) | Survey of other terminal programs 2026-12-26: SyncTERM. First find boards that run them |
| IDEA-115 | Import address books from other programs (NetRunner, EtherTerm, MagiTerm, Qodem) and from CSV or JSON | Survey of other terminal programs 2026-12-26: BadTerm, NetRunner. SyncTERM's list is read already (BOOK-13) |
| IDEA-116 | A shared address book: a list read from a web address at start, or the book kept in a synced folder | Survey of other terminal programs 2026-12-26: SyncTERM's web lists, Icy Term, MuffinTerm (iCloud). Read-only entries from the web; nothing sent |
| IDEA-117 | A download folder and an upload folder per board | Survey of other terminal programs 2026-12-26: BadTerm |
| IDEA-118 | Hayes commands when off line: type ATDT and an address to call, with the modem's lights in the status bar | Survey of other terminal programs 2026-12-26: MuffinTerm. For the feel; pairs with the modem sounds (CONN-14) |
| IDEA-119 | Call boards on real phone lines through a software modem over internet telephone (SIP) | Survey of other terminal programs 2026-12-26: SyncTERM's D-Modem. Large; needs a telephone account; beside CONN-07 |
| IDEA-120 | More looks for the screen: the machine's border, PAL or NTSC shape, 9-dot VGA cells, green and amber PC monitors, a monitor bezel, and scale to fit the window | Survey of other terminal programs 2026-12-26: MuffinTerm, BadTerm, SyncTERM. Beside the CRT look (TERM-18) |
| IDEA-121 | Any screen size for ANSI: columns and rows typed in | Survey of other terminal programs 2026-12-26: SyncTERM, Qodem, NetRunner. TERM-22 offers a fixed list |
| IDEA-122 | A hex view of what the board sends, for working out a board that looks wrong | Survey of other terminal programs 2026-12-26: Qodem, ZOC |
| IDEA-123 | Code pages and translation tables per entry (CP850, CP866, KOI8-R and others), in both directions | Survey of other terminal programs 2026-12-26: Qodem, ZOC, Kermit 95. The fonts are IDEA-60; this is which character each byte is, and what your keys send |
| IDEA-124 | Highlight words you choose wherever they appear on the screen | Survey of other terminal programs 2026-12-26: ZOC. The words that notify (TERM-20) could share the list |
| IDEA-125 | Select a block with Alt+drag, and copy the selection as a picture | Survey of other terminal programs 2026-12-26: Icy Term |
| IDEA-126 | Change NightCarrier's own shortcuts | Survey of other terminal programs 2026-12-26: BadTerm, ZOC, Kermit 95 |
| IDEA-127 | Turn an art file into a PNG from the command line, without a window | Survey of other terminal programs 2026-12-26: BadTerm. Uses EDIT-10's drawing |
| IDEA-128 | A kiosk mode for shows: no settings can be changed, nothing saved, one board or a short list | Survey of other terminal programs 2026-12-26: SyncTERM, Qodem's read-only mode |
| IDEA-129 | More transfer choices: ZMODEM with 8K blocks, XMODEM-1K-G, sending a text file line by line, and a transfer run by another program | Survey of other terminal programs 2026-12-26: Icy Term, NetRunner, Qodem, ZOC |
| IDEA-130 | Print the screen or the session | Survey of other terminal programs 2026-12-26: ZOC, Kermit 95 |
| IDEA-131 | An automation door: other programs on this computer (a script, an assistant) can read the screen and send keys, off unless turned on | Survey of other terminal programs 2026-12-26: Icy Term's MCP server, ZOC's AppleScript and DDE. The test-control socket is test builds only |
| IDEA-132 | Open a board's last session from the address book | Survey of other terminal programs 2026-12-26: SyncTERM. Session logs are kept already (EDIT-08) |
| IDEA-133 | A check of every control sequence in SyncTERM's reference against NightCarrier, and the missing ones built: rectangle fill, copy and erase, macros, left and right margins, the board setting the cursor's shape, the speed and the screen size, a status line the board writes, palette changes, bracketed paste | SyncTERM's manual read in full 2026-12-26. TERM-23 did the fonts and 24-bit colour; this is the rest of the list, one row per sequence in a table in `docs/` |
| IDEA-134 | More graphics that boards send: Turbo56K (pictures and sound on Commodore boards), DDO F/X and BIG | SyncTERM's manual read in full 2026-12-26. First find boards that send each |
| IDEA-135 | Prestel telesoftware (CET): downloading programs from Viewdata pages | SyncTERM's manual read in full 2026-12-26. A transfer protocol of the Viewdata profile |
| IDEA-136 | A file browser on SSH boards that offer SFTP, with a queue that carries on next call | SyncTERM's manual read in full 2026-12-26. Synchronet boards; beside the transfer protocols |
| IDEA-137 | Make a password for a new account on a board, and keep it in the keyring | SyncTERM's manual read in full 2026-12-26. Length and kinds of character chosen; goes with auto-login |
| IDEA-138 | A game controller: its buttons as keys of your choice, and its moves reported to boards that ask | SyncTERM's manual read in full 2026-12-26. For door games |
| IDEA-139 | Type a character by its number: Alt and the number pad | SyncTERM's manual read in full 2026-12-26. The character palette (KEY-04) is the other way in |
| IDEA-140 | Telnet switches per entry for boards that get it wrong (no binary mode, negotiate later), and the terminal name sent | SyncTERM's manual read in full 2026-12-26. Today the name follows the machine |
| IDEA-141 | TLS with your own certificate or a shared key, for boards that ask for one | SyncTERM's manual read in full 2026-12-26. Beside CONN-12 |
| IDEA-142 | IPv4 or IPv6 chosen per entry, or both tried at once | SyncTERM's manual read in full 2026-12-26. Today whatever the name gives first |
| IDEA-143 | Address book sorted your way: by name, last call, most calls or date added, with saved orders | SyncTERM's manual read in full 2026-12-26. Goes with IDEA-88 |
| IDEA-144 | Themes for NightCarrier's own windows: your colours, saved and shared as files | SyncTERM's manual read in full 2026-12-26. Beside Dark, Light and System |
| IDEA-145 | Run a door game's own DOS client beside the call (through DOSBox), for boards whose games need one | SyncTERM's manual read in full 2026-12-26. Large and rare; needs the game's client files and a DOSBox on the PC |
| IDEA-146 | Minitel: the Minitel 1B's 80-column mode | From MACH-24. No service met so far uses it |
| IDEA-147 | Minitel: a grey screen, as most Minitels had, as a choice beside the colours | From MACH-24. The greys are documented |
| IDEA-148 | **Bug:** Viewdata's block cursor doesn't show on a cell that has something in it, a space included | From MACH-24, found by reading the code: the font has no inverted characters, so the cell is drawn as it was. Minitel's font has them |
| IDEA-149 | A board's cancel is noticed at once during a YMODEM-G upload over TLS or `wss://` | From the second independent review (2026-12-31). By reading: what is waiting is written before anything is read, so on a slow line the cancel comes late |
| IDEA-150 | A limit on downloads kept in memory because they can't be saved (XFER-15) | From the second independent review (2026-12-31). Each is bounded by its transfer; together they are not |
| IDEA-151 | Settings lock: say so when another copy holds the settings file for more than 10 seconds | From the second independent review (2026-12-31). Today the save goes ahead without the lock |
| IDEA-152 | Address-book import says which entries it left out because their address is there already, and offers to add them | From the second independent review (2026-12-31). Today a board's second entry (as C64 and as PC, say) is dropped and counted as "already in the address book" |
| IDEA-153 | Mail: a lock while two copies change one board's replies at the same moment, as the settings have (SET-23) | Found by reading, 2026-12-31. Each change is made to what's on disk, so only two within a few milliseconds could clash |

---

## 1. Machine profiles (MACH)

One profile per machine: its interpreter, screen, palette, font and keys.
Details and board counts are in [machines-roadmap.md](machines-roadmap.md).

| ID | Feature | Size | Status | Notes |
|---|---|---|---|---|
| MACH-01 | Commodore 64: PETSCII, 40×25, Colodore palette, character ROM from VICE or Settings | L | Done v1.0.0 | Start in the lower/upper-case set; live-tested 2026-11-15 |
| MACH-02 | Atari 8-bit: ATASCII screen editor, 40×24, 16×8 palette, logical lines, font from an OS ROM or `.fnt` | L | Done v1.0.0 | Matches the Atari OS in atari800 (35 streams); live-tested |
| MACH-03 | ANSI / PC: CP437, 80×25, VGA colours, cursor reports, iCE colours, console font | L | Done v1.0.0 | Live-tested on about six boards |
| MACH-04 | ANSI scroll regions and origin mode | M | Done v1.0.0 | Checked against tmux |
| MACH-05 | Amiga ANSI: Latin-1, 8 pens, `$9B` CSI, real bold/italic/underline, Topaz from a Kickstart ROM | M | Done v1.0.0 | IBM PC (CP437) character option per entry; live-tested |
| MACH-06 | Viewdata / Videotex: 40×24 teletext pages, mosaics, double height, hold, flash, Reveal | L | Done v1.0.0 | Built-in SAA5050 font from Bedstead (CC0); live-tested |
| MACH-07 | Commodore VIC-20: 22×23, 8 text colours on 16 backgrounds, its own character ROM | M | Done v1.0.0 | Matches the KERNAL in xvic; live-tested |
| MACH-08 | Commodore Plus/4 / C16: TED's 121 colours, flash, ESC sequences, characters from the KERNAL ROM | M | Done v1.0.0 | Matches the KERNAL in xplus4 (one known logical-line difference); live-tested on Particles! |
| MACH-09 | Commodore PET, 40 columns (4032) and 80 columns (8032): monochrome green, white or amber, tabs, 8032 line codes | M | Done v1.0.0 | Reads C64 PETSCII as C64-style boards send it (see MACH-20); tested by hand on Magnum BBS's PETSCII ports, 40 and 80 columns (2026-11-28); recheck Genetic-PET (g-point.tunk.org:1025), which didn't answer on 2026-11-16 (was IDEA-02) |
| MACH-10 | Commodore C128 80-column: 80×25 PETSCII, the VDC's 16 RGBI colours, underline, flash, tabs, ESC sequences | M | Done v1.0.0 | Tested by hand on Magnum BBS's 80-column PETSCII port (2026-11-28) |
| MACH-11 | Apple II: 40/80 columns, high-bit text, inverse and MouseText, character ROM | M | Done v1.0.3 (#12) | GBBS Pro, Warp Six, ProLine; about 10 boards. Not yet compared with a real Apple in an emulator, and the ROM loader is tested with made-up ROMs only |
| MACH-12 | VT52 interpreter (shared by the Atari ST, CP/M and MSX profiles) | M | Done v1.0.3 (#20) | `crates/vt52`, with a plain VT52 profile (80×24, no wrap, graphics mode, `ESC Z` answered). From DEC's documentation; not compared with an emulator |
| MACH-13 | Atari ST: VT52 with the ST character set from a TOS ROM | M | Done v1.0.3 (#21) | About 5 boards. TOS's VT52 codes (colours, reverse, insert / delete line, erasing, wrap); font from a TOS / EmuTOS ROM by its GEM header, or built in (Hebrew and a few symbols are boxes). Not compared with Hatari: no ROM here |
| MACH-14 | CP/M: ADM-3A / VT52, 80×24 ASCII | S | Done v1.0.3 (#20) | About 5 boards. The ADM-3A codes plus the Kaypro's (insert / delete line, erase, attributes); CP/M boards that use VT52 take the VT52 profile |
| MACH-15 | MSX: VT52 with the MSX character set from a BIOS ROM | S | Done v1.0.3 (#22) | 40 and 80 columns; the BIOS's CHPUT codes, `$01` graphics, international set only; font from the BIOS's `CGTABL` or a 2 KiB file, else built in (10 rare characters boxed). Not compared with openMSX: no ROM here |
| MACH-16 | ZX Spectrum: 32 (or 42/64) columns, 8 colours plus BRIGHT | M | Idea | **Parked by the user 2026-12-30.** Checked first, as planned: the three Spectrum boards that answered send ordinary ANSI or ASCII, the same to a caller that says it's a Spectrum, and no Spectrum terminal codes were found. ANSI / PC suits them. Findings in `docs/machines-roadmap.md`; picked up if a board turns up that sends Spectrum codes |
| MACH-17 | TI-99/4A | S | Idea | **Parked by the user 2026-12-30.** Checked first: the TI boards that answered offer only plain ASCII or ANSI, with no TI codes seen up to their login. ANSI / PC suits them. Findings in `docs/machines-roadmap.md`; picked up if a board turns up that sends TI codes, or for a 40-column TI look |
| MACH-18 | Tandy Color Computer: 32×16 text and block graphics, two kinds of lower case, the CoCo's keys | S | Done (unreleased, #81) | COCONet lays itself out for this screen, in plain ASCII; it's in new address books. Characters, blocks and keys match Color BASIC 1.2 and 1.3 in MAME (`docs/coco-spec.md`). No profile for the older TRS-80s: the one board listed no longer has an address |
| MACH-19 | RIPscrip: vector graphics on top of ANSI | L | Idea | About 1 board |
| MACH-20 | An option to read the PET editor's own codes (`$60`–`$7F` as `$20`–`$3F`; `$95`/`$96`/`$99` as insert line, erase to start, scroll down) | S | Idea | Was IDEA-01. Only worth it if a board written for a real PET turns up. The PET profiles read C64 PETSCII instead. |
| MACH-21 | ANSI music: the tunes some PC boards and doors send play in the background; stopped from the status bar, by hanging up, or turned off in Settings → Sound | M | Done v1.5.0 (#60) | Was IDEA-27. On after updating (decided 2026-12-19). All three of CTerm's codes; `CSI M` still deletes a line when no tune follows. At most five minutes wait to be played |
| MACH-22 | Apple II: ProTERM Special Emulation (cursor positioning and repeats on top of MouseText) | M | Idea | Needs a description of the codes; none is published |
| MACH-23 | Apple II: compare the profile with a real IIe in MAME, like the Atari and Commodore oracles | S | Idea | Needs the user's own Apple IIe ROMs |
| MACH-24 | Minitel: French Télétel pages, 40×25, with mosaics, four sizes of text, zones, the named keys and the answers services ask for | M | Done (unreleased, #80) | Was IDEA-43. From the published Minitel 1B specification; greeting pages of four live services drawn. Its WebSocket calls carry no Telnet. MiniPAVI is in new address books (`docs/minitel-spec.md`) |
| MACH-25 | ANSI: rows and cells left by scrolling, inserting and deleting take the current background | S | Done (unreleased, #87) | From the second independent review (2026-12-31). CTerm's manual says so. Not on the Amiga, whose own rule isn't known here |
| MACH-26 | CP/M (Kaypro) underline shows on screen, and MSX DEL rubs out to the left | S | Done (unreleased, #87) | From the second independent review (2026-12-31). `machines::needs_underline` decides for the screen and the PNG alike |

## 2. Connections (CONN)

| ID | Feature | Size | Status | Notes |
|---|---|---|---|---|
| CONN-01 | Raw TCP sessions (the default, for PETSCII boards) | M | Done v1.0.0 | |
| CONN-02 | Connect from the command line: `host:port` or `telnet://host:port` | S | Done v1.0.0 | A matching book entry's machine is used (added with the later profiles) |
| CONN-03 | Opt-in Telnet: binary mode, TTYPE, NAWS, server echo | M | Done v1.0.0 | Terminal type per machine; transfers verified over Telnet |
| CONN-04 | Local echo per entry | S | Done v1.0.0 | |
| CONN-05 | Macros and auto-login | M | Done v1.0.3 (#18) | Auto-login steps per entry (wait for a prompt, send a reply with `{user}` / `{password}`); macros on Alt+1 … Alt+0. Prompts match on raw bytes for every machine (top bit dropped, case ignored, colour codes and ANSI escapes skipped) |
| CONN-06 | SSH connections (many Synchronet and Mystic boards offer SSH) | M | Done v1.0.3 (#11) | Was IDEA-20. russh (ring); host keys trusted on first use; password asked, never stored |
| CONN-07 | Serial-port connections, for real modems, WiFi modems and null-modem cables | M | Idea | Was IDEA-21. |
| CONN-08 | Keep auto-login passwords in the desktop keyring (Secret Service), not in the config file | S | Done v1.0.3 (#18) | Was IDEA-24. `keyring` 4 (zbus Secret Service on Linux, Credential Manager on Windows), on background threads; moved when an entry's address or user changes, deleted with the entry |
| CONN-09 | Dial queue: call ticked boards in turn until one answers, for a number of rounds with a pause between; **Keep trying** on the failed-call notice redials one board | S | Done v1.4.0 (#30) | Was IDEA-38. 30 s per call; a hang-up within 10 s of answering counts as busy; Alt+H or calling a board by hand stops it; a notification when one answers. Checked live against local refusing, busy and answering boards |
| CONN-10 | Cancelling an SSH login, or not trusting a host key, hangs up quietly instead of showing the failed-call notice | S | Done v1.4.0 (#32) | Found by the whole-app tests (TEST-10) |
| CONN-11 | Connect timeout: give up on a board that doesn't answer after 30 s (was 120), set in Settings → Calls (5 s to 5 min); over SSH it lasts until the host key, and the dial queue follows it | S | Done v1.4.0 (#33) | Was IDEA-34 (decided 2026-12-13: 30 s plus a setting) |
| CONN-12 | Telnet over TLS ("telnets", usually port 992): a protocol of its own in the editor and Quick connect, `telnets://` on the command line; a certificate no authority vouches for is asked about once and remembered per board, as SSH host keys are | M | Done v1.4.0 (#43) | Was IDEA-39 |
| CONN-13 | WebSocket addresses, for boards that only open a web port (fTelnet, Synchronet's and ENiGMA's WebSocket services): a WebSocket protocol whose address is a `ws://` or `wss://` URL, Telnet inside; `wss://` has CONN-12's certificate rules; offers the `binary` subprotocol and calls again without it if the server names none | M | Done v1.4.0 (#44) | Was IDEA-40 |
| CONN-14 | Optional modem sounds while a board is called: dial tone, its number, ringing, then a handshake or a busy signal | S | Done v1.5.0 (#61) | Was IDEA-56. Off until turned on (Settings → Sound). Made from tones, not a recording; each board always has the same made-up 555 number; the call never waits for the sound |
| CONN-15 | A password in the keyring stays while any address-book entry still logs in with it | S | Done (unreleased, #83, #86) | From the independent review of 2026-12-31. Entries for one board with one user name share a password; deleting or changing one no longer takes it from the others, and an entry changed to a login another one has takes on its password (#86) |
| CONN-16 | The window never waits for the line, and what waits both ways has a limit: a board that stops reading, floods, or sends one huge WebSocket message can't freeze NightCarrier or fill the memory | M | Done (unreleased, #84) | From the independent review of 2026-12-31. `app/src/line.rs`, `net.rs`. A thread writes; past 1 MB unread, more is refused ("the board isn't reading"). 128 pieces of 4 KB wait for the window, then the board does. Hanging up shuts the socket after 2 s if the board has the thread stuck (on Windows that thread then lasts until the board hangs up; nothing waits for it). The Active capture keeps the last 64 MB |

## 3. Address book (BOOK)

| ID | Feature | Size | Status | Notes |
|---|---|---|---|---|
| BOOK-01 | Address book in the `.ccgbbs` format, with screenshot previews | M | Done v1.0.0 | Byte-identical round trip |
| BOOK-02 | Import another terminal program's config file | S | Dropped | Never used by the app; removed in the public-release clean-up |
| BOOK-03 | Edit entries: new, edit, delete, reorder, checks before saving | M | Done v1.0.0 | Save / Discard / Cancel on close |
| BOOK-04 | Per-machine colour pickers with a preview | S | Done v1.0.0 | |
| BOOK-05 | Use the current screen as an entry's screenshot | S | Done v1.0.0 | |
| BOOK-06 | Import / export one entry as `.ccgbbs` | S | Done v1.0.0 | A C64 format: other machines' entries get an extra `machine` field that only NightCarrier understands (see BOOK-10) |
| BOOK-07 | List grouped by machine, with a filter | S | Done v1.0.0 | |
| BOOK-08 | Resizable entry list, long names truncated | S | Done v1.0.0 | |
| BOOK-09 | Quick connect with its own machine choice | S | Done v1.0.0 | |
| BOOK-10 | Import / export entries for every machine (Atari, ANSI / PC, Amiga, Viewdata and the Commodores) in NightCarrier's own address-book file format; `.ccgbbs` stays for exchanging C64 entries with other C64 terminal programs | M | Done v1.0.3 (#14) | Requested 2026-11-27. `.ncbook`: JSON with the `.ccgbbs` fields per entry; a C64 entry still exports as `.ccgbbs` by default |
| BOOK-11 | Export a whole machine group, or the entire address book, to one file, and import such a file (adding its entries, without duplicates) | M | Done v1.0.3 (#14) | Uses BOOK-10's format. Requested 2026-11-27. Duplicates are boards with the same address and port; incomplete entries are skipped too |
| BOOK-12 | Board status: check which address-book entries answer, and show when each was last called | S | Done v1.0.3 (#9) | Was IDEA-22. Connects and hangs up at once; last-called times are kept in the config, by host and port |
| BOOK-13 | Import public BBS lists (the Telnet BBS Guide, SyncTERM's list) into the address book, choosing the machine per board | M | Done v1.0.3 (#10) | Was IDEA-23. Reads `syncterm.lst` (the Telnet BBS Guide's zip has one); machine guessed from SyncTERM's screen mode, else ANSI |
| BOOK-14 | My notes per entry (handle, login hints, doors), separate from the description that lists fill in: in the details, the list's hover text and the filter, and in a window beside the terminal during a call | S | Done v1.4.0 (#30) | Was IDEA-44. `notes` in the entry, written only when set; exported with the entry |
| BOOK-15 | The address book fits a small window (800 × 600) instead of running off its bottom edge | S | Done v1.4.0 (#32) | Found by the whole-app tests (TEST-10) |
| BOOK-16 | BBS-list import guesses the machine from the Telnet BBS Guide's full listing beside `syncterm.lst`: the software each board runs (Image BBS, AmiExpress, GBBS Pro…), and for shared or custom software the board's name and description | M | Done v1.4.0 (#39) | Was IDEA-59 (TEST-10: the December 2026 `syncterm.lst` has no screen modes, so all 1,169 boards came in as ANSI). `crates/book/src/guide.rs`; `examples/guide_machines.rs` shows the guesses for a real download (149 boards) |
| BOOK-17 | Starter boards for more machines in a new address book: one each for ANSI, Atari 8-bit, Amiga, Apple II, Atari ST and Viewdata, besides the four C64 boards | S | Done v1.4.0 (#40) | Was IDEA-35 (2026-12 review, #29). Chosen from the December 2026 guide, all answering; existing books don't change. `starter_boards_answer` (on demand) calls each one, greeting only |
| BOOK-18 | An online timer in the status bar, and call statistics per board (calls that got through, total time) in the address book's details | S | Done v1.4.0 (#41) | Was IDEA-45; builds on BOOK-12's last-called times. `callStats` in the settings file, by address and port. Also fixes the status bar running its items into each other at 800 px or a large text size (found by the new look test) |
| BOOK-19 | Offer the screen you hang up on as the entry's preview: after a call of 10 seconds or more that you end, for an entry with no preview, once per board | S | Done v1.4.0 (#42) | Was IDEA-46 (BOOK-05 is by hand). Not when the board hangs up (its goodbye screen). `previewAsked` in the settings file |
| BOOK-20 | A board in the address book twice: notes and the preview offer go to the entry called | S | Done (unreleased, #86) | From the second independent review (2026-12-31). `App::entry_index`: address and port, then the name and machine most like the call |

## 4. Terminal display (TERM)

| ID | Feature | Size | Status | Notes |
|---|---|---|---|---|
| TERM-01 | Infinite-scrollback screen, with the cursor confined to the bottom screen | M | Done v1.0.0 | |
| TERM-02 | Clear screen leaves a separator line in the history | S | Done v1.0.0 | |
| TERM-03 | Fixed-screen option | S | Done v1.0.0 | |
| TERM-04 | Display scale, per machine | S | Done v1.0.0 | |
| TERM-05 | Fonts from the user's ROMs (never bundled), with approximate characters as a fallback | M | Done v1.0.0 | Search paths per machine; a warning in Settings when none is found |
| TERM-06 | Cursor shape per machine (a light purple bar for the C64, a block elsewhere) | S | Done v1.0.0 | |
| TERM-07 | Menus that follow the current machine | S | Done v1.0.0 | |
| TERM-08 | Dark / Light theme | S | Done v1.0.0 | |
| TERM-09 | **View → Session Text** (Alt+E): the whole session, scrollback and screen, as plain text in a window of its own beside the live screen, following the board; select, **Copy all** or **Save as text…** | M | Done v1.4.0 (#51) | README nice-to-have. **Decided 2026-12-14:** a separate window with the whole session as selectable plain text, beside the live screen, that can be saved to a file. A real second window (egui viewport) where the system allows one; only the rows in view are built, so a full 100,000-row scrollback stays quick |
| TERM-10 | 5× and 8× scaling | S | Done v1.0.3 (#23) | View menu and Settings |
| TERM-11 | Cursor blink | S | Done v1.0.3 (#16) | 400 ms on and off, restarting on output or typing; Settings → Display |
| TERM-12 | Bell | S | Done v1.0.3 (#16) | A screen flash, plus a taskbar alert in the background; `$07`, `$FD` on the Atari, none on Viewdata. The beep is TERM-28 |
| TERM-13 | Remember the window size | S | Done v1.0.3 (#16) | Maximised state only on Windows (Hyprland calls floating windows maximised); tiling window managers choose the size themselves |
| TERM-14 | Built-in font for the Commodore machines (Unscii, public domain), so no ROMs are needed; a Built-in choice in Settings | M | Done v1.0.0 | Was IDEA-05. Found ROMs stay the default. Line art and shades adjusted for PETSCII |
| TERM-15 | Built-in fonts for the Atari, ANSI / PC and Amiga | M | Done v1.0.0 | Was IDEA-05. From Unscii; our own ATASCII ESC symbol and four CP437 glyphs (☼ ⌂ ∙ ⌐) |
| TERM-16 | Scrollback keeps the most recent 100,000 rows, so a long or flooding session can't use unbounded memory | S | Done v1.0.0 | A selection moves with its text |
| TERM-17 | Baud-rate emulation: show incoming text at 1200–19200 baud for the original feel | S | Done v1.0.3 (#23) | Was IDEA-15. Settings → Display → Modem speed; transfers unaffected |
| TERM-18 | CRT look: optional scanlines, glow and screen curvature | M | Done v1.0.3 (#25) | Was IDEA-16. Scanlines, glow and a vignette, each a Settings checkbox; real curvature needs a shader (IDEA-32) |
| TERM-19 | Several sessions at once, in tabs | L | Idea | Was IDEA-25. |
| TERM-20 | Desktop notifications: a download finished, or chosen words appeared (e.g. your name, a sysop page) | S | Done v1.0.3 (#18) | Was IDEA-26. Only while in the background; `notify-rust` over zbus; a word at most every 30 s |
| TERM-21 | Full screen (F11, View → Full screen), hiding the menu and status bars | S | Done v1.4.0 (#30) | Was IDEA-50. The status bar comes back during a transfer or dial queue; a reminder of F11 for 4 s; the saved window size ignores full screen. Checked on Hyprland |
| TERM-22 | Bigger ANSI screens per entry: **Screen size** in the editor (80×25, 80×30, 80×43, 80×50, 80×60, 132×25, 132×37, 132×52), told to the board through Telnet NAWS, the SSH terminal request and cursor-position reports | M | Done v1.4.0 (#45) | Was IDEA-41. The Amiga flavour stays 80×25 |
| TERM-23 | SyncTERM's CTerm extensions: fonts switched by escape sequence (Commodore 64/128, Atari, Topaz, Prestel, Atari ST) and sent by the board, the device-attribute and font-state answers, CTerm's bold/blink font modes and 24-bit colour; control strings never print | L | Done v1.4.0 (#46) | Was IDEA-42. The code-page fonts (IDEA-60), MicroKnight, mO'sOul and P0T NOoDLE (IDEA-61) aren't included; ANSI music is MACH-21 |
| TERM-24 | A **System** theme that follows the desktop's light or dark setting, live; the default for new settings | S | Done v1.4.0 (#47) | Was IDEA-33. On Linux the desktop portal's `color-scheme` over D-Bus (winit never asks under Wayland), elsewhere the window toolkit's report; then Dark. **Decided 2026-12-14:** new installs start on System, saved Dark or Light stays |
| TERM-25 | Reduced motion: Settings → Display → **Motion** (Follow desktop, Reduce, Full). Reduced, flashing text and the cursor stay steady, egui doesn't animate, and the bell shows **🔔 Bell** in the status bar for 2 s instead of the flash (the status bar comes back in full screen) | S | Done v1.4.0 (#48) | Was IDEA-51. Linux: the portal's `reduced-motion`, GNOME's `enable-animations` or KDE's `AnimationDurationFactor`, live; the Mac: `defaults read com.apple.universalaccess reduceMotion` every 5 s; Windows: Settings only (IDEA-62) |
| TERM-26 | Screen reader: what the board sends is read aloud once it stops sending (the newest 4,000 characters of a flood), **View → Read Screen Aloud** (Alt+L) reads the whole screen, the terminal hands its text to the screen reader row by row, and every control has a name | M | Done v1.4.0 (#49) | Was IDEA-52. Through egui's AccessKit (AT-SPI on Linux, UI Automation on Windows, the Mac's accessibility); nothing runs unless a screen reader asks. **Decided 2026-12-14:** new lines read as they arrive, the whole screen on request. `tools/a11y-test/run.sh` listens over real AT-SPI |
| TERM-27 | **Alt+Enter** toggles full screen on Windows, as F11 does | S | Done v1.5.0 (#58) | Was IDEA-65. Windows only: elsewhere desktops use Alt+Enter themselves. Neither key reaches the board, and a held key toggles once |
| TERM-28 | An audible bell: a short beep when the board rings the bell, as well as the flash; Settings → Sound has the volume and a switch | M | Done v1.5.0 (#59) | Was IDEA-30. On after updating (decided 2026-12-19) unless the bell is off; bells within 0.4 s of each other are one beep. No sound library is linked on Linux, so the program starts without one |
| TERM-29 | Bug: on Windows, a window closed maximised came back at its old size but marked as maximised | S | Done v1.6.0 (#77) | Found 2026-12-29 on Windows 11 (hand check 21). eframe applies the size after maximising, so the window is maximised just after it opens instead |
| TERM-30 | Session Text starts again with each new screen | S | Done (unreleased, #86) | From the second independent review (2026-12-31). It could keep the first lines of the session or art file before |

## 5. Selection, clipboard and buffer (EDIT)

| ID | Feature | Size | Status | Notes |
|---|---|---|---|---|
| EDIT-01 | Mouse selection, across rows and into the history; double-click selects a word | M | Done v1.0.0 | |
| EDIT-02 | Copy as text, or as the machine's own bytes (PETSCII base64, ANSI, …) | S | Done v1.0.0 | |
| EDIT-03 | Save the selection as SEQ (or the machine's format) | S | Done v1.0.0 | |
| EDIT-04 | Paste to BBS: converted to the machine's characters, paced, cancellable | M | Done v1.0.0 | Speed in Settings |
| EDIT-05 | Buffer stash and replay | S | Done v1.0.0 | |
| EDIT-06 | Buffer load / save as `.seq` | S | Done v1.0.0 | |
| EDIT-07 | Replay a `.seq` file from the command line | S | Done v1.0.0 | |
| EDIT-08 | Session logging: save each session's raw bytes to a file automatically, for replay later | S | Done v1.0.3 (#16) | Was IDEA-11. Off by default; what reaches the screen, one file per session, named after the board and the UTC time |
| EDIT-09 | Find in scrollback (Ctrl+F style, but on a key that doesn't clash with the C= key) | S | Done v1.0.3 (#16) | Was IDEA-12. Alt+F; newest match first; matches don't span rows |
| EDIT-10 | Save the screen as a PNG in the machine's own colours and font | S | Done v1.0.3 (#23) | Was IDEA-13. Edit menu; drawn from the cells with the machine font, uncompressed PNG with no new crate |
| EDIT-11 | Art viewer: open `.seq`, `.ans` and `.vdt` files from the file manager, with SAUCE information (title, author, width, iCE colours) for ANSI art | M | Done v1.0.3 (#24) | Was IDEA-14. Machine by extension; SAUCE (with comments) read and kept off the screen, iCE flag honoured; the desktop entry passes the file (`%f`) |
| EDIT-12 | Esc closes the Find bar instead of sending ESC to the board | S | Done v1.4.0 (#32) | Found by the whole-app tests (TEST-10) |
| EDIT-13 | File managers offer "Open with NightCarrier" for art files: a shared-mime-info package for the art types, named in the desktop entry and installed by every package | S | Done v1.4.0 (#32) | Found by `tools/desktop-test/run.sh` (TEST-10); EDIT-11 had only passed the file (`%f`) |
| EDIT-14 | Double-click takes one word on every machine | S | Done (unreleased, #86) | From the second independent review (2026-12-31). The machine says what a blank cell is; before, five of them took the whole line |
| EDIT-15 | On a Mac, Cmd+C and Cmd+V copy and paste, and nothing typed with Cmd is sent | S | Done (unreleased, #86) | From the second independent review (2026-12-31). egui makes the same event of Cmd+C there as of Ctrl+C elsewhere; tried only with made-up key events, not on a Mac |

## 6. File transfers (XFER)

| ID | Feature | Size | Status | Notes |
|---|---|---|---|---|
| XFER-01 | XMODEM receive (CRC with checksum fallback, 1K blocks) | M | Done v1.0.0 | |
| XFER-02 | XMODEM and XMODEM-1K send | S | Done v1.0.0 | |
| XFER-03 | Punter receive (C64) | M | Done v1.0.0 | |
| XFER-04 | Punter send (C64) | M | Done v1.0.0 | |
| XFER-05 | ZMODEM batch download into the Downloads folder, auto-start, no overwriting | M | Done v1.0.0 | Checked against lrzsz |
| XFER-06 | ZMODEM upload | M | Done v1.0.0 | |
| XFER-07 | Save the received file; prompt after receive; strip `$1A` padding | S | Done v1.0.0 | |
| XFER-08 | Cancel, then discard input for two seconds | S | Done v1.0.0 | |
| XFER-09 | Received files are limited to 256 MiB; a larger one fails and cancels the transfer | S | Done v1.0.0 | XMODEM, Punter and ZMODEM |
| XFER-10 | Multi-Punter: the C64's batch version of Punter, used by many C64 boards' file sections | M | Done v1.0.3 (#17) | Was IDEA-17. The CCGMS framing (TAB header, `NAME,P`, Ctrl-D end), taken from CCGMS's published source; downloads start on a header. Not yet checked against a real C64 terminal |
| XFER-11 | YMODEM (batch) and YMODEM-G transfers | M | Done v1.0.3 (#19) | Was IDEA-18. Checked against lrzsz `sb` / `rb` (128 and 1K blocks, YMODEM and YMODEM-G, empty and exact-1K files); a sender that hangs up after the last file ends the batch |
| XFER-12 | Drag a file onto the window to upload it with the board's protocol | S | Done v1.0.3 (#16) | Was IDEA-19. Asks for the protocol unless the board waits for a ZMODEM upload. winit 0.30 has no file drops on Wayland, so only Windows, X11 (and macOS) |
| XFER-13 | Open a finished download in another program: C64 programs and disks in VICE, C64 archives in Sector64, Atari programs and disks in atari800 | S | Done v1.6.0 (#68) | Was IDEA-48. A status-bar button for a minute, and Transfer → Open Downloaded File; programs are found or chosen in Settings → Transfers. Nothing starts without a click. Not in the Flatpak, whose sandbox can't start other programs |
| XFER-14 | Kermit transfers, both ways: batches, long packets, a download starts by itself | M | Done v1.6.0 (#69) | Was IDEA-36. Checked against C-Kermit 9.0.302 and G-Kermit 2.01, 32 runs (`tools/kermit-test/run.sh`): each block check, short and long packets, 7-bit lines, no attributes, no repeat counts, damaged lines. Files travel byte for byte; no sliding windows (IDEA-70) or server commands |
| XFER-15 | A download that can't be saved is kept, and a window asks where to put it; names the system can't take are changed as little as needed | S | Done (unreleased, #83) | From the independent review of 2026-12-31. `app/src/app/unsaved.rs`. Names are cut to 240 bytes with their extension; characters and device names Windows forbids are replaced there, or where a Linux folder refuses them. A file cut short by a full disk is removed |
| XFER-16 | Transfers: a file Kermit's receiver refuses counts as not sent, YMODEM-G uploads wait for a slow line, and no download starts by itself during a paste | S | Done (unreleased, #84) | From the independent review of 2026-12-31. `Transfer::skipped` covers Kermit, so refused mail replies still wait. YMODEM-G is handed over in 16 KB pieces, and its end is waited for by the size of the file (a minute, plus the time at 9,600 bps, for up to 4 MB) |

## 7. Keyboard (KEY)

| ID | Feature | Size | Status | Notes |
|---|---|---|---|---|
| KEY-01 | C64 Positional and Hybrid keymaps (Left Ctrl = C=, Tab = CTRL) | M | Done v1.0.0 | egui can't tell Left from Right Ctrl |
| KEY-02 | Keys per machine (Atari, ANSI, Amiga, Viewdata, …) | M | Done v1.0.0 | Added with each profile |
| KEY-03 | Help → Keyboard lists each machine's keys | S | Done v1.0.0 | |
| KEY-04 | **View → Character Palette** (Alt+G): every character the machine shows for one byte, in its own font and current character set, to click and send; pointing at one shows its byte and the key that types it | M | Done v1.4.0 (#50) | Was IDEA-47. Worked out by asking a fresh copy of the machine (each byte on an empty screen, each key with Shift and Ctrl as the app presses it), so every profile has one; a character two bytes draw is listed once, under the byte a key sends |

## 8. Settings and packaging (SET)

| ID | Feature | Size | Status | Notes |
|---|---|---|---|---|
| SET-01 | Settings window: fonts per machine, transfers, paste speed, scale, theme, reset to defaults | M | Done v1.0.0 | |
| SET-02 | Per-user install script, desktop entry and icon | M | Done v1.0.0 | Builds with `--locked` |
| SET-03 | `run.sh` to build and launch | S | Done v1.0.0 | |
| SET-04 | Settings shows one machine's scale, keyboard and font at a time, picked from a menu (starting with the one in use) | S | Done v1.0.0 | Was IDEA-10 |
| SET-05 | Prebuilt x86_64 Linux tarball with install/uninstall scripts, built and checked on clean Ubuntu, Debian, Fedora and Arch by the release workflow | M | Done v1.0.0 | Was IDEA-04 |
| SET-06 | AppImage, built and checked on clean systems with the tarball, attached to each release | M | Done v1.0.2 (#4) | `packaging/build-appimage.sh`; appimagetool 1.9.1 and the static type2 runtime, pinned by SHA-256 |
| SET-07 | AUR packages: `nightcarrier-bin` (the release tarball) and `nightcarrier` (built from source) | S | Doing (#5) | PKGBUILDs in `packaging/aur`, both built with makepkg for 1.0.1; publishing needs an AUR account |
| SET-08 | Release docs: a shorter README with screenshots and credits, `docs/manual.md`, `CHANGELOG.md` | S | Done v1.0.0 | Was IDEA-07. Screenshots use original demo screens and the built-in fonts |
| SET-09 | Windows build: a zip with `nightcarrier.exe` (icon built in, no console window, Direct3D through wgpu), built and started on a clean Windows by the release workflow | M | Done v1.0.2 (#6) | Was IDEA-28 (with macOS, now SET-12). Settings and ROMs in `%APPDATA%\NightCarrier`; no installer yet; unsigned |
| SET-10 | Flatpak / Flathub package | M | Done v1.0.3 (#26) | Was IDEA-29. A bundle built from the tarball and checked (installed and run under Xvfb) in release.yml; app id io.github.gsargent70.NightCarrier. Putting it on Flathub (a pull request to flathub/flathub, building from source with vendored crates) is the user\'s decision |
| SET-11 | Official logo and icon in `assets/`, used for the window and app-menu icons, plus cover and social banners and website favicons with Windows tiles | S | Done v1.0.1 (#1) | `tools/assets/make_assets.py` makes the favicons, banners and window icon; the README shows the logo |
| SET-12 | macOS build | L | Done v1.0.3 (#27) | Universal NightCarrier.app (ad-hoc signed, not notarized), built and tested on macos-15 and started on Apple Silicon and Intel runners in release.yml. Split from SET-09. The settings paths need `~/Library/Application Support`; Sector64 ships an unsigned one |
| SET-13 | Release review (2026-12): brand colours from the logo, text size, Reset appearance, a notice with Try again when a call fails, Alt+D / Alt+H, Help → Manual, a centred screen, clearer address-book buttons, and Settings that show all their sections | M | Done v1.4.0 (#29) | Measured first: every view draws in under 3 ms and the first frame comes 80–100 ms after launch, so no speed work. `app.rs` split into `app/transfer.rs`, `files.rs`, `menus.rs` and `control.rs`. egui no longer zooms the window on Ctrl+Plus / Minus / 0 (those keys go to the board) |
| SET-14 | Settings fits the screen with a deep download folder: the folder is shown by its last folders, the full path on hover | S | Done v1.4.0 (#32) | Found by the whole-app tests on macOS 14, whose temporary folders are deep (TEST-10) |
| SET-15 | Update checker, step 1: Help → Check for Updates… asks GitHub and itch.io for the newest version and shows its notes and where to get it (itch app, Flatpak, package manager or the download page); a first-run question turns on checks by themselves (never, each start, daily, weekly, monthly), which speak only for an unskipped new version and never during a call | M | Done v1.4.0 (#34) | Was IDEA-58 (2026-12-04 ideas round), and covers IDEA-54 (say when a release is out). **Decided 2026-12-13:** off until the user says yes in the first-launch question; check both GitHub and itch.io (downloads still from GitHub) |
| SET-16 | Update checker, step 2: Download and install on Linux (tarball, AppImage) and Windows: minisign-signed release files (CI signs, the app has the public key built in), verified at once, files swapped when NightCarrier quits, rolled back on any failure; never during a call or transfer; Flatpak, AUR and the itch app keep notifying only | M | Done v1.4.0 (#35) | Decided 2026-12-13: verify now, swap on quit; a new NightCarrier-only signing key (the user makes it; `packaging/minisign.pub`) |
| SET-17 | Update checker, step 3: Download and install on macOS: the whole NightCarrier.app replaced in two renames (its signature stays whole), under whatever name it has | S | Done v1.4.0 (#36) | After SET-16 |
| SET-18 | Code review (2026-12-13): the terminal view and keyboard moved out of `app.rs` (1,708 lines down to 1,370 with the update checker in); Transfer → Open Download Folder and Open buttons for the download and log folders; a batch download's notice says where the files went; the dial queue counts a started transfer as an answer and notifies when it gives up; a test that every character in the interface's text exists in its fonts (five "→" drew as boxes); the windows' state grouped so a new window must say whether it blocks typing; status, warning and error text readable in both themes (Light was 2:1) | M | Done v1.4.0 (#37) | Measured: 77 MB of ANSI fed in 0.27 s, Find over it 0.07 s, frames under 1 ms except the address book with 2,000 entries (5.8 ms; left alone, see the review report). |
| SET-19 | Portable mode: an empty file named `portable` beside the program (or in the Linux release folder) keeps settings, the address book, logs and ROMs in a `data` folder beside it, for a USB stick; About says so | S | Done v1.4.0 (#52) | Was IDEA-53. **Decided 2026-12-14:** settings, the address book and data go in the folder; saved passwords stay in each computer's own password store (asked for again on another PC), never on the stick. Download and Install leaves `portable` and `data` alone |
| SET-20 | `nightcarrier --version` and `--help`, printed without opening a window; an unknown option or a second file is refused by name (exit code 2), and `--` ends the options | S | Done v1.5.0 (#57) | Was IDEA-66. `app/src/cli.rs`. A Windows release build has no console, so there the text is a message box. The release check runs `--version` on each Linux with no display |
| SET-21 | A settings file with a mistake in it never costs the address book: everything readable is used, a window names the rest, and the file is kept as `config-kept-DATE.json` before anything is saved over it | S | Done v1.5.0 (#66, #67) | Was IDEA-67, from the v1.5 review. `crates/book/src/rescue.rs`. A board whose `ssh`, `tls` or `telnet` can't be read is left out (never called without its encryption), and login steps are kept whole or not at all, with the user name they send. On that start a `host:port` on the command line is called only if it's in the book. If the file can't be copied, nothing is saved that time |
| SET-22 | Bug: on a fresh Windows, NightCarrier didn't start ("VCRUNTIME140.dll was not found"). The program now carries Microsoft's C runtime itself | S | Done v1.6.0 (#77) | The v1.4.0 and v1.5.0 zips have it, and earlier ones were built the same way. Found 2026-12-29 on a new Windows 11; CI's Windows has the DLL, so its start check passed. `packaging/build-windows.sh` now refuses a program that needs it |
| SET-23 | Two open copies of the program never undo each other's changes to the settings and address book, and a save is on the disk before it replaces the old file | M | Done (unreleased, #83) | From the independent review of 2026-12-31. `crates/book/src/shared.rs`: each save puts only what this copy changed into the file as it is now, under a lock (`config.json.lock`), on a thread of its own (`app/src/saver.rs`). A copy shows the other's changes when it's next started |
| SET-24 | The updater only replaces the AppImage it runs from, never one that started it | S | Done (unreleased, #85) | From the independent review of 2026-12-31. `install::own_appimage`: `$APPIMAGE` counts only when the program is inside `$APPDIR`. CI also runs the keyring tests now |

## 9. Test tools (TEST)

| ID | Feature | Size | Status | Notes |
|---|---|---|---|---|
| TEST-01 | Test-control socket (feature `test-control`) for GUI tests without keystrokes | M | Done v1.0.0 | |
| TEST-02 | Transfers checked against CCGMS 2017 in VICE | M | Done v1.0.0 | `docs/testing-with-vice.md` |
| TEST-03 | Black-box screen comparisons against another C64 terminal program | M | Dropped | Kept privately; not part of the public repository |
| TEST-04 | Atari screen-editor oracle (atari800) | M | Done v1.0.0 | |
| TEST-05 | ANSI oracle against tmux | S | Done v1.0.0 | |
| TEST-06 | Commodore KERNAL oracle (VIC-20, Plus/4, PET, C128 80 columns) in VICE | M | Done v1.0.0 | |
| TEST-07 | `transfer_peer`, a local test BBS | S | Done v1.0.0 | |
| TEST-08 | Fuzzer for the interpreters, Telnet, transfers, font parsers and address book (`crates/fuzz`) | M | Done v1.0.0 | Was IDEA-06. Stable Rust, no extra crates; a short run is in `cargo test`. Found a PSF font crash |
| TEST-09 | CI on GitHub: fmt, both clippy runs (warnings as errors) and all tests on every PR and on `main` | S | Done v1.0.0 | Was IDEA-03. Rust 1.90, Ubuntu 24.04 |
| TEST-10 | Whole-app tests: drive the real `App` with egui_kittest against fake and in-process boards (keys, calls, dial queue, SSH, YMODEM/ZMODEM with lrzsz, layout at every text size, find, logs, macros, notifications, art, PNG, keyring, Open with) so most hand checks run in CI | L | Done v1.4.0 (#32) | `app/src/app/gui_tests/`; private-keyring, desktop and PNG checks in `tools/` |
| TEST-11 | The tests run on a Mac after every merge | S | Done (unreleased, #86) | From the second independent review (2026-12-31). Only a release's own build did before, once its tag was out. Not on pull requests: GitHub is often short of Macs |

## 10. Offline mail (MAIL)

| ID | Feature | Size | Status | Notes |
|---|---|---|---|---|
| MAIL-01 | QWK packets read and reply packets written (`crates/qwk`): ZIP packets, long names and subjects (QWKE lines and Synchronet's `HEADERS.DAT`), UTF-8 messages, bulletins | M | Done v1.6.0 (#72) | Was IDEA-37, first part. `docs/qwk.md`. Checked against a separate Python reader and writer (`tools/qwk-test/run.sh`, in CI) and fuzzed; not yet against a real board's door |
| MAIL-02 | Offline Mail window (Alt+O): a downloaded packet offered in the status bar or opened from a file, mail to you first, conferences with what's new, bulletins; packets kept and joined per board | M | Done v1.6.0 (#73) | Was IDEA-37, second part. Whole-app tests download a packet from a local board with lrzsz. Hand check 46 (a real board's packet) |
| MAIL-03 | Replies and new messages written off line (quoted, private, long subjects where the board takes them), kept under To Send until they reach the board; the reply packet offered when the board asks for a ZMODEM upload, or sent with any protocol, or saved as a file | M | Done v1.6.0 (#74) | Was IDEA-37, third part. Whole-app tests upload the packet to lrzsz and read it back by the published layout. Hand check 47 (a real board takes it) |
| MAIL-04 | Mail belongs to its address-book board: a call offers only that board's replies, and the mail window shows the entry, can change it, and calls it | M | Done (unreleased, #82) | Was IDEA-78. Kept in each board's `state.json` by address, as call history is; learned from a download or the first replies sent. Mail from before is offered anywhere until its board is known. Auto-login steps can go on to the board's QWK download; the one-click mail run is IDEA-80 |
| MAIL-05 | Open a `.qwk` file from the command line or the file manager's Open With | S | Done (unreleased, #82) | Was IDEA-74. Two copies of the program can now easily have one board's mail open, so saves change what's on disk rather than write back what was loaded (`Board::change`) |
| MAIL-06 | A message being written survives closing the window, quitting and a crash | S | Done (unreleased, #83) | From the independent review of 2026-12-31. Kept as `draft` in the board's `state.json` until it's kept to send or discarded; a reply opened and left unchanged isn't kept |
| MAIL-07 | A mail packet with tens of thousands of conferences opens and joins at once | S | Done (unreleased, #85) | From the independent review of 2026-12-31. Conferences are looked up instead of searched for |

---

## Suggested order (a design choice; the user decides)

Revised 2026-12-13, after the update checker and the code review (#33 to
#37); waves 7 to 24 added 2026-12-26, after offline mail, and regrouped 2026-12-27. Done so far: v1.0.0 to v1.0.3, then everyday polish, the C64 file
sections and logins, the VT52 family, showing off the art, more platforms
and the update checker (the old phases 0 to 7); their rows say which PR.

Every open item is in one wave, and each wave is meant to be one release
(waves 1 to 3 go out together as v1.4.0, hence the jump from 1.0.3). A wave mostly builds on the ones before it, but the
items inside a wave can come in any order.

0. **v1.4.0, released 2026-12-19:** everything merged since v1.0.3
   (CONN-11, SET-15 to SET-18; the first signed release) plus waves 1 to
   3 below. The next wave starts the release after.
1. **Wave 1, in v1.4.0: finding boards and keeping track of them:** BOOK-16 (was
   IDEA-59: import guesses the machine from the list's own board
   details: all 1,169 boards came in as ANSI), BOOK-17 (was IDEA-35: starter boards for every machine in
   a new address book), BOOK-18 (was IDEA-45: online timer
   and call statistics per board), BOOK-19 (was IDEA-46: offer the last screen as
   the entry's preview).
2. **Wave 2, in v1.4.0: today's Synchronet and Mystic boards:** CONN-12 (was IDEA-39: Telnet
   over TLS), CONN-13 (was IDEA-40: WebSocket addresses), TERM-22 (was IDEA-41: 80×50 and
   132-column ANSI screens, told to the board through NAWS), TERM-23 (was IDEA-42: SyncTERM's
   CTerm extensions: fonts by escape sequence and the rest). Each checked
   against a local Synchronet or a fake board, never a public login.
3. **Wave 3, in v1.4.0: comfort and access:** TERM-24 (was IDEA-33: System theme) with TERM-25
   (was IDEA-51: reduced motion, plus a Settings choice), TERM-26 (was IDEA-52: screen
   reader through AccessKit), KEY-04 (was IDEA-47: character palette), TERM-09 (view buffer window, as
   Session Text), SET-19 (was IDEA-53: portable mode for the Windows zip).
4. **v1.5.0, sound, released 2026-12-26:** SET-20
   (was IDEA-66: `--version` and `--help`), TERM-27 (was IDEA-65:
   Alt+Enter on Windows), then one audio library (it must not stop the app
   starting on a system without sound) with TERM-28 (was IDEA-30: a bell
   you hear), MACH-21 (ANSI music) and CONN-14 (was IDEA-56: optional
   modem sounds), and SET-21 (was IDEA-67: a mistake in the settings file
   no longer costs the address book). **Decided 2026-12-19:** the beep and ANSI music are on
   after updating, modem sounds off.
5. **v1.6.0, more transfers and offline mail, released 2026-12-29** (planned for 2027-01-02; brought forward because no earlier Windows zip starts on a PC without the Visual C++ runtime, SET-22): XFER-13 (was IDEA-48:
   open a download in VICE, atari800 or Sector64; done) and XFER-14 (was
   IDEA-36: Kermit; done), then MAIL-01 to MAIL-03 (was IDEA-37: QWK mail reader and replies).
6. **v1.7, more machines (planned for 2027-01-09):** MACH-24 (Minitel; was IDEA-43; done)
   and MACH-18 (Tandy Color Computer; done). MACH-16 (ZX Spectrum) and
   MACH-17 (TI-99/4A) are parked: their boards send ordinary ANSI or ASCII.
   Two pieces of offline mail were moved here from v1.8 on 2026-12-30:
   MAIL-04 (was IDEA-78: a packet belongs to its address-book board; done)
   and MAIL-05 (was IDEA-74: open a `.qwk` from the command line or the
   file manager; done).
7. **v1.8, offline mail, second pass (planned for 2027-01-16):** IDEA-80
   (a mail run: call, fetch the packet, send the replies, hang up; builds
   on MAIL-04), IDEA-72 (search, and replies as threads), IDEA-77 (a
   signature on replies).
   Whatever hand checks 46 and 47 find on a real board comes first, as a
   v1.6.1 if it can't wait.
8. **v1.9, downloads and transfers (planned for 2027-01-23):** IDEA-68
   (open with the emulator that suits the board's machine), IDEA-69
   (look inside a downloaded `.zip`), IDEA-117 (a download and an upload
   folder per board), IDEA-91 (carry on a cut-off ZMODEM download),
   IDEA-79 (say when a board skips a ZMODEM upload), IDEA-129 (ZMODEM
   8K, XMODEM-1K-G, sending a text file, transfers run by another
   program), IDEA-135 (Prestel telesoftware).
9. **v1.10, fonts and characters (planned for 2027-01-30):** IDEA-60
   (SyncTERM's code-page fonts), IDEA-123 (code pages and translation
   tables: which character each byte is; after IDEA-60), IDEA-61 (your
   own Amiga scene fonts), IDEA-63 and IDEA-64 (character palette: a
   display-only section, keys named by your own layout), IDEA-139 (type
   a character by its number).
10. **v1.11, today's boards, second pass (planned for 2027-02-06):**
    IDEA-84 (UTF-8 on ANSI boards that send it), IDEA-104 (all 256
    colours and 24-bit colour), IDEA-87 (AVATAR and `@X` colour codes),
    IDEA-83 (mouse clicks to boards that ask for them), IDEA-82 (web
    addresses open on Ctrl+click), IDEA-86 (RLogin), IDEA-108 (SSH
    sign-in with a key file or the agent). Each checked against a local
    Synchronet or a fake board, as wave 2 was.
11. **v1.12, everyday comfort (planned for 2027-02-13):** IDEA-88
    (favourites, tags and a Recent list), IDEA-143 (address book sort
    orders), IDEA-89 (a chat line under the screen), IDEA-90 (macro
    buttons), IDEA-92 (a Linux build for ARM: packaging only, so it can
    ride with any wave).
12. **v1.13, offline mail, third pass (planned for 2027-02-20):** IDEA-81
    (Blue Wave packets), IDEA-71 (packets packed with ARJ or LHA),
    IDEA-73 (colours in mail), IDEA-75 (choose conferences from the mail
    window), IDEA-76 (UTF-8 replies, local time).
13. **v1.14, more machines, second pass (planned for 2027-02-27):**
    IDEA-95 (VT100 / VT220), IDEA-99 (Heath H19), IDEA-100 (Tandy Model
    100), IDEA-101 (Teletype), IDEA-102 (MEGA65), IDEA-111 (Atari XEP80),
    IDEA-112 (BBC Micro Mode 7 on its own). Each starts by
    recording what its boards really send.
14. **v1.15, PLATO (planned for 2027-03-06):** IDEA-96. Large: a
    graphics screen unlike any profile so far, so it has a release to
    itself. It starts by recording what the running services send; if
    one week isn't enough, the release waits a Saturday.
15. **v1.16, Bildschirmtext (planned for 2027-03-13):** IDEA-97, built on
    the Viewdata and Minitel profiles. First find which services can be
    reached.
16. **v1.17, NAPLPS (planned for 2027-03-20):** IDEA-98. First find
    boards that send it; without one to check against it moves to
    "Waiting on something outside".
17. **v1.18, address book, second pass (planned for 2027-03-27):**
    IDEA-115 (import from NetRunner, EtherTerm, MagiTerm, Qodem, CSV and
    JSON), IDEA-116 (a shared or synced address book), IDEA-132 (open a
    board's last session), IDEA-137 (make a password for a new
    account).
18. **v1.19, the screen and your own look (planned for 2027-04-03):**
    IDEA-120 (borders, PAL or NTSC shape, 9-dot cells, mono monitors,
    bezels, fit to window), IDEA-121 (any screen size), IDEA-124
    (highlight words), IDEA-125 (block selection, copy as a picture),
    IDEA-122 (hex view), IDEA-126 (change the shortcuts), IDEA-144
    (themes for the windows).
19. **v1.20, scripting and sign-in (planned for 2027-04-10):** IDEA-103
    (a scripting language and triggers), IDEA-131 (an automation door
    for other programs), IDEA-106 (IEMSI auto-login). Large: the
    language is chosen with you before any code, and the release waits a
    Saturday if it needs one.
20. **v1.21, pictures and sound from the board (planned for
    2027-04-17):** IDEA-85 (Sixel pictures), IDEA-105 (SyncTERM's
    pictures and sampled sound), IDEA-133 (every control sequence in
    SyncTERM's reference checked, the missing ones built; after IDEA-104,
    IDEA-83 and IDEA-121). Large.
21. **v1.22, connections, second pass (planned for 2027-04-24):**
    IDEA-107 (SOCKS5 proxy for Tor and I2P), IDEA-140 (Telnet switches
    and the terminal name), IDEA-141 (TLS with your own certificate),
    IDEA-142 (IPv4 or IPv6 per entry), IDEA-136 (SFTP file browser),
    IDEA-118 (Hayes commands and modem lights).
22. **v1.23, more graphics that boards send (planned for 2027-05-01):**
    IDEA-109 (SkyPix on Amiga boards), IDEA-110 (IGS on Atari ST
    boards), IDEA-134 (Turbo56K on Commodore boards, DDO F/X and BIG).
    Each starts by finding boards that send it; one with none to check
    against moves to "Waiting on something outside".
23. **v1.24, door games (planned for 2027-05-08):** IDEA-113 (doorway
    mode), IDEA-114 (door-game terminals; first find boards that run
    them), IDEA-138 (a game controller).
24. **v1.25, output and shows (planned for 2027-05-15):** IDEA-93 (save
    as a web page), IDEA-127 (art file to PNG from the command line),
    IDEA-130 (print), IDEA-128 (kiosk mode).
25. **Small, any time:** IDEA-70 (Kermit sliding windows), IDEA-62
    (Windows' Show animations setting).
26. **Large, when wanted:** TERM-19 (tabs; it reshapes the one-session
    design, so it gets harder the more per-session features exist),
    CONN-07 (serial port: real and WiFi modems), IDEA-119 (phone-line
    boards through a software modem over SIP; after CONN-07), IDEA-49
    (animated GIF or video of a session), IDEA-32 (CRT curvature shader), IDEA-57 (translations), MACH-19 (RIPscrip,
    about one board), IDEA-145 (a door game's DOS client through DOSBox).
27. **Waiting on something outside:** SET-07 (an AUR account), IDEA-31
    (a winit with Wayland drag and drop), MACH-20 (a board written for a
    real PET), MACH-22 (a description of ProTERM's codes), MACH-23 (your
    own Apple IIe ROMs), IDEA-55 (an export of the Commodore BBS Outpost
    list, or its written consent: its terms forbid copying it).

## Done by release

- **v1.6.0 (2026-12-29):** XFER-13, XFER-14, MAIL-01–03, TERM-29, SET-22.
- **v1.5.0 (2026-12-26):** MACH-21, CONN-14, TERM-27, TERM-28, SET-20, SET-21.
- **v1.4.0 (2026-12-19):** CONN-09–13, BOOK-14–19, TERM-09, TERM-21–26,
  EDIT-12, EDIT-13, KEY-04, SET-13–19, TEST-10.
- **v1.0.3 (2026-12-01):** CONN-05, CONN-06, CONN-08, MACH-11–15, BOOK-10–13,
  TERM-10–13, TERM-17, TERM-18, TERM-20, EDIT-08–11, XFER-10–12, SET-10, SET-12.
- **v1.0.2 (2026-11-30):** SET-06 (AppImage), SET-09 (Windows).
- **v1.0.1 (2026-11-29):** SET-11 (the new icon and logo).
- **v1.0.0 (2026-11-29):** MACH-01–10, CONN-01–04, BOOK-01–09, TERM-01–08, TERM-14–16,
  EDIT-01–07, XFER-01–09, KEY-01–03, SET-01–05, SET-08, TEST-01–09.
