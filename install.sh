#!/bin/sh
# Installs RemoteAnything for the current user and opens its window, which does
# the rest. Without a desktop, or with --terminal, the questions come here.
#
#   install.sh [--build] [--prefix DIR] [--no-start] [--terminal]
#
# Takes the programs from bin/ next to this script. Without them it downloads the
# latest release, checks its sum and goes on with the install.sh in there. With
# --build it builds the source it lies in. Only `remoteanything-setup`, called at
# the end or by the window, may ask for the administrator password.

# The braces make the shell read all of it before it starts, so that a broken
# download does nothing.
{
set -eu

prefix=$HOME/.local start=yes build=no terminal=no
while [ $# -gt 0 ]; do
    case $1 in
        --build) build=yes ;;
        --prefix) prefix=$2; shift ;;
        --no-start) start=no ;;
        --terminal) terminal=yes ;;
        *) echo "usage: install.sh [--build] [--prefix DIR] [--no-start] [--terminal]" >&2; exit 2 ;;
    esac
    shift
done
programs="remoteanythingd ractl remoteanything-mcp remoteanything"
project=https://github.com/jusbenny0/remoteanything
fail() { printf '%s\n' "$@" >&2; exit 1; }
has() { command -v "$1" >/dev/null 2>&1; }

[ "$(id -u)" != 0 ] || fail "Run this as the user who will be controlled, not as root."
# A second copy would start instead of the one from the package.
usr=${REMOTEANYTHING_USR:-/usr} # tests use another one
if [ -e "$usr/share/remoteanything/package" ]; then
    case $(cat "$usr/share/remoteanything/package") in
        rpm) file=remoteanything-x86_64.rpm install="dnf install" ;;
        *) file=remoteanything-amd64.deb install="apt install" ;;
    esac
    fail "RemoteAnything is installed here as a package. To update it:" "" \
        "  curl -fLO $project/releases/latest/download/$file" "  sudo $install ./$file" "" "Nothing was changed."
fi
# Read from a pipe, the script lies nowhere.
case ${0##*/} in install.sh) here=$(cd "$(dirname "$0")" && pwd) ;; *) here= ;; esac

download() {
    [ "$(uname -sm)" = "Linux x86_64" ] ||
        fail "There is no ready made version for $(uname -sm). To build it yourself:" "  git clone $project && remoteanything/install.sh --build"
    for tool in curl tar gzip sha256sum; do
        has $tool || fail "The program $tool is missing, install it with your package manager."
    done
    url=${REMOTEANYTHING_RELEASE:-$project/releases/latest/download} # tests use another one
    name=remoteanything-x86_64-linux.tar.gz
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' HUP INT TERM
    echo "Downloading RemoteAnything..."
    for file in $name $name.sha256; do
        # Only HTTPS, or a file in the tests; it gives up when nothing comes for half a minute.
        curl --proto '=https,file' --proto-redir '=https' --connect-timeout 20 --speed-limit 1 --speed-time 30 \
            -fsSL --retry 2 -o "$work/$file" "$url/$file" </dev/null ||
            fail "The download of $url/$file failed."
    done
    [ "$(cut -c 1-64 "$work/$name.sha256")" = "$(sha256sum <"$work/$name" | cut -c 1-64)" ] ||
        fail "The download is damaged, its checksum does not fit. Nothing was installed."
    tar -xzf "$work/$name" -C "$work"
    set -- --prefix "$prefix"
    [ "$start" = yes ] || set -- "$@" --no-start
    [ "$terminal" = no ] || set -- "$@" --terminal
    [ -x "$work/remoteanything/bin/remoteanythingd" ] || fail "The download holds no programs. Nothing was installed."
    # The questions need the terminal, not the pipe this script came from.
    if [ ! -t 0 ] && (: </dev/tty) 2>/dev/null; then
        sh "$work/remoteanything/install.sh" "$@" </dev/tty
    else
        sh "$work/remoteanything/install.sh" "$@" </dev/null
    fi
}

say_path() {
    case :$PATH: in
        *":$prefix/bin:"*) ;;
        *) echo "Your shell does not look there yet. Until it does, write $prefix/bin/ractl instead of ractl." ;;
    esac
}
newer() { [ "$(printf '%s\n' "$1" "$2" | sort -V | head -n 1)" = "$1" ]; }

# Everything the build needs, before it starts. Installs nothing.
check_build() {
    [ -n "$here" ] && [ -f "$here/Cargo.toml" ] ||
        fail "--build needs the source:" "  git clone $project && remoteanything/install.sh --build"
    [ -s "$here/apps/web/dist/app.js" ] || [ -f "$here/apps/web/package.json" ] ||
        fail "This source does not contain the web client, so the phone would see an empty page." "Take a newer one: $project"

    has cargo || PATH=$PATH:$HOME/.cargo/bin
    wanted=$(sed -n 's/^rust-version = "\(.*\)"/\1/p' "$here/Cargo.toml")
    rust=no libraries=no
    version=$(cargo --version 2>/dev/null | cut -d ' ' -f 2)
    [ -z "$version" ] || ! newer "$wanted" "$version" || rust=yes
    probe=$(mktemp)
    ! echo 'int main(void) { return 0; }' | cc -x c - -lxkbcommon -o "$probe" 2>/dev/null || libraries=yes
    rm -f "$probe"
    if [ "$rust$libraries" != yesyes ]; then
        fail "Building needs Rust $wanted or newer, a C compiler and libxkbcommon. This installs them:" "" \
            "  $(build_packages)" "" "Then run this again."
    fi

    # The client is part of the source already built. Only without that it needs Node.js.
    if [ ! -s "$here/apps/web/dist/app.js" ]; then
        node=$(node --version 2>/dev/null | tr -d v)
        if [ -z "$node" ] || ! newer 22.18 "$node" || ! has npm; then
            how="see https://nodejs.org/en/download"
            if has dnf; then how="sudo dnf install nodejs nodejs-npm"; elif has pacman; then how="sudo pacman -S --needed nodejs npm"; fi
            fail "Building the web client needs Node.js 22.18 or newer and npm:" "" "  $how" "" "Then run this again."
        fi
    fi
}

build_packages() {
    if has dnf; then
        command="sudo dnf install gcc libxkbcommon-devel" rust_package=cargo
    elif has apt-get; then
        command="sudo apt install gcc libc6-dev libxkbcommon-dev" rust_package=rustup
        [ -n "$(apt-cache policy rustup 2>/dev/null)" ] || rust_package=
    elif has pacman; then
        command="sudo pacman -S --needed gcc libxkbcommon" rust_package=rust
    else
        echo "gcc, libxkbcommon with its development files, and Rust from https://rustup.rs"
        return
    fi
    if [ $rust = yes ]; then
        echo "$command"
    elif has rustup; then
        echo "$command && rustup default stable && rustup update stable"
    elif [ "$rust_package" = rustup ]; then
        echo "$command rustup && rustup default stable"
    elif [ -n "$rust_package" ] && [ -z "$version" ]; then
        echo "$command $rust_package"
    else
        # The distribution has none, or one that is too old.
        case $command in *apt*) command="$command curl" ;; esac
        echo "$command && curl --proto '=https' -sSf https://sh.rustup.rs | sh"
    fi
}

if [ $build = yes ]; then
    check_build
    if [ ! -s "$here/apps/web/dist/app.js" ]; then
        echo "Building the web client..."
        (cd "$here/apps/web" && npm ci && npm run build) || fail "The web client could not be built. Nothing was installed."
        [ -s "$here/apps/web/dist/app.js" ] || fail "The web client could not be built. Nothing was installed."
    fi
    echo "Building, this takes a few minutes..."
    (cd "$here" && cargo build --release --locked --workspace)
    from=${CARGO_TARGET_DIR:-$here/target}/release
elif [ -n "$here" ] && [ -x "$here/bin/remoteanythingd" ]; then
    from=$here/bin
else
    download
    exit
fi
missing=$(ldd "$from/remoteanythingd" 2>&1 | grep 'not found' || true)
case $missing in
    '') ;;
    *GLIBC*) fail "This system is too old for the ready made version, which needs glibc 2.35. To build it yourself:" "  git clone $project && remoteanything/install.sh --build" ;;
    *) fail "A library is missing, install it with your package manager:" "$missing" ;;
esac

units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
# Each version has a directory of its own, and "current" leads to one of them. So
# all programs change in one step, and an update that fails can go back.
lib=$prefix/lib/remoteanything
mkdir -p "$prefix/bin" "$prefix/share/remoteanything" "$lib" "$units"
version=$("$from/remoteanythingd" --version | sed -n 's/^remoteanythingd \([0-9][0-9.]*\)$/\1/p')
[ -n "$version" ] || fail "The programs do not run here. Nothing was changed."
new=$(mktemp -d "$lib/$version.XXXXXX")
chmod 755 "$new"
mkdir "$new/bin"
for p in $programs; do
    install -m 755 "$from/$p" "$new/bin/$p"
done
install -m 755 "$here/packaging/remoteanything-setup" "$new/bin/remoteanything-setup"
install -m 755 "$here/uninstall.sh" "$new/bin/remoteanything-uninstall"
# Whole or not at all: the disk may be full.
services="remoteanything.service remoteanything-tray.service"
for unit in $services; do
    sed "s|@BINDIR@|$prefix/bin|" "$here/packaging/$unit" >"$units/$unit.new" || {
        rm -rf "${units:?}/remoteanything.service.new" "${units:?}/remoteanything-tray.service.new" "${new:?}"
        fail "The service cannot be written to $units. Nothing was changed."
    }
done
# Everything is on the disk before anything leads to it, also after a power cut.
sync -f "$new/bin" "$units" 2>/dev/null || sync
new=${new##*/} old=$(readlink "$lib/current" || true)
link() { ln -sfn "$1" "$2.new" && mv -fT "$2.new" "$2"; }
link "$new" "$lib/current"
for p in $programs remoteanything-setup remoteanything-uninstall; do
    [ "$(readlink "$prefix/bin/$p")" = "../lib/remoteanything/current/bin/$p" ] ||
        link "../lib/remoteanything/current/bin/$p" "$prefix/bin/$p"
done
for unit in $services; do mv -f "$units/$unit.new" "$units/$unit"; done
# Only the version from before stays.
for dir in "$lib"/*; do
    case ${dir##*/} in current | "$new" | "$old") ;; *) [ ! -d "$dir/bin" ] || rm -rf "$dir" ;; esac
done
cp -r "$here/examples/remotes" "$prefix/share/remoteanything/"
# The menu of applications looks only here, whatever the prefix is.
data=${XDG_DATA_HOME:-$HOME/.local/share}
mkdir -p "$data/applications" "$data/icons/hicolor/scalable/apps" "$data/icons/hicolor/symbolic/apps"
sed "s|^TryExec=.*|TryExec=$prefix/bin/remoteanything|; s|@BINDIR@/remoteanything|\"$prefix/bin/remoteanything\"|" "$here/packaging/remoteanything.desktop" >"$data/applications/remoteanything.desktop"
install -m 644 "$here/packaging/remoteanything.svg" "$data/icons/hicolor/scalable/apps/remoteanything.svg"
install -m 644 "$here"/packaging/remoteanything-*symbolic.svg "$data/icons/hicolor/symbolic/apps/"
echo "Installed into $prefix/bin, remoteanything-uninstall removes it again."

[ "$start" = yes ] || { say_path; exit 0; }
# An update that was cut off ends with this version.
rm -f "${units:?}/remoteanything-update.service" "${units:?}/graphical-session.target.wants/remoteanything-update.service"
systemctl --user daemon-reload
# The window needs a desktop in front of the person, not one far away.
if [ "$terminal" = no ] && [ -n "${WAYLAND_DISPLAY-}${DISPLAY-}" ] && [ -z "${SSH_CONNECTION-}" ] && has pkexec; then
    systemctl --user --quiet enable remoteanything.service remoteanything-tray.service
    systemctl --user restart remoteanything.service remoteanything-tray.service
    echo "Running, now and after every login."
    echo
    echo "The rest is in the window that opens now: your home network and the phone."
    echo "Later you find it in the menu of applications as RemoteAnything."
    setsid "$prefix/bin/remoteanything" >/dev/null 2>&1 </dev/null &
    exit 0
fi
say_path
"$prefix/bin/remoteanything-setup" || echo "Skipped the system part. Run $prefix/bin/remoteanything-setup later." >&2
systemctl --user --quiet enable remoteanything.service
systemctl --user restart remoteanything.service
sleep 1
"$prefix/bin/ractl" doctor || true
echo
"$prefix/bin/ractl" pair
exit
}
