#!/bin/bash
# Takes a picture of the app after playing some steps, for looking at a change.
# Usage: shoot.sh <name> <book> <steps> [size such as 700x900]
# Needs the app built with `--features drive`. Uses a library of its own.
set -eu
here=$(dirname "$(readlink -f "$0")")
mkdir -p "$here/target/shots"
export RECTO_DATA=${RECTO_DATA:-$here/target/shots/library}
RECTO_DRIVE=$3 "$here/target/${PROFILE:-try}/recto" ${2:+"$2"} &
pid=$!
trap 'kill $pid 2>/dev/null || true' EXIT
for _ in $(seq 40); do
    id=$(niri msg -j windows | jq ".[] | select(.pid==$pid) | .id")
    [ -n "$id" ] && break
    sleep 0.05
done
area=
if [ -n "${4:-}" ]; then
    # Floating at a known place, so that nothing else gets into the picture.
    width=${4%x*} height=${4#*x}
    niri msg action move-window-to-floating --id "$id"
    niri msg action set-window-width --id "$id" "$width"
    niri msg action set-window-height --id "$id" "$height"
    niri msg action move-floating-window --id "$id" -x 40 -y 20
    left=$(niri msg -j focused-output | jq .logical.x) top=$(niri msg -j focused-output | jq .logical.y)
else
    niri msg action fullscreen-window --id "$id"
fi
sleep "$(echo "$3" | wc -w | awk '{print $1 * 0.34 + 1.3}')"
# Only the window itself, never what is around it.
if [ "$(niri msg -j focused-window | jq .id)" != "$id" ]; then
    echo "the window is not in front; no picture taken"
    exit 1
fi
if [ -n "${4:-}" ]; then
    layout=$(niri msg -j windows | jq -c ".[] | select(.id==$id) | .layout")
    x=$(jq '.tile_pos_in_workspace_view[0] // 40 | floor' <<<"$layout") y=$(jq '.tile_pos_in_workspace_view[1] // 20 | floor' <<<"$layout")
    area="$((left + x)),$((top + y)) $(jq '.window_size[0]' <<<"$layout")x$(jq '.window_size[1]' <<<"$layout")"
    grim -g "$area" "$here/target/shots/$1.png"
else
    grim "$here/target/shots/$1.png"
fi
