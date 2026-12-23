#!/bin/sh
# Verify regression gate: runs the criterion verify benches and fails when any
# `verify/*` median is 10 % or more slower than the committed baseline of the
# SAME named host (bench/baseline/<host>.json).
#
# usage: NSO_POW_HOST_ID=<owner-neutral label> sh scripts/bench-gate.sh [--update]
#
# --update writes the baseline for this host. The gate is not part of
# scripts/check.sh: it is noisy on a shared machine and needs a baseline taken on
# the same host. Record the host-load sample (ak host status) next to any number
# quoted from it.
set -eu
cd "$(dirname "$0")/.."

[ -n "${NSO_POW_HOST_ID:-}" ] || {
    echo "bench-gate: set NSO_POW_HOST_ID to an owner-neutral host label (for example m1max-dev-1)" >&2
    exit 2
}
host=$(cargo run -q --release -p pow-bench --locked -- host-id)
baseline="bench/baseline/$host.json"
target=${CARGO_TARGET_DIR:-target}

load_before=$(mktemp)
trap 'rm -f "$load_before"' EXIT
cargo run -q --release -p pow-bench --locked -- load >"$load_before"
cargo bench -p pow-core --bench verify --locked -- --noplot >/dev/null
if [ "${1:-}" = "--update" ]; then
    mkdir -p bench/baseline
    cargo run -q --release -p pow-bench --locked -- baseline "$target/criterion" "$load_before" >"$baseline"
    echo "bench-gate: wrote $baseline"
    exit 0
fi
[ -f "$baseline" ] || {
    echo "bench-gate: no baseline for host '$host'; run: NSO_POW_HOST_ID=$host sh scripts/bench-gate.sh --update" >&2
    exit 2
}
cargo run -q --release -p pow-bench --locked -- gate "$baseline" "$target/criterion" "$load_before" 10
