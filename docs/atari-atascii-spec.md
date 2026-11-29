# Atari 8-bit (ATASCII) terminal behaviour

NightCarrier's Atari profile follows the Atari OS **screen editor** (the
`E:` device) in graphics mode 0, because that's what Atari BBS software
writes to and what Atari terminal programs reproduce. Sources: Atari's
published OS and BASIC reference material (the *Atari Home Computer System
OS User's Manual* and the ATASCII table in the *Atari BASIC Reference
Manual*), plus *Mapping the Atari* and *De Re Atari*. No Atari or terminal
code was copied.

Labels: **[D]** documented behaviour, **[O]** observed on the real Atari XL
OS (revision 2) in atari800 and matched cell for cell by NightCarrier
(`tools/atari-test`, see [testing-with-atari800.md](testing-with-atari800.md)),
**[I]** NightCarrier's interpretation where a terminal has to choose.

## Screen

- 40 × 24 characters, graphics mode 0. [D]
- All 40 columns are used. The OS defaults to a left margin of 2; terminal
  programs set it to 0, and BBSes format for 40. [I]
- Text colour: the background's **hue** with the foreground's
  **luminance** (`COLOR2` hue + `COLOR1` luminance). The OS default is
  background `$94` (blue) with luminance `$A`. [D] Address-book entries
  store the background and foreground as Atari colour bytes; the default
  entry colours (0 and 15) give white on black.
- No colour or attribute codes exist besides inverse video. [D]
- 256-colour palette: 16 hues × 16 luminances (bit 0 of the luminance is
  ignored in mode 0). NightCarrier computes it from the NTSC signal model
  (`crates/atari/src/colors.rs`). [I]

## Characters

- Bytes `$00`–`$7F` are characters, and `$80`–`$FF` are the same
  characters in **inverse video**. [D]
- `$00`–`$1F` are the control-key graphics (♥ ┣ ┃ … ↑ ↓ ← →), `$60` is ◆,
  `$7B` is ♠; the rest of `$20`–`$7A` is ASCII. [D]
- The font's internal order differs from ATASCII: `$00`–`$1F` → `$40`–`$5F`,
  `$20`–`$5F` → `$00`–`$3F`, `$60`–`$7F` unchanged. [D]

## Codes the screen editor obeys

| Byte | Meaning |
|---|---|
| `$1B` | ESC: display the next byte instead of obeying it, **except EOL**, which still ends the line [D/O] |
| `$1C` / `$1D` | cursor up / down; **wraps** top↔bottom, never scrolls [D] |
| `$1E` / `$1F` | cursor left / right; **wraps** within the row [D] |
| `$7D` | clear screen; every row starts its own logical line [D/O] (scrollback mode keeps history, like the C64) |
| `$7E` | backspace: step left and blank the cell; nothing shifts. At column 0 of a wrapped row it goes to column 39 of the row above; it stops at the start of the logical line [O] |
| `$7F` | tab to the next stop in the logical line (default every 8 positions: 7, 15, 23, …); with none left, start of the row after the line [D/O] |
| `$9B` | EOL: column 0 of the next **physical** row (it does not end a wrapped logical line), scrolling at the bottom [O] |
| `$9C` | delete the whole logical line; lines below move up; cursor to its start [O] |
| `$9D` | insert a blank row at the cursor's row; the bottom row is lost [O] |
| `$9E` / `$9F` | clear / set a tab stop at the cursor's position in its logical line [O] |
| `$FD` | bell (ignored for now; prints nothing) [O] |
| `$FE` / `$FF` | delete / insert a character, shifting the rest of the logical line across rows [O] |

Everything else, including the inverse forms of printable characters, is
displayed.

- Writing in column 39 wraps the cursor to the next row, so a 40-character
  line followed by EOL leaves a blank line, exactly as on an Atari. [D/O]

### Logical lines [O]

The editor groups up to **three** physical rows into one logical line.
NightCarrier tracks which rows start a line:

- **Wrapping:** when output runs past column 39, a line of fewer than three
  rows **grows by inserting a blank row** below it, even when the row below
  is blank, so whatever is on the bottom row is pushed off. If the next row
  already belongs to the line, the cursor just moves into it. A line that
  already has three rows ends there, and the next row starts a new line.
- **Scrolling** removes the **whole top logical line** (1–3 rows) at once.
- Delete line, backspace, delete/insert character and tab stops work on
  the logical line (see the table). Inserting a character into a full,
  short line extends it with a new row.
- Cursor keys and EOL move by physical rows and don't change lines.

## Keyboard

Printable characters come from the host layout. Special keys:

| Host | ATASCII |
|---|---|
| Enter | `$9B` EOL |
| Backspace | `$7E` (Shift: `$9C` delete line, Ctrl: `$FE` delete char) |
| Delete | `$FE` (Shift: `$9C`) |
| Insert | `$FF` (Shift: `$9D` insert line) |
| Tab | `$7F` (Shift: `$9F` set tab, Ctrl: `$9E` clear tab) |
| Esc | `$1B` |
| Arrows | `$1C`–`$1F` |
| Home | `$7D` clear screen |
| Ctrl+A … Ctrl+Z | graphics `$01`–`$1A`; Ctrl+, `$00`, Ctrl+. `$60`, Ctrl+; `$7B` |
| F1 | Inverse key: toggles inverse video for typed characters |

Host `{ } ~ \`` have no ATASCII form and send nothing.

## Telnet

Terminal type `ATASCII`, window 40 × 24. [I]

## Font

The Atari font is part of the copyrighted OS ROM and is never bundled. It
loads from a 1 KiB `.fnt` file, or from an OS ROM image: XL/XE (16 KiB, font
at `$E000`) or 400/800 OS-B (10 KiB). It can be chosen in Settings or found
automatically (`$NIGHTCARRIER_ATARI_FONT`,
`~/.local/share/nightcarrier/atari/font.fnt`, then atari800's ROM folders).
Without one, or when **Built-in** is chosen in Settings, NightCarrier uses
its built-in font (`crates/atari/src/unscii.rs`). [I]

- `tools/unscii-fonts/extract_unscii.py` makes it from Unscii's
  `unscii-8.hex` (public domain), by each character's Unicode equivalent.
  It reads no Atari ROM.
- The ESC symbol (ATASCII `$1B`) has no Unscii glyph; it's our own, a small
  E and S.
- Inverse-video copies are generated, as for a `.fnt` file.

## Still open

- Ice-T is a VT-102/ANSI terminal, not an ATASCII one, so it isn't a
  reference here. What ATASCII terminals such as BobTerm send for the editing
  keys, and how BBSes use the inverse bit for menus, will come from live
  Atari BBS testing.
