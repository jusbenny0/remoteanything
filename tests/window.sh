#!/bin/sh
# The window in a browser, with the real agent, in a network of its own: nobody
# outside can reach either, and nothing in this system changes.
#
#   cargo build -p remoteanything-daemon -p remoteanything-cli -p remoteanything-window
#   tests/window.sh [--pictures DIR]
set -eu
[ "${1-}" != --pictures ] || { mkdir -p "$2"; PICTURES=$(cd "$2" && pwd); export PICTURES; }
cd "$(dirname "$0")/../apps/web"
bin=${CARGO_TARGET_DIR:-$PWD/../../target}/debug
export BIN="$bin"
# In a namespace of its own a person may add a network card, and is themselves
# again afterwards.
exec unshare -rn sh -euc '
    ip link set lo up
    ip link add home0 type dummy
    ip addr add 192.168.50.1/24 dev home0
    ip link set home0 up
    exec unshare -U --map-user="$1" --map-group="$2" node --test --test-force-exit test/window/window.test.ts
' sh "$(id -u)" "$(id -g)"
