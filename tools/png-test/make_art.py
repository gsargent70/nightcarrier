"""Write two colourful test screens: an ANSI one and a C64 PETSCII one."""
import sys

out = sys.argv[1]
ansi = bytearray(b"\x1b[0m\x1b[2J\x1b[H")
for row in range(16):
    for col in range(16):
        fg, bg = (row + col) % 16, row % 8
        ansi += f"\x1b[{1 if fg > 7 else 22};{30 + fg % 8};{40 + bg}m".encode()
        ansi += bytes([0xB0 + (col % 4), 0xDB, ord("A") + col, 0xDC])
    ansi += b"\x1b[0m\r\n"
ansi += b"\x1b[1;33mNightCarrier PNG check \x1b[35mmagenta\x1b[0m done\r\n"
open(f"{out}/test.ans", "wb").write(ansi)

colours = [0x90, 0x05, 0x1C, 0x9F, 0x9C, 0x1E, 0x1F, 0x9E,
           0x81, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0x9B]
seq = bytearray([0x93])
for row in range(16):
    for col in range(16):
        seq += bytes([colours[(row + col) % 16]])
        if col % 2:
            seq += bytes([0x12])
        seq += bytes([0xA6 + (col % 6), 0x41 + col])
        if col % 2:
            seq += bytes([0x92])
    seq += b"\r"
seq += bytes([0x05]) + b"NIGHTCARRIER PNG CHECK\r"
open(f"{out}/test.seq", "wb").write(seq)
