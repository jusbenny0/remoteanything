#!/bin/sh
# Runs as root before the package is removed, not before an update. Ends the
# programs of everybody who is logged in, and takes back what
# remoteanything-setup changed. Settings and paired phones stay in the homes.
case ${1:-remove} in upgrade | 1 | failed-upgrade | deconfigure) exit 0 ;; esac
for user in $(loginctl list-users --no-legend 2>/dev/null | awk '{ print $2 }'); do
    systemctl --user --machine="$user@.host" disable --now \
        remoteanything-tray.service remoteanything.service >/dev/null 2>&1 || true
done
# Ends with 3 and tells what is left if rules belong to a firewall that is off.
[ ! -x /usr/bin/remoteanything-setup ] || HOME=/root /usr/bin/remoteanything-setup --remove || true
