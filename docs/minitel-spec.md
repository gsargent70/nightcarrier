# Minitel terminal behaviour

NightCarrier's Minitel profile is the French Télétel terminal: 40 × 25
videotex pages, as served by the services that run today. Source: France
Télécom's published terminal specification for the Minitel 1B (*Spécifications
Techniques d'Utilisation du Minitel*, STUM 1B). No terminal
code or character ROM was copied.

Labels: **[D]** documented behaviour, **[O]** observed on live services
(2026-12-30: MiniPAVI, RetroCampus, Passerelle Labbej and 3617 PAVI,
greeting pages only), **[I]** NightCarrier's interpretation where a
terminal has to choose.

It looks like Viewdata but isn't: colours take no space on the page, text
comes in four sizes, and the cursor is placed by row and column.

## Screen

- 40 columns; **row 0** is the service row, pages use rows **1 to 24**. [D]
- On connecting: white on black, small text, cursor off, at row 1,
  column 1. [D]
- 8 colours: black, red, green, yellow, blue, magenta, cyan, white. A real
  Minitel's screen shows them as greys. NightCarrier shows the colours. [D] [I]
- **Page mode** (the start) wraps from row 24 to row 1 and back. **Roll
  mode** (`ESC : i C`, off with `ESC : j C`) scrolls rows 1–24 instead. [D]
- **Clear** (`$0C`) clears rows 1–24 and leaves row 0. In NightCarrier's
  scrollback mode the old page goes into the history, unless it was
  empty: services often clear twice. [D] [I]
- The top bit of every byte is dropped: the line is 7 bits and parity. [D]

## Control codes

| Code | Effect |
|---|---|
| `$00` | Ignored, even inside a sequence. [D] |
| `$07` | Bell. [D] |
| `$08` `$09` `$0A` `$0B` | Left, right, down, up; past an edge to the other side of the page. In row 0, left and right stop at the ends, up does nothing, and down goes back to where the cursor was before, with its colours. [D] |
| `$0C` | Clear, cursor to row 1 column 1, everything back to normal. [D] |
| `$0D` | To column 1. [D] |
| `$0E` / `$0F` | Mosaics / text. `$0E` ends enlarging, inversion and underlining; `$0F` ends separated mosaics. [D] |
| `$11` / `$14` | Cursor on / off. [D] |
| `$12` n | Repeat the last character n − `$40` times, with the colours of now. [D] |
| `$13` x, `$1D` x | Both ignored. [D] |
| `$18` | Fill to the end of the row with spaces; the cursor stays. [D] |
| `$19` | The next character is from the symbols and accents (below). `$16` does the same. [D] [O] |
| `$1A` | A solid block. [D] |
| `$1E` | To row 1 column 1, everything back to normal. [D] |
| `$1F` r c | To row r − `$40`, column c − `$40`, everything back to normal. Off the page: ignored. Two digits instead give a row. [D] |

Any other control code is ignored. One that comes inside a sequence ends
it, and works. [D]

## Characters

- **Text** is ASCII, except: `$5E` ↑, `$60` ─ (across the middle), `$7B`
  `$7C` `$7D` a vertical line at the left, middle and right, `$7E` a line
  at the top, `$5F` one at the bottom, `$7F` a solid block. The lines join
  up from cell to cell. [D]
- **Mosaics** (after `$0E`): six blocks per cell, as in Viewdata. `$40`–`$5F`
  show the same as `$60`–`$7F`. [D] [O]
- **After `$19`:** £ `$23`, $ `$24`, # `$26`, § `$27`, ← ↑ → ↓ `$2C`–`$2F`,
  ° `$30`, ± `$31`, ÷ `$38`, ¼ ½ ¾ `$3C`–`$3E`, Œ `$6A`, œ `$7A`, ß `$7B`.
  Anything else shows a low line. [D]
- **Accents** come before their letter: `$19` then `$41` grave, `$42` acute,
  `$43` circumflex, `$48` diaeresis or `$4B` cedilla, then the letter. There
  are à è ù é â ê î ô û ä ë ï ö ü ç; any other letter shows without its
  accent, capitals included. [D]
- The letters are the same as Viewdata's: Bedstead's SAA5050 set (CC0). The
  accents, lines and extra symbols are NightCarrier's own drawings. [I]

## Attributes

`ESC` and one byte. They come in two kinds. [D]

**Per character**, from the next one written:

| Code | Effect |
|---|---|
| `$40`–`$47` | Colour |
| `$48` / `$49` | Flashing / steady |
| `$4C` `$4D` `$4E` `$4F` | Normal, double height, double width, both (text only) |
| `$5C` / `$5D` | Normal / inverted (text only) |
| `$59` / `$5A` | Joined / separated mosaics (after `$0E`) |

**Per zone**: `$50`–`$57` background, `$59` / `$5A` underline off / on (in
text), `$58` / `$5F` concealed / shown. These wait for the next **space**,
which starts a zone running to the next such space or the end of the row.

- Every row starts with a black, plain zone. [D]
- A mosaic takes a new background at once, and text after it keeps it. [D]
- Writing over the space that starts a zone ends the zone: what follows
  takes on the zone before. NightCarrier keeps what was written and works
  the zones out again at every draw. [D] [I]
- Concealed text shows as blanks until the service sends `ESC # SP _`;
  `ESC # SP X` hides it again. [D]

**Enlarged text** grows up and to the right: the cursor is on the bottom
left cell. Double height does nothing in rows 0 and 1, double width nothing
in column 40. Tall text wraps two rows down. [D]

## CSI sequences

`ESC [`, not in row 0. [D]

| Sequence | Effect |
|---|---|
| n `A` `B` `C` `D` | Up, down, right, left, stopping at the edge |
| r `;` c `H` | To row r, column c |
| `J`, `1J`, `2J` | Clear to the end of the page, from its start, or all of it |
| `K`, `1K`, `2K` | The same for the row |
| n `P`, n `@` | Remove or insert characters |
| n `M`, n `L` | Remove or insert rows |
| `4h` / `4l` | Insert mode on / off |

Others are ignored. `ESC %` hides everything up to `ESC % @` or `ESC / ?`.
Character-set sequences (`ESC (`, `ESC )` and the like) are ignored: some
services send them. [D] [O]

## Commands and answers

`ESC 9` and one byte, `ESC :` and two, `ESC ;` and three. [D]

| Command | Answer |
|---|---|
| `ESC 9 {`: who are you? | `$01` `Cu<` `$04`: a Minitel 1B with the fuller character set [I] |
| `ESC a`: where's the cursor? | `$1F` row column |
| `ESC 9 p`, `ESC 9 t`, `ESC 9 v` | Connected; 1200 baud; protocol status |
| `ESC 9 r`; `ESC : i` / `j` with `C` roll mode, `E` small letters, `D` error correction | The modes now. Error correction isn't offered, and always answers off [I] |
| `ESC ; i` / `j` `Y A`, `Y C`; `ESC : r Y` | Full keyboard, short cursor codes: the state now |
| ``ESC ; ` `` / `a` to from; `ESC : b` module | Links between keyboard, screen, modem and socket: the state now |
| `ESC : f` n | `$13` `$57`; the next n bytes are let past unread |
| `ESC 9 $7F`: reset | `$13` `$5E`. The page stays |

- Linking the keyboard to the screen is **local echo**. Unlinking it from
  the modem **locks the keyboard**; Connexion/Fin still works. [D]
- The link from the modem to the screen can't be closed, so a service can't
  leave the screen dead. [I]

## Keyboard

| Minitel key | Sends | On a PC |
|---|---|---|
| Envoi | `$13 $41` | Enter, F8 |
| Retour | `$13 $42` | Page Up, F3 |
| Répétition | `$13 $43` | F5 |
| Guide | `$13 $44` | F1 |
| Annulation | `$13 $45` | Esc, F6 |
| Sommaire | `$13 $46` | Home, F2 |
| Correction | `$13 $47` | Backspace, Delete, F7 |
| Suite | `$13 $48` | Page Down, F4 |
| Connexion/Fin | `$13 $49` | End, F9 |
| ↵ | `$0D` | Shift+Enter |

- Letters are typed as **capitals** until the service turns small letters
  on. Pasted text keeps its case, and a line end in it sends Envoi. [D] [I]
- The arrow keys (`ESC [ A`–`D`, or `$0B` `$0A` `$09` `$08`) and Ctrl with a
  letter work once the service turns the full keyboard on. [D]

## Connections

Services answer on WebSocket addresses and on plain ports. Both carry the
page with nothing around it, so with the Minitel machine a WebSocket call
doesn't use Telnet. [O]

## Not supported

The Minitel 1B's 80-column mode, downloadable characters (Minitel 2),
photographic pictures, error correction and the printer socket.
