# QWK mail packets

What `crates/qwk` reads and writes. QWK is the offline-mail format most PC
boards offer (Synchronet, Mystic, WWIV and others): the board packs your
new messages into `BBSID.QWK`, you read and answer them off line, and
upload your answers as `BBSID.REP`.

Sources: the published QWK layout (Patrick Y. Lee's *QWK Mail Packet File
Layout*), the QWKE extension's long-field lines, and Synchronet's
description of its `HEADERS.DAT`. Nothing here comes from another
program's code.

## The packet

A ZIP file (stored or deflated members). Packets packed with ARJ, LHA or
another packer are refused with a message that says to choose ZIP on the
board. Member names are matched without regard to case.

| File | What it is |
|---|---|
| `CONTROL.DAT` | The board, your name there and the conferences. Required |
| `MESSAGES.DAT` | The messages, in 128-byte blocks |
| `HEADERS.DAT` | Synchronet: fields too long for the blocks, and which messages are UTF-8 |
| `*.NDX`, `DOOR.ID` | Indexes and the door's name: not needed, not read |
| welcome, news, goodbye, `BLT-*` | Text files, shown as bulletins |

### CONTROL.DAT

Text, one item a line:

1. Board name 2. City 3. Phone 4. Sysop 5. `serial,BBSID`
6. Packet date 7. Your name 8. (blank) 9. `0` 10. Message count
11. Number of conferences, less one. Then, for each conference, its number
and its name on two lines; then the names of the welcome, news and goodbye
files.

The `BBSID` (up to eight letters and digits) names the reply packet. If the
line has none, the packet's own file name is used.

### MESSAGES.DAT

The first block is the mail door's notice. Each message is one header
block and then its text in whole blocks.

| Offset | Length | Field |
|---|---|---|
| 0 | 1 | Status: `*` and `+` are private, everything else public |
| 1 | 7 | Message number, in digits (in a reply: the conference number) |
| 8 | 13 | `MM-DD-YYHH:MM`; years below 80 are 20xx |
| 21 | 25 | To |
| 46 | 25 | From |
| 71 | 25 | Subject |
| 96 | 12 | Password (unused) |
| 108 | 8 | The number of the message this answers, in digits |
| 116 | 6 | Blocks in this message, the header included, in digits |
| 122 | 1 | 225 active, 226 deleted (passed over) |
| 123 | 2 | Conference number, low byte first |
| 125 | 2 | The message's place in the packet |
| 127 | 1 | Network tag |

Text is in the PC character set (code page 437). Lines end with `$E3`;
CR and LF are taken as line ends too. The last block is padded with spaces
or NULs. ANSI colour sequences and Synchronet's Ctrl-A codes are taken
out, as are other control codes.

A header whose block count isn't a number ends the reading: the messages
before it are kept and the packet is marked damaged.

### Long names and subjects

- **QWKE:** lines `To:`, `From:` and `Subject:` before the text replace the
  header's 25 characters. Synchronet's `@VIA:`, `@MSGID:`, `@REPLY:`,
  `@TZ:` and `@REPLYTO:` lines there are dropped. Blank lines after any of
  these aren't part of the text.
- **HEADERS.DAT:** an `.ini` file with a section per message, named by the
  hexadecimal offset of the message's header in `MESSAGES.DAT` (`[c80]`).
  Lines are `key: value` or `key = value`. Read: `To`, `Sender`, `Subject`,
  `Conference`, `WhenWritten` (`20190807093601-0700 …`) and `Utf8`. Its
  values win over the header and the lines above. With `Utf8: true` the
  message's text is UTF-8 and its lines end with LF.

A packet with either is taken to accept long fields in replies.

## The reply packet

`BBSID.REP`: a ZIP file holding `BBSID.MSG`. Its first block is the BBSID,
padded with spaces; then each reply as a header block and text, as above,
with the **conference number** in the message-number field, your name in
From, and status `*` for a private message. Text is wrapped at 79
characters, in the PC character set (`?` for a character it lacks, and `p`
for π, whose code is the line end).

A To or Subject of more than 25 characters is cut in the header; if the
board's packet showed long fields, it also goes whole on a `To:` or
`Subject:` line before the text.

## Checks

- `tools/qwk-test/run.sh [ROUNDS]`: a separate Python program
  (`oracle.py`, Python's own `zipfile`) writes packets of every kind and
  compares what NightCarrier reads field by field, then reads the reply
  packets NightCarrier writes. Run it after any change in `crates/qwk`.
- The `qwk` fuzz target (`docs/fuzzing.md`).
- Not yet checked against a real board's mail door: that needs an account
  (`docs/HAND-TESTING.md`).
