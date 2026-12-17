#!/usr/bin/env python3
"""Settles with mpmath what realtest couldn't (run from the folder realtest wrote into).

    check.py f64 NAME...     ulp errors of f64/NAME.txt (x, ours) against the true value
    check.py f64two NAME...  the same with two arguments (x, y, ours)
    check.py f32 NAME...     amb/NAME.txt (x, ours): is ours the correctly rounded f32?
    check.py two NAME...     amb/NAME.txt (x, y, ours)
"""
import sys, struct
from mpmath import mp, mpf
mp.dps = 80

def d(h):  return struct.unpack('>d', bytes.fromhex(h))[0]
def f(h):  return struct.unpack('>f', bytes.fromhex(h))[0]

F = {
    'sin': mp.sin, 'cos': mp.cos, 'tan': mp.tan, 'sinbig': mp.sin, 'cosbig': mp.cos,
    'exp': mp.exp, 'exp2': lambda x: mpf(2) ** x, 'expm1': mp.expm1,
    'log': mp.log, 'log2': lambda x: mp.log(x, 2), 'log10': mp.log10, 'log1p': mp.log1p,
    'asin': mp.asin, 'acos': mp.acos, 'atan': mp.atan,
    'sinh': mp.sinh, 'cosh': mp.cosh, 'tanh': mp.tanh,
    'asinh': mp.asinh, 'acosh': mp.acosh, 'atanh': mp.atanh,
    'erf': mp.erf, 'erfc': mp.erfc,
    'lgamma': lambda x: mp.re(mp.loggamma(x)), 'lgammasmall': lambda x: mp.re(mp.loggamma(x)),
    'lgammabig': lambda x: mp.re(mp.loggamma(x)),
    'sinf': mp.sin, 'cosf': mp.cos, 'tanf': mp.tan, 'expf': mp.exp, 'exp2f': lambda x: mpf(2) ** x,
    'logf': mp.log, 'log2f': lambda x: mp.log(x, 2), 'log10f': mp.log10, 'log1pf': mp.log1p,
    'asinf': mp.asin, 'acosf': mp.acos, 'tanhf': mp.tanh, 'cbrtf': mp.cbrt, 'erff': mp.erf, 'erfcf': mp.erfc,
    'sincosf.s': mp.sin, 'sincosf.c': mp.cos,
    'powf': lambda x, y: mpf(x) ** mpf(y), 'atan2f': lambda y, x: mp.atan2(y, x),
    'hypotf': lambda x, y: mp.sqrt(mpf(x) ** 2 + mpf(y) ** 2),
    'pow': lambda x, y: mpf(x) ** mpf(y), 'atan2': lambda y, x: mp.atan2(y, x),
    'hypot': lambda x, y: mp.sqrt(mpf(x) ** 2 + mpf(y) ** 2), 'fmod': lambda x, y: mp.fmod(mpf(x), mpf(y)),
}

def to_f32(v):
    """v rounded to the nearest f32, halves to even (as a Python float)."""
    if v == 0:
        return 0.0
    a = abs(v)
    if a < mpf(2) ** -126:
        r = mp.nint(a * mpf(2) ** 149) / mpf(2) ** 149
    else:
        with mp.workprec(24):
            r = +a
    if r >= mpf(2) ** 128:
        r = mp.inf
    r = float(r)
    return -r if v < 0 else r

def ulp64(v):
    a = abs(v)
    if a < mpf(2) ** -1022:
        return mpf(2) ** -1074
    e = mp.floor(mp.log(a, 2))
    # (log can land a hair low or high at exact powers of two)
    if mpf(2) ** (e + 1) <= a: e += 1
    if mpf(2) ** e > a: e -= 1
    return mpf(2) ** (e - 52)

def f32bits(x):
    return struct.unpack('>I', struct.pack('>f', x))[0]

mode = sys.argv[1]
for name in sys.argv[2:]:
    fn = F[name]
    if mode in ('f64', 'f64two'):
        worst, wx, total, n = 0, None, 0, 0
        for line in open('f64/%s.txt' % name):
            p = line.split()
            if mode == 'f64':
                x, r = d(p[0]), d(p[1])
                t = fn(mpf(x))
            else:
                x, r = (d(p[0]), d(p[1])), d(p[2])
                t = fn(mpf(x[0]), mpf(x[1]))
                if t == 0:
                    continue
            if r != r or t == mp.inf or t == -mp.inf:
                continue
            e = abs(mpf(r) - t) / ulp64(t)
            total += e; n += 1
            if e > worst:
                worst, wx = e, x
        print("%-12s max %.3f units (at %r), mean %.3f, over %d" % (name, worst, wx, total / max(n, 1), n))
    else:
        bad = 0; n = 0
        for line in open('amb/%s.txt' % name):
            p = line.split()
            if mode == 'f32':
                x = f(p[0]); r = f(p[1])
                with mp.workdps(120):
                    t = fn(mpf(x))
            else:
                x, y, r = f(p[0]), f(p[1]), f(p[2])
                with mp.workdps(120):
                    t = fn(mpf(x), mpf(y))
            n += 1
            want = to_f32(t) if t not in (mp.inf, -mp.inf) and t == t else float(t)
            if f32bits(want) != f32bits(r) and not (want != want and r != r):
                bad += 1
                if bad <= 8:
                    print("  %s(%s) gave %r, not %r" % (name, ", ".join(p[:-1]), r, want))
        print("%-10s %d unclear ones, %d wrong" % (name, n, bad))
