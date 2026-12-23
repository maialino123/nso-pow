#!/bin/sh
# Builds the pow-godot extension (release profile only: the profile shipped, and
# the one the headless test loads) and copies it, with the .gdextension file,
# into crates/pow-godot/godot-test/ (or into $2 when given).
#
# usage: sh scripts/build-godot-ext.sh [rust-target] [out-dir]
#   rust-target  default: the host target. Cross targets need their toolchain
#                (the release workflow sets the Android linkers).
set -eu
cd "$(dirname "$0")/.."

target=${1:-}
out=${2:-crates/pow-godot/godot-test}
target_dir=${CARGO_TARGET_DIR:-target}
# Shipped libraries carry no debug info (the exported init symbol stays).
export CARGO_PROFILE_RELEASE_DEBUG=false CARGO_PROFILE_RELEASE_STRIP=debuginfo

if [ -n "$target" ]; then
    cargo build -p pow-godot --release --locked --target "$target"
    built="$target_dir/$target/release"
else
    target=$(rustc -vV | sed -n 's/^host: //p')
    cargo build -p pow-godot --release --locked
    built="$target_dir/release"
fi

# Canonical file names (the .gdextension file lists exactly these).
case "$target" in
    *-apple-darwin) src=libpow_godot.dylib dst=libpow_godot.macos.dylib ;;
    x86_64-unknown-linux-gnu) src=libpow_godot.so dst=libpow_godot.linux.x86_64.so ;;
    x86_64-pc-windows-msvc) src=pow_godot.dll dst=pow_godot.windows.x86_64.dll ;;
    aarch64-linux-android) src=libpow_godot.so dst=libpow_godot.android.arm64.so ;;
    x86_64-linux-android) src=libpow_godot.so dst=libpow_godot.android.x86_64.so ;;
    *) echo "build-godot-ext: no canonical name for target $target" >&2; exit 1 ;;
esac

mkdir -p "$out/bin"
cp "$built/$src" "$out/bin/$dst"
cp crates/pow-godot/pow_godot.gdextension "$out/pow_godot.gdextension"
echo "build-godot-ext: $out/bin/$dst"
echo "build-godot-ext: OK"
