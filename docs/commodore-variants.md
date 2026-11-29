# Commodore PETSCII variants

The other Commodore machines share the C64 profile's PETSCII interpreter
(`crates/c64`). A `Model` (`crates/c64/src/model.rs`) gives each one its
own screen size, palette, colour codes, cursor and character ROM. The
interpreter itself is the C64's.

Sources: Commodore's published *VIC-20 Programmer's Reference Guide*,
Plus/4, PET and C128 user documentation, and the real KERNALs and PET editor
ROMs in VICE.

Labels:
- **[D]** documented behaviour;
- **[O]** observed on the real KERNAL in VICE and matched cell for cell by
  `tools/commodore-test/kernal_oracle.py`;
- **[I]** NightCarrier's interpretation.

## Fonts

All the Commodore machines, including the C64, share one **built-in font**
(`crates/c64/src/unscii.rs`), so no ROM is needed. It's used when no
character ROM is found, or when **Built-in** is chosen in Settings. [I]

- `tools/unscii-fonts/extract_unscii.py` makes it from Unscii's
  `unscii-8.hex` (public domain; SHA-256 `03094f7f…776c`), by each
  character's Unicode equivalent. It reads no Commodore ROM.
- Two changes keep PETSCII art intact. The side bars `$65` and `$67` use
  Unscii's two-pixel bars, so they meet its corner pieces. The shades are a
  2 × 2 checkerboard of our own; Unscii's is 1 × 1.
- Reversed copies are generated. The C128's are doubled and underlined as
  for its ROM.

The ROMs described under each machine below are optional, for its authentic
look.

## VIC-20

- **Screen:** 22 × 23 characters. Lines wrap at column 22, and cursor-left
  from column 0 goes to column 21 of the row above. [D] [O]
- **Colours:**
  - Text can use the first 8 colours: black, white, red, cyan, purple,
    green, blue, yellow. Their PETSCII codes are the C64's. [D] [O]
  - The C64's extra colour codes (C= 1–8: `$81`, `$95`–`$9B`) do nothing
    on the VIC-20. [O]
  - The background can be any of the 16 colours. The extra 8 are orange,
    light orange, pink, light cyan, light purple, light green, light blue
    and light yellow. [D]
  - The palette is the Colodore (PAL) measurement. [I]
- **Default colours** for a new entry: white text on black. The VIC-20
  starts up with blue text on white, but BBSes send white text (DeepSkies,
  running on a real VIC-20, is unreadable on white), and PETSCII has no
  code to change the background. [I] [O]
- **Character ROM:** 4 KiB, laid out like the C64's (upper case and
  graphics, then lower and upper case; each with reversed copies). It's
  loaded at runtime from VICE's `VIC20/chargen-901460-03.bin` (the English
  ROM) or a file chosen in Settings. Never bundled. [D]
- **Cursor:** the cell in reverse video, in the text colour, as the VIC-20
  draws it. [D]
- **Control codes and characters:** the C64's, including reverse
  on/off, RETURN, cursor keys, HOME, CLR, DEL, INST, the character-set
  switches and the graphics characters. [D] [O]
- **Keyboard, Punter, XMODEM, paste and export:** as on the C64. Export
  uses the 22-column width, so a full row needs no RETURN. [I]

## Plus/4 (and C16)

- **Screen:** 40 × 25, as on the C64. [D] [O]
- **Colours:**
  - The TED has 121 colours: 16 hues × 8 luminances, with hue 0 black at
    every luminance. A colour byte is hue (bits 0–3) + luminance × 16
    (bits 4–6). [D]
  - The palette is the Colodore (PAL) measurement of all 128 bytes. [I]
  - The 16 PETSCII colour codes are the C64's codes, but each selects a
    fixed TED colour: [O]

    | Code | Colour | TED | Code | Colour | TED |
    |---|---|---|---|---|---|
    | `$90` | black | `$00` | `$81` | orange | `$48` |
    | `$05` | white | `$71` | `$95` | brown | `$29` |
    | `$1C` | red | `$32` | `$96` | yellow-green | `$5A` |
    | `$9F` | cyan | `$63` | `$97` | pink | `$6B` |
    | `$9C` | purple | `$44` | `$98` | blue-green | `$5C` |
    | `$1E` | green | `$35` | `$99` | light blue | `$6D` |
    | `$1F` | blue | `$46` | `$9A` | dark blue | `$2E` |
    | `$9E` | yellow | `$77` | `$9B` | light green | `$5F` |

  - Address-book entries store TED colour bytes. Text offers the 16
    colours above; the background offers all 121. New entries are white
    (`$71`) on black. [I]
- **Flash:** `$82` turns flashing on and `$84` turns it off. It's bit 7 of
  the colour byte, and RETURN (`$0D` or `$8D`) turns it off. NightCarrier
  draws it with its blink cycle. [O]
- **ESC sequences.** The screen editor obeys ESC + a letter: [O]

  | Sequence | Effect |
  |---|---|
  | ESC A / ESC C | Auto-insert on / off: printed characters push the rest of the row right. |
  | ESC D | Delete the cursor's line; the cursor goes to column 0. |
  | ESC I | Insert a blank line at the cursor; the cursor goes to column 0. |
  | ESC J | Cursor to the start of the line. |
  | ESC K | Cursor to the last non-blank character of the line. |
  | ESC N | Clear the screen; cursor home. |
  | ESC O | Reverse off (auto-insert stays on). |
  | ESC P | Erase from the start of the line up to and including the cursor. |
  | ESC Q | Erase from the cursor to the end of the line. |
  | ESC V / ESC W | Scroll the screen up / down one line; the cursor stays. |

  - ESC B, R and T set a text window. NightCarrier ignores them, along with
    the letters that have no visible effect (`@`, E–H, L, M, S, U, X–Z). [I]
- **Character ROM:**
  - The characters are inside the 16 KiB KERNAL ROM: upper case and
    graphics at `$1000`, lower and upper case at `$1400`, 128 characters
    each. The TED makes reverse video itself, so NightCarrier adds
    inverted copies. [D]
  - It's loaded at runtime from VICE's `PLUS4/kernal-318004-05.bin`, or a
    file chosen in Settings: a KERNAL ROM, a 2 KiB character dump, or a
    4 KiB C64-layout file. Never bundled. [D]
- **Cursor:** the cell in reverse video. The TED draws it, so the screen RAM
  never holds it. [D]
- **Keyboard, transfers, paste and export:** as on the C64. Export adds the
  flash codes. [I]
- **Known difference:** the KERNAL links physical rows into logical lines.
  Printing into column 39 above an existing row makes it insert a line to
  extend the logical line. NightCarrier doesn't model this (nor does it on
  the C64). [O]

## PET (40 and 80 columns)

Two machine types, for the BASIC 4 screen editors: **Commodore PET (40
columns)**, as on a 4032, and **Commodore PET 8032 (80 columns)**.

- **Screen:** 40 × 25 or 80 × 25. [D] [O]
- **Monochrome:** the PET has no colour. [D]
  - The colour codes (`$90`, `$05`, `$1C` …) print nothing and change
    nothing. [O]
  - An address-book entry picks the text colour: green (P1 phosphor, the
    default), white or amber, on black. These are VICE's PET palettes. [I]
- **C64 PETSCII, not the PET editor's own reading.** Most PETSCII boards
  are written for the C64. The one checked so far, Magnum BBS's Synchronet
  PETSCII ports (2026-11-17), sends capitals as `$61`–`$7A` and colours every
  letter, and no board written for the PET's own editor has been found yet.
  So where the PET editor reads a byte differently, NightCarrier follows the
  C64: [O] [I]
  - `$60`–`$7F` print as on the C64. The PET editor prints them as `$20`–`$3F`,
    so "Synchronet" would show as "3ynchronet".
  - `$95`, `$96` and `$99` are colour codes, so they're ignored. On the PET
    they insert a line, erase to the start of the line and scroll down,
    which wiped text on Magnum's coloured headings.
- **Characters:** everything else, including reverse, RETURN, the cursor
  keys, HOME, CLR, DEL, INST and the character-set switches, is as on the
  C64. [O]
- **Tabs** (both editors): [O]
  - `$89` sets or clears a tab stop at the cursor's column.
  - `$09` moves the cursor to the next stop to its right, or to the last
    column if there's none. There are no stops at first, and clearing the
    screen keeps them.
- **8032 only:** [O]

  | Code | Effect |
  |---|---|
  | `$15` | Delete the cursor's line; the cursor goes to column 0. |
  | `$16` | Erase from the cursor (inclusive) to the end of the line. |
  | `$19` | Scroll the screen up one line; the cursor stays. |

  - `$0F` and `$8F` set a text window; NightCarrier ignores them, along
    with the bell (`$07`) and ESC (`$1B`), which have no effect on the
    screen. [I]
- **Line linking:** the 40-column editor links rows into 80-character
  logical lines like the C64; the 8032 doesn't link rows. NightCarrier
  links neither, as on its C64 profile. [O]
- **Character ROM:** 2 KiB, upper case and graphics then lower and upper
  case, 128 characters each. The PET makes reverse video itself, so
  NightCarrier adds inverted copies. Both PETs share one setting. It's
  loaded at runtime from VICE's `PET/characters-2.901447-10.bin` (the BASIC 2 and 4
  ROM) or a file chosen in Settings. Never bundled. [D]
- **Cursor:** the cell in reverse video. [D]
- **Keyboard, transfers, paste and export:** as on the C64. Export leaves
  out colour codes. [I]

## C128, 80 columns (VDC)

The machine type **Commodore 128 (80 columns)** is the C128 in 128 mode on
its 80-column (VDC) screen. A C128 board in 64 mode is a C64 board: use the
C64 machine type for it.

- **Screen:** 80 × 25. [D] [O]
- **Colours:** the VDC's 16 RGBI colours. The PETSCII colour codes each
  select a fixed VDC colour: [O]

  | Code | Colour | VDC | Code | Colour | VDC |
  |---|---|---|---|---|---|
  | `$90` | black | 0 black | `$81` | orange | 10 dark purple |
  | `$05` | white | 15 white | `$95` | brown | 12 brown |
  | `$1C` | red | 8 dark red | `$96` | light red | 9 light red |
  | `$9F` | cyan | 7 light cyan | `$97` | dark grey | 6 dark cyan |
  | `$9C` | purple | 11 light purple | `$98` | mid grey | 1 dark grey |
  | `$1E` | green | 4 dark green | `$99` | light green | 5 light green |
  | `$1F` | blue | 2 dark blue | `$9A` | light blue | 3 light blue |
  | `$9E` | yellow | 13 yellow | `$9B` | light grey | 14 light grey |

  - The palette is VICE's `vdc_deft.vpl`. New address-book entries are white
    on black; the background can be any of the 16. [I]
- **Attributes:** [O]
  - `$02` / `$82` turn underline on / off; `$0F` / `$8F` turn flashing on /
    off. RETURN turns off reverse, underline and flash.
  - The character set is kept per character: `$0E` and `$8E` change only
    the characters printed after them, not the whole screen as on the C64.
- **Line feed:** `$0A` moves the cursor down a row, keeping its column, and
  scrolls at the bottom. [O]
- **Tabs:** stops every 8 columns at first. `$18` sets or clears a stop at
  the cursor; `$09` moves to the next stop to the right, or the last column.
  ESC Z clears all stops, ESC Y restores the defaults. [O]
- **ESC sequences:** as on the Plus/4 (A, C, D, I, J, P, Q, V, W), except: [O]

  | Sequence | Effect on the C128 |
  |---|---|
  | ESC K | To the column **after** the last non-blank character (the Plus/4 goes onto it). |
  | ESC @ | Clear from the cursor to the end of the screen. |
  | ESC O | Turns off reverse, underline and flash; auto-insert stays on. |
  | ESC N | Normal screen colours, not clear screen. |
  | ESC Y / ESC Z | Default tab stops / clear all tab stops. |

  - Ignored, as they have no effect on the characters: E/F (cursor flash),
    G/H (bell), L/M (scrolling on/off), S/U (cursor shape). Also ignored:
    B/T (text window), N/R (whole-screen reverse) and X (switch to the 40-column
    screen). [I]
- **Character ROM:** the 8 KiB C128 ROM holds the C64's set and then the
  C128's own, whose lower-case letters are taller. NightCarrier uses the
  C128's set. It's loaded at runtime from VICE's
  `C128/chargen-390059-01.bin`, or a file chosen in Settings (8 KiB, or a
  4 KiB C64-layout set). Never bundled. [D]
- **Shape:** VDC pixels are twice as tall as wide, so each character's rows
  are doubled (8 × 16 cells), and the display scale starts at 1×. Underline
  is drawn on the character's last line. [D] [I]
- **Cursor:** a block. [D]
- **Keyboard, transfers, paste and export:** as on the C64. Export adds the
  underline and flash codes. [I]
- **Known difference:** the KERNAL's logical lines, as on the C64 and
  Plus/4. [O]

## Checking against the real machines

`tools/commodore-test/kernal_oracle.py` runs each test case through the
real KERNAL in VICE: `xvic` for the VIC-20, `xplus4` for the Plus/4,
`xpet -model 4032` and `-model 8032` for the PETs, `x128 -80col` for the
C128.
- A small routine prints the bytes with CHROUT.
- The script then reads screen RAM, colour RAM and the cursor: VIC-20
  `$1E00`, `$9600`, `$D6`/`$D3`; Plus/4 `$0C00`, `$0800`, `$CD`/`$CA`; PET
  `$8000` (no colour RAM), `$D8`/`$C6`; C128 the VDC's `$0000` and `$0800`,
  which the routine copies into RAM through the VDC's registers first,
  `$EB`/`$EC`.
- It compares them with NightCarrier's `petscii_screen` example.

```sh
C=$(mise where rust@1.90.0)
for m in vic20 plus4 pet pet80 c128; do
  env -u CARGO_HOME -u RUSTUP_HOME PATH="$C:$PATH" CARGO_TARGET_DIR=target \
      python3 -I tools/commodore-test/kernal_oracle.py --model $m --keep-going
done
```

Results (2026-11-16):
- **VIC-20:** all 10 cases match: colours, wrap, reverse, cursor movement,
  left-wrap, delete/insert, graphics characters, RETURN after a full row,
  shifted RETURN, HOME and CLR.
- **Plus/4:** 19 of 20 cases match, including flash and nine ESC cases. The
  20th is the logical-line difference above.
- **PET (40 columns):** 9 of 12 cases match, including tabs. The other 3
  are the C64-PETSCII choices above (characters `$60`–`$7F`; `$96` and the
  other colour codes).
- **PET 8032:** 11 of 16 cases match, including delete line, erase to end
  and tabs. The other 5 are the same choices (also `$95` and `$99`).
- **C128 (80 columns):** 22 of 23 cases match (2026-11-22): the common
  ones, seven of the Plus/4's ESC cases, and attributes, clear to end of
  screen, line feed, ESC O, ignored ESC letters and tabs. The 23rd is the
  logical-line difference.
- Deliberately wrong handling (PET tabs; the C128's ESC K) made the
  matching case fail, so the check does catch mistakes.

Live boards: the VIC-20 profile was tested by hand on VIC-20 boards,
including DeepSkies, and the Plus/4 profile on Particles! BBS (2026-11-16).
The PET (40 and 80 columns) and the C128's 80-column screen were tested on
Magnum BBS's PETSCII ports (2026-11-28).

Notes:
- Before each case on the PET, the routine turns off the cursor blink, quote
  mode and insert mode. A case that prints `$62` leaves quote mode on.
- Before each case on the C128, it turns off reverse, underline, flash and
  auto-insert, selects white and the lower-case set (as NightCarrier
  starts), and restores the default tab stops.
- A VICE window opens while the script runs. It holds one monitor
  connection and tells VICE to quit at the end.
- VICE 3.10 sometimes aborts at startup, so the script retries.
