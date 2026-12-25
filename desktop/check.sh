#!/bin/sh
# Runs every test and lint of the desktop app. Says what failed, if anything.
cd "$(dirname "$(readlink -f "$0")")" || exit 1
log=$(mktemp)
trap 'rm "$log"' EXIT
run() {
    if "$@" >"$log" 2>&1; then
        grep -E "^test result|^warning" -A3 "$log" | grep -vE "^--|^ *$|Running|^running|^test tests"
    else
        cat "$log"
        echo "FAILED: $*"
        exit 1
    fi
}
run cargo test --profile try --offline -p recto-desktop -p recto-typeset --lib --bins
run cargo clippy --profile try --offline -p recto-desktop -p recto-typeset --all-targets --features recto-desktop/drive,recto-desktop/test -- -D warnings
echo "all good"
