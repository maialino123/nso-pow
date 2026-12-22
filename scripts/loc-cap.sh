#!/bin/sh
# Production-line cap: no crates/**/src/**/*.rs file may exceed 400 production
# lines.
#
# Counting rule: the lines of a file before its first `#[cfg(test)]` line,
# ignoring blank lines and lines whose first non-blank characters are `//`
# (comments and doc comments). Everything from `#[cfg(test)]` to the end of the
# file is test code and is not counted. A file named `tests.rs` holds only test
# code (it is pulled in by a `#[cfg(test)] mod tests;`) and is skipped.
set -eu
cd "$(dirname "$0")/.."

CAP=400
status=0
for file in $(find crates -path '*/src/*' -name '*.rs' ! -name tests.rs | sort); do
    count=$(awk '
        /^[[:space:]]*#\[cfg\(test\)\]/ { exit }
        /^[[:space:]]*$/ { next }
        /^[[:space:]]*\/\// { next }
        { n++ }
        END { print n + 0 }
    ' "$file")
    if [ "$count" -gt "$CAP" ]; then
        echo "loc-cap: $file has $count production lines (cap $CAP)" >&2
        status=1
    fi
done
exit "$status"
