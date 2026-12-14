"""Listen on a private AT-SPI bus as a screen reader would (TERM-26).

Usage: listen.py OUT SECONDS
Writes every announcement as `ANNOUNCE <repr>`, then, after SECONDS, each
NightCarrier terminal node as `TERMINAL <name repr> <text repr>`.
Needs python-gobject with the Atspi typelib.
"""
import sys

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

out = open(sys.argv[1], "w", buffering=1)


def on_event(event):
    out.write("ANNOUNCE %r\n" % (event.any_data,))


listener = Atspi.EventListener.new(on_event)
listener.register("object:announcement")


def walk(node, depth=0):
    if node is None or depth > 12:
        return
    if node.get_role_name() == "terminal":
        count = Atspi.Text.get_character_count(node)
        text = Atspi.Text.get_text(node, 0, count)
        out.write("TERMINAL %r %r\n" % (node.get_name(), text))
    for i in range(node.get_child_count()):
        walk(node.get_child_at_index(i), depth + 1)


def dump():
    desktop = Atspi.get_desktop(0)
    for i in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(i)
        if app is not None and app.get_name() == "nightcarrier":
            walk(app)
    Atspi.event_quit()
    return False


GLib.timeout_add_seconds(int(sys.argv[2]), dump)
Atspi.event_main()
