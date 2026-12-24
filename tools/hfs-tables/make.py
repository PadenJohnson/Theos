#!/usr/bin/env python3
"""Make src/parts/mac_tables.bravo: the two tables Theos needs to read HFS+ names as a Mac means
them.

  python3 tools/hfs-tables/make.py <case-fold-table.c> > src/parts/mac_tables.bravo

1. Apple's case-folding table (Technote 1150, "HFS Plus Volume Format", the gLowerCaseTable
   that FastUnicodeCompare uses to order names in a case-insensitive catalog). It's read
   from any C file that has it as a u16 array in Apple's layout (a 256-entry high-byte
   table, then 256-entry subtables). Only the entries that differ from the character itself
   are kept, as sorted pairs.
2. The pairs Unicode 3.2's NFC puts back together, for showing names (HFS+ stores them
   taken apart: an accent as a character of its own after its letter). Unicode 3.2's is the
   version macOS uses, and Python keeps it as unicodedata.ucd_3_2_0. Hangul syllables are put
   together by formula in `mac.bravo`, so they're left out here.

(Until 22 December 2026 this also made the table for taking names apart, which writing to
Mac drives needed; Theos only reads them now.)
"""
import re
import sys
import unicodedata

src = open(sys.argv[1]).read()
body = src[src.index("case_fold_table[] = {"):]
body = body[:body.index("};")]
body = re.sub(r"/\*.*?\*/", "", body, flags=re.S)
body = re.sub(r"//[^\n]*", "", body)
nums = [int(x, 16) for x in re.findall(r"0x[0-9A-Fa-f]{4}", body)]
assert len(nums) % 256 == 0, len(nums)


def fold(c):
    t = nums[c >> 8]
    return nums[t + (c & 0xFF)] if t else c


pairs = [(c, fold(c)) for c in range(0x10000) if fold(c) != c]
ucd = unicodedata.ucd_3_2_0
# Pairs a decomposed name is put back together from (for showing names): each canonical
# two-character decomposition that Unicode 3.2's NFC really composes.
comp = []
for c in range(0xC0, 0x10000):
    if 0xAC00 <= c <= 0xD7A3 or 0xD800 <= c <= 0xDFFF:
        continue
    d = ucd.decomposition(chr(c))
    if not d or d.startswith("<"):
        continue
    parts = [int(x, 16) for x in d.split()]
    if len(parts) == 2 and all(p < 0x10000 for p in parts) and ucd.normalize("NFC", chr(parts[0]) + chr(parts[1])) == chr(c):
        comp.append((parts[0], parts[1], c))
comp.sort()

out = []
out.append("-- Tables for reading HFS+ names (made by tools/hfs-tables/make.py; don't edit). A file of")
out.append("-- `mac.bravo`'s.")
out.append("")
out.append("-- Apple's case-folding table from Technote 1150: the characters it changes, and what each")
out.append("-- compares as (0: it's passed over).")
out.append("let all_folds: table of whole to whole = [")
for i in range(0, len(pairs), 8):
    out.append("    " + " ".join("%d: %d," % p for p in pairs[i:i + 8]))
out.append("]")
out.append("")
out.append("-- The pairs Unicode 3.2 puts back together (the first, times 65536, and the second) and")
out.append("-- the two as one, for showing names a Mac stores taken apart.")
out.append("let all_pairs: table of whole to whole = [")
for i in range(0, len(comp), 6):
    out.append("    " + " ".join("%d: %d," % (a * 65536 + b, c) for a, b, c in comp[i:i + 6]))
out.append("]")
print("\n".join(out))
sys.stderr.write("%d folds, %d pairs put together\n" % (len(pairs), len(comp)))
