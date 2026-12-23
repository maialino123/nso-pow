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
if printf '%s\n' "$solver_tree" | grep -Eq 'verifier|subtle'; then
    fail "pow-solver links the verifier (or subtle)"
fi
edge_tree=$(cargo tree -p pow-core -F verifier -e normal,features --locked)
if printf '%s\n' "$edge_tree" | grep -q 'pow-solver'; then
    fail "pow-core with the verifier depends on pow-solver"
fi
# END role-split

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
unsafe_hits=$(grep -rnE '(^|[^[:alnum:]_"/])unsafe[[:space:]]*(fn|impl|trait|extern|\{)' crates fuzz/fuzz_targets --include='*.rs' |
    grep -vE '^crates/pow-core/tests/verify_alloc\.rs:' |
    grep -vE '^crates/pow-godot/src/lib\.rs:[0-9]+:unsafe impl ExtensionLibrary for ' || true)
[ -z "$unsafe_hits" ] || fail "unsafe code outside the documented exceptions:
$unsafe_hits"
# Only the counting-allocator test and the two binding crates may mention the
# unsafe_code lint at all (to allow it); every other crate root forbids it.
allow_hits=$(grep -rln 'unsafe_code' crates fuzz/fuzz_targets --include='*.rs' |
    grep -vE '^crates/[^/]+/src/(lib|main)\.rs$' |
    grep -vE '^crates/pow-core/tests/verify_alloc\.rs$' |
    grep -vE '^crates/(pow-godot|pow-wasm)/' || true)
[ -z "$allow_hits" ] || fail "unsafe_code is mentioned outside the documented exceptions:
$allow_hits"
for root in crates/*/src/lib.rs crates/*/src/main.rs; do
    [ -f "$root" ] || continue
    case "$root" in
        crates/pow-godot/* | crates/pow-wasm/*) continue ;;
    esac
    grep -q '^#!\[forbid(unsafe_code)\]' "$root" || fail "$root lacks #![forbid(unsafe_code)]"
done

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

echo "check: OK"
