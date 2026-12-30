#!/bin/sh
# Builds the archive that install.sh downloads, and the packages. Runs in a clean Ubuntu 22.04, so
# that the programs also work with older C libraries (glibc 2.35 and newer):
#
#   docker run --rm -v "$PWD:/src" \
#       ubuntu:22.04@sha256:f8094bc50f643efc04935a4bc01e4050c7e117cfaefc6653c8215aa876f7762f sh /src/scripts/release.sh
#
# The result is in target/release-files. apps/web/dist has to be built before.
set -eu
cd "$(dirname "$0")/.."
[ -s apps/web/dist/app.js ] || { echo "apps/web/dist holds no web client" >&2; exit 1; }

export DEBIAN_FRONTEND=noninteractive
apt-get -qq update
apt-get -qq install -y --no-install-recommends ca-certificates curl gcc libc6-dev libxkbcommon-dev rpm >/dev/null
# Named exactly, so that every build of a tag uses the same Rust.
rust=1.100.1 rustup=1.29.4
sum=dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13
curl --proto '=https' --proto-redir '=https' -fsSL -o /tmp/rustup-init \
    "https://static.rust-lang.org/rustup/archive/$rustup/x86_64-unknown-linux-gnu/rustup-init"
echo "$sum  /tmp/rustup-init" | sha256sum --check --quiet
chmod +x /tmp/rustup-init
/tmp/rustup-init -y --quiet --profile minimal --default-toolchain $rust
. "$HOME/.cargo/env"
export CARGO_TARGET_DIR=/tmp/target
cargo build --release --locked --workspace

out=target/release-files name=remoteanything-x86_64-linux
top=/tmp/remoteanything
mkdir -p "$out" "$top/bin"
for p in remoteanythingd ractl remoteanything-mcp remoteanything; do
    cp "$CARGO_TARGET_DIR/release/$p" "$top/bin/"
done
cp -r install.sh uninstall.sh LICENSE README.md docs packaging examples "$top/"
[ ! -d remotes ] || cp -r remotes "$top/"
# The licences of the libraries inside ask to come along.
for file in "$HOME"/.cargo/registry/src/*/*/LICEN[SC]E* "$HOME"/.cargo/registry/src/*/*/COPYING*; do
    [ -f "$file" ] || continue
    crate=${file%/*}
    printf '\n===== %s: %s\n\n' "${crate##*/}" "${file##*/}"
    cat "$file"
done >"$top/LICENSES-libraries.txt"

tar -C /tmp --owner=0 --group=0 -czf "$out/$name.tar.gz" remoteanything
cp install.sh "$out/"
# What the agent reads to find a newer version, see crates/daemon/src/update.rs.
printf '{"version": "%s", "sha256": "%s", "setup": %s}\n' \
    "$("$top/bin/remoteanythingd" --version | cut -d ' ' -f 2)" \
    "$(sha256sum <"$out/$name.tar.gz" | cut -c 1-64)" \
    "$(sed -n 's/^level=//p' packaging/remoteanything-setup)" >"$out/$name.json"
(cd "$out" && sha256sum "$name.tar.gz" >"$name.tar.gz.sha256")
sh scripts/packages.sh "$top" "$out"
[ -z "${OWNER-}" ] || chown -R "$OWNER" "$out"
ls -l "$out"
