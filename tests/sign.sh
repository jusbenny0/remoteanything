#!/bin/sh
# Runs scripts/sign-release.sh on a stand-in for a release, with keys made here.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d); trap 'rm -rf "${work:?}"' EXIT
failed=0
check() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1"; failed=1; fi; }
name=remoteanything-x86_64-linux
release="$work/a release"
mkdir -p "$release" "$work/source/scripts" "$work/source/crates/daemon/src"
for key in ours second foreign; do openssl genpkey -algorithm ed25519 -out "$work/$key.pem"; done
public() { openssl pkey -in "$work/$1.pem" -pubout -outform DER | tail -c 32 | base64; }

# The script reads the public keys from the source it lies in.
keys=$work/source/crates/daemon/src/update.rs
cp "$here/scripts/sign-release.sh" "$work/source/scripts/"
real=$(sed -n '/^const KEYS/,/;$/s/.*"\(.*=\)".*/\1/p' "$here/crates/daemon/src/update.rs")
sed "s|$real|$(public ours)|" "$here/crates/daemon/src/update.rs" >"$keys"
sign() { "$work/source/scripts/sign-release.sh" "$release" "$work/$1.pem" >"$work/out" 2>&1; }
signed() { [ -e "$release/$name.json.sig" ]; }
describe() { printf '{"version": "%s", "sha256": "%s", "setup": 1}\n' "$1" "$2" >"$release/$name.json"; }
fresh() {
    rm -f "${release:?}/${name:?}.json.sig"
    echo archive >"$release/$name.tar.gz"
    sum=$(sha256sum <"$release/$name.tar.gz" | cut -c 1-64)
    echo "$sum  $name.tar.gz" >"$release/$name.tar.gz.sha256"
    describe 1.2.3 "$sum"
}

fresh
check "a release is signed" 'sign ours && signed && grep -q "Version 1.2.3 is signed" "$work/out"'
check "with 64 bytes, and nothing else is written" '[ "$(wc -c <"$release/$name.json.sig")" = 64 ] && [ "$(ls "$release" | wc -l)" = 4 ]'
openssl pkey -in "$work/ours.pem" -pubout -out "$work/ours.pub"
check "openssl finds the signature right" 'openssl pkeyutl -verify -rawin -pubin -inkey "$work/ours.pub" -in "$release/$name.json" -sigfile "$release/$name.json.sig" >/dev/null'
check "it can be signed again" 'sign ours && signed'
fresh
check "a key that no agent knows signs nothing" '! sign foreign && ! signed && grep -q "do not know this key" "$work/out"'
check "nor does the second one before it is in the program" '! sign second && ! signed'
sed "s|^    \"\",.*|    \"$(public second)\",|" "$keys" >"$work/keys" && cp "$work/keys" "$keys"
check "then it does" 'sign second && signed'
fresh
check "and the first one still" 'sign ours && signed'
fresh; echo other >"$release/$name.tar.gz"
check "another archive is refused" '! sign ours && ! signed && grep -q "not the one in" "$work/out"'
fresh; echo x | sha256sum >"$release/$name.tar.gz.sha256"
check "another sum for install.sh too" '! sign ours && ! signed && grep -q "for another archive" "$work/out"'
fresh; describe 1.2.3-rc1 "$sum"
check "an odd version too" '! sign ours && ! signed'
fresh; echo >>"$release/$name.json"
check "and a description with more in it" '! sign ours && ! signed'
fresh; mv "$release/$name.json" "$work/gone"
check "and a release without one" '! sign ours && ! signed && grep -q "is missing" "$work/out"'
exit $failed
