#!/usr/bin/env python3
"""Tables and polynomial coefficients for Theos's own real-number functions (src/math/real/),
worked out to 100 digits with mpmath and rounded once to the nearest f64.

    python3 gen.py > ../../src/math/real/tables.rs      (needs mpmath: pip install mpmath)
"""
from mpmath import mp, mpf, exp, log, sin, cos, atan, asin, sqrt, pi, chebyfit, floor, ldexp, frexp
import struct

mp.dps = 100

def f64(x):
    """The nearest double (Python floats are doubles; mpmath rounds to nearest)."""
    return float(mp.mpf(x))

def hexf(x):
    return "f64::from_bits(0x%016x)" % struct.unpack('<Q', struct.pack('<d', x))[0]

def dd(x):
    hi = f64(x)
    lo = f64(x - mpf(hi))
    return hi, lo

def round_bits(x, bits):
    """x rounded to `bits` significant bits."""
    m, e = frexp(x)
    m = mp.nint(m * 2**bits) / 2**bits
    return ldexp(m, e)

out = []
def emit(s=""):
    out.append(s)

emit("//! Tables and coefficients, made by `tools/realtest/gen.py` with mpmath to 100 digits and")
emit("//! rounded once to the nearest f64. Not to be edited by hand.")
emit("")
emit("#![allow(clippy::excessive_precision, clippy::unreadable_literal)]")
emit("")

# ---- exp: 2^(j/128) as hi + lo (lo relative to hi) ----
N = 128
emit("/// 2^(j/128) for j = 0..128: the nearest f64, and what's left over as a fraction of it.")
emit("pub const EXP2_HI: [f64; 128] = [")
for j in range(N):
    v = mpf(2) ** (mpf(j) / N)
    emit("    %s," % hexf(f64(v)))
emit("];")
emit("pub const EXP2_LO: [f64; 128] = [")
for j in range(N):
    v = mpf(2) ** (mpf(j) / N)
    hi = mpf(f64(v))
    emit("    %s," % hexf(f64((v - hi) / hi)))
emit("];")
ln2 = log(2)
l_hi = round_bits(ln2 / N, 35)
emit("/// ln 2 / 128 in two parts (the first short enough that k times it is exact), and its inverse.")
emit("pub const LN2_128_HI: f64 = %s;" % hexf(f64(l_hi)))
emit("pub const LN2_128_LO: f64 = %s;" % hexf(f64(ln2 / N - l_hi)))
emit("pub const INV_LN2_128: f64 = %s;" % hexf(f64(N / ln2)))
emit("pub const LN2_HI: f64 = %s;" % hexf(f64(round_bits(ln2, 42))))
emit("pub const LN2_LO: f64 = %s;" % hexf(f64(ln2 - round_bits(ln2, 42))))
emit("pub const LN2: f64 = %s;" % hexf(f64(ln2)))
emit("pub const INV_LN2: (f64, f64) = (%s, %s);" % tuple(hexf(v) for v in dd(1 / ln2)))
emit("pub const INV_LN10: (f64, f64) = (%s, %s);" % tuple(hexf(v) for v in dd(1 / log(10))))
emit("pub const LN2_DD: (f64, f64) = (%s, %s);" % tuple(hexf(v) for v in dd(ln2)))

# ---- log: for each of 128 slices of z in [0.6875, 1.375): 1/c (21 bits) and log(c) as hi + lo ----
OFF = 0x3FE6000000000000
emit("")
emit("/// log: z in [0.6875, 1.375) cut into 128 slices by its bits (`(bits - OFF) >> 45`); for")
emit("/// each, 1/c for a c near its middle (21 bits, so z times it splits exactly), and -log(1/c).")
emit("pub const LOG_OFF: u64 = 0x%016x;" % OFF)
invcs, logs_hi, logs_lo = [], [], []
for i in range(128):
    b0 = OFF + (i << 45)
    b1 = OFF + ((i + 1) << 45)
    z0 = struct.unpack('<d', struct.pack('<Q', b0))[0]
    z1 = struct.unpack('<d', struct.pack('<Q', b1 if i < 127 else OFF + (128 << 45)))[0]
    c = (mpf(z0) + mpf(z1)) / 2
    invc = round_bits(1 / c, 21)
    if z0 <= 1.0 < z1 or z1 == 1.0:
        # The slices either side of 1: c = 1 exactly, so log x near 1 is r itself, with
        # nothing to cancel against.
        invc = mpf(1)
    lc = -log(invc)
    h, l = dd(lc)
    invcs.append(f64(invc)); logs_hi.append(h); logs_lo.append(l)
emit("pub const LOG_INVC: [f64; 128] = [")
for v in invcs:
    emit("    %s," % hexf(v))
emit("];")
emit("pub const LOG_LOGC_HI: [f64; 128] = [")
for v in logs_hi:
    emit("    %s," % hexf(v))
emit("];")
emit("pub const LOG_LOGC_LO: [f64; 128] = [")
for v in logs_lo:
    emit("    %s," % hexf(v))
emit("];")

# ---- log1p(r) - r + r^2/2 = r^3 * P(r) for |r| small (the slices' |r| <= 2^-7.4) ----
def fit(f, a, b, deg):
    """A near-best polynomial (Chebyshev) of degree `deg` for f on [a, b]; f worked out to
    500 digits, so that the differences of nearly equal numbers it's made of stay exact."""
    def g(x):
        with mp.workdps(500):
            x = mpf(x)
            if abs(x) < mpf(10) ** -60:
                x = mpf(10) ** -60 if x >= 0 else -mpf(10) ** -60
            return +f(x)
    coeffs, err = chebyfit(g, [a, b], deg + 1, error=True)
    return [f64(c) for c in reversed(coeffs)], err

emit("")
emit("/// log1p(r) = r - r^2/2 + r^3 (A0 + A1 r + ...), |r| <= 0.0079.")
lp, err = fit(lambda r: (log(1 + r) - r + r * r / 2) / r**3 if r != 0 else mpf(1) / 3, -0.0079, 0.0079, 7)
emit("pub const LOG_POLY: [f64; %d] = [%s]; // error %s" % (len(lp), ", ".join(hexf(c) for c in lp), mp.nstr(err, 3)))
# Near 1: |r| < 2^-6: log1p(r) = r - r^2/2 + r^3 * Q(r)
lq, err = fit(lambda r: (log(1 + r) - r + r * r / 2) / r**3 if r != 0 else mpf(1) / 3, -1.0 / 64, 1.0 / 64, 11)
emit("/// Near 1 (|r| < 1/64): log1p(r) = r - r^2/2 + r^3 (B0 + B1 r + ...).")
emit("pub const LOG1_POLY: [f64; %d] = [%s]; // error %s" % (len(lq), ", ".join(hexf(c) for c in lq), mp.nstr(err, 3)))

# ---- sin, cos on |r| <= pi/4 (in z = r^2) ----
emit("")
q = (pi / 4) ** 2
sp, err = fit(lambda z: (sin(sqrt(z)) - sqrt(z) + z * sqrt(z) / 6) / (z * z * sqrt(z)) if z != 0 else mpf(1) / 120, 0, q, 6)
emit("/// sin r = r - r^3/6 + r^5 (S0 + S1 z + ...), z = r^2, |r| <= pi/4.")
emit("pub const SIN_POLY: [f64; %d] = [%s]; // error %s" % (len(sp), ", ".join(hexf(c) for c in sp), mp.nstr(err, 3)))
cp, err = fit(lambda z: (cos(sqrt(z)) - 1 + z / 2 - z * z / 24) / (z ** 3) if z != 0 else -mpf(1) / 720, 0, q, 6)
emit("/// cos r = 1 - z/2 + z^2/24 + z^3 (C0 + C1 z + ...).")
emit("pub const COS_POLY: [f64; %d] = [%s]; // error %s" % (len(cp), ", ".join(hexf(c) for c in cp), mp.nstr(err, 3)))
emit("/// 1/6 and 1/24 as hi + lo.")
emit("pub const SIXTH: (f64, f64) = (%s, %s);" % tuple(hexf(v) for v in dd(mpf(1) / 6)))
emit("pub const TWENTYFOURTH: (f64, f64) = (%s, %s);" % tuple(hexf(v) for v in dd(mpf(1) / 24)))

# ---- pi/2 in three parts of 33 bits (k up to 2^20 times each is exact), pi/2 and pi as hi + lo ----
p2 = pi / 2
a = round_bits(p2, 33)
b = round_bits(p2 - a, 33)
c = p2 - a - b
emit("")
emit("/// pi/2 in three parts, the first two of 33 bits (k times them exact for k below 2^20).")
emit("pub const PIO2_1: f64 = %s;" % hexf(f64(a)))
emit("pub const PIO2_2: f64 = %s;" % hexf(f64(b)))
emit("pub const PIO2_3: f64 = %s;" % hexf(f64(c)))
emit("pub const PIO2_3_LO: f64 = %s;" % hexf(f64(c - mpf(f64(c)))))
emit("pub const INV_PIO2: f64 = %s;" % hexf(f64(2 / pi)))
emit("pub const PIO2: (f64, f64) = (%s, %s);" % tuple(hexf(v) for v in dd(p2)))
emit("pub const PI: (f64, f64) = (%s, %s);" % tuple(hexf(v) for v in dd(pi)))
emit("pub const PIO4: (f64, f64) = (%s, %s);" % tuple(hexf(v) for v in dd(pi / 4)))

# ---- 2/pi's bits after the point, 64 at a time (for very large angles) ----
emit("")
emit("/// 2/pi's bits after the binary point, 64 at a time, the first word first: enough for")
emit("/// any double's angle to be brought back to [-pi/4, pi/4] exactly.")
words = []
t = 2 / pi
mp.dps = 600
t = 2 / pi
frac = t - floor(t)
for k in range(28):
    frac *= mpf(2) ** 64
    w = int(floor(frac))
    words.append(w)
    frac -= w
mp.dps = 100
emit("pub const TWO_OVER_PI: [u64; 28] = [")
for w in words:
    emit("    0x%016x," % w)
emit("];")

# ---- atan: atan(i/16) for i = 0..16 as hi + lo ----
emit("")
emit("/// atan(i/16) for i = 0..16, as hi + lo.")
emit("pub const ATAN_HI: [f64; 17] = [%s];" % ", ".join(hexf(dd(atan(mpf(i) / 16))[0]) for i in range(17)))
emit("pub const ATAN_LO: [f64; 17] = [%s];" % ", ".join(hexf(dd(atan(mpf(i) / 16))[1]) for i in range(17)))
ap, err = fit(lambda z: (atan(sqrt(z)) - sqrt(z)) / (z * sqrt(z)) if z != 0 else mpf(-1) / 3, 0, mpf(1) / 1024, 5)
emit("/// atan t = t + t^3 (T0 + T1 z + ...), z = t^2 <= 1/1024.")
emit("pub const ATAN_POLY: [f64; %d] = [%s]; // error %s" % (len(ap), ", ".join(hexf(c) for c in ap), mp.nstr(err, 3)))

# ---- asin on [0, 0.5] in z = x^2 ----
asp, err = fit(lambda z: (asin(sqrt(z)) - sqrt(z) - z * sqrt(z) / 6) / (z * z * sqrt(z)) if z != 0 else mpf(3) / 40, 0, mpf(1) / 4, 17)
emit("/// asin x = x + x^3/6 + x^5 (A0 + A1 z + ...), z = x^2 <= 1/4.")
emit("pub const ASIN_POLY: [f64; %d] = [%s]; // error %s" % (len(asp), ", ".join(hexf(c) for c in asp), mp.nstr(err, 3)))

# ---- exp(r) - 1 - r = r^2 * E(r) on |r| <= ln2/256 ----
ep, err = fit(lambda r: (exp(r) - 1 - r) / (r * r) if r != 0 else mpf(1) / 2, -ln2 / 256, ln2 / 256, 4)
emit("")
emit("/// e^r - 1 - r = r^2 (E0 + E1 r + ...), |r| <= ln2/256.")
emit("pub const EXP_POLY: [f64; %d] = [%s]; // error %s" % (len(ep), ", ".join(hexf(c) for c in ep), mp.nstr(err, 3)))
# expm1 near 0: |x| < 0.25: expm1(x) = x + x^2 (F0 + F1 x + ...)
fp_, err = fit(lambda r: (exp(r) - 1 - r) / (r * r) if r != 0 else mpf(1) / 2, -0.25, 0.25, 11)
emit("/// expm1 x = x + x^2 (F0 + F1 x + ...), |x| <= 1/4.")
emit("pub const EXPM1_POLY: [f64; %d] = [%s]; // error %s" % (len(fp_), ", ".join(hexf(c) for c in fp_), mp.nstr(err, 3)))


# ---- erf and erfc ----
from mpmath import erf, erfc, loggamma, digamma, euler, bernoulli
emit("")
ef, err = fit(lambda z: erf(sqrt(z)) / sqrt(z) - 1 if z != 0 else 2 / sqrt(pi) - 1, 0, mpf(1) / 4, 11)
emit("/// erf x = x + x (P0 + P1 z + ...), z = x^2 <= 1/4.")
emit("pub const ERF_POLY: [f64; %d] = [%s]; // error %s" % (len(ef), ", ".join(hexf(c) for c in ef), mp.nstr(err, 3)))
emit("/// erfc x = e^(-x^2) G(x) for x in [a, b): G as a polynomial in x - (a + b)/2.")
pieces = [(0.5, 1.25, 17), (1.25, 2.25, 17), (2.25, 3.5, 17), (3.5, 6.0, 18)]
for n, (a, b, deg) in enumerate(pieces):
    mid = (mpf(a) + mpf(b)) / 2
    g, err = fit(lambda t: exp((t + mid) ** 2) * erfc(t + mid), mpf(a) - mid, mpf(b) - mid, deg)
    emit("pub const ERFC_%d: [f64; %d] = [%s]; // [%s, %s), error %s" % (n, len(g), ", ".join(hexf(c) for c in g), a, b, mp.nstr(err, 3)))
emit("pub const ERFC_MIDS: [f64; 4] = [%s];" % ", ".join(hexf(f64((mpf(a) + mpf(b)) / 2)) for a, b, _ in pieces))
def tailf(u):
    x = 1 / sqrt(u)
    return exp(x * x) * erfc(x) * x
ht, err = fit(lambda u: tailf(u) if u > mpf(10) ** -50 else 1 / sqrt(pi), 0, mpf(1) / 36, 16)
emit("/// For x >= 6: erfc x = e^(-x^2) / x H(u), u = 1/x^2.")
emit("pub const ERFC_TAIL: [f64; %d] = [%s]; // error %s" % (len(ht), ", ".join(hexf(c) for c in ht), mp.nstr(err, 3)))

# ---- lgamma ----
emit("")
def r1(t):
    t = mpf(t)
    if abs(t) < mpf(10) ** -40:
        return -euler
    return loggamma(1 + t) / t
def r2(t):
    t = mpf(t)
    if abs(t) < mpf(10) ** -40:
        return 1 - euler
    return loggamma(2 + t) / t
g1, err = fit(r1, -0.25, 0.25, 19)
emit("/// lgamma(1 + t) = t R1(t), t in [-1/4, 1/4].")
emit("pub const LGAMMA_R1: [f64; %d] = [%s]; // error %s" % (len(g1), ", ".join(hexf(c) for c in g1), mp.nstr(err, 3)))
gm, err = fit(lambda t: loggamma(mpf(1.5) + t), -0.25, 0.25, 18)
emit("/// lgamma(3/2 + t), t in [-1/4, 1/4] (no nought there).")
emit("pub const LGAMMA_M: [f64; %d] = [%s]; // error %s" % (len(gm), ", ".join(hexf(c) for c in gm), mp.nstr(err, 3)))
g2, err = fit(r2, -0.5, 0.5, 20)
emit("/// lgamma(2 + t) = t R2(t), t in [-1/2, 1/2].")
emit("pub const LGAMMA_R2: [f64; %d] = [%s]; // error %s" % (len(g2), ", ".join(hexf(c) for c in g2), mp.nstr(err, 3)))
def st(w):
    w = mpf(w)
    if w < mpf(10) ** -40:
        return mpf(1) / 12
    x = 1 / sqrt(w)
    return (loggamma(x) - ((x - mpf(1) / 2) * log(x) - x + log(2 * pi) / 2)) * x
gs, err = fit(st, 0, mpf(1) / 144, 7)
emit("/// For x >= 12: lgamma x = (x - 1/2) log x - x + log(2 pi)/2 + S(1/x^2)/x.")
emit("pub const LGAMMA_ST: [f64; %d] = [%s]; // error %s" % (len(gs), ", ".join(hexf(c) for c in gs), mp.nstr(err, 3)))
emit("pub const HALF_LOG_2PI: (f64, f64) = (%s, %s);" % tuple(hexf(v) for v in dd(log(2 * pi) / 2)))
emit("pub const LOG_PI: (f64, f64) = (%s, %s);" % tuple(hexf(v) for v in dd(log(pi))))

# ---- more short polynomials for the quick path (about 2^-46 and better is all it needs) ----
import sys
def shortest(f, a, b, aim, degs, label):
    for deg in degs:
        c, err = fit(f, a, b, deg)
        print(label, "deg", deg, mp.nstr(err, 3), file=sys.stderr)
        if err < aim:
            return c, err
    return c, err
emit("")
emit("/// The quick path's sin r = r + r^3 (Q0 + Q1 z + ...) and cos r = 1 + z (P0 + P1 z + ...),")
emit("/// |r| <= pi/4 a little over: within 2^-45 and 2^-51 of sin and cos.")
sq4, e1 = fit(lambda z: (sin(sqrt(z)) - sqrt(z)) / (z * sqrt(z)) if z != 0 else -mpf(1) / 6, 0, q * mpf(1.01), 4)
cq5, e2 = fit(lambda z: (cos(sqrt(z)) - 1) / z if z != 0 else -mpf(1) / 2, 0, q * mpf(1.01), 5)
emit("pub const SINF_POLY: [f64; %d] = [%s]; // error %s" % (len(sq4), ", ".join(hexf(c) for c in sq4), mp.nstr(e1, 3)))
emit("pub const COSF_POLY: [f64; %d] = [%s]; // error %s" % (len(cq5), ", ".join(hexf(c) for c in cq5), mp.nstr(e2, 3)))
ef2, e3 = fit(lambda r: (exp(r) - 1 - r) / (r * r) if r != 0 else mpf(1) / 2, -ln2 / 256 * mpf(1.01), ln2 / 256 * mpf(1.01), 2)
emit("/// Quick e^r - 1 - r = r^2 (E0 + E1 r + E2 r^2), |r| <= ln2/256.")
emit("pub const EXPF_POLY: [f64; %d] = [%s]; // error %s" % (len(ef2), ", ".join(hexf(c) for c in ef2), mp.nstr(e3, 3)))
lf, e4 = shortest(lambda r: (log(1 + r) - r + r * r / 2) / r**3 if r != 0 else mpf(1) / 3, -0.0079, 0.0079, 2 ** -32, (3, 4, 5), "logf")  # (times r^2 <= 2^-14)
emit("/// Quick log1p(r) = r - r^2/2 + r^3 (L0 + ...), |r| <= 0.0079.")
emit("pub const LOGF_POLY: [f64; %d] = [%s]; // error %s" % (len(lf), ", ".join(hexf(c) for c in lf), mp.nstr(e4, 3)))
af, e5 = shortest(lambda z: (asin(sqrt(z)) - sqrt(z)) / (z * sqrt(z)) if z != 0 else mpf(1) / 6, 0, mpf(1) / 4, 2 ** -45, range(6, 14), "asinf")  # (times z <= 1/4)
emit("/// Quick asin s = s + s^3 (A0 + A1 z + ...), z = s^2 <= 1/4.")
emit("pub const ASINF_POLY: [f64; %d] = [%s]; // error %s" % (len(af), ", ".join(hexf(c) for c in af), mp.nstr(e5, 3)))
# (atan2f's q can reach 1/32 + 1/256 or so: its c may be one off.)
at, e6 = shortest(lambda z: (atan(sqrt(z)) - sqrt(z)) / (z * sqrt(z)) if z != 0 else -mpf(1) / 3, 0, (mpf(9) / 256) ** 2 * mpf(1.1), 2 ** -36, range(2, 6), "atanf")  # (times z <= 2^-9.6)
emit("/// Quick atan q = q + q^3 (T0 + T1 z + ...), z = q^2 <= 0.00136.")
emit("pub const ATANF_POLY: [f64; %d] = [%s]; // error %s" % (len(at), ", ".join(hexf(c) for c in at), mp.nstr(e6, 3)))

print("\n".join(out))
