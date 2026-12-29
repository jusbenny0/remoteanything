#!/bin/sh
# Regenerates the JSON Schema of the wire protocol. With --check, only compares.
set -eu
cd "$(dirname "$0")/.."
new=$(cargo run --quiet -p remoteanything-protocol --features schema --example schema)
if [ "${1:-}" = --check ]; then
    printf '%s\n' "$new" | diff -u docs/protocol.schema.json -
else
    printf '%s\n' "$new" >docs/protocol.schema.json
fi
