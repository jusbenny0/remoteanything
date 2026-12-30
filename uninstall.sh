#!/bin/sh
# Removes what install.sh installed. Paired devices and remotes stay.
#
#   remoteanything-uninstall [--prefix DIR]
#
# Installed under that name, it knows its directory. It removes itself too, so the
# braces make the shell read all of it first.
{
set -eu
prefix=$HOME/.local
case ${0##*/} in remoteanything-uninstall) prefix=$(cd "$(dirname "$0")/.." && pwd) ;; esac
[ "${1:-}" != --prefix ] || prefix=$2
systemctl --user disable --now remoteanything.service 2>/dev/null || true
rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/remoteanything.service"
for p in remoteanythingd ractl remoteanything-mcp remoteanything-setup remoteanything-uninstall; do
    rm -f "$prefix/bin/$p"
done
rm -rf "$prefix/share/remoteanything"
systemctl --user daemon-reload 2>/dev/null || true
cat <<'END'
Removed. The input permission and the firewall rules need the administrator,
the commands are in docs/SETUP.md under "Removing".
Your settings are in ~/.config/remoteanything and ~/.local/state/remoteanything.
END
exit
}
