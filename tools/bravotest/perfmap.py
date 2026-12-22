#!/usr/bin/env python3
"""Where the time of Bravo's machine code goes, from a profiler's samples.

A tool that runs Bravo's machine code (bravotest, acpitest, cdtest) writes, with
BRAVO_MAP=FILE set, where each function's and each instruction's machine code lies in
memory. Linux's `perf` says where the processor was, many times a second. This puts the two
together: the share of the samples in machine code, in the Rust it calls and in taking and
giving back memory; then machine code's samples by Bravo function, by kind of instruction,
and the instructions with the most.

    BRAVO_MAP=/tmp/map.txt perf record -o /tmp/perf.data -e cpu-clock:u TOOL ARGUMENTS
    tools/bravotest/perfmap.py /tmp/map.txt /tmp/perf.data [how many lines of each]

(`PERF`: the profiler to run, if it isn't `perf` on the path. The map is added to by each
run: remove it before a new one.)
"""
import bisect, collections, os, subprocess, sys


def main():
    if len(sys.argv) < 3:
        print(__doc__)
        return 2
    lines = int(sys.argv[3]) if len(sys.argv) > 3 else 25
    # The map: every instruction's first address, in order, with what it is.
    starts, what = [], []
    spans = []
    function = None
    with open(sys.argv[1]) as f:
        for line in f:
            w = line.rstrip('\n').split(' ', 3)
            if w[0] == 'function':
                # function ADDRESS PROGRAM NAME places N named M
                rest = line.split()
                function = (rest[2], rest[3], int(rest[5]), int(rest[7]))
                begins = int(w[1], 16)
            elif w[0] == 'ins' and function:
                starts.append(int(w[1], 16))
                what.append((function, int(w[2]), w[3]))
            elif w[0] == 'end' and function:
                starts.append(int(w[1], 16))
                what.append(None)
                spans.append((begins, int(w[1], 16), function))
                function = None
    order = sorted(range(len(starts)), key=lambda i: starts[i])
    starts = [starts[i] for i in order]
    what = [what[i] for i in order]
    span_starts = [s[0] for s in spans]
    if not starts:
        print('the map names no machine code')
        return 1
    low, high = min(s[0] for s in spans), max(s[1] for s in spans)

    perf = os.environ.get('PERF', 'perf')
    out = subprocess.run([perf, 'script', '-i', sys.argv[2], '-F', 'ip,sym,dso'], capture_output=True, text=True)
    if out.returncode != 0:
        print(out.stderr.strip()[-400:])
        return 1
    total = 0
    by_function = collections.Counter()
    by_kind = collections.Counter()
    by_ins = collections.Counter()
    after = collections.Counter()
    elsewhere = collections.Counter()
    machine = 0
    for line in out.stdout.splitlines():
        w = line.split()
        if not w:
            continue
        try:
            ip = int(w[0], 16)
        except ValueError:
            continue
        total += 1
        if low <= ip < high:
            k = bisect.bisect_right(span_starts, ip) - 1
            if k >= 0 and spans[k][0] <= ip < spans[k][1]:
                machine += 1
                fn = spans[k][2]
                by_function[fn] += 1
                i = bisect.bisect_right(starts, ip) - 1
                if i >= 0 and what[i] is not None and what[i][0] == fn:
                    _, pc, ins = what[i]
                    by_kind[ins.split('(')[0]] += 1
                    by_ins[(fn[0], fn[1], pc, ins)] += 1
                else:
                    # (Before the first instruction, or past the last: the ways out, what's
                    # let go of by Rust, registers put right on the way to an instruction.)
                    by_kind['(a function\'s ways out and in)'] += 1
                    after[fn] += 1
                continue
        # ([unknown] in memory that's nobody's file: machine code's way in, between functions.)
        sym = ' '.join(w[1:-1]) if len(w) > 2 else '?'
        dso = w[-1].strip('()') if len(w) > 1 else '?'
        if sym.startswith('[unknown]') or sym == '?':
            sym = '[' + os.path.basename(dso) + ']'
        elsewhere[sym[:70]] += 1
    if total == 0:
        print('no samples')
        return 1

    def share(n, of=total):
        return '%5.1f%%' % (100.0 * n / of) if of else '   -  '

    memory = sum(n for s, n in elsewhere.items() if any(x in s for x in ('malloc', 'free', 'realloc', 'calloc', '_int_', 'cfree', 'memalign', 'unlink_chunk', 'tcache', 'sysmalloc')))
    print('%d samples: machine code %s, memory taken and given back %s, the rest (Rust and the system) %s' % (total, share(machine), share(memory), share(total - machine - memory)))
    print()
    print('Outside machine code, the most:')
    for s, n in elsewhere.most_common(lines):
        print('  %s  %s' % (share(n), s))
    print()
    print('Machine code by Bravo function (places in its frame, of which named):')
    for fn, n in by_function.most_common(lines):
        print('  %s  %s of machine code  %s.%s  (%d places, %d named)%s' % (share(n), share(n, machine), fn[0], fn[1], fn[2], fn[3], '' if not after[fn] else '  ways out and in: %s of it' % share(after[fn], n).strip()))
    print()
    print('Machine code by kind of instruction:')
    for kind, n in by_kind.most_common(lines):
        print('  %s  %s of machine code  %s' % (share(n), share(n, machine), kind))
    print()
    print('The instructions with the most:')
    for (program, name, pc, ins), n in by_ins.most_common(lines):
        print('  %s  %s.%s %d: %s' % (share(n), program, name, pc, ins[:90]))
    return 0


if __name__ == '__main__':
    sys.exit(main())
