#!/bin/sh
# Runs as root before the package is removed, not before an update. Ends the
# programs of everybody who is logged in, and takes back what
# remoteanything-setup changed. Settings and paired phones stay in the homes.
case ${1:-remove} in upgrade | 1 | failed-upgrade | deconfigure) exit 0 ;; esac
for user in $(loginctl list-users --no-legend 2>/dev/null | awk '{ print $2 }'); do
    for unit in remoteanything-tray.service remoteanything.service; do
        # A copy from install.sh has units of the same name.
        case $(systemctl --user --machine="$user@.host" show --property=FragmentPath --value $unit 2>/dev/null) in
            /usr/lib/systemd/user/*) systemctl --user --machine="$user@.host" disable --now $unit >/dev/null 2>&1 || true ;;
        esac
    done
done
others=$(getent passwd | while IFS=: read -r _ _ uid _ _ home _; do
    [ "$uid" -lt 1000 ] || [ ! -f "$home/.config/systemd/user/remoteanything.service" ] || echo "$home"
done)
if [ -n "$others" ]; then
    echo "RemoteAnything: the firewall and the access to the mouse and keyboard stay as they are, because this copy needs them:" $others
    exit 0
fi
# Ends with 3 and tells what is left if rules belong to a firewall that is off.
[ ! -x /usr/bin/remoteanything-setup ] || HOME=/root /usr/bin/remoteanything-setup --remove || true
