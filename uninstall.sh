#!/bin/sh
# Removes what install.sh installed. Paired devices and remotes stay.
#
#   ./uninstall.sh [--prefix DIR]
set -eu
prefix=$HOME/.local
[ "${1:-}" != --prefix ] || prefix=$2
systemctl --user disable --now remoteanything.service 2>/dev/null || true
rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/remoteanything.service"
for p in remoteanythingd ractl remoteanything-mcp remoteanything-setup; do
    rm -f "$prefix/bin/$p"
done
rm -rf "$prefix/share/remoteanything"
systemctl --user daemon-reload 2>/dev/null || true
echo "Removed. As root, if you want to undo the system part as well:"
echo "  rm -f /etc/udev/rules.d/60-remoteanything.rules /etc/modules-load.d/remoteanything.conf"
echo "and the port and mDNS rules in your firewall, see docs/SETUP.md."
echo "Your settings are in ~/.config/remoteanything and ~/.local/state/remoteanything."
