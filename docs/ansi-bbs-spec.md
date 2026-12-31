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
| `ESC [ … m` | SGR: 0 reset, 1 bold (bright text), 2/22 normal, 5/6 blink, 25 no blink, 7/27 reverse, 30–37/39 text, 40–47/49 background, 90–97/100–107 bright. `38;5;n` / `48;5;n` with n < 16 maps directly; other 256/24-bit SGR colours are skipped (CTerm's own 24-bit form is below). |
| `ESC [ s` / `ESC [ u`, `ESC 7` / `ESC 8` | save / restore the cursor |
| `ESC [ 6n` | report the cursor: the terminal answers `ESC [ row ; col R` [D] |
| `ESC [ 5n` | status: answers `ESC [ 0n` |
| `ESC [ 255n` | screen size: answers `ESC [ rows ; cols R`, e.g. `ESC [ 25 ; 80 R` (BBS convention) [I] |
| `ESC [ ? 6 h/l` | origin mode: row positions count from the region's top and stay inside it; homes the cursor [V] |
| `ESC [ ? 7 h/l` | autowrap on/off |
| `ESC [ ? 25 h/l` | show/hide the cursor |
| `ESC [ ? 33 h/l` | iCE colours: blink gives a bright background instead [I, SyncTERM] |
| `ESC [ ? 31 / 32 / 34 / 35 h/l` | CTerm: bold text uses font slot 1 / bold doesn't brighten / blinking text uses font slot 2 / blink doesn't blink (bold and blink together: slot 3) |
| `ESC D` / `ESC E` / `ESC M` | index / next line / reverse index |
| `ESC c` | reset |

Anything else (SGR 24-bit colour) is parsed and ignored. A
control byte inside a sequence aborts the sequence and is obeyed.

Control strings (`ESC P` DCS, `ESC ]` OSC, `ESC _` APC, `ESC ^` PM and
`ESC X` SOS, up to `ESC \`, or BEL after an OSC) never print. Only CTerm's
font strings below are read; strings over 16 KB are cut short. [V: tmux]

## ANSI music (MACH-21)

From SyncTERM's published CTerm manual. Not on the Amiga flavour.

| Sequence | Meaning |
|---|---|
| `ESC [ \|` notes `$0E` | play the notes; none of it is shown |
| `ESC [ N` notes `$0E` | the same (BananaCom) |
| `ESC [ M` notes `$0E` | the same, though `ESC [ M` is also "delete line" |
| `ESC [ = Ps M` | which of these start music: 0 the first, 1 the first two, 2 all three (how NightCarrier starts; CTerm starts at 1) |

- Only without parameters: `ESC [ 1 M` always deletes a line.
- The notes are made of `A`–`G L M N O P S T`, digits and `. - + # < >`
  and spaces, at most 4096 of them. Any other byte means it isn't music:
  it's dropped, and the byte is obeyed as usual. So is a tune that stops
  for half a second before its `$0E`.
- After `ESC [ M`, text of only those characters is held back until a
  `$0E` makes it a tune. Another byte, or half a second without one, makes
  it a delete line, and the text is shown.
- `ESC [ M` is often written with the first letter of the tune's own `MF`
  or `MB`: after it, a first letter of `B F L S`, or an `N` without a
  number, has the `M` put back.
- A `$0F` straight after the music isn't shown: boards send it to put
  other terminals right again.

The notes are IBM BASIC's `PLAY`: `MN` `ML` `MS` (normal, legato,
staccato: 7/8, all and 3/4 of the note's time), `T` tempo (32–255 quarter
notes a minute, 120), `O` octave (0–6, 4) and `<` `>`, `L` length (1–64,
4), `N` note by number (0–71), `A`–`G` and the pause `P` with `+` `#` `-`,
a length and `.`. C in octave 0 is 65.406 Hz. `MF` (wait for the music) is
treated as `MB`: the text never waits. Settings carry over from one string
to the next during a call.

## CTerm extensions (TERM-23)

From SyncTERM's published CTerm manual. NightCarrier says it is CTerm, so
Synchronet boards use these. Not on the Amiga flavour.

| Sequence | Meaning |
|---|---|
| `ESC [ c` | device attributes: answers `ESC [ = 67;84;101;114;109;1;213 c` ("CTerm" 1.213) |
| `ESC [ < c` | CTerm attributes: answers `ESC [ < 0;1;2;5 c` (loadable fonts, bright backgrounds, font selection) |
| `ESC [ s ; f SP D` | put font `f` in slot `s` (0 normal, 1 bold, 2 blink, 3 both; see `?31` / `?34`) |
| `ESC P CTerm:Font:f:base64 ESC \` | a font the board sends, into slot `f` (46 or above): 256 glyphs of 8×16, 8×14 or 8×8 |
| `ESC [ = 1 n` | font state: `ESC [ = 1 ; first free font ; last result (0 done, 1 failed, 99 none) ; slot 0 ; 1 ; 2 ; 3 n` |
| `ESC [ = 2 n` | modes: `ESC [ = 2 ; each private mode that is on … n` |
| `ESC [ = 3 n` | font size: `ESC [ = 3 ; height ; width n` |
| `ESC [ 0 ; r ; g ; b t` / `ESC [ 1 ; r ; g ; b t` | background / text colour, drawn with the nearest of the 16 |

Fonts: 0 and 26 are the CP437 font in use. 32 and 33 are the Commodore 64
upper and lower case sets, 34 and 35 the Commodore 128's, 36 the Atari's,
40 (Topaz Plus) and 42 (Topaz) both the Amiga font, 43 Prestel (Viewdata)
and 44 the Atari ST's. Each is the font that profile uses (its ROM or its
built-in Unscii font), scaled to the screen's cells. Bytes pick glyphs as
SyncTERM does: Commodore by screen code, Atari by ATASCII (bit 7
inverse), Prestel 0x20–0x7F letters and, with bit 7 set, mosaics. Any
other number fails and the font state report says so. A new call starts
with no fonts but the CP437 one; up to 24 others are kept at once.

Waiting answers are capped at 1 KB, so a flood of queries can't make
NightCarrier send many times what the board sent. [Fuzz]

## Scroll regions [V]

BBS full-screen editors, chat and status bars use a scroll region
(`DECSTBM`, VT100 rules as in xterm and SyncTERM):

- LF, `ESC D`, `ESC E` and wrapping at the region's bottom row scroll only
  the region. `ESC M` at its top row scrolls it down. Lines scrolled out of
  a region are lost; they don't go into the scrollback. Only whole-screen
  scrolling does.
- Empty rows and cells that scrolling, inserting and deleting leave (LF,
  `ESC M`, `ESC [ S/T/L/M/P/@`) take the current background colour, as
  CTerm's manual says. (tmux does the same, except for `P`.)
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
