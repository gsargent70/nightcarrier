# VT52 family: what the profiles do

The VT52 and CP/M profiles (`crates/vt52`) follow the terminals' published
documentation: DEC's VT52 manuals for the VT52, and the Lear Siegler
ADM-3A manual plus Kaypro's video documentation for CP/M. They haven't been
compared with real hardware or an emulator (there's no free ROM-less
reference to check against), so anything a board shows differently is
worth a bug report.

Both profiles are 80×24, plain ASCII, in one colour (white for the VT52,
green for the Kaypro; amber and the others in the entry's colours), drawn
with the ANSI / PC profile's font and its font setting.

## VT52 (`vt52`)

| Code | Action |
|---|---|
| `$07` | Bell |
| `$08` | Left (stops at column 0) |
| `$09` | Next multiple of 8 (stops at the last column) |
| `$0A` | Down; scrolls at the bottom |
| `$0D` | Column 0 |
| `ESC A` / `ESC B` | Up / down (stop at the edges, no scrolling) |
| `ESC C` / `ESC D` | Right / left (stop at the edges) |
| `ESC F` / `ESC G` | Graphics mode on / off: `^`–`~` become the VT52's graphics |
| `ESC H` | Home |
| `ESC I` | Reverse line feed: up, scrolling down at the top |
| `ESC J` | Erase to the end of the screen |
| `ESC K` | Erase to the end of the line |
| `ESC Y` *r* *c* | Go to row *r*−32, column *c*−32 (a row past the bottom is ignored) |
| `ESC Z` | Identify: answers `ESC / K` |
| `ESC =` `ESC >` `ESC [` `ESC \` `ESC <` | Keypad and hold modes: ignored |

Text never wraps: at the last column, each new character overwrites it, as
on the real terminal. Other control codes, DEL and bytes with the top bit
set are ignored.

The VT52's graphics characters (fractions, scan lines, subscripts, ¶) are
drawn with the nearest PC font shapes and copied as the matching Unicode
characters.

**Keys:** the arrows send `ESC A`–`ESC D`.

## CP/M: ADM-3A with Kaypro extras (`cpm`)

| Code | Action |
|---|---|
| `$07` | Bell |
| `$08` / `$0C` | Left / right |
| `$0A` / `$0B` | Down (scrolls at the bottom) / up |
| `$0D` | Column 0 |
| `$17` | Erase to the end of the screen |
| `$18` | Erase to the end of the line |
| `$1A` | Clear the screen and home |
| `$1E` | Home |
| `ESC =` *r* *c* | Go to row *r*−32, column *c*−32 |
| `ESC E` / `ESC R` | Insert / delete a line |
| `ESC T` / `ESC Y` | Erase to the end of the line / screen |
| `ESC B` *n* / `ESC C` *n* | Attribute *n* on / off: 0 reverse, 2 blink, 3 underline, 4 cursor, 6 save cursor, 7 restore cursor (1, half intensity, and 5 aren't shown) |
| `ESC *` *r* *c*, `ESC` space *r* *c* | Set / clear a pixel: skipped |
| `ESC L` / `ESC D` + 4 bytes | Draw / erase a line: skipped |

Text wraps at the right edge.

**Keys:** the arrows send the ADM-3A's Ctrl-K / Ctrl-J / Ctrl-H / Ctrl-L,
which WordStar-style CP/M programs also understand.
