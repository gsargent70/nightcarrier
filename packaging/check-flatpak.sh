#!/bin/sh
# Install a NightCarrier .flatpak bundle for the user and check it: every
# library is found in the runtime, and the program runs for 10 seconds
# under Xvfb without crashing. Usage: check-flatpak.sh BUNDLE. CI only.
set -eu
APP=io.github.gsargent70.NightCarrier
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user -y --noninteractive "$1"
flatpak run --command=sh "$APP" -c '
    test -x /app/bin/nightcarrier
    if ldd /app/bin/nightcarrier | grep "not found"; then exit 1; fi
    test -f /app/share/metainfo/'"$APP"'.metainfo.xml
'
status=0
xvfb-run -a timeout 10 flatpak run "$APP" || status=$?
if [ "$status" != 124 ]; then
    echo "error: NightCarrier exited with $status before the timeout" >&2
    exit 1
fi
echo "ok: the Flatpak installs and runs"
