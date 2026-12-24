#!/bin/bash
# Puts Recto among your own apps, so that books open with it from the file
# manager. Needs no root and does not change which app opens books by default.
# Usage: install.sh [--remove]
set -eu
here=$(dirname "$(readlink -f "$0")")
data=${XDG_DATA_HOME:-$HOME/.local/share}
bin=$HOME/.local/bin/recto
entry=$data/applications/com.ryuk.recto.desktop
icon=$data/icons/hicolor/scalable/apps/com.ryuk.recto.svg
if [ "${1:-}" = --remove ]; then
    rm -f "$bin" "$entry" "$icon"
else
    built=$here/../target/release/recto
    [ -x "$built" ] || { echo "Build it first: cargo build --release -p recto-desktop"; exit 1; }
    install -Dm755 "$built" "$bin"
    install -Dm644 "$here/com.ryuk.recto.svg" "$icon"
    install -Dm644 "$here/com.ryuk.recto.desktop" "$entry"
    # The whole path, as not every desktop looks in ~/.local/bin.
    sed -i "s|^Exec=recto|Exec=\"$bin\"|" "$entry"
fi
command -v update-desktop-database >/dev/null && update-desktop-database "$data/applications" || true
