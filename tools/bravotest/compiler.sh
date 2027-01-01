#!/bin/bash
# The compiler in Bravo held to the one in Rust (`bravotest compiler`), in runs side by side
# on this computer's cores: the same checks of the same programs, in a quarter of the time.
#   tools/bravotest/compiler.sh [PIECES]
# PIECES: values,lines,apps,quick (split into a shard for each core) and words, tree, form,
# declared, files (a run each); all of them unless said. What's set for a run
# (COMPILER_FEWER, COMPILER_QUICK, BRAVO_PARTS, ...) is every run's. Says each check's line
# (a sharded one's once a shard, with that shard's numbers) and the tally last.
set -u
cd "$(dirname "$0")"
tool=${BRAVOTEST:-target/$(uname -m)-unknown-linux-gnu/release/bravotest}
pieces=${1:-words,tree,form,declared,files,values,lines,apps,quick}
n=$(nproc); out=$(mktemp -d); jobs=()
big=$(echo "$pieces" | tr , '\n' | grep -xE 'values|lines|apps|quick' | paste -sd,)
if [ -n "$big" ]; then for k in $(seq 0 $((n - 1))); do jobs+=("$big $k/$n"); done; fi
for one in $(echo "$pieces" | tr , ' '); do case $one in values|lines|apps|quick) ;; *) jobs+=("$one 0/1") ;; esac; done
printf '%s\n' "${jobs[@]}" | xargs -P "$n" -L 1 bash -c 'COMPILER_ONLY=$2 COMPILER_SHARD=$3 "$0" compiler > "$1/${2//,/-}-${3%/*}.txt" 2>&1; echo "exit=$?" >> "$1/${2//,/-}-${3%/*}.txt"' "$tool" "$out"
grep -hv '^ok    parts\|^exit=' "$out"/*.txt
bad=$(cat "$out"/*.txt | grep -c '^FAIL'); ended=$(cat "$out"/*.txt | grep -c '^exit=0')
echo "$(cat "$out"/*.txt | grep -c '^ok \|^FAIL') checks in ${#jobs[@]} runs, $bad failed"
rm -r "$out"
[ "$bad" = 0 ] && [ "$ended" = "${#jobs[@]}" ]
