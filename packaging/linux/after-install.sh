#!/bin/sh
# Runs as root after the package came, also in a newer version.
# A copy from install.sh would go on instead of the package. Whoever has one takes
# the package over, as that person: root changes nothing in a home.
getent passwd | while IFS=: read -r user _ uid _ _ home _; do
    [ "$uid" -ge 1000 ] && [ -f "$home/.config/systemd/user/remoteanything.service" ] || continue
    runuser -u "$user" -- env -i HOME="$home" PATH=/usr/bin:/bin XDG_RUNTIME_DIR="/run/user/$uid" \
        sh /usr/share/remoteanything/take-over.sh </dev/null || true
done
# Those who use the package already get the new version at once.
for user in $(loginctl list-users --no-legend 2>/dev/null | awk '{ print $2 }'); do
    systemctl --user --machine="$user@.host" daemon-reload >/dev/null 2>&1 || true
    systemctl --user --machine="$user@.host" try-restart \
        remoteanything.service remoteanything-tray.service >/dev/null 2>&1 || true
done
