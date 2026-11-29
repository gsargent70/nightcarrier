"""Send one command to NightCarrier's test-control socket and print the reply.

NightCarrier must be built with `--features test-control` and started with
NIGHTCARRIER_CONTROL=$NC_TEST_DIR/nc.sock. See app/src/control.rs for the
command list.
"""
import os
import socket
import sys

path = os.path.join(os.environ.get("NC_TEST_DIR", "/tmp/nightcarrier-test"), "nc.sock")
s = socket.socket(socket.AF_UNIX)
s.connect(path)
s.sendall((" ".join(sys.argv[1:]) + "\n").encode())
print(s.makefile().readline().rstrip())
