# Credits

Theos is built on:

- [shim](https://github.com/rhboot/shim) for Secure Boot. Theos's own boot loader speaks
  [Limine](https://github.com/limine-bootloader/limine)'s boot protocol (Theos started with
  Limine until December 2026), and its Ed25519 follows [TweetNaCl](https://tweetnacl.cr.yp.to/)
  (public domain).
- [Noto](https://fonts.google.com/noto) fonts by Google (SIL Open Font License) and
  [SCOWL](http://wordlist.aspell.net/) word lists for spelling.
- Desktop photos released as CC0 by photographers on Wikimedia Commons
  ([credits](../assets/wallpapers/CREDITS.md)).
- Demo songs in the public domain from Wikimedia Commons: the United States Marine Band and
  Air Force Band, Musopen, James Brigham (CC0), and Victor recordings by Sergei Rachmaninoff
  (1923) and Paul Whiteman's orchestra with George Gershwin (1924); the list is in
  `tools/make-demo-music.sh` and in CREDITS.txt next to the songs.
- Nineteen e-books in the public domain: sixteen with their pictures from
  [Project Gutenberg](https://www.gutenberg.org) (each with the Project Gutenberg License,
  under which it may be shared freely) and three from
  [Standard Ebooks](https://standardebooks.org) (CC0); the list is in
  `tools/get-demo-books.sh` and in CREDITS.txt next to the books.
- The Family Pack: films, music and photos from [Wikimedia Commons](https://commons.wikimedia.org)
  (public domain or CC0; each file's own page is in CREDITS.txt beside it), carols sung by
  [LibriVox](https://librivox.org)'s volunteers, and children's books from Project Gutenberg;
  the lists are in `tools/make-family-pack.py`.
- The natural voice: [Piper](https://github.com/rhasspy/piper)'s VITS voices (MIT), its
  "Kathleen" voice trained on a CC0 data set; pronunciations from the
  [CMU Pronouncing Dictionary](https://github.com/cmusphinx/cmudict)'s word list as
  [espeak-ng](https://github.com/espeak-ng/espeak-ng) (GPL-3) says them.
- Rust crates Theos used until December 2026, and is grateful for: Isaac Woods'
  [acpi](https://github.com/rust-osdev/acpi) crate (running laptops' battery code: Theos's
  own reader of the firmware's code was checked against its readings on 90 laptops), limine (the boot hand-over), spin (locks), log, noto-sans-mono-bitmap
  (fixed-width letters), x86_64 (the PC processor's tables and instructions), miniz_oxide
  (packing), zune-png and zune-jpeg (reading pictures), jpeg-encoder (writing photos), ruzstd
  (the encyclopedias' files), Yevhenii Reizner's
  [ttf-parser](https://github.com/harfbuzz/ttf-parser) (reading font files: Theos's reader
  was written to give its very answers, from what its sources do) and libm (the
  mathematics library, from musl's, itself from Sun's fdlibm); what they did is Theos's own
  code now. Theos builds nothing from elsewhere today.
- Theos's reader of the firmware's ACPI code (`src/aml/interp`) follows the ACPI
  specification (UEFI Forum) and, where it leaves a choice, what Intel's
  [ACPICA](https://acpica.org) does; ACPICA's `iasl` turned the laptops' tables into text
  to read while checking it.
- Theos's own mathematics (`src/math/real`) stands on others' ideas: exp and log by tables
  of 128 as Szabolcs Nagy made them for Arm's optimized-routines; correctly rounded single
  precision checked on every input, as the [CORE-MATH](https://core-math.gitlabpages.inria.fr/)
  project (Paul Zimmermann and others) does it; exact products by Dekker and Veltkamp's
  splitting; large angles reduced by Payne and Hanek's method; and its tables and
  polynomials worked out with Fredrik Johansson's [mpmath](https://mpmath.org) (BSD), which
  also settles the hardest cases in its tests.
- The [Independent JPEG Group](https://ijg.org)'s libjpeg (and libjpeg-turbo, which carries
  it on): Theos's JPEG reader and writer do each step as it does (its whole-number
  transforms, its colour sums, its ways of bringing colour up and down to full and half
  detail, its recipe for shortening long codes), so as to give the same pixels and files.
  Its code isn't in Theos; the arithmetic is written anew from what it does.
- The vault cuts files where their content says by Wen Xia and others' FastCDC ("FastCDC: a
  Fast and Efficient Content-Defined Chunking Approach for Data Deduplication", USENIX ATC
  2016): its gear hash and its two tests either side of the average. Its code isn't in
  Theos; the method is written anew.
- Keyboard layouts from [xkeyboard-config](https://www.freedesktop.org/wiki/Software/XKeyboardConfig/)
  (MIT-style licences), the layouts every Linux desktop uses.
- Laptop ACPI tables shared through the [Linux hardware database](https://github.com/linuxhw/ACPI),
  which the battery code is checked against.
- Reference: the [nouveau](https://nouveau.freedesktop.org/) project's work on NVIDIA hardware,
  Linux's drivers for how hardware behaves (and Linux's page table isolation, whose way of
  switching by CR3's bit 12 Theos's follows), and FFmpeg, which every decoder is checked
  against.

The video in the screenshots is Steamboat Willie (1928), public domain in the United States
since 2024.
