#!/bin/sh
# Puts Recto test in the app launcher, for this user only. It is the build that
# try.sh makes, and opens no files by itself. --remove takes it away again.
set -eu
here=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
share=${XDG_DATA_HOME:-$HOME/.local/share}
entry=$share/applications/com.ryuk.recto.test.desktop
icon=$share/icons/hicolor/scalable/apps/com.ryuk.recto.test.svg
if [ "${1:-}" = --remove ]; then
    rm -f "$entry" "$icon"
    exit
fi
mkdir -p "$(dirname "$entry")" "$(dirname "$icon")"
# The same book in a green cover, to tell the two apart.
sed 's/#2B211B/#2F4A3C/' "$here/com.ryuk.recto.svg" >"$icon"
cat >"$entry" <<END
[Desktop Entry]
Type=Application
Name=Recto test
Comment=Try changes to Recto, with a library of its own
Exec="$here/../target/try/recto"
Icon=com.ryuk.recto.test
Terminal=false
StartupWMClass=com.ryuk.recto.test
Categories=Office;Viewer;
END
