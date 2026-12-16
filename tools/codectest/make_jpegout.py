#!/usr/bin/env python3
"""Pictures for checking Theos's JPEG writer (tools/codectest jpegout).

Writes NAME.rgb (width and height as two 32-bit little-endian numbers, then red, green and
blue for every pixel) and, for each quality tried, NAME.qNN.jpg: the file the reference
encoder (libjpeg, here through Pillow) writes for those pixels at the settings Theos uses
(codes fitted to the picture; colour at full detail from quality 90 up, at half below; a
picture with no colour in it as brightness alone). Theos's file has to be the same, byte
for byte.

    python3 make_jpegout.py FOLDER [photo.jpg ...]
"""
import os, random, struct, sys
from PIL import Image

QUALITIES = [1, 10, 30, 50, 75, 85, 89, 90, 92, 95, 100]


def keep(folder, name, im, qualities=QUALITIES):
    grey = im.mode == "L"
    rgb = im.convert("RGB")
    open(os.path.join(folder, name + ".rgb"), "wb").write(struct.pack("<II", *rgb.size) + rgb.tobytes())
    for q in qualities:
        path = os.path.join(folder, "%s.q%d.jpg" % (name, q))
        if grey:
            im.save(path, "JPEG", quality=q, optimize=True)
        else:
            im.save(path, "JPEG", quality=q, optimize=True, subsampling=0 if q >= 90 else 2)


def main():
    folder = sys.argv[1]
    os.makedirs(folder, exist_ok=True)
    rnd = random.Random(7)
    made = 0
    # Every small size (the edges: a last block or unit that's partly outside the picture).
    for w, h in [(1, 1), (1, 2), (2, 1), (7, 9), (8, 8), (9, 7), (15, 17), (16, 16), (17, 15), (23, 40), (24, 9), (31, 33), (33, 31), (40, 23), (64, 48), (65, 49), (100, 3), (3, 100), (129, 127)]:
        noise = Image.frombytes("RGB", (w, h), bytes(rnd.randrange(256) for _ in range(w * h * 3)))
        keep(folder, "noise-%dx%d" % (w, h), noise, [30, 85, 92, 100])
        soft = noise.resize((max(1, w // 4), max(1, h // 4))).resize((w, h), Image.BICUBIC)
        keep(folder, "soft-%dx%d" % (w, h), soft, [30, 85, 92, 100])
        keep(folder, "grey-%dx%d" % (w, h), soft.convert("L"), [30, 85, 92])
        made += 3
    # The hardest blocks: black and white squares, the strongest colours, all one value.
    for size in (1, 2, 4):
        board = Image.new("RGB", (64, 64))
        board.putdata([(255, 255, 255) if (x // size + y // size) % 2 else (0, 0, 0) for y in range(64) for x in range(64)])
        keep(folder, "board-%d" % size, board.convert("L"))
        strong = Image.new("RGB", (64, 64))
        strong.putdata([[(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0)][(x // size + 2 * (y // size)) % 4] for y in range(64) for x in range(64)])
        keep(folder, "strong-%d" % size, strong)
        made += 2
    for value in (0, 1, 127, 128, 255):
        keep(folder, "flat-%d" % value, Image.new("RGB", (40, 24), (value, 255 - value, value // 2)), [50, 92])
        keep(folder, "flatgrey-%d" % value, Image.new("L", (40, 24), value), [50, 92])
        made += 2
    # Photographs, whole and in odd-sized pieces, in colour and without.
    for path in sys.argv[2:]:
        name = os.path.splitext(os.path.basename(path))[0]
        photo = Image.open(path).convert("RGB")
        keep(folder, name, photo)
        keep(folder, name + "-grey", photo.convert("L"), [30, 85, 92])
        w, h = photo.size
        for k in range(6):
            cw, ch = rnd.randrange(9, min(w, 400)), rnd.randrange(9, min(h, 400))
            x, y = rnd.randrange(w - cw + 1), rnd.randrange(h - ch + 1)
            keep(folder, "%s-piece%d-%dx%d" % (name, k, cw, ch), photo.crop((x, y, x + cw, y + ch)), [30, 75, 85, 92])
        made += 8
    print("%d pictures in %s" % (made, folder))


main()
