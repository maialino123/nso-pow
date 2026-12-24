#!/bin/sh
# The nso-pow gate. Run it before every upload: sh scripts/check.sh
# Prints `check: OK` last, only when every step passed.
set -eu
cd "$(dirname "$0")/.."

fail() {
    echo "check: FAILED: $*" >&2
    exit 1
}

step() {
    echo "check: $*"
}

sha256_of() {
    if command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | cut -d' ' -f1
    else
        sha256sum "$1" | cut -d' ' -f1
    fi
}

step fmt
cargo fmt --all --check

step clippy
cargo clippy --workspace --all-targets --locked -- -D warnings

# BEGIN role-split
step clippy-without-verifier
cargo clippy -p pow-core --no-default-features --locked -- -D warnings

step solver-build
cargo build -p pow-solver --locked

step role-split
# `cargo test --workspace` unifies features, so the no-verifier configuration
# would never compile by accident; these checks make the role split a fact.
solver_tree=$(cargo tree -p pow-solver -e normal,features --locked)
if printf '%s\n' "$solver_tree" | grep -Eq 'verifier|subtle|zeroize'; then
    fail "pow-solver links the verifier (or subtle, zeroize)"
fi
edge_tree=$(cargo tree -p pow-core -F verifier -e normal,features --locked)
if printf '%s\n' "$edge_tree" | grep -q 'pow-solver'; then
    fail "pow-core with the verifier depends on pow-solver"
fi
# The Godot client links the solver, never the verifier.
godot_tree=$(cargo tree -p pow-godot -e normal,features --locked)
if printf '%s\n' "$godot_tree" | grep -Eq 'verifier|subtle|zeroize'; then
    fail "pow-godot links the verifier (or subtle, zeroize)"
fi
# The WASM artifact carries both roles by contract (pow-v1 section 9).
wasm_tree=$(cargo tree -p pow-wasm -e normal,features --locked)
printf '%s\n' "$wasm_tree" | grep -q 'pow-solver' || fail "pow-wasm does not link the solver"
printf '%s\n' "$wasm_tree" | grep -q 'verifier' || fail "pow-wasm does not link the verifier"
# END role-split

step key-slot
# A key leaves its ring slot by assignment, which drops it in place. Moving it
# out (`take`, `take_if`, `replace`, `swap`, or a `mem` / `ptr` helper, called
# or imported) leaves the bytes in the slot, and no safe test can see that, so
# those forms are refused in production code. This is a backstop for the common
# forms, not a proof: a reviewer still reads every change to `keys.rs`.
slot_hits=$(awk '/^[[:space:]]*#\[cfg\(test\)\]/ { exit } /^[[:space:]]*\/\// { next } /\.(take|take_if|replace|swap)\(|Option::(take|take_if|replace)|(mem|ptr)::(take|replace|swap|read|\{|\*)/ { print FILENAME ":" FNR ": " $0 }' crates/pow-core/src/keys.rs)
[ -z "$slot_hits" ] || fail "a key is moved out of its slot instead of dropped in place:
$slot_hits"

step test
cargo test --workspace --locked

step deny
cargo deny check

step loc-cap
sh scripts/loc-cap.sh

step unsafe
# Unsafe code is allowed only where the repository standard names it: the
# counting-allocator test target (scanned, then excluded by the filter below) and, from the
# bindings crates on, the single `unsafe impl ExtensionLibrary` line in the root
# file of pow-godot. Code that wasm-bindgen generates is macro output, so it
# appears in no source file and needs no exemption here; the crate-root rule
# below is where pow-wasm is excepted.
unsafe_hits=$(grep -rnE '(^|[^[:alnum:]_"/])unsafe[[:space:]]*(fn|impl|trait|extern|\{|\()' crates fuzz/fuzz_targets --include='*.rs' |
    grep -vE '^crates/pow-core/tests/verify_alloc\.rs:' |
    grep -vE '^crates/pow-godot/src/lib\.rs:[0-9]+:unsafe impl ExtensionLibrary for ' || true)
[ -z "$unsafe_hits" ] || fail "unsafe code outside the documented exceptions:
$unsafe_hits"
# Only the counting-allocator test and the pow-godot crate root may mention the
# unsafe_code lint at all (to allow it); every other crate root forbids it.
allow_hits=$(grep -rln 'unsafe_code' crates fuzz/fuzz_targets --include='*.rs' |
    grep -vE '^crates/[^/]+/src/(lib|main)\.rs$' |
    grep -vE '^crates/pow-core/tests/verify_alloc\.rs$' || true)
[ -z "$allow_hits" ] || fail "unsafe_code is mentioned outside the documented exceptions:
$allow_hits"
for root in crates/*/src/lib.rs crates/*/src/main.rs; do
    [ -f "$root" ] || continue
    case "$root" in
        crates/pow-godot/*) continue ;;
    esac
    grep -q '^#!\[forbid(unsafe_code)\]' "$root" || fail "$root lacks #![forbid(unsafe_code)]"
done
# pow-godot: exactly one `unsafe impl ExtensionLibrary`, and exactly two in-code
# allows (the crate-root unsafe_code allow and the node module's lint allow).
[ "$(grep -c '^unsafe impl ExtensionLibrary for ' crates/pow-godot/src/lib.rs)" = 1 ] ||
    fail "crates/pow-godot/src/lib.rs must hold exactly one unsafe impl ExtensionLibrary"
godot_allows=$(grep -rnE '(allow|expect)\(' crates/pow-godot/src | grep -E '#!?\[|cfg_attr' | sed -E 's/:[0-9]+:/: /')
expected_allows='crates/pow-godot/src/lib.rs: #![allow(unsafe_code)]
crates/pow-godot/src/node.rs: #![allow(clippy::needless_pass_by_value)]'
[ "$(printf '%s\n' "$godot_allows" | sort)" = "$(printf '%s\n' "$expected_allows" | sort)" ] ||
    fail "pow-godot has an in-code allow outside the two named exceptions:
$godot_allows"

step threads
# No thread, atomic or clock in the library crates; pow-godot's worker is the
# one place (it is the Godot client's background solver).
thread_hits=$(grep -rnE 'std::thread|std::sync::atomic|Atomic[A-Z][a-z0-9]+|std::time|Instant|SystemTime|thread::spawn' \
    crates/pow-core/src crates/pow-solver/src crates/pow-wasm/src --include='*.rs' || true)
[ -z "$thread_hits" ] || fail "thread, atomic or clock use outside pow-godot:
$thread_hits"

step tier-literals
# A tier or cap `bits` value is defined in tiers.rs alone (and only read elsewhere).
tier_hits=$(grep -rniE '(tier[12]?|cap|d0)[a-z_0-9]*bits[a-z_0-9]*[[:space:]]*(:[^=]*)?=[[:space:]]*[0-9]' crates fuzz/fuzz_targets \
    --include='*.rs' | grep -vE '^crates/pow-core/src/tiers\.rs:' | grep -vE '^[^:]*/(tests|examples|benches)/' || true)
[ -z "$tier_hits" ] || fail "a tier bits value is assigned outside tiers.rs:
$tier_hits"

step fuzz-crate
# The fuzz targets must keep compiling against the public API (they are only run
# by hand, so nothing else would notice). `cargo check` needs no sanitizer.
cargo check --manifest-path fuzz/Cargo.toml --locked

step vectors-pin
pin=vectors/pow-v1-vectors.json.sha256
[ "$(wc -c <"$pin" | tr -d ' ')" = 65 ] || fail "$pin must be 64 hex characters and a newline (65 bytes)"
LC_ALL=C grep -Eq '^[0-9a-f]{64}$' "$pin" || fail "$pin must be lowercase hex"
[ "$(sha256_of vectors/pow-v1-vectors.json)" = "$(cut -c1-64 "$pin")" ] ||
    fail "vectors/pow-v1-vectors.json does not match its pin"

# BEGIN determinism
step vectors-determinism
regenerated=$(mktemp)
cargo run -q -p pow-solver --example gen-vectors --locked -- "$regenerated"
if ! cmp -s "$regenerated" vectors/pow-v1-vectors.json; then
    rm -f "$regenerated"
    fail "regenerating the vectors gives different bytes (run sh scripts/gen-vectors.sh)"
fi
rm -f "$regenerated"
# END determinism

step tiers-determinism
regenerated=$(mktemp)
cargo run -q -p pow-core --example gen-tiers --locked -- "$regenerated"
if ! cmp -s "$regenerated" tiers/pow-v1-tiers.json; then
    rm -f "$regenerated"
    fail "regenerating the tier table gives different bytes (run sh scripts/gen-tiers.sh)"
fi
rm -f "$regenerated"

step glue-pin
glue_pin=wasm/pow_wasm.js.sha256
[ "$(wc -c <"$glue_pin" | tr -d ' ')" = 65 ] || fail "$glue_pin must be 64 hex characters and a newline (65 bytes)"
LC_ALL=C grep -Eq '^[0-9a-f]{64}$' "$glue_pin" || fail "$glue_pin must be lowercase hex"

echo "check: OK"
