#!/usr/bin/env python3
"""PNG pictures of every kind, each with the pixels a reader must give for it.

Usage: make_pngs.py <folder>
Writes NAME.png and NAME.argb (width and height as two 32-bit numbers, then a 32-bit
0xAARRGGBB for each pixel, all little-endian) for every way a PNG can keep a pixel
(grey, colour, palette, with see-through or without, 1 to 16 bits), plain and interlaced,
with every row told a way picked at random out of the five, in sizes from 1 by 1 up.
The pixels are made here, by the format's rules, and not by any reader.
"""
import os, random, struct, sys, zlib

def chunk(name, data):
    return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data) & 0xFFFFFFFF)

def told(row, above, step, how):
    """A row told one of the five ways."""
    out = bytearray(len(row))
    for i, v in enumerate(row):
        a = row[i - step] if i >= step else 0
        b = above[i] if above else 0
        c = above[i - step] if above and i >= step else 0
        if how == 0: p = 0
        elif how == 1: p = a
        elif how == 2: p = b
        elif how == 3: p = (a + b) // 2
        else:
            g = a + b - c
            da, db, dc = abs(g - a), abs(g - b), abs(g - c)
            p = a if da <= db and da <= dc else (b if db <= dc else c)
        out[i] = (v - p) & 255
    return bytes(out)

PASSES = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)]
SAMPLES = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}

def make(rnd, w, h, kind, depth, interlaced, key, name, folder):
    n = SAMPLES[kind]
    top = (1 << depth) - 1
    palette, alphas = [], []
    if kind == 3:
        count = rnd.randint(1, 1 << depth)
        palette = [tuple(rnd.randrange(256) for _ in range(3)) for _ in range(count)]
        alphas = [rnd.randrange(256) for _ in range(rnd.randint(0, count))] if key else []
    # Samples: a pattern with flat stretches and noise, so every way of telling a row matters.
    def sample(x, y, c):
        if kind == 3:
            return (x // 3 + y * 5 + rnd.randrange(2)) % len(palette)
        base = (x * (c + 3) * 37 + y * 91) & top if (x // 4 + y // 4) % 2 else (y * (c + 1) * 11) & top
        return base if rnd.randrange(5) else rnd.randrange(top + 1)
    px = [[[sample(x, y, c) for c in range(n)] for x in range(w)] for y in range(h)]
    # The one grey or colour that's see-through: taken from a pixel, so some pixels are it.
    trns = None
    if key and kind in (0, 2):
        trns = px[rnd.randrange(h)][rnd.randrange(w)]
    def packed_row(samples):
        if depth == 16:
            return b"".join(struct.pack(">H", v) for s in samples for v in s)
        if depth == 8:
            return bytes(v for s in samples for v in s)
        bits = 0; count = 0; out = bytearray()
        for s in samples:
            bits = bits << depth | s[0]; count += depth
            if count == 8:
                out.append(bits); bits = 0; count = 0
        if count:
            out.append(bits << (8 - count))
        return bytes(out)
    step = max(1, n * depth // 8)
    raw = bytearray()
    passes = PASSES if interlaced else [(0, 0, 1, 1)]
    for (x0, y0, dx, dy) in passes:
        above = None
        for y in range(y0, h, dy):
            samples = [px[y][x] for x in range(x0, w, dx)]
            if not samples:
                break
            row = packed_row(samples)
            how = rnd.randrange(5)
            raw.append(how)
            raw += told(row, above, step, how)
            above = row
    z = zlib.compress(bytes(raw), rnd.choice([0, 1, 6, 9]))
    out = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, depth, kind, 0, 0, 1 if interlaced else 0))
    out += chunk(b"gAMA", struct.pack(">I", 45455)) if rnd.randrange(2) else b""
    if kind == 3:
        out += chunk(b"PLTE", b"".join(bytes(p) for p in palette))
        if alphas:
            out += chunk(b"tRNS", bytes(alphas))
    elif trns is not None:
        out += chunk(b"tRNS", b"".join(struct.pack(">H", v) for v in trns))
    # The rows in one chunk, or cut into several at random places.
    cuts = sorted(rnd.sample(range(1, len(z)), min(rnd.randrange(4), len(z) - 1))) if len(z) > 1 else []
    for a, b in zip([0] + cuts, cuts + [len(z)]):
        out += chunk(b"IDAT", z[a:b])
    out += chunk(b"tEXt", b"Comment\0made for Theos's tests") + chunk(b"IEND", b"")
    open(os.path.join(folder, name + ".png"), "wb").write(out)
    # What a reader must give: 8 bits each, 16-bit samples by their upper byte, samples
    # under 8 bits spread over the whole range.
    def eight(v):
        return v >> 8 if depth == 16 else (v if depth == 8 else v * 255 // top)
    want = bytearray(struct.pack("<II", w, h))
    for y in range(h):
        for x in range(w):
            s = px[y][x]
            if kind == 3:
                r, g, b = palette[s[0]]
                a = alphas[s[0]] if s[0] < len(alphas) else 255
            elif kind == 0:
                r = g = b = eight(s[0]); a = 0 if trns == s else 255
            elif kind == 4:
                r = g = b = eight(s[0]); a = eight(s[1])
            elif kind == 2:
                r, g, b = (eight(v) for v in s); a = 0 if trns == s else 255
            else:
                r, g, b, a = (eight(v) for v in s)
            want += struct.pack("<I", a << 24 | r << 16 | g << 8 | b)
    open(os.path.join(folder, name + ".argb"), "wb").write(want)

def main():
    folder = sys.argv[1]
    os.makedirs(folder, exist_ok=True)
    rnd = random.Random(2026)
    made = 0
    for kind, depths in [(0, [1, 2, 4, 8, 16]), (2, [8, 16]), (3, [1, 2, 4, 8]), (4, [8, 16]), (6, [8, 16])]:
        for depth in depths:
            for (w, h) in [(1, 1), (2, 3), (5, 7), (8, 8), (9, 17), (33, 31), (64, 40), (130, 3)]:
                for interlaced in (False, True):
                    for key in (False, True):
                        if key and kind in (4, 6):
                            continue
                        name = "k%d-d%02d-%dx%d%s%s" % (kind, depth, w, h, "-i" if interlaced else "", "-t" if key else "")
                        make(rnd, w, h, kind, depth, interlaced, key, name, folder)
                        made += 1
    print(made, "PNG pictures in", folder)

main()
