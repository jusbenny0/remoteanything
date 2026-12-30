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
cp "$here/scripts/sign-release.sh" "$here/scripts/describe-release.sh" "$work/source/scripts/"
mkdir "$work/source/packaging"
cp "$here/packaging/remoteanything-setup" "$work/source/packaging/"
source_is() { echo "version = \"$1\"" >"$work/source/Cargo.toml"; }
real=$(sed -n '/^const KEYS/,/;$/s/.*"\(.*=\)".*/\1/p' "$here/crates/daemon/src/update.rs")
sed "s|$real|$(public ours)|" "$here/crates/daemon/src/update.rs" >"$keys"
sign() { "$work/source/scripts/sign-release.sh" "$release" "$work/$1.pem" >"$work/out" 2>&1; }
signed() { [ -e "$release/$name.json.sig" ]; }
describe() { "$work/source/scripts/describe-release.sh" "$release" >"$work/described" && cp "$work/described" "$release/$name.json"; }
fresh() {
    rm -rf "${release:?}"; mkdir "$release"
    source_is 1.2.3
    for file in $name.tar.gz remoteanything-x86_64.rpm remoteanything-amd64.deb RemoteAnything-Setup.exe; do
        echo "$file" >"$release/$file"
        (cd "$release" && sha256sum "$file" >"$file.sha256")
    done
    echo install >"$release/install.sh"
    describe
}

fresh
check "a release is signed" 'sign ours && signed && grep -q "Version 1.2.3 is signed" "$work/out"'
check "with 64 bytes, and nothing else is written" '[ "$(wc -c <"$release/$name.json.sig")" = 64 ] && [ "$(ls "$release" | wc -l)" = 11 ]'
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
for file in $name.tar.gz remoteanything-x86_64.rpm remoteanything-amd64.deb RemoteAnything-Setup.exe install.sh; do
    fresh; echo other >"$release/$file"
    check "another $file is refused" '! sign ours && ! signed && grep -q "does not describe these files" "$work/out"'
done
fresh; echo more >"$release/more"
check "and a file that is not described" '! sign ours && ! signed'
fresh; rm "$release/remoteanything-amd64.deb" "$release/remoteanything-amd64.deb.sha256"
check "and one that is missing" '! sign ours && ! signed'
fresh; echo x | sha256sum >"$release/remoteanything-amd64.deb.sha256"
check "another sum beside a file too" '! sign ours && ! signed && grep -q "is for another file" "$work/out"'
fresh; source_is 1.2.4
check "and a release of another source" '! sign ours && ! signed'
fresh; source_is 1.2.3-rc1; describe
check "an odd version too" '! sign ours && ! signed'
fresh; echo >>"$release/$name.json"
check "and a description with more in it" '! sign ours && ! signed'
fresh; mv "$release/$name.json" "$work/gone"
check "and a release without one" '! sign ours && ! signed && grep -q "is missing" "$work/out"'
exit $failed
