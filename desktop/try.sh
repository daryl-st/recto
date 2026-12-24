#!/bin/sh
# Builds the app for trying out, with the switch that plays keys.
cd "$(dirname "$(readlink -f "$0")")" || exit 1
exec cargo build --profile try --offline -p recto-desktop --features drive --message-format short
