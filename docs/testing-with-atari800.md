# Checking the Atari profile against a real Atari OS

`tools/atari-test/e_oracle.py` prints an ATASCII stream through the real
Atari screen editor (`E:`) in the **atari800** emulator. It then compares
the resulting screen memory and cursor with what NightCarrier's ATASCII
interpreter produces, cell by cell.

```sh
python3 tools/atari-test/e_oracle.py tools/atari-test/cases/ll_wrap_into_next.ata
# cells differing: 0/960; cursor atari=(1, 3) nightcarrier=(1, 3)

for f in tools/atari-test/cases/*.ata; do
    python3 tools/atari-test/e_oracle.py "$f" >/dev/null || echo "FAIL $f"
done
```

## How it works

1. The script builds a small XEX: about 40 bytes of hand-assembled 6502
   code plus the stream. The code sets a 0 left margin, hides the cursor,
   sends "clear screen + stream" to IOCB 0 with one CIO call, and executes
   `BRK`.
2. atari800 runs headless (`SDL_VIDEODRIVER=dummy`, `-turbo`) with `-bbrk`,
   so the `BRK` drops into its monitor. The monitor dumps `$0000`–`$BFFF`
   to a file and quits. No keystrokes, no window.
3. The screen RAM (`SAVMSC`) holds internal character codes with bit 7 for
   inverse video, and `ROWCRS`/`COLCRS` hold the cursor. The script compares
   them with
   `cargo run -p nightcarrier-atari --example atascii_screen -- FILE`.

## ROMs

- **Use explicit ROMs.** Started with an empty config, atari800 *downloads*
  Atari's ROMs from the internet on first run. The script always writes a
  private config naming the ROMs, so that never happens, and it stops if it
  sees a download. Your `~/.atari800.cfg` is never touched.
- **Where they come from.** `ATARI_ROMS` names a folder holding
  `ATARIXL.ROM` (optionally `ATARIBAS.ROM` and `ATARIOSB.ROM`). It defaults
  to `local/atari-roms` in the repo, which is git-excluded: the ROMs are
  copyrighted and are never committed.
- **Without an XL ROM** the emulator's built-in AltirraOS is used
  (`-xl-rev altirra`).
- **Debugger path limit.** atari800's monitor truncates long command lines,
  so the dump uses a relative file name inside the work folder.

## Cases

`tools/atari-test/cases/*.ata` covers:
- control codes and ESC
- inverse video
- cursor wrapping
- tabs
- scrolling
- every logical-line rule in [atari-atascii-spec.md](atari-atascii-spec.md)

All 35 cases match the real XL OS (revision 2).

## The Atari font for local testing

NightCarrier can read the font straight out of an OS ROM. Point
**Settings → Atari character set** at `local/atari-roms/ATARIXL.ROM`, or in
tests use `ncctl.py font atari PATH`.
