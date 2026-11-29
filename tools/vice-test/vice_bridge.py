"""Persistent VICE remote-monitor bridge.

Holds ONE connection to VICE's text monitor (127.0.0.1:6510) and serves
commands on a UNIX socket, so VICE never sees connection churn.

Run:     python3 -I vice_bridge.py $NC_TEST_DIR/vice.sock
Client:  python3 -I c64.py ...

VICE accepts one monitor client at a time and misbehaves if clients connect
and disconnect repeatedly, hence this bridge.
Protocol: client sends one command per line; a line "." ends the batch.
The bridge runs each command, then 'x' to resume the emulator, and returns
all replies.
"""
import os
import socket
import sys

path = sys.argv[1]
vice = socket.create_connection(("127.0.0.1", 6510))
vice.settimeout(0.6)


def drain():
    buf = b""
    while True:
        try:
            chunk = vice.recv(65536)
        except socket.timeout:
            return buf
        if not chunk:
            raise SystemExit("VICE closed the monitor connection")
        buf += chunk


if os.path.exists(path):
    os.unlink(path)
srv = socket.socket(socket.AF_UNIX)
srv.bind(path)
srv.listen(1)
print("mond: ready", flush=True)
while True:
    conn, _ = srv.accept()
    data = b""
    while not data.endswith(b"\n.\n"):
        chunk = conn.recv(65536)
        if not chunk:
            break
        data += chunk
    cmds = [c for c in data.decode().splitlines() if c and c != "."]
    out = b""
    for c in cmds:
        vice.sendall(c.encode() + b"\n")
        out += drain()
    vice.sendall(b"x\n")
    drain()
    conn.sendall(out)
    conn.close()
