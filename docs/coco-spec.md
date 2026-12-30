# Color Computer (CoCo) terminal behaviour

NightCarrier's **Tandy Color Computer** profile is the CoCo 1 and 2's text
screen: 32 columns by 16 rows, dark green on green, with the video chip's
block graphics.

Labels: **[V]** checked against a real CoCo's ROMs (Color BASIC 1.2 and
1.3) running in MAME on 2026-12-30, **[D]** documented behaviour, **[I]**
NightCarrier's choice where a terminal has to make one.

## What boards send

- **COCONet** (`coconet.ddns.net`, port 6809, Telnet; Synchronet) is the
  board this profile is for. It welcomes CoCo, Dragon and MC-10 callers,
  asks for a screen size and offers "32 X 16 (COCO 1/2)". Recorded on
  2026-12-30 as far as its login, in that size: plain ASCII with CR LF,
  BEL, BS and FF. No block graphics were seen.
- Before that it sends Synchronet's usual test for ANSI. The CoCo doesn't
  answer it, which is right: the board then asks.
- Outwest BBS, also listed for the CoCo, is an ordinary Synchronet board.
- The one TRS-80 Model I board listed (TBBS) no longer has an address, so
  there's no profile for the older TRS-80s.

## Screen

- 32 × 16. Writing in the last column moves to the next row at once.
- The colours are close to MAME's, with darker text so it reads well: the
  real chip made analogue colours, and televisions differed. An entry can
  use any of them. [I]

## Characters

- `$20`–`$5F` are ASCII, except that `$5E` (`^`) is an up arrow and `$5F`
  (`_`) a left arrow. [V] Copied text keeps `^` and `_`. [I]
- **Lower case** depends on the entry's character set:
  - *Lower case as inverse capitals* (the start): `$60`–`$7E` show as the
    characters 32 places before them, light on dark. [V]
  - *Real lower case*, as later CoCo 2s could show. [D]

  Either way the letters stay small when copied or typed.
- `$80`–`$FF` are **block graphics** on black: bits 6–4 pick green, yellow,
  blue, red, buff, cyan, magenta or orange, and bits 3–0 light the upper
  left, upper right, lower left and lower right quarters. [V]
- The letters are Unscii's (public domain), placed in the cell as the chip
  places its own [V]. The chip's letters are inside it, so there's no ROM
  file to load.

## Control codes

| Byte | Meaning |
|---|---|
| `$07` | bell |
| `$08` | cursor left, back over a wrapped line; it doesn't erase [I] |
| `$09` | next multiple of eight columns [I] |
| `$0A` | cursor down |
| `$0C` | clear the screen |
| `$0D` | start of the row (a terminal's CR; BASIC's own also moves down) [I] |
| `ESC [ …` | skipped whole, up to 32 characters: boards' tests for ANSI [I] |

Other control codes and `$7F` do nothing.

## Keys

What the CoCo's keyboard gives in Color BASIC [V], on the nearest PC key:

| CoCo key | Byte | PC key |
|---|---|---|
| ENTER | `$0D` | Enter |
| ← | `$08` | Backspace, ← |
| SHIFT ← | `$15` | Shift+← |
| → | `$09` | →, Tab |
| ↓ | `$0A` | ↓ |
| ↑ | `$5E` | ↑ |
| BREAK | `$03` | Esc |
| CLEAR | `$0C` | Home |

Letters are sent as typed. Ctrl+letter sends control codes and Ctrl+[ sends
Escape, which the CoCo's own keyboard can't. [I]

The Telnet terminal type is `COCO`.
