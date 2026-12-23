#!/bin/sh
# Runs every fuzz target for N seconds (default 60) without touching the
# worktree: new inputs go to an empty scratch directory, the committed corpus is
# read-only input, and build output goes to a cache directory. Afterwards the
# fuzz lockfile and fuzz/ tree must be unchanged.
#
# usage: sh scripts/fuzz.sh [seconds]
set -eu
cd "$(dirname "$0")/.."

seconds=${1:-60}
target_dir=${NSO_POW_FUZZ_TARGET_DIR:-$HOME/.cache/nso-pow/fuzz-target}
for target in decode_challenge decode_solution verify_any; do
    scratch=$(mktemp -d)
    echo "fuzz: $target for ${seconds}s"
    cargo +nightly fuzz run "$target" --target-dir "$target_dir" "$scratch" "fuzz/corpus/$target" -- "-max_total_time=$seconds"
    rm -rf "$scratch"
done
git diff --exit-code fuzz/Cargo.lock
[ -z "$(git status --porcelain fuzz)" ] || {
    echo "fuzz: the fuzz tree changed" >&2
    exit 1
}
echo "fuzz: OK"
