#!/usr/bin/env python3
"""What libjpeg gives for JPEGs read at a fraction of their size, for tools/codectest jpeg.

For each NAME.jpg in the folder (grey or colour; print colours are left out), writes
NAME.e1.rgb, NAME.e2.rgb and NAME.e4.rgb: the picture at 1, 2 and 4 eighths of its size as
libjpeg (through Pillow's "draft") reads it, in the .rgb form make_jpegs.py uses (width and
height as two 32-bit little-endian numbers, then red, green and blue for every pixel).

    python3 make_jpeg_small.py FOLDER
"""
import os, struct, sys
from PIL import Image


def main():
    folder = sys.argv[1]
    made = 0
    for name in sorted(os.listdir(folder)):
        if not name.lower().endswith(('.jpg', '.jpeg')):
            continue
        path = os.path.join(folder, name)
        stem = path.rsplit('.', 1)[0]
        for eighths in (1, 2, 4):
            divide = 8 // eighths
            try:
                im = Image.open(path)
                if im.mode not in ('RGB', 'L'):
                    break
                w, h = im.size
                want = ((w + divide - 1) // divide, (h + divide - 1) // divide)
                im.draft(im.mode, (max(1, w // divide), max(1, h // divide)))
                # (Pillow picks the scale itself: keep only a reading at the one asked for.)
                if im.size != want or getattr(im, 'decoderconfig', (1,))[0] != divide:
                    continue
                rgb = im.convert('RGB')
            except Exception:
                break
            open('%s.e%d.rgb' % (stem, eighths), 'wb').write(struct.pack('<II', *rgb.size) + rgb.tobytes())
            made += 1
    print('%d smaller pictures in %s' % (made, folder))


main()
