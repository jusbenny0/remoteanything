#!/bin/sh
# Removes what install.sh installed. Paired devices and remotes stay.
#
#   ./uninstall.sh [--prefix DIR]
set -eu
prefix=$HOME/.local
[ "${1:-}" != --prefix ] || prefix=$2
systemctl --user disable --now remoteanything.service 2>/dev/null || true
"$prefix/bin/remoteanything-setup" --remove ||
    echo "Skipped the system part. packaging/remoteanything-setup --remove does it later." >&2
rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/remoteanything.service"
for p in remoteanythingd ractl remoteanything-mcp remoteanything-setup; do
    rm -f "$prefix/bin/$p"
done
rm -rf "$prefix/share/remoteanything"
systemctl --user daemon-reload 2>/dev/null || true
cat <<'END'
Removed.
Your settings are in ~/.config/remoteanything and ~/.local/state/remoteanything.
END
