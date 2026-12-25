#!/bin/sh
# Builds Recto test, for trying out: apart from the real Recto and its library,
# and with the switch that plays keys.
cd "$(dirname "$(readlink -f "$0")")" || exit 1
exec cargo build --profile try --offline -p recto-desktop --features drive,test --message-format short
