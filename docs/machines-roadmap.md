# More machines: roadmap

Machines that had their own BBS software and terminal conventions, and
which NightCarrier could add as profiles. For each one: what callers saw,
the BBS software, what a profile would need, and roughly how many boards
can be reached over telnet today.

**Board counts** come from a keyword search of the Telnet BBS Guide's
November 2026 list (1,075 telnet boards). They are rough: a board that
only *mentions* a machine is counted, and some boards serve several
machines.

**Assets.** As before, no copyrighted fonts or ROMs are bundled. Character
sets load at runtime from the user's own ROM files, or from free fonts
where one exists (noted below).

## Suggested order

1. **Viewdata / Videotex**: a different world (pages, mosaic graphics),
   active UK boards, and a free font.
2. **Commodore PETSCII variants** (C128 80-column, VIC-20, Plus/4, PET):
   mostly reuse the C64 crate.
3. **Apple II**: the biggest group of active boards after the C64, Atari
   and Amiga.
4. **Atari ST** (VT52): several active boards; VT52 also unlocks CP/M and
   MSX.
5. **CP/M (ADM-3A / VT52)** and **MSX**: small once VT52 exists.
6. The rest, as wanted.

## Viewdata / Videotex (Prestel, BBC Micro, Acorn)

- **Callers saw:** 40×24 teletext pages; 8 colours; block mosaic graphics;
  colour and graphics set by *serial attributes* (control codes that take
  a cell on screen); flashing and double height; Prestel cursor codes.
- **Software:** Viewdata BBSes (often on a BBC Micro / Master), Telstar,
  CCl4.
- **Profile needs:**
  - a new interpreter (serial attributes, mosaic, hold graphics, double
    height);
  - page-based navigation: `*` and `#` keys, page numbers;
  - **font:** Bedstead (CC0, free) or the user's SAA5050 ROM.
- **Boards today:** about 3 in the list (The Gongpit, Night Owl BBS,
  Weather Viewdata). Telstar and other Prestel-style services add more.

## Commodore PETSCII variants

These reuse the C64 crate's PETSCII handling with a different screen,
palette and character ROM.

- **C128 80-column (VDC):**
  - **Screen:** 80×25 PETSCII with the VDC's 16 RGBI colours, plus
    underline, flash and reverse.
  - **Software:** C-Net 128, Zelch 128, and DS2-style boards.
  - **Boards today:** about 15 run on a C128, though many run in 64 mode.
    80-column support needs checking board by board.
  - **Font:** the user's C128 character ROM.
- **VIC-20:**
  - **Screen:** 22×23 PETSCII; 8 colours on 16 backgrounds.
  - **Boards today:** about 3 (Confusion Corner, DeepSkies, Particles!).
- **Plus/4 / C16:**
  - **Screen:** 40×25 PETSCII with the TED's 121 colours (16 hues × 8
    brightness levels) and flashing.
  - **Boards today:** about 1 (Particles!).
- **PET:**
  - **Screen:** 40 or 80 columns of PETSCII; monochrome green or white.
  - **Boards today:** about 2 (Genetic-PET, Magnum BBS).
- **Font:** the user's character ROMs; VICE ships them, as for the C64.

## Apple II

Done in MACH-11 (`docs/apple2-spec.md`).

- **Callers saw:** 40×24 or 80×24 text, upper case only on older models,
  and inverse and MouseText on the IIe and IIgs. Clients such as ProTERM
  added their own emulation.
- **Software:** GBBS Pro, Warp Six, ProLine, CGBBS.
- **Profile needs:**
  - mostly plain ASCII with a few control codes;
  - a 40/80-column choice;
  - Apple II high-bit and MouseText handling;
  - **font:** the user's Apple II character ROM.
- **Boards today:** about 10 (Aerodrome, Brewery BBS, Dura-Europos,
  Sanctum II, Willamette Apple Connection, Pro-KEGS, …).

## Atari ST

Done in MACH-13 (`docs/vt52-spec.md`).

- **Callers saw:** VT52 escape codes with the ST's own character set
  (Atari ST "graphic" emulation). Screens were 80×25 monochrome or
  40/80-column colour.
- **Software:** FoReM ST, Michtron BBS, STadel.
- **Profile needs:**
  - a VT52 interpreter, which is small;
  - the ST character set;
  - **font:** from the user's TOS ROM.
- **Boards today:** about 5 (DarkForce! BBS, The Cellar, Guardian of
  Forever, Hawaii BBS's "Atari ST Graphic" mode, Entropy BBS).

## CP/M (Kaypro, RC2014, Z80 boards)

Done in MACH-12 / MACH-14, with a plain VT52 profile (`docs/vt52-spec.md`).

- **Callers saw:** 80×24 text with ADM-3A or VT52 cursor codes.
- **Software:** BYE5 with RBBS / CBBS-style programs, Citadel.
- **Profile needs:**
  - an ADM-3A / VT52 flavour;
  - an ASCII font (free fonts are fine).
- **Boards today:** about 5 (CP/M Den, Kaypro-BBS, RC-Box, Z80, Imzadi
  Box).

## MSX

Done in MACH-15 (`docs/vt52-spec.md`).

- **Callers saw:** the MSX character set (box drawing and Japanese/Latin
  extras) with VT52-style codes.
- **Profile needs:**
  - VT52 plus the MSX character set;
  - **font:** from the user's MSX BIOS ROM.
- **Boards today:** about 1 in the list (Sotano MSX BBS). More exist in
  Brazil and Europe.

## Minitel (French Télétel)

Done in MACH-24 (`docs/minitel-spec.md`).

- **Callers saw:** 40 × 25 videotex pages with mosaics, four sizes of text
  and eight colours (greys on the usual terminal), worked with named keys.
- **Services today:** MiniPAVI is a gateway to many; RetroCampus,
  Passerelle Labbej and 3617 PAVI answered on 2026-12-30 too, on WebSocket
  addresses or plain ports. All send real Télétel pages.

## ZX Spectrum

**Parked (2026-12-30, MACH-16):** none of the three boards that
answered sends anything made for a Spectrum.

- **What the boards send:** their greetings were recorded on 2026-12-30,
  calling once as an ANSI terminal and once as a 32-column "ZX-SPECTRUM".
  Both answers were the same on each board.
  - Sinclair Retro BBS (Mystic): 80-column ANSI in CP437.
  - Spectrum Next BBS (Mystic): offers only ASCII or ANSI.
  - Spectrum Syntax (Synchronet): Synchronet's usual login.
- **Terminals:** the Spectrum Next's NextTerm has ANSI, ATASCII and PETSCII,
  and nothing of the Spectrum's own.
- So there are no Spectrum colour or cursor codes to follow, and the
  **ANSI / PC** profile is the one to call these boards with.
- **Unpark it if** a board turns up that sends Spectrum codes.

## TI-99/4A

**Parked (2026-12-30, MACH-17):** no board that answered offers anything
made for a TI. They were called on 2026-12-30, going no further than the
login prompt or first menus.

- **What the boards send:**
  - Heatwave (listed as running on a Geneve; FuSiON BBS's address leads to
    it too): plain ASCII, with one ANSI colour code and one clear-screen.
  - The Keep's TI board (port 9918): asks for 40, 64 or 80 columns, then
    offers ASCII or ANSI.
  - The Keep's main board (port 23): offers ANSI, RIPscrip or 40 columns.
  - 9640 News (Mystic): offers ASCII or ANSI.
  - TBox99 didn't answer.
- **Terminals:** TI's Terminal Emulator II cartridge had graphics and sound
  codes of its own. No board was found offering them; what boards send
  after login wasn't checked.
- The **ANSI / PC** profile is the one to call these boards with.
- **Unpark it if** a board turns up that sends TI codes, or for a
  40-column TI look.

## Tandy Color Computer

Done in MACH-18 (`docs/coco-spec.md`).

- **Callers saw:** 32 × 16 text, dark green on green, with coloured blocks.
- **Boards today:** COCONet (Synchronet) offers a 32 × 16 layout in plain
  ASCII. Outwest BBS is ordinary Synchronet.

## Others

- **TRS-80 Model I / III / 4:** the one board listed (TBBS on a Model I) no
  longer has an address (2026-12-30).
- **Macintosh (Hermes):** Hermes boards serve ANSI / plain text, so they
  should already work with the ANSI / PC profile. FirstClass needs its own
  graphical client, which is out of scope.
- **RIPscrip:** vector graphics on top of ANSI, for PC boards. About 1
  board in the list (Black Flag BBS).
