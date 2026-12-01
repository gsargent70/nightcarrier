# Apple II terminal behaviour

NightCarrier's Apple II profiles follow what the Apple IIe and IIc's
**80-column firmware** does with text sent to the screen (`COUT`), because
that's what Apple II BBS software writes to and what Apple II terminal
programs reproduce. Sources: Apple's published firmware listings and
technical reference manuals, and the character-set tables in Wikipedia's
*Apple II character set* and *MouseText* articles. No Apple or terminal code
was copied.

Labels: **[D]** documented behaviour, **[I]** NightCarrier's interpretation
where a terminal has to choose. Unlike the Commodore and Atari profiles,
this one hasn't been compared with a real Apple in an emulator yet.

## Screen

- Two profiles: **Apple II (40 columns)** and **Apple II (80 columns)**
  (a IIe with an 80-column card, a IIc or a IIgs), both 24 rows. [D]
  Ctrl-Q / Ctrl-R (switch to 40 / 80 columns) are ignored: the entry's
  machine decides. [I]
- Text is one colour on black. The palette offers the monitor colours
  black, white, green and amber; new entries start green. [I]
- Upper and lower case, as on the IIe and later. [D]
- Writing in the last column wraps the cursor to the next row at once, so a
  full-width line followed by CR leaves a blank row, as on an Apple. [D]

## Characters

- **Bit 7 is ignored**: the Apple sends and stores text with the high bit
  set, so `$C1` and `$41` are both `A`. Control codes are recognised the
  same way (`$8D` is CR). [D]
- `$20`–`$7F` print; `$7F` shows as a checkerboard. [D]
- **Inverse video:** Ctrl-O (`$0F`) starts it, Ctrl-N (`$0E`) ends it. [D]
- **MouseText** (enhanced IIe, IIc, IIgs): ESC (`$1B`) switches it on and
  Ctrl-X (`$18`) off. While it's on, *inverse* `@`–`_` (`$40`–`$5F`) show
  as the 32 MouseText symbols, in normal video, so boards send
  `$0F $1B … $18 $0E` around them. [D] Other characters are unaffected.
- NightCarrier shows MouseText as on the IIe and IIc: `$46` and `$47` are
  the two halves of the running man (the IIgs changed them). [D/I]

## Control codes

| Byte | Meaning |
|---|---|
| `$07` | bell (ignored for now) |
| `$08` | cursor left, without erasing; from column 0 to the end of the row above; nothing at the top-left [D] ([I] at the top-left) |
| `$0A` | line feed: down a row, scrolling at the bottom [D] |
| `$0B` | clear from the cursor to the end of the screen [D] |
| `$0C` | clear the screen and home the cursor [D] (scrollback mode keeps history, like the other machines) |
| `$0D` | carriage return: column 0 of the **next** row, as Apple output does [D]; an LF straight after it is ignored, so CR LF from boards written for other machines doesn't double-space [I] |
| `$0E` / `$0F` | normal / inverse video [D] |
| `$11` / `$12` | 40 / 80 columns (ignored, see above) |
| `$15` | quit the 80-column firmware (ignored) |
| `$16` / `$17` | scroll the screen down / up a row; the cursor stays [D] |
| `$18` / `$1B` | MouseText off / on [D] |
| `$19` | home the cursor without clearing [D] |
| `$1A` | clear the cursor's row; the cursor stays [D] |
| `$1C` | cursor right (forward space), wrapping like a printed character [D] |
| `$1D` | clear from the cursor to the end of the row [D] |
| `$1F` | cursor up, stopping at the top [D] |

All other control codes, including tab, do nothing. [D]

ProTERM's own "ProTERM Special Emulation" (cursor positioning and repeats on
top of MouseText) isn't published, so it isn't supported; boards that offer
ANSI work with the ANSI / PC profile.

## Keyboard

Typed characters are sent as ASCII. Enter sends CR, Backspace and ← send
Ctrl-H, → sends Ctrl-U, ↑ Ctrl-K and ↓ Ctrl-J (the IIe's arrow codes),
Delete sends `$7F`, and Ctrl+letter sends the control code. [D]

## Font

- **Built in:** Unscii's ASCII glyphs (public domain) with NightCarrier's
  own MouseText, drawn after the Unicode 13 shapes.
- **The Apple's own:** the video ROM is copyrighted, so it isn't bundled.
  Choose a 2 KiB character set or a 4 / 8 KiB IIe or IIc video ROM in
  **Terminal → Settings…** (the first 2 KiB, the US set, is used).
  NightCarrier also looks for unpacked MAME ROM sets (`apple2ee`, `apple2c`,
  `apple2e`). In the ROM each screen code has 8 bytes of 7 pixels; normal
  characters are at `$80`–`$FF` and MouseText at `$40`–`$5F`. [D] ROM dumps
  differ in bit order and in whether a set bit is lit, so NightCarrier works
  both out from the glyphs (the space must be blank, and an `L` has its
  top on the left). A ROM without MouseText (the original IIe) gets the
  built-in MouseText. [I] This has been tested with made-up ROMs only.

## Export

**Copy as Apple II text** writes the stream above: CR between rows, with
Ctrl-O / Ctrl-N and ESC / Ctrl-X around inverse text and MouseText, so it
reproduces the screen when fed back. Plain-text export uses the Unicode
MouseText symbols.
