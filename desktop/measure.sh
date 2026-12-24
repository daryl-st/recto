#!/bin/bash
# Measures the desktop app under niri: start, memory, rest, page turns.
# Usage: measure.sh <book>   Its window opens and closes by itself.
# Needs `cargo build --release -p recto-desktop --features drive`.
set -eu
here=$(dirname "$(readlink -f "$0")")
book=$1
program=$here/target/release/recto
export RECTO_PERF=1 RECTO_DATA
RECTO_DATA=$(mktemp -d)
trap 'rm -r "$RECTO_DATA"' EXIT
out=$RECTO_DATA/log
echo "program: $(($(stat -c %s "$program") / 1000000)) MB"

starts=()
for _ in 1 2 3 4 5 6; do
    "$program" "$book" 2>"$out" &
    pid=$!
    sleep 1.2
    kill $pid; wait $pid 2>/dev/null || true
    starts+=("$(grep -oE 'first page: [0-9]+' "$out" | grep -oE '[0-9]+' || echo '?')")
done
echo "start to first page, ms: ${starts[*]}"

fullscreen() { niri msg action fullscreen-window --id "$(niri msg -j windows | jq ".[] | select(.pid==$1) | .id")"; }
ticks() { awk '{print $14+$15}' "/proc/$1/stat"; }

"$program" "$book" 2>"$out" &
pid=$!
sleep 1.2
fullscreen $pid
sleep 2
before=$(ticks $pid)
sleep 4
echo "processor at rest: $((($(ticks $pid) - before) * 10)) ms in 4 s"
awk '/^(Pss|Pss_Anon|Pss_File):/ {printf "%s %.0f MB  ", $1, $2/1024} END {print ""}' /proc/$pid/smaps_rollup
kill $pid; wait $pid 2>/dev/null || true

RECTO_DRIVE="wait wait wait turns:900" "$program" "$book" 2>"$out" &
pid=$!
sleep 0.7
fullscreen $pid
( sleep 25; kill $pid 2>/dev/null ) &
guard=$!
wait $pid 2>/dev/null || true
kill $guard 2>/dev/null || true
grep '^frames' "$out" || echo "page turns: did not finish"
