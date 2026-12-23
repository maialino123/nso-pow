#!/bin/sh
# Regenerates tiers/pow-v1-tiers.json from the Rust tier table. Deterministic.
#
# usage: sh scripts/gen-tiers.sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p tiers
cargo run -q -p pow-core --example gen-tiers --locked -- tiers/pow-v1-tiers.json
echo "tiers: $(shasum -a 256 tiers/pow-v1-tiers.json 2>/dev/null | cut -d' ' -f1 || sha256sum tiers/pow-v1-tiers.json | cut -d' ' -f1)"
