#!/bin/sh
# Signs a release on the computer of the maintainer, never on GitHub.
#
#   scripts/sign-release.sh DIRECTORY KEY.pem
#
# DIRECTORY holds the files of the draft, KEY.pem the private Ed25519 key. Writes
# remoteanything-x86_64-linux.json.sig next to the description of the release,
# which names the version and the sum of the archive. Writes nothing that an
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

# One line, exactly as scripts/release.sh writes it.
line='{"version": "\([0-9]*\.[0-9]*\.[0-9]*\)", "sha256": "\([0-9a-f]\{64\}\)", "setup": [0-9]*}'
[ "$(wc -l <"$described")" -eq 1 ] || fail "$described is not a description of a release"
version=$(sed -n "s/^$line\$/\\1/p" "$described") sum=$(sed -n "s/^$line\$/\\2/p" "$described")
[ -n "$version" ] && [ -n "$sum" ] || fail "$described is not a description of a release"
[ "$(sha256sum <"$archive" | cut -c 1-64)" = "$sum" ] || fail "the archive is not the one in $described"
[ "$(cut -c 1-64 "$archive.sha256")" = "$sum" ] || fail "$archive.sha256 is for another archive"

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
echo "Sum of the archive: $sum"
