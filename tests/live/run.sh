#!/bin/sh
# Moves the real mouse and types into a window of its own, through a paired
# client. Needs a running daemon, KDE Plasma, kdotool, wpctl and PyQt6.
#
#   tests/live/run.sh BIN_DIR DAEMON_ROOT CLIENT_STATE
#
# Stops before every step unless the test window has the focus, and puts the
# pointer, the focus and the volume back.
set -u
here=$(cd "$(dirname "$0")" && pwd)
root=$2 state=$3 log=$(mktemp) failed=0
phone() { "$ractl" --root "$root" client --state "$state" "$@"; }
ractl=$1/ractl
field() { python3 -c "import json,sys
rows=[json.loads(l) for l in open('$log')]
$1"; }
pointer() { kdotool getmouselocation | sed -E 's/x:(-?[0-9]+) y:(-?[0-9]+).*/\1 \2/'; }
check() { if [ "$2" = "$3" ]; then echo "ok    $1: $2"; else echo "FAIL  $1: got '$2', expected '$3'"; failed=1; fi; }

before_window=$(kdotool getactivewindow)
before_pointer=$(pointer)
before_volume=$(wpctl get-volume @DEFAULT_AUDIO_SINK@)
sleep 3
[ "$(pointer)" = "$before_pointer" ] || { echo "somebody is using the mouse, not starting"; exit 2; }

python3 "$here/window.py" "$log" & window_pid=$!
python3 "$here/player.py" & player_pid=$!
finish() {
    kill $window_pid $player_pid 2>/dev/null
    level=$(echo "$before_volume" | cut -d' ' -f2)
    wpctl set-volume @DEFAULT_AUDIO_SINK@ "$level"
    kdotool windowactivate "$before_window" >/dev/null 2>&1
    rm -f "$log"
}
trap finish EXIT
sleep 1.5
own=$(kdotool search --name "RemoteAnything test window" | head -n 1)
[ -n "$own" ] || { echo "the test window did not open"; exit 2; }
kdotool windowactivate "$own"; sleep 0.5
guard() { [ "$(kdotool getactivewindow)" = "$own" ] || { echo "the test window lost the focus, stopping"; exit 2; }; }

guard; phone type "Příliš žluťoučký kůň úpěl ďábelské ódy, ŘEŽ 100 % @#" >/dev/null; sleep 0.4
check "text" "$(field "print([r['value'] for r in rows if r['kind']=='text'][-1])")" "Příliš žluťoučký kůň úpěl ďábelské ódy, ŘEŽ 100 % @#"
guard; phone keys ctrl+a >/dev/null; phone keys delete >/dev/null; sleep 0.3
check "ctrl+a, delete" "$(field "print(repr([r['value'] for r in rows if r['kind']=='text'][-1]))")" "''"

# Steer to the middle of the window in small steps, because the desktop
# accelerates the pointer, then click and scroll there.
geometry=$(kdotool getwindowgeometry "$own")
x=$(echo "$geometry" | sed -nE 's/.*Position: (-?[0-9]+)[.0-9]*,.*/\1/p'); y=$(echo "$geometry" | sed -nE 's/.*Position: [^,]*,(-?[0-9]+).*/\1/p')
tx=$((x + 350)) ty=$((y + 280)) n=0
while [ $n -lt 40 ]; do
    set -- $(pointer); dx=$((tx - $1)) dy=$((ty - $2)); n=$((n + 1))
    [ ${dx#-} -le 15 ] && [ ${dy#-} -le 15 ] && break
    phone move $((dx / 2)) $((dy / 2)) >/dev/null; sleep 0.03
done
echo "      pointer went from $before_pointer to $(pointer), target $tx $ty"
check "pointer reached the window" "$([ ${dx#-} -le 15 ] && [ ${dy#-} -le 15 ] && echo yes)" yes
phone move 6 0 >/dev/null; sleep 0.1
check "window saw motion" "$(field "print(any(r['kind']=='move' for r in rows))")" True
guard; phone click left >/dev/null; phone click right >/dev/null; phone scroll 1 >/dev/null; sleep 0.3
check "clicks" "$(field "print(*[r['button'] for r in rows if r['kind']=='press'])")" "LeftButton RightButton"
check "one notch down" "$(field "print(sum(r['dy'] for r in rows if r['kind']=='wheel'))")" -120

phone media pause --player remoteanything_test >/dev/null
check "media pause" "$(phone players | grep -o 'remoteanything_test[^}]*paused' | cut -c1-19)" remoteanything_test
check "volume down" "$(phone volume -0.02 | grep -c '"volume"')" 1
check "volume changed" "$([ "$(wpctl get-volume @DEFAULT_AUDIO_SINK@)" != "$before_volume" ] && echo yes)" yes
finish; trap - EXIT
check "volume restored" "$(wpctl get-volume @DEFAULT_AUDIO_SINK@)" "$before_volume"
n=0; set -- $before_pointer; bx=$1 by=$2
while [ $n -lt 40 ]; do
    set -- $(pointer); dx=$((bx - $1)) dy=$((by - $2)); n=$((n + 1))
    [ ${dx#-} -le 8 ] && [ ${dy#-} -le 8 ] && break
    phone move $((dx / 2)) $((dy / 2)) >/dev/null; sleep 0.03
done
echo "      pointer back at $(pointer)"
exit $failed
