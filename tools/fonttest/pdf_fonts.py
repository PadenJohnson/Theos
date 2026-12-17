#!/usr/bin/env python3
"""Font programs out of PDFs, as test material for tools/fonttest: each embedded TrueType
(FontFile2) as NAME-N.ttf, each CFF (FontFile3 /Type1C or /CIDFontType0C) as NAME-N.cff,
each OpenType (FontFile3 /OpenType) as NAME-N.otf. Only streams packed with FlateDecode (or
not packed) are taken.

    python3 pdf_fonts.py OUT-FOLDER file.pdf ...
"""
import os, re, sys, zlib

def main():
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    made = 0
    for path in sys.argv[2:]:
        data = open(path, 'rb').read()
        stem = re.sub(r'[^A-Za-z0-9]+', '-', os.path.splitext(os.path.basename(path))[0])[:40]
        for m in re.finditer(rb'(\d+)\s+(\d+)\s+obj\s*<<(.*?)>>\s*stream\r?\n', data, re.S):
            d = m.group(3)
            if b'/Length2' in d:
                continue  # a Type 1 font (FontFile): Theos reads those itself
            if b'/Subtype' in d and re.search(rb'/Subtype\s*/(Type1C|CIDFontType0C)', d):
                ext = 'cff'
            elif re.search(rb'/Subtype\s*/OpenType', d):
                ext = 'otf'
            elif b'/Length1' in d:
                ext = 'ttf'
            else:
                continue
            start = m.end()
            end = data.find(b'endstream', start)
            if end < 0:
                continue
            body = data[start:end].rstrip(b'\r\n')
            if b'/Filter' in d:
                if not re.search(rb'/Filter\s*/FlateDecode', d) and not re.search(rb'/Filter\s*\[\s*/FlateDecode\s*\]', d):
                    continue
                try:
                    body = zlib.decompressobj().decompress(body)
                except zlib.error:
                    continue
            if len(body) < 16:
                continue
            made += 1
            open(os.path.join(out, '%s-%s.%s' % (stem, m.group(1).decode(), ext)), 'wb').write(body)
    print('%d font programs' % made)

main()
