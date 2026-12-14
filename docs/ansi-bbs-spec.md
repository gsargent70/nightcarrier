# ANSI-BBS / PC (CP437) terminal behaviour

NightCarrier's **ANSI / PC** profile is an 80×25 IBM PC text screen with:
- the CP437 character set;
- the 16 VGA text colours;
- the ANSI escape sequences BBS software sends (the ANSI.SYS subset of
  ECMA-48, plus the common BBS extensions).

Sources:
- ECMA-48;
- the MS-DOS ANSI.SYS documentation;
- the public descriptions of BBS terminal conventions (CTerm/SyncTERM's
  documented sequences).

No terminal code was copied.

Labels: **[D]** documented behaviour, **[I]** NightCarrier's interpretation
where terminals differ, **[V]** VT100 behaviour checked against tmux.

## Screen and colours

- 80 × 25 characters, glyphs 8 × 16. [D] An entry may choose a bigger
  screen instead (TERM-22): 80 × 30, 43, 50 or 60, or 132 × 25, 37 or 52,
  the VGA text modes SyncTERM offers. Everything that depends on the size
  (wrapping, scrolling, cursor reports, the Telnet window size, the SSH
  terminal) follows it; the glyphs stay 8 × 16.
- **Colours.** 16 colours in ANSI order: 0 black, 1 red, 2 green, 3 brown,
  4 blue, 5 magenta, 6 cyan, 7 light grey, 8–15 the bright versions, with
  the standard VGA RGB values. [D]
- **Defaults.** The default text is light grey on black; an address-book
  entry can change both.
- **Scale.** The display scale is per machine and defaults to 1× for ANSI,
  so 80 columns fit.

## Characters

- **CP437.** Every byte is a CP437 character. `$00`–`$1F` and `$7F` are the
  PC's graphic characters (☺ ♥ ♪ ► ⌂ …); NUL is shown blank. [D]
- **Bytes obeyed instead of printed:**
  - BEL `$07` (ignored), BS `$08` (left, no erase), HT `$09` (next multiple
    of 8), LF `$0A` (down, scrolling at the bottom), CR `$0D` (column 0),
    ESC `$1B`. [D]
  - Other control bytes print, as with ANSI.SYS. [D/I]
- **Late wrap.** Writing in column 80 leaves the cursor there with a
  "wrap pending" flag; the next printable character wraps first. CR, LF and
  cursor moves clear the flag. So art with 80-character lines followed by
  CR LF doesn't get blank lines. [I, as SyncTERM]

## Escape sequences

| Sequence | Meaning |
|---|---|
| `ESC [ n A/B/C/D` | cursor up/down/right/left n (default 1), stopping at the edges |
| `ESC [ n E/F` | down/up n, to column 1 |
| `ESC [ n G` / `ESC [ n d` | column / row n |
| `ESC [ r ; c H` / `f` | move to row r, column c (1-based) |
| `ESC [ 0/1/2 J` | erase to end / to start / whole screen. `2J` also homes the cursor, as ANSI.SYS does [D]. Erased cells take the current background colour. |
| `ESC [ 0/1/2 K` | erase in line |
| `ESC [ n L/M` | insert/delete n lines (inside the scroll region only) |
| `ESC [ n @/P/X` | insert/delete/erase n characters |
| `ESC [ n S/T` | scroll the region up/down n lines |
| `ESC [ t ; b r` | set the scroll region to rows t–b (default the whole screen) and home the cursor; `ESC [ r` resets it [V] |
| `ESC [ … m` | SGR: 0 reset, 1 bold (bright text), 2/22 normal, 5/6 blink, 25 no blink, 7/27 reverse, 30–37/39 text, 40–47/49 background, 90–97/100–107 bright. `38;5;n` / `48;5;n` with n < 16 maps directly; other 256/24-bit colours are skipped. |
| `ESC [ s` / `ESC [ u`, `ESC 7` / `ESC 8` | save / restore the cursor |
| `ESC [ 6n` | report the cursor: the terminal answers `ESC [ row ; col R` [D] |
| `ESC [ 5n` | status: answers `ESC [ 0n` |
| `ESC [ 255n` | screen size: answers `ESC [ 25 ; 80 R` (BBS convention) [I] |
| `ESC [ ? 6 h/l` | origin mode: row positions count from the region's top and stay inside it; homes the cursor [V] |
| `ESC [ ? 7 h/l` | autowrap on/off |
| `ESC [ ? 25 h/l` | show/hide the cursor |
| `ESC [ ? 33 h/l` | iCE colours: blink gives a bright background instead [I, SyncTERM] |
| `ESC D` / `ESC E` / `ESC M` | index / next line / reverse index |
| `ESC c` | reset |

Anything else (device attributes, ANSI music, 24-bit colour) is parsed and
ignored. A control byte inside a sequence aborts the sequence and is
obeyed.

## Scroll regions [V]

BBS full-screen editors, chat and status bars use a scroll region
(`DECSTBM`, VT100 rules as in xterm and SyncTERM):

- LF, `ESC D`, `ESC E` and wrapping at the region's bottom row scroll only
  the region. `ESC M` at its top row scrolls it down. Lines scrolled out of
  a region are lost; they don't go into the scrollback. Only whole-screen
  scrolling does.
- With the cursor below the region, LF stops at the last screen row
  without scrolling; above it, LF just moves down.
- `ESC [ A/B/E/F` stop at the margins when the cursor is inside the region.
- `ESC [ L/M` act from the cursor to the region's bottom, and are ignored
  outside the region. (tmux differs here: it acts down to the screen's
  bottom.)
- `ESC [ 6n` reports the row relative to the region in origin mode.

`tools/ansi-test/tmux_oracle.py` checks 19 cases against tmux (VT100
behaviour), using the `ansi_screen` example to dump NightCarrier's screen.

## Keyboard

| Host | Sends |
|---|---|
| Enter | CR |
| Backspace / Delete | BS `$08` / DEL `$7F` |
| Arrows | `ESC [ A/B/C/D` |
| Home / End | `ESC [ H` / `ESC [ K` |
| Page Up / Page Down | `ESC [ V` / `ESC [ U` |
| Insert | `ESC [ @` |
| F1–F4 | `ESC O P` … `ESC O S` |
| Ctrl+A … Ctrl+Z | `$01`–`$1A` |

Typed text is converted to CP437; characters without a CP437 form send
nothing. Telnet terminal type `ANSI`, window 80 × 25 (or the chosen size).

## Font

The PC font isn't bundled. NightCarrier loads it at runtime, in this order:

1. `$NIGHTCARRIER_ANSI_FONT`;
2. `~/.local/share/nightcarrier/ansi/font.psf(.gz)`;
3. the Linux console font every system ships with the kbd package,
   `/usr/share/kbd/consolefonts/default8x16.psfu.gz`.

Settings accepts any PSF1/PSF2 font (gzipped or not) up to 8 pixels wide, or
a raw 8×16 / 8×8 dump. Glyphs are rearranged into CP437 order through the
font's Unicode table.

Without one, or when **Built-in** is chosen in Settings, NightCarrier uses
its built-in 8 × 16 CP437 font (`crates/ansi/src/unscii.rs`), made by
`tools/unscii-fonts/extract_unscii.py` from Unscii's `unscii-16.hex` (public
domain). Unscii lacks four CP437 characters: ☼, ⌂ and ∙ are our own, and ⌐
is Unscii's ¬ mirrored. [I]
