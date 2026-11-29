# Amiga ANSI profile

The **Amiga ANSI** machine is for Amiga BBSes (AmiExpress, /X, Tempest,
…) and the Amiga ANSI art scene. It is the ANSI / PC interpreter
(`docs/ansi-bbs-spec.md`) with the Amiga console's rules switched on, in
`crates/ansi` (`Ansi::amiga()`, `Interpreter::new_amiga`,
`src/amiga.rs`).

Labels: **[D]** documented in the AmigaOS manual's *Control Sequences*
chapter (console.device), **[I]** NightCarrier's interpretation.

## Screen and font

- 80×25 text, as on an NTSC Workbench screen. [I]
- **Topaz 8** from the user's own **Kickstart ROM**. Nothing is bundled.
  - NightCarrier finds the `TextFont` named `topaz.font` with an 8-pixel
    height, and cuts out characters 32–255 using its character location
    table.
  - Each pixel row is doubled (8×16 cells), because Amiga hi-res pixels are
    twice as tall as they are wide. [I]
  - Kickstart 1.x (256 KiB) and 2.x/3.x (512 KiB) images both work.
  - An Amiga Forever ROM (`AMIROMTYPE1`) is decrypted with the `rom.key` in
    the same folder.
- **Other fonts** can be chosen in Settings:
  - an Amiga bitmap font file, i.e. the size file inside a font's folder,
    such as `MicroKnight/8` (fixed-width only);
  - a Latin-1 Linux console font (`lat1-16.psfu.gz`), which is also the
    fallback when no ROM is found;
  - **Built-in**: a Latin-1 font made from Unscii's `unscii-8.hex` (public
    domain), its rows doubled like Topaz's. It's used when nothing else is
    found. [I]
- **Search order:**
  1. `$NIGHTCARRIER_AMIGA_FONT`;
  2. `~/.local/share/nightcarrier/amiga/`;
  3. the usual WinUAE, FS-UAE and Amiberry Kickstart folders, preferring
     Kickstart 3.x/2.x;
  4. kbd's `lat1-16`.
- **Styles** use the Amiga's algorithmic forms, stored as 8 blocks of 256
  glyphs:
  - bold smears one pixel to the right;
  - italic leans the rows above the baseline;
  - underline fills the row below the baseline. [D for the styles, I for
    the exact pixels]
- **Cursor:** a solid block. [I]

## Characters

- **Latin-1.** `$20`–`$7E` and `$A0`–`$FF` print. [D]
- **Control bytes:**
  - BS, HT, LF and CR work as on the PC. [D]
  - VT (`$0B`) moves up a line. [D]
  - FF (`$0C`) clears the window and homes the cursor. [D]
  - SI and SO (`$0E`/`$0F`) are ignored. [I]
- **C1 controls:**
  - `$84` is index, `$85` is next line, and `$8D` is reverse index. [D]
  - **`$9B` is CSI**, the same as `ESC [`. [D]
- Every other control byte (`$00`–`$1F`, `$7F`–`$9F`) is ignored instead
  of printed. [D/I]

## IBM PC characters (per entry) [I]

Some Amiga boards draw their menus with IBM PC box characters (CP437), as
the Rat's Den (CNet Pro) does. In Latin-1 those bytes are accented letters
(`$C9` ╔ shows as É, `$CD` ═ as Í, `$BA` ║ as º). Amiga terminal programs
offered an "IBM font" option for these boards. NightCarrier does the same
with an address-book setting:

- **Characters: Amiga (Latin-1)** is the default.
- **Characters: IBM PC (CP437)**:
  - `$80`–`$FF` print as CP437, using the ANSI / PC machine's font (the
    Settings choice or the system console font), with the Amiga's italic
    and underline added;
  - bold is drawn at normal weight: these boards are drawn for PC ANSI,
    where bold only brightens, and the Amiga pens are already bright (the
    smeared Amiga bold made PC letters run together);
  - there are no C1 controls, so `$9B` prints `¢`;
  - pasted and typed text is converted to CP437.

Everything else stays Amiga: 8 pens, FF clears,
and the cursor codes. The entry stores `"charset": "pc"`. Like `machine`
and `telnet`, this field is written only when it's set.

## Sequences that differ from the PC profile

| Sequence | Amiga meaning |
|---|---|
| `CSI 1 m` | **bold** (heavier font), not a brighter colour [D] |
| `CSI 3/23 m`, `CSI 4/24 m` | italic, underline on/off [D] |
| `CSI 8/28 m` | concealed on/off (drawn in the background colour) [D] |
| `CSI 30–37 m` / `CSI 40–47 m` | pens 0–7; `90–97`/`100–107` fold onto 0–7 [D/I] |
| `CSI SPACE p` / `CSI 0 SPACE p` | cursor on / off [D] |
| `CSI 0 SPACE q` | window status request: answers `ESC [ 1;1;25;80 SPACE r` [I: reply sent as `ESC [`] |
| `CSI 20 h/l` | line feed mode: LF also does CR [D] |
| `CSI n u`, `CSI n t` | line / page length: ignored (a bare `CSI u` still restores the cursor) [D/I] |
| `CSI > n m` | console background colour: ignored [I] |

iCE colours (`CSI ?33h`) don't apply, because the Amiga has only 8 pens.
Everything else follows the ANSI / PC profile, including scroll regions,
cursor reports and ZMODEM.

## Palette [I]

The Amiga set its 8 pens by preference, so there is no single standard
palette. NightCarrier uses full-intensity 12-bit colours in ANSI order:
black, red, green, yellow, blue, magenta, cyan and white (`#000`, `#F00`,
`#0F0`, `#FF0`, `#00F`, `#F0F`, `#0FF`, `#FFF`). The default is white text
on black.

## Testing

- **Unit tests** (`crates/ansi`) cover:
  - Latin-1 printing and the C1 controls;
  - FF, VT, NEL, IND and RI;
  - styles and pens, including concealed text;
  - cursor on/off, the window status reply, and line feed mode;
  - `TextFont` glyph extraction and the style variants;
  - Topaz from a Kickstart ROM, when one is present.
- The PC profile is unchanged: `tools/ansi-test/tmux_oracle.py` still
  matches 19/19.
- **IBM PC mode:** unit tests cover CP437 bytes printing, the styled PC
  font, CP437 paste and text, and the `charset` field. It was also checked
  by eye with a Rat's Den-style menu.
- **Checked by eye** in the app, using a test file fed through the control
  socket: Topaz from Kickstart 3.1, accents, bold, italic and underline,
  all pens, the `$9B` CSI, and the block cursor.
