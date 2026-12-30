#!/bin/sh
# Installs RemoteAnything for the current user and shows the pairing code.
#
#   ./install.sh [--prefix DIR] [--no-start]
#
# Uses ready made programs from bin/ next to this script if there are any,
# otherwise builds them. Only `remoteanything-setup`, called at the end, may
# ask for the administrator password.
set -eu

prefix=$HOME/.local start=yes
while [ $# -gt 0 ]; do
    case $1 in
        --prefix) prefix=$2; shift ;;
        --no-start) start=no ;;
        *) echo "usage: install.sh [--prefix DIR] [--no-start]" >&2; exit 2 ;;
    esac
    shift
done
here=$(cd "$(dirname "$0")" && pwd)
programs="remoteanythingd ractl remoteanything-mcp"

if [ "$(id -u)" = 0 ]; then
    echo "Run this as the user who will be controlled, not as root." >&2
    exit 1
fi
from=$here/bin
if [ ! -x "$from/remoteanythingd" ]; then
    command -v cargo >/dev/null || { echo "Building needs Rust: https://rustup.rs" >&2; exit 1; }
    echo "Building, this takes a few minutes..."
    (cd "$here" && cargo build --release --locked --workspace)
    from=${CARGO_TARGET_DIR:-$here/target}/release
fi
if ldd "$from/remoteanythingd" 2>/dev/null | grep -q 'libxkbcommon.*not found'; then
    echo "The library libxkbcommon is missing, install it with your package manager." >&2
    exit 1
fi

units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
mkdir -p "$prefix/bin" "$prefix/share/remoteanything" "$units"
for p in $programs; do
    install -m 755 "$from/$p" "$prefix/bin/$p"
done
install -m 755 "$here/packaging/remoteanything-setup" "$prefix/bin/remoteanything-setup"
cp -r "$here/examples/remotes" "$prefix/share/remoteanything/"
mkdir -p "$prefix/share/remoteanything/catalogue"
cp "$here"/remotes/*.toml "$prefix/share/remoteanything/catalogue/"
sed "s|@BINDIR@|$prefix/bin|" "$here/packaging/remoteanything.service" >"$units/remoteanything.service"
echo "Installed into $prefix/bin"

[ "$start" = yes ] || exit 0
"$prefix/bin/remoteanything-setup" || echo "Skipped the system part. Run remoteanything-setup later." >&2
systemctl --user daemon-reload
systemctl --user enable remoteanything.service
systemctl --user restart remoteanything.service
sleep 1
"$prefix/bin/ractl" doctor || true
echo
"$prefix/bin/ractl" pair
