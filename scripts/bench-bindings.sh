#!/bin/sh
# Benches for the bindings, one JSON document on stdout: native verify and solve
# (pow-bench run), the same verify and solve through the WASM artifact under Bun,
# and the solve rate and the free-while-solving wait through the Godot
# extension. The host-load sample (`pow-bench load`) is taken before and after.
#
# Needs: sh scripts/build-wasm.sh done, bun, a Godot binary (GODOT_BIN).
# usage: NSO_POW_HOST_ID=<label> sh scripts/bench-bindings.sh > bench/bindings/<label>.json
set -eu
cd "$(dirname "$0")/.."

godot=${GODOT_BIN:-/opt/homebrew/bin/godot}
project=crates/pow-godot/godot-test
target_dir=${CARGO_TARGET_DIR:-target}

cargo build -p pow-bench --release --locked >&2
sh scripts/build-godot-ext.sh >&2
bench="$target_dir/release/pow-bench"

load_before=$("$bench" load)
native=$("$bench" run)
wasm=$(bun crates/pow-wasm/tests/bench.ts)

# Seeded extension list: the first `--import` of a cold project exits 134 when an
# extension registers a class (godotengine/godot#111048); see run-godot-test.sh.
rm -rf "$project/.godot"
mkdir -p "$project/.godot"
printf 'res://pow_godot.gdextension\n' >"$project/.godot/extension_list.cfg"
"$godot" --headless --path "$project" --import >/dev/null 2>&1
godot_log=$(mktemp)
trap 'rm -f "$godot_log"' EXIT INT TERM
"$godot" --headless --path "$project" --script res://bench_solve.gd >"$godot_log" 2>&1
godot_out=$(sed -n 's/^POW_GODOT_BENCH //p' "$godot_log")
[ -n "$godot_out" ] || { cat "$godot_log" >&2; echo "bench-bindings: no Godot bench output" >&2; exit 1; }
load_after=$("$bench" load)

commit=$(git rev-parse HEAD)
jq -n --argjson native "$native" --argjson wasm "$wasm" --argjson godot "$godot_out" \
    --argjson before "$load_before" --argjson after "$load_after" --arg commit "$commit" \
    --arg godot_version "$("$godot" --version)" '{
        commit: $commit,
        commands: {
            native: "pow-bench run (release)",
            wasm: "bun crates/pow-wasm/tests/bench.ts (after scripts/build-wasm.sh)",
            godot: "godot --headless --path crates/pow-godot/godot-test --script res://bench_solve.gd (release extension)"
        },
        godot_version: $godot_version,
        host_load_before: $before,
        host_load_after: $after,
        native: $native,
        wasm: $wasm,
        godot: $godot
    }'
