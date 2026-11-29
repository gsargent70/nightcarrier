# Viewdata / Videotex terminal behaviour

NightCarrier's Viewdata profile is a Prestel-style terminal: 40 × 24
teletext pages with mosaic graphics, as served by Viewdata BBSes (often on
a BBC Micro) and by Prestel-like services such as Telstar. Sources: the
published teletext and Viewdata display rules (the UK Prestel terminal
specification and the teletext Level 1 presentation rules in ETS 300 706),
plus the SAA5050 character generator's published behaviour. No terminal
code was copied.

Labels: **[D]** documented behaviour, **[O]** observed on live Viewdata
boards (2026-11-16: Weather Viewdata and The Gongpit), **[I]**
NightCarrier's interpretation where a terminal has to choose.

## Screen

- 40 × 24 character cells. Each page is a fixed grid: the cursor wraps
  around it and nothing scrolls. [D]
- 8 colours: black, red, green, yellow, blue, magenta, cyan, white. [D]
- **Clear screen** (`$0C`) starts a new page. In NightCarrier's scrollback
  mode the old page stays in the history above a separator line. On a
  fixed screen it's simply erased. [I]

## Cursor and control codes

| Code | Name | Effect |
|---|---|---|
| `$08` | APB | Left; from column 0 to column 39 of the row above, and from the top-left to the bottom-right. [D] |
| `$09` | APF | Right; from column 39 to column 0 of the next row, and from row 23 to row 0. [D] |
| `$0A` | APD | Down; from row 23 to row 0. [D] |
| `$0B` | APU | Up; from row 0 to row 23. [D] |
| `$0C` | CS | Clear screen, cursor home. [D] |
| `$0D` | APR | To column 0. [D] |
| `$11` | CON | Cursor on. [D] |
| `$14` | COF | Cursor off; this is also the state on connecting. [D] |
| `$1B` | ESC | The next byte `$40`–`$5F` is a **display attribute** `$00`–`$1F` (see below). Any other byte after ESC is dropped. [D] [I] |
| `$1E` | APH | Cursor home. [D] |

- Other control codes (NUL, ENQ, …) are ignored. [I]
- Printing a character writes it at the cursor and moves the cursor right
  (APF rules). [D]
- `$80`–`$9F` are taken as attributes (the 8-bit form some services send),
  and `$A0`–`$FF` are characters with the parity bit stripped. [I]

## Display attributes

An attribute occupies a cell, which shows as a space (or as the held
mosaic, see Hold). Each row starts as white alphanumerics on black,
steady, normal height, contiguous mosaics, release, not concealed. [D]

"Set-at" attributes take effect in their own cell; "set-after" ones take
effect from the next cell. [D]

| Code | Attribute | When |
|---|---|---|
| `$01`–`$07` | Alpha red … white; ends conceal | after |
| `$08` | Flash | after |
| `$09` | Steady | at |
| `$0C` | Normal height | at |
| `$0D` | Double height | after |
| `$11`–`$17` | Mosaic red … white; ends conceal | after |
| `$18` | Conceal | at |
| `$19` | Contiguous mosaics | at |
| `$1A` | Separated mosaics | at |
| `$1C` | Black background | at |
| `$1D` | New background (the current foreground colour) | at |
| `$1E` | Hold mosaics | at |
| `$1F` | Release mosaics | after |

- `$00`, `$10`, `$0A`, `$0B`, `$0E`, `$0F` and `$1B` as attributes have no
  effect at Level 1 and show as spaces. [D]
- **Flash** alternates the text with the background, using NightCarrier's
  blink cycle. [I]
- **Conceal** hides text until the user presses **Reveal** (F1), which
  toggles every concealed character on the page. [D]

## Mosaics

- In mosaic mode, codes `$20`–`$3F` and `$60`–`$7F` are 2 × 3 block
  graphics. Bits 0–4 are the top-left, top-right, middle-left, middle-right
  and bottom-left blocks; bit 6 is the bottom-right block. [D]
- `$40`–`$5F` print as normal characters in mosaic mode ("blast-through"
  capitals). [D]
- **Separated** mosaics draw each block with a gap on its left and bottom
  edges. [D]
- **Hold**: while hold is on in mosaic mode, attribute cells show the most
  recent mosaic instead of a space. The held mosaic resets to a space on a
  change between alphanumerics and mosaics, or of height. [D]

## Double height

- Characters after `$0D` are drawn twice as tall: the top half in this
  row and the bottom half in the row below. Whatever was sent for the row
  below is not displayed. [D]
- In the row below, cells under normal-height characters show blank in the
  upper row's colours. [D]
- Double height on row 23 has no effect. [D]

## Characters and font

The UK teletext set: ASCII, except for these codes. [D]

| Code | `$23` | `$5B` | `$5C` | `$5D` | `$5E` | `$5F` | `$60` | `$7B` | `$7C` | `$7D` | `$7E` | `$7F` |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Shows | £ | ← | ½ | → | ↑ | # | — | ¼ | ‖ | ¾ | ÷ | ■ |

- The font is **built in**. It is the SAA5050 character set from Bedstead
  (<https://bjh21.me.uk/bedstead/>), which its authors dedicated to the
  public domain (CC0). `tools/viewdata-font/extract_bedstead.py` turns
  Bedstead's source into `crates/viewdata/src/saa5050.rs`.
- Glyphs are 5 × 9 dots in a 6 × 10 cell, drawn at 12 × 20 with the
  SAA5050's **character rounding**: dots are doubled, then the inside
  corners of diagonals are filled. Mosaics are not rounded. [D]
- NightCarrier's display scale for Viewdata defaults to 1×, because the
  cell is already 12 × 20. [I]

## Keyboard

- A Viewdata keypad has 0–9, `*` and `#`. **Enter** and **#** send `$5F`
  (the code the UK set shows as `#`), which services treat as "send" /
  "next". [D] [O]
- Typed ASCII is sent as is; `£` sends `$23`. [I]
- Backspace and the arrow keys send the cursor codes `$08`–`$0B`. [I]
- **F1** is Reveal (local only; nothing is sent). [I]
- Paste to BBS: line ends become `$5F`, like pressing Enter. [I]

## Telnet

- The terminal type reported is `VIEWDATA`. [I]
- Both live boards tested so far run over Telnet. [O]

## Export

- **Text**: the characters as Unicode, with mosaics as sextant characters
  from Unicode's "Symbols for Legacy Computing" block. The lower row of
  double height is left blank, so words appear once. [I]
- **Viewdata** (`.vdt`): the page codes as received, 40 per row, with
  attributes as ESC + `$40`–`$5F`. Feeding the file back redraws the same
  page. [I]
