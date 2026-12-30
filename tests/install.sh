#!/bin/sh
# Runs install.sh in a temporary home, with a stand-in release and stand-ins for
# the package managers. Builds and downloads nothing, starts no service.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
failed=0
check() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1"; failed=1; fi; }
export HOME="$work/home" XDG_CONFIG_HOME="$work/home/.config" TMPDIR="$work/tmp"
mkdir -p "$HOME" "$TMPDIR" "$work/release" "$work/remoteanything/bin"

# A release whose programs only say their name.
for p in remoteanythingd ractl remoteanything-mcp; do
    printf '#!/bin/sh\necho %s\n' $p >"$work/remoteanything/bin/$p"
    chmod +x "$work/remoteanything/bin/$p"
done
cp -r "$here/install.sh" "$here/packaging" "$here/examples" "$work/remoteanything/"
name=remoteanything-x86_64-linux.tar.gz
tar -czf "$work/release/$name" -C "$work" remoteanything
(cd "$work/release" && sha256sum $name >$name.sha256)
export REMOTEANYTHING_RELEASE="file://$work/release"
piped() { (cd "$work/remoteanything" && sh -s -- --no-start "$@") <"$here/install.sh" 2>&1; }
installed() { [ -e "$HOME/.local/bin/ractl" ]; }

out=$(piped)
check "from a pipe, the download is installed" 'echo "$out" | grep -q "^Downloading" && [ "$("$HOME/.local/bin/ractl")" = ractl ]'
check "with the setup and the service" '[ -x "$HOME/.local/bin/remoteanything-setup" ] && grep -q "$HOME/.local/bin/remoteanythingd" "$XDG_CONFIG_HOME/systemd/user/remoteanything.service"'
check "it says how to call the programs" 'echo "$out" | grep -q "$HOME/.local/bin/ractl instead"'
check "nothing temporary stays" '[ -z "$(ls -A "$TMPDIR")" ]'
piped --prefix "$work/other place" >/dev/null
check "another directory works" '[ -x "$work/other place/bin/ractl" ]'
rm -r "$HOME/.local"

sh "$work/remoteanything/install.sh" --no-start >"$work/out"
check "an unpacked release downloads nothing" 'installed && ! grep -q Downloading "$work/out"'
rm -r "$HOME/.local"

echo x >>"$work/release/$name"
check "a damaged download is refused" '! piped >"$work/out" && grep -q "checksum does not fit" "$work/out" && ! installed'
rm "$work/release/$name"
check "a missing one too" '! piped >"$work/out" && grep -q "failed" "$work/out" && ! installed'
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
exit $failed
