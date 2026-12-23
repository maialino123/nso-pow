#!/bin/sh
# Regenerates vectors/pow-v1-vectors.json and its pin, and (with --corpus) the
# fuzz seed corpora. The generator is deterministic: running it twice gives the
# same bytes.
#
# usage: sh scripts/gen-vectors.sh [--corpus]
set -eu
cd "$(dirname "$0")/.."

sha256_of() {
    if command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | cut -d' ' -f1
    else
        sha256sum "$1" | cut -d' ' -f1
    fi
}

out=vectors/pow-v1-vectors.json
if [ "${1:-}" = "--corpus" ]; then
    cargo run -q -p pow-solver --example gen-vectors --locked -- "$out" --corpus fuzz/corpus
else
    cargo run -q -p pow-solver --example gen-vectors --locked -- "$out"
fi
sha256_of "$out" >"$out.sha256"
echo "vectors: $(cat "$out.sha256")"
