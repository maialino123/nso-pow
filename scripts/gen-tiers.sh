#!/bin/sh
# Regenerates tiers/pow-v1-tiers.json from the Rust tier table. Deterministic.
#
# usage: sh scripts/gen-tiers.sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p tiers
cargo run -q -p pow-core --example gen-tiers --locked -- tiers/pow-v1-tiers.json
if command -v shasum >/dev/null 2>&1; then
    digest=$(shasum -a 256 tiers/pow-v1-tiers.json)
else
    digest=$(sha256sum tiers/pow-v1-tiers.json)
fi
echo "tiers: ${digest%% *}"
