#!/bin/sh
# Planted-mutant check: each patch in mutants/planted/ breaks pow-core in one
# known way, and the named test must catch it (the test run fails, not the
# build). Mutants are applied in a scratch git worktree of HEAD, so commit first;
# the scratch worktrees are removed on exit. Mutant builds use their own target
# directory so they never overwrite the main build artifacts.
#
# Prints `planted: <name> killed` per mutant and `planted: all killed` last.
set -eu
cd "$(dirname "$0")/.."
root=$(pwd)

if ! git diff --quiet HEAD -- crates Cargo.toml Cargo.lock vectors; then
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

# name:test that must fail
mutants="
ignore_bits:verify_props
skip_binding:verify_props
accept_expired:verify_props
skip_mac:verify_props
version_as_malformed:vectors
allocate_in_verify:verify_alloc
"

run_test() {
    # $1 worktree, $2 test name; prints the output, returns the test exit code
    (cd "$1" && CARGO_TARGET_DIR="$target" cargo test -p pow-core --test "$2" --locked 2>&1)
}

# Sanity: the unmutated tree passes all three tests, so a failure below is the patch's doing.
git worktree add -q --detach "$scratch/wt-base" HEAD >/dev/null
for t in verify_props vectors verify_alloc; do
    if ! out=$(run_test "$scratch/wt-base" "$t"); then
        echo "$out" | tail -20 >&2
        echo "planted: the unmutated tree fails $t" >&2
        exit 1
    fi
done

for entry in $mutants; do
    name=${entry%%:*}
    test=${entry##*:}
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
    if out=$(run_test "$wt" "$test"); then
        echo "planted: $name SURVIVED ($test passed)" >&2
        exit 1
    fi
    if printf '%s\n' "$out" | grep -q 'could not compile'; then
        echo "$out" | tail -20 >&2
        echo "planted: $name broke the build instead of a test" >&2
        exit 1
    fi
    printf '%s\n' "$out" | grep -q 'test result: FAILED' || {
        echo "$out" | tail -20 >&2
        echo "planted: $name did not fail a test" >&2
        exit 1
    }
    echo "planted: $name killed"
done
echo "planted: all killed"
