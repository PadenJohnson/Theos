#!/bin/bash
# Type-checks every host tool here for the computer it's run on: they take in each other's
# files and Theos's own (`#[path]`), so a change in one place can stop another from building,
# and a tool that isn't run for a while says nothing. Two minutes the first time, seconds after.
#   tools/checktools.sh
# (oldfirmware is code for a PC's start, which only builds for a PC: left out elsewhere.)
set -u
cd "$(dirname "$0")"
here=$(uname -m)
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/../target/checktools}
bad=0
for f in */Cargo.toml; do
    t=${f%/Cargo.toml}
    [ "$t" = oldfirmware ] && [ "$here" != x86_64 ] && continue
    if ! said=$(cd "$t" && cargo check --release --target "$here-unknown-linux-gnu" 2>&1); then
        echo "FAIL  $t"; grep -A4 '^error' <<<"$said" | head -20; bad=$((bad + 1))
    fi
done
[ "$bad" = 0 ] && echo "every host tool builds"
[ "$bad" = 0 ]
