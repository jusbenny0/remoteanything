#!/bin/sh
# Signs a release on the computer of the maintainer, never on GitHub.
#
#   scripts/sign-release.sh DIRECTORY KEY.pem
#
# DIRECTORY holds the files of the draft, KEY.pem the private Ed25519 key. Writes
# remoteanything-x86_64-linux.json.sig next to the description of the release,
# which names the version and the sums of all files. Writes nothing that an
# agent would refuse: the sums have to fit, and the signature has to fit a public
# key in crates/daemon/src/update.rs.
set -eu
fail() { echo "sign-release.sh: $*" >&2; exit 1; }
[ $# = 2 ] || { echo "usage: sign-release.sh DIRECTORY KEY.pem" >&2; exit 2; }
root=$(cd "$(dirname "$0")/.." && pwd)
name=remoteanything-x86_64-linux
archive=$1/$name.tar.gz described=$1/$name.json signature=$1/$name.json.sig
for file in "$archive" "$archive.sha256" "$described" "$2"; do
    [ -f "$file" ] || fail "$file is missing"
done

# All files, no other ones, and the version of this source.
[ "$(sh "$root/scripts/describe-release.sh" "$1")" = "$(cat "$described")" ] && [ "$(wc -l <"$described")" -eq 1 ] ||
    fail "$described does not describe these files, or is of another version than this source"
version=$(sed -n 's/^{"version": "\([0-9]*\.[0-9]*\.[0-9]*\)", .*/\1/p' "$described")
[ -n "$version" ] || fail "$described has an odd version"
for file in "$1"/*.sha256; do
    [ "$(cut -c 1-64 "$file")" = "$(sha256sum <"${file%.sha256}" | cut -c 1-64)" ] || fail "$file is for another file"
done

work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
trap 'exit 1' HUP INT TERM
openssl pkeyutl -sign -rawin -inkey "$2" -in "$described" -out "$work/signature" || fail "cannot sign with $2"

# What openssl calls a public key is twelve fixed bytes and the key itself.
fits=no
for key in $(sed -n '/^const KEYS/,/;$/s/.*"\([A-Za-z0-9+/]\{43\}=\)".*/\1/p' "$root/crates/daemon/src/update.rs"); do
    { printf '\060\052\060\005\006\003\053\145\160\003\041\000'; echo "$key" | base64 -d; } >"$work/public"
    ! openssl pkeyutl -verify -rawin -pubin -keyform DER -inkey "$work/public" -in "$described" \
        -sigfile "$work/signature" >/dev/null 2>&1 || fits=yes
done
[ $fits = yes ] || fail "the agents do not know this key, nothing was written"
cp "$work/signature" "$signature.new"
mv -f "$signature.new" "$signature"
echo "Version $version is signed: $signature"
sed 's/.*"files": {//; s/}}$//; s/, /\n/g; s/"//g' "$described"
