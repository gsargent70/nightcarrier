"""Run a command on a raw pseudo-terminal, joined to our stdin and stdout.

C-Kermit wants a terminal, as it has on a board. Usage: on_pty.py COMMAND...
"""
import os, pty, select, sys, tty

master, slave = pty.openpty()
tty.setraw(slave)
pid = os.fork()
if pid == 0:
    os.close(master)
    os.login_tty(slave)
    os.execvp(sys.argv[1], sys.argv[1:])
os.close(slave)


def write(fd, data):
    while data:
        data = data[os.write(fd, data):]


sources = [0, master]
while master in sources:
    ready, _, _ = select.select(sources, [], [])
    for fd in ready:
        try:
            data = os.read(fd, 4096)
        except OSError:  # the command has closed its end
            data = b""
        if not data:
            sources.remove(fd)
        else:
            write(master if fd == 0 else 1, data)
sys.exit(os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]))
