"""Made-up boards for the itch.io and README screenshots.

`make_screenshots.py` uses these. Every board, name and address here is
invented (`.example` addresses can't exist); never photograph a real board.
The same pictures come out every time.
"""
import base64
import random

FONT = {
    "A": "0110 1001 1111 1001 1001", "B": "1110 1001 1110 1001 1110",
    "E": "1111 1000 1110 1000 1111", "G": "0111 1000 1011 1001 0111",
    "H": "1001 1001 1111 1001 1001", "I": "111 010 010 010 111",
    "K": "1001 1010 1100 1010 1001", "L": "1000 1000 1000 1000 1111",
    "M": "10001 11011 10101 10001 10001", "N": "1001 1101 1011 1001 1001",
    "O": "0110 1001 1001 1001 0110", "S": "0111 1000 0110 0001 1110",
    "T": "11111 00100 00100 00100 00100", "Y": "10001 01010 00100 00100 00100",
}


class Picture:
    """A grid of square dots; each holds a colour's name, or None."""

    def __init__(self, w, h):
        self.w, self.h = w, h
        self.dots = [[None] * w for _ in range(h)]

    def put(self, x, y, colour):
        if 0 <= x < self.w and 0 <= y < self.h:
            self.dots[y][x] = colour

    def text(self, x, y, text, colour):
        for letter in text:
            rows = FONT[letter].split()
            for dy, row in enumerate(rows):
                for dx, bit in enumerate(row):
                    if bit == "1":
                        self.put(x + dx, y + dy, colour)
            x += len(rows[0]) + 1

    def clear(self, x, y, w, h):
        for row in self.dots[y:y + h]:
            row[x:x + w] = [None] * w

    def stars(self, seed, count, bottom, colours=("star",)):
        rng = random.Random(seed)
        for _ in range(count):
            self.put(rng.randrange(self.w), rng.randrange(bottom), rng.choice(colours))

    def sun(self, cx, cy, r, stripe=2):
        for y in range(cy - r, cy + 1):
            if (y - cy) % stripe == 0 or y < cy - r * 2 // 3:
                half = int((r * r + r - (y - cy) ** 2) ** .5) - (y == cy - r)
                for x in range(cx - half, cx + half + 1):
                    self.put(x, y, "sun")

    def tower(self, cx, base, height):
        top = base - height
        for y in range(top, base):
            half = 1 + (y - top) * 3 // height
            for x in {cx - half, cx + half, cx - half + 2 * half * ((y - top) % 4) // 4}:
                self.put(x, y, "tower")
        for x, y in ((0, -1), (0, -2), (-1, -1), (1, -1), (0, 0)):
            self.put(cx + x, top + y, "tower")
        for d, n in ((4, 1), (7, 2)):
            for dy in range(-n, n + 1):
                bend = 1 if abs(dy) == n else 0
                for side in (-1, 1):
                    self.put(cx + side * (d - bend), top - 1 + dy, "wave")

    def skyline(self, seed, low, high, lit=.4, gap=2):
        """Buildings along the bottom, `low` to `high` dots tall."""
        rng, x, last = random.Random(seed), 0, 0
        while x < self.w:
            w = min(rng.choice([6, 8, 8, 10, 12]), self.w - x)
            tall = rng.randrange(low, high + 1, 2)
            while abs(tall - last) < 2:
                tall = rng.randrange(low, high + 1, 2)
            last = tall
            shade = rng.choice(["wall", "wall2"])
            for y in range(self.h - tall, self.h):
                for dx in range(w):
                    edge = dx == 0 or y == self.h - tall
                    window = (2 <= dx < w - 1 and dx % 2 == 0
                              and (y - self.h + tall) % gap == gap - 1 and tall > 3)
                    if window and rng.random() < lit:
                        self.put(x + dx, y, "window")
                    else:
                        self.put(x + dx, y, "edge" if edge else shade)
            x += w


# --- ANSI / PC (CP437) -------------------------------------------------

VGA = dict(star=8, sun=13, tower=11, wave=3, wall=1, wall2=1, edge=5, window=14, title=15)


def sgr(fg, bg=0):
    return f"\x1b[0;{'1;' if fg > 7 else ''}{30 + [0, 4, 2, 6, 1, 5, 3, 7][fg % 8]};" \
           f"{40 + [0, 4, 2, 6, 1, 5, 3, 7][bg]}m"


def ansi_picture(p):
    """Two dots a cell, as upper half blocks."""
    out = []
    for row in range(p.h // 2):
        out.append(f"\x1b[{row + 1};1H")
        for x in range(p.w):
            top, low = (VGA.get(p.dots[2 * row + i][x], 0) for i in (0, 1))
            if top == low:
                out.append(sgr(top) + ("\xdb" if top else " "))
            elif low < 8:
                out.append(sgr(top, low) + "\xdf")
            elif top < 8:
                out.append(sgr(low, top) + "\xdc")
            else:  # two bright dots: keep the upper
                out.append(sgr(top) + "\xdb")
    return "".join(out)


def at(row, col, text):
    return f"\x1b[{row};{col}H{text}"


def ansi_board():
    p = Picture(80, 32)
    p.stars(5, 46, 18)
    p.sun(60, 25, 12)
    p.tower(19, 22, 13)
    p.skyline(3, 4, 12)
    p.clear(28, 1, 46, 11)
    p.text(32, 3, "SKYLINE", "title")
    out = ["\x1b[0m\x1b[2J", ansi_picture(p)]
    grey, cyan, yellow, white = sgr(7), sgr(11), sgr(14), sgr(15)
    out.append(at(6, 35, f"{cyan}N O D E   1   {sgr(13)}\xfe{cyan}   2 4 0 0"))
    menu = [("M", "Message areas", "3 new"), ("F", "File library", "ZMODEM"),
            ("D", "Door games", "Space trading"), ("W", "Who's online", "2 callers"),
            ("O", "One-liners", ""), ("G", "Goodbye", "")]
    out.append(at(18, 4, sgr(5) + "\xda" + "\xc4" * 70 + "\xbf"))
    for i in range(3):
        out.append(at(19 + i, 4, sgr(5) + "\xb3" + " " * 70 + "\xb3"))
    for i, (key, name, note) in enumerate(menu):
        out.append(at(19 + i // 2, 7 + 35 * (i % 2),
                      f"{yellow}{key}{sgr(8)}) {white}{name:<15}{grey}{note}"))
    out.append(at(22, 4, sgr(5) + "\xc0" + "\xc4" * 70 + "\xd9"))
    out.append(at(24, 4, f"{cyan}Good evening, night owl. {grey}Your choice: {white}"))
    return "".join(out).encode("latin-1")


def ansi_files():
    """A file area, then the caller picks a file."""
    cyan, grey, white, yellow = sgr(11), sgr(7), sgr(15), sgr(14)
    out = ["\x1b[0m\x1b[2J\x1b[1;1H", sgr(15, 5) + " Skyline BBS \xfe File library".ljust(80),
           at(3, 3, f"{cyan}Area 4: Pictures and demos")]
    files = [("NIGHTSKY.ZIP", "412K", "A slideshow of city skylines, 256 colours"),
             ("STARMAP.ZIP", " 88K", "Star charts for any night of the year"),
             ("MODEMUTL.ZIP", " 31K", "Init strings for forty modems"),
             ("ANSIPAK7.ZIP", "156K", "Twenty ANSI screens by our callers"),
             ("TOWER.ZIP", " 64K", "Climb the radio tower, a small game"),
             ("LASTBUS.ZIP", "204K", "Adventure: get home before sunrise"),
             ("SIGNALS.ZIP", " 19K", "Morse practice with your PC speaker"),
             ("OWLTERM.ZIP", " 97K", "Scripts for callers who sleep all day"),
             ("CITYFONT.ZIP", " 12K", "Eight tall fonts for your menus"),
             ("RADIOLOG.ZIP", " 45K", "Log the stations you hear at night")]
    for i, (name, size, about) in enumerate(files):
        out.append(at(5 + i, 3, f"{yellow}{i + 1:>2} {white}{name:<14}{grey}{size}  {about}"))
    out.append(at(16, 3, f"{grey}Number to download: {white}1"))
    out.append(at(18, 3, f"{cyan}Sending NIGHTSKY.ZIP with ZMODEM\xfa\xfa\xfa{grey}\r\n\r\n"))
    return "".join(out).encode("latin-1")


# --- Commodore 64 (PETSCII) --------------------------------------------

C64 = dict(black=0x90, white=0x05, red=0x1C, cyan=0x9F, purple=0x9C, green=0x1E,
           blue=0x1F, yellow=0x9E, orange=0x81, pink=0x96, dark=0x97, grey=0x98,
           mint=0x99, sky=0x9A, light=0x9B)
C64_DOTS = dict(star="dark", sun="pink", tower="mint", wave="green", wall="purple",
                wall2="blue", edge="sky", title="white")
# Quarter blocks by upper left, upper right, lower left, lower right;
# the other half are these in reverse.
QUARTERS = {0b0000: 0x20, 0b1000: 0xBE, 0b0100: 0xBC, 0b0010: 0xBB, 0b0001: 0xAC,
            0b1010: 0xA1, 0b0011: 0xA2, 0b1001: 0xBF}


def c64_board():
    p = Picture(80, 32)
    p.stars(9, 30, 18)
    p.sun(60, 25, 12, stripe=2)
    p.tower(13, 22, 13)
    p.skyline(11, 4, 12, lit=.5)
    p.clear(22, 0, 48, 9)
    p.text(22, 2, "MOONLIGHT", "title")
    out, colour = bytearray(b"\x0e\x93"), None
    for row in range(16):
        for col in range(40):
            dots = [p.dots[2 * row + dy][2 * col + dx] for dy in (0, 1) for dx in (0, 1)]
            lit = [d for d in dots if d and d != "window"]
            bits = sum(8 >> i for i, d in enumerate(dots) if d and d != "window")
            if lit:
                want = C64_DOTS[max(set(lit), key=lambda d: (lit.count(d), d))]
                if want != colour:
                    out.append(C64[want])
                    colour = want
            if bits in QUARTERS:
                out.append(QUARTERS[bits])
            else:
                out += bytes([0x12, QUARTERS[15 - bits], 0x92])

    def say(text):
        return text.swapcase().encode("ascii")

    def line(*parts):
        for name, text in parts:
            out.append(C64[name])
            out.extend(say(text))
        out.append(0x0D)

    line()
    line(("cyan", "      Open all night, every night"))
    line()
    for a, b in ((("M", "Message base"), ("U", "Files")),
                 (("G", "Games parlour"), ("P", "PETSCII art")),
                 (("S", "Say hi to sysop"), ("O", "Goodbye"))):
        line(("yellow", f"  [{a[0]}]"), ("light", f" {a[1]:<16}"), ("yellow", f"[{b[0]}]"),
             ("light", f" {b[1]}"))
    line()
    out.append(C64["mint"])
    out.extend(say("  Command, night owl? "))
    out.append(C64["white"])
    return bytes(out)


# --- Viewdata ----------------------------------------------------------

def viewdata_page():
    colour = dict(red=1, green=2, yellow=3, blue=4, magenta=5, cyan=6, white=7)

    def esc(code):
        return bytes([0x1B, 0x40 + code])

    def row(*parts):
        line = b"".join(x if isinstance(x, bytes) else x.encode("ascii") for x in parts)
        cells = len(line) - line.count(b"\x1b")
        assert cells <= 40, (cells, line)
        return line + (b" " * (40 - cells))

    def mosaic(p, y, name):
        cells = []
        for x in range(0, p.w, 2):
            bits = [p.dots[y + dy][x + dx] for dy in (0, 1, 2) for dx in (0, 1)]
            n = sum(1 << i for i, d in enumerate(bits[:5]) if d and d != "window")
            cells.append(0x20 + (n & 0x1F) + (0x40 if bits[5] and bits[5] != "window" else 0))
        return row(esc(0x10 + colour[name]), bytes(cells))

    sky = Picture(78, 21)
    sky.sun(58, 21, 17, stripe=2)
    sky.tower(11, 21, 13)
    city = Picture(78, 12)
    city.skyline(21, 4, 12, lit=.6)
    rows = [row(esc(colour["yellow"]), "NIGHTLINE", esc(colour["white"]), "          1987a",
                esc(colour["cyan"]), "        0p"),
            row(esc(colour["cyan"]), esc(0x0D), "  The city after dark"), row()]
    rows += [mosaic(sky, y, "magenta") for y in range(0, 21, 3)]
    rows += [mosaic(city, y, "cyan") for y in range(0, 12, 3)]
    rows.append(row())
    for n, name, text in ((1, "yellow", "News and late weather"), (2, "green", "Telesoftware to take home"),
                          (3, "magenta", "Night bus and train times"), (4, "cyan", "Letters from other callers")):
        rows.append(row(esc(colour[name]), f" {n}", esc(colour["white"]), text))
    rows.append(row())
    rows.append(row(esc(colour["yellow"]), esc(0x1D), esc(colour["blue"]), "Key a number, then ", b"\x5f"))
    return b"\x0c" + b"".join(rows)


# --- The address book --------------------------------------------------

def entry(name, host, port, machine, about="", **more):
    return dict(name=name, description=about, address=host, port=port, machine=machine,
                background=0, foreground=14 if machine == "c64" else 7, **more)


def book(local=None, telnet=True):
    """The made-up boards; `local` maps a name to a port on this machine."""
    boards = [
        entry("Moonlight BBS", "moonlight.example", 6400, "c64", "PETSCII art, games and a friendly sysop",
              screenshot=base64.b64encode(c64_board()).decode(),
              notes="Handle: NIGHT OWL. The PETSCII gallery (P) has new pictures on Fridays."),
        entry("Cassette Corner", "cassette.example", 6400, "c64", "Tape loaders and tall tales"),
        entry("The Cartridge Slot", "cartridge.example", 6502, "vic20"),
        entry("Skyline BBS", "skyline.example", 23, "ansi", "Doors, files and ANSI art", telnet=True, columns=80),
        entry("Copper Wire", "copperwire.example", 22, "ansi", ssh=True, columns=80),
        entry("Fuji Nights", "fujinights.example", 2323, "atari"),
        entry("Workbench After Dark", "afterdark.example", 23, "amiga", telnet=True, columns=80),
        entry("Orchard Lane", "orchard.example", 6502, "apple2"),
        entry("Nightline", "nightline.example", 6516, "viewdata", telnet=True),
    ]
    for b in boards:
        if local and b["name"] in local:
            b.update(address="127.0.0.1", port=local[b["name"]], telnet=telnet and b.get("telnet", False))
    return boards
