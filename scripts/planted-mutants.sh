#!/bin/sh
# Planted-mutant check: each patch in mutants/planted/ breaks the code in one
# known way, and the named test must catch it (the test run fails, not the
# build). A mutant entry is `name:kind:argument`:
#   core:<test>   cargo test -p pow-core --test <test>
#   godot:<name>  cargo test -p pow-godot <name>  (a test-name filter)
#   bun:<file>    scripts/build-wasm.sh, then bun test <file>; needs the
#                 wasm-bindgen CLI and bun, and a failing test line (a build
#                 error is not a kill).
# Mutants are applied in a scratch git worktree of HEAD, so commit first; the
# scratch worktrees are removed on exit. Mutant builds use their own target
# directory so they never overwrite the main build artifacts.
#
# Prints `planted: <name> killed` per mutant and `planted: all killed` last.
set -eu
cd "$(dirname "$0")/.."
root=$(pwd)

if ! git diff --quiet HEAD -- crates Cargo.toml Cargo.lock vectors tiers wasm scripts; then
    echo "planted: tracked sources differ from HEAD; commit first (mutants are applied to HEAD)" >&2
    exit 2
fi

target=${NSO_POW_MUTANT_TARGET_DIR:-$HOME/.cache/nso-pow/mutant-target}
scratch=$(mktemp -d)
cleanup() {
    for wt in "$scratch"/wt-*; do
        [ -d "$wt" ] && git -C "$root" worktree remove --force "$wt" >/dev/null 2>&1
    done
    git -C "$root" worktree prune
    rm -rf "$scratch"
}
trap cleanup EXIT INT TERM

# name:kind:argument
mutants="
ignore_bits:core:verify_props
skip_binding:core:verify_props
accept_expired:core:verify_props
skip_mac:core:verify_props
version_as_malformed:core:vectors
allocate_in_verify:core:verify_alloc
duplicate_bits_constant:core:tiers
ignore_cancel:godot:cancel_set_during_a_batch
detach_on_drop:godot:dropping_a_worker_joins
wasm_flips_reject:bun:crates/pow-wasm/tests/vectors.test.ts
"

# Prints the output and returns the exit code of the named test.
run_test() {
    # $1 worktree, $2 kind, $3 argument
    case "$2" in
        core) (cd "$1" && CARGO_TARGET_DIR="$target" cargo test -p pow-core --test "$3" --locked 2>&1) ;;
        godot) (cd "$1" && CARGO_TARGET_DIR="$target" cargo test -p pow-godot --locked "$3" 2>&1) ;;
        bun)
            (cd "$1" && CARGO_TARGET_DIR="$target" sh scripts/build-wasm.sh 2>&1 || {
                echo "planted: build-wasm failed (could not compile)"
                exit 1
            }) || return 1
            (cd "$1" && bun test "$3" 2>&1)
            ;;
    esac
}

# Did the run fail because a test failed (not because nothing compiled)?
failed_a_test() {
    # $1 kind, $2 output
    case "$1" in
        bun) printf '%s\n' "$2" | grep -Eq '^ *[1-9][0-9]* fail' ;;
        *) printf '%s\n' "$2" | grep -q 'test result: FAILED' ;;
    esac
}

case $mutants in *:bun:*) need_bun=1 ;; *) need_bun=0 ;; esac
if [ "$need_bun" = 1 ]; then
    command -v bun >/dev/null && command -v wasm-bindgen >/dev/null || {
        echo "planted: the bun mutants need bun and the wasm-bindgen CLI" >&2
        exit 2
    }
fi

# Sanity: the unmutated tree passes every named test, so a failure below is the patch's doing.
git worktree add -q --detach "$scratch/wt-base" HEAD >/dev/null
for entry in $mutants; do
    kind=${entry#*:}
    kind=${kind%%:*}
    arg=${entry##*:}
    if ! out=$(run_test "$scratch/wt-base" "$kind" "$arg"); then
        echo "$out" | tail -20 >&2
        echo "planted: the unmutated tree fails $kind $arg" >&2
        exit 1
    fi
done

for entry in $mutants; do
    name=${entry%%:*}
    kind=${entry#*:}
    kind=${kind%%:*}
    arg=${entry##*:}
    patch="$root/mutants/planted/$name.patch"
    [ -f "$patch" ] || {
        echo "planted: missing $patch" >&2
        exit 1
    }
    wt="$scratch/wt-$name"
    git worktree add -q --detach "$wt" HEAD >/dev/null
    git -C "$wt" apply --check "$patch" || {
        echo "planted: $name does not apply to HEAD" >&2
        exit 1
    }
    git -C "$wt" apply "$patch"
    if out=$(run_test "$wt" "$kind" "$arg"); then
        echo "planted: $name SURVIVED ($arg passed)" >&2
        exit 1
    fi
    if printf '%s\n' "$out" | grep -q 'could not compile'; then
        echo "$out" | tail -20 >&2
        echo "planted: $name broke the build instead of a test" >&2
        exit 1
    fi
    failed_a_test "$kind" "$out" || {
        echo "$out" | tail -20 >&2
        echo "planted: $name did not fail a test" >&2
        exit 1
    }
    echo "planted: $name killed"
done
echo "planted: all killed"
