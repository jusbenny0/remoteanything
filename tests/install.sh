#!/bin/sh
# Runs install.sh in a temporary home, with a stand-in release and stand-ins for
# the package managers. Builds and downloads nothing, starts no service.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
finished=no
end() {
    code=$?
    if [ $finished = no ]; then
        echo "FAIL  the test stopped early with $code; the last output was:"
        cat "$work/out" 2>/dev/null || true
    fi
    rm -rf "$work"
}
trap end EXIT
failed=0
check() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1"; failed=1; fi; }
export HOME="$work/home" XDG_CONFIG_HOME="$work/home/.config" TMPDIR="$work/tmp"
# Never the system of whoever runs this, where the agent may be installed.
export REMOTEANYTHING_ETC="$work/etc" REMOTEANYTHING_UINPUT="$work/uinput" XDG_STATE_HOME="$work/home/.local/state"
mkdir -p "$work/etc" "$HOME" "$TMPDIR" "$work/release" "$work/remoteanything/bin"

# A release whose programs only say their name.
for p in remoteanythingd ractl remoteanything-mcp remoteanything; do
    printf '#!/bin/sh\necho %s$1\n' $p | sed 's/\$1/${1:+ 9.8.7}/' >"$work/remoteanything/bin/$p"
    chmod +x "$work/remoteanything/bin/$p"
done
cp -r "$here/install.sh" "$here/uninstall.sh" "$here/packaging" "$here/examples" "$here/remotes" "$work/remoteanything/"
name=remoteanything-x86_64-linux.tar.gz
tar -czf "$work/release/$name" -C "$work" remoteanything
(cd "$work/release" && sha256sum $name >$name.sha256)
export REMOTEANYTHING_RELEASE="file://$work/release"
piped() { (cd "$work/remoteanything" && sh -s -- --no-start "$@") <"$here/install.sh" >"$work/out" 2>&1; }
installed() { [ -e "$HOME/.local/bin/ractl" ]; }

piped
check "from a pipe, the download is installed" 'grep -q "^Downloading" "$work/out" && [ "$("$HOME/.local/bin/ractl")" = ractl ]'
mkdir -p "$work/usr/share/remoteanything"; echo deb >"$work/usr/share/remoteanything/package"
check "nothing is put beside a package" '! REMOTEANYTHING_USR="$work/usr" sh "$work/remoteanything/install.sh" --prefix "$work/beside" --no-start >"$work/second" 2>&1 && grep -q "sudo apt install ./remoteanything-amd64.deb" "$work/second" && [ ! -e "$work/beside" ]'
check "with the setup and the service" '[ -x "$HOME/.local/bin/remoteanything-setup" ] && grep -q "$HOME/.local/bin/remoteanythingd" "$XDG_CONFIG_HOME/systemd/user/remoteanything.service"'
check "and an entry in the menu of applications" 'grep -qx "Exec=\"$HOME/.local/bin/remoteanything\" --pair" "$HOME/.local/share/applications/remoteanything.desktop" && [ -s "$HOME/.local/share/icons/hicolor/scalable/apps/remoteanything.svg" ]'
check "with icons for the panel" '[ -s "$HOME/.local/share/icons/hicolor/symbolic/apps/remoteanything-symbolic.svg" ] && [ -s "$HOME/.local/share/icons/hicolor/symbolic/apps/remoteanything-paused-symbolic.svg" ]'
check "it says how to call the programs" 'grep -q "$HOME/.local/bin/ractl instead" "$work/out"'
check "nothing temporary stays" '[ -z "$(ls -A "$TMPDIR")" ]'
piped --prefix "$work/other place"
check "another directory works" '[ -x "$work/other place/bin/ractl" ]'

# Removing. The service of the person who runs this test must not notice.
mkdir "$work/stand-in"
printf '#!/bin/sh\necho "$*" >>"%s"\n' "$work/systemctl" >"$work/stand-in/systemctl"
printf '#!/bin/sh\necho "$*" >>"%s"; exit 1\n' "$work/sudo" >"$work/stand-in/sudo"
chmod +x "$work/stand-in/systemctl" "$work/stand-in/sudo"
left() { find "$1" ! -type d; }
remove() { PATH="$work/stand-in:$PATH" "$1/bin/remoteanything-uninstall" >"$work/out" 2>&1; }
check "what came through a pipe can be removed, also elsewhere" 'remove "$work/other place" && [ -z "$(left "$work/other place")" ] && installed'
echo mine >"$HOME/.local/bin/mine"
helper=$XDG_CONFIG_HOME/systemd/user
mkdir -p "$helper/graphical-session.target.wants"
echo helper >"$helper/remoteanything-update.service"
ln -s ../remoteanything-update.service "$helper/graphical-session.target.wants/"
check "only that, and the service" 'remove "$HOME/.local" && [ "$(left "$HOME")" = "$HOME/.local/bin/mine" ] && grep -q "disable --now remoteanything" "$work/systemctl"'
check "without the administrator" '[ ! -e "$work/sudo" ]'
rm -r "$HOME/.local"

sh "$work/remoteanything/install.sh" --no-start >"$work/out"
check "an unpacked release downloads nothing" 'installed && ! grep -q Downloading "$work/out"'
rm -r "$HOME/.local"

# In front of a desktop the window does the rest, elsewhere the terminal.
printf '#!/bin/sh\nexit\n' >"$work/stand-in/pkexec"; cp "$work/stand-in/pkexec" "$work/stand-in/nmcli"
printf '#!/bin/sh\necho "opened $*" >"%s"\n' "$work/window" >"$work/stand-in/setsid"
chmod +x "$work/stand-in/pkexec" "$work/stand-in/nmcli" "$work/stand-in/setsid"
desktop() {
    rm -f "$work/window" "$work/systemctl"
    (unset DISPLAY SSH_CONNECTION
    env PATH="$work/stand-in:$PATH" REMOTEANYTHING_ETC="$work/etc" REMOTEANYTHING_UINPUT="$work/out" "$@" >"$work/out" 2>&1 </dev/null)
    sleep 0.2
}
desktop WAYLAND_DISPLAY=wayland-0 sh "$work/remoteanything/install.sh"
check "with a desktop the window opens" 'grep -q "opened $HOME/.local/bin/remoteanything$" "$work/window"'
check "and the agent and the icon run" 'grep -q "restart remoteanything.service remoteanything-tray.service" "$work/systemctl"'
check "what it says fits a small terminal" '[ "$(wc -l <"$work/out")" -le 6 ] && ! grep -q "ractl" "$work/out"'
desktop WAYLAND_DISPLAY= sh "$work/remoteanything/install.sh"
check "without one the terminal asks as before" '[ ! -e "$work/window" ] && grep -q "^ractl" "$work/out" && ! grep -q tray "$work/systemctl"'
desktop WAYLAND_DISPLAY=wayland-0 SSH_CONNECTION=x sh "$work/remoteanything/install.sh"
check "over SSH too" '[ ! -e "$work/window" ] && grep -q "^ractl" "$work/out"'
desktop WAYLAND_DISPLAY=wayland-0 sh "$work/remoteanything/install.sh" --terminal
check "and when asked for" '[ ! -e "$work/window" ] && grep -q "^ractl" "$work/out"'
# Updates: each version has its own directory, and the one before stays.
lib=$HOME/.local/lib/remoteanything
again() { sh "$work/remoteanything/install.sh" --no-start >"$work/out" 2>&1; }
versions() { ls "$lib" | grep -vc current; }
mkdir -p "$HOME/.local/bin"
echo flat >"$HOME/.local/bin/ractl"
check "programs of an earlier version, which lie there themselves, are replaced" 'again && [ -L "$HOME/.local/bin/ractl" ] && [ "$("$HOME/.local/bin/ractl")" = ractl ]'
first=$(readlink "$lib/current")
check "a second version leaves the first" 'again && [ "$(readlink "$lib/current")" != "$first" ] && [ -x "$lib/$first/bin/ractl" ] && [ "$(versions)" = 2 ]'
check "a third one does not" 'again && [ ! -e "$lib/$first" ] && [ "$(versions)" = 2 ] && [ "$("$HOME/.local/bin/ractl")" = ractl ]'
now=$(readlink "$lib/current")
cp "$work/remoteanything/bin/remoteanythingd" "$work/good"
printf '#!/bin/sh\nexit 1\n' >"$work/remoteanything/bin/remoteanythingd"
check "programs that do not run change nothing" '! again && grep -q "Nothing was changed" "$work/out" && [ "$(readlink "$lib/current")" = "$now" ]'
cp "$work/good" "$work/remoteanything/bin/remoteanythingd"
unit=$XDG_CONFIG_HOME/systemd/user/remoteanything.service
cp "$unit" "$work/unit"
printf '#!/bin/sh\ncase $* in *BINDIR*) echo "[Unit]"; exit 4 ;; esac\nexec "%s" "$@"\n' "$(command -v sed)" >"$work/stand-in/sed"
chmod +x "$work/stand-in/sed"
full() { PATH="$work/stand-in:$PATH" sh "$work/remoteanything/install.sh" --no-start >"$work/out" 2>&1; }
check "a full disk leaves the service and the version as they were" '! full && cmp -s "$unit" "$work/unit" && [ ! -e "$unit.new" ] && [ "$(readlink "$lib/current")" = "$now" ] && grep -q "Nothing was changed" "$work/out"'
mv "$work/stand-in/sed" "$work/sed"
check "later it works" 'again && cmp -s "$unit" "$work/unit"'
rm -r "$HOME/.local"

echo x >>"$work/release/$name"
check "a damaged download is refused" '! piped && grep -q "checksum does not fit" "$work/out" && ! installed'
rm "$work/release/$name"
check "a missing one too" '! piped && grep -q "failed" "$work/out" && ! installed'
check "plain HTTP is refused" '! REMOTEANYTHING_RELEASE=http://127.0.0.1:9 piped && grep -qi "protocol.*http" "$work/out" && ! installed'
printf '#!/bin/sh\necho "$*" >"%s"; exit 28\n' "$work/curl" >"$work/stand-in/curl"; chmod +x "$work/stand-in/curl"
check "a download has limits of time" '! PATH="$work/stand-in:$PATH" piped && grep -q -- "--connect-timeout .*--speed-time" "$work/curl"'
check "and stays with HTTPS when redirected" 'grep -q -- "--proto-redir =https " "$work/curl"'
half=$(($(wc -c <"$here/install.sh") * 2 / 3))
check "half of the script does nothing" '! head -c $half "$here/install.sh" | sh -s -- --no-start >/dev/null 2>&1 && ! installed && [ -z "$(ls -A "$TMPDIR")" ]'

# Building: a source, and a PATH with only what each case has.
source=$work/source
mkdir -p "$source/apps/web/dist" "$work/tools"
cp "$here/install.sh" "$here/Cargo.toml" "$source/"
for t in sh cat cut dirname grep head id ldd mktemp rm sed sort tr uname; do
    ln -s "$(command -v $t)" "$work/tools/$t"
done
stub() { mkdir -p "$work/$1"; printf '#!/bin/sh\n%s\n' "$3" >"$work/$1/$2"; chmod +x "$work/$1/$2"; }
stub dnf dnf exit; stub pacman pacman exit
stub apt apt-get exit; stub apt apt-cache 'echo rustup:'
stub oldapt apt-get exit; stub oldapt apt-cache exit
stub rust cargo 'echo "cargo 1.100.1 (x)"'; stub oldrust cargo 'echo "cargo 1.85.0 (x)"'
stub cc cc exit; stub node node 'echo v20.19.2'; stub node npm exit
build() {
    path=$work/tools
    for d in "$@"; do path=$path:$work/$d; done
    ! PATH=$path "$source/install.sh" --build --no-start >"$work/out" 2>&1 && ! installed
}
says() { grep -qxF "  $1" "$work/out"; }

check "a source without the client is refused" 'build rust cc && grep -q "does not contain the web client" "$work/out"'
echo built >"$source/apps/web/dist/app.js"
check "Fedora" 'build dnf && says "sudo dnf install gcc libxkbcommon-devel cargo"'
check "Fedora with Rust" 'build dnf rust && says "sudo dnf install gcc libxkbcommon-devel"'
check "Debian" 'build apt && says "sudo apt install gcc libc6-dev libxkbcommon-dev rustup && rustup default stable"'
check "Debian without the package rustup" 'build oldapt && says "sudo apt install gcc libc6-dev libxkbcommon-dev curl && curl --proto '"'=https'"' -sSf https://sh.rustup.rs | sh"'
check "Arch" 'build pacman && says "sudo pacman -S --needed gcc libxkbcommon rust"'
check "Rust that is too old counts as missing" 'build pacman cc oldrust && grep -q "Rust 1.91 or newer" "$work/out"'
rm "$source/apps/web/dist/app.js"; echo '{}' >"$source/apps/web/package.json"
check "without a built client it needs Node.js" 'build pacman cc rust && says "sudo pacman -S --needed nodejs npm"'
check "in a new enough version" 'build dnf cc rust node && says "sudo dnf install nodejs nodejs-npm"'
stub node node 'echo v24.1.0'; stub node npm 'exit 1'
check "a client that cannot be built stops everything" 'build cc rust node && grep -q "client could not be built" "$work/out"'
finished=yes
exit $failed
