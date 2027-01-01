#!/bin/bash
# The whole of `bravotest`, its groups side by side on this computer's cores: every check the
# one run makes, in a third of the time or less.
#   tools/bravotest/suite.sh [FOLDER]
# What each run says is kept in FOLDER (target/suite unless said), and the tally is said
# last, with every line that failed. (Groups that passed and have had nothing change are
# remembered as ever; BRAVOTEST_FRESH=1 makes them all again.)
set -u
cd "$(dirname "$0")"
tool=target/$(uname -m)-unknown-linux-gnu/release/bravotest
out=${1:-target/suite}; mkdir -p "$out"; rm -f "$out"/*.txt
all=$(grep -o 'seen::group(score, "[a-z0-9]*"' src/main.rs | sed 's/.*"\(.*\)"/\1/' | sort -u)
# The long ones first, each a run of its own; then the short ones together.
long="media fat settings extwrite ntfs bitlocker ext pdf discs listen pdfui"
short=$(for g in $all; do case " $long compiler " in *" $g "*) ;; *) echo "$g" ;; esac; done | paste -sd,)
n=$(nproc)
{
    echo "parts media"
    for k in $(seq 0 $((n - 1))); do echo "compiler values,lines,apps,quick $k/$n"; done
    echo "parts fat"; echo "language -"
    for one in words,declared tree,form,files; do echo "compiler $one 0/1"; done
    for g in $long; do case $g in media|fat) ;; *) echo "parts $g" ;; esac; done
    echo "parts $short"
} | xargs -P "$n" -L 1 bash -c '
    tool=$0 out=$1 what=$2; shift 2
    case $what in
        parts) name=parts-${1%%,*}; BRAVOTEST_GROUPS=$1 "$tool" parts > "$out/$name.txt" 2>&1 ;;
        language) name=language; "$tool" language > "$out/$name.txt" 2>&1 ;;
        compiler) name=compiler-${1%%,*}-${2%/*}; COMPILER_ONLY=$1 COMPILER_SHARD=$2 "$tool" compiler > "$out/$name.txt" 2>&1 ;;
    esac
    echo "exit=$?" >> "$out/$name.txt"' "$tool" "$out"
grep -H -A6 '^FAIL' "$out"/*.txt
grep -L '^exit=0' "$out"/*.txt | sed 's/^/ended badly: /'
bad=$(cat "$out"/*.txt | grep -c '^FAIL'); ended=$(grep -L '^exit=0' "$out"/*.txt | wc -l)
echo "$(cat "$out"/*.txt | grep -c '^ok \|^FAIL') checks in $(ls "$out"/*.txt | wc -l) runs, $bad failed"
[ "$bad" = 0 ] && [ "$ended" = 0 ]
