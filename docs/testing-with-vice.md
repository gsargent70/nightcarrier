# Testing against a real C64 terminal (VICE + tcpser)

This checks NightCarrier's file transfers against real C64 software
(CCGMS 2017 v5) running in VICE. tcpser emulates a Hayes modem. NightCarrier
"dials in" to tcpser's listening port, and the emulated C64 answers.

```
NightCarrier ──TCP:6400──▶ tcpser ──ip232:25232──▶ VICE SwiftLink ($DE00) ──▶ CCGMS
```

Nothing here types into the desktop:
- NightCarrier is driven through its `test-control` socket.
- The C64 is driven through VICE's remote monitor (keyboard buffer pokes).

## Requirements

- VICE 3.x (`x64sc`, `c1541`)
- `tcpser`
- A copy of CCGMS. It is not included; use your own.

## Setup

```sh
export NC_TEST_DIR=/tmp/nightcarrier-test; mkdir -p $NC_TEST_DIR
cargo build -p nightcarrier --features test-control

# test disk: CCGMS first (so autostart runs it), then files to upload
c1541 -format "nctest,01" d64 $NC_TEST_DIR/test.d64 \
      -write ccgms.prg ccgms -write up.prg upprg -write up.seq "upseq,s"

tcpser -v 25232 -s 38400 -p 6400 &
x64sc -default -sounddev dummy \
      -acia1 -acia1mode 1 -acia1base 0xDE00 -acia1irq 1 -myaciadev 0 \
      -rsdev1 127.0.0.1:25232 -rsdev1baud 38400 \
      -remotemonitor -remotemonitoraddress 127.0.0.1:6510 \
      -autostart $NC_TEST_DIR/test.d64 &
# wait for CCGMS to start, then:
python3 -I tools/vice-test/vice_bridge.py $NC_TEST_DIR/vice.sock &
```

**Don't probe port 6510 with anything else** (e.g. `echo > /dev/tcp/…`).
VICE gets stuck on the dead client and stops answering.

## Configure CCGMS

Use `tools/vice-test/c64.py` (PETSCII hex for special keys):

| Step | Command |
|---|---|
| F7 params | `c64.py keys 88` |
| Modem → Swift / Turbo DE | `c64.py text m` twice (from User Port) |
| Baud → 9600 | `c64.py text b` until it shows 9600 |
| Protocol | `c64.py text p` toggles Punter / Xmodem |
| Back to terminal | `c64.py keys 0d` |
| Auto-answer | `c64.py text ATE1S0=1` then `c64.py keys 0d` (expect `ok`) |

Check the screen at any point with `c64.py screen`.

## Run

```sh
NIGHTCARRIER_CONTROL=$NC_TEST_DIR/nc.sock ./target/debug/nightcarrier 127.0.0.1:6400 &
# the C64 shows "ring" / "connect"
```

| Direction | C64 side | NightCarrier side |
|---|---|---|
| C64 → NC | `c64.py keys 85` (F1 Upload), `text <name>`, `keys 0d` | `ncctl.py recv punter` (or `xmodem`) |
| NC → C64 | `c64.py keys 86` (F3 Download), `text <name>`, `keys 0d`, answer the P/S/U prompt (XMODEM) | `ncctl.py send punter <file>` (or `xmodem`, `xmodem1k`) |

Poll with `ncctl.py status` until `transfer=none`. Then:
- **NC received:** `ncctl.py save <path>` and compare.
- **C64 received:** run `c64.py cmd "detach 8"` first. This flushes VICE's true-drive writes into the `.d64`. Then `c1541 -attach test.d64 -read <name> out` and compare. Re-attach with `c64.py cmd 'attach "…/test.d64" 8'`.

## Results — 2026-11-10 (VICE 3.10, tcpser, CCGMS 2017 v5, SwiftLink 9600)

| Test | Result |
|---|---|
| Punter, C64 → NC: 2100-byte SEQ | ✅ byte-identical; CCGMS 9 good / 0 bad blocks |
| Punter, NC → C64: 3000-byte PRG | ✅ byte-identical; CCGMS saved it as PRG from the type block; 13 good / 0 bad |
| XMODEM, C64 → NC: 3000-byte PRG | ✅ byte-identical (padding stripped) |
| XMODEM-1k, NC → C64: 3000-byte PRG | ✅ data identical, plus 72 bytes of `$1A` padding (CCGMS keeps padding, as XMODEM does) |

What the tests showed:
- **CCGMS 2017 uses XMODEM checksum mode only.** It ignores `C` (CRC) requests, so NightCarrier's receive starts on the NAK fallback after about 6 s. As a receiver it asks with NAK, so an XMODEM-1k send correctly drops to 128-byte blocks; 1K needs CRC.
- **The CCGMS Punter uploader sends `GOO` repeatedly while it waits.** That shows on screen before the transfer starts, which is harmless.
- **CCGMS repeats its closing Punter codes.** NightCarrier now drains input briefly after every Punter transfer, so a stray `S/B` doesn't print. Verified after the fix.
