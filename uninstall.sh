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
systemctl --user stop remoteanything-update.service 2>/dev/null || true
systemctl --user disable --now remoteanything.service 2>/dev/null || true
setup=$prefix/bin/remoteanything-setup
if [ -x "$setup" ] && ! "$setup" --remove; then
    cat >&2 <<END
Not removed yet. The agent is off, but the system part above is still there, and
only remoteanything-setup knows what belongs to it. Run this again after that is
solved. To leave the system part as it is, delete $setup first.
END
    exit 1
fi
units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
rm -f "${units:?}/remoteanything.service" "${units:?}/remoteanything-update.service"
rm -f "${units:?}/graphical-session.target.wants/remoteanything-update.service"
for p in remoteanythingd ractl remoteanything-mcp remoteanything-setup remoteanything-uninstall; do
    rm -f "$prefix/bin/$p"
done
rm -rf "$prefix/share/remoteanything" "$prefix/lib/remoteanything"
systemctl --user daemon-reload 2>/dev/null || true
cat <<'END'
Removed.
Your settings are in ~/.config/remoteanything and ~/.local/state/remoteanything.
END
exit
}
