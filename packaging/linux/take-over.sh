#!/bin/sh
# Runs as a person who has a copy from install.sh, when the package comes. Removes
# that copy and goes on with the package. Settings, paired phones, the firewall and
# the access to the mouse and keyboard are the same for both and stay.
set -eu
units=$HOME/.config/systemd/user
prefix=$(sed -n 's|^ExecStart=\(/.*\)/bin/remoteanythingd$|\1|p' "$units/remoteanything.service")
if [ -z "$prefix" ] || [ ! -e "$prefix/bin/remoteanything-uninstall" ]; then
    echo "RemoteAnything: $units/remoteanything.service was not made by install.sh. It stays and goes before the package."
    exit 0
fi
login=no running=no
[ ! -L "$units/graphical-session.target.wants/remoteanything.service" ] || login=yes
! systemctl --user --quiet is-active remoteanything.service 2>/dev/null || running=yes
sh /usr/share/remoteanything/uninstall.sh --prefix "$prefix" --hand-over
if [ $login = yes ]; then
    mkdir -p "$units/graphical-session.target.wants"
    for unit in remoteanything.service remoteanything-tray.service; do
        ln -sfn "/usr/lib/systemd/user/$unit" "$units/graphical-session.target.wants/$unit"
    done
fi
systemctl --user daemon-reload 2>/dev/null || true
[ $running = no ] || systemctl --user start remoteanything.service remoteanything-tray.service || true
echo "RemoteAnything: the package takes the place of the copy in $prefix. Phones stay paired."
