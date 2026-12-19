#!/usr/bin/env python3
"""Takes the screenshots for the itch.io page and the README.

    cargo build --release -p nightcarrier --features test-control
    OFFSCREEN=.../offscreen.sh python3 packaging/itch/make_screenshots.py \\
        target/release/nightcarrier [OUT_DIR] [NAME...]

The real program, with throwaway settings, calls the made-up boards of
`make_demo.py` on this machine. $OFFSCREEN runs a command on an invisible
desktop (`--size WxH --env-file FILE CMD`). Needs grim, ImageMagick and
lrzsz. Pictures go to docs/screenshots/ unless OUT_DIR is given.
"""
import json
import os
import random
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import make_demo as demo  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
SZ = shutil.which("sz") or shutil.which("lsz") or shutil.which("lrzsz-sz")


def serve(talk):
    """A board on this machine; returns its port."""
    s = socket.create_server(("127.0.0.1", 0))

    def run():
        while True:
            c, _ = s.accept()
            threading.Thread(target=talk, args=(c,), daemon=True).start()
    threading.Thread(target=run, daemon=True).start()
    return s.getsockname()[1]


def greet(data):
    def talk(c):
        c.sendall(data)
        while c.recv(1024):
            pass
    return talk


def send_file(path, rate):
    """The file area, then a real ZMODEM send at `rate` bytes a second."""
    def talk(c):
        c.sendall(demo.ansi_files())
        time.sleep(1)
        sz = subprocess.Popen([SZ, "-b", "-q", path.name], cwd=path.parent, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, bufsize=0)

        def back():
            try:
                while data := c.recv(4096):
                    sz.stdin.write(data)
            except OSError:
                pass
            sz.kill()
        threading.Thread(target=back, daemon=True).start()
        try:
            while data := sz.stdout.read(1024):
                c.sendall(data)
                time.sleep(len(data) / rate)
        except OSError:
            pass
    return talk


class App:
    def __init__(self, exe, size, config):
        self.dir = Path(tempfile.mkdtemp(prefix="nc-shots."))
        home = self.dir / "home"
        (home / "Downloads").mkdir(parents=True)
        settings = home / ".config/nightcarrier"
        settings.mkdir(parents=True)
        config = dict(config, downloadDir=str(home / "Downloads"))
        (settings / "config.json").write_text(json.dumps(config))
        env = dict(os.environ, HOME=str(home), XDG_CONFIG_HOME=str(home / ".config"),
                   XDG_DATA_HOME=str(home / ".local/share"), NIGHTCARRIER_CONTROL=str(self.dir / "sock"))
        self.log = open(self.dir / "log", "w")
        self.proc = subprocess.Popen(
            [os.environ["OFFSCREEN"], "--size", size, "--env-file", str(self.dir / "env"), str(exe)],
            env=env, stdin=subprocess.DEVNULL, stdout=self.log, stderr=self.log)
        self.until(lambda: (self.dir / "sock").exists() and (self.dir / "env").exists(), "the window")
        time.sleep(1.5)

    def until(self, done, what, secs=20):
        end = time.time() + secs
        while not done():
            if time.time() > end:
                raise SystemExit(f"timed out waiting for {what}; see {self.dir}")
            time.sleep(.05)

    def tell(self, command):
        s = socket.socket(socket.AF_UNIX)
        s.connect(str(self.dir / "sock"))
        s.sendall(command.encode() + b"\n")
        answer = s.makefile().readline().strip()
        assert not answer.startswith("error"), (command, answer)
        return answer

    def shot(self, out):
        subprocess.run(["sh", "-c", '. "$1" && grim "$2"', "sh", str(self.dir / "env"), str(out)], check=True)
        subprocess.run(["magick", str(out), "-alpha", "off", "-strip", "-define", "png:color-type=2",
                        str(out)], check=True)
        print(out)

    def close(self):
        try:
            self.tell("quit")
            self.proc.wait(10)
        except (OSError, subprocess.TimeoutExpired):
            self.proc.send_signal(signal.SIGTERM)
            self.proc.wait(10)
        self.log.close()
        shutil.rmtree(self.dir)


def settings(local=None, telnet=True, **more):
    base = dict(version=1, scale=2, scales={"c64": 3, "ansi": 2, "viewdata": 2}, cursorBlink=False,
                theme="dark", textSize=125, updateAsked=True, motion="reduce", addressBook=demo.book(local, telnet),
                builtinFonts=["c64", "ansi", "viewdata"])
    return dict(base, **more)


def board_shot(name, talk, size, words, then=None, **more):
    def run(exe, out):
        app = App(exe, size, settings({name: serve(talk)}, **more))
        try:
            index = [b["name"] for b in demo.book()].index(name)
            app.tell(f"dial {index}")
            app.until(lambda: words in app.tell("screen"), words)
            if then:
                then(app)
            time.sleep(1)
            app.shot(out)
        finally:
            app.close()
    return run


def book_shot(exe, out):
    key = "moonlight.example:6400"
    app = App(exe, "832x696", settings(
        lastCalled={key: int(time.time()) - 2 * 86400 - 600},
        callStats={key: {"calls": 14, "seconds": 22_300}}))
    try:
        page = app.dir / "clear"
        page.write_bytes(b"\x93")
        app.tell(f"feed {page}")
        app.tell("show book")
        app.tell("select 0")
        time.sleep(1.5)
        app.shot(out)
    finally:
        app.close()


def download_shot(exe, out):
    folder = Path(tempfile.mkdtemp(prefix="nc-file."))
    path = folder / "NIGHTSKY.ZIP"
    path.write_bytes(random.Random(7).randbytes(412 * 1024))

    def wait(app):
        app.until(lambda: "active=true" in app.tell("status") or "running" in app.tell("status"), "the download")
        time.sleep(6)
    try:
        board_shot("Skyline BBS", send_file(path, 42_000), "1296x856", "ZMODEM", wait,
                   telnet=False, crtScanlines=True, crtGlow=True, crtVignette=True)(exe, out)
    finally:
        shutil.rmtree(folder)


SHOTS = {
    "c64": board_shot("Moonlight BBS", greet(demo.c64_board()), "980x652", "night owl?"),
    "ansi": board_shot("Skyline BBS", greet(demo.ansi_board()), "1296x856", "Your choice"),
    "viewdata": board_shot("Nightline", greet(demo.viewdata_page()), "980x1012", "Key a number"),
    "book": book_shot,
    "download": download_shot,
}

if __name__ == "__main__":
    exe = Path(sys.argv[1]).resolve()
    out = Path(sys.argv[2]) if len(sys.argv) > 2 else ROOT / "docs/screenshots"
    wanted = sys.argv[3:] or list(SHOTS)
    jobs = [threading.Thread(target=SHOTS[n], args=(exe, out / f"{n}.png")) for n in wanted]
    for j in jobs:
        j.start()
    for j in jobs:
        j.join()
