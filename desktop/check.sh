#!/bin/sh
# Runs every test and lint of the desktop app.
cd "$(dirname "$(readlink -f "$0")")" || exit 1
export RUSTC_WRAPPER="$PWD/rustc-for-gpui.sh"
cargo +stable test --profile try --offline -p recto-desktop -p recto-typeset --lib --bins 2>&1 | grep -E "test result|FAILED|panicked|^error|^warning" -A4
