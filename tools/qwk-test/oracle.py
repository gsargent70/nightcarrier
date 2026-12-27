#!/usr/bin/env python3
"""Checks crates/qwk against packets made and read by this program.

It writes QWK packets its own way (Python's zipfile and struct, from the
layout in docs/qwk.md), has NightCarrier's code read them (the qwk_peer
example) and compares every field; then has NightCarrier write reply
packets and reads those back here. Nothing in this file comes from the
Rust code, so a mistake both sides share has to be made twice.

usage: oracle.py PEER WORKDIR [ROUNDS]
"""
import json
import random
import struct
import subprocess
import sys
import zipfile
from pathlib import Path

NL = 0xE3
WORDS = ("modem carrier baud sysop door packet reply quoted café naïve über "
         "the a of and retro ┌─┐ ½ ° ñ thread netmail node ANSI").split()


def cp437(text):
    return text.encode("cp437")


def pad(data, n):
    assert len(data) <= n, (data, n)
    return data + b" " * (n - len(data))


def cut(text, n=25):
    return pad(cp437(text)[:n], n)


def sentence(rng, lo, hi):
    return " ".join(rng.choice(WORDS) for _ in range(rng.randint(lo, hi)))


def make_messages(rng, count, long_ok, utf8_ok):
    out = []
    for i in range(count):
        long_ = long_ok and rng.random() < 0.4
        body_lines = [sentence(rng, 0, 14) for _ in range(rng.randint(0, 12))]
        while body_lines and not body_lines[-1]:
            body_lines.pop()
        utf8 = utf8_ok and rng.random() < 0.3
        if utf8:
            body_lines.append("こんにちは — π ✓")
        y, mo, d = rng.choice([1985, 1999, 2000, 2026, 2079]), rng.randint(1, 12), rng.randint(1, 28)
        h, mi = rng.randint(0, 23), rng.randint(0, 59)
        out.append({
            "conference": rng.choice([0, 1, 7, 1001, 2003, 65535]),
            "number": rng.randint(1, 9999999),
            "to": sentence(rng, 4, 6) if long_ else rng.choice(["All", "Greg", "Digital Man"]),
            "from": rng.choice(["Digital Man", "Somebody Else", "X", "ABCDEFGHIJKLMNOPQRSTUVWXY"]),
            # Synchronet's own lines before the text, which aren't part of it.
            "via": rng.random() < 0.2,
            "subject": sentence(rng, 6, 9) if long_ else sentence(rng, 1, 3)[:25].strip(),
            "when": f"{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}",
            "private": rng.random() < 0.2,
            "reference": rng.choice([0, 0, rng.randint(1, 99999999)]),
            "body": "\n".join(body_lines),
            "utf8": utf8,
            "deleted": rng.random() < 0.1,
        })
    return out


def write_qwk(path, rng, messages, mode, compress, id_="VERT"):
    """mode: plain, kludges or headers."""
    dat = bytearray(pad(b"Produced by the test oracle", 128))
    headers = []
    for i, m in enumerate(messages):
        body = bytearray()
        if m["via"] and not m["utf8"]:
            body += b"@VIA: VERT/OTHER" + bytes([NL]) + b"@TZ: 41e0" + bytes([NL])
        if mode == "kludges":
            any_ = False
            for name in ("to", "subject"):
                if len(cp437(m[name])) > 25:
                    body += cp437(f"{name.capitalize()}: {m[name]}") + bytes([NL])
                    any_ = True
            if any_:
                body += bytes([NL])
        if m["utf8"]:
            body += m["body"].encode() + b"\n"
        elif m["body"]:
            for line in m["body"].split("\n"):
                # Trailing spaces, as some doors leave them.
                # Colour codes, which aren't text: ANSI and Synchronet's Ctrl-A.
                colour = rng.choice([b"", b"", b"\x1b[1;33m", b"\x01h", b"\x01n\x1b[0m"])
                body += colour + cp437(line) + (b" " if rng.random() < 0.2 else b"") + bytes([NL])
        filler = b"\0" if rng.random() < 0.3 else b" "
        body += filler * (-len(body) % 128)
        if mode == "headers":
            w = m["when"]
            stamp = w[0:4] + w[5:7] + w[8:10] + w[11:13] + w[14:16] + "33"
            sep = rng.choice([": ", " = ", ":"])
            headers.append(f"[{len(dat):x}]")
            for k, v in (("Utf8", "true" if m["utf8"] else "false"),
                         ("Message-ID", f"<{i}@example.invalid>"),
                         ("WhenWritten", f"{stamp}-0800  41e0"),
                         ("Sender", m["from"]), ("To", m["to"]),
                         ("Subject", m["subject"]),
                         ("Conference", str(m["conference"]))):
                headers.append(f"{k}{sep}{v}")
            headers.append("")
        w = m["when"]
        date = f"{w[5:7]}-{w[8:10]}-{w[2:4]}{w[11:16]}"
        head = (b"*" if m["private"] else b" ")
        head += pad(str(m["number"]).encode(), 7) + date.encode()
        head += cut(m["to"]) + cut(m["from"]) + cut(m["subject"]) + b" " * 12
        head += pad(str(m["reference"]).encode() if m["reference"] else b"", 8)
        head += pad(str(1 + len(body) // 128).encode(), 6)
        head += bytes([226 if m["deleted"] else 225])
        head += struct.pack("<HH", m["conference"], (i + 1) & 0xFFFF) + b" "
        assert len(head) == 128
        dat += head + body
    conferences = sorted({m["conference"] for m in messages} | {0, 1001})
    listed = [c for c in conferences if c != 7]  # one the board doesn't list
    control = ["Vertrauen", "Riverside, CA", "000-000-0000", "Digital Man",
               f"12345,{id_}", "12-26-2026,21:05:00", "GREG", "", "0",
               str(len(messages)), str(len(listed) - 1)]
    for c in listed:
        control += [str(c), f"Area {c}"]
    control += ["HELLO", "NEWS", "GOODBYE"]
    method = zipfile.ZIP_DEFLATED if compress else zipfile.ZIP_STORED
    lower = rng.random() < 0.3
    with zipfile.ZipFile(path, "w", method) as z:
        def add(name, data):
            z.writestr(name.lower() if lower else name, data)
        add("CONTROL.DAT", "\r\n".join(control).encode("cp437") + b"\r\n")
        add("MESSAGES.DAT", bytes(dat))
        add("NEWS", b"\x1b[1mNews\x1b[0m of the day\r\nline two\r\n")
        if mode == "headers":
            add("HEADERS.DAT", "\r\n".join(headers).encode())
    return listed


def check_read(peer, path, messages, mode, listed):
    got = json.loads(subprocess.run([peer, "read", str(path)], check=True,
                                    capture_output=True, text=True).stdout)
    assert got["id"] == "VERT" and got["user"] == "GREG", got["id"]
    assert got["name"] == "Vertrauen" and got["sysop"] == "Digital Man"
    assert not got["damaged"]
    want_conf = [[c, f"Area {c}"] for c in listed]
    live = [m for m in messages if not m["deleted"]]
    if any(m["conference"] == 7 for m in live):
        want_conf.append([7, "Conference 7"])
    assert got["conferences"] == want_conf, (got["conferences"], want_conf)
    assert got["bulletins"] == [["NEWS" if got["bulletins"][0][0].isupper() else "news",
                                 "News of the day\nline two"]], got["bulletins"]
    assert len(got["messages"]) == len(live), (len(got["messages"]), len(live))
    for g, m in zip(got["messages"], live):
        for key in ("conference", "number", "when", "private", "reference", "from"):
            assert g[key] == m[key], (key, g[key], m[key])
        for key in ("to", "subject"):
            want = m[key]
            if mode == "plain":
                want = cp437(want)[:25].decode("cp437").strip()
            assert g[key] == want, (key, g[key], want)
        want = "\n".join(line.rstrip() for line in m["body"].split("\n"))
        # Blank lines after To:, Subject: and @VIA: lines aren't part of the text
        # (Synchronet's QWK page says to ignore them), so a message that
        # begins with blank lines loses them when it has such lines.
        lines_before = m["via"] and not m["utf8"]
        if lines_before or (mode == "kludges"
                            and any(len(cp437(m[k])) > 25 for k in ("to", "subject"))):
            want = want.lstrip("\n")
        assert g["body"] == want, (g["body"], want)
    return got


def check_rep(peer, work, rng, long_):
    replies = []
    for _ in range(rng.randint(1, 8)):
        replies.append({
            "conference": rng.choice([0, 1001, 2003, 65535]),
            "to": sentence(rng, 4, 6) if rng.random() < 0.4 else "Digital Man",
            "subject": sentence(rng, 6, 9) if rng.random() < 0.4 else "Re: Hello",
            "private": rng.random() < 0.3,
            "reference": rng.choice([0, rng.randint(1, 99999999)]),
            "body": "\n".join(sentence(rng, 0, 40) for _ in range(rng.randint(1, 9))).rstrip() or "x",
        })
    lines = "".join("\t".join([str(r["conference"]), r["to"], r["subject"],
                               "1" if r["private"] else "0", str(r["reference"]),
                               r["body"].replace("\n", "\\n")]) + "\n" for r in replies)
    out = work / "VERT.REP"
    subprocess.run([peer, "rep", str(out), "vert", "Greg", "1" if long_ else "0"],
                   input=lines, text=True, check=True)
    with zipfile.ZipFile(out) as z:
        assert z.testzip() is None
        assert z.namelist() == ["VERT.MSG"], z.namelist()
        info = z.getinfo("VERT.MSG")
        assert info.date_time[:5] == (2026, 12, 26, 21, 5), info.date_time
        msg = z.read("VERT.MSG")
    assert len(msg) % 128 == 0
    assert msg[:128] == pad(b"VERT", 128)
    at = 128
    for i, r in enumerate(replies):
        h = msg[at:at + 128]
        assert h[0:1] == (b"*" if r["private"] else b" ")
        assert h[1:8] == pad(str(r["conference"]).encode(), 7)
        assert h[8:21] == b"12-26-2621:05", h[8:21]
        assert h[21:46] == cut(r["to"].strip()), (h[21:46], r["to"])
        assert h[46:71] == cut("Greg")
        assert h[71:96] == cut(r["subject"].strip())
        assert h[96:108] == b" " * 12
        assert h[108:116] == pad(str(r["reference"]).encode() if r["reference"] else b"", 8)
        blocks = int(h[116:122])
        assert h[122] == 225
        assert struct.unpack("<HH", h[123:127]) == (r["conference"], i + 1)
        assert h[127:128] == b" "
        body = msg[at + 128:at + blocks * 128]
        assert len(body) == (blocks - 1) * 128
        text = body.rstrip(b" ")
        assert text.endswith(bytes([NL])) and len(body) - len(text) < 128
        got_lines = [l.decode("cp437") for l in text[:-1].split(bytes([NL]))]
        assert all(len(l) <= 79 for l in got_lines), got_lines
        want_first = []
        if long_:
            for name in ("to", "subject"):
                if len(r[name].strip()) > 25:
                    want_first.append(f"{name.capitalize()}: {r[name].strip()}")
            if want_first:
                want_first.append("")
        assert got_lines[:len(want_first)] == want_first, (got_lines[:3], want_first)
        got_words = " ".join(got_lines[len(want_first):]).split()
        assert got_words == r["body"].split(), (got_words, r["body"].split())
        # A line of the reply that fits is never broken.
        for line in r["body"].split("\n"):
            if len(line) <= 79 and line.strip():
                assert line.rstrip() in got_lines, line
        at += blocks * 128
    assert at == len(msg)


def main():
    peer, work = sys.argv[1], Path(sys.argv[2])
    rounds = int(sys.argv[3]) if len(sys.argv) > 3 else 60
    packets = messages_read = reps = 0
    for seed in range(rounds):
        rng = random.Random(seed)
        mode = ["plain", "kludges", "headers"][seed % 3]
        messages = make_messages(rng, rng.randint(0, 30), mode != "plain", mode == "headers")
        path = work / "VERT.QWK"
        listed = write_qwk(path, rng, messages, mode, compress=seed % 2 == 0)
        try:
            got = check_read(peer, path, messages, mode, listed)
        except AssertionError:
            print(f"seed {seed} ({mode}) failed", file=sys.stderr)
            raise
        assert got["long_fields"] == (mode == "headers" or (
            mode == "kludges" and any(len(cp437(m[k])) > 25 for m in messages
                                      if not m["deleted"] for k in ("to", "subject")))), seed
        packets += 1
        messages_read += len(got["messages"])
        check_rep(peer, work, rng, long_=seed % 2 == 1)
        reps += 1
    print(f"ok: {packets} packets ({messages_read} messages) read as written, "
          f"{reps} reply packets written as expected")


if __name__ == "__main__":
    main()
