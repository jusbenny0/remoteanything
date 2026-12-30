#!/bin/sh
# Prints the description of a release: the version, and the sums of all files in
# DIRECTORY. scripts/sign-release.sh signs it, the agent and people check it.
#
#   scripts/describe-release.sh DIRECTORY
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
name=remoteanything-x86_64-linux files=
cd "$1"
sum() { sha256sum <"$1" | cut -c 1-64; }
for file in *; do
    case $file in
        "$name.json" | "$name.json.sig" | *.sha256) continue ;;
        *[!A-Za-z0-9._-]*) echo "describe-release.sh: $file has an odd name" >&2; exit 1 ;;
    esac
    files="$files${files:+, }\"$file\": \"$(sum "$file")\""
done
# The agent reads the first three, see crates/daemon/src/update.rs.
printf '{"version": "%s", "sha256": "%s", "setup": %s, "files": {%s}}\n' \
    "$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)" "$(sum "$name.tar.gz")" \
    "$(sed -n 's/^level=//p' "$root/packaging/remoteanything-setup")" "$files"
