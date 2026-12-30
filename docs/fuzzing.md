# Fuzzing

NightCarrier reads bytes from BBSes it doesn't control, and files a user
may have been handed (fonts, ROMs, address-book entries). The fuzzer in
`crates/fuzz` feeds all of them unexpected input, looking for panics,
hangs and broken state.

It runs on stable Rust with no extra crates (no `cargo-fuzz`, which needs
nightly). It isn't coverage-guided, so it makes up for that with structure:
- each target's own tokens (escape codes, Telnet commands, colour and
  cursor codes);
- real transcripts: complete XMODEM, Punter and ZMODEM transfers between
  NightCarrier's own senders and receivers;
- mutations: bit flips, deletions, splices, truncation, and repeats of up to
  2,000 copies (floods, very long parameter lists).

## Targets

| Target | What it covers |
|---|---|
| `c64`, `vic20`, `plus4`, `pet`, `pet80`, `c128`, `atari`, `ansi`, `amiga`, `amiga-pc`, `viewdata`, `minitel`, `coco` | The machine's interpreter, in random-sized pieces, on a scrollback and a fixed screen; then export of the screen, fed back in; glyph and fallback lookups |
| `telnet` | The Telnet decoder and encoder |
| `xmodem-rx`, `punter-rx`, `multi-rx`, `ymodem-rx`, `zmodem-rx`, `kermit-rx` | Receivers, with time passing (timeouts, retries) and cancel |
| `xmodem-tx`, `punter-tx`, `multi-tx`, `ymodem-tx`, `zmodem-tx`, `kermit-tx` | Senders, fed what a receiver might answer |
| `fonts` | PSF console fonts, Amiga font files and Kickstart ROMs, Atari and Commodore character ROMs |
| `book` | `.ccgbbs` entries, BBS lists and NightCarrier's own config |
| `qwk` | QWK mail packets: the input as a packet, and as each file inside one |

Besides not panicking, each run checks:
- **Screens:** the cursor is inside the viewport, no row is wider than the
  screen, and the history is within its limit.
- **Replies:** a machine answers at most 4 KiB per batch; Telnet's replies
  are in proportion to its input.
- **Settings:** whatever is rescued from a damaged settings file saves
  and reads back whole.
- **Mail:** every message that reads can be quoted and answered, no
  reply line is longer than 79 characters, and the replies read back as
  that many messages.
- **Transfers:** nothing larger than `MAX_FILE` is kept, and ZMODEM file
  names have no `/`.

## Running it

`cargo test --workspace` includes a short, fixed run of every target
(`crates/fuzz/tests/smoke.rs`, under a second).

For a longer run with fresh seeds:

```sh
cargo run --release -p nightcarrier-fuzz -- all 1200      # 20 minutes, all targets
cargo run --release -p nightcarrier-fuzz -- zmodem-rx 300 # 5 minutes, one target
```

A failing input is saved as `fuzz-failures/TARGET-SEED.bin` (a third
argument sets the folder) and the run stops. Reproduce it with:

```sh
cargo run --release -p nightcarrier-fuzz -- replay TARGET FILE SEED
```

Fix the bug, add a unit test for it in the crate that had it, and run the
target again.

## Limits

The fuzzing also prompted two memory limits:
- **Scrollback:** the most recent 100,000 rows are kept
  (`Screen::MAX_HISTORY`, about 64 MiB at 80 columns); older rows are dropped
  1,000 at a time. A selection moves with its text.
- **Received files:** XMODEM, Punter and ZMODEM keep at most 256 MiB per file
  (`MAX_FILE`). A larger file fails the transfer with "file larger than
  256 MiB" and cancels it.

## Found so far

- **Viewdata:** each clear-screen moves a page into the scrollback, but
  Viewdata never trimmed the history, so a flood of pages (8,000 in the
  failing input) would grow memory without limit.
- PC font files: a PSF font with zero-height glyphs, or a PSF1 file cut off
  after its first two bytes, crashed NightCarrier when chosen in Settings. A
  zero-height PSF2 font could also have spent minutes building a table of
  four billion entries. Glyphs must now be 1 to 32 pixels tall.
