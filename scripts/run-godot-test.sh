#!/bin/sh
# Headless Godot test of the extension: builds it (release), then runs
# crates/pow-godot/godot-test/run_vectors.gd. Exit 0 and a last line starting
# `POW_GODOT: PASS` mean the pinned vectors and the node's lifecycle rules hold.
#
# GODOT_BIN picks the Godot binary (default /opt/homebrew/bin/godot).
#
# Workaround, not a feature: the first `--import` of a project that has no
# `.godot/` directory exits 134 (signal 11 at editor shutdown) whenever an
# extension registers a class: godotengine/godot#111048, #111645, fix PR
# #123658 not merged. The crash happens after the extension list is written, and
# with the list already present the extension loads at start and the import
# exits 0, so the list is seeded before the import. An import that still exits
# non-zero fails this script; it is never retried.
#
# usage: sh scripts/run-godot-test.sh
set -eu
cd "$(dirname "$0")/.."

godot=${GODOT_BIN:-/opt/homebrew/bin/godot}
project=crates/pow-godot/godot-test

# SKIP_BUILD=1 tests a library already placed in the project (the release workflow's universal macOS dylib).
[ "${SKIP_BUILD:-0}" = 1 ] || sh scripts/build-godot-ext.sh >/dev/null

rm -rf "$project/.godot"
mkdir -p "$project/.godot"
printf 'res://pow_godot.gdextension\n' >"$project/.godot/extension_list.cfg"

log=$(mktemp)
trap 'rm -f "$log"' EXIT INT TERM
"$godot" --headless --path "$project" --import >"$log" 2>&1 || {
    cat "$log" >&2
    echo "POW_GODOT: FAIL import exited non-zero" >&2
    exit 1
}
grep -q 'Initialize godot-rust' "$log" || {
    cat "$log" >&2
    echo "POW_GODOT: FAIL the extension was not loaded by the import" >&2
    exit 1
}

status=0
"$godot" --headless --path "$project" --script res://run_vectors.gd >"$log" 2>&1 || status=$?
cat "$log"
[ "$status" = 0 ] || { echo "POW_GODOT: FAIL godot exited with status $status" >&2; exit 1; }
tail -n 1 "$log" | grep -q '^POW_GODOT: PASS' || { echo "POW_GODOT: FAIL no PASS line" >&2; exit 1; }
! grep -Eq '^(ERROR|SCRIPT ERROR|USER ERROR)|POW_GODOT: FAIL|handle_crash' "$log" || {
    echo "POW_GODOT: FAIL the log holds an engine error" >&2
    exit 1
}
