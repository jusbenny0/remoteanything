#!/bin/sh
# Runs as root after an update: those who use it get the new version at once.
for user in $(loginctl list-users --no-legend 2>/dev/null | awk '{ print $2 }'); do
    systemctl --user --machine="$user@.host" daemon-reload >/dev/null 2>&1 || true
    systemctl --user --machine="$user@.host" try-restart \
        remoteanything.service remoteanything-tray.service >/dev/null 2>&1 || true
done
