#!/bin/sh
# Builds the WASM artifact: pow-wasm for wasm32-unknown-unknown, then
# wasm-bindgen (`--target web`: the `.wasm` is handed to `initSync` as bytes, so
# a compiled binary can embed it and no path is resolved at run time).
#
# Output: dist/pow-wasm/{pow_wasm_bg.wasm,pow_wasm.js,*.d.ts,SHA256SUMS}.
# Fails when the wasm-bindgen CLI differs from the crate version or when the
# generated glue differs from the committed pin wasm/pow_wasm.js.sha256.
# `--update-glue-pin` rewrites the pin (a reviewed change).
#
# usage: sh scripts/build-wasm.sh [--update-glue-pin]
set -eu
cd "$(dirname "$0")/.."

sha256_of() {
    if command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | cut -d' ' -f1
    else
        sha256sum "$1" | cut -d' ' -f1
    fi
}

crate_version=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/[^0-9.]/, "", $0); print; exit }' Cargo.lock)
cli_version=$(wasm-bindgen --version | cut -d' ' -f2)
[ -n "$crate_version" ] && [ "$crate_version" = "$cli_version" ] || {
    echo "build-wasm: wasm-bindgen CLI $cli_version does not match the crate $crate_version" >&2
    echo "build-wasm: cargo install wasm-bindgen-cli --version $crate_version --locked" >&2
    exit 1
}

target_dir=${CARGO_TARGET_DIR:-target}
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}
# Encoded flags (separated by 0x1f), so a path with a space cannot split a flag.
sep=$(printf '\037')
CARGO_PROFILE_RELEASE_DEBUG=false \
    CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$PWD=/src${sep}--remap-path-prefix=$cargo_home=/cargo${sep}--remap-path-prefix=$rustup_home=/rustup" \
    cargo build -p pow-wasm --target wasm32-unknown-unknown --release --locked

out=dist/pow-wasm
rm -rf "$out"
wasm-bindgen --target web --out-dir "$out" --out-name pow_wasm \
    --remove-name-section --remove-producers-section \
    "$target_dir/wasm32-unknown-unknown/release/pow_wasm.wasm"

glue=$(sha256_of "$out/pow_wasm.js")
pin=wasm/pow_wasm.js.sha256
if [ "${1:-}" = "--update-glue-pin" ]; then
    mkdir -p wasm
    printf '%s\n' "$glue" >"$pin"
fi
[ "$(cat "$pin")" = "$glue" ] || {
    echo "build-wasm: the generated glue ($glue) differs from $pin; review it and run --update-glue-pin" >&2
    exit 1
}

(
    cd "$out"
    for file in pow_wasm_bg.wasm pow_wasm.js pow_wasm.d.ts pow_wasm_bg.wasm.d.ts; do
        printf '%s  %s\n' "$(sha256_of "$file")" "$file"
    done >SHA256SUMS
)
cat "$out/SHA256SUMS"
echo "build-wasm: OK"
