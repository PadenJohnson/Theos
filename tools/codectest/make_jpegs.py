#!/usr/bin/env python3
"""JPEG pictures of many kinds, each with the pixels the standard decoder gives for it.

Usage: make_jpegs.py <folder> [photo files...]
Writes NAME.jpg and NAME.rgb (width and height as two 32-bit little-endian numbers, then
red, green and blue for each pixel) made with Pillow, whose JPEG reading and writing is
libjpeg-turbo, the decoder nearly every program uses: baseline and progressive, each way of
keeping the colour's detail, three qualities, odd sizes down to 1 by 1, restart marks,
Huffman tables made for the picture, greys, and (with ffmpeg, if it's there) two rarer ways
of keeping the colour. Print-colour (CMYK) pictures get no .rgb: programs differ on those.
"""
import os, random, struct, subprocess, sys
from PIL import Image, ImageDraw

def synthetic(rnd):
    out = []
    im = Image.new("RGB", (640, 427))
    px = im.load()
    for y in range(427):
        for x in range(640):
            px[x, y] = ((x * 255) // 639, (y * 255) // 426, ((x + y) * 255) // 1065)
    out.append(("sweep", im))
    im = Image.new("RGB", (640, 427), "white")
    d = ImageDraw.Draw(im)
    for k in range(60):
        c = tuple(rnd.randrange(256) for _ in range(3))
        x, y = rnd.randrange(640), rnd.randrange(427)
        if k % 3 == 0: d.rectangle([x, y, x + rnd.randrange(200), y + rnd.randrange(150)], fill=c)
        elif k % 3 == 1: d.ellipse([x, y, x + rnd.randrange(200), y + rnd.randrange(150)], outline=c, width=3)
        else: d.line([x, y, rnd.randrange(640), rnd.randrange(427)], fill=c, width=1 + k % 4)
    d.text((20, 20), "Theos reads JPEG pictures itself", fill="black")
    out.append(("shapes", im))
    im = Image.frombytes("RGB", (640, 427), bytes(rnd.randrange(256) for _ in range(640 * 427 * 3)))
    out.append(("noise", im))
    return out

def keep(folder, name, im, made, reference=True, **how):
    path = os.path.join(folder, name + ".jpg")
    try:
        im.save(path, "JPEG", **how)
    except OSError as e:
        # (A variety this Pillow's libjpeg won't write: left out, and said.)
        print("not made:", name, "(%s)" % e)
        if os.path.exists(path):
            os.remove(path)
        return
    if reference:
        back = Image.open(path)
        rgb = back.convert("RGB")
        open(os.path.join(folder, name + ".rgb"), "wb").write(struct.pack("<II", *rgb.size) + rgb.tobytes())
    made.append(name)

def main():
    folder = sys.argv[1]
    os.makedirs(folder, exist_ok=True)
    rnd = random.Random(2026)
    sources = synthetic(rnd)
    for f in sys.argv[2:]:
        try:
            im = Image.open(f).convert("RGB")
            im.thumbnail((900, 900))
            sources.append((os.path.splitext(os.path.basename(f))[0].replace(" ", "_"), im))
        except Exception as e:
            print("skipped", f, e)
    made = []
    sizes = [(1, 1), (2, 2), (3, 5), (7, 9), (8, 8), (16, 16), (17, 33), (40, 24), (250, 131)]
    for label, full in sources:
        # Every way of keeping the colour, baseline and progressive, at three qualities.
        for sub in (0, 1, 2):
            for prog in (False, True):
                for q in (25, 75, 95):
                    keep(folder, "%s-s%d-%s-q%d" % (label, sub, "p" if prog else "b", q), full, made, quality=q, subsampling=sub, progressive=prog)
        # Small and odd sizes (the edges are where readers differ).
        for (w, h) in sizes:
            small = full.resize((w, h)) if w * h < 300 else full.crop((30, 20, 30 + w, 20 + h))
            for sub in (0, 1, 2):
                keep(folder, "%s-%dx%d-s%d" % (label, w, h, sub), small, made, quality=80, subsampling=sub)
            keep(folder, "%s-%dx%d-s2-p" % (label, w, h), small, made, quality=80, subsampling=2, progressive=True)
        mid = full.crop((0, 0, 321, 203))
        keep(folder, label + "-grey", mid.convert("L"), made, quality=85)
        keep(folder, label + "-grey-p", mid.convert("L"), made, quality=85, progressive=True)
        keep(folder, label + "-tables", mid, made, quality=85, optimize=True)
        keep(folder, label + "-restart-blocks", mid, made, quality=85, subsampling=2, restart_marker_blocks=5)
        keep(folder, label + "-restart-rows", mid, made, quality=85, subsampling=1, restart_marker_rows=1)
        keep(folder, label + "-restart-p", mid, made, quality=85, subsampling=2, progressive=True, restart_marker_rows=2)
        keep(folder, label + "-q100", mid, made, quality=100, subsampling=0)
        keep(folder, label + "-q5", mid, made, quality=5)
        keep(folder, label + "-cmyk", mid.convert("CMYK"), made, reference=False, quality=85)
        # Two rarer ways of keeping the colour (half the rows only; a quarter across).
        png = os.path.join(folder, "_tmp.png")
        mid.save(png)
        for fmt in ("yuvj440p", "yuvj411p"):
            name = "%s-%s" % (label, fmt)
            path = os.path.join(folder, name + ".jpg")
            r = subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", png, "-pix_fmt", fmt, "-q:v", "3", path], capture_output=True)
            if r.returncode == 0 and os.path.exists(path):
                rgb = Image.open(path).convert("RGB")
                open(os.path.join(folder, name + ".rgb"), "wb").write(struct.pack("<II", *rgb.size) + rgb.tobytes())
                made.append(name)
        os.remove(png)
    print(len(made), "JPEG pictures in", folder)

main()
