# ZMODEM in NightCarrier

ZMODEM is the transfer protocol PC BBSes use (Synchronet, Mystic, Renegade,
WWIV, …). NightCarrier implements it from the public protocol description
(Chuck Forsberg, *The ZMODEM Inter Application File Transfer Protocol*,
1988), in `crates/transfer/src/zmodem.rs`. It is sans-IO like XMODEM and
Punter: the engine takes received bytes and timer ticks and returns bytes
to send.

## What's supported

| | Receive (download) | Send (upload) |
|---|---|---|
| Batches | yes: every file in the batch is saved | one file per transfer |
| Frames | hex, binary (CRC-16), binary32 (CRC-32) | binary32 if the receiver offers CRC-32, else binary |
| Error recovery | `ZRPOS` back to the last good byte | restarts from the receiver's `ZRPOS` |
| Flow | full streaming (`CANFDX`, `CANOVIO`) | 1 KiB subpackets, a `ZCRCQ` ack request every 8 KiB, at most 32 KiB unacknowledged |
| Escaping | any (`ZDLE`, `ZRUB0/1`, flow-control bytes ignored) | `ZDLE`, DLE, XON/XOFF (and high-bit forms), CR after `@`; all control bytes when the receiver asks (`ESCCTL`) |
| Abort | 5 × CAN from the other end | sends 10 × CAN + 10 × BS |

Not supported: resume (`ZCRESUM`), compression, and remote commands.
`ZCOMMAND` is always refused (answered `ZCOMPL` with an error), never run.

## Safety

- A received file name is cut down to its last path part. Control
  characters and leading dots are removed, and an empty name becomes
  `download`. A sender can't write outside the download folder or make a
  hidden file.
- Downloads never overwrite: `GAME.ZIP` becomes `GAME (1).ZIP`, and so on.
  Each file is saved as soon as it completes. Files that finished before a
  cancel or a dropped line are kept.

## In the app

- **Auto-start** (Settings → Transfers, on by default): when the BBS sends
  a ZMODEM header (`**` CAN `B00`), NightCarrier starts receiving. Text
  before the header is still drawn. When the BBS waits for an upload
  (`**` CAN `B01`), NightCarrier opens the file chooser for **Zmodem
  Send**.
- **By hand:** Transfer → Zmodem Receive (Alt+Z) / Zmodem Send… (Alt+Y).
- **Download folder** (Settings → Transfers): defaults to the desktop's
  Downloads folder (`XDG_DOWNLOAD_DIR`, then `user-dirs.dirs`, then
  `~/Downloads`).
- Over Telnet, binary mode is negotiated, so 8-bit data passes intact.

## Testing against lrzsz

`lrzsz` (`sz` / `rz`; Arch installs them as `lrzsz-sz` / `lrzsz-rz`) is the
reference implementation. The `zmodem_lrzsz` example drives our engines
against it over pipes:

```sh
cargo run -p nightcarrier-transfer --example zmodem_lrzsz -- recv OUTDIR FILE...  # sz → us (batch)
cargo run -p nightcarrier-transfer --example zmodem_lrzsz -- send FILE WORKDIR    # us → rz
LRZSZ_OPTS=-e  ...   # make lrzsz escape all control characters
ZLOG=DIR       ...   # record both directions (out.bin, in.bin)
```

Checked on 2026-11-16 with lrzsz 0.12.20: receive of a four-file batch
(300 KB random, 7 bytes, empty, 70 KB of CAN bytes) and of a 2 MB file;
send of the same files; both with and without `-e`; plus `sz -8` (8 KiB
blocks). All files were byte-identical.

For the whole app, a fake BBS on localhost is enough:

```sh
socat TCP-LISTEN:6470,reuseaddr EXEC:'sh -c "printf Hi\\\\r\\\\n; sleep 1; exec lrzsz-sz FILE"'
./target/debug/nightcarrier 127.0.0.1:6470     # downloads start by themselves
```

For uploads, run `lrzsz-rz` instead of `lrzsz-sz`. When testing with the
`test-control` feature, write the test config with `"zmodemAuto": false`
first and use `send zmodem PATH`; otherwise the upload offer opens a file
chooser on the desktop.
