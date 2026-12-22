#!/usr/bin/env python3
"""Who takes memory, from a profiler's samples.

Taking memory and giving it back is a large share of what a part's work costs (each text,
list and record it makes, and each value made again as Rust's own). Linux's `perf`,
recording who called whom, says where the processor was; this keeps the samples that lie in
taking memory or giving it back, and puts each to the first caller that isn't memory's own
code or Rust's collections, with the caller above that (to tell apart the callers of a
helper they share).

    perf record --user-callchains --call-graph fp -o /tmp/perf.data -e cpu-clock:u TOOL ARGUMENTS
    tools/bravotest/takers.py /tmp/perf.data [how many lines] [only samples with this among their callers]

`PERF` names the perf to run if it isn't `perf`. (A recording made this way is for this
script: `perfmap.py` wants one made without call chains.)
"""
import subprocess, sys, os, collections, re
perf = os.environ.get('PERF', 'perf')
out = subprocess.run([perf, 'script', '-i', sys.argv[1], '-F', 'ip,sym'], capture_output=True, text=True).stdout
n = int(sys.argv[2]) if len(sys.argv) > 2 else 25
inside = re.compile(r'^(malloc|cfree|free|realloc|calloc|_int_|__libc_|__rustc::__rust_|__rust_|__rdl_|<alloc::|alloc::|core::ptr::drop_glue|core::ptr::drop_in_place|<core::|core::|\[unknown\]|0x[0-9a-f]+$|__GI_|<bravotest::Counting)')
blocks = [b for b in out.split('\n\n') if b.strip()]
# (Only the samples whose chain of callers has this in it, if a third argument says so.)
if len(sys.argv) > 3:
    blocks = [b for b in blocks if sys.argv[3] in b]
total = len(blocks)
mem = 0
sites = collections.Counter()
kinds = collections.Counter()
for b in blocks:
    frames = []
    for line in b.strip().split('\n'):
        parts = line.strip().split(None, 1)
        frames.append(parts[1] if len(parts) > 1 else parts[0])
    leaf = frames[0]
    # (In the allocator: the leaf is malloc's or free's own, or unnamed code they call.)
    chain = ' | '.join(frames[:4])
    if not any(f.startswith(('malloc', 'cfree', 'realloc', '__rustc::__rust_alloc', '__rustc::__rust_dealloc', '__rustc::__rust_realloc')) for f in frames[:4]):
        continue
    mem += 1
    kind = 'given back' if any(f.startswith(('cfree', '__rustc::__rust_dealloc')) for f in frames[:4]) else 'taken'
    site = next((f for f in frames if not inside.match(f)), frames[-1])
    # (And the one above it, to tell callers of a shared helper apart.)
    k = frames.index(site) if site in frames else 0
    above = next((f for f in frames[k + 1:] if not inside.match(f)), '')
    sites[(kind, site, above)] += 1
    kinds[kind] += 1
print(f'{total} samples, {mem} in taking memory and giving it back ({100.0 * mem / max(total, 1):.1f}%): ' + ', '.join(f'{k} {100.0 * v / max(total, 1):.1f}%' for k, v in kinds.items()))
for (kind, site, above), c in sites.most_common(n):
    print(f'{100.0 * c / max(total, 1):6.2f}%  {kind:10}  {site[:90]}   <- {above[:70]}')
