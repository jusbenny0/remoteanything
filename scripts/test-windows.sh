#!/bin/sh
# Tests windows, the clipboard, players and the screen in an invisible KWin with its own
# D-Bus and settings, so that the desktop of whoever runs this stays as it is. Needs KWin 6, qml6,
# wl-clipboard, PipeWire, WirePlumber and GStreamer with its PipeWire plugin.
set -eu
cd "$(dirname "$0")/.."
cargo test -p remoteanything-cli --test windows --no-run
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
mkdir -m 700 "$dir/run" "$dir/home"
cat >"$dir/session" <<END
#!/bin/sh
export WAYLAND_DISPLAY=wayland-try QT_QPA_PLATFORM=wayland QT_QPA_PLATFORMTHEME=generic QT_QUICK_BACKEND=software \\
    REMOTEANYTHING_OWN_KWIN=1
pipewire & wireplumber --profile policy &
cargo test -p remoteanything-cli --test windows -- --ignored --nocapture --test-threads=1
echo \$? >"$dir/result"
kill %1 %2
END
chmod +x "$dir/session"
# A bus that starts no services of the desktop.
cat >"$dir/bus.conf" <<END
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:dir=$dir/run</listen>
  <policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy>
</busconfig>
END
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
env -u DISPLAY -u WAYLAND_DISPLAY -u DBUS_SESSION_BUS_ADDRESS HOME="$dir/home" \
    XDG_RUNTIME_DIR="$dir/run" XDG_CONFIG_HOME="$dir/home" XDG_CACHE_HOME="$dir/home" \
    XDG_DATA_HOME="$dir/home" KWIN_COMPOSE=Q \
    timeout 60 dbus-run-session --config-file "$dir/bus.conf" -- kwin_wayland --virtual --no-lockscreen --no-global-shortcuts \
    --socket wayland-try --exit-with-session "$dir/session" || true
[ "$(cat "$dir/result" 2>/dev/null)" = 0 ]
