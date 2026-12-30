#!/bin/sh
# The agent on a computer in two home networks and a foreign one, all of them
# with the same subnet. Everything is in network namespaces of its own:
#
#   unshare -rnm sh doors.sh PATH_OF_REMOTEANYTHINGD
set -eu
agent=$1 port=29797 failed=0
[ "$(ip -o link | wc -l)" = 1 ] || { echo "this is not an empty network namespace"; exit 1; }
work=$(mktemp -d) pids=
trap 'kill $pids 2>/dev/null || true; rm -rf "${work:?}"' EXIT
ip link set lo up
# Without it, IPv6 addresses are not usable for the first second.
echo 0 >/proc/sys/net/ipv6/conf/default/accept_dad

# Each network has one other device, in a namespace of its own.
network() { # INTERFACE PID NUMBER
    ip link add "$1" type veth peer name far netns "$2"
    ip addr add "192.168.1.$3/24" dev "$1"; ip addr add "fd00:1::$3/64" dev "$1" nodad
    ip link set "$1" up
    nsenter -t "$2" -n sh -euc "
        ip link set lo up
        ip addr add 192.168.1.5$3/24 dev far; ip addr add fd00:1::5$3/64 dev far nodad
        ip link set far up"
    # The answers go back where the question came from.
    ip route replace "192.168.1.5$3/32" dev "$1"; ip -6 route replace "fd00:1::5$3/128" dev "$1"
}
device() { unshare -n sleep 100 & pids="$pids $!"; eval "$1=$!"; }
device first; device second; device foreign
for pid in $first $second $foreign; do
    until [ "$(readlink "/proc/$pid/ns/net")" != "$(readlink /proc/$$/ns/net)" ]; do sleep 0.1; done
done
network home0 "$first" 1; network home1 "$second" 2; network cafe0 "$foreign" 3
# Over IPv6 a device asks only for addresses of the interface it sees, but it can
# send there what belongs to another one.
nsenter -t "$foreign" -n ip -6 route replace fd00:1::1/128 via fd00:1::3

mkdir "$work/config"
printf 'interfaces = ["home0", "home1"]\ndiscovery = "off"\n' >"$work/config/config.toml"
"$agent" --root "$work" --port $port --power-dry-run >"$work/log" 2>&1 & pids="$pids $!"

reaches() { nsenter -t "$1" -n curl -gsk -m 2 -o /dev/null "https://$2:$port/"; }
within() { # SECONDS PID ADDRESS
    end=$(($(date +%s) + $1))
    until reaches "$2" "$3"; do [ "$(date +%s)" -lt $end ] || return 1; sleep 0.3; done
}
check() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1"; failed=1; fi; }

check "a home network reaches the agent" 'within 20 $first 192.168.1.1'
check "over IPv6 too" 'within 5 $first "[fd00:1::1]"'
check "a second home network reaches the agent" 'within 5 $second 192.168.1.2'
check "and the address in the first one" 'within 5 $second 192.168.1.1'
# Otherwise a refusal below would prove nothing.
for address in 192.168.1.1 fd00:1::1; do
    check "the foreign network reaches the computer at $address" \
        'nsenter -t $foreign -n ping -qc 1 -W 2 $address >/dev/null'
done
for address in 192.168.1.1 192.168.1.2 192.168.1.3 "[fd00:1::1]" "[fd00:1::3]"; do
    check "but not the agent at $address" '! reaches $foreign $address'
done

# A restart of a VPN or an adapter plugged in again: same name, same address.
ip link del home0; network home0 "$first" 1
check "an interface that was created again reaches the agent" 'within 12 $first 192.168.1.1'
check "over IPv6 too" 'within 5 $first "[fd00:1::1]"'
for address in 192.168.1.1 "[fd00:1::1]"; do
    check "the foreign network still does not at $address" '! reaches $foreign $address'
done
[ $failed = 0 ] || cat "$work/log"
exit $failed
