#!/bin/bash
# Compares the experimental readers under niri: start, page turns, memory.
# Usage: measure.sh <book> <reader>...   Windows open and close by themselves.
set -eu
here=$(dirname "$(readlink -f "$0")")
book=$1
shift
shots=$here/target/shots
mkdir -p "$shots"

window() { niri msg -j windows | jq ".[] | select(.pid==$1) | .id"; }
log() { grep -oE "$1" "$2" | tail -1; }

for reader in "$@"; do
    program=$here/target/release/$reader
    out=$shots/$reader.log
    echo "== $reader, $(($(stat -c %s "$program") / 1000000)) MB program"

    starts=()
    for _ in 1 2 3 4 5 6; do
        "$program" "$book" 2>"$out" &
        pid=$!
        sleep 1.5
        kill $pid; wait $pid 2>/dev/null || true
        starts+=("$(log 'first frame: [0-9]+' "$out" | grep -oE '[0-9]+' || echo '?')")
    done
    echo "start to first frame, ms: ${starts[*]}"

    # Resting: memory, processor use and a picture, in full screen.
    "$program" "$book" 2>"$out" &
    pid=$!
    sleep 1.5
    id=$(window $pid)
    niri msg action fullscreen-window --id "$id"
    sleep 1.5
    before=$(awk '{print $14+$15}' /proc/$pid/stat)
    sleep 4
    after=$(awk '{print $14+$15}' /proc/$pid/stat)
    # Only ever takes a picture of the reader, never of other windows.
    if [ "$(niri msg -j focused-window | jq .id)" = "$id" ]; then grim "$shots/$reader.png"; fi
    awk '/^(Pss|Pss_Anon|Pss_File|Private_Dirty):/ {printf "%s %.0f MB  ", $1, $2/1024} END {print ""}' /proc/$pid/smaps_rollup
    echo "processor while resting: $(((after - before) * 10)) ms in 4 s"
    kill $pid; wait $pid 2>/dev/null || true

    # Turning a page every frame, in full screen.
    SPIKE_TURNS=400 "$program" "$book" 2>"$out" &
    pid=$!
    sleep 0.8
    niri msg action fullscreen-window --id "$(window $pid)"
    ( sleep 12; kill $pid 2>/dev/null ) &
    guard=$!
    wait $pid 2>/dev/null || true
    kill $guard 2>/dev/null || true
    grep '^frames' "$out" || echo "page turns: did not finish in 12 s"
done
