#!/usr/bin/env bash
# Measures the installed benchmark build on a connected phone against the
# budgets in requirement.md, Section 9. Fails if one is missed.
#
#   tools/measure.sh <content-uri-of-an-epub>
#
# Set RECTO=com.ryuk.recto.test to measure the test copy instead.
# Set ANDROID_SERIAL if several devices are connected. The book is opened
# without a lasting permission, so it does not appear on the shelf.
set -euo pipefail

book=${1:?usage: tools/measure.sh <content-uri>}
app=${RECTO:-com.ryuk.recto}
activity=$app/com.ryuk.recto.MainActivity
failed=0

in_front() { adb shell dumpsys window | grep mCurrentFocus | grep -q "$app/"; }
median() { sort -n | awk '{v[NR]=$1} END{print v[int((NR+1)/2)]}'; }
check() { # name value budget unit
    local verdict=ok
    if [[ -z $2 ]]; then
        echo "$1: nothing measured; is the phone unlocked?" >&2
        exit 1
    fi
    if (($2 > $3)); then verdict=MISSED; failed=1; fi
    printf '%-28s %6s %s  (budget %s)  %s\n' "$1" "$2" "$4" "$3" "$verdict"
}

cold=$(for _ in 1 2 3 4 5 6 7; do
    adb shell am force-stop $app
    sleep 1
    adb logcat -c
    adb shell am start -W -n $activity >/dev/null
    sleep 1.5
    # "Fully drawn" means the books are visible, not just an empty window.
    adb logcat -d | sed -nE 's/.*Fully drawn .*: \+(([0-9]+)s)?([0-9]+)ms.*/\2 \3/p' | awk '{print (NF > 1 ? $1 * 1000 + $2 : $1)}' | tail -1
done | median)
check "Cold start to library" "$cold" 300 ms

first=$(for _ in 1 2 3 4 5; do
    in_front || { echo "Recto is not in front, stopping" >&2; exit 1; }
    adb logcat -c
    adb shell am start -a android.intent.action.VIEW -t application/epub+zip -d "$book" \
        --grant-read-uri-permission -n $activity >/dev/null
    sleep 2
    adb logcat -d -s RectoPerf | sed -n 's/.*first page after \([0-9]*\) ms.*/\1/p' | tail -1
done | median)
check "Tap to first page" "$first" 150 ms

memory=$(adb shell dumpsys meminfo $app | awk '/TOTAL PSS/{print int($3/1024); exit}')
check "Memory while reading" "$memory" 150 MB

exit $failed
