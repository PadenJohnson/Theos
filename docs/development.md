# Developing Theos

Theos is a single Rust crate built for its own bare-metal target,
[`x86_64-theos.json`](../x86_64-theos.json), and started by its own boot loader
([`loader/`](../loader), below). The drivers and the desktop run in the kernel; nearly all
the apps are programs of their own ([`apps/`](../apps)), which the kernel carries inside
its file and runs each in its own address space. Two of those apps, and whatever a person
writes on Theos, are in Bravo, Theos's own language, not Rust (`src/bravo`).

The same crate also builds for 64-bit ARM (the Raspberry Pi 4) with Rust's own
`aarch64-unknown-none` target: `cargo build --release --target aarch64-unknown-none`. What's
different there is in `src/arch/aarch64/` (see [hardware.md](hardware.md#64-bit-arm-and-the-raspberry-pi-4-2026-12-01)).

The PC target is Rust's `x86_64-unknown-none` with the processor's floating-point and vector unit
(SSE2) in use instead of software floating point: decoding sound, pictures and fonts runs many
times faster. Every core switches the unit on first thing (`kmain` and `ap_entry`), and AVX2 as
well where the processor has it (`cpu::enable_simd`); every interrupt saves the unit's
state on its way in (`x86.rs`). The standard library's `core` is built for it from source (`build-std` in
`.cargo/config.toml`, which is why `rust-toolchain.toml` asks for `rust-src`).

## Contents

By subject; within a subject, in the order things were built unless it says otherwise. (A
new section goes at the end of its subject, and into this list. Until 16 December 2026
the notes were in order of date, newest first, so "above" and "below" in an older section
may point the other way now.)

**Building, trying and releasing**

- [The name (2026-12-11)](#the-name-2026-12-11)
- [What you need](#what-you-need)
- [Commands](#commands)
- [Testing in QEMU](#testing-in-qemu)
- [The pre-push hook](#the-pre-push-hook)
- [Trying it on a real PC](#trying-it-on-a-real-pc)
- [The boot loader (2026-12-11)](#the-boot-loader-2026-12-11)
- [The Family Pack in the images (2026-12-11)](#the-family-pack-in-the-images-2026-12-11)
- [A small image; encyclopedias kept or updated over USB (2026-12-13)](#a-small-image-encyclopedias-kept-or-updated-over-usb-2026-12-13)
- [Installed on the disk; deleting; bigger USB transfers; HDMI tries (2026-12-13)](#installed-on-the-disk-deleting-bigger-usb-transfers-hdmi-tries-2026-12-13)
- [Big files after installing; HDMI read-back (2026-12-13, later)](#big-files-after-installing-hdmi-read-back-2026-12-13-later)
- [Where a push's time goes (2026-12-19)](#where-a-pushs-time-goes-2026-12-19)
- [The kernel without overflow checks, tried (2026-12-22, late)](#the-kernel-without-overflow-checks-tried-2026-12-22-late)
- [How it feels, measured (2026-12-23)](#how-it-feels-measured-2026-12-23)
- [An update that can't break the computer (2026-12-23)](#an-update-that-cant-break-the-computer-2026-12-23)
- [What a long turn went on, and a test machine that can be timed (2026-12-23, later)](#what-a-long-turn-went-on-and-a-test-machine-that-can-be-timed-2026-12-23-later)

**What everything is built on**

- [The mathematics core](#the-mathematics-core)
- [Drawing quickly, memory and the graphics card](#drawing-quickly-memory-and-the-graphics-card)
- [The look: glass, light and motion](#the-look-glass-light-and-motion)
- [Sharp at the larger sizes: a program's paper, and eleven more apps (2026-12-16, evening)](#sharp-at-the-larger-sizes-a-programs-paper-and-eleven-more-apps-2026-12-16-evening)
- [Locking things (2026-12-15)](#locking-things-2026-12-15)
- [Fewer pieces from elsewhere: the boot hand-over, locks, logging, fixed-width letters (2026-12-16, evening)](#fewer-pieces-from-elsewhere-the-boot-hand-over-locks-logging-fixed-width-letters-2026-12-16-evening)
- [The PC's processor: one way in for every interrupt (2026-12-16, night)](#the-pcs-processor-one-way-in-for-every-interrupt-2026-12-16-night)
- [Packing, PNG and JPEG: Theos's own (2026-12-16, late)](#packing-png-and-jpeg-theoss-own-2026-12-16-late)
- [Font files: Theos's own reader (2026-12-16, last)](#font-files-theoss-own-reader-2026-12-16-last)
- [Functions of a real number: Theos's own (2026-12-17)](#functions-of-a-real-number-theoss-own-2026-12-17)
- [The ACPI reader: Theos's own (2026-12-17)](#the-acpi-reader-theoss-own-2026-12-17)
- [Smaller numbers, the second step: the natural voice in 16 bits, and what wasn't worth it (2026-12-18)](#smaller-numbers-the-second-step-the-natural-voice-in-16-bits-and-what-wasnt-worth-it-2026-12-18)
- [The voice's tensors: fused, on every core, packed once (2026-12-18, later)](#the-voices-tensors-fused-on-every-core-packed-once-2026-12-18-later)
- [The first sound sooner: the voice a stretch at a time (2026-12-18, evening)](#the-first-sound-sooner-the-voice-a-stretch-at-a-time-2026-12-18-evening)

**Apps**

- [Apps that run separately (`apps/`)](#apps-that-run-separately-apps)
- [Fewer apps, each in one place (2026-12-12)](#fewer-apps-each-in-one-place-2026-12-12)
- [Photos and Videos open at once; the slideshow's choices; shim (2026-12-12, later)](#photos-and-videos-open-at-once-the-slideshows-choices-shim-2026-12-12-later)
- [Writer and Spreadsheets (2026-12-08)](#writer-and-spreadsheets-2026-12-08)
- [Discover: learning for children, and its own zstd (2026-12-16, night)](#discover-learning-for-children-and-its-own-zstd-2026-12-16-night)
- [Zooming in on photos, and the volume on the taskbar (2026-12-17, late)](#zooming-in-on-photos-and-the-volume-on-the-taskbar-2026-12-17-late)
- [The vault: kept once, packed, locked if wanted (2026-12-19, evening)](#the-vault-kept-once-packed-locked-if-wanted-2026-12-19-evening)

**Bravo, in the order it was built**

- [A language for apps: Bravo (2026-12-14)](#a-language-for-apps-bravo-2026-12-14)
- [Bravo's editor and the Terminal (2026-12-14, later)](#bravos-editor-and-the-terminal-2026-12-14-later)
- [Bravo's sub-languages (2026-12-14, later still)](#bravos-sub-languages-2026-12-14-later-still)
- [Bravo reaching the world: ask, store, time, sound (2026-12-14, evening)](#bravo-reaching-the-world-ask-store-time-sound-2026-12-14-evening)
- [A Bravo program as an app (2026-12-14, night)](#a-bravo-program-as-an-app-2026-12-14-night)
- [Bigger Bravo programs, and the guide in Theos (2026-12-14, late)](#bigger-bravo-programs-and-the-guide-in-theos-2026-12-14-late)
- [Bravo as instructions, and tasks (2026-12-15, later)](#bravo-as-instructions-and-tasks-2026-12-15-later)
- [Bravo on every core (2026-12-15, night)](#bravo-on-every-core-2026-12-15-night)
- [Machine code from Bravo's instructions (2026-12-15, last)](#machine-code-from-bravos-instructions-2026-12-15-last)
- [More in an app's window (2026-12-15, after the three)](#more-in-an-apps-window-2026-12-15-after-the-three)
- [The rest of what an app needs: more windows, a box to write in, sliders, pictures, the pointer held (2026-12-15, night)](#the-rest-of-what-an-app-needs-more-windows-a-box-to-write-in-sliders-pictures-the-pointer-held-2026-12-15-night)
- [A Bravo program a line at a time (2026-12-15, late)](#a-bravo-program-a-line-at-a-time-2026-12-15-late)
- [Calls, and counted values, in machine code (2026-12-15, last of the day)](#calls-and-counted-values-in-machine-code-2026-12-15-last-of-the-day)
- [The Calculator in Bravo, and what Bravo needed for it (2026-12-16)](#the-calculator-in-bravo-and-what-bravo-needed-for-it-2026-12-16)
- [The Game Studio, in Bravo (2026-12-16, later)](#the-game-studio-in-bravo-2026-12-16-later)
- [`for each change` in machine code, and `machine` (2026-12-16, afternoon)](#for-each-change-in-machine-code-and-machine-2026-12-16-afternoon)
- [The kernel into Bravo: the first part, and what the compiler learned (2026-12-18, night)](#the-kernel-into-bravo-the-first-part-and-what-the-compiler-learned-2026-12-18-night)
- [Small functions written in, and lists in machine code (2026-12-18, last)](#small-functions-written-in-and-lists-in-machine-code-2026-12-18-last)
- [Whole numbers kept in registers (2026-12-18, after that)](#whole-numbers-kept-in-registers-2026-12-18-after-that)
- [A loop's own values kept from round to round (2026-12-18, then)](#a-loops-own-values-kept-from-round-to-round-2026-12-18-then)
- [Instructions on the kept registers themselves (2026-12-19)](#instructions-on-the-kept-registers-themselves-2026-12-19)
- [Lists of bytes, a byte each (2026-12-19, later)](#lists-of-bytes-a-byte-each-2026-12-19-later)
- [Made ready once: Bravo programs kept, machine code and all (2026-12-19, night)](#made-ready-once-bravo-programs-kept-machine-code-and-all-2026-12-19-night)
- [Lists of 16- and 32-bit numbers (2026-12-19, late night)](#lists-of-16--and-32-bit-numbers-2026-12-19-late-night)
- [The Clock in Bravo (2026-12-19, last)](#the-clock-in-bravo-2026-12-19-last)
- [Bravo inside the kernel: the EDID reader first (2026-12-19, after the Clock)](#bravo-inside-the-kernel-the-edid-reader-first-2026-12-19-after-the-clock)
- [What the EDID reader taught the compiler, and the alarms in Bravo (2026-12-19, last of the day)](#what-the-edid-reader-taught-the-compiler-and-the-alarms-in-bravo-2026-12-19-last-of-the-day)
- [The days and the sky in Bravo: holidays, daylight saving, the towns, the sun and the moon (2026-12-20)](#the-days-and-the-sky-in-bravo-holidays-daylight-saving-the-towns-the-sun-and-the-moon-2026-12-20)
- [The keys in Bravo: the 40 keyboard layouts and what each key types (2026-12-20)](#the-keys-in-bravo-the-40-keyboard-layouts-and-what-each-key-types-2026-12-20)
- [The SMBIOS reader in Bravo (2026-12-20, after the keys)](#the-smbios-reader-in-bravo-2026-12-20-after-the-keys)
- [Shorter machine code, cheaper calls, and values made by Rust for machine code (2026-12-20, later)](#shorter-machine-code-cheaper-calls-and-values-made-by-rust-for-machine-code-2026-12-20-later)
- [Records for answers, records added to lists, and Rust letting go for machine code (2026-12-20, last)](#records-for-answers-records-added-to-lists-and-rust-letting-go-for-machine-code-2026-12-20-last)
- [Fields held through loops, steps written out, and shorter instructions (2026-12-20, after)](#fields-held-through-loops-steps-written-out-and-shorter-instructions-2026-12-20-after)
- [Six more parts in Bravo: Later.txt, People.txt, contacts, the sensors, the battery and spelling (2026-12-20, last)](#six-more-parts-in-bravo-latertxt-peopletxt-contacts-the-sensors-the-battery-and-spelling-2026-12-20-last)
- [Seven more parts in Bravo: slips of the fingers, the search, Notes, the Calendar, the processor, the temperatures and the screen's brightness (2026-12-20, later still)](#seven-more-parts-in-bravo-slips-of-the-fingers-the-search-notes-the-calendar-the-processor-the-temperatures-and-the-screens-brightness-2026-12-20-later-still)
- [What slows Bravo, measured; and five more parts: the firmware's devices and tables, the network's words, email's headers and the settings (2026-12-20, last of all)](#what-slows-bravo-measured-and-five-more-parts-the-firmwares-devices-and-tables-the-networks-words-emails-headers-and-the-settings-2026-12-20-last-of-all)
- [Values, measured as the kernel runs them; lists that start with room (2026-12-20, night)](#values-measured-as-the-kernel-runs-them-lists-that-start-with-room-2026-12-20-night)
- [Notes, Contacts and the Calendar in Bravo (2026-12-20, night)](#notes-contacts-and-the-calendar-in-bravo-2026-12-20-night)
- [The spreadsheet's formulas in Bravo (2026-12-21)](#the-spreadsheets-formulas-in-bravo-2026-12-21)
- [Songs' tags and photos' EXIF in Bravo (2026-12-21)](#songs-tags-and-photos-exif-in-bravo-2026-12-21)
- [The FAT family's reading in Bravo (2026-12-21)](#the-fat-familys-reading-in-bravo-2026-12-21)
- [The ACPI interpreter in Bravo (2026-12-21)](#the-acpi-interpreter-in-bravo-2026-12-21)
- [Machine code for what the kernel's parts do most (2026-12-21, later)](#machine-code-for-what-the-kernels-parts-do-most-2026-12-21-later)
- [The rest of what kept the parts in the interpreter (2026-12-21, night)](#the-rest-of-what-kept-the-parts-in-the-interpreter-2026-12-21-night)
- [The FAT family's writing in Bravo (2026-12-21, night)](#the-fat-familys-writing-in-bravo-2026-12-21-night)
- [Machine code that needn't be left (2026-12-21, late)](#machine-code-that-neednt-be-left-2026-12-21-late)
- [NTFS's reading in Bravo (2026-12-22)](#ntfss-reading-in-bravo-2026-12-22)
- [Frames that cost what they use (2026-12-22, later)](#frames-that-cost-what-they-use-2026-12-22-later)
- [ext2/3/4's reading in Bravo (2026-12-22, night)](#ext234s-reading-in-bravo-2026-12-22-night)
- [The songs' tags, looked at for speed (2026-12-22, night)](#the-songs-tags-looked-at-for-speed-2026-12-22-night)
- [A part's answer handed to Rust as it is (2026-12-22, late night)](#a-parts-answer-handed-to-rust-as-it-is-2026-12-22-late-night)
- [ext2/3/4's writing in Bravo (2026-12-22, last)](#ext234s-writing-in-bravo-2026-12-22-last)
- [Machine code: which places are read again, said exactly (2026-12-22, evening)](#machine-code-which-places-are-read-again-said-exactly-2026-12-22-evening)
- [The processor's own instructions as words of `machine` (2026-12-22, night)](#the-processors-own-instructions-as-words-of-machine-2026-12-22-night)
- [A Bravo app as it was (2026-12-23, early afternoon)](#a-bravo-app-as-it-was-2026-12-23-early-afternoon)
- [Shaders written in Bravo, drawn by the processor (2026-12-23, afternoon)](#shaders-written-in-bravo-drawn-by-the-processor-2026-12-23-afternoon)
- [The processor's own code for a shader, made by a code maker written in Bravo (2026-12-23, late afternoon)](#the-processors-own-code-for-a-shader-made-by-a-code-maker-written-in-bravo-2026-12-23-late-afternoon)
- [A PC's processor's own code for a shader, and a picture lookup that can't stop an app (2026-12-23, evening)](#a-pcs-processors-own-code-for-a-shader-and-a-picture-lookup-that-cant-stop-an-app-2026-12-23-evening)
- [The Clock as it was: a timer and a stopwatch that go on without it (2026-12-23, night, later)](#the-clock-as-it-was-a-timer-and-a-stopwatch-that-go-on-without-it-2026-12-23-night-later)
- [Whole file systems in Bravo: CDs, DVDs, the Mac's and Windows' drives, partition tables (2026-12-24)](#whole-file-systems-in-bravo-cds-dvds-the-macs-and-windows-drives-partition-tables-2026-12-24)
- [Reading aloud's words in Bravo (2026-12-24, night)](#reading-alouds-words-in-bravo-2026-12-24-night)
- [Linux's drives in Bravo from end to end, written as well as read (2026-12-24, morning)](#linuxs-drives-in-bravo-from-end-to-end-written-as-well-as-read-2026-12-24-morning)
- [FAT and exFAT in Bravo from end to end: sticks, cards and Theos's own storage (2026-12-24, afternoon)](#fat-and-exfat-in-bravo-from-end-to-end-sticks-cards-and-theoss-own-storage-2026-12-24-afternoon)
- [Keyboards, mice, touchpads and controllers in Bravo (2026-12-24, evening)](#keyboards-mice-touchpads-and-controllers-in-bravo-2026-12-24-evening)
- [PDF files in Bravo: the way round one, its locks, and saving (2026-12-24, night)](#pdf-files-in-bravo-the-way-round-one-its-locks-and-saving-2026-12-24-night)
- [The parts' machine code, in less than half the space (2026-12-24, late)](#the-parts-machine-code-in-less-than-half-the-space-2026-12-24-late)
- [What needn't be asked of Rust (2026-12-24, last)](#what-neednt-be-asked-of-rust-2026-12-24-last)
- [BitLocker's unlocking and audio CDs in Bravo: every file system now (2026-12-25)](#bitlockers-unlocking-and-audio-cds-in-bravo-every-file-system-now-2026-12-25)
- [The Settings window's pages in Bravo (2026-12-25, afternoon)](#the-settings-windows-pages-in-bravo-2026-12-25-afternoon)
- [Fax pictures in Bravo: the first of PDF drawing (2026-12-25, evening)](#fax-pictures-in-bravo-the-first-of-pdf-drawing-2026-12-25-evening)
- [A page's streams unpacked in Bravo, and what it costs (2026-12-25, night)](#a-pages-streams-unpacked-in-bravo-and-what-it-costs-2026-12-25-night)
- [The Files window drawn by a part (2026-12-25, late)](#the-files-window-drawn-by-a-part-2026-12-25-late)
- [A list of bytes kept in a register round a loop, and numbers read out of bytes in one instruction (2026-12-26)](#a-list-of-bytes-kept-in-a-register-round-a-loop-and-numbers-read-out-of-bytes-in-one-instruction-2026-12-26)
- [Films' and songs' files read in Bravo: MP4 and MOV first (2026-12-26)](#films-and-songs-files-read-in-bravo-mp4-and-mov-first-2026-12-26)
- [MKV and WebM films read in Bravo (2026-12-26, evening)](#mkv-and-webm-films-read-in-bravo-2026-12-26-evening)
- [Pinch, a cook book written in Bravo, and the words on a PDF's pages (2026-12-26, night)](#pinch-a-cook-book-written-in-bravo-and-the-words-on-a-pdfs-pages-2026-12-26-night)
- [Dictation: a small network that listens, written in Bravo on the maths core's sums (2026-12-27)](#dictation-a-small-network-that-listens-written-in-bravo-on-the-maths-cores-sums-2026-12-27)
- [PDF colour functions in Bravo (2026-12-27, later)](#pdf-colour-functions-in-bravo-2026-12-27-later)
- [Films' files in Bravo: AVI (2026-12-27, last)](#films-files-in-bravo-avi-2026-12-27-last)
- [Listening with a network that has heard more kinds of speech: Moonshine, in Bravo (2026-12-27, afternoon)](#listening-with-a-network-that-has-heard-more-kinds-of-speech-moonshine-in-bravo-2026-12-27-afternoon)
- [PDF Type 1 fonts in Bravo (2026-12-27, late afternoon)](#pdf-type-1-fonts-in-bravo-2026-12-27-late-afternoon)
- [Bravo's machine code made quicker: where the time goes, and rounding to 32 bits as a sum (2026-12-27, towards evening)](#bravos-machine-code-made-quicker-where-the-time-goes-and-rounding-to-32-bits-as-a-sum-2026-12-27-towards-evening)
- [Bravo's machine code made quicker, the second step: lists emptied where they are, `maths`'s words called straight, a pile's top taken off (2026-12-27, evening)](#bravos-machine-code-made-quicker-the-second-step-lists-emptied-where-they-are-mathss-words-called-straight-a-piles-top-taken-off-2026-12-27-evening)
- [Every part against its Rust again, and what machine code asks Rust for (2026-12-28)](#every-part-against-its-rust-again-and-what-machine-code-asks-rust-for-2026-12-28)
- [What a PDF's fonts say, in Bravo, with letters with accents put right; and a font cut down for a new PDF (2026-12-28)](#what-a-pdfs-fonts-say-in-bravo-with-letters-with-accents-put-right-and-a-font-cut-down-for-a-new-pdf-2026-12-28)
- [Texts in Bravo's machine code: written out, compared, emptied and joined without the interpreter (2026-12-28, towards morning)](#texts-in-bravos-machine-code-written-out-compared-emptied-and-joined-without-the-interpreter-2026-12-28-towards-morning)
- [Scanned pages at the old speed again, and `abs` and a minus sign as sums (2026-12-28, morning)](#scanned-pages-at-the-old-speed-again-and-abs-and-a-minus-sign-as-sums-2026-12-28-morning)
- [A try on the laptop: started by UEFI; Photos stopped, the menu's box to type in, and what the second screen's engine drops (2026-12-28, midday)](#a-try-on-the-laptop-started-by-uefi-photos-stopped-the-menus-box-to-type-in-and-what-the-second-screens-engine-drops-2026-12-28-midday)
- [The second screen lit on the laptop, with rows of older pictures left in it; blank pages in the PDF app (2026-12-28, afternoon)](#the-second-screen-lit-on-the-laptop-with-rows-of-older-pictures-left-in-it-blank-pages-in-the-pdf-app-2026-12-28-afternoon)
- [The save to the stick that couldn't, the screens dragged into place, the recommended resolution, and the monitor's picture looked at from inside (2026-12-28, later afternoon)](#the-save-to-the-stick-that-couldnt-the-screens-dragged-into-place-the-recommended-resolution-and-the-monitors-picture-looked-at-from-inside-2026-12-28-later-afternoon)
- [The second screen's five copies and the chip's two orders of memory; the Terminal's tests listed and found (2026-12-28, evening)](#the-second-screens-five-copies-and-the-chips-two-orders-of-memory-the-terminals-tests-listed-and-found-2026-12-28-evening)
- [Secure Boot approved once for each PC: the boot loader signed with Theos's key (2026-12-28, night)](#secure-boot-approved-once-for-each-pc-the-boot-loader-signed-with-theoss-key-2026-12-28-night)
- [The windows into Bravo, a first piece: the dragging of Display's screens (2026-12-28, late)](#the-windows-into-bravo-a-first-piece-the-dragging-of-displays-screens-2026-12-28-late)
- [A press in Settings is the part's; a monitor plugged in later told by the chip's interrupt (2026-12-28, last thing)](#a-press-in-settings-is-the-parts-a-monitor-plugged-in-later-told-by-the-chips-interrupt-2026-12-28-last-thing)
- [The Settings window drawn by its part, and one piece of Rust that draws for every such window (2026-12-29, small hours)](#the-settings-window-drawn-by-its-part-and-one-piece-of-rust-that-draws-for-every-such-window-2026-12-29-small-hours)
- [A walk through the apps: one thing done in each, and come back for (2026-12-29, small hours)](#a-walk-through-the-apps-one-thing-done-in-each-and-come-back-for-2026-12-29-small-hours)
- [A blank page of its own kind in the PDF app (2026-12-29, small hours)](#a-blank-page-of-its-own-kind-in-the-pdf-app-2026-12-29-small-hours)
- [The PDF window's frame drawn and pressed by a part the docs program carries, its buttons on as many lines as they need (2026-12-29, early morning)](#the-pdf-windows-frame-drawn-and-pressed-by-a-part-the-docs-program-carries-its-buttons-on-as-many-lines-as-they-need-2026-12-29-early-morning)
- [What each press in the PDF window comes to, said by its part (2026-12-29, morning)](#what-each-press-in-the-pdf-window-comes-to-said-by-its-part-2026-12-29-morning)
- [Four more walks: Mail, Discover, Pinch, Show me how (2026-12-29, morning)](#four-more-walks-mail-discover-pinch-show-me-how-2026-12-29-morning)
- [The laptop's log of 29 December, the hot-plug watcher mended, a current shim, and Secure Boot kept as simple as it can be (2026-12-29, forenoon)](#the-laptops-log-of-29-december-the-hot-plug-watcher-mended-a-current-shim-and-secure-boot-kept-as-simple-as-it-can-be-2026-12-29-forenoon)

**Games and 3D**

- [The games in 3D](#the-games-in-3d)
- [The Experiments in 3D (2026-12-08)](#the-experiments-in-3d-2026-12-08)
- [A pool (2026-12-11)](#a-pool-2026-12-11)
- [Smoother edges, shadows, contact shading in 3D (2026-12-14)](#smoother-edges-shadows-contact-shading-in-3d-2026-12-14)
- [3D speed (2026-12-14, later)](#3d-speed-2026-12-14-later)
- [The game layer, and Bravo's `game` and `game3d` (2026-12-15)](#the-game-layer-and-bravos-game-and-game3d-2026-12-15)
- [Things joined in a game (2026-12-15, evening)](#things-joined-in-a-game-2026-12-15-evening)
- [Smaller numbers where a computer gains: the grain filter in 16 bits (2026-12-17, late)](#smaller-numbers-where-a-computer-gains-the-grain-filter-in-16-bits-2026-12-17-late)
- [A beach that looks more real (2026-12-17, late)](#a-beach-that-looks-more-real-2026-12-17-late)

**Graphics cards, screens and boards**

- [More NVIDIA cards: HDMI and Turing (2026-12-13, later)](#more-nvidia-cards-hdmi-and-turing-2026-12-13-later)
- [Two screens at start: the loader's black screen (2026-12-13, last)](#two-screens-at-start-the-loaders-black-screen-2026-12-13-last)
- [NVIDIA: the laptop's dark HDMI, and sound over HDMI (2026-12-15)](#nvidia-the-laptops-dark-hdmi-and-sound-over-hdmi-2026-12-15)
- [Raspberry Pi 5 (2026-12-13)](#raspberry-pi-5-2026-12-13)
- [More from the firmware: processors, temperatures, fans, interrupts (2026-12-17, later)](#more-from-the-firmware-processors-temperatures-fans-interrupts-2026-12-17-later)
- [Devices that wake Theos, and a check of this computer (2026-12-17, evening)](#devices-that-wake-theos-and-a-check-of-this-computer-2026-12-17-evening)
- [Theos's memory out of apps' reach, devices kept to it, sound by interrupt, waking by deadline, Secure Boot said (2026-12-17, night)](#theoss-memory-out-of-apps-reach-devices-kept-to-it-sound-by-interrupt-waking-by-deadline-secure-boot-said-2026-12-17-night)
- [NVIDIA: the laptop's HDMI, the base channel's picture (2026-12-17, late)](#nvidia-the-laptops-hdmi-the-base-channels-picture-2026-12-17-late)
- [The E6530's log of 19 December: 3D on its chip, and the graphics clock (2026-12-19)](#the-e6530s-log-of-19-december-3d-on-its-chip-and-the-graphics-clock-2026-12-19)
- [Installed on the E6530, its stick unseen; the clock helps 3D (2026-12-19, night)](#installed-on-the-e6530-its-stick-unseen-the-clock-helps-3d-2026-12-19-night)
- [The stick found on the E6530; Try again for a device that won't be set up (2026-12-19, last)](#the-stick-found-on-the-e6530-try-again-for-a-device-that-wont-be-set-up-2026-12-19-last)
- [Simpler for a home computer: VT-d, writing to Mac drives and the 32-bit UEFI start taken out (2026-12-22)](#simpler-for-a-home-computer-vt-d-writing-to-mac-drives-and-the-32-bit-uefi-start-taken-out-2026-12-22)
- [A screen that stands on its side: the Steam Deck's first stage (2026-12-23)](#a-screen-that-stands-on-its-side-the-steam-decks-first-stage-2026-12-23)
- [The E6530's log of 23 December: what it settled, a pointer that stood still, and a beach at 7 pictures a second (2026-12-23, night)](#the-e6530s-log-of-23-december-what-it-settled-a-pointer-that-stood-still-and-a-beach-at-7-pictures-a-second-2026-12-23-night)
- [The E6530 won't start by UEFI: old firmware's faults, and a loader that says where it is (2026-12-23, night, last)](#the-e6530-wont-start-by-uefi-old-firmwares-faults-and-a-loader-that-says-where-it-is-2026-12-23-night-last)

## The E6530 won't start by UEFI: old firmware's faults, and a loader that says where it is (2026-12-23, night, last)

The stick came back from the Latitude E6530 with two photos. Chosen under UEFI with Secure
Boot on: shim's blue box, "Verification failed: (0x1A) Security Violation". With Secure Boot
off: a lit, black screen for good. By BIOS the same stick starts Theos in 4.6 s.

**The blue box is meant to be there**, once: the stick's loader was replaced that morning,
and a computer with Secure Boot on asks once to accept a new one
([real-pc-guide.md](real-pc-guide.md#the-first-time-with-secure-boot-on-once-per-pc)).

**The black screen is a fault, and an old one.** The logs can't say how they were started
before 17 December, but each says how much memory Theos could use and (since the 9th) how
much it and its loader held; the two together are 16,285 or 16,286 MiB in all 18 of that
laptop's starts whose logs say both, from 11 to 23 December, and the last is known to be a start by
BIOS (the loader says when it's UEFI). So they were all by BIOS, and **no start of Theos by
UEFI on that laptop has ever been seen**; that it should start so was said here earlier the
same day, and was wrong. Its firmware was made for a computer of 2012, among the first with
UEFI.

**What an old firmware chokes on.** The test machine's firmware is a new and careful one.
Reading the loader's way through UEFI, five things in it are asking for trouble on an old
one, and `tools/oldfirmware` puts each of them into the test machine's firmware before it
starts the loader:

| The firmware's fault | The stick's loader | The new one |
|---|---|---|
| Never comes back from being left once memory of a type of the loader's own (0x80000000 and up) was taken. UEFI allows such types; another loader's author [met just this](https://stackoverflow.com/questions/67425959) with the very number Theos used | black for good | starts Theos |
| Never comes back from reading more than 1 MB of a file in one go (Linux reads 1 MB at a time for that reason). Theos's kernel is 44 MB | black for good | starts Theos |
| The keyboard always has a key waiting, one that says nothing | black for good | starts Theos |
| The screen is still in its text mode though a picture is named: it's only shown once a mode has been set | Theos runs, the screen is stripes | the picture |
| Gives memory above 4 GB, where its drives' controllers can't put what's read | gives up, back to the firmware | starts Theos |

All five at once: the new loader brings Theos to its desktop. **Which of them the laptop
has, if it's one of these at all, isn't known**: the test machine can only have the faults
it's given.

**What the loader does now.** It takes ordinary loader's memory and keeps its own list of
what in it is the kernel's; reads files 1 MB at a time; takes memory below 4 GB while there
is some; doesn't count a key that says nothing, and looks at 64 at the most; and sets each
screen's mode, the one it's in included.

**And it says where it is** (`loader/src/trail.rs`), so that the next black screen isn't a
riddle. While the firmware can write, one line: "Starting Theos: reading it, 12 of 43 MB".
From when the screen is Theos's, squares in its lower left corner, one more for each step:
1 the screen is set, 2 about to leave the firmware, 3 out of it, 4 the kernel has begun,
5 its memory is ready, 6 it knows the computer; then the boot screen covers them. Red ones:
the loader made a mistake and can't go on. And on a stick that's being tried, each step
with its time is written into `boot/loader.txt`, this start's and the one before it. The
file is put there by `tools/update-stick.sh` with a new loader and copied out with the
logs; where there's none, nothing is written.

**The pointer, again.** The same log showed that the pause every four seconds was cut from
90 ms to 30, not to 3: `(I2C pin 4): nothing in 30007 us`, and the same for 5 and 6. The
account above was wrong in one thing: those sockets do take the first byte at once, and only
then never answer, and the waits after the first step were still 20 and 10 ms. The short
limit now holds at every step. Not tried on it; the next log should say 3,000 to 4,000 at
the most.

**Checked** (test machine): the five faults one by one and together, with the stick's own
loader and kernel for comparison; Secure Boot with the blue box and its approval gone
through by the keys, then the desktop; the Raspberry Pi's loader (the same code) to the
desktop, as quick as before; the BIOS loader builds and does what it did. **Not tried**: on
the laptop, or any real computer.

# Building, trying and releasing

## The name (2026-12-11)

Theos was SimpleOS (the project, the boot screen and the README) and Solon (the kernel and
everything inside the code) until 11 December 2026, when both became Theos: the crate, the
targets (`x86_64-theos.json`, `apps/x86_64-theos-app.json`), the log's `theos:` lines, the
images (`dist/theos.img`, `theos-usb`), the sticks' labels (THEOSBOOT, THEOS), the log on
the stick (THEOSLOG.TXT), the backup folder ("Theos Backup"), the cache folders the tools use
(`~/.cache/theos-*`) and the repository (github.com/PadenJohnson/Theos; GitHub sends the old
address on to it). What was already out there goes on working, so a few things keep or
still accept the old name:

- Sticks labelled SOLONBOOT and SOLON are found and updated (`tools/update-stick.sh`; Theos
  itself finds its storage by the partition's type, not its label) and their labels left as
  they are; their SOLONLOG.TXT is kept with the new log. (To give such a stick the new
  names, as was done for the first one on 16 December 2026 when its owner asked: with
  both partitions unmounted, `busctl --system call org.freedesktop.UDisks2
  /org/freedesktop/UDisks2/block_devices/sdX1 org.freedesktop.UDisks2.Filesystem SetLabel
  'sa{sv}' THEOSBOOT 0`, the same with `sdX2` and `THEOS`, and `...Partition SetName
  'sa{sv}' "Theos boot" 0` and `"Theos Library" 0` for the partitions' own names. Only
  the names change: every file was the same size before and after.)
- A drive with a "Solon Backup" folder and no "Theos Backup" is backed up to and restored
  from that folder.
- A resolution being tried, noted in the boot settings as `# solon-trial`, is still found.
- The library's GPT partition type still ends in the bytes "SOLONL" (it's how libraries
  already made are found; it's never shown).
- The kernel's build tag was `SOLON-KERNEL:`. Since 16 December 2026 a kernel carries it
  twice, as `THEOS-KERNEL:` and under the old name, and an update is known by either:
  computers set up before look for the old one in an update, and know both after their
  first. The old one can be dropped when none of those is left.
- The ACPI test tables (`tools/acpitest/tests/`) are compiled AML whose OEM ID is "SOLON",
  and the test writes the same into its own tables.

## What you need

- Rust: the nightly toolchain (with its source, for `build-std`) is picked automatically
  from `rust-toolchain.toml`. The first build compiles `core` too and takes a few minutes.
- QEMU with OVMF (UEFI firmware), and python3 for the test scripts.
  - Linux (including a Raspberry Pi): `qemu-system-x86`, `ovmf`, `python3`. On a Pi, QEMU
    emulates the PC in software, so booting takes about 25 seconds.
  - Windows: QEMU for Windows; the PowerShell scripts (`run.ps1`, `test.ps1`) find it.
  - For the ARM build (`./test.sh --arm`): `qemu-system-arm` and `qemu-efi-aarch64` (AAVMF).
    On a Raspberry Pi 4 or 5 running Linux, QEMU uses KVM and Theos boots in seconds.
- Nothing else: the boot loader is built with the rest (`loader/`, its own workspace; the
  first build compiles `core` for each of its four targets). Building a release image makes
  a key for signing kernels the first time (see [The boot loader](#the-boot-loader-2026-12-11)).

## Commands

| Command | What it does |
|---|---|
| `./run.sh` / `.\run.ps1` | Build and run in a QEMU window with the sample photos |
| `./test.sh` / `.\test.ps1` | Build and boot headless; drives the mouse and keyboard, takes screenshots, checks the log |
| `tools/make-usb.sh` / `.\tools\make-usb.ps1` | Build the real-PC USB files and disk image into `dist/` |
| `tools/make-usb.sh --pi` / `.\tools\make-usb.ps1 -Pi` | The same for a Raspberry Pi 4: `dist/theos-pi-usb/` and `dist/theos-pi.img` |
| `tools/get-pi-firmware.sh` | Download the Raspberry Pi 4's UEFI firmware once (`make-usb --pi` uses it) |
| `tools/publish-usb.sh` | Upload `dist/` to the GitHub release `latest` (run by the pre-push hook) |
| `tools/update-stick.sh` | Put the new Theos on a plugged-in Theos stick (run by the pre-push hook) |
| `tools/get-steamboat-willie.sh` | Download a public-domain test video and copy it onto a Theos stick |
| `tools/make-demo-music.sh` | Make the seven public-domain demo songs (one in each format Music plays) that `make-usb` puts on the stick; needs curl and FFmpeg |
| `.\tools\make-samples.ps1` | Regenerate the sample photos |

Host tools (each its own crate under `tools/`, built for the computer you work on, e.g.
`cargo build --release --target aarch64-unknown-linux-gnu` on a Pi):

| Tool | What it checks or makes |
|---|---|
| `tools/mkimg` | Builds FAT/exFAT/GPT test disks and the USB image, checks partition tables, decodes print jobs, copies files out of disk images (`exfat-get`), looks up crash addresses (`sym`), makes the stick's kernel without its symbol table (`strip`), signs kernels and puts the key into the boot loader (`sign-kernel`, `sign-loader`, `check-signature`), puts the boot loader's old-BIOS stages into an image (`bios-install`) |
| `tools/mediatest` | The players' decoders, frame by frame and sample by sample against FFmpeg (`audio`, `video`, `native`; `alac` compares Apple Lossless at full precision), song tags (`tags`), decoding speed (`speed`; on four threads as the kernel spreads a VP9 picture's tile columns over its cores, `MT_THREADS=1` for one) |
| `tools/videotest` | The H.264 encoder and decoder, AAC, FLAC, MP4 and AVI code against Windows' own codecs; `videotest accel <file.mp4>...` decodes through a stand-in for the graphics chip's video engine and compares |
| `tools/cdtest` | Audio CDs (a pretend disc, sample by sample, CD-Text); `cdtest udf <image> [folder]` reads a UDF disc image (from `genisoimage -udf`, `mkudffs`) and compares every file with the folder it was made from; `cdtest ntfs <image> [folder]` does the same for an NTFS volume (from `mkntfs -F`, filled through a loop mount); `cdtest drivecheck` runs Disks' "Check real size" (`src/drivecheck.rs`) on thirty pretend drives (genuine, fakes that lose or wrap round, with a write cache, worn, write-protected) and checks each verdict and that every drive is left as it was |
| `tools/pdftest`, `tools/doctest`, `tools/printtest` | PDF reading and writing (`pdftest <folder> <scale> <file.pdf>...` draws a file's pages; `pdftest check` looks at lines' joins and at a font whose letters share pieces; `bravotest pdf` holds the way round a file, its locks and saving to the Rust they were), Word/Excel files (the spreadsheet engine: 367 checks, with the trend-line, matrix, loan and probability functions and Goal Seek against Excel's own examples, SciPy and numpy-financial; the functions added for everyday work against Excel's help; filling series; charts, sizes, borders and frozen panes kept in .xlsx files; the formula help covering exactly the functions the engine knows), printer languages |
| `tools/make-keymaps.py` | Makes `src/parts/layouts.bravo` (the 40 keyboard layouts and what each accent makes with each letter, for the kernel's keys in Bravo, `src/parts/keys.bravo`) from xkeyboard-config's layouts with `xkbcomp` and X11's `keysymdef.h`. New layouts go at the end of its list: Settings keeps the chosen one by its place |
| `tools/edittest` | ZIP archives (16 checks: made and unpacked again, old DOS names, locked and damaged members, names that climb out), and Writer and Spreadsheets themselves (235 checks, typed through the kernel's keys in Bravo, `src/parts/keys.bravo`, as Theos types; the keyboard layouts' own checks are `tools/bravotest`'s): every control on screen, in every tab and with every menu and dialog open, at four window sizes (820x520 to 1920x1000), wholly inside the window, not on another, at least 24 pixels and with room for its words; then every tool used by clicking its own button (found by name) or pressing its keys, the result looked for in the document, Word and Excel files saved and read back, a PDF read by Theos's own PDF reader; pictures of each step go in the folder given. `edittest layout <folder>` draws one window at 1.5 and 2 times both ways (enlarged as the screen does it now, and drawn from its layout: `docs/drawing.md`'s pictures) |
| `tools/bravotest` | Bravo, the language for apps (`src/bravo`): 45 programs run and held against what they should show, also in the standard form (those that draw with every drawing word written down as it reaches the host); 298 mistakes each turned down with its own sentence; every sub-language's every word found in `docs/language.md`; programs nested too deeply, calling themselves for ever, taking all the memory or never ending, each stopped with a line and a sentence; 30,000 damaged programs; `bench` times four programs against the same in Rust |
| `tools/g3dtest` | The 3D graphics core against Vulkan's rasterization rules, pixel by pixel (triangles, lines, points), its ray tracing, materials, path tracer (lamps aimed at and the two ways to a light weighed, against sums worked out by hand) and picture developing against what can be worked out by hand, simplifying meshes, and the 3D Editor's mesh operations and files; with a file name, a picture and how long it takes; `traced out.ppm` path traces a scene and says how many rays a second |
| `tools/nvtest` | A laptop's second NVIDIA chip: its VBIOS scripts walked and run, and an HDMI monitor lit, against a pretend chip and display engine (needs the chip's VBIOS, which Theos saves on its stick); the EDID reader's timings and refresh rates (24 checks with `light`; `nvtest edid <file>` lists a saved EDID's timings) |
| `tools/heaptest` | The heap's allocator for big blocks (`src/tlsf.rs`): 1.5 million random allocations, frees and resizes checked block by block and the whole heap walked every 25,000 steps; then timed against the list allocator it replaced, on a heap in pieces |
| `tools/mathtest` | The mathematics core (`src/math`), 281 checks (`mathtest basin`: only the 5 on the pool's water; `mathtest solid`: only the 40 on solid bodies; `mathtest experiments`: only the experiments' 21; `mathtest shapes`: only the coordinate systems and the shapes by distance, 11; `mathtest shallow`: only the water as columns, 9: still water, a dam let go against Ritter's solution, a tank's sloshing, a tipped tank, water kept with spray flying, speed, still water over a bumpy floor, a solitary wave's run-up against Synolakis): the coordinate systems (vectors of both precisions as written by hand, 2D transforms there and back, a page's points to pixels, layout pixels to device pixels with edges meeting, the 3D camera and clip space); shapes at fractions of a pixel against 256 points a pixel, their areas wherever they lie, soft shadows against a true Gaussian blur, and how quick both are; the physics engine in the plane (a fall, a bounce, a pendulum, friction on a slope, a tower and a pyramid standing, an elastic collision, Newton's cradle, dominoes, 200 shapes poured; capsules, a flipper, a one-way gate, what's reported as hit) and in space (hulls built from points, masses against counting points, falls, slopes, a ball rolling without slipping at five sevenths of the slope's pull, a tumbling brick against Euler's equations, stacks, collisions, dominoes, 150 shapes poured); the laws both must keep (momentum and turning's momentum when nothing outside pushes, energy never gained, the same thing happening when a scene is moved, turned, listed backwards or measured in millimetres); typing slips forgiven; a chart's axis in round steps (10,000 random ranges covered, from zero as Excel does); roots and the distributions; AES against FIPS-197 (and the processor's instructions where the computer has them); a photo's lean; TeX's hyphenation and Knuth and Plass's line breaking; holidays in seventeen countries; sunrise, sunset and the moon against PyEphem; the random numbers' evenness (a die, numbers below n, shuffles); CRC-32, CRC-32C, CRC-16, FNV-1a, XXH64 and SHA-256 against their check values (and timed); look-alike photos' hashes (made smaller, re-saved, brighter, grainier, trimmed) and their groups; linear algebra (inverses, a singular matrix, random systems, a polynomial by least squares, Excel's own SLOPE and LINEST examples); smoothing (a finger's jitter and a quick stroke, the margin, a battery's swings, a copy's time left); pixels mixed side by side and four at a time exactly as one at a time; what changed between two pictures found tile by tile exactly as pixel by pixel (single pixels at tile and picture edges), its rectangles covering just those tiles, fingerprints that change with any one bit of any pixel (and 200,000 random tiles all different), every tile's fingerprint in one pass the same as one by one, and how quick each is on a 1080p screen; sRGB there and back, OKLab against Ottosson's figures, sRGB's white found to be D65 and every light's temperature and tint found again, the light in a picture, a picture's main colours, contrast and a colour brought into range; a Gaussian made of three boxes (its spread, its light kept, its shape; small blurs exact), bytes as floats, no dark fringe round a shape on nothing, a blurred edge's profile; resizing (the same size exactly, fine stripes averaged away, enlarging against the true picture), sampling between pixels, homographies, turning and back sharper than linear, a page's corners found and its true shape from a camera's photo, the largest quadrilateral; Béziers flattened within tolerance, strokes' ends and joins by their area, mitre limits, dashes, smooth lines through points; easing curves and a spring; sound's filters as their formulas, BS.1770's loudness check, the limiter and leveller, rate change, hiss taken out, slower and faster at the same pitch, higher and lower at the same pace, clicks mended and clean music left alone; neighbours found in cells, a rope, a cloth and jelly held together by their links (and a cloth torn), a solid jelly keeping its volume, friction on a slope as Coulomb's law says, water let go settling unsqueezed, leopard's spots and zebra's stripes growing (and spots on a ball, the ball's own Laplacian to 0.5%), the icosphere, Mandelbrot points told apart and four-at-once agreeing with one at a time, the Earth's year and a century of its energy (and tipped 30 degrees, its tilt kept), three bodies round the figure of eight; the FFT (of a line and of a grid) and cosine series against sums term by term, holes of any shape filled and Poisson's equation solved inside them, the 8x8 cosine transform and noise taken out (12 dB nearer clean, an edge kept sharp), holes filled from patches (a repeating pattern back exactly, a straight edge carried across), a spot covered and blended in, dust found and filled while a lamp post and a wire are kept, a faded print brought back, multigrid's speed on three sizes of grid, the fluid (nothing squeezed, no ink made, mirrored it flows the mirror image, a blob kept sharp), the pond's waves against water's dispersion formula and their energy; the quick sines and cosines, the scrambled Sobol numbers' evenness, spherical harmonics, the four-at-once numbers, spreading work over threads. `mathtest ink|inkdark|pondpic out.ppm [w h seconds [dish]]` and `mathtest scene <name> out.ppm` draw the Experiments' scenes in 3D; `mathtest fluid|pond [w h steps threads]` times the solvers |
| `tools/nettest` | The local network (`src/net`) against a pretend house: addresses, finding printers, TCP through a cable that loses frames, and that nothing can be sent or heard beyond the link. `house.py` is a real router and IPP printer-scanner in a virtual machine for Theos's emulator to plug into |
| `tools/theoslock` | Locked files (`src/lock.rs`): 183 checks of the format (`theoslock check`), how quickly this computer locks (`theoslock speed`), and the same code as a command that opens and makes locked files on another computer; `other.py` opens one with other people's code only, from [encryption.md](encryption.md)'s description |
| `tools/wifitest` | The Wi-Fi station (`src/wifi`): the standards' test vectors for its cryptography, beacons and frames (19 checks); `wifitest house 9200` joins a real WPA2 router, hostapd on Linux's simulated radio in `house.py wifi`, and prints over it (26 checks). Start the house first with `QEMU_AARCH64=... python3 tools/nettest/house.py wifi 900`, stop it with `touch ~/.cache/theos-net/stop` |
| `tools/spell` | Builds the spelling dictionary from SCOWL's word lists |

## Testing in QEMU

`./test.sh --help` lists every option; `test.ps1` takes the same ones, written either way
(`--usb kbd mouse` or `-Usb kbd mouse`). The useful ones:

- `--events ...`: input after boot, e.g. `key:esc move:-560,-300 click shot:after type:Hello`
  (screenshots land in `test-out/`).
- `--wait-for "theos: desktop ready"`: go on as soon as a line appears in the serial log.
  Right after it the log says how long starting took, e.g. `theos: started in 545 ms (7475 ms
  after the computer was switched on)`: the first figure is from Theos's first instruction to
  the desktop, the second counts from the power button (the firmware and the boot menu come
  first). It's also in THEOSLOG.TXT on a real PC's stick.
- `--usb ...`: keyboard, mouse, read-only or writable USB drives, hot-plugging.
- `--internal nvme:<image>` / `sata:<image>` / `ide:<image>`: internal disks (`mkimg library`
  makes one with Theos storage on it); `sata=<serial>:<image>` / `nvme=<serial>:<image>` give
  the disk a serial number (Intel's RAID tells its disks apart by them; `tools/raidtest` uses
  this); `cd:<file.iso>` / `ide-cd:<file.iso>`: a CD/DVD drive with a disc in it (`mkimg iso`
  makes one from a folder).
- `--boot-stick <image>` / `--legacy-bios`: boot from a USB image like a real PC.
- `--limine`: start the kernel with Limine, not Theos's own loader (Limine's binaries from
  the old clone in `./limine`, which git doesn't keep). Theos was started by Limine until
  December 2026 and a Theos put on a disk then still is, so a new kernel has to go on
  starting under it: on a PC with `--smp 2` this is also the only way the cores are handed
  over by the loader.
- `--sound`: a sound card whose output is saved to `test-out/sound.wav`.
- `--usb audio`: a USB sound device whose output is saved to `test-out/usb-sound.wav`.
- `--music DIR`: songs for the boot drive's `music` folder (like the demo songs; the
  development boot folder isn't a GPT disk, so to see them in Music boot a USB image with
  `--boot-stick`, or put songs in Theos storage with `mkimg library`).
- `--resolution WxH`, `--smp N`, `--cpu MODEL`. With `--arm`, any size (1600x900 for the
  README's screenshots): the firmware offers only 640x480, 800x600 and 1024x768, so test.sh
  boots at 1024x768 with boot option `res=WxH`, and Theos sizes QEMU's ramfb itself
  (`arch/aarch64/ramfb.rs`, through fw_cfg) as it switches the Bochs VBE card on a PC.
- `--acpi-table <file.aml>`: an extra ACPI table: `tools/acpitest/tests/qemu/battery.aml` (a
  battery that runs down), `laptop.aml` (a lid that closes at 70 s, firmware brightness) or
  `thermal.aml` (a zone that warms until Theos turns off: with `--expect-exit`);
  they need `--smp 4` (the firmware's code runs on a second core).
- `--events shake`: the mouse shaken from side to side as quickly as a person does (the log
  says "theos: the mouse was shaken" when Theos makes the pointer big to find it).
- `--usb kbd tablet` with `--events "point:640,400@1280x800"`: a pointer that says where it
  is, as a touch screen does, put on that pixel of a picture that size (the screen as its
  memory holds it, which on a turned panel is the panel's); `click` and `rclick` then
  press there. The number sent is the middle of those that mean that pixel, so it lands on
  it exactly.
- `--events power`: press the power button; `wake`: wake from deep sleep (QEMU offers S3
  with OVMF); `status`: print QEMU's run state ("suspended" while in deep sleep).
- `--cmdline "..."`: boot options, below.
- `--release`: the kernel as it's shipped (built as a release is: about seven minutes the
  first time), where the tests otherwise use the one that's quicker to build and slower to
  run: for timing things.
- `--out DIR`: the log, screenshots, QEMU's files and the development boot folder go there, so
  several tests (with different boot options) can run at the same time. (A folder under
  the repository: `test-out/ram` can be a link into `/dev/shm` for a run whose timings
  matter.) QEMU writes a screenshot itself and the guest waits for it at its next device
  register, for seconds on a busy SD card: so the pictures are written into memory
  (`/dev/shm`) and made PNGs in the folder afterwards, and test.sh says when one took long
  all the same. The log goes the same way since later that day (Theos waits for each line
  to be written): `serial.log` in the folder is a link into memory while the test runs,
  and a file when it's over.
- `--smp N`: QEMU has one core unless told. With one, apps that run separately take their
  turns on the first core: to time their opening as on a real computer, `--smp 4`.
- `QEMU_EXTRA="-machine pit=off"` (or `hpet=off`, `pic=off,pit=off`): a PC without the old
  timer, the HPET or the 8259 interrupt controllers, as "legacy-free" PCs are.
- `--cpu phenom` (or `core2duo`, `Opteron_G3`, ...): an older processor. The default one has
  no MONITOR/MWAIT (waiting cores halt and are woken by interrupt); `--cpu max` has.
- `--arm`: the 64-bit ARM build in QEMU's `virt` machine (USB keyboard and mouse, a plain
  framebuffer, the boot folder on a virtio disk; `--boot-stick dist/theos-pi.img` boots the Pi
  image); `--tcg` emulates the processor even where KVM is there, which `--cmdline
  uncacheddma` (the Pi 4's uncached DMA buffers) needs.

Boot options (`--cmdline`):

| Option | What it does |
|---|---|
| `keyboard=<layout>`, `keyboard2=<layout>` | The keyboard layout and the second one, by name with underscores for spaces (`keyboard=German keyboard2=Russian`), as if chosen in Settings |
| `open=<app>` | Open an app straight away, by its name with underscores for spaces (`open=Sound_Editor`, `open=Neon_Grill`): a screenshot of any app in one boot |
| `testmenu` | Open the Applications menu at startup, for a screenshot or to check its layout without a pointer |
| `selftest=rays` | The 3D core's four-wide tree of boxes (with SSE2 on a PC) against trying every triangle, 2,000 rays from all around a ring ("selftest: rays PASSED") |
| `selftest=shade` | The 3D core's lit shader written in Bravo, made into instructions by this kernel and worked out by this processor, against the one written in Rust: nine pictures of three solids, every dot the same bit for bit; then two sums, the first the same on a PC and on an ARM computer and the second one of two ("selftest: shade PASSED (...; sums ...)"; "Shaders written in Bravo, drawn by the processor"). The Terminal's `selftest` ends with the same check where apps run, and there draws again with the processor's own code |
| `selftest=grain` | The 3D core's grain filter, four pixels at a time with the processor's vector instructions (SSE2 on a PC, NEON on ARM), against one at a time on a made-up picture ("selftest: grain PASSED"); then 16-bit floats through the processor's own conversions ("selftest: half PASSED"; F16C on a PC: QEMU's `--cpu max` has it), the natural voice's convolution with 16-bit weights against 32-bit ("selftest: the voice's 16-bit weights PASSED") and the filter with 16-bit planes against 32-bit ("selftest: grain in 16 bits PASSED") |
| `testwifi` | The Printers app's Wi-Fi button and panel with four made-up networks (QEMU has no Wi-Fi chip): to look at the panel, pick a network and type a password; nothing is joined |
| `testprinter=ipp` (or `urf`, `pcl`, `pclmono`, `pclxl`, `ps`) | A pretend printer whose jobs are captured for checking (the driverless kinds show pretend ink levels) |
| `testscanner` | A pretend scanner with a glass and a two-sided document feeder holding two sheets; with `testprinter` too, the two are one printer-scanner (the Print and Scan tabs). The log shows what each scan asked for ("testscanner: scan from Feeder (both sides), ...") |
| `testphone` | A pretend phone with photos, a video and a document |
| `testfailusb=N` | The first N USB devices to be set up fail, as one that won't answer does: after three tries the device is left alone, the desktop says so and Files shows "A plugged-in device isn't working" with **Try again** under the drives |
| `testdeafusb` | The USB 3 controller's word about its ports ignored (the events, and the look at start), so only the once-a-second look (`Usb::sweep`) finds what's plugged in: `usb: USB 3 port N: a device the controller didn't say was there ...: setting it up` for each |
| `testcd` | A pretend CD drive with an audio CD in it (three short tracks, with CD-Text) |
| `turn=right` (or `left`, `over`, `none`) | The panel stands on its side in its case (or upside down): the desktop's picture is turned onto it a quarter turn clockwise (the Steam Deck's way), the other way, or half a turn, and touches are turned back; `none` leaves a computer that's known by name as it is. In the test machine the screen then shows the desktop on its side: turn the screenshot back to compare it ("A screen that stands on its side", below) |
| `testhangnew` | Theos stops before the desktop, as a new version that can't start would, unless the boot loader started it as the version before: for trying the going back, on a stick's image whose `boot/starts.txt` says `new 0` and that has a `boot/lastgood` ("An update that can't break the computer") |
| `selftest=update` | The Theos on the first of the computer's own disks is updated with its own kernel, and its boot folder said before and after (the kernel, `lastgood`, what `starts.txt` says): "selftest: update PASSED" |
| `secondtest` | The right part of the screen plays a second monitor (for the extended desktop) |
| `testcamera` | A pretend USB camera (moving colour bars, as uncompressed YUY2 pictures) for the Camera app and the Recording Studio |
| `testtouch` | Pretend touch-screen touches: a tap on the Applications button, a tap on Settings, then (4 seconds later) a swipe up in it, which scrolls it |
| `nodeepidle` | Idle cores only halt (no deep idle states; see hardware.md) |
| `fakedeepidle` | QEMU: deep idle chosen as on an Intel laptop whose firmware lists C7 (the cores still only halt), so deep idle's trial and then the deeper state's measured trial run (`cpu::DeeperTrial`; needs a library for the marks, e.g. `--internal sata:<image>`) |
| `irqstormtest` | 40 s after start, the first device with its own interrupt is flooded with it (self-interrupts on its vector) until the storm guard silences it (`irq: ... silenced, and asked again`) |
| `checkup` | Check this computer as soon as the desktop is ready (as Settings > This PC's "Check now"); the report goes to CHECKUP.TXT on the boot stick (use `--boot-stick`: the development boot folder isn't a stick Theos can write to) |
| `pti`, `nopti` | Page table isolation on (as on a processor open to Meltdown) or off, whatever the processor says (`pti.rs`) |
| `nomsi` | No device gets an interrupt of its own: every one asked, as before `irq.rs` (for comparing, and on a computer where they misbehave) |
| `checkuphang=<step>` | That step of the check hangs on purpose (`memory`, `disks`, ...: the keys in `checkup.rs`), to see the next start carry on after it |
| `nospeedcontrol` | The processor's speed left where the firmware set it (`src/cpuspeed.rs`) |
| `notickless` | A steady 100 Hz timer tick, counted, instead of the timer set for when Theos next needs to look |
| `testhealth` | Every internal disk says it is failing: Drives shows it in red and the desktop gives its warning 20 seconds after start |
| `testtouchpad` | A pretend ALPS touchpad's packets at start (QEMU's mouse stays a mouse): one finger moves the pointer about 400 pixels right, two fingers scroll down, the pointing stick nudges it on |
| `novbe` | Leave QEMU's graphics alone, so resolution changes are scaled as on a real PC |
| `soundtest` | Play a tone at start |
| `onecore` | Use only the first processor core |
| `legacytimer` | The timer from the old PIT and the keyboard and mouse through the 8259 PIC, instead of the local APIC timer and the I/O APIC |
| `testvmd` | QEMU's NVMe drives as if behind an Intel VMD controller (Rapid Storage) |
| `selftest=card` | With `--internal sd:<image>`: add a 300 KB file to the SD card, read it back and compare (logs "selftest: card PASSED") |
| `floodtest` | The same log line 500 times: the log keeps 40 and every 100th after |
| `saytest` | Two test sentences read aloud 20 seconds after start (with `--sound`, `tools/speechtest/hear.py` writes down what it hears; on ARM `--sound` too, or there's nothing to read through) |
| `saystream` | A sentence made a stretch at a time plays at once, gaps or not (to hear the stretches on a test machine too slow for them) |
| `testsensors=nuvoton` (or `ite`, `fintek`, `msi`, `nct6775`, `nct6776`, `winbond`, `w83667`) | A pretend motherboard sensor chip with made-up readings (Settings > This PC) |
| `uncacheddma` | 64-bit ARM: use DMA buffers and the screen uncached, as on a Raspberry Pi 4 (only with `--tcg`) |
| `nonvidia`, `nolight` | Don't start the NVIDIA driver; don't light a second monitor |
| `testoptimus` | Ask the firmware for a second graphics chip's VBIOS (`_ROM`) with no such chip there (QEMU, with an extra ACPI table that has one) |
| `crashtest`, `straytest`, `msrtest` | Check the crash screen, stray interrupts and missing registers |
| `doublefaulttest` | The stack pointed at memory that isn't there and then used (what running out of stack comes to): the crash screen must still come, on the double fault's own stack |
| `legacytimer` | The old timer and interrupt controller (the PIT through the 8259 PIC) although the computer has the newer ones: the way a PC without them starts |
| `failtest=<how>:<app>` | Make an app fail when it next draws itself, to see only it closed (`guard.rs`): `how` is `panic`, `fault` (a read where there's no memory) or `hang` (never returns: closed after 20 seconds); the app by name with underscores (`failtest=hang:Clock open=Clock`). An app that runs separately (the Calculator and the games: `user.rs`) goes wrong itself, in its own program, and has seven more ways: `kernel` (writes into Theos's memory), `forbidden` (interrupts off and halt), `stack` (calls itself for ever), `nonsense` (a picture at an address of Theos's, a call there isn't), `greedy` (asks for memory without end), `parthang` (a part of work spread over the cores that never ends) and `partfault` (a part that reads where nothing is). Several ways with commas between are done one after another, the app opened again after each: `failtest=fault,kernel,forbidden,stack,nonsense,greedy,panic,hang,parthang,partfault:Mines open=Mines` |
| `nohibernate` | Don't offer Hibernate, and don't come back from a memory saved by it (start afresh; its file is kept) |
| `screentimetest` | Kids mode's screen time counts seconds instead of minutes (a break after 30 s, lasting 30 s) |
| `selftest=files` (with `selftest-delay=<seconds>`, `unlock=<secret>`) | Every file on every drive but Theos's stick read, with its size and CRC-32 in the log (as `selftest=raid`), that many seconds after start (for drives and cards plugged in later), BitLocker volumes unlocked first with the recovery key or password given. For an NTFS volume, `bravotest ntfs files <image>` prints each file's path, length and CRC-32 as the Rust that read NTFS until 22 December 2026 reads them, in the form of the log's lines after `selftest: raid file <drive>|` (sort both and compare) |
| `selftest=copyto` (with `selftest-delay=<seconds>`) | On every USB drive and card Theos may add files to (FAT, exFAT, ext2/3/4, HFS+; give them as `--usb rwdisk:<image>`, or a card with `reader:` and `insert:`), a folder "Theos copy test" with four files added the way Files' Copy to adds them and, except on FAT, a 3.2 MB file a megabyte at a time as Backup adds big files; each read back and compared ("selftest: copyto PASSED"). Drives Theos only reads log why. Afterwards check the images with `e2fsck -fn`, `fsck.hfsplus -fn`, `fsck.exfat -n` |
| `selftest=drivecheck` | The real size of every USB drive and card but Theos's stick checked, as Drives' "Check real size" does, in one go at start-up ("selftest: drivecheck <name>: <verdict>"). `tools/fakedrive.py <image> --keeps 160M` (or `--wraps 128M`) serves an image to QEMU the way a fake stick would: give it as `--usb rwdisk:nbd://127.0.0.1:10809`; when QEMU ends it says whether the part that's really there is as it was |
| `network` | The local network switched on, as "Find network printers" in Printers does. With `./test.sh --net user` Theos gets an address from QEMU's own little network; with `--net socket,connect=127.0.0.1:9100` it's cabled to `tools/nettest/house.py run` (a router and a network printer-scanner in a virtual machine); `--nic e1000e` for the other Intel card |
| `selftest=raid`, `selftest=raidwrite` | Every file on the internal disks' other partitions (RAID volumes' too) read, with its size and CRC-32 in the log ("selftest: raid file ..."), for `tools/raidtest/run.py` to compare; `raidwrite` then sets up Theos storage on a RAID volume Theos may write to, writes a 3 MB file and reads it back ("selftest: raidwrite PASSED") |
| `testflip` | The first screen drawn into two pictures shown in turn (in ordinary memory, "shown" by copying), to check every change reaches both (as the second monitor Theos lights on Intel graphics now works) |
| `cursor=software` | The pointer drawn in the picture, never by the graphics chip's pointer plane |
| `oldscale` | Settings > Size's Large and Extra large drawn small and enlarged on the way to the screen, as before, instead of at the screen's own pixels (`Canvas::scale`): for comparing |
| `noengines`, `tryengines` | Leave the Intel graphics chip's blitter, video engine and render engine alone (`src/intelgt.rs`: nothing in `intelgt::Can` is granted); try them again although an earlier trial failed |
| `fakeengines` | QEMU: the processor plays the Intel blitter (its commands carried out as the chip would), so the desktop is put on the screen through the blitter's path: kept in the engines' memory, sent as rectangles; and the render engine (`intel3dplay`: its 3D pipeline's commands), so its three start-up tests run and the games' and Experiments' scenes go through the chip's path, e.g. `--cmdline "fakeengines open=Mines"`. The player is slow (0.1 to 0.7 s a picture in the debug kernel on ARM under KVM), so after a few pictures the stage says `the graphics chip's pictures took long` and draws by itself again: the first screenshots are the chip's path. Open apps this way with `--arm` only: emulating a PC, one scene takes the player over 20 seconds and the guard stops the app (the start-up tests run there too) |
| `selftest=graphics` | Graphics: OKLab and D65, a blur's spread, resizing, a mitred L through the rasteriser, a page found and flattened, glow, background blur, auto white balance, a highlight colour (logs "selftest: graphics PASSED (...)") |
| `selftest=sound` | Sound: a filter as its formula, BS.1770's loudness check, a tone resampled cleanly, slower at the same pitch, a click mended, everything turned up never past full (logs "selftest: sound PASSED (...)") |
| `selftest=retouch` | The Photos editor's Fix tab and noise reduction: a spot's cover found lined up with a pattern and blended in, a cover from brighter light meeting its edge, twenty specks of dust filled, a big spot built up from patches, noise taken out (logs "selftest: retouch PASSED (...)") |
| `selftest=experiments` | The Experiments' mathematics with this processor's vector instructions: no ink made or lost, nothing squeezed, the waves' energy kept, a pebble's rings even, a rope's links their length, a jelly's volume kept, water unsqueezed, a leopard's spots growing, Mandelbrot four at once as one at a time, the Earth's energy kept (logs "selftest: experiments PASSED (...)") |
| `selftest=random` | The random numbers keys are drawn from: two draws that differ, as many ones as noughts, a megabyte timed, and where this computer's come from (`random selftest: ok (from ...)`). The line `random: ready (...)` is in every boot's log |
| `selftest=lock` | With a library: a 3 MiB file locked and unlocked in Theos storage at each of the three settings, timed; a wrong passphrase refused; a byte changed on the drive, found, and nothing written; an empty file; a locked file renamed and unlocked under its own name. Ends `lock selftest: ok` (wait for that line: each setting has a line of its own before it) |
| `selftest=vault` | With a library: a folder of files put in a vault (in a vault folder of the test's own, never the real one), kept once and packed, locked (Quick), refused without its passphrase and with a wrong one, opened, taken out and held against what went in, the lock taken off. Ends `vault test: PASSED` (wait for the whole word: `vault test: P` matches the lines before it) |
| `selftest=people` | With a library: two people, each with notes of their own in their own file, a photo kept as a person's picture and read back, the PIN asked for after sleep (logs "selftest: people PASSED"; leaves the two people, so a reboot shows "Who's using the computer?") |
| `selftest=originals`, `selftest=kids` | With a library: edited photos' hidden originals survive renaming, moving and the bin; kids mode's lock stops family files being renamed, deleted or saved over (logs "selftest: ... PASSED") |

### The Recording Studio

The studio is a program of its own (`apps/studio`); its log lines come as `Recording
Studio: studio: ...`. The quickest is the ARM build under KVM on a Pi (near the Pi's own speed; the PC build in
QEMU on a Pi is too slow to code pictures as they come): build `target/pi` release, copy
`target/pi/aarch64-unknown-none/release/theos` over `target/aarch64-unknown-none/debug/theos`,
then `./test.sh --arm --no-build --smp 4 --resolution 1024x768 --no-boot-photos --cmdline
"testcamera open=Recording_Studio" --internal nvme:<library image>`. The studio opens full
size; at 1024 x 768 "Start recording" is at (793, 612) and the scenes' list starts at
(836, 92), 30 pixels a row. `--usb kbd mouse audio` adds a USB sound device (the ARM machine
has no HD Audio): play a song in Music (`open=Music`, a library with a Music folder; double-
click it at (102, 146)) and press `key:ctrl+alt+r` to record the computer's sound with the
studio closed. The log says what was recorded ("studio: 465 pictures (391 coded, 73 again
...)"); `mkimg exfat-get <image> "Recording ....mp4" out.mp4` takes the file out for ffprobe
and ffmpeg. `tools/videotest` checks the live encoder (bands, skipped blocks, pictures sent
again) against Theos's own decoder.

### Faster builds and tests (2026-12-11)

Why the PC build is slow to test here and the Pi's isn't: this computer is a Raspberry Pi 4.
QEMU runs Theos's ARM build under KVM, the Pi's own processor running Theos's code directly
(the desktop is up a second after Theos starts, 8 s after QEMU does), but it has to translate
every instruction of the PC build one by one (TCG): 30 s to the desktop, and pictures and
decoding about a hundred times slower. So whatever doesn't need a PC's hardware is best
tested with `--arm`, now at any screen size. Measured on the Pi 4:

- **Screenshots under KVM**: with the ramfb sized by Theos (above), the Books shelf at
  1600x900 with its 19 covers took 66 s from start to picture; on the emulated PC the same
  picture took about 20 minutes (the covers are decoded one by one).
- **The separate apps** (`apps/Cargo.toml`): built without link-time optimisation, in 16
  pieces, incrementally. A change to a file they share rebuilt all eight in 417 s with
  whole-program LTO (one core per app), 34 s now; they're 7% bigger (10.1 MB against 9.5) and
  as quick (the beach 124 ms a picture against 119 to 129, ink 46 against 44, in the app on
  the Pi under KVM). Thin LTO took 136 s and came out no smaller.
- **The apps' library no longer rebuilds for every kernel change**: its build script said
  "run again when anything in src changes", so every change anywhere rebuilt all eight;
  Cargo follows the kernel files each app builds in by itself. A change to `html.rs` now
  rebuilds Documents and the tools (9 s), one to the Experiments only the tools (2.5 s).
- **The kernel's release build**: rustc's parallel front end (`-Zthreads=4`, in
  `.cargo/config.toml` for Theos's own targets): after a one-file change 122 s instead of 165.
- **The test kernel without DWARF** (`debug = false` in the dev profile: nothing read it;
  crash addresses come from the symbol table, which stays): 33 MB instead of 63, which the
  boot loader reads through QEMU's emulated disk at every start. The emulated PC reaches the
  desktop 30.5 s after it's switched on instead of 37; a one-file change rebuilds it in 52 s.
- **Tried and left**: QEMU's multi-threaded translation for the emulated PC (`-accel
  tcg,thread=multi` with 4 cores) started it no sooner (37 to 40 s either way: most of that
  is the firmware and the boot loader, one core's work).
- **The push hook**: the two kernels built one after the other (both at once has restarted
  the Pi), and the release's files packed faster: `xz -3` instead of `-6` (80 s instead of 145
  for the 195 MB image, which comes out 1.5% bigger) and `zip -1` (17 s instead of 39).

## The pre-push hook

Pushing `main` runs `.githooks/pre-push` (turn it on once per clone with
`git config core.hooksPath .githooks`; needs Linux, QEMU and a logged-in `gh`). Since 19
December 2026 there are two kinds of push:

- **An ordinary push** builds the PC's release kernel (so nothing that doesn't build goes
  up), strips and signs it for a stick (`tools/make-usb.sh --kernels`), and, if a Theos
  USB stick for a PC is plugged in, puts the same Theos on it. The release on GitHub isn't
  touched. Until 23 December 2026 an ordinary push built the Raspberry Pi's release kernel
  as well; it's built when a version is made now (every day's testing is on the ARM
  kernel in the test machine, so one that doesn't build is still seen at once), or by
  `THEOS_PI_TOO=1 git push`, which also brings a Pi's stick up to date. Without it a
  Pi's stick is left as it is and the script says so: only a kernel built from what's
  checked out goes on a stick (`THEOS_STICK_ANY=1` puts on whatever is in `dist/`). The
  first push this way took 301 seconds, 4 minutes 39 of them the kernel's own build after
  a change to Bravo; those that built both kernels had taken 12 to 13 minutes.
- **A release**, a checkpoint: `tools/release.sh` (or `tools/release.sh 0.10` to give the next
  version, which commits `VERSION` first) tags the commit `v0.9` and pushes it with its tag.
  The hook sees the tag, checks it's `VERSION`'s, and then rebuilds the USB images (the PC's
  and the Raspberry Pi's), boot-tests the PC's with UEFI and with an old BIOS and the Pi's in
  QEMU's ARM machine (when `qemu-system-aarch64` is on PATH or in `$QEMU_AARCH64`), and
  publishes them as the GitHub release
  [`latest`](https://github.com/PadenJohnson/Theos/releases/tag/latest), titled "Theos 0.9
  (build 925)"; then the stick. About 40 minutes. The release stays as it is until the next
  checkpoint, whatever is pushed in between. Each file goes up by itself, tried four times
  (the first release's push, 0.9 on 19 December, stopped when GitHub timed out an upload,
  HTTP 408, which had already taken the old files away); and a release push that stopped
  after its images were made and boot-tested (`dist/TESTED` names the commit) publishes them
  as they are when it's run again, instead of making them again.

**Versions.** `VERSION` holds the last checkpoint's version (0.9 is the first). The kernel
carries it and its build number, which counts the commits (`git rev-list --count HEAD`, so it
goes up at every push): Settings > About says "0.9, build 925 (2026-12-19)", the log's first
line `theos: kernel entered (Theos 0.9, build 925, commit d7d038c, 64-bit PC)`, the crash
screen and the log viewer the same, and an update on a USB drive is named by them too (the
kernel's `THEOS-VERSION:0.9:925;` mark beside its old `THEOS-KERNEL:` one; kernels from
before have only that). The stick's update says which it put on: "now has Theos 0.9, build
925 (d7d038c)".

Then, if a Theos USB stick is plugged in, `tools/update-stick.sh` puts the same Theos on it
(the PC's or the Pi's, whichever the stick has): only `boot/kernel` on its THEOSBOOT partition is replaced (copied in, checked, then
renamed over the old one; on an older stick whose 64 MiB THEOSBOOT has no room for two kernels,
written over the old one and checked; the stick's kernel has no symbol table, `mkimg strip`,
so it's 1.6 MB smaller, while the build's own copy keeps it for `mkimg sym`), the user's THEOS partition isn't touched, the log the stick carries
(THEOSLOG.TXT and the diagnostics saved with F12 then S) is copied to
`~/.cache/theos-stick-logs` first, and both partitions are unmounted at the end so the stick can
be pulled straight out. No stick: nothing happens. The script also works on its own.

What makes it quicker (since 2026-12-03): the two kernels build one after the other (the
Pi's in `target/pi`; both at once restarted the Raspberry Pi 4 they were built on); the
boot tests boot the images' own kernels (`test.sh --no-build`) all at once, each in its own
folder (`--out`, 768 MB each); the images are compressed for the release once they've booted
(alongside the boot tests, xz on every core starved the emulated PC until the old BIOS's
reads from the USB stick timed out, 2026-12-10); the build script no longer watches
`.git/index` (which `git status` rewrites), which made kernels build from scratch when
nothing had changed; and the Family Pack is linked into the images' folders, not copied
(2026-12-19: 580 s for the images instead of 786). The release kernels build incrementally
(`CARGO_INCREMENTAL=1`): after a small change one takes about 40 seconds instead of nearly 5
minutes (measured on the Raspberry Pi 4 the hook runs on), at the cost of code split into
more pieces, which may run a few percent slower; `THEOS_FULL_BUILD=1 git push` builds the
usual way. Building release kernels by hand, set `CARGO_INCREMENTAL=1` too, or the next push
starts from scratch. Each step logs to `test-out/` and the hook says how long it has taken
so far.

## Trying it on a real PC

See [real-pc-guide.md](real-pc-guide.md). F12 shows the log on screen and S saves it (with what
the NVIDIA driver read) to the stick, for looking at afterwards.

## The boot loader (2026-12-11)

Theos starts with its own boot loader ([`loader/`](../loader), MIT licence, [what it does and
how](../loader/README.md)) in place of Limine, for every way Theos starts: 64-bit UEFI (behind
shim for Secure Boot), the Raspberry Pi 4's UEFI firmware and the old BIOS (an
MBR and a second stage before the boot partition, put there by `mkimg bios-install`). It
speaks Limine's boot protocol, so the kernel didn't change to be started by it, and sticks
made with Limine still start new kernels (the hook replaces only their kernel). Its settings
are `boot/theos.conf` (`theos.conf` at the top of the repository; older sticks have
`boot/limine.conf`, which it reads too, as does Theos when it writes a resolution to try).

What changed in the kernel: on a PC it starts the other cores itself when the loader leaves
them alone (no MP answer): their APIC IDs from the ACPI MADT (`firmware::local_apics`), then
INIT and STARTUP at the code that wakes them after deep sleep (`smp::start_others`, sharing
`restart_all`'s loop). With Limine it still takes the cores Limine started.

**Secure Boot**: the release images' kernels are signed (`mkimg sign-kernel`: Ed25519, the
signature in the last 128 bytes of the file) and the loader carries the public key
(`mkimg sign-loader`); with Secure Boot on it starts only a kernel signed with it. The secret
key is `~/.config/theos/kernel-signing.key` on the computer that builds the release, made
the first time (keep a copy: sticks made with a key start only kernels signed with it while
Secure Boot is on). Theos's updater refuses a kernel signed with another key than the
installed loader's. The details, and how shim's first-time approval was tested, are in
[secureboot/README.md](../secureboot/README.md).

Tests (each reached Theos's desktop):

| How | Command |
|---|---|
| 64-bit UEFI, the development boot folder | `./test.sh --smp 4` |
| The release image, UEFI and old BIOS | `./test.sh --no-build --boot-stick <copy of dist/theos.img> [--legacy-bios]` (as the hook does) |
| Secure Boot | `./test.sh --secure-boot --reset-secure-boot --boot-stick <copy>` with shim's key manager driven by `--events` ([the keys](../secureboot/README.md#tests)) |
| ARM under KVM | `./test.sh --arm --qemu <qemu-system-aarch64> --smp 4` |
| ARM at EL2, PSCI by SMC (as on a Pi 4) | `QEMU_EXTRA="-machine virtualization=on" ./test.sh --arm --tcg ...` |

Two things learned on the way: shim refuses a program whose section has no bytes in the file
but claims initialised data ("Section 2 is inside image headers"; the loader's zeroed
variables), so `mkimg add-sbat` marks such sections as uninitialised; and a PSCI call may
change x1-x17 (KVM zeroes x1-x3), which, not declared, lost the loop's place and started one
core of three.

## The Family Pack in the images (2026-12-11)

`tools/make-usb.sh` (and `--pi`) put the Family Pack (`~/.cache/theos-family/pack`, made once
by `tools/make-family-pack.py --no-zip`, which it runs if the pack isn't there) into the
stick's `family` folder, laid out as Theos storage is: `Photos/Family Pack`, `Videos`,
`Music/Family Songs`, `Books/Children's Books`. The boot partition is sized to what's on it
plus 128 MiB (`boot_mib`; 1.3 GiB with the pack, 4 KiB clusters above 256 MiB). At the first
start with storage, `src/family.rs` copies it in from the desktop's main loop, 512 KiB a step
(`Storage::begin_file`, `write_part`, `finish_file`: a file shows only once it's whole),
skipping names that are there already, and writes `Family Pack.txt` at the end. The zips in
the release leave `family` out (the pack is its own download for them). The pre-push hook's
boot tests use the images themselves with `test.sh --snapshot` (QEMU's `snapshot=on`)
rather than copying each first.

## A small image; encyclopedias kept or updated over USB (2026-12-13)

- `tools/make-usb.sh` also makes `dist/theos-small.img` (the stage without `family/`), and
  `publish-usb.sh` packs and uploads `theos-small.img.xz`. Not boot-tested by the hook (only
  `mkimg check`): it differs from theos.img only by the Family Pack folder.
- `call::KEEP_FROM_USB` (67, files right; `theos_app::keep_from_usb`): a USB path, size,
  destination in Theos storage and what it replaces -> `later::Later::add` (Later.txt lines
  gain a destination and a replaced path; the old 2-field lines still read). On completion the
  replaced file is deleted. Encyclopedia (`apps/docs/src/wiki.rs`): `edition()` splits Kiwix
  names into the encyclopedia and its "YYYY-MM"; `keep_choice()` gives "Keep on this
  computer", "Update" (an older edition in storage) or nothing (this or a newer one kept);
  "Other files" shows the list whenever a USB file can be kept. QEMU ARM KVM 1280x800:
  Vikidia "2026-01" in storage, "2026-09" on USB: Update at (806, 256), copied exactly, the old
  one deleted. Note: `--usb rwdisk:...` replaces ARM's default USB keyboard and mouse: add
  `--usb kbd --usb mouse` for input. QEMU's usb-storage shows as SuperSpeed on xHCI, so the
  1 MiB USB commands are exercised there after all.

## Installed on the disk; deleting; bigger USB transfers; HDMI tries (2026-12-13)

The E6530 came back installed (Theos on its SATA disk, Intel RST mode) but started from its
disk to a black screen, with no log (the stick's logs were from starting from the stick).

- **Boot entry** (`loader/src/bootentry.rs`): the installer can't set UEFI variables (it
  runs after ExitBootServices), and Dell's firmware doesn't look for `\EFI\BOOT\BOOTX64.EFI`
  on a fixed disk by itself (and its Windows Boot Manager entry pointed at an erased
  partition). The loader, every start: each SimpleFileSystem on a non-removable medium
  (not its own) with `\EFI\BOOT\BOOTX64.EFI` (AA64 on ARM), `\boot\kernel` and
  `boot/theos.conf` or `limine.conf` that no Boot#### entry points to (compared by the
  HardDrive node's signature) gets "Theos" (attributes 1, path = the partition's device path
  + File node), first in BootOrder; it says "Theos: this computer will now start Theos from its
  own disk". QEMU: a second vvfat folder as the "installed" disk
  (`QEMU_EXTRA="-drive format=raw,file=fat:rw:DIR,if=none,id=inst -device ide-hd,drive=inst,bus=ide.2"`);
  with the firmware variables kept (`OVMF_VARS=<copy of test-out/X/vars.fd>`, test.sh copies
  fresh ones otherwise) OVMF then starts `Boot0004 "Theos"` from that disk. The installer's
  last dialog now says to start once more from the stick. Hypothesis for the black screen,
  not seen on the laptop yet.
- **Diagnostics when installed**: `Usb::save_diagnostics` writes the same files to a Theos
  stick's boot partition (label THEOSBOOT/SOLONBOOT first) or any writable USB volume,
  replacing only those names; from the stick, `display::installed_logs` adds the installed
  Theos's LASTLOG/THEOSLOG as DISK-*.TXT.
- **USB transfers**: `xhci::Hc::queue` chains TRBs at 64 KiB boundaries (CH, link TRB carries
  it); a short chained transfer counts as nothing (retried). `msc` READ/WRITE up to
  `hc.bulk_limit`: 1 MiB SuperSpeed, 120 KiB USB 2 on xHCI (Linux's usb-storage limits), 64 KiB
  on EHCI/UHCI/OHCI; after three failures with more than 64 KiB, that device stays at 64 KiB
  (`small`). FAT and exFAT read runs of neighbouring clusters up to 1 MiB. QEMU's
  usb-storage is USB 2 only: the 1 MiB path is untried.
- **Deleting**: `apps/media/src/popmenu.rs` (right-click menu); Photos (`on_right_press`,
  `delete`, viewer and grid Delete buttons, Delete key) and Videos (bin button per tile,
  menu) go through `storage.recycle_in`, with Undo (`Window::binned`, refreshed per app).
  QEMU 1280x800: a photo's right-click Delete line at its menu's 4th row; a video tile's bin at
  (228, 266) for the first.
- **HDMI on the NVIDIA chip**: the 12-12 log was the same (UPDATE refused, invalid state,
  code 0x0e, every ladder step). Before the ladder, `commands(.., part)` now sends partial
  updates: nothing new, only the SOR, the SOR and head timing without a picture; each says
  "went through" or "was refused (code ...)". The first refused shows what the engine objects
  to. nvtest light: 24 checks.

## Big files after installing; HDMI read-back (2026-12-13, later)

- **`src/later.rs`**: the installer (`install::LATER`, 256 MiB) lists bigger files with their
  path in Theos storage and size in `Later.txt` (a Theos file) instead of copying them; the
  installed Theos, 25 s after start and whenever a USB drive is plugged in (looked for every
  10 s), finds each by path and size on any USB volume and copies it 1 MiB a step, taking it
  off the list; done: the list emptied, a notice. QEMU ARM KVM: an internal library whose
  Later.txt lists `Videos/A Trip to the Moon (1902).mp4` and a USB library holding it: copied in
  the background, byte for byte (`mkimg exfat-get` + cmp). Compression measured useless
  (ZIM, JPEG, H.264, MP3: 0-0.9%). The 13 December log: the 1 MiB USB commands worked on the
  E6530's USB 3 port (an install of 158 files, 26 GB, in about 6 minutes, no fall-back).
- **HDMI**: the partial updates went through, and the engine ran supervisor 1-3 for the first
  time, but its head 0 pixel clock read 0 and the SOR's power off, and Theos called it lit
  (the monitor stayed dark). Now: `log_head` writes, after every try, each head method sent
  beside what the engine holds for it (nouveau g84_disp_core_mthd_head: assembly at the
  register, armed at +4; head stride 0x540), and "lit" needs a pixel clock in use. Supervisor
  word bits (nouveau nv50_disp_super): 0x20<<head 1.0, 0x80<<head head modeset (2.0, 2.2,
  3.0), 0x200<<head 2.1 (pixel clock). The tries with timing gave 0x20 then 0x0: head 0 wasn't
  changing. Read next: which methods show "sent X, held Y/Z".

## Where a push's time goes (2026-12-19)

Measured on the push of a452cad (Raspberry Pi 4, 44.7 minutes in all): the two kernels
7.6 minutes, the images 13.1, the boot tests 0.7, compressing 14.3, uploading and the stick
9.2. Looked into:

- **The images**: `tools/make-usb.sh` copied the Family Pack (950 MB) into each stick's
  folder before making its image, and a copy took 194 s on the Pi's SD card, twice a push.
  It's linked now (`cp -rl`, 0.2 s; copied where the two aren't on the same disk): the
  images are the same byte for byte.
- **Compressing**: on the 1.3 GB image `xz -T0 -0` takes 211 s, `zstd -T0 -3` 42 s for a file
  0.06% bigger (1,113,993,321 bytes against 1,113,378,560); on the small image 33 s against 5 s.
  Raspberry Pi Imager and Rufus (4.7 and later) take `.zst`; balenaEtcher, which the release
  notes name, may not, so it's left as it is until that's decided.
- **Uploading**: the two images with the Family Pack (1.1 GB each, compressed) are most of
  it, and they change at every push only because their kernel does.

So, asked whether the images need to go up at every push: they don't any more. An ordinary
push builds the kernels and updates the stick (a few minutes), and the images are made,
tested and published at checkpoints, each a version (see "The pre-push hook").
- **Bravo programs** are made ready each time they start (read, checked, turned into
  instructions, then machine code for the processor they're on): measured with `bravotest
  engine`, the Calculator's 833 lines take 8.5 ms and 7.9 ms, the unpacker's 452 lines 3.6
  ms and 4.6 ms. Too little to be worth keeping the machine code on the disk (which would
  need it sealed, so a changed file couldn't run as the program).

## The kernel without overflow checks, tried (2026-12-22, late)

Asked that night: what in Theos is slow to a person. One thing on my list was that the
release kernel keeps overflow checks (a sum past what its number holds stops Theos with a
crash screen, where it would otherwise go on with a wrong number), and that a checked sum
can't be done several at a time in the processor's wide registers; one layer of the voice
had taken 69 ms in Theos and 32 ms in the speech tool on the same Pi. So: the ARM kernel
built as a release with the checks and without, started on this Pi's own processor
(`./test.sh --release --arm`, new for this; nothing else running), three of its own timed
tests each way.

| | Checks on | Checks off |
|---|---|---|
| A layer of the voice, 32-bit weights; 16-bit | 86.6; 67.6 ms | 79.5; 60.5 ms |
| A sentence of 2.4 s made: its first stretch; all of it | 895; 1,988 ms | 791; 1,798 ms |
| The next sentence | 1,772 ms | 1,607 ms |
| A 1920x1080 picture blurred | 120 ms | 110 ms |
| A job in eight parts: one core; four | 50; 10 ms | 50; 10 ms |
| Memory taken and given back (32 bytes) | 92 ns | 92 ns |
| The EDID part in Bravo, four monitors (the Rust it's held to) | 2,532 us (23) | 3,426 to 3,486 us (23 to 25) |
| Six parts' askings | 47.3 ms | 51.2 to 51.6 ms |
| Twenty names from the ext part (made again; as they are) | 44; 35 us | 68 to 70; 56 to 58 us |

The heavy sums are about a tenth quicker without the checks. And what runs Bravo is
slower, in three runs alike: the interpreter and the code machine code calls come out of
the compiler differently when nothing in them is checked (I haven't followed why; the
checks themselves can't be it). So the checks stay: a tenth isn't worth the crash screen
that says where a sum went wrong, the loops where it matters most already use sums that
go round (the decoders' transforms), and it's a small part of the voice's gap to the
tool, which is still not explained.

## How it feels, measured (2026-12-23)

The first of the ways to put right what's slow to a person (asked on 22 December): before
making anything quicker, a measure of it on the computer Theos is used on, since nobody
has timed Theos by hand on a real one and the test machine's times aren't a real
computer's.

**What's kept** (`feel.rs`; a few hundred numbers, nothing made as it goes):

- **A picture**: everything drawn after something changed, and sent to the screens; how
  long drawing took and how long sending. The main loop already took those times for two
  log lines of its own.
- **What the keys and the pointer wait**: from when the first of the waiting key presses,
  clicks or moves arrived (stamped as it's put in their queue, `ps2::push`) to the end of
  the turn that dealt with them, when the picture is sent and the pointer in its place.
- **A turn of the main loop**: while one lasts, nothing else is looked at, so the longest
  turn is the longest Theos didn't answer. (A turn the computer slept through isn't one.)
- **An app opening**: from a separately running app being started to its first picture.
- **A search**: each time what's typed into the Applications menu is looked for.

For each: the last 256 (their middle one is "usually"), the longest, how many, and how
many were longer than a person notices (a picture: 16.7 ms, a showing of the screen at 60
a second; a wait or a turn: a tenth of a second).

**Where it's said.** In the log once a minute, when anything was drawn or done (`feel:`).
In Settings > This PC, a card "How it feels" (a picture usually and at most, how many
missed a refresh, the keys to the screen, and the longest not looking when that was over
a tenth of a second). And as a step of "Check this computer", "How it feels", which makes
fifteen: good, or worth knowing when the usual picture is longer than a refresh or the
usual wait longer than a tenth of a second, with its figures kept for the next check to
compare with.

**The first figures**, from this Raspberry Pi 4's own processor (the ARM kernel in a
virtual machine at real speed, one screen of 800 by 600, the kernel the tests use):

| | |
|---|---|
| A picture, the plain desktop and Settings scrolled | usually 6.5 to 8.7 ms (8 drawing, 3 sending), 26 to 30 ms at most |
| A picture with the Applications menu open (frosted glass) | usually 27 ms, 241 ms at most; 17 of 25 later than a refresh |
| The pointer moved, nothing else changing | 0.1 ms to the screen |
| A game (Mines) from started to its first picture | 212 ms |
| A search with nothing in storage to look through | under 3 ms |

**Two of these figures were wrong** (found the same day, later; "What a long turn went on",
below). The 241 ms was the test machine's, not Theos's: Theos logs a line at the menu's
first picture, QEMU wrote that line to an SD card that was busy, and Theos waited for it
inside that very turn. With the log kept in memory the menu's slowest picture is 65 to 77
ms, and usually 12 to 15. And the game's 212 ms was with one core, as the tests ran then;
with the Pi's four it's 172. So the menu's glass is not something a person would feel on
this processor, and I said it was.

The same line in the E6530's and the Ryzen PC's next logs will
say what a real screen of 1600 by 900, or 4K, costs. (The PC kernel in the test machine
says 150 to 175 ms a picture: an emulated processor, and no measure of a PC.)

## An update that can't break the computer (2026-12-23)

The second of the six "built differently" proposals (22 December), taken first because it
stands alone: other systems still leave a computer that won't start when an update goes
wrong, and Theos's own stick got a new kernel at every push with nothing to go back to.

**How it goes.** Three files in the boot partition's `boot` folder:

| File | What it is |
|---|---|
| `kernel` | The newest Theos here |
| `lastgood` | The one before: the kernel an update replaced, if that one had reached the desktop from this stick or disk |
| `starts.txt` | `good`, or `new` and a count: `new 0` is written by the update, the digit by the boot loader, `good` by Theos |

- **An update** (the stick updater a push runs, `tools/update-stick.sh`; Theos's own update
  of an installed Theos, `update.rs`) keeps the kernel it replaces as `lastgood` when
  `starts.txt` says `good` or isn't there, and writes `new 0`. A kernel that was itself
  still on trial isn't kept: the one before it stays. Where the boot partition has no room
  for two kernels, nothing is kept and the update goes as it always did.
- **The boot loader** (`loader/src/starts.rs` decides, `main.rs` does) reads `starts.txt`.
  `new 0`: writes 1 over the digit and starts the kernel. `new 1`, so it was started once
  and never said it got there: writes 2 and starts `lastgood` instead. `new 2`: writes 3
  and gives the new kernel its second try (the first failure may have been a power cut).
  `new 3`: `lastgood`, from then on, with nothing more written. So nobody meets two bad
  starts in a row, and a kernel that can't start here is tried twice in all. The digit is
  one byte written over in place; with `good`, or no file, nothing is written at all. It
  tells the kernel what it started and why in a boot word of its own,
  `theos.started=lastgood,failed,1` (empty when nothing is on trial; a word of that name
  in the settings file is taken out first).
- **A file that's missing or damaged.** If the kernel that was to be started isn't there,
  isn't an ELF file whose parts lie within it, or (a new one, where the loader carries a
  key) is signed with that key over other bytes than it has, the other of the two is
  started and Theos says so. That's what a stick pulled out in the middle of an update
  looks like.
- **By hand.** Holding the Down arrow or Space as Theos starts (where there is a
  `lastgood`) gives two lines to choose from, the newest and the one before; the newest
  starts by itself after 20 seconds. The loader looks for the key twice: at its first
  moment, and again when it has read the kernel, which takes the second or two a person
  needs. Nothing is counted for a start chosen by hand.
- **Theos** (`starts.rs`, `Desktop::started`) says `good` when it has reached the desktop
  and a key or a click has come, or half a minute has passed, whichever is first. Started
  as the one before, it tells the person why in a notice and in Settings > About
  ("Started"), and says nothing in the file.

**Checked.**
- The deciding by itself, `rustc --test loader/src/starts.rs`: 8 checks (a new kernel that
  works; one that never gets there; a power cut at its first start; nothing to go back
  to; that every count is one digit).
- In the test machine, on a stick's image with the signed loader and kernel, PC and ARM
  alike: a new kernel that works is on trial once, says good, and the next start is
  quiet. One that stops before the desktop (boot option `testhangnew`) over five starts:
  it stops, the one before with the notice, it stops, the one before, the one before.
- On the PC: one byte changed in a new kernel; the kernel's file gone; the file cut short
  to 9 MB: the one before each time. Down held as it starts: the two lines, and the one
  before by choice. A stick with neither file, Down held: started as ever. The loader as
  it was before this, with `new 0`: no going back, as before, and the kernel says good by
  itself.
- Theos's own update (boot option `selftest=update`) on four disks: none of this there
  (the kernel is kept, `new 0`); a kernel still on trial at `new 2` (the one before it
  left as it was, `new 0`); a proven one with an older `lastgood` (replaced by the kernel
  that was there); no room for two (nothing kept, said in the log, updated as before).
- The stick updater on a folder that stands for a stick (`THEOS_STICK_DIR`,
  `THEOS_STICK_KERNEL`, `THEOS_STICK_FREE`): the same four, and a stick with room for no
  second kernel at all, and one that has the new kernel already.
- Every volume written to came out sound by `fsck.fat`.

**What it doesn't do, and what's untried.**
- Nothing here has met a real computer's firmware: the loader writes one byte through the
  firmware's own FAT driver, and reads its keyboard. If the write is refused, nothing is
  counted and Theos starts as before. A firmware set to start fast may not have the
  keyboard ready that early.
- "Reached the desktop" is the desktop up and a key, a click or half a minute. A screen
  that stays dark for a reason the kernel can't tell (a picture the monitor won't show)
  still counts after half a minute. For that there's the key.
- It's kept by stick or disk, not by computer: a stick's kernel that reached the desktop
  on one computer isn't on trial on the next.
- A start by BIOS doesn't count and can't go back (its loader reads the boot partition
  and never writes it); Theos says good by itself there.
- A second kernel is 45 MB of the boot partition.
- A stick or disk made before has the loader it was made with until that's replaced: its
  kernels are kept and marked all the same, and started as they always were. A stick's is
  replaced by `THEOS_STICK_LOADER=1` with a push (`tools/update-stick.sh`: the new one
  beside the old, checked, switched; the old one kept on the stick as `grubx64.old` and on
  this computer), and only when its owner has said so: with Secure Boot on, each PC then
  asks once to accept the new loader. The stick at hand got it on 23 December, after the
  very file had started the shipped kernel behind shim in the test machine.

## What a long turn went on, and a test machine that can be timed (2026-12-23, later)

Third on the list of what's slow to a person (22 December) was "nothing long on the core
that reads the mouse": early in December the desktop had been up and deaf while photos
were decoded there. Before moving anything, the measure of how it feels was taught to say
what a long turn was spent on, and then the long turns were looked for. There weren't
any. What was found instead was that the test machine itself couldn't be timed.

**The measure names what a turn went on** (`feel::doing`). The main loop and the desktop
say what they're doing as they go, 35 names in all ("USB devices", "looking through the
library", "apps that run separately", "drawing", "sending the picture"): a name costs a
look at the clock. A turn longer than a tenth of a second is said in the log as it
happens, with what most of it went on, twelve a minute at most:

```text
feel: busy for 303 ms without looking at the keys or the pointer, 301 ms of it on sending the picture
```

and the minute's line, Settings > This PC and "Check this computer" name the longest the
same way. On a real computer that's the whole of what there is to go by, and it's what a
day of time stamps put in by hand gave here.

**What was looked for, and not found.** On this Raspberry Pi 4's own processor (the ARM
kernel as it's shipped, in a virtual machine at real speed, with one core unless it says
four; the first row is the kernel the tests use):

| | |
|---|---|
| The first minute after start, with the sample photos, and with a library that has something in every folder | no turn over a tenth of a second; the keys and the pointer waited 0.2 ms |
| The Applications menu opened three times and a search typed, 800 by 600 | 34 pictures, usually 12 ms, the slowest 65; the keys waited 4.9 ms as a rule, 68 at most |
| The same at 1280 by 800 | usually 15 ms, the slowest 77; waited 7.2 ms, 80 at most |
| Sixteen apps, each opened at start with that library, four cores | no turn over a tenth of a second in any |
| An app that runs separately, from started to its first picture, four cores | 99 ms (Clock) to 172 (Mines); Discover 500 |
| The same with one core | 188 to 246 ms |

So the item was out of date: what held the desktop up at start in early December has been
moved since (the photos' small pictures are kept, apps run on other cores), and nothing is
long on that core now on the slowest processor Theos runs on. Discover's half second to
open is the one figure here a person would notice.

**Three false alarms, all the test machine's.** Each looked like Theos standing still:

1. *The pointer 0.7 s late, and "busy for 6.6 s"* (while the Steam Deck's touches were being
   tried): QEMU writing a screenshot to the SD card, the guest waiting at its next device
   register. Since then the pictures are written into memory.
2. *Books taking 17.6 s to open*: a screenshot again, on a Pi that was swapping; the script
   said so itself ("the picture took QEMU 8.3 s to write"). Opened again with no picture
   in the middle: 180 ms.
3. *"Busy for 6.0 s on the keys and the pointer" with the menu open*: no screenshot this
   time. Theos had logged a line in that turn, and QEMU writes the log to the card as
   Theos says each line, Theos waiting for it. Now the log is written into memory as well
   (`test.sh`: the file in the output folder is a link while the test runs, and a file
   again when it's over).

The card was busy each time for the same reason: a kernel had just been built. With the
pictures and the log in memory, the same sessions show no long turn. And the tests ran
QEMU with one core unless told otherwise, where apps that run separately share the first
core in turns: `--smp 4` for timing those.

**Two faults of the measure itself, found on the way.**
- An app's opening was timed to the first picture `Hosted::tick` saw fresh. A window being
  opened is drawn every tick, and the drawing took the picture first: the Clock was timed
  to its second picture (160 ms for 97), and Writer, Spreadsheets and Paint weren't timed
  at all. Now whichever sees the first picture takes the time.
- The table of names had room for 24, and from the twenty-fourth on every name's time was
  added to that one: a slow picture on the emulated PC was said to have gone "on the
  Family Pack". It has room for 48 now, and one more than that would be counted as "other
  things", never under another's name. I had already changed the Family Pack's copying on
  the strength of it (a piece sized by the drive's speed instead of half a megabyte a
  turn); that came out again, unmeasured as it was.

**Not done.** The pointer is still moved by the main loop: if a turn is ever long, it
stands still. Whether a copy in the background (the Family Pack at a new stick's first
start, half a megabyte a turn) makes long turns on a slow stick isn't measured; the
measure will say so in a real log if it does ("... of it on the Family Pack").

# What everything is built on

## The mathematics core

`src/math` holds the numerical pieces more than one part of Theos uses, written and checked
once (`tools/mathtest`) and kept free of the kernel, so every host tool that checks a part
builds them too (a tool that includes `src/g3d` or `src/speech` also includes `src/math`
as `mod math` at its top): four numbers at once in the vector registers (`f4`: NEON on ARM,
SSE2 on a PC; the 3D core's grain filter and tree of boxes and the natural voice's
convolutions share it), the one function that spreads work over the cores (`par`: the
kernel gives it `smp::run` once), sines and cosines of a fraction of a turn (`trig`, 6.4
times quicker than libm's, within 2e-7), the scrambled Sobol numbers and a plain random
hash (`seq`), and spherical harmonics (`sh`). Before it, the 3D core and the voice each had
their own copy of the vector code and of the runner. What belongs to one part stays there:
the codecs' transforms (their numbers are checked against FFmpeg's to the last bit), the 3D
core's matrices with Vulkan's conventions. Moving the voice onto it changed nothing it
says: the same sentence comes out bit for bit the same.

For the Experiments app (2026-12-06) it gained four solvers:

- `poisson`: Poisson's equation between walls by multigrid (V-cycles of red-black
  Gauss-Seidel sweeps, what's left summed onto a grid of half the size, the answer added
  back smoothly). Measured: what's left is 30 times smaller after each cycle on 64 x 48,
  320 x 192 and 512 x 256 alike (34, 29 and 29).
- `fluid`: Stam's Stable Fluids on a staggered grid (flows kept on the cells' sides, so
  "as much in as out" is exact once the pressure is found: a random flow's squeezing goes
  from 37 to 0.000008 in eight cycles), the ink carried by looking back and then forward
  again (MacCormack: a blob carried a third of the way round a whirl keeps 78% of its
  height, 33% looking back only), kept within its neighbours' values (stirring for four
  seconds makes no ink and loses 2.3%). The three inks go together through `f4`. Putting
  small swirls back (vorticity confinement) is there but off: left running it feeds on its
  own grain and speckles the ink.
- `fft`: a complex FFT, and on it cosine series (waves between walls) by Makhoul's
  one-FFT method, one way and both.
- `wave`: a pond as a sum of standing waves, each swinging at water's own rate for its
  length, ω² = (g k + s k³) tanh(k d) (gravity, surface tension, depth), and stepped
  exactly whatever the step: one multiplication a wave and one transform back to heights.
  Against the formula a standing wave is right to 0.00002 of its height after 300 steps;
  without friction the energy after 8 seconds, off the walls and back, is what the pebble
  gave to a part in a thousand; rings are the same each way to 2 parts in ten million.

`src/sim` makes the two scenes of them, free of the kernel too (`ink.rs`: Beer and Lambert's
law for ink on paper; `pond.rs`: Snell's law to the floor, the caustics from the surface's
curvature, the sun's sparkle), so `mathtest ink|inkdark|pondpic out.ppm [w h seconds]` draws
them on the host. On a Raspberry Pi 4's four cores: the ink's 288 x 160 cells 5.9 ms a step
and 3.1 ms a picture at 1280 x 720; the pond's 512 x 256 waves 4.9 ms a step and 10 ms a
picture. `src/lab.rs` is the app and the two screensavers; `selftest=experiments` runs the
solvers and both pictures with the PC's own vector instructions.

For the Photos editor's Fix tab (2026-12-06) the core gained `poisson::Fill`, Poisson's
equation inside a region of any shape whose edge holds its values (red, green and blue at
once through `f4`), and `fft::Fft2`, the FFT of a grid. A coarse grid's cell is free only if
all four of its are; free when any was, the region grows at each size until nothing holds it
and the cycles run away (they did). Measured: holes of every shape (a disc, a ring, a hair a
cell wide, one against the grid's wall) filled to 0.005 of the field round them in 11
cycles; what's left 8 to 10 times smaller a cycle for holes 64, 256 and 1024 wide alike; a
256-wide hole 5.4 ms a cycle on the Pi (a 1024-wide one waits on memory: 133 ms).

`src/retouch.rs` (free of the kernel; `mathtest heal|dust in.ppm out.ppm` runs it on a real
photo):

- `find_source`: where a spot's cover comes from. The ring round the spot is compared with
  every place in a window round it at once (the sum of squared differences as three
  correlations: products of FFTs, on a copy at most 256 cells wide), places that would cover
  the spot with itself left out (another correlation), a little cost for distance; the best
  then looked at pixel by pixel. A blob on a repeating pattern: the cover lines up with the
  pattern (an offset of whole periods), found in 31 ms on a 480 x 320 picture.
- `heal`: the cover blended in by solving for the difference between picture and cover
  round the spot, spread smoothly over it (a membrane, which keeps the cover's own detail).
  A cover from where the light is 15% brighter meets its edge within 0.6 levels (pasted:
  10.4). Where the painting stopped short of the thing, the spot first grows over edge pixels
  far more unlike the cover than the edge's middle size (else the membrane smears them in).
  A tree on the horizon of a 1920-wide photo: found in 90 ms, covered in 33 ms.
- `dust`: opening and closing with a square (van Herk and Gil-Werman's three steps a value,
  whatever the square's size) give what stands out lighter or darker than its surroundings;
  it's dust if it stands out more than 6 times the photo's grain (from the Laplacian's middle
  size) and 5 times the average of what stands out round it (fainter stretches joined on, as
  edge finders do, so a faint hair is one hair), is no bigger than the square (or thin, and
  no longer than thirty), has no more than three other things found near it (texture comes
  in crowds), and what's round it is all alike (a bird's wing joins its body, a mast its
  boat). Filled with `Fill`. A made-up 1600 x 800 old print with 70 specks and 5 hairs: 73
  filled in 119 ms (two hairs lying over trees left: what's round them isn't alike). The
  five 1920-wide demo photos, which have no dust: 1, 10, 14, 16 and 108 filled (single
  specks of rock on snow, far-off birds, bits of leaves: dust to look at), every one said in
  the log with what was left alone and why.
- `faded_tables`: each colour stretched from its 0.4% to its 99.6% level, then bent so its
  middle comes a fifth of the way to the others'. (Five photos faded two ways, as dyes fade
  and evenly: a fifth was about as good as none or a quarter, three quarters worst every
  time, turning a warm photo cold.)

Then two more (2026-12-06, later), for noise reduction and big spots:

- `dct`: the 8 by 8 cosine transform (JPEG's) four numbers at a time, and on it Yu and
  Sapiro's denoising: every block two cells apart into cosines, those under a few times the
  noise's spread dropped, back, each cell the average of its sixteen blocks (sparser blocks
  counting for more). The spread is found from the finest diagonal detail's middle size
  (Donoho and Johnstone), on the plane and the plane halved. Measured: noise of spread 12 on
  a test picture found as 11.8, the picture 26.6 dB from clean before and 42.3 dB after, an
  edge of 70 levels still 60 or more across four cells; a 1024 x 1024 plane 73 ms on the
  Pi's four cores. `retouch::denoise` does brightness and two colour differences in bands
  of rows (little memory for a big photo), skipping a plane with nothing to take out (a
  JPEG's colour); a 1920 x 1280 photo 1.0 s on the Pi, the editor's 1024 x 682 copy 0.3 s.
- `patch`: filling a hole from patches (Wexler, Shechtman and Irani 2007; the matches by
  PatchMatch, Barnes and others 2009), on halved copies first, in sixteen bands of rows
  that read only their own matches (the same answer every time, on any number of cores);
  votes weighed by how much closer than the closest patch over the cell; the edge blended
  as `heal` does, with the patches as the cover. Measured: a hole 52 wide in a repeating
  pattern filled exactly (0.0 levels off, 25.2 filled smoothly); a straight edge through a
  hole carried across with none of 2109 cells on the wrong side; a hole 120 by 80 in 600
  by 400 in 99 ms. Tried and dropped, on real photos: starting the smallest copy from a
  smooth fill and comparing all of each patch (smooth patches matched smooth places: blurs);
  even votes (blurs); votes weighed against the usual match (a cell with no close patch was
  never made anything); searching three times the hole's size round it (a sea matched the
  sky above it); rebuilding the hole from its matches' Laplacians, screened or not (the
  thing's leftovers round the hole spread into coloured glows, or blocks stayed).
- Which covers a spot: one place, unless the spot is big (2,500 pixels on the editor's
  copy) and the best one place fits poorly (rated over 1.0: the difference round the spot
  per cell over how much its surroundings vary). A tree on a sunset horizon rated 0.21 and
  came out better from one place; leaves (1.8), snow (2.2) and waves (6.0) better from
  patches.
- Zoom: the editor's view samples the photo (the small copy, or a copy decoded again at up
  to 3072 pixels when zoomed past it) through the turn, straightening and crop, a
  straight-line mapping worked out from three corners; faded colours use the whole photo's
  counts and clarity reaches as far as on the whole, so a part looks as the whole will.

`selftest=retouch` runs a spot on a pattern, a cover from brighter light, twenty specks of
dust, a big spot built up from patches and noise taken out, with the processor's own vector
instructions.

For six more experiments (2026-12-06, later still) the core gained:

- `grid`: a point's neighbours found by sorting the points into cells as wide as the reach
  (a counting sort); checked against looking at every point.
- `pbd`: particles and links (and triangles keeping their area), stepped by XPBD in many
  small steps with one nudge each (Macklin and others, "Small Steps", 2019); links can
  tear. Measured: a rope of 40 rigid links swung down for 3 s stays within 0.63% of its
  length (40 steps a frame); a cloth 24 by 18 hung by two corners 1.5 ms a frame, and torn
  when a corner is pulled hard; jelly dropped on a floor keeps its area to 0.1%.
- `pbf`: position-based fluids (Macklin and Müller, 2013) in two dimensions: each drop's
  density held at rest (only pushed apart, never pulled: a free surface), a small push for
  drops very close, a little of the neighbours' speed shared (XSPH). Drops on top of each
  other (pushed into a wall together) are given a direction to part in. Measured: 4,680
  drops let go as a dam settle in 15 s squeezed 9% at most, every drop in the box; 18 ms a
  frame on the Pi's cores. Two steps a frame let falling drops pass through each other and
  pile up squeezed three times over; four don't.
- `shallow` (2026-12-11): water as its surface, the shallow-water equations along a channel
  (columns of depth and flow) by Kurganov and Petrova's central-upwind scheme: second order,
  depths never below zero, nothing special where the floor is dry; as many short steps as
  the fastest wave needs (under half a column a step). `Spray`: loose drops thrown where the
  water runs up a wall, breaks down a steep front or jumps (fast shallow water into deep),
  taken from the columns round them and given back, with their push, where they land (over
  five columns: one column's worth made notches and spikes). Measured (`mathtest shallow`):
  still water stays still; a 1 m dam let go onto a dry floor after 1 s is 0.446 m deep
  where it stood (Ritter: 0.444), the flow there 0.928 m²/s (0.928), the profile within
  0.12% of the depth on average, a centimetre deep 5.24 m out (5.32); a 4 m tank half a
  metre deep sloshes every 3.612 s (2L/√(gh) = 3.612), 61% of the wave left after 12 s;
  tipped 0.2 rad the water settles sloping 0.2027 (the tangent: 0.2027); water in the
  columns and in flight together the same to a part in a million; a frame's worth of the
  Experiments' tank (160 columns, 11 short steps) 0.36 ms on one core of the Pi, where the
  drops take 14 ms a step on four. (The Experiments' two glass-tank scenes built on these,
  "Pouring water" with the drops and "Waves in a tank" with the columns, were replaced by
  "A pool" on 2026-12-11: see below. The beach still uses the columns.)
  A floor that isn't flat (for the beach): Audusse and others' hydrostatic reconstruction
  (2004) at second order, each column's surface and floor slope reconstructed, the depths
  either side of a face taken over the higher of the two floors, and the floor's push
  inside the column added at its middle. Still water stays still over any floor; depths a
  column can't reach on a slope (the reconstruction would make one side below zero) are
  set to keep its water, or flat where the surface is level with a wet neighbour, so the
  water's edge doesn't creep. (First order left films a few centimetres thick standing on
  the sand: the beach flooded.) An open sea at the left: waves come in and go out through
  it, the depth and flow at the edge from the characteristics (the incoming one from the
  sea's wave, the outgoing one from the water inside). Measured: water at rest over a
  bumpy floor with a hump standing out of it moves less than 1e-5 m/s; a solitary wave
  (height 0.0185 of the depth) runs up a 1 in 19.85 beach to 0.0875 of the depth,
  where Synolakis's experiments and formula (1987) give 0.0861.
- `rd`: Gray and Scott's reaction and diffusion with Karl Sims's nine-point Laplacian, four
  cells at a time: 8,000 steps of a 160 x 160 coat in 0.61 s; leopard's numbers make 79
  separate spots, zebra's 13 long bands.
- `fractal`: the Mandelbrot set's smooth count, four points at once in single precision
  while the points are 2e-6 apart or more, double precision deeper; the main heart and the
  left bulb known by formula. Single and double agree within 0.02 where points run off
  soon. 640 x 400 of the whole set in 8 ms; at a billion times closer in Seahorse Valley
  (2,323 steps a point) 0.5 s.
- `orbit`: Newton's gravity in double precision by leapfrog. The Earth comes back within
  5e-5 AU after a year and keeps its energy to 4e-13 over a century; three bodies on
  Moore's figure of eight come back within 2e-5 after a period.

`src/sim/{liquid,cloth,patterns,mandel,planets,sand}.rs` are the scenes, behind
`sim::Scene` (stepped, drawn, pointer, buttons, a hint and figures), drawn with
`sim/paint.rs`; `mathtest scene <name> out.ppm` draws any of them on the host.

For sound (2026-12-06, last of the day) the core gained:

- `audio`: the cookbook's biquads (low and high pass, peak, shelves; the formula's gain and a
  tone's measured gain agree to 0.01 dB); BS.1770-4 loudness with its K weighting at 48 kHz
  (its own check, a full-scale 997 Hz tone in one channel, reads -3.01 LUFS; silence gated
  out); a leveller on short-term loudness (quick down, slow up, held in silence: passages 13
  LU apart both within 1.3 LU of its -18 aim); a limiter (instant down, 0.1 s back; a tune
  turned up four times never over); the windowed-sinc rate change, now also the video and
  music engine's (a 1 kHz tone from 44.1 to 48 kHz 75.7 dB clean).
- `spectral`: short-time spectra and bands for the moving bars; noise reduction with the noise
  learnt from the quietest tenth, Wiener's gain from Ephraim and Malah's decision-directed
  signal-to-noise ratio, square-root Hann windows halfway overlapping, worked through
  streaming (little memory for a long song). Hiss on a melody: 11.2 dB clean before, 19.4
  after; 20 s of stereo in 0.36 s on the Pi. (A test of three tones held 20 s is what hum
  looks like: it took them out too.)
- `stretch`: WSOLA with 32 ms pieces, each moved by up to 10 ms to the best correlation
  (coarse then fine); 440 Hz stays 439.5 Hz at 0.75 and 1.5 times; three minutes a quarter
  faster in 1 s on the Pi (it was quadratic until input stopped being shifted along every
  piece); with the resampler, an octave up gives 880.4 Hz.
- `restore`: Burg's method fits each 4,096 samples, misses beyond eight (to four) times the
  local usual miss and at least -54 dB are clicks, mended by least-squares autoregressive
  interpolation (Cholesky). 60 clicks on a melody mended, 20 times nearer clean; a clean
  melody left exactly as it was. (Judged against the whole block's usual miss, notes' starts
  counted as clicks; without the floor, a very clean recording's gentlest onsets did.)

`src/soundfx.rs` is the stage everything plays through (`hda::queue`): bass and treble shelves,
clearer voices (+6 dB at 2.8 kHz, -4 dB below 200 Hz), the leveller, the limiter; untouched
when all is normal. `selftest=sound` checks it and the mathematics with the processor's own
vector instructions.

For graphics (2026-12-06, later still) the core gained, and Theos uses:

- `colour`: sRGB and linear light (the photo editor's tables and the 3D core's conversions
  now come from here), OKLab (Ottosson's figures for red to five places), the Planckian locus
  (Kim et al.) with tint as Duv: sRGB's white comes out 6501 K, Duv +0.0032 (D65: 6504 K,
  +0.0032), and a light's temperature is found again within 0.05%. White balance is von
  Kries gains between two lights; the "shades of grey" estimate found a room lit by 3200 K at
  3198 K. A picture's main colours by k-means in OKLab, WCAG contrast, chroma brought into
  range keeping lightness and hue. Used by: the editor's Temperature (mireds, cooler the exact
  inverse of warmer), Auto white balance (in QEMU, a page under a 3800 K lamp read as 3817 K
  and came out white), Night light (`screen.rs` scales each channel on the way to the screen;
  white is (255, 200, 132) at 3400 K) and the highlight colour picked from the background
  (`gfx::accent`, which the desktop and the apps that used their own copy of Theos's blue now
  share).
- `blur`: a Gaussian of any size for the same cost per pixel (three box blurs, Kovesi's
  widths: within 6.4% of a true Gaussian's shape along a line; under 3 pixels the Gaussian's
  own weights, within 0.03%), on 16-bit planes, pixels (opacity weighed in: no dark fringe)
  and floats, rows and then strips of columns on every core: a 1920x1080 picture at 20 pixels
  in 84 ms and a 24-megapixel plane in 435 ms on the Pi's four cores (210 ms for the first in
  the ARM kernel under QEMU). And a blurred edge's profile (½ erfc), which `Canvas::shadow`
  now draws. Used by: the editor's clarity and sharpening (the same strength as before),
  Glow (what's lighter than the middle, blurred and screened over), Background blur (from
  nothing a sixth of the picture from the focus to all of it at five twelfths) and the glass.
- `resize`: linear, Catmull-Rom and Lanczos filters widened when shrinking (fine stripes
  shrunk 4 times: 8 levels of 120 left, against every fourth pixel's 120), cubic sampling
  (a photo turned 3 degrees and back: 50.8 dB, against 39.9 sampling linearly; straightening
  now uses it), warping through any map, homographies, finding a page (Otsu, labelled
  pieces, convex hull, the quadrilateral of most area) and its true shape (Zhang and He's
  camera from four corners: exact on pages photographed at an angle, where the sides'
  lengths alone were 72% off). Enlarging twice: cubic 51.2 dB, Lanczos 50.9, linear 38.3, so
  print enlargements use the cubic and shrinking uses Lanczos (12 megapixels to 1600x1200 in
  335 ms). Used by: the editor's "Straighten a page" (in QEMU: found in a 480-pixel copy,
  flattened to 933x1200 for a page 850 by 1100, within 0.6%; saved full size in 650 ms).
- `curve`: Béziers flattened by Wang's formula (a quarter circle of radius 100 within 0.25 in
  12 pieces), strokes as pieces all one way round for the nonzero rule (mitred, round and
  bevelled joins, cut, round and square ends, the mitre limit: areas within 0.4% of the
  exact ones), dashes, centripetal Catmull-Rom through points. Used by: PDF strokes (now with
  the file's joins and mitre limit, `j`, `M` and the graphics state's LC/LJ/ML), Paint's line
  and brush (each stroke a coverage mask, so pieces overlapping don't darken).
- `motion`: CSS's cubic-bezier easing (its "ease" is 0.8024 halfway, as in browsers) and a
  critically damped spring stepped exactly. Used by: the desktop's fades, Photo Frame's
  cross-fades and the wheel's glide (the app scrolls as before; the desktop puts its list
  back and springs it there through `scroll_info`/`set_scroll`, so every app with a scroll
  bar glides; caught in QEMU at 180 of 240 pixels on the way).

`selftest=graphics` checks these with the processor's own vector instructions and cores,
and where they're used (a hand-made PDF's mitred, round and bevelled joins too, by the pixels at
a Λ's apex: `tools/pdftest check` since 24 December 2026): a page found and flattened by the editor, glow beside a light and nothing far
off, background blur at the corners and not at the focus, auto white balance on 4000 K
(-60), a highlight from an orange picture.

Then six more (2026-12-07), each replacing copies or giving the system something new:

- `sun`: sunrise, sunset, solar noon and civil twilight (NOAA's solar calculator, refined at
  the event's own time) and the moon's phase and the next new and full moon (Meeus's main
  terms). Against PyEphem over a year at eight towns from 64°N to 34°S: sunrise and sunset
  within 0.11 minutes, the moon's lit part within 0.2%, new and full moons within 0.4 hours.
  `src/places.rs` has about 120 towns with their time zones and summer-time rules. Used by:
  Settings > Date & time's "Where you are", Night light at sunset, the Clock's and the
  Calendar's sun and moon (in QEMU: London on 7 December 2026, sunrise 7:52 AM and sunset
  3:52 PM, the almanac's 7:53 and 3:52; the new moon on the 9th and the full moon on the
  24th marked).
- `rand`: one random-number generator for Theos's own randomness (SplitMix64; the system's
  stream one atomic add, so every core draws at once), numbers below n unbiased (Lemire's
  multiply instead of a remainder) and fair shuffles. It replaced five: the games', Music's
  and the slideshow's shuffles, the spreadsheet's RAND and RANDBETWEEN, the Encyclopedia's
  "Surprise me", the sand experiment's. A die thrown 600,000 times: chi-squared 2.7 (the
  0.1% bound is 20.5); every order of four things in 240,000 shuffles: 19.1 (bound 49.7).
- `check`: one of each checksum and hash: CRC-32 and CRC-32C eight bytes at a time
  (slicing-by-8, 822 MB/s on the Pi 4, 16.8 times a bit at a time), CRC-16, FNV-1a, XXH64
  (2,313 MB/s, 7.7 times FNV-1a) and SHA-256 (81 MB/s), against their published check
  values and the xxhash library. It replaced four copies of CRC-32 (GPT, Wi-Fi firmware,
  BitLocker, PNG), two of SHA-256 (BitLocker, PDF passwords), ext4's CRC-32C and CRC-16 and
  Backup's FNV-1a; cryptsetup's BitLocker volumes and 300 files written to ext2, ext3 and
  ext4 (checked by `e2fsck -fn`) as before.
- `similar`: photos that look alike: a perceptual hash (the low frequencies of a 32 by 32
  grey copy's cosine transform against their median; within 4 bits for a photo halved,
  saved as a rough JPEG, 10% brighter, grainier or trimmed 2%, at least 20 apart between
  different photos) and groups by union-find, exact copies first by their bytes' XXH64
  (every pair of 10,000 photos in 174 ms). Used by: Photos' Duplicates (in QEMU: of nine
  photos, the copy in another folder, a half-size re-save, a brightened copy and a PNG copy
  each grouped with their original, the one photo with no copy left out; delete and Undo).
- `linalg`: LU with the largest pivot (solve, inverse, determinant), Cholesky, least
  squares by Householder's QR (a degree-5 polynomial found again from 60 points to 2e-14,
  the normal equations 2e-11) and fits with LINEST's statistics (Excel's office-building
  example to every figure). It replaced the homography's own elimination and the record
  restorer's Cholesky. Used by: the spreadsheet's SLOPE, INTERCEPT, RSQ, CORREL, FORECAST,
  STEYX, LINEST, TREND, MMULT, MINVERSE, MDETERM and TRANSPOSE (`tools/doctest`).
- `smooth`: the 1€ filter (a still finger's jitter: 43 pixels of wandering in 2 s instead
  of 372; a quick stroke 5 pixels behind where a plain filter is 159), a margin a resting
  finger can wobble in, time-weighted averages and a smoothed rate with "time left". Used
  by: touchpads (a resting finger's wobble moves the pointer 0 pixels in 2 s, a long swipe
  1,092 of 1,100) and touch screens' drags (a third as wobbly), the battery's time left (a
  battery drawing 8 W and 24 W in turn: 2.2 to 2.9 hours, where the moment's rate says 1.7
  to 5.0), Backup's "about 4 min left" (within 6% for big and small files mixed).
- `scale` (2026-12-08): round numbers for a chart's axis (Heckbert's nice numbers: steps of
  1, 2 or 5 times a power of ten, about as many as fit), from zero when the numbers allow it
  (Excel's rule: all on one side, the smallest under 5/6 of the largest), the decimals the
  labels need, and every how many labels fit along an axis. Used by Spreadsheets' charts.

And six more the same day, later:

- `fuzzy`: what was meant despite a typing slip: the edit distance with swaps
  (Damerau-Levenshtein, optimal string alignment) against a word or its start, one slip
  allowed in four to seven letters, two in more (with the first letter right), none in
  three, and "ph" heard as "f". 5,000 names looked through in 19 ms. Used by: the
  Applications menu (in QEMU: "calender" finds the Calendar), Contacts', Notes', Music's and
  Photos' search boxes.
- `solve` and `stats`: Brent's method (the square root of 2 in 10 tries) and stepping out
  from a guess until the answer is passed; the normal distribution and its inverse (Acklam's
  approximation and one Halley step: back where it started within 9e-15 from a billionth to
  1), Student's t, chi-squared, binomial and Poisson from the incomplete beta and gamma
  functions. Used by: the spreadsheet's NPV to QUARTILE (44 functions, against Excel's
  examples, SciPy and numpy-financial in `tools/doctest`) and Goal Seek (`src/doc/goal.rs`;
  in QEMU: a loan's payment aimed at 200, the rate 9.24%).
- `aes`: AES once (four copies before: Bluetooth, BitLocker, Wi-Fi, PDF), by tables (111
  MB/s on the Pi 4) or by AES-NI or ARMv8's AES instructions, four blocks at once, used
  only after they give FIPS-197's answers at start (in QEMU: both, on emulated processors
  that have them; the Pi 4 has none). BitLocker's sectors now go through it many blocks at a
  time; cryptsetup's volumes, Wi-Fi's 19 checks and Bluetooth's pairing examples as before.
- `hough`: a photo's lean from its strongest lines near level or upright (the Hough
  transform, then a least-squares line through each one's own edges; the middle of the
  longest lines' leans). Made-up horizons and walls within 0.01 degrees; real photos turned
  by known angles within 0.23. Used by: the editor's "Level horizon" (in QEMU: a photo
  turned 4 degrees levelled by 3.8).
- `hyphen` and `linebreak`: Liang's hyphenation with TeX's American English patterns
  (`assets/hyph/`), and Knuth and Plass's line breaking (on their own paragraph in lines of
  40: the loosest line 0.75 of its stretch, against 3.20 filling each line in turn). Used
  by: Books (justified and hyphenated) and Writer's justified paragraphs.

And `src/holidays.rs` (kernel-free, checked by `tools/mathtest`): seventeen countries'
holidays from their rules, Orthodox Easter included; the Calendar shows the chosen town's.

Then a physics engine (2026-12-07, last):

- `rigid`: rigid bodies in a plane, circles and convex polygons (any outline, its convex
  hull taken), by position-based dynamics as `pbd` moves cloth (Müller, Macklin, Chentanez,
  Jeschke and Kim 2020): 24 small steps a step, in each the bodies moved, then two passes of
  contacts and joints pushing them apart or together, their velocities taken from how far
  they moved, then bounce and sliding friction as impulses. Contacts are found once a step
  (sweep and prune along x, the separating axis test, a face clipped against the other for
  up to two points, a little ahead so quick things don't pass through), and a pair touching
  at two points is pushed at both at once (a 2 by 2 solve, Box2D's block solver for
  positions), so a box lands square. Friction as Coulomb: held while the push along stays
  under grip times the push into it, otherwise an impulse against the slip, at most slide
  times the normal impulse (the positions' and the bounce's: counting only the first made it
  a twentieth off). Groups of bodies that touch or are joined wake together and sleep
  together. Double precision: a resting box sinks about 3 micrometres a small step before it's
  pushed back, below what single precision can tell a few metres from the origin (friction
  was a tenth off; in double, within half a percent). Pins, rods and ropes, each with its
  softness, and a hand that drags a body. Measured (`tools/mathtest`): a 1 s fall 4.908 m
  (4.905), a bounce of 0.8 back to 1.28 m of 2 (1.28), a pendulum's period 2.838 s (2.837)
  with 99% of its swing after 30 s, a box sliding down 20 degrees with friction 0.2 1.52 m in
  a second (1.51 by the formula) and held by 0.5, a tower of 10 within 0.2 mm and a pyramid
  of 55 within 6 mm after 10 s (both asleep), an elastic collision's velocities exactly and
  momentum to 0.00%, Newton's cradle's last ball up 0.60 m of the first's 0.60, 20
  dominoes down, 200 shapes poured into a box in 6.5 ms a step. Used by: the Experiments'
  "Blocks and balls" (`sim/blocks.rs`).

Then solid things in space, and more for the plane (2026-12-08, last):

- `rigid` grew what a game needs: a line with a rounded thickness (walls, posts, capsules)
  and polygons with rounded corners; bodies the program moves (`kinematic`: a flipper, a
  lift) that push without being pushed; gates that stop things one way only; sensors;
  bodies switched off for a while; a list after each step of what met what, how fast and
  how hard (`hits`); resistance to rolling; a length unit other than the metre; and where a
  circle is one of a pair, its touching point found afresh every small step (a ball along a
  wall made of pieces follows the shape, not the plane it first met). Measured: three logs
  stacked rest at 0.250, 0.750 and 1.250 m; a ball at 30 m/s inside a ring of 48 walls for
  3 s never gets past them; a flipper turning at 5 rad/s sends a resting ball off at 4.90
  m/s (1.5 x 3.27, as two such bodies should) without slowing; a ball with 1 cm of rolling
  resistance stops after 7.65 m (7.65 by the formula). Neon Grill Pinball runs on it now
  (walls, posts, targets and slingshots as lines, bumpers as discs, flippers as capsules
  the game turns, the rules reading `hits`); a robot player's games came out the same
  length as on the game's old hand-written physics, with no ball stuck or outside the
  table in 40 games, at 51 microseconds a 10 ms tick.
- `rigid3`: the same in three dimensions. Balls, and convex solids as their corners, flat
  faces and edges (`Hull`): `Hull::build` finds them for any points (every plane through
  three with the rest on one side is a face; points on one plane make one face; a result
  that doesn't close up, by Euler's formula, is refused), and `Body::solid` makes a body of
  whatever points it's given: a ball if they lie on one, a slab if they're flat, the hull
  otherwise, through the points furthest out in 134 directions if there are more than 96
  (a ring of 576 points: a hull of 130 corners in 35 ms). Mass, centre of mass and moments
  of inertia exactly, as a sum over tetrahedra (a lopsided hull: within 0.45% of counting
  400,000 points). Where things touch is found by the separating axis test (Gregorius
  2013): faces against the other's furthest corner, and the pairs of edges whose arcs
  cross on the sphere of directions; a face clipped against the other's sides and four
  points kept; a ball against anything found afresh every small step.
- `contact` and `laws`: the engine in space was first written as the one in the plane is
  (positions nudged apart, velocities taken from them) and needed four separate cures
  before it behaved: friction moved onto velocities (towers trembled), a special case for
  faces at rest (a box on a slope crept 3 mm a second), the pairs gone through in a fixed
  order (a pyramid drifted 6 mm in ten seconds), and a limit on how fast overlaps were
  undone (150 boxes poured from 17 m burst apart). The second version states touching
  as the one problem it is, and none of the four is needed:
  - `contact`: at every touching point, three pushes (into each other, two along the
    surface), each found as what ends that point's own closing or slipping, within what
    it may be: a push into each other never pulls, friction stays within Coulomb's cone
    and at its limit points straight against the slip. That is going downhill, one push
    at a time, on the one function whose lowest point is the motion nearest free motion
    that the contacts allow (Gauss's principle of least constraint), and each small step
    starts from the last one's answer. A held box is then the answer itself, a tower at
    rest starts from an answer already right, and overlaps are undone by a well-damped
    spring worked out exactly for the step (Catto's soft constraints), whose speed a
    second pass takes off again. Along the surface one number serves both directions (the
    2 by 2's larger own value): solved as a 2 by 2, friction at its limit pointed aside
    and sliding boxes were held back a tenth too little.
  - `laws`: momentum, the momentum of turning, and energy, added up for anything that
    moves (`Tally`), followed over a run (`Watch`), with a brake for energy the laws
    don't allow (`ease`). Asked of the engine as tests, they found three faults at once
    that the measured scenes had not: a pair's two bodies were pushed each at its own
    point, so the momentum of their turning drifted by a hundredth in six seconds (now at
    one place half way between, and kept to 14 figures, as Newton's third law says; the
    plane's engine had the same fault and is 800 times nearer for the same cure, and its
    pyramid of 55 creeps half as far); the bounce was worked out at the end of the step
    with the pair as it had turned meanwhile, and perfect bounces gained a thousandth of
    their energy (now in the small step they meet in); and the first brake counted a body
    lifted out of an overlap against what the others had gained by falling. The other
    half of the laws is sameness: the same scene moved 85 m, turned a radian, listed
    backwards or measured in millimetres ends where it did (to 0.06 mm, 0.06 mm, 8 mm
    and 14 figures after 2 s). Both engines now keep the brake as a guard (a group whose
    motion has more energy than it began the step with and gained by falling gives the
    extra back out of the motion within it, its momentum and its turning's untouched):
    it doesn't act while all is well (150 shapes poured, a pinball robot's 40 games: not
    once), and nothing can fly apart on screen whatever is wrong one day.
  Measured (`tools/mathtest`), first version then second where they differ: a 1 s fall
  4.908 then 4.915 m (4.905: 8 small steps a step instead of 24); a bounce of 0.8 from 2 m
  back to 1.28 then 1.27 m (1.28); a box held on a 20 degree slope creeping 0.12 mm then
  0.00 mm in ten seconds; sliding down it with friction 0.2, 0.758 then 0.759 m in a
  second (0.755); a ball rolling down it 1.199 then 1.201 m (1.198); a box sliding at 3 m/s
  with friction 0.4 stopped after 1.148 then 1.146 m (1.147); a 1 x 2 x 3 brick spun about
  its middle axis flipping over 3 times in 20 s, first after 2.73 s (Euler's equations by
  Runge-Kutta: the same), its turning momentum kept to 11 figures; a box dropped askew
  from 3 m flat and asleep after 1.7 then 1.5 s; a tower of 8 boxes with its top 0.16 then
  1.1 mm low (the spring that undoes overlaps gives a little under load) and leaning 0.05
  then 0.4 mm, a pyramid of 30 within 0.04 then 0.11 mm, all still; a box into a box with
  no bounce both going on at 1.000 m/s; a pendulum's period 2.838 s (2.837); a 32-sided
  cylinder staying on a 4 degree slope (2.0 then 0.1 mm in 3 s) and rolling down a 15
  degree one; 12 dominoes down; 150 boxes, balls, prisms and pyramids poured into a tray
  from up to 17 m, none out, all asleep after 7 then 6 s, at about 19 then 9 ms a step
  while they're all moving (a pyramid of 30: 5 then 3 ms), nothing once asleep. Used by:
  the 3D Editor's Drop, Mines (the tiles a mine throws up), the card games (the cards
  when a game is won) and Starbase Breach (a robot's pieces).

## Drawing quickly, memory and the graphics card

Measured in the ARM build under QEMU at 1024x768 (the debug kernel `test.sh` boots, which is
several times slower at pixel work than the release kernel on the stick: the menu's first
frame took 32 ms in the one and 6 ms in the other):

- **Costly steps remembered** (`Canvas::remembered`): frosted glass and soft shadows are
  drawn again only when the pixels they read change (a hash of them, four chains at a time,
  about a third of a nanosecond a pixel), else what they left is copied back. A redraw with
  the Applications menu open: 41 ms before, about 6 ms while what's behind it stays the same.
  A shadow remembers only the band it changes.
- **Pixels mixed four at a time** (`math::px`): exactly as one at a time (every weight checked
  in mathtest), three channels in two multiplies one at a time, or 16-bit lanes of SSE2 and
  NEON for rows: text, sheets laid over, shadows, glass. A row of glyph coverage 3.1 times
  quicker than the loop it replaced. Glass built afresh: its rows blended from rows of the
  small picture stretched once (15 ms to 2), 27 ms to 16.5 in all; shadows' weights from a
  column and a row weight except at the corners (9 ms to 5).
- **Overflow checks** stay on in the release kernel, so a plain sum in a pixel loop pays a
  check each time and can't use the vector registers: hot loops walk slices side by side
  (no sums of places) with wrapping arithmetic. The blur's lines this way: 2.9 ms to 1.9 on
  the host for the glass's three planes.
- **What changed, found once** (`math::diff`): the screen's comparison with what it sent last
  (row by row, only where the desktop says it drew) also fills the turn's map of changed
  tiles of 16 by 16, which the others use instead of looking again. A second monitor showing
  the same looks only at those tiles (every 256th picture whole, and a miss would be logged);
  the Recording Studio takes only those pixels (41 KB a picture where it took the whole 3 MB
  screen, in QEMU at 1024 x 768), follows them through its scene, draws only those parts
  again (32% of the pixels in that recording) and has the coder look only at those blocks,
  which keeps a 64-bit fingerprint of each instead of a copy of the last picture (every 60th
  picture is drawn whole and every block looked at: no block missed in that recording). The
  same 15 seconds took 33 ms a picture before and 10 ms after, with 73 pictures sent again
  while the coder caught up and then 4. On the Pi 4 (mathtest) a 1080p screen is compared
  tile by tile in 4.4 ms, and every tile's fingerprint made in 2.2 ms (one pass along the
  rows; 10.2 ms tile by tile). The frosted glass's memory hashes areas with the same
  fingerprint.
- **Only the window in front drawn again** (`Desktop::draw_top_body`): when all that happened
  is plain typing into it (no Ctrl, Alt or Windows key) or the pointer moving or the wheel
  turning over it (and its list gliding), and a fingerprint of everything else on the
  screens (`frame_key`: the windows, their titles, menus, messages, settings, the clock) is
  the same after as before, and nothing is over it (no menu, message, keyboard on the screen,
  reading bar, a taskbar's glass within reach). Typing in Notes: 11.8 ms drawing and 5.3
  sending a key before, 3.4 and 3.4 now; the screen pixel for pixel what drawing everything
  gives (checked against it).
- **The heap's big blocks** (`tlsf.rs`, a two-level segregated fit allocator) in place of a
  first-fit list: the same few steps however broken up the heap is (the list walked every
  gap), growing a buffer in place when the space after it is free. `tools/heaptest`: 1.5
  million random allocations, frees and resizes (16 bytes to 8 MB, lined up to 64 KiB, the
  heap run out of room 220,000 times), every block's contents checked, the heap walked and
  checked every 25,000 steps, one free block again at the end; on a heap in pieces 0.74 us a
  step against the list's 196 us. The small pool below 4 GiB for older devices uses it too.
- **Video pictures to the screen** (`videos.rs`): each output row's two source rows blended
  at the source's width, each column's samples gathered, then the colour worked out over the
  row at once (the same pixels): 480x360 to 798x598, 4.1 ms to 3.4 in the release kernel; on
  one host core 7.5 to 4.45.
- **The natural voice's exp, tanh and erf**: measured at 2.3% of its time (the convolutions
  77%), so they're left exact: a quicker version couldn't be heard to help, and would change
  the voice.
- **The graphics card's own help** (Intel, Sandy Bridge to Broadwell; not tried on hardware:
  QEMU has none): the night light by each pipe's colour table (`intel::set_night`: only if
  every screen is the chip's and each table is in its ordinary 8-bit mode, read back as
  written; else the pixels are warmed as before); the pointer by the pipe's pointer plane
  (`intel::cursor_*`: a 256 by 256 picture from the same shapes, trusted only once the engine
  says it's showing it; boot option `cursor=software` keeps it drawn); and the second monitor
  Theos lights shown from two pictures in turn (`Screen::set_flip`, `intel::second_flip`: each
  frame drawn into the one not shown, the rows changed a frame ago sent to it too, shown from
  the next refresh: no tearing). Boot option `testflip` tries the two pictures in ordinary
  memory on the first screen: the same pixels as one picture in every screenshot compared.

### The 3D stage's scenes by the graphics chip (2026-12-15)

The first of STATUS.md's six advances, begun. What it is and what the laptop's log must
show: [graphics.md](graphics.md), "Whole scenes"; the 3D core's side:
[3d-graphics.md](3d-graphics.md). For whoever changes it:

- **Three layers, two of them free of the kernel.** `g3d::chip` (what a stage asks of any
  chip) and `intel3d` (that as Ivy Bridge's commands) build with the host tools;
  `intelrender::Stage3d` and `user.rs` are the kernel's glue: memory, copies, the job.
  An app reaches it by `call::RENDER3D` (`SCENES`, `PICTURE`, `FORGET`, `SCENE`).
- **Nothing an app sends reaches the chip unlooked at.** Corners and corner numbers are
  copied into the engines' memory first and checked there (`intel3d::parts`: every number
  names a corner of the job, every picture is one the app gave, every bit of a part is one
  that's known, and nothing the chip doesn't do here is asked of it); a corner's place is
  brought onto the chip's sheet (`safe_place`). The app's memory is read once.
- **Change a command, run the player.** `intel3dplay` knows the length of every command
  Theos sends and refuses the rest, so a miscounted command fails in `g3dtest chip` (and in
  QEMU with `fakeengines`) and not as a hung engine on a laptop. A new program must be made
  of the X driver's pieces (`intel3d::kernels`), which the player recognises by their words.
- **What the engines are made to do changed, so `intelgt::REV` went to 4**: the saved trial
  mark is for the old revision and the engines get a careful first start again.
- **The start-up test is in steps** (`intelrender::test_scene`), each with its own
  sentence for the log, the proven states first; `Can::Holes` and `Can::Marks` are granted
  apart from `Can::Scenes`, and a job that stops the engine is followed by
  `intelgt::render_again`. Worked-out colours in it are for the test's own order of draws:
  change a step and work them out again (the pretend chip in QEMU says if they're right).
- **Each app has its own copy of the stage** (`#[path]`), so its `main` gives the stage
  the chip's calls (`g3d::chip::set_hooks`), as it gives it the clock. An app that doesn't
  draws as before.
- **Lessons from writing it**: the first pictures through the player came out speckled and
  with a black floor, both the test bed's faults (the player's place for a depth within a
  16-byte piece; pictures kept in other memory than the scene), not the commands'. A test
  bed for hardware nobody has to hand needs its own checks worked out by hand first
  (`chip::commands`), before whole pictures are compared.

## The look: glass, light and motion

How the desktop's surfaces are drawn (`src/gfx.rs`, `src/icons.rs`, `src/desktop.rs`):

- `Canvas::glass(x, y, w, h, r, tint, alpha)`: frosted glass over what's already drawn in a
  rounded rectangle. What's behind is averaged down to a quarter of the size, blurred there
  (three box blurs, as smooth as a Gaussian), its colours lifted towards white (dark glass:
  taken down) and made a little richer, the tint laid over at `alpha`, all worked out on the
  small picture; the screen's pixels then only blend its finished colours (bilinear), with a
  fine darker edge and a light line along the top. The dock (tint `GLASS` at 118), the
  Applications menu (152), the small menus (170), dark notices (`DARK_GLASS` at 190), title
  bars (178 in front, 215 behind) and dialog backdrops (black at 110 to 120, r = 0). A whole
  redraw with the Applications menu open took 43 ms on a Raspberry Pi 4's processor (QEMU's
  ARM machine under KVM, 1024 x 768, four cores); the log says it once
  ("display: a redraw with the Applications menu open took ..."), for a real PC's figure: on
  the Latitude E6530 (2012, 1920 x 1080) 31 ms, 1 ms of it sending the picture to the screen. In
  the PC emulator on the Pi (x86 emulated on ARM, far slower) the first blur at full size cost
  3.8 s a frame, at a quarter of the size 0.46 s.
- `Canvas::elevation(x, y, w, h, r, level)`: two shadows from a light above, a wide soft one
  cast down and a close one where it nearly touches (1: a button, 2: a menu or the dock, 3:
  the Applications menu, 4: the window in front or a dialog).
- `icons::tile` lights each app tile as a cushion (a bevelled edge, a gently domed face, light
  from above-left, a highlight on the bevel facing it); `icons::lit` paints each icon once
  (on black and on white, for its transparency), finds its symbol where it differs from the
  bare tile and gives that a fine shadow, and keeps it; every icon drawn after comes from
  there (`icons::draw`, `icons::image` for the smaller sizes).
- Fading in: `Desktop::draw` notes what's newly there (a window opened or brought back, the
  Applications menu, the right-click and dock menus, the power menu) in `appear`; while it
  fades (`FADE`, 140 ms) what was under it is kept (`Saved`) and mixed with it, quick at
  first and settling (ease-out); `busy()` keeps the main loop from idling meanwhile (it can
  otherwise sleep through several timer ticks, and the fade would stall on its first frame).

## Sharp at the larger sizes: a program's paper, and eleven more apps (2026-12-16, evening)

Fifth of the six under "Theos on its own feet": the round of simplifying. The table of
every app against the shared pieces is in [apps/README.md](../apps/README.md); this is how
its biggest gap was narrowed.

- **A picture an app makes itself, for the screen's pixels.** `theos_app::scale()` (new)
  is the scale the window was last told (`event::SIZE`'s `c`: 2, 3 or 4 halves of a pixel
  to a layout pixel; always 2 for an app that isn't `native`). The app makes its picture
  that much bigger and `Canvas::put_pixels_sharp` places it pixel for pixel.
- **A Bravo program's paper** (`apps/docs/src/paper.rs`) is the first: `Paper::new(w, h,
  scale)` keeps the program's dots (`size()`) apart from its picture's pixels. Shapes are
  scaled in one place, `fill` (the rows filled are the picture's; where each row starts and
  ends is asked in dots); letters are drawn at the size they are on the screen; a picture
  is sampled for each of the picture's pixels. At scale 2 every multiplication is by 1.0
  and every division by 1.0, so the pictures are the same to the bit as before
  (`tools/bravotest` doesn't use `paper.rs`, and its told pictures didn't change). A paper
  over 8 million pixels at the scale is made a pixel a dot whatever the scale
  (`SHARP_MOST`): a 2,000 by 2,000 paper at Extra large would be 64 MB.
- **A world in space** (`game3d`, `Paper::whole`) is still drawn a pixel a dot, into
  `small`, and enlarged smoothly into the picture: four times the pixels is four times
  the work each frame. Words and shapes drawn over it afterwards are sharp.
- **What went wrong on the way:** the first try showed a black world. The shared resize
  (`math::resize::resize`) reads a pixel's top byte as how solid it is, and a paper's
  dots have nothing there, so everything came back see-through black. `paper::resized`
  hands it solid pixels and takes the top byte off again. Only looking at the screen at
  Large found it.
- **An app's other windows** (`call::LEAF`) follow its first: `user.rs` reads the owner's
  `status::NATIVE` for a leaf, the leaf's `SIZE` carries the scale, and the stage makes
  the leaf's canvas with `Canvas::with_scale` (it kept the canvas's own width and height
  as the place to lay out in; now `Leaf::inside`).
- **When the size of things changes** while an app is open (Settings > Size), the stage
  sees `theos_app::scale()` change and sends the app `Event::Sized`, as when a filling
  canvas's room changes: the window is described again and its papers made anew. Until
  then a paper made for another scale is fitted (`stage::put_paper`).
- **Who says `native` now.** `apps/docs`: every app but PDF and Paint (`theos_app::arg()`
  1 and 3). `apps/media`: all five. The document apps, Music, the Sound Editor and Videos
  needed nothing but the line: none of them reads `c.px`, `c.w` or `c.h`. What they show
  of pictures (covers, thumbnails, a document's pictures) goes through `draw_image`,
  which enlarges; a film is Theos's to place.
- **Photos** needed two things. The open photo was fitted to its place in layout pixels;
  it's fitted to `c.device_rect(place)` now and put with `draw_image_sharp`, so at Large
  it has the screen's pixels. And zooming wrote the window's pixels itself with the
  place's layout numbers; it walks the device rectangle now, with the scale times
  `c.scale / 2`. **The Video Editor** copied its preview into the window's rows itself;
  it goes through `put_pixels` (enlarged).
- **Large was being turned down at start**, found because the quick test below wasn't
  one: `Settings::from_text` turns a size of things down if it doesn't fit the screen,
  and at start it was given the firmware's picture, which can be smaller than the
  resolution the settings (or the boot line's `res=`) are about to set. `main.rs` reads
  the settings again for the resolution that's asked for when it's bigger; whether it
  could be had is still checked after the switch. On QEMU's ARM machine the firmware's
  picture is 1024 x 768 whatever is asked, so every run there had been at the usual
  size, whatever its library said: **look for `scale 150%` in the log** before believing
  a run was at Large. The first round of looking with documents open was at the usual
  size for this reason, and was done again.
- **How to look at the larger sizes.** `~/.cache/theos-test/tools/largearm.sh TAG APP
  events...`: the Raspberry Pi's build under KVM at 1920 x 1200 with a library whose
  `Settings.txt` says `size=1` (Large); a run takes half a minute. `largetest.sh` is the
  same on the PC's build, which takes three minutes a run without KVM. The pointer is
  moved in layout pixels (1280 x 800), so places are a screenshot's divided by 1.5.
- **The old names.** A kernel carries its mark twice, as `THEOS-KERNEL:` and as
  `SOLON-KERNEL:` (`stamp.rs`), and an update is known by either (`update::kernel_build`).
  The old one goes when no computer runs a kernel from before 16 December 2026. What
  else still says Solon, and why each stays, is under "The name".
- **These notes** were in order of date. They're by subject now, with a list at the top
  (a script moved whole sections and checked no line was lost).

## Locking things (2026-12-15)

The first two steps of [encryption.md](encryption.md)'s plan: what locking stands on, and
locked files in Files. That page has the design, the decisions and the file's layout;
this is how it's built and what went wrong on the way.

- **In the mathematics core** (kernel-free, checked by `tools/mathtest`): `chacha`
  (ChaCha20, Poly1305, the two together, XChaCha20's nonce), `blake2` (BLAKE2b), `argon2`
  (Argon2id, one lane after another, the table taken with `try_reserve` after asking
  `room`), `strongrand` (`Pool`, `Generator`, `Jitter`). All against their standards' own
  examples.
- **`src/lock.rs`** (kernel-free too; `tools/theoslock` builds it): the locked file.
  `begin` gives a header and a `Sealer`; `open` gives an `Opener`; pieces are locked and
  unlocked one at a time. `Opener::again` rewrites the ways in. `lock`/`unlock`/`reslot`
  are the same for a file all in memory.
- **`src/random.rs`**: the pool and generator joined to the computer (RDSEED/RDRAND by
  `asm!`, RNDR, a Pi's generator, `cpu::timestamp` for the timing). `random::init` runs
  after `interrupts::init`, because `cpu::now_us` waits on the timer until the counter's
  rate is known. `random::woke` after sleep and hibernation; `random::event` from the
  desktop's keys and pointer. Wi-Fi's station is seeded and stirred from it (`lan.rs`),
  Bluetooth's stack before every tick (`usb.rs`); `math::rand` gets a number from it too.
- **`src/lockjob.rs`**: the work in Theos storage, a step at a time (2 MiB a step), for the
  desktop's one job slot (`CopyJob` carries a `LockJob`; a folder is packed by the ZIP
  job first, and an unlocked folder goes on to the unpack job, its ZIP deleted by
  `CopyJob::wrap_up`). What a lock or unlock says when it fails goes to Files as a
  dialog (`Files::lock_ended`), not a notice: it's a sentence or two, and a wrong
  passphrase wants typing again.
- **`textfield::PassField`**: a line for a passphrase on `keys::Keys`, so it's typed with
  the layout in use. (`TextField`, which file names are typed on, reads scancodes as a US
  keyboard whatever layout is chosen: a fault of its own, still there, noted here. A
  passphrase that came out one way on Theos and another way everywhere else would have
  been far worse.)

**What went wrong, and is now checked for:**

- **Parts of a file must begin on a cluster's edge.** `Storage::write_part` takes whole
  clusters at cluster offsets (it was made for phone videos in even pieces), and a
  locked file's header is some 200 bytes: the first piece after it was refused with
  "Couldn't read the drive". `lockjob::Out` keeps what's ready until there's a
  cluster's worth. `selftest=lock` is what found it; nothing off Theos could have.
- **A dialog's shade went black as letters were typed.** When only a window's inside is
  drawn again, Files drew its dialog's shade over what was there already, shade
  included; forty letters of passphrase and the list behind was black. Files now paints
  its own ground first. (Rename had the same, at forty letters.)
- **A locked photo left a small picture of itself behind.** Photos and Videos keep a
  JPEG of a few kilobytes for every file they've shown (`PhotoThumbs.bin`,
  `VideoThumbs.bin`, a copy for each person), and keep it for files they can't see
  just now. `lockjob` takes a locked file's out of every such file when the original
  is deleted, and `Storage::write_root_file` keeps them out for as long as Theos runs
  (`lockjob::without_forgotten`), because an app that's open still has them in memory
  and would write them back. Found by asking what else remembers a file; `selftest=lock`
  now checks both halves.
- **`tools/mathtest` hadn't built since 14 December**: `src/sim/view.rs` gained a
  `kprintln!` and the tool had no stand-in for it. It has one now; the count had been
  quoted from the last run that built.
- **A timing source needs more than "never the same twice".** The first collector
  counted any reading whose first three differences weren't nought; a clock stepping
  10, 13, 10, 13 passes that and tells nothing. It now also refuses when readings are
  the same as the one some fixed number before more than 85 times in a hundred.

**Made quicker the same day** (the third of the six next things, begun where it was
nearest to hand):

- **ChaCha20 four blocks at a time** (`chacha::four`: NEON, SSE2, or four plain numbers):
  206 to 350 MB/s on a Pi 4 core. Written first as arrays of four for the compiler to
  put in vector registers, which came out *slower* than one block at a time; the
  intrinsics are what worked, with each of the sixteen registers a variable of its own.
- **Poly1305 on 64-bit numbers** (three pieces of 44, 44 and 42 bits: nine
  multiplications a block where five pieces of 26 bits take twenty-five), two blocks at a
  time: 291 to 411 MB/s. The Pi's processor multiplies one thing at a time, which is
  what holds this half back; two at a time gains 5% there and should gain more on a PC.
- **A file's pieces on every core** (`Sealer::pieces`, `Opener::pieces_from`, on
  `math::par`): a step's thirty-two pieces at once. The same bytes as one at a time,
  which `theoslock check` holds them against.
- **Checked** against the code they replace on 60,000 random keys, lengths and bytes
  (all ones, all noughts and a key of all ones among them), against Python's
  `cryptography` on 600 more, and against RFC 8439's seven examples for where Poly1305's
  sums carry and wrap (now in `mathtest`). **`chacha::check`** runs at every start, as
  AES's does: the standards' examples, four at once against one at a time, two at a
  time against one. It's how the SSE2 half was first run at all (everything else here
  runs on an ARM machine), and the log's `random: ready (...; the cipher gave the
  standards' answers)` is the line to look for on a real PC.

**Measured** (Raspberry Pi 4): ChaCha20-Poly1305 189 MB/s on one core (`mathtest`; 121
before the above); a file's pieces in memory 147 MB/s locking and 150 unlocking on one
core, 420 and 434 on four (`theoslock speed`); in the test kernel under KVM 185 and 148
on four cores, 91 and 81 on one (`selftest=lock`'s last line but one);
Argon2id 89 ms, 528 ms, 2.7 s at the three settings in the tool and 167 ms, 785 ms,
4.1 s in the test kernel under KVM; 256 bits of timing gathered in 2 ms; a megabyte of
random bytes in 9 ms on Theos. `selftest=lock`, 3 MiB: locked and checked in 0.5 s, 1.7 s
and 8.0 s; unlocked in 0.24 s, 0.8 s and 3.8 s.

**Trying it by hand in the test machine** (1024x768, the test library, `open=files`): the
pointer starts at (512, 392); Documents is at (408, 249), a folder's second row at
(408, 293), the Lock/Unlock button at (371, 197). Type the passphrase, Tab, type it
again, Enter. A Standard lock of a small file is done some two seconds later.

**Not done:** an unlocked file's own date put back; locking on a USB drive; Poly1305 in
the vector registers, and eight blocks at a time on PCs with AVX2; everything from step
3 of the plan on.

## Fewer pieces from elsewhere: the boot hand-over, locks, logging, fixed-width letters (2026-12-16, evening)

Sixth of the six. Theos built twelve libraries written elsewhere into its kernel (29
counting what those bring with them, by `Cargo.lock`). Four are gone, easiest first, each
only once Theos's own did the same in tests; `Cargo.lock` now has 25.

- **The boot hand-over** (`limine`, now `src/handover.rs`). The requests the kernel
  leaves for the loader and the answers it reads, as `#[repr(C)]` shapes with the
  library's names where the kernel used them (`get_response`, `framebuffers`, `entries`,
  `cpus`, `goto_address.write`), so `main.rs`, `smp.rs`, `memory.rs`, `hibernate.rs` and
  `screen.rs` changed a line or two each. The loader's side of the same shapes is
  `loader/src/proto.rs`; they aren't one file because the loader has its own licence
  (MIT) and the kernel doesn't. **Checked:** `tools/basetest` (every request's and
  answer's size and numbers against the protocol's, and an answer read back as a loader
  leaves it); both builds started by Theos's loader; and both started by Limine itself
  (`./test.sh --limine`, new: Limine's binaries from the old clone in `./limine`), the
  PC's with two cores, which is the one path Theos's own loader never takes (on a PC it
  leaves the cores to Theos; Limine starts them and the kernel takes them over from the
  hand-over's list).
- **Locks** (`spin`, now `src/sync.rs`): `Mutex`, `MutexGuard`, `Once`, `Lazy`, with the
  library's names, so the change in the 65 files that use them is `spin::` to
  `crate::sync::`. The apps reach the same file through the kit (`theos_app::sync`, and
  `pub use theos_app::sync` at each app's top, where the kernel's shared files look for
  `crate::sync`). `try_lock` uses the compare-and-swap that can't fail by chance: who asks
  takes "no" to mean somebody has it. **Checked:** `tools/basetest` (eight threads adding
  to one number and pushing to one list, nothing lost; sixteen at one `Once` and one
  `Lazy`, made once; a free lock never refused in ten million tries), then both builds
  with every app.
- **Logging** (`log`, used only by the vendored ACPI reader). The reader's `warn!`,
  `trace!` and the rest are `say_warn!`, `say_trace!` now, to one function its user gives
  it (`acpi::said::to(heard, up_to)`); nothing is put into words unless it's wanted, as
  before. `src/aml.rs` passes warnings and errors to the log, `tools/acpitest` everything
  when asked. **Checked:** `tools/acpitest` over the 90 laptops' tables kept for it reads
  79 as before, line for line the same.
- **Fixed-width letters** (`noto-sans-mono-bitmap`: Noto Sans Mono as ready-made bitmaps
  in three sizes). Now `fonts/NotoSansMono-Regular.ttf`, the tenth of Theos's fonts
  (`Face::Mono`; `appabi::layout::FONT_COUNT` is 10, so apps are shown it), drawn like
  every other letter. `gfx::mono_cell(px)` says, for a cell 16, 20 or 32 tall, how wide it
  is (7, 9, 14, as the bitmaps were), how big its letters are (12, 15, 23 pixels an em:
  the font's lines are 1.362 em and its letters 0.6 em) and where they stand (13, 16, 25
  down). `Canvas::mono_char` puts a letter in the middle of its cell with `text_face`,
  which already knows about the scale: the Text Editor, Bravo, the Terminal and a
  program's words are sharp at Large and Extra large for it, where the bitmaps were
  enlarged. A character the font hasn't got is still drawn from Theos's other fonts.
- **The crash screen** drew those bitmaps because it may use no memory and no lock. Its
  letters are made when Theos starts (`crash::prepare`, just before the screen is
  registered for crashes: space to `~` in the three sizes, how much of each pixel is
  covered) and kept in a `Once`; showing a crash reads them with one atomic load. They're
  blended into the screen's one colour, so they're smooth where they were on-or-off;
  bold is the same letter struck twice a pixel apart. Tried with `crashtest`.
- **Left**, in the order planned: the PC processor's structures (`x86_64`: done the same
  night, in the next section), then deflate, PNG and JPEG, the font reader and the
  mathematics library last, and the ACPI reader longest (it brings its own locks, lists
  and bit tools with it).

## The PC's processor: one way in for every interrupt (2026-12-16, night)

The fifth of the twelve pieces from elsewhere, and the one place where copying the library
wasn't the best that could be done. Asked for with "this can be made in a new better way
if you can find one": this is the better way that was found.

- **What was there.** The `x86_64` library for the tables, registers, ports and page
  tables, and 21 handlers written in the compiler's experimental form (`extern
  "x86-interrupt"`, one of the kernel's unstable features), each given the processor's five
  words about where it was and nothing else, each saving whatever registers it happened to
  use. The ARM side never had any of that: all its vectors go to one piece of assembly that
  saves everything into one frame and calls one Rust function.
- **What's there now** (`src/x86.rs`): the PC side made the same way.
  - 256 stubs, sixteen bytes apart (`theos_vectors`): a zero where the processor puts no
    code of its own, the vector's number, a jump. One way in for all of them: every
    general register pushed (`Frame`), the floating-point and vector state saved under it
    (`fxsave64`, 512 bytes), Theos's own floating-point settings loaded, then
    `interrupts::handle(frame, float)`, and everything put back.
  - `handle` is one `match` on the vector: what was 21 functions and a table built at run
    time is a page that can be read from top to bottom, and every one of the 256 is seen
    to in it.
  - A core's segment table is seven numbers and its task state 104 bytes, written from
    the manual's layout (`segments`, `TaskState`); the interrupt table is 256 entries of
    16 bytes (`Gate`). Each core's are made the same way (`interrupts::load_tables`, for
    the first core and the others alike) and kept by the core's number, so a core started
    again after deep sleep takes up the ones it had (they were made anew, and the old
    ones left, each time).
  - Page tables: `page::lookup` and `page::map`, one walk for device memory (`mmio.rs`)
    and for finding where an address is (`user::kernel_phys`, `mmio::caching_of`: two
    copies of the same loop before).
- **What's better for it.**
  - One unstable feature fewer (`abi_x86_interrupt` is gone from `main.rs`), and one
    library fewer (four, with what it brought): `Cargo.lock` has 21 now, from 25.
  - A handler sees everything. The crash screen shows every register for any fault of
    the processor's (it showed five words), each on a line of its own: a photo of it is
    more to go on.
  - An interrupt that comes while an app is running no longer runs Theos's code with the
    app's floating-point settings (an app may ask to be stopped on inexact sums). The
    handler that used to put that right after the fact (`user::calm`) is gone; a net is
    left under it in `handle` (vector 19), which now changes the settings that go back
    with the frame.
  - The PC and ARM sides have the same shape, which is the first step to their handlers
    being one.
- **What it doesn't do:** save the upper halves of the 256-bit registers. Nothing of
  Theos's or its apps' uses them (AVX is on; only the AES code uses the wider encodings,
  on 128-bit registers). The day something does, `fxsave64` there and in `user.rs`
  becomes `xsave`.
- **A trap on the way:** a stub's `push v`, with `v` a name the assembler counts up,
  can be read as "push what's in memory at v". The stubs write the instruction's bytes
  (`0x68` and the number) so there's nothing to read two ways.
- **Found by trying the old timer:** `legacytimer` (the PIT through the 8259, which a PC
  with no I/O APIC listed uses) hung at "Getting the keyboard and mouse ready", and had
  since 15 December: the random numbers are gathered before interrupts are let in and
  want the clock, and on that path the clock's rate was only ever measured by counting
  ticks. `interrupts::tsc_by_pit` measures it against the PIT's third counter, which
  needs no interrupt. Nothing in a push tries that path; it's worth a run whenever the
  start-up order changes.
- **Checked.** `tools/basetest`, 58 checks now: the segments, the task state, a gate and
  the frame against the manual's layout, and the page-table walk on pretend memory. In
  the test machine, the PC's build: started by Theos's loader (two cores) and by Limine
  (two), and with four cores; `straytest` (the old controllers' spurious interrupts, a
  stray vector, the APIC's own, an NMI); `msrtest` (a register that isn't there: the
  fault is skipped); `failtest=fault,kernel,forbidden,stack,nonsense,greedy,panic,hang:Mines`
  (an app wrong eight ways, each stopped with the right words, the last by the timer
  taking it out of ring 3); `failtest=fault:Settings` (a fault in Theos's own code, caught
  with all its registers in the log); `crashtest`; `doublefaulttest` (new: a real double
  fault reaches the crash screen on its own stack, which had been taken on trust); deep
  sleep and waking (the other core back on its own tables); hibernating and coming back;
  and `legacytimer` with typing and clicking. **Not tried: a real PC.**

## Packing, PNG and JPEG: Theos's own (2026-12-16, late)

The sixth to ninth of the twelve pieces from elsewhere, taken together because they lean on
each other: PNG pictures are packed the way zip files are, and saving a photo needs the
JPEG reader to check it. Eight crates left the kernel's and the apps' lock files with them
(`miniz_oxide`, `adler2`, `simd-adler32`, `zune-png`, `zune-inflate`, `zune-core`,
`zune-jpeg`, `jpeg-encoder`); the kernel builds 13 pieces from elsewhere now, from 21.

- **Packing** (`src/flate.rs`; was `miniz_oxide`): deflate, plain or in zlib's wrapping,
  for zip files (Word and Excel documents, e-books, ZIP itself), PNG, PDF, TIFF and the
  spelling word list.
  - Unpacking reads 64 bits at a time and finds most codes with one look in a table of
    1,024; it refuses what the library refuses (a set of codes that can't be right, a
    distance before the start) and says why (`Wrong`: damaged, cut short, too big, a wrong
    check sum). `inflate_some` gives as much as there is from a damaged stream, which is
    how a PDF's streams are read (most of a page is better than none).
  - Packing looks back through the last 32 KB for the longest repeat (chains of earlier
    places with the same three bytes, a lazy look one byte on), and writes each block
    whichever of three ways comes out smallest: codes fitted to the block, the format's
    fixed codes, or as it is.
- **PNG** (`src/imgfmt/png.rs`; was `zune-png` with `zune-inflate` and `zune-core`): every
  kind the format has (grey, colour, palette, with and without see-through; 1 to 16 bits;
  interlaced), into Theos's 8 bits a colour.
- **Reading JPEG** (`src/imgfmt/jpeg.rs`; was `zune-jpeg`): baseline and progressive,
  every way of keeping the colour at less detail, restart marks, grey and print colours
  (CMYK, YCCK). It does every step the way libjpeg does it (the decoder nearly every other
  program uses): its accurate whole-number transform, its triangle filter for bringing the
  colour up to full detail, its fixed-point colour sums. So a photo is the same picture in
  Theos as anywhere, to the last unit, and can be checked that way rather than by eye.
  Bringing up the colour and making red, green and blue are shared over the cores, a band
  of rows each.
- **Writing JPEG** (`src/imgfmt/jpegout.rs`; was `jpeg-encoder`): what Photos, Paint, the
  Camera, the test scanner and Photos' and Videos' thumbnail store save. Every step is
  libjpeg's again, so a file Theos writes is, byte for byte, the file libjpeg writes at the
  same settings. Two settings are Theos's own: the codes are fitted to each picture (as
  libjpeg does when asked to "optimize"), and a picture with no colour in it is written as
  brightness alone. Colour is kept at half the detail below quality 90, at full detail from
  90 up. The picture is gone over twice, a few rows of blocks at a time shared over the
  cores (once to count what's common, once to write), so nothing the size of the picture
  is kept but the file.
- **What's better for it.**
  - The same pixels as everywhere else, checked to the last unit, and files any program
    would have written.
  - Quicker. On 101 real photos (355 million pixels) Theos reads 43.0 million pixels a
    second on one core of the Raspberry Pi 4, where the library read 34.4, and 57.4 with
    the cores. Writing three real colour photos (2.4 to 9.8 million pixels) and pieces of
    them: at quality 85 (what thumbnails are kept at) 25.6 on one core, the library 23.9,
    40.1 on all; at 92 (what Photos saves at) 16.6, the library 13.7, 28.9 on all.
  - Smaller files: for those photos, 89% of the library's size at quality 85 (and a
    little truer to the picture: 43.16 dB against 42.76), 87% at 92 (exactly as true);
    in black and white 87% and 79%.
- **Thumbnails straight from a big photo** (added the same night): `jpeg::decode_scaled`
  reads a JPEG at 1, 2 or 4 eighths of its size, each block turned straight into 1, 2 or 4
  samples across (libjpeg's reduced transforms, `jpeg_idct_1x1`, `2x2`, `4x4`), the colour
  kept at half the detail made at twice the size where that saves bringing it up, and
  brought up the plain way at an eighth, as libjpeg does all of it. `image::decode_preview`
  (Photos' thumbnails, 168 by 120) picks the smallest that still fills the thumbnail. On
  eight real photos of 2.4 to 9.8 million pixels: 946 ms whole, 284 ms at an eighth, in a
  sixty-fourth of the memory. Checked against libjpeg's own readings at those sizes
  (`make_jpeg_small.py`, through Pillow's "draft"): the same pixels, exactly, for 954
  readings of the made pictures and 24 of real photos. One trap: a sweep over one
  component (every grey picture, every finer sweep of a progressive one) counts its blocks
  from the component's whole size, not the size it's being made at.
- **What it doesn't do** (nor did the libraries): JPEGs of 12 bits a sample, with
  arithmetic coding, or lossless; a PNG's gamma or colour profile (left unread, as before);
  an animated PNG's later pictures.
- **Traps on the way.**
  - A progressive JPEG with restart marks: in a sweep over the finer patterns, the last
    blocks before a restart mark can be covered by "the next so many blocks have nothing
    more", so all of an interval's bits can be used up before its last block. The reader
    took that as a file cut short and stopped; now it stops only when it has used more bits
    than there were.
  - The kernel and apps are built with overflow checks, and a sum that's checked for
    overflow can't be done eight at a time in the processor's wide registers. The two
    transforms (and the colour sums) are written with sums that wrap round instead: with
    8-bit samples none can, and a damaged file's numbers then give a wrong block, never a
    stop. That made the writer's transform twice as quick, and with the reader's the whole
    reader went from 24.9 to 35.9 million pixels a second (one core, real photos); reading
    eight bytes at a time and a code and a small number in one look took it to 43.
  - Work shared over the cores from inside shared work. Photos decodes several photos at
    once, a core each, and the JPEG reader shares out its own last steps; the library it
    replaced shared nothing. In an app, sharing out is a call to Theos that a part of
    shared work may not make, and Theos stopped Photos for it ("a part of its shared work
    asked for something parts may not"): on any computer with more than one core, at the
    first folder of photos. The apps' library (`apps/sdk`, `parallel`) now does work
    shared from inside a part in place, a piece after another, as the kernel's own sharing
    already did. Found by trying Photos on two cores; the PC tests until then had one.
- **Checked** with `tools/codectest` (its modes, `flate`, `png`, `jpeg` and `jpegout`, are
  in `tools/README.md`):
  - Packing: every file and made-up piece packed by the library at all 11 of its efforts,
    plain and wrapped, unpacked by Theos to the same bytes; Theos's packing unpacked by
    Theos and by the library; damaged and random streams given the same verdict as the
    library gives.
  - PNG: every kind and size `make_pngs.py` makes (416 pictures, each with the pixels it
    was made from) and real ones, pixel for pixel against the pixels and the library;
    3,600 damaged ones, never a stop.
  - Reading JPEG: the pixels libjpeg gives, exactly, for every one of 382 pictures of every
    kind `make_jpegs.py` makes (sizes from 1 by 1, every way of keeping colour, baseline
    and progressive, restart marks, qualities 5 to 100) and for 101 real photos; the same
    pictures with the work on one core and on all; damaged pictures, never a stop.
  - Writing JPEG: libjpeg's file, byte for byte, for every one of 409 files
    (`make_jpegout.py`: 97 pictures, from 1 by 1 to photos, in colour and grey, at
    qualities 1 to 100), and again with three real photos in place of the made-up ones;
    each read back by Theos and by the library to the same pixels.
  - In the test machine (`~/.cache/theos-test/codeclib.img` here: photos of every kind,
    progressive, print colours, grey, restart marks, 16-bit and palette PNGs, see-through,
    a damaged one; a Word file, a spreadsheet, a PDF and an e-book): Photos opened twice
    on the PC build, with one core and with two, the second time from the thumbnails Theos
    had written; on the ARM build, a photo opened, put right with Auto and saved as a new
    copy (read back by Pillow and FFmpeg: a baseline JPEG, full colour detail at quality
    92); a Word file and a spreadsheet opened, changed and saved (Python's zip reader finds
    every packed part whole); a PDF and an e-book opened; the word list unpacked (91,784
    words). Against the last pushed kernel on the same library and the same test machine,
    Photos read the five large photos 10 to 40% quicker.

## Font files: Theos's own reader (2026-12-16, last)

The tenth of the twelve pieces from elsewhere: `ttf-parser` (and `core_maths`, which came
with it) gave way to `src/fontfile/`. The kernel builds 11 pieces from elsewhere now.

- **What it reads.** TrueType and OpenType files (`mod.rs`): the tables a font must have
  (`head`, `hhea`, `maxp`), the line's measures (`hhea` and `OS/2`, chosen as the library
  chose), the character maps (`cmap`: formats 0, 2, 4, 6, 10, 12 and 13, the first map that
  has the character winning), widths (`hmtx`), TrueType outlines (`loca`, `glyf`: a
  glyph's own points, and glyphs made of glyphs, moved, scaled or turned) and glyph names
  (`post`). And CFF (`cff.rs`), inside an OpenType font or on its own in a PDF: its
  dictionaries, character sets and encodings, CID fonts (a font dictionary, a private one
  and local subroutines for each range of glyphs), and the Type 2 charstrings that draw
  the glyphs, with their subroutines, hints counted and skipped, and accented letters made
  of two glyphs. The standard names (Apple's 258, Adobe's 391 and its Standard Encoding)
  are in `names.rs`.
- **What it doesn't** (nor did the library, as Theos used it): hinting, kerning,
  ligatures, variable fonts, CFF2, colour and bitmap glyphs.
- **The same answers, exactly.** The library's own sources were read for what it does,
  and the reader was written anew to do the same: how a TrueType contour that starts off
  the curve is begun, the order a composite's sums are done in, a glyph's extent taken from
  its outline as drawn, the first unreadable character map ending the search, where a
  damaged charstring stops and what's been drawn by then. Even what the library got wrong
  is kept, so that nothing drawn changes: a part of a composite glyph placed by matching
  points has its two numbers left unread; a `post` table of version 1 finds no glyph by
  name. (Each is marked where it's done; either could be put right on purpose later, with
  the test showing what it changes.)
- **Checked** with `tools/fonttest` against the library: 127 fonts (Theos's ten, the
  computer's 56 TrueType and 37 OpenType fonts (36 with CFF outlines, and one variable
  font whose CFF2 outlines neither reads), and 24 TrueType fonts taken out of PDFs by
  `pdf_fonts.py`) and 63 CFF fonts on their own (27 out of PDFs:
  one CID font from the Raspberry Pi guide, 26 that Ghostscript embedded from its URW
  fonts, with their own encodings and accented letters; 36 OpenType fonts' CFF tables).
  The same for: whether each opens; the measures; the glyph for every character Unicode
  has (1.1 million a font); 345,616 glyphs' widths, extents and outlines, every number to
  the last bit; 356,127 look-ups by name; each character map on its own, code by code; for
  CFF, the glyph for every code, every glyph's CID, 33,043 outlines (and where they stop),
  74,306 names. 2,880 damaged fonts: never a stop. All glyphs of Theos's ten fonts,
  outlined three times: 156 ms, the library 168 ms.
- **In the test machine:** every app's letters are drawn by it, on both machines. Three
  PDFs with their own fonts (26 CFF fonts Ghostscript embedded; a page of the Raspberry Pi
  guide with its CID font and four TrueType fonts; a document in TrueType) opened in the
  PDF app by this build and by the one before it: the screens identical to the pixel
  (`~/.cache/theos-test/fontlib.img` here).

## Functions of a real number: Theos's own (2026-12-17)

The eleventh of the twelve pieces from elsewhere: the mathematics library (`libm`) gave way
to `src/math/real`, a small crate of Theos's own (a crate so that the kernel, the apps' SDK
and the host tools all reach it as `real::`, as they reached `libm::`; 125 files changed
one word). The apps now build nothing from elsewhere; the kernel builds 10 pieces from
elsewhere, all of them the ACPI reader and what it brings.

- **What it has.** The 55 functions Theos used: sines, cosines and tangents and their
  inverses, exponentials and logarithms (e, 2, 10, and near nothing), powers, square and
  cube roots, the hyperbolic functions, `hypot`, `erf` and `erfc`, `lgamma`, `fmod`,
  rounding to whole numbers, `fabs`; each in single precision (f32) and double (f64) as
  Theos used them. And two new ones, `sincos` and `sincosf`: both for the cost of one.
- **Single precision is correctly rounded.** Every f32 function gives the f32 nearest the
  exact answer, for every input; the library was a unit off now and then. How: each is
  first worked out quickly in double precision, with a known bound on how far off that can
  be (2^-43 to 2^-51 of the answer, by function). If every number within the bound rounds
  to the same f32, that's the answer; the test is done on the answer's bits (the 29 bits
  rounding drops say how far it is from halfway between two f32s), a few integer steps.
  About one input in a million or less is too near halfway to say; those are worked out
  again in **double-double**, a number kept as the sum of two doubles (about 32 digits),
  which settles them. `erfcf` has one input (of four billion) even that can't settle, and
  it's in a table of one.
- **Proved on every input.** `tools/realtest f32 all` runs each of the 23 single-precision
  functions (and the PC's own rounding, below) on all 4,294,967,296 inputs, against the
  library's double precision, which settles nearly all of them; the few it can't (a
  handful to 18,000 a function) go to `check.py`, which works them out with mpmath to 120
  digits. Result: not one wrong, in any. `powf`, `atan2f` and `hypotf` take two inputs, so
  100 million random pairs each instead, with the same result; `powf`'s exact cases
  (`powf(4097, 2)` is exactly halfway between two f32s, so is `powf(103041, 1.5)`) are
  found and worked out exactly, as whole numbers.
- **Double precision** is double-double inside for exp, log, pow, the trigonometric
  functions and their inverses, rounded once at the end. Measured against mpmath on 5,000
  inputs each (huge and tiny ones included): exp, exp2, log, log2, log10, log1p, pow,
  atan, atan2, hypot and tanh within 0.500 of a unit in the last place (correctly rounded
  on every input tried); asin and acos 0.507; sin, cos and tan 0.536 (0.525 for huge
  angles, brought back exactly from 192 bits of 2/π); expm1 0.61; cosh 0.98; sinh, atanh,
  acosh, erf 1.1 to 1.3; erfc 2.2; lgamma 1.8 (3.0 beside its noughts at -2.46 and so on,
  where it's nearly nothing).
- **The same bits on the PC and the Pi.** No fused multiply-add where it would change a
  rounding. Exact products (a times b as two numbers, the second what rounding the first
  lost) are made on ARM by one fused multiply-add and on the PC by Dekker's splitting:
  both exact, so the same two numbers. `realtest same`, built once each way, fingerprints
  every function's answers (every 61st f32 input, four million doubles, eight million
  pairs): identical. Square roots and rounding to whole numbers are the processors' own
  instructions where they have them (all of them on ARM; square roots on the PC, whose
  basic instruction set has no rounding instruction: there it's done on the number's bits,
  exactly, and `realtest` checks that way too, on every f32 and 124 million doubles).
- **Inside.** exp: 2^(j/128) from a table as two doubles, e^r by a short polynomial. log:
  the significand cut into 128 slices by its bits, each with a reciprocal of 21 bits (so
  that multiplying by it is exact) and its logarithm as two doubles; the two slices beside
  1 have exactly 1, so that log x near 1 has nothing to cancel. pow: log as two doubles,
  times y exactly, into exp. sin and cos: the angle brought back by π/2 in three parts
  (exact products) below 1.6 million, and by Payne and Hanek's method above: x times
  just the 192 bits of 2/π that matter for it, as whole numbers. The quick quarter turn
  takes both polynomials and chooses, rather than branching four ways (random angles
  guess wrong three times in four). atan: atan(i/16) from a table and the rest by a
  polynomial; `atan2f` makes that rest with one division whose top and bottom are exact
  (i/16 has five bits, the inputs 24), so it's rounded only once. erfc: e^(-x²) (with x²
  exact) times a polynomial in four pieces and, past 6, in 1/x². lgamma: polynomials
  through its noughts at 1 and 2, Stirling's series past 12, and the reflection for
  negative x with sin(πx) worked out exactly near whole numbers. fmod: long division on
  the significands, exact.
- **The tables and polynomials** are made by `tools/realtest/gen.py` with mpmath to 100
  digits (near-best polynomials by Chebyshev fitting, each fitted to the part left after
  the leading terms), into `src/math/real/tables.rs`. Polynomials are worked in pairs,
  (c0 + c1 x) + x² (c2 + c3 x) + ..., half as many steps waiting on each other.
- **Speed**, nanoseconds a call on a Raspberry Pi 4 (`realtest speed`), Theos's (and the
  library's): powf 65 (182), pow 116 (205), exp 37 (46), expf 29 (33), log 44 (46), logf 31
  (29), sinf 39 (35), cosf 37 (34), tanf 44 (36), sin 64 (50), atan2f 66 (44), atan2 90
  (59), asin 75 (43), sqrt and sqrtf the same (the processor's), floor 1.8 (16.5), round
  1.8 (8.8). So powers are 1.8 to 2.8 times quicker, exp and log as quick or quicker, the
  sines within a tenth in single precision and a fifth in double; the inverse functions
  and erf are slower (they work harder for their last bit). Got there by: the quarter
  turn chosen without a branch; polynomials in pairs; short polynomials for the quick
  paths (only about 13 digits are needed there); one division in a double-double
  division; the exact product by one fused multiply-add on ARM; the rounding test on the
  bits.
- **At the edges** (`realtest edges`): every function at signed noughts, infinities, NaN,
  the smallest and largest numbers and the whole numbers and halves near them gives what
  the library gives. That found seven mistakes before anything used it (asin and acos of
  ±1, atan of infinity, sinh and cosh past their overflow, pow(-1, huge), atan2 of the
  largest numbers, lgamma(1)'s sign), and a random check found an eighth (hypot of numbers
  above 10^154 overflowed its squares); all put right.
- **Found on the way:** `tools/pdftest` and `tools/printtest` hadn't built since the
  picture codecs moved into `src/imgfmt/` (16 December); they include the decoders now.

## The ACPI reader: Theos's own (2026-12-17)

The last of the twelve pieces from elsewhere: the acpi crate (kept in `vendor/acpi` with
Theos's fixes, and the nine crates it brought) gave way to `src/aml/interp`, Theos's own
reader of the firmware's ACPI code. The kernel now builds nothing from elsewhere: its
`Cargo.lock` lists Theos and `real`, and nothing else (29 pieces at the start of
16 December 2026).

- **What it is.** An interpreter for AML, the bytecode a PC's firmware writes its devices'
  small programs in (how to ask the battery for its charge, whether the lid is shut, the
  screen's brightness levels), written from the ACPI specification (6.5: chapter 5 for
  the namespace and its search rules, 19 for each operation, 20 for the bytes), following
  ACPICA (the reference that Linux and others use) where the specification leaves a
  choice. 2,349 lines in five files: `name.rs` (names, as text and as bytes), `value.rs`
  (integers, strings, buffers, packages and the namespace's objects, and AML's
  conversions between them), `run.rs` (loading tables and running methods: it walks the
  bytes and does what they say as it goes: every statement and expression of AML 6.5 but
  loading tables at run time (Load, LoadTable), data regions, and fields reached as
  buffers (SMBus, serial buses)), `field.rs` (fields of memory, I/O ports, PCI configuration space and
  the embedded controller, read and written a unit at a time, with each update rule) and
  `mod.rs` (the `Host` it reaches the machine through, and its errors). The crate was
  12,225 lines. Kernel-free, so `tools/acpitest` runs it on the computer Theos is made on.
- **How it behaves where the crate didn't.** Packages and buffers handed to a method are the
  caller's own (`ECG6 (One, BST0)` fills BST0, as Dell's battery code expects); a store to
  an argument or a local replaces only that; `DerefOf (P [i]) [2] = x` changes the package
  inside P (HP's); a package built by running code holds its fields' values; what an
  expression gives can be measured where a name could be (`SizeOf (DerefOf (P [i]))`); a
  definition that fails while loading is skipped and loading goes on (the crate dropped the
  rest of the table); a `While` that doesn't end stops after a million rounds or two
  seconds. Everything the crate was fixed for (listed in its README in the repository's
  history) is done here from the start: the embedded controller's region, `Not` and the
  operations with a target, `Acquire`'s value, a method without `Return` giving 0,
  `ToString` on any bytes, `Mid` and `Alias` on real tables, notifications to Theos.
- **Checked** with `tools/acpitest` on the tables of 90 laptops (Acer, Apple, ASUS, Dell,
  HP, Huawei, Lenovo, MSI, Samsung, Sony, Toshiba and more), against the crate's readings:
  the same 79 read and the same 11 not (84 and 6 with the embedded controller that
  finishes its requests). 81 machines read exactly as before. The other nine read better:
  the screen's brightness can be set on five where the crate failed (two HP ZBooks, three
  Toshibas); a Toshiba's lid is read where the crate failed; two Huawei lids follow what
  the firmware wrote to memory (the crate's pretend memory forgot writes); and a ThinkPad
  that asks System Management Mode for the brightness now waits for it, as on the real
  machine, where the crate stopped before getting there. Quicker: loading the 79 machines'
  tables took 0.7 s instead of 5.1, everything 21 s instead of 97.
- **In the test machine:** the pretend battery (`tools/acpitest/tests/qemu/battery.aml`)
  reads 76%, discharging, "SOLON-42" LION, as before; with `laptop.aml` the lid is found,
  the brightness levels read and set, the lid closes at 70 s, Theos goes to sleep and the
  firmware's `_PTS` runs, with the lid armed to wake it.
- **The glue** (`src/aml/mod.rs`, which was `src/aml.rs`) gets the tables from Theos's own
  `firmware.rs` (which can list every SSDT now), reaches the embedded controller as
  address space 3 once its ports are known, and tells notifications apart by the device's
  name. `battery.rs`, `laptop.rs` and the NVIDIA code's VBIOS search changed only in
  names: `AmlName` is `Name`, `Object` is `Value`, `Interpreter` is `Aml`.
- `tools/acpitest` builds with stable Rust now, like the other tools (the crate needed
  nightly).

## Smaller numbers, the second step: the natural voice in 16 bits, and what wasn't worth it (2026-12-18)

Asked for: "keep working on the next steps of the quantization work". The to-do in
[STATUS.md](../STATUS.md) listed, after the grain filter: the rest of the 3D post-processing,
the lamp's shadow map, the desktop's glass, shadows and scaling, and 8-bit sums on
processors with dot products; and, found but not on the list, the natural voice's weights.
Each was measured before anything was changed.

**The natural voice: done.** Theos's copy of the voice (Kathleen) is stored in 16 bits, but
was widened to 32-bit floats as it was read, and the unnamed WaveNet weights were kept
twice (once under the name the exporter gave them, once under the one Theos uses).

- Unnamed weights are now moved to their names, not copied (`read_onnx`): 6.9 million
  numbers, 28 MB, that nothing read.
- A convolution's weights of 32,768 numbers or more stay the file's own 16-bit numbers
  (`Tensor::h`; `Packed::Half`). The inner loop (`micro::<true>`) widens a tap's eight
  weights at once (`math::half::load8`: one 16-byte load and NEON's `fcvtl`/`fcvtl2`; four
  at a time by F16C on a PC) and multiplies each in by its lane (`vfmaq_laneq_f32`). The
  32-bit loop does the same with two vector loads (`micro::<false>`), where it used to load
  and spread each weight on its own: ten loads for sixteen multiply-adds became four, on a
  processor (the Pi 4's) with one load unit. That alone made the whole voice 2% quicker.
- Smaller weights stay 32-bit: they sit in the caches either way, so widening them only
  costs time. Found by timing the whole voice on the Pi 4's processor (12.2 s of speech,
  three runs each) with the limit at 8,192 to 262,144 numbers: below 32,768 it was slower
  than all 32-bit (4.65 to 4.87 s against 4.58), at 32,768 as quick (4.58 s), with nearly all
  of the memory saved.
- **The sound is the same both ways**, bit for bit: a half widened is exactly the float it
  stands for, and the sums are done in the same order. With one change: halves too small to
  be normal (under 2^-14) are taken as nothing when the voice is read, because a PC set for
  speed widens them to nothing (QEMU's does: `selftest=grain`'s half check), which would
  have made the two ways differ there.
  That moved the voice from what it was by at most 140 in 32,767 (0.4%; 3 on average),
  which can't be heard. `tools/speechtest --check` and the kernel's `selftest=grain` hold a
  convolution with 16-bit weights against 32-bit: no difference at all, on ARM and on a PC
  in QEMU.
- **Memory** (the speech tool's peak, one short sentence, before the tiny weights were taken
  as nothing, which doesn't change it): 154.7 MB before, 128.0 MB without
  the copies, 96.6 MB with the big weights in 16 bits: 58 MB less.
- **Each computer chooses** as it reads the voice (`vits::keep_half`): only if the file's
  weights are 16-bit and the processor widens them itself; on Automatic the voice's biggest
  layer is timed both ways (best of three) and 16-bit is kept if it's no slower. The log
  says "speech: a test layer took X us with 32-bit weights, Y us with 16-bit: its big
  weights kept in 16 bits on this computer"; Settings > This PC shows it. On the Pi 4's
  processor: 36 against 32 ms (the speech tool), and in Theos on ARM (KVM, the debug
  kernel) 99.9 against 72.7 ms.
- Settings' "Smaller numbers" moved from Display > Drawing to This PC > Processor now that
  it covers the voice too.

**What wasn't worth it, measured on the Pi 4's processor:**

- *The rest of the ray-traced view's post-processing*: the glow takes 7 ms and the colours
  22 ms of a 1280x800 picture, against 827 ms for the grain filter (`g3dtest viewer`). Even
  halving them couldn't be seen.
- *The lamp's shadow map*: clearing, drawing and scanning it took 5 to 9 ms of pictures of
  72 to 146 ms (the pool, the cloth, the tower at 1280x800): clearing 1.4 ms, drawing 2 to
  5.5 (most of it working out which pixels each triangle covers, which 16 bits wouldn't
  change), scanning 1.8. Halving the memory part would save about 2 ms, under 2% of a
  picture, for a second depth format in the rasterizer. Not done.
- *The desktop's glass*: it is already worked out in 16-bit whole numbers (a quarter-size
  picture of what's behind, 8.6 fixed point, `math::blur::boxes_u16`) and remembered
  between frames; a menu redraw measured 2 ms at 1080p on the laptop. Nothing to gain.
- *The 3D core's floating-point picture* (`Target::hdr`): only the tests use it.
- *8-bit sums with dot-product instructions*: none of the computers at hand has them (the
  Pi 4's Cortex-A72, the E6530's Ivy Bridge and the Ryzen 7 5800X's Zen 3 don't; a Pi 5's
  Cortex-A76 does). Left until one can be measured.

## The voice's tensors: fused, on every core, packed once (2026-12-18, later)

Asked for: "find and research and be inventive of making the OS tensors efficient, effective
and fast ... at low levels of the machine ... or set up the OS to better the tensors". The
natural voice (`speech/vits.rs`) is Theos's one neural network, so it was the test bed. What
an ML framework's compiler does (fusing steps, planning memory, choosing kernels for the
machine) Theos does by hand here, and Theos, being the whole system, also owns what a
framework can't: the page tables, the cores and their waking, the processor's speed.

**Measured first** (`tools/speechtest`, 12.2 s of speech, the Pi 4's processor, with a
stage timer since taken out): four threads made it only 2.1 times quicker than one (9.41 s
against 4.53). The convolutions themselves spread well; what didn't were the steps between
them, each on one core, over signals of several megabytes in the decoder:

- a leaky ReLU copied the whole signal before every decoder convolution, and each residual
  connection added two signals in a pass of its own;
- each convolution's result was first filled with zeros, then written over;
- the flow's gate (tanh times sigmoid) and its sums, and the decoder's averaging and last
  tanh, were each a loop on one core;
- the encoder's attention (530 ms of its 1,138) ran on one core, reading each place's query
  and key `n` numbers apart;
- every convolution's weights were packed into its inner loop's layout again at every call,
  on one core: 250 to 340 ms of the 3.6 s.

**What was done**, all of it leaving the sound bit for bit the same (the same numbers summed
in the same order; `speechtest` wrote identical files before and after, both ways of keeping
the weights):

- **Fused steps.** A convolution takes what's done to its input as it's read (`Pre`: a
  leaky ReLU, a ReLU) and something to add as it stores its result (`conv_with`'s `add`,
  `store_row`): the activation happens as each core copies its block, the residual
  connection as the sums leave the registers. The decoder's blocks no longer copy their
  input at all (`y` is `x` itself until a convolution makes a new one), and the last
  block's sum and the average are one pass.
- **No zeroing** of results every number of which is written (`T2::unset`).
- **Every step on every core** (`each`: stretches of 16,384 numbers; shorter ones stay on
  one core), and the transposed convolutions' phases put in place an output channel a part.
- **Attention by rows**: each head's queries and keys laid out as rows of their numbers,
  so the dot products read along memory, and eight query places a part, on every core.
- **Weights packed once**, when the voice is read (`Tensor::packed`, a packing for each
  phase of the upsampling layers), in place of the weights as read: the same memory, no
  packing per sentence. Reading the voice takes about 0.3 s more for it, in the background.

**Results.** On the Pi 4's processor (the speech tool): 4.68 s at the start of the day, 4.06
after the fusion, 3.55 with the attention, 3.30 with the packing: 29% less, as the speech
tool runs it. The peak memory fell another 8 MB (110 MB with the big weights in 16 bits).
In Theos itself (64-bit ARM under KVM, four cores, the debug kernel), the two test
sentences took 2,261 and 2,278 ms before and 1,945 and 1,970 after: 14% less there (the
speech tool starts threads for every step, which the old code's many small steps paid for
more; Theos's cores are already waiting). Checked again: `speechtest --check` and the
kernel's `selftest=grain` hold the fused convolution with 16-bit weights against 32-bit,
no difference, on ARM and on a PC in QEMU.

**At the machine's level, what Theos already does**, found while looking:

- *Big pages.* The research says large pages help a big model by sparing the processor's
  address cache (one paper measured page-table walks falling from 7.7% of the cycles to
  0.7%). Theos's boot loader already maps all of Theos's memory with the largest pages that
  fit (1 GiB and 2 MiB), and the voice lives there. Apps' memory is in 4 KiB pages: a
  neural network in an app would want its big buffers in 2 MiB ones.
- *Waking the cores.* A sentence is a few hundred steps spread over the cores. The cores
  linger 100 µs after each before sleeping (`smp::LINGER_US`), so a step after a step
  doesn't wait for them to wake from the deep idle states.
- *Instructions for this processor.* Each path is measured where it runs (the voice's 16-bit
  weights, the grain filter's planes) and the quicker kept.

**Looked at and not done:**

- *Depth-first tiling of the decoder* (running a stretch of time through every layer before
  the next, so the signals stay in the caches): its reach is about 12 frames either way and
  its last stage holds about 16 KB a frame, so stretches small enough for the Pi 4's 1 MB
  second-level cache would have to overlap by as much as they hold, doubling the work. It
  doesn't pay for speed here. It would pay for the first sound of a reading coming sooner
  (on the to-do).
- *Winograd's fewer multiplications* for the decoder's small kernels: up to 2 to 3 times
  quicker per layer on ARM in the papers, but not the same numbers, and less accurate as
  the kernel grows: to be tried with the speech checks (`check.py`) before trusting it.
- *8-bit sums with dot products*: no processor at hand has them.

Sources read: the DeFiNES depth-first scheduling paper (arXiv 2212.05344), Lin, Georganas
and Owens on fusing convolutions on multicore CPUs (EasyChair preprint NLd7), the SLIDE
paper's huge-page measurements (arXiv 1903.03129), Ampere's arm64 page-size guide, a study
of streaming vocoders on CPUs (arXiv 2506.03554), and papers on Winograd convolution on ARM
and its accuracy (arXiv 1903.01521, 1803.10986).

## The first sound sooner: the voice a stretch at a time (2026-12-18, evening)

The first item of "The voice and the neural engine" in [STATUS.md](../STATUS.md)'s to-do, begun: a reading
waits for its first sentence to be made whole before anything plays.

**Exact stretches.** The voice's decoder is all convolutions, so a stretch of frames made
with enough frames either side comes out exactly as the whole would (`decode_in_parts`).
How many is worked out from the voice's own layers when it's read (`Voice::reach`: each
convolution's reach at its rate, the residual blocks side by side, each upsampling dividing
by its stride and adding its own kernel's): 12 frames for Kathleen, and for a medium voice
(LJSpeech, the other kind of residual block). `tools/speechtest --parts` tries margins from 0
to 24 on real sentences: with 10 frames a stretch differs from the whole, with 12 it's the
same bit for bit, for both voices. Stretches are made with the reach and two more.

**Stretches** (`Voice::speak_in_parts`): the first 16 frames (a quarter of a second), each
after twice the last, up to 128; each handed over with the sentence's whole length and the
time it took to decode, and the voice told after each whether to go on in stretches or make
the rest in one. In the speech tool on the Pi 4's processor:

| Sentence | Made whole | First stretch ready | All of it in stretches |
| --- | --- | --- | --- |
| 2.4 s of speech | 762 ms | 475 ms | 1,033 ms |
| 6.8 s | 1,824 ms | 988 ms | 2,330 ms |

The rest of the first stretch's wait is the encoder, the durations and the flow, done for the
whole sentence first; and the margins cost a third or so more in all.

**Playing while it's made** (`speak.rs`). Only the sentence a reading is waiting for is made
in stretches (the ones made ahead are made whole, as before). Its sound grows while it plays
(`Made`), converted to the output's 48 kHz a stretch at a time with the same samples as
whole (`ToOutput`). It starts playing only when, at the speed its stretches have been made,
the next stretch (twice the last) will be there before what's made has played, and the rest
of it and the next sentence before its end (`Made::can_start`). Its loudness is set by the
voice's last few sentences' loudest (Kathleen's: 0.12 to 0.25 of full scale; turned down if
this one turns out louder), since its own loudest isn't known until it's finished.

**Tried in Theos** (64-bit ARM under KVM, four cores, the release kernel). The first stretch
was ready in about 900 ms; made whole, a sentence took 1,770 ms. But making it in stretches
took 2,470 ms for 2,384 ms of speech: this computer, under QEMU, makes the voice only a little
quicker than it speaks. A first rule started it at once and left gaps of 0.2 s after the
first two stretches and 0.56 s before the next sentence (measured in the recording); the
rule above leaves none. Where it can't start early the rest is made in one go (the first
sentence then took 1,975 ms, against 1,770 whole), and once a whole sentence has shown the
voice too slow here (more than about a third of the time it takes to say, half with no
sentence after it), later readings make it whole from the start. Where the voice is quicker
(the speech tool's figures on the same processor, a faster PC) the first sound comes in
roughly half the time. Boot option `saystream` plays a stretch-made sentence at once
regardless, to hear the stretches on a slow test machine: the recording was heard as the
right words, broken where the gaps were.

**Found on the way**: the same test layer of the voice took 69 ms in Theos under KVM and 32 ms
in the speech tool, on the same Pi. Theos keeps overflow checks on in its release build, and
QEMU's own threads share the four cores, but neither has been shown to be the reason yet.

**Next, for this item**: keep each layer's edge from one stretch to the next instead of making
the margins again (no extra work at all, which would let a slower computer play early too);
the flow a stretch at a time too (it's convolutions as well); and the reason Theos was slower
than the speech tool.

# Apps

## Apps that run separately (`apps/`)

Most of Theos's apps are part of the kernel. An app can instead be a program of its own,
which the kernel's app engine runs in its own address space at the processor's lowest
privilege, alongside the desktop on a free core (`src/user.rs`; how it works is in
[hardware.md](hardware.md), "The app engine"). Such an app can't take anything else down
with it, and everything it had is handed back when it ends. The Calculator, the six games,
the Recording Studio, Experiments, Show me how, Mail, the Camera, the Voice Recorder, the
Clock, the Calendar, Notes, Contacts, Photo Frame, Music, the Sound Editor, the Video
Editor, Photos, Videos, the 3D Viewer, the 3D Editor, the document apps (Writer, PDF, the Text Editor, Paint, Spreadsheets), the reading apps
(Books, the Encyclopedia), Bravo's editor and the Terminal are.

- **Where things are.** `apps/sdk` is the library an app is built with; `apps/bravo` has
  the apps written in Bravo (the Calculator, which was `apps/calculator`);
  `apps/games`, `apps/studio`, `apps/tools` (Experiments, Show me how, Mail, the Camera,
  the Voice Recorder, the Clock, the Calendar, Notes, Contacts: one program, started for one
  in each window), `apps/docs` (the
  document and reading apps, likewise), `apps/media` (Music, the Sound Editor, the Video
  Editor, Photos, Videos) and `apps/models` (the 3D Viewer and the 3D Editor) are apps; `src/appabi.rs` is the agreement between an app and the
  kernel (the calls, the events, where an app's memory is), one file that both sides
  compile. `apps/app.ld` puts a program at the address every app starts at. The games'
  source moved from `src/games` to `apps/games/src/games`; they're built with the kernel's
  own `src/g3d`, `src/gfx.rs`, `src/font.rs` and `src/math`.
- **Building.** Nothing extra: the kernel's `build.rs` builds `apps/` for the same kind of
  computer (into `target/apps`) and the kernel takes the programs in. By hand, from
  `apps/`: `cargo build --release` (PC apps), or with `--target aarch64-unknown-none`.
  A change to anything an app is built from (the kernel's drawing or maths files too)
  rebuilds the apps and then the kernel.
- **Writing one.** `#![no_std]`, `#![no_main]`, implement `theos_app::App` (`draw`, and as
  needed `press` (with which button), `drag`, `release`, `key` (every key down and up),
  `wheel`, `frame`, `focus`), and end with `theos_app::main!(|| your app)`; the crate's
  `build.rs` is `apps/studio`'s. `alloc` works, from any core. Draw with
  `theos_app::gfx` (the kernel's own `Canvas`, fonts included): the loop hands the finished
  picture over. Ask for frames with `theos_app::frame_in(ticks)` (1 while animating),
  spread work with `theos_app::parallel` (or the kernel's names, `smp::run` and
  `math::par::run`), keep files with `read_file` / `write_file` (only those its `Program`
  lists), play sound through the `hda` stand-in. A built-in app's source builds as it is
  when what it uses from the kernel has a stand-in: re-export them from the app's root
  (`pub use theos_app::{cpu, gfx, hda, ...}`), as `apps/games/src/main.rs` does. In the
  kernel: its `Program` in `user::programs` (memory, files), a `user::Hosted` in the
  desktop where the app's own state was (`draw`, `on_press`, `on_drag`, `on_release`,
  `on_key`, `on_wheel`), and `Desktop::hosted` / `tick_hosted` know it.
- **What only some programs may do** (`Program::rights` in `user.rs`: the screen, sound
  coming in, the camera, hotkeys, saving videos, the person's files) is asked for with the
  calls in `appabi::call` from `SCREEN_ON` on; `Process::with_rights` refuses them to any other
  program. The library wraps them as `theos_app::{screen, camera, save}`, the input half
  of `hda`, and `theos_app::{library, usb, fs}`: stand-ins with the kernel's names
  (`Storage::list`, `read_file`, `save_file`, `Usb::sources`, `DirEntry` ...) that ask the
  kernel by `call::FS`, so code written for the kernel's file system builds unchanged. A
  `DirEntry` an app holds is a handle (its `first_cluster` is the number the kernel gave it,
  nothing on the disk); requests and answers are `appabi::wire` bytes, served by
  `user::Files` on the first core. Also for any app: `notice`, `open_app`, `hint`, `speak`,
  `settings_text`, `read_own` / `write_own` (a person's own files its program lists),
  `title` (the window's title), `recent` (for the "carry on" cards). Printing (the print
  right): `call::PRINTERS`, `PRINT_PAGE`, `PRINT`, as `apps/docs` uses them. An app that
  opens files implements `App::open` (`Open::Library`/`Usb` with handles, `Named`,
  `LookUp`: the desktop sends them with `Hosted::open`) and `App::changed` (storage or a
  drive came or went). For a double-click, compare `theos_app::event_ticks()` (when the
  click happened), not the ticks now. `App::closing` runs when the window closes (keep what
  needs keeping: the program ends straight after, and Theos ends it two seconds later
  whatever it's doing); `ring(text)` rings as an alarm does; `offer_undo(text)` shows the
  notice with Undo, and `App::undo` puts back what was deleted; `App::wheel_at` has where
  the pointer is. `status_all(busy, recording, awake)`: awake while something plays (no
  screensaver or idle sleep); `App::media` gets the media keys (Music); `open_in(app,
  file, folder)` opens a file the app has in another app. `App::hover` gets the pointer's
  moves with no button held (only Photos and Videos are sent them). A program may change only the
  settings its `Program::settings` lists (`call::CHANGE_SETTINGS`). A video player hands
  each decoded picture to Theos with `video_frame(frame, place)` and paints the place in
  `abi::VIDEO_KEY` (Theos puts the picture there: on the overlay plane, or converted on
  every core, only where the key colour is left), `video_off()` when it stops, and
  `fullscreen(on)` for the main screen to itself; H.264 through the graphics chip is
  `call::H264` (`apps/media` registers it as the player's decoder with
  `media::dec::set_h264_elsewhere`). Triangles through the graphics chip's render engine:
  `theos_app::render3d::{can, draw, free}`. An app that wants every move and button as
  they are (Blender's middle button, a move with none held) asks with
  `status_bits(status::MOUSE)` and gets `App::mouse` instead of `press`, `drag`, `release`
  and `hover`; with `status::CAPTURED` every move comes to it wherever the pointer is.
  `theos_app::heap_use()` says how big its heap may get. An app that draws only through its
  canvas's calls (never its pixels or its size directly) says so with `App::native`: at
  Settings > Size's larger sizes it then gets a canvas at the screen's own pixels with the
  layout's scale (`event::SIZE`'s `c`, `Canvas::with_scale`), still laid out in the same
  layout pixels, and its picture is placed as it is rather than enlarged. The desktop reads again a file an app saved when it keeps a copy
  (`Desktop::everyday_written`). The library has the kernel's image decoders and
  codecs (`image`, `imgfmt`, `media`, `video`), so pictures in a file are decoded in the
  app.
- **A new call.** Add its number to `appabi.rs`, serve it in `Process::call` (`user.rs`),
  and wrap it in `apps/sdk`. Serve it as if the app were hostile: look every address up
  with `Memory::read` / `write` (never use it as a pointer), bound every number before
  kernel code sees it, and remember it may come from any core: anything that only the
  first core may touch (storage, USB) goes through `DeskCall`, served by `Hosted::serve`
  from the desktop's tick.
- **Trying it.** `failtest=<ways>:<app> open=<app>` (below) has the app go wrong on
  purpose. The log says how each ended, and the heap's size before and after.
  `user: <app> closed: ...` gives its turns, calls, pictures, parts of shared work and how
  long they took.

## Fewer apps, each in one place (2026-12-12)

The Photo Frame app beside Photos confused people (two apps for one set of photos), and the
menu had grown to 38 apps in eight folders. Apps that did one part of another's job became
buttons in it; the menu (`APPS` in `desktop.rs`) is the thirteen everyday apps and two
folders, Games and More: 28 apps, 15 tiles.

| Button | In | Opens |
|---|---|---|
| Bring in photos, Camera, Slideshow | Photos (`photosui.rs`, `MORE`) | Import, Camera, the slideshow itself (`call::SLIDESHOW`, as Photo Frame's Start) |
| Bring in videos, Make a film, Record the screen | Videos (`videos.rs`) | Import, Video Editor, Recording Studio |
| Record (beside Open in Sound Editor) | Music (`music.rs`, `record_button`) | Voice Recorder |
| Drives (bottom left) | Files (`files.rs`, `drives_btn`, `FilesAction::OpenApp`) | Drives (`App::Disks`, renamed from Disks) |
| Edit | 3D Viewer | 3D Editor (as before) |

- `App::part_of` says which app each belongs to; the Text Editor still opens for a text file,
  and Photo Frame's choices from Settings > Display.
- `app_named` (what `theos_app::open_app`, `open=`, Recent.txt and the document shell use)
  looks through `apps::ALL`, not only the menu, and takes "Disks" for Drives; the menu's
  search finds every app (the menu's own first); every app's icon is made, for its window and
  the taskbar.
- Kids mode: the choice bits stay where they were in Settings.txt; "Photo Frame" and "Text
  Editor" are kept as empty, unshown places (`shown_kids_choice`), Photos taking Photo Frame
  and Camera, Writer the Text Editor.
- Also mended: Music's speed button lay on "next" at 800 pixels (the shorter volume bar now
  under 900, and the button counted when shuffle and repeat move); Photo Frame's choices ran
  into each other at its 640 width (every row wraps now, and it opens at 900 by 580); the
  backup reminder under the clock showed as a cut-off strip above the open menu (left out
  while the menu covers it).
- **QEMU** (ARM KVM, 800x600; the pointer starts at (400, 300), `move:` is relative): Photos
  (`open=Photos`) Bring in photos (404, 61), Camera (527, 61), Slideshow (629, 61), Print
  (735, 61); Videos Bring in videos (423, 63), Make a film (558, 63), Record the screen (706,
  63); Music Record (487, 66); Files Drives (176, 463); the taskbar's Applications button
  at (318, 566) with no window open; the menu is three rows of five tiles.

## Photos and Videos open at once; the slideshow's choices; shim (2026-12-12, later)

From the E6530's log: opening Photos read all 30 photos (60 MB) and decoded each at full size
(most 3840 wide: 0.4-0.6 s each on the Pi natively, about 1 s inside the app; 4 s on eight
cores there, 9 s for 26 in QEMU), every time; Videos opened every video for its picture.

- **`apps/media/src/thumbstore.rs`**: what's remembered of each file, in one own file per app
  (`PhotoThumbs.bin`, `VideoThumbs.bin`: in each program's `own_files`, and in
  `library::THEOS_FILES` so Files doesn't show them; not per person). Format: "THEOSTH1", then
  key, four u64, a text, a JPEG (q85). The key is folder/name|size|mtime: **not** the first
  cluster, which an app gets as a per-listing handle (it changed between openings). Kept under
  14 MB, files shown now first.
- Photos (`restore_kept`, `remember`, `store_to_write`): n = [w<<32|h, y<<16|m<<8|d, xxh64,
  phash]; up to 48 put back per turn (on screen first); written once every photo has its
  thumbnail and something was new. QEMU ARM KVM, 26 Family Pack photos: first opening 9 s,
  second 1.5 s with nothing read (149 KB).
- Videos (`on_screen_first`, `poster`): n[0] = length in ms (u64::MAX unknown), text = why it
  won't play; a video that couldn't be read isn't remembered. Pictures from 8% in (at most
  40 s), else a quarter in, else the start, whichever is lightest (brightness >= 40 stops).
- Not done: a quicker first decode. zune-jpeg has no reduced-size decode and its x86 SIMD is
  AVX2-only (Ivy Bridge has none); `tools/mediatest image` with `MT_THUMB=1` times the parts.
- **Slideshow choices**: Settings `slide_clock`, `slide_album`, `slide_fill` (with
  `slide_time`, `shuffle`), Settings > Display's "Photos full screen" card, and Photos'
  panel (`apps/media/src/slidepanel.rs`, changing them through `CHANGE_SETTINGS`: Photos'
  program may change those five). `call::SLIDESHOW` takes an optional list of file and folder
  handles (as `PRINT_PHOTOS`): "These N" plays only what Photos shows. `frame.rs`: photos are
  `photos::Source`s, `cut_to` for filling, the shadow band only under what's written.
- **shim**: Fedora's 15.8 took the E6530 firmware's load options for a file name ("Failed to
  open \EFI\BOOT\... falling back to default loader", 2 s); Ubuntu's 15.8 is built with
  `DISABLE_REMOVABLE_LOAD_OPTIONS` and goes straight on (secureboot/README.md). Test without
  Secure Boot: a folder disk (`-drive file=fat:rw:DIR`) with the shim as `EFI/BOOT/SHIM.EFI`
  and no BOOTX64.EFI drops OVMF into its shell; over `-nographic` serial type `fs0:`, copy it
  to `EFI\BOOT\BOOTX64.EFI`, then run `EFI\BOOT\BOOTX64.EFI junk`.

## Writer and Spreadsheets (2026-12-08)

Asked to complete more of the document and worksheet editors, "with maths, making sure most
of what they can do is usable", the first thing done was to measure usable: a check
(`tools/edittest`) that every control is on screen, inside the window, not covering
another, at least 24 pixels square, with its words fitting, at the editors' own window size
(820 by 520) and three larger ones, in every tab, with every menu and dialog open; and
that each one does what it says when it's clicked. It found Writer's second toolbar row
1,214 pixels long: in its own 820-pixel window, and even full screen at 1024, Page break,
Picture and Table were past the right edge, unreachable. Both editors' toolbars are now in
tabs (Writer: Home, Insert, Page, and Table in a table; Spreadsheets: Home, Insert, Data,
View) and wrap onto more rows, a group's buttons (−, the size, +) and the tabs kept
together; menus are kept inside the window. 235 checks pass, the first 115 of them the
layout; the rest drive the real editors (the same files the kernel builds, with the
desktop's shell stubbed) as a person would.

Spreadsheets:
- **Charts** (`src/doc/chart.rs`, drawn by `src/chartdraw.rs`): a chart is a kind, a
  title and series of references (`Sheet1!$B$2:$B$9`), so it follows its numbers, and
  moves with its cells when rows and columns go in or out (the references through the
  same code formulas use). Made from a selection as Excel makes one: a top row with no
  plain numbers names the series, a left column of words or dates gives the categories,
  series run down the columns unless the block is wider than tall. Axes run in round steps
  (`math::scale`: Heckbert's nice numbers, 1, 2 or 5 times a power of ten, as many as fit
  at about 40 pixels each) from zero when the numbers are all on one side of it and the
  smallest is under 5/6 of the largest (Excel's rule); category labels that wouldn't fit
  are thinned to every n-th. A trend line is `math::linalg::line`'s least-squares line,
  with "y = 155x + 1125 R² = 0.8833" (checked by hand). Kept in .xlsx files as DrawingML
  (`xl/drawings`, `xl/charts`, linked through each part's own .rels), which openpyxl reads
  back with the same kind, series, trend line, title and place; charts Theos doesn't draw
  come in as the nearest kind. A printed sheet's page breaks move to before a chart that
  fits on a page, so it prints whole.
- **Filling** (`src/doc/fill.rs`): the fill handle and Series down/across carry the first
  cells on: numbers along their least-squares line (1, 2, 4 goes on 5.33, 6.83, as
  Excel), one date a day at a time, dates on the same day of the month by months (the 31st
  of a short month its last day), "Item 1" and "Q5, Q10" by their step with leading zeros
  kept, day and month names in the case they were typed, formulas moved, anything else
  repeated. Ctrl+D and Ctrl+R copy, as in Excel.
- **Cells**: italic, underline, strikethrough, sizes, borders and wrapping; rows as tall as
  their biggest or most wrapped text (worked out from the text, or set by dragging the
  row's edge); frozen rows and columns. All kept in .xlsx files (Excel's ht, customHeight,
  pane xSplit/ySplit); openpyxl reads them back.
- **Functions**: 93 more (267), in `src/doc/formula_more.rs`, a child of the evaluator
  sharing its arguments' handling: whole numbers, number bases and Roman numerals, more
  statistics (skewness and kurtosis by Excel's sample formulas, covariances, PERCENTRANK
  between neighbours), exponential fits (LOGEST and GROWTH: the least-squares line through
  (x, ln y)), working days with holidays, ISO weeks, YEARFRAC's bases, SUBTOTAL leaving out
  other subtotals, depreciation (DB's rate rounded to three places, as Excel's), loan sums,
  ROW and COLUMN of the cell the formula is in. Each against the examples in Excel's own
  help (where a figure there disagreed with Theos's, it was worked again in Python: Theos
  was right each time, the help's figure rounded or misremembered). A table of help
  (`src/doc/fnhelp.rs`: what each takes and does, and its kind) feeds the offers while a
  formula is typed and the list of functions; doctest checks it covers exactly the names
  the engine knows, and that every one of them answers (none is #NAME?).

Writer:
- **Equations** (`src/writer/eq.rs`): the linear form (Word's, with TeX's names) parsed
  into fractions, scripts, roots, big operators and growing brackets, then laid out as
  boxes (width, height, depth) of text and lines in points: relations 5/18 of an em apart,
  binary operators 4/18, the maths axis at 0.26 em, scripts at 70%, a fraction's parts at
  90% then 80% deeper, tall brackets drawn as strokes. Drawn on screen, into PDFs (a
  stroked polyline added to the PDF writer) and kept in .docx files as Office Math; ten
  sample equations go to Office Math and back to the same equation.
- **Fields**: a character standing for the page number, the number of pages, the date, or
  a table formula. A formula is worked out by building a workbook from the table (A1 the
  top-left cell), turning ABOVE, LEFT, BELOW and RIGHT into the range of numbers that way,
  and asking the spreadsheet's engine, so a table can use any of its functions. Kept as
  Word's simple fields, read from simple and complex ones (other fields keep their text).
- **Table of contents**: paragraphs marked as its entries, made again from the headings
  (with the page each is on in the last layout) after every change, laid out at most three
  times when the new lines push headings onto other pages; a contents line's tab runs to
  the margin with dot leaders. Written as Word's TOC field with its TOC Heading and TOC 1-3
  styles and a right tab with dots, so Word shows it and can update it.
- **Pages**: paper size, sideways pages (w:orient), margins, a header and a footer (each a
  line with fields, in its own part), undone like any change.
- **Symbols**: `fonts/NotoSansMath-Symbols.ttf`, Noto Sans Math cut to its symbol blocks
  (117 KB of the 1 MB), is where any character the text fonts lack is drawn from, on
  screen and in PDFs (the text is split into runs by the face that has each character).
  The fonts' lock isn't re-entrant, so a document's equations are laid out before its text
  takes the lock.
python-docx reads the files back: the page size, header and footer with their fields, the
contents' styles and TOC field, a table with its formula field, an equation as Office Math.

## Discover: learning for children, and its own zstd (2026-12-16, night)

Asked for: "Rename and design the encyclopedia app to focus around learning for kids", with
its zstd unpacker the eleventh of the pieces from elsewhere to go.

- **zstd** (`src/zstd.rs`, was `ruzstd`, built into `apps/docs`): frames and their blocks
  (kept, repeated, packed), literals as they are or Huffman-coded in one stream or four, and
  sequences coded with FSE tables (the format's own, one value, given, or the last block's),
  the last three distances kept; skippable frames skipped; the check sum (xxHash64, Theos's
  own `math::check`) checked. Reading backwards 64 bits at a time; a copy that runs into
  itself done a doubling stretch at a time. Checked with `tools/zimtest zstd`: all 5,080
  zstd clusters of five encyclopedias (Vikidia, Simple English Wikipedia, the best-known
  articles, two small ones: 10.4 GB unpacked) the same as the library's, at 251 MB a second
  against its 136; 105 files packed by the `zstd` program every way it can (levels 1 to 22,
  long windows, small blocks, no check sum, no size, empty, one byte, random bytes, several
  frames with a skippable one between) the same as the files they came from; 11,950 damaged
  streams, never a stop. Nothing from elsewhere is left in the apps but the maths library.
- **The app** (`apps/docs/src/wiki.rs`, `discover.rs`, `topics.rs`): Discover now, the
  Encyclopedia until now (the old name still finds it, in saved settings and in the menu's
  search). Five views: home (the fact of the day, thirteen topic tiles and Surprise me), a
  topic's articles as cards with their pictures, an article in 19-pixel letters, the quiz,
  and My stars. The topics are lists of titles (`topics.rs`); each is looked up in the file
  as it opens (`Zim::article`: its path, else a title the same but for capitals), and one
  that isn't there is left out: Simple English Wikipedia has all 235, Vikidia 196
  (`zimtest topics`). A tile's picture is its first article's first picture (the next
  article's if it has none), cut to fill the tile; pictures are made two at a time between
  frames, so the page shows at once and fills in.
- **The quiz** (`discover::make_quiz`) is made from the article itself, so every article has
  one in any encyclopedia: sentences from its first paragraphs that read as sentences (not a
  fact box's "Habitat: · Savannah", not the licence at the foot), each with a word taken
  out: one the article links on from (a thing it tells about), or a number. The two wrong
  answers are other words the article links from, of about the same length and with a
  capital where the answer has one (for a short article, its topic's other titles: "blood"
  beside "bone" and "skin"), or for a number, numbers near it (a year ten to a hundred off).
  `zimtest quiz` writes every topic article's questions out to be read: 699 questions for
  233 of Simple English Wikipedia's 235 articles, 464 for 177 of Vikidia's 196. A trap on
  the way: a sort's key with chance in it must be worked out once per item, or the sort
  sees an order that changes and stops the program.
- **Stars** are kept in "Discoveries.txt", one of the files each person has their own copy
  of (`people::OWN_FILES`): an article's title and its best quiz's stars.
- **Checked in the test machine** (ARM, Vikidia in a library on NVMe): the home page with
  the fact of the day and every topic's picture, a topic's cards, an article, a quiz answered
  from the keyboard (its stars in the bar and the file saved), My stars.

## Zooming in on photos, and the volume on the taskbar (2026-12-17, late)

Asked for together with the 16-bit work: "a way to zoom into photos by clicking and
scrolling and plus and minus buttons in the photos app", and "a sound adjuster on the
desktop, probably in the taskbar, that looks modern".

**Zooming in Photos' full-size view** (`apps/media/src/photosui.rs`; the editor had its own
zoom already):

- The wheel zooms round the pointer; the - and + buttons in a glass bar at the bottom of
  the photo and the - and + keys zoom a step (a quarter) round the middle. Between the
  buttons is how big it's shown: clicking it goes back to the whole photo, or from the
  whole photo to each of its pixels on one of the screen's (as 0 on the keyboard goes
  back). A click without a drag zooms to 250% at that point, or back to the whole photo if
  zoomed; a drag moves a zoomed photo. Up to 1,600%; the arrows at the sides still go to
  the next and previous photo.
- Where it's looking is kept as the point of the photo in the middle of the window, in
  ten-thousandths of its width and height, so it's the same whichever copy of the photo is
  shown and whatever the window's size; it's kept from going past the photo's edges.
- What's on screen is resampled from the copy each time the zoom, the place or the window
  changes (`zoom_pixels`: 16.16 fixed point, between four pixels while a photo pixel is
  less than four screen pixels across, then square, as a zoomed photo should look), on all
  cores in bands of 32 rows, and kept until something changes.
- The viewer shows a copy sized to the screen. When the screen wants more pixels than that
  copy has and the photo has them, a sharper copy is decoded in the background (at most
  `editor::DETAIL`, 3072 across, as the editor zooms to), first in the queue; the log says
  "photos: a sharper copy for zooming in, W x H in N ms". It's dropped on going back to the
  grid.
- Tried in QEMU: wheel to 78%, + to 98%, a click back to the whole photo, a click to
  126% (the photo was large), a drag, and the sharper copy of a 4000x3000 photo.

**The volume on the taskbar** (`src/desktop.rs`, `DockItem::Sound`):

- A speaker on the dock left of the battery and clock, drawn with the canvas (body, cone,
  one to three arcs for the volume, a cross when it's off). Pointing at it says "Volume N%"
  or "Sound off".
- Clicking opens a glass panel above it (344 by 166): a round mute button in the accent
  colour, a slider with its knob, the volume in figures ("Off" when muted), where the
  sound goes (the jack or device Settings > Sound chose, or "No sound device Theos can
  use"), and a Sound settings button. The wheel over the speaker or the panel moves the
  volume 5% a notch (rolled away from you, louder).
- The volume is set on the sound chip at once (`hda::set_volume`) but written to the
  settings a second after the last change (`settle_volume` in the tick), so a drag doesn't
  write a file a pixel; mute keeps the volume before it (`volume_before_mute`).
- Tried in QEMU: pointing, the panel, dragging to 80%, the wheel to 70%, mute; on ARM the
  panel's layout with no sound device.

## The vault: kept once, packed, locked if wanted (2026-12-19, evening)

Asked for: a vault in the OS that keeps things deduplicated and compressed, able to use
the encryption for more, but simple and easy to reach. It's a place in Files (under Theos
storage), with **To vault** in Theos storage and **Take out**, **Delete**, **Lock vault** /
**Remove lock** and **Close** in the vault. What a person sees is folders and files where
they came from; what's on the disk is a folder "Vault" at the top of Theos storage (kept out
of Files' and the apps' listings, as the Recycle bin is: `library::is_own_folder`).

**How it's kept** (`src/vault.rs`, the same file `tools/vaulttest` builds; the layout byte
by byte is at its top):

- A file is cut into pieces where its content says, not every so many bytes: a rolling hash
  (FastCDC's "gear" hash, its 256 numbers from SplitMix64 so they're the same everywhere)
  cuts where its top bits are all nought, at least 16 KiB, at most 256 KiB, 64 KiB on
  average, with the harder test (18 bits) before the average and the easier (14) after, as
  FastCDC does to keep the pieces near the average. So a few bytes put in at the front of a
  file move only the first cut: measured, 8 MB of noise with 100 bytes put in front and a
  byte changed in the middle added 126 KB to the vault, two pieces.
- Each piece is known by its BLAKE2b hash (32 bytes) and kept once. A piece is kept packed
  (deflate, `flate.rs`) when that saves at least a thirty-second of it; a file whose first
  piece doesn't pack isn't tried further, and photos, songs, films, ZIPs, EPUBs and
  locked files aren't tried at all (by their endings).
- Pieces go into packs (`pack-000001`, at most 8 MiB), written whole and never changed. The
  catalog (every piece: its id, pack, place, sizes; every file: its path, size, time, the
  hash of the whole of it and its pieces; every folder put in, so empty ones come back) is
  written whole in place of the old one (`Catalog.new`, then the old taken away and the new
  named; reading takes the new one if Theos stopped between the two). So the vault on the
  disk is always the old one or the new one.
- What's put in is read back out of the vault, every piece, and the whole file's hash held
  against the one taken as it went in, before the catalog is written and the originals
  deleted (`Storage::delete_tree`, new: for good, with the hidden originals of edited
  photos; and the small pictures Photos and Videos kept are forgotten, as locking does).
  Taking out checks the hash again before the file is finished; a file whose name is
  taken where it goes comes out as "Name (2).ext".
- Deleting and taking out leave pieces nothing's kept in. When those come to a quarter of
  the packs, the packs less than ten sixteenths used are tidied: what's still kept in them
  is moved to new packs, the catalog written, then the old packs taken away (and any pack
  no catalog knows of, left by a job that didn't finish).
- Every job is a step machine (about 2 MiB a step: a desktop tick), run by Files' job
  runner like a copy or a lock (`vaultjob::VaultWork` inside `CopyJob`). If a step fails,
  the packs that job wrote are taken away and the catalog read again: the vault is as it
  was, and nothing was deleted.

**Locked** (the "encrypted folder for more possibilities"): **Lock vault** makes the vault a
key of its own (32 random bytes) and keeps it in `Key.locked`, a locked file in exactly the
`.locked` format (`lock.rs`: Argon2id from the passphrase at the chosen cost, XChaCha20-
Poly1305; so `tools/theoslock` opens it too, and there's no other key). Then every piece is
moved: opened, its id made again as a BLAKE2b hash *keyed* with the vault's key (so ids say
nothing of what's in it, and the same file isn't recognisable across two vaults), and sealed
with XChaCha20-Poly1305 under the vault's key, a random nonce each, the piece's id in what
the seal covers (a piece can't be passed off as another); the catalog is sealed as a whole
(names and all), its first twelve bytes covered too. Packed pieces are moved without being
unpacked and packed again. **Remove lock** moves them back. A locked vault is open while
Theos runs and closed when it sleeps (or with **Close**); nothing is put in a locked vault,
or locked, on a computer with no random numbers (`vaultjob::can_seal`). Kids mode leaves the
vault as it is (its tools are off).

**Measured** (Raspberry Pi 4, `tools/vaulttest`): the repository's `src` and `docs`, 463
files and 17.5 MB, kept in 9.1 MB; put in (and read back and checked) at 10.9 MB/s, which is
deflate's speed, taken out at 66.7 MB/s. The Family Pack's photos, songs and books, 83 files
and 241.6 MB, packed already: kept in the same, put in at 33.5 MB/s, taken out at 101 MB/s.
2,000 notes, half of them the same as another: 9.0 MB kept in 1.2 MB (a 200 KB catalog), put
in in 0.7 s. On Theos (`selftest=vault`, the test kernel with its checks left in, emulated
on the Pi): 4.2 MB put in, kept in 1.1 MB, in 4.8 s; locked (Quick) in 2.9 s; opened in 1.6
s; taken out in 1.3 s.

**Checked:** `tools/vaulttest check` (54 checks: every kind of file out byte for byte, empty
and one byte included; a file put in twice taking nothing more; names taken in the vault
and outside; deleting and taking out giving the disk back; locking hiding names and pieces,
a wrong passphrase refused, putting in and tidying while locked, the lock taken off; a byte
changed in a pack found, plain and locked, with the file left in the vault; a lock and a
put that couldn't write part way leaving everything as it was; the pieces' sizes).
`selftest=vault` on Theos (in a vault folder of its own, "Vault self-test", so a real vault
is never touched; ends `vault test: PASSED`). By hand in the test machine (1280x800, the test
library, `open=files`; the pointer starts at (640, 400)): Photos at (414, 251), To vault at
(742, 159), Vault on the left at (185, 167), Lock vault (678, 161), Close (816, 161), Open
(402, 161). (`--wait-for "vault test: P"` also matches "vault test: Put...": wait for the
whole word.)

**Not done:** opening a file without taking it out (it's taken out to be opened, after
asking); a file's own time put back when it comes out (it gets the time it came out, as an
unlocked file does); more than one thing picked at a time (Files picks one; a folder holds
many); a vault on a USB drive; a check of the whole vault against its hashes; packing
quicker than deflate (Theos has zstd's unpacker only).

# Bravo, in the order it was built

## A language for apps: Bravo (2026-12-14)

Asked for: a new language for Theos's app developers, simpler to read and write, safe by
design, usable on Theos itself, able to match C or Rust in future, and simple enough for
drag and drop later (first asked for as "D", which is another language's name; then named
Bravo, with "document and start on the steps"). What it is: [language.md](language.md).

Step 1 of its plan is done: the language itself, off Theos.
- `src/bravo` (`mod.rs`: `read`, `format`, `compile`): `lex`, `parse` → `ast` (everything
  the writer wrote, comments included); `fmt` (the standard form); `check` → `code` (names
  looked up, operations settled by type); `run` (the interpreter: `Host` with `show`,
  `carry_on`, `room`; `Limits`; `Stopped`). Only `alloc` and `libm`. **Not yet a module of
  the kernel or of an app**: `tools/bravotest` is what builds it (`#[path]`, from a
  `#![no_std]` library, so anything from `std` wouldn't compile).
- Decided while building it (the first sketch differed): a statement is a line; item numbers
  start at 1; `&` joins texts; `/` always gives a number, `div` and `mod` are for wholes; a
  whole becomes a number where one is wanted, never the reverse; `leave` and `skip`; `when`'s
  cases are `is ...` lines with a block under each; `try call else` + block; a comma may
  close a row in brackets; comments are kept on the things in brackets they stand beside.
- The hand-over rule ended up as: two `change` arguments of one call mustn't overlap
  (fields told apart by the checker, item numbers at run time). The first version also
  forbade reading the variable elsewhere in the call, which turned down
  `add(change c.log, "hit {c.hits}")` and `swap(change a[1], change a[3])` for nothing:
  the other arguments are values worked out before anything is taken.
- What makes "nothing else can go wrong" true in `run.rs`, each found by asking what a
  hostile program could do: nesting counted per function before it runs (`deep_*`) and
  charged at each call; `Items`/`Entries` thrown away from a pile, `same` from a pile,
  `text_in` to a depth; `Room::takes` before anything is made. `eval` is kept small on the
  stack (`make`, `item`, `entry`, `binary`, `call`, `builtin` are their own functions):
  that took the worst case from 665 KiB to under 200 at the same limit.
- `tools/bravotest`: `tests/run` (`.out`), `tests/reject` (`.problems`, several programs to
  a file with `---` between), `tests/format` (`.formatted`), `tests/bench`; `bless` writes
  the expected files from what happens now (read them before committing); `bench`, `fuzz N`,
  `run|check|format FILE`. It runs everything on a 1 MiB thread (an app's stack) with a
  counting allocator behind `Host::room`.
- Speed (Pi 4): 60 to 130 times slower than Rust at sums and loops, 8 at texts and tables.
  What was tried: the commonest sums done in `eval` itself and a variable's own field or
  item set without working out a path (balls 322 → 187 ms, primes 380 → 283). The rest is
  what walking a tree costs; the plan's answer is the translator to Rust.
- Next (step 2): a Programs app. To settle then: the interpreter's stack (an app has 1 MiB;
  the limit of 3,500 fits half of it on ARM, **not measured on the PC build**), what
  `Host::room` asks Theos's heap, and where programs are kept.

## Bravo's editor and the Terminal (2026-12-14, later)

Asked for: "an editor for Bravo and a terminal to run commands and browse folders" (step 2
of [language.md](language.md)'s plan, and more). What they do: [features.md](features.md),
"Bravo and the Terminal".

- **Where.** Both are in the docs program (`apps/docs`, started with 7 and 8), because the
  editor is the Text Editor's editing with things round it and both run programs the same
  way. `App::Bravo`, `App::Terminal` (the end of `apps::ALL`, so earlier apps keep their
  numbers); the menu's More folder; `.bravo` files are Bravo's in `docapps`, Files' badge
  and the search. Bravo opens maximized like the other editors.
- **Running a program without the app going deaf** (`apps/sdk/src/side.rs`,
  `apps/docs/src/bravorun.rs`). The interpreter calls itself as deep as the program does, so
  it can't be stopped half way and carried on later as it is; and an app that doesn't answer
  for 20 seconds is closed. So it runs on a stack of its own: `Side::resume` steps onto it
  (a dozen instructions of assembly each for the PC and ARM: the registers a function must
  keep, on to the stack being left, and off the one arrived at), and `side::pause()` steps
  back. The interpreter's `Host::carry_on` (asked every 4,000 steps) pauses when its turn's
  hundredth of a second is up; the app's next frame gives it another. `Runner` holds what's
  shared between the two sides (lines shown, stop asked for, how it ended) in an
  `Rc<RefCell>`, never borrowed across a pause.
- **The stack it needs was measured, not guessed.** `tools/bravotest` had measured 478 KiB
  at the deepest allowed, on the host, built for speed. Built as apps are (for size) the
  same took 1,148 KiB: the Terminal's `selftest` (typed like a command; it isn't in `help`)
  runs the worst shapes and reads how far down the stack's filling was overwritten. Hence
  12 MiB and a depth of 6,000 (1,973 KiB at the worst on ARM, 2,150 on the PC). The stack's lowest words are
  checked after every turn, and the app ends itself if they were touched.
- **`selftest` found its own mistake**: run all at once under the PC's emulation it took
  longer than 20 seconds, and Theos closed the Terminal for not answering. It's a job now,
  a turn a frame, as everything long there is (`Job`: a program, a copy, a search, the
  test).
- **Memory.** `Host::room` is answered from the app's heap (`heap_use`): a program may hold
  256 MB more than was in use when it started, and never the last 24 MB the app could have.
- **The Text Editor's hooks** (`textedit.rs`): `for_code` (its own toolbar, a line's letters'
  colours, which lines open and close a block), `marks`, `note`, `asked` (a button that's
  the outer editor's to answer), `stamp`, `set_text`, `go_to`. `DocEditor` got `tick` (a
  frame the open document asked for) and `on_wheel_at`.
- **Files from an app** (`appabi::wire`): `RENAME`, `MOVE`, `SPACE`, `OWN` (is this one of
  Theos's own files at the top of storage?). `call::OPEN_IN` with "?" for the app opens a
  file in whichever app opens such files, as Files would (`Desktop::open_shown`). What the
  Terminal or Bravo writes makes the other apps look at the library again.
- **Letters the fixed-width font hasn't got** (it has English's) are drawn with Theos's own
  font in the middle of the cell (`Canvas::mono_char`): the shop example's pound sign was a
  question mark, as an é in the Text Editor has been all along.
- **A window never opens smaller than its app can be made** where the screen has room
  (`Desktop::open`): Bravo's, 900 wide, opened 840 wide on a 1024-wide screen and stayed
  blank until the first click.
- **Testing** (ARM under KVM, the PC emulated): a library of text files and programs
  (`mkimg library`), `open=Terminal` or `open=Bravo`, typed with `type:` and `key:ret`
  (test.sh can now type `* & < > { } [ ] \ |` too). Maximized at 1024x768: the list's rows
  are at y = 161 + 46 a row, New program (935,72), Run (286,64), Check (355,64), Tidy
  (427,64); F5 runs, Esc stops.
- Not done: a program asking for something typed (`ask`), files and windows for programs;
  the Terminal writing to USB drives, copying folders, selecting text with the mouse.

## Bravo's sub-languages (2026-12-14, later still)

Asked for: "multiple sub languages for different usages. For example a simplified graphics,
math/data science, systems hardware, database management". What they are:
[language.md](language.md), "Sub-languages".

- **One language, several vocabularies.** Four languages would be four things to learn, four
  checkers and formatters to keep, and values that can't pass between them. A sub-language
  here is a `use` line that brings in words: functions, values (the colours' names), a type
  (`Colour`). `src/bravo/kit.rs` is the whole of what the checker needs: each word, what it
  takes, what it gives, whether it only works a value out (`pure`: a `let` outside the
  functions may call it). Without its `use` line a word is the program's own, so adding a
  sub-language or a word can't break an older program; with it, the checker refuses the
  word another meaning (a case or a function for a function's name, a variable or a case
  for a value's: variables and functions don't share names in Bravo, so `let line = 5`
  beside `line(...)` is fine).
- **Who does the work.** `data` is done in `kit.rs` itself (`native`), so it's the same
  wherever Bravo runs. `graphics` is `Host::kit(kit, function, args)`: whoever runs the
  program has the picture. `tools/bravotest`'s host writes each call down among what the
  program shows (`[graphics circle(280, 30, 12)]`), which is how the words are tested
  without a screen; the Terminal's and the editor's are `bravorun.rs`.
- **Drawing that can't hurt** (`apps/docs/src/paper.rs`). Theos's own drawing trusts its
  callers: `line_thick` asks for a raster the size of the line's box (a line to (100000,
  100000) would be 10 GB), `circle` and `triangle` walk the whole box, and their sums
  overflow past a few thousand dots, which stops an app built with overflow checks. So a
  program's paper fills shapes itself, a row at a time between where the shape starts and
  ends on that row, cut to the paper, four fine rows a row for soft edges. Drawing counts
  towards the turn's time (a few million dots, then the clock is looked at).
- **Frames.** `next_frame()` marks the picture fresh and pauses the program's side until a
  fiftieth of a second after the last frame; the editor draws the paper when it's fresh.
- **The keys are the program's while it draws** (`BravoEd::steer`): the Text Editor's `Keys`
  still sees every key (`note_key`) so Shift is right afterwards; which keys are down is
  kept by each key's own number, since a key coming up doesn't say what letter it was.
  Pointer moves with no button held reach Bravo as they do Photos (`Desktop`'s hover).
- `random(low, high)` is Bravo's own (not a sub-language's): `Host::random`, or the same
  numbers every run where the host has none (the tests).
- Tried (ARM under KVM): `Programs/picture.bravo` and `ball.bravo` in the test library;
  the list's rows are now ball 161, broken 207, forever 253, hello 299, picture 345.
- Not made then: `store`, `machine`; `from ... where ... sort by`; charts; sound; a picture
  in a window of its own, or saved as a photo. (`store`, `time` and `sound` came the same
  evening: above.)

## Bravo reaching the world: ask, store, time, sound (2026-12-14, evening)

Asked for: the first steps of "what's needed for Bravo to become a full language": programs
that reach the world, then programs as apps. This is the first. What the words are:
[language.md](language.md).

- **`ask` is Bravo's own word**, not a sub-language's (every program may want it):
  `Host::ask(question) -> Result<String, String>`. A host with nobody to answer stops the
  program with a sentence; `tools/bravotest` answers from a `.in` file beside the test (and
  from the keyboard under `bravotest run`). A `let` outside the functions can't `ask`.
- **In an app, asking is pausing.** `bravorun.rs`'s `Hand::ask` puts the question in the
  link and pauses the interpreter's side until `Runner::answer` has put an answer there
  (or the program is stopped). `Runner::next_in` says how many ticks until the program
  wants its next turn, so a program waiting for an answer in silence costs no frames at
  all, and one in `wait(60)` wakes five times a second (to hear Stop) and not a hundred.
- **`keep` and `kept` are words on files.** `keep.rs` writes a value the way it would be
  written in a program (a list's or table's items a line each) and reads words back as a
  value *of a type*: the checker has to know what `kept(...)` gives, so it takes it from
  where it's used (`let x: list of whole = kept("x") or else []`; `or else` hands its left
  side the hint) and says so in a sentence when there's nothing to take it from. Reading
  is all or nothing: a record's fields by name in any order, a missing one from the
  record's own starting value (`RecordInfo::defaults`, worked out by the interpreter),
  an unknown one passed over whatever it holds; anything else and `kept` gives nothing.
- **A host only ever sees a file's name and words.** `run.rs` turns `keep` into
  `write_file` and `kept` into `read_file` before the host is asked, and looks the name
  over itself (`kit::file_name`: no `/ \ : * ? " < > |`, no dot or space at either end, 60
  letters; `.txt` added when there's no ending), so every host refuses the same names and
  none has to remember to. The same for a note's name (`kit::pitch`).
- **The folder** is `Documents/Bravo/<program's name>` (`Runner::new(code, name)`: the
  file's name without `.bravo`; the editor learns it from `load` and `DocEditor::renamed`).
  Made at the first write, never for a read. Every call lists the folder afresh (another
  window may have changed it), which also finds the file a write replaces. `forget` is
  `recycle_in`. 4 MB a file, 500 files.
- **Sound** is made in `bravorun.rs` (`Tune`): a line of notes played one after another and
  up to eight sounds on top, a sine with a little of its second and third harmonics, each
  note faded in over 4 ms and out over 25 so they don't click. Played as owner `GAMES`
  (no right needed: the kernel lets a game be heard while its window is in front and
  nothing else plays), kept 0.12 s ahead of the speakers (`hda::write_pos - played`), not
  the 0.3 s `wanted` allows, so a `beep` on a key press is heard at once. When it can't be
  heard the line moves on by the clock, so `while sounding()` behaves the same. `turn`
  answers "still going" until the last note has played, so a tune isn't cut off by the
  program's last line.
- **`stage.rs`**: what a running program looks like in a rectangle (its words, its
  picture, the line an answer is typed on, which keys and pointer moves are its own),
  taken out of `bravoedit.rs` so that the program window to come is the same thing with a
  different frame round it.
- Not made: picking a file to read from elsewhere (a program reaches only its own folder);
  bytes; the microphone; a picture kept as a photo.

## A Bravo program as an app (2026-12-14, night)

Asked for: the second step, "let a program be an app (in the Applications menu with a
window of its own; the `state`/`window` part)". What it does: [features.md](features.md),
"Bravo and the Terminal"; the language's side: [language.md](language.md), "Apps".

- **One more app for the kernel: `App::Program`** (the docs program started with 9,
  `apps/docs/src/player.rs`): a window whose inside is a `Stage`. It's told what to run
  with the events every hosted app already has: `Open::Item(k)` (the k-th of the person's
  menu programs), or a file another app was shown (`Open::Library`/`Usb`: the Terminal's
  `launch` is `open_in("Program", file, folder)`). One window: a program started while
  another is running takes its place. (`App` is one window an app; several program
  windows at once would want that changed first.)
- **The menu's programs are a file**, the person's own `Programs.txt` (in
  `people::OWN_FILES`, so each person has theirs): a file's name to a line. Bravo's
  editor writes it (the Menu button; `Program::own_files` lets both programs reach it),
  the desktop reads it when storage appears and whenever an app writes it
  (`everyday_written`), and the Applications menu shows a third folder, `Folder::Mine`,
  when the list isn't empty: `MenuEntry::Program(k)`, named and drawn from the list
  (`entry_name`, `entry_icon`: a letter on one of eight tiles chosen by the name's sum,
  `icons::program_icon`). Typing in the menu finds them by name. The program window
  looks the file up by name in Theos storage each time (`all_files`), so a program moved
  to another folder still runs, and one renamed or deleted says so.
- **A window the size the app says**: a new call, `WINDOW_SIZE` (68). The desktop fits
  the window's inside to what's asked, about its middle, within the screen and the app's
  smallest size (`fit_window`); a window that fills the screen stays. The program window
  asks when an app first describes itself, and asks for the usual size back when a
  program that isn't an app is run after one.
- **An app's window is described, not built** (`src/bravo/ui.rs`). The description is a
  block of ordinary statements in which seven more are allowed (`column`, `row`, `label`,
  `button`, `field`, `tick`, `space`), so `if` and the loops need nothing new to make a
  window that depends on the state. The interpreter runs it into a list of `Widget`s,
  hands that to `Host::window`, and gets back an `Event`; it does what the event calls
  for and describes the window again. Nothing on the screen has state of its own that
  could fall out of step with the program's.
- **The state lives in the first places of the description's frame**, so assignment,
  `change` and `for each change` work on it with the code they already had, and the
  checker's one place for "may this be changed here?" (`place`) is where the rule lives:
  the description may not change the state, a button may, and a button may not change
  what the description named (`Kind::State`, `In::Window`/`In::Button`, `floor`).
  Functions never see the state: it isn't in their scope, and a function that names one
  of its names is told why.
- **A button knows what the description knew.** When the description comes to a button
  it copies its own places (not the state) beside the button's number
  (`Action::Press(does, kept)`); pressing puts them back before the button's block runs.
  So the `i` of a loop that made ten buttons is each button's own. The blocks themselves
  are hoisted into `App::does` by the checker, so the interpreter holds only a number.
- **In an app**, the stage lays the widgets out (`lay`: columns stack; rows give each
  thing the width it likes, hand what's over to the lines to type on and take what's
  short from them and the labels), draws them, and turns a press or a key into the
  event. The line being typed on keeps its own letters and caret and tells the app at
  every letter (the app's state then says the same, so the next description changes
  nothing); when a button empties the state's text, the description says so and the line
  follows. An app opened from the menu has the whole window (no strip along the bottom
  until it's closed or stopped), and Esc is just a key to it; in the editor's pane Esc
  closes it.
- `tools/bravotest` writes each description down as an indented list and takes what's
  done from the test's `.in` file (`press Add one`, `type Add: Milk`, `tick ...`,
  `press Remove #2`), so apps are tested without a screen like everything else.
- Tried (ARM under KVM): `tally` and `shopping` from the test library, by `launch` and by
  the editor's Run; a program put in the menu with the Menu button and started from My
  programs; a program with a mistake, and one that draws, in the program window.
- Not made: several windows; pictures or a canvas in a window; a way to choose a
  program's icon; programs on USB drives in the menu; a program window per program.

## Bigger Bravo programs, and the guide in Theos (2026-12-14, late)

Asked for: the third step ("room for bigger programs"), and then "good documentation for
developers conveniently in the OS and current status/future to do in the project and
GitHub". The language's side: [language.md](language.md); the guide:
[bravo-guide.md](bravo-guide.md); the status page: [STATUS.md](../STATUS.md).

- **Questions asked of lists** are one expression (`ExprKind::From`, `code::Query`):
  `from x in list where ... sort by ... select ...`. The name is explicit (`from m in
  members`, as `for each m in members`), so it works on lists of anything and nothing in
  the question is ambiguous between a field and a variable. Each item sits in a place of
  the function's frame while it's looked at, which is why a `let` outside the functions
  can't ask one. The sort is stable. `from` stays a name unless a name and `in` follow.
- **`any T`** is the checker's alone (`Type::Var`): the interpreter's values say what they
  are, so a function with `any` types is carried out like any other. A call learns each
  `any` type from what's handed over (`learn`), puts it in (`put_in`: a maybe of a maybe
  is one maybe), and then everything handed over must fit. The first thing that says
  what a type is settles it. Inside the function such a value can be moved, kept in lists
  and tables, shown and compared; nothing else.
- **Several files** are joined before the checker sees them (`compile_with`): a used
  file's items are added to the program's (its `main` left behind, an app turned down),
  each file once however often it's asked for. Which file a line is in rides in the high
  bits of the line's number (`LINE_BITS`), so nothing that carries a line had to change;
  `Problem` and `Stopped` get the file's name apart again on the way out. A `use
  graphics` is its own file's (`Checker::file_uses`, `enter`), or a file that draws would
  take `circle` away from every file that uses it. Whoever runs the program finds the
  files: `tools/bravotest` in `tests/used`, the Terminal and the program window in the
  program's folder, the editor in the folder its own file is found in (by name; a
  program not saved yet, anywhere in Theos storage).
- **The interpreter's stack, again.** Adding the question's arm to `eval` grew the frames
  of `exec` and `call` by a sixth (the optimiser chose differently what to put inside
  what), and a `Stopped` with a file's name in it made every `Result` on the way bigger:
  the deepest test went from 478 to 878 KiB of the 1 MiB it runs on. Two changes put it
  back to 486: a stop is boxed (`Halt::Stop(Box<Stopped>)`: stops are rare, and every
  step carried room for one), and the statements that need the most room to carry out
  (`other`: assignment into places, `when`, `try ... else`, the two rarer loops, `show`,
  `fail`) have a frame of their own, so the one every nested block adds to stays small.
  `objdump -d` on `tools/bravotest`'s binary shows each function's frame (`sub sp, sp`).
  On Theos the Terminal's `selftest` now measures 1,491 KiB at the deepest on ARM and
  1,611 KiB on a PC, of the interpreter's 12 MiB (they were 1,973 and 2,150).
- **The guide** is one Markdown file, `docs/bravo-guide.md`, built into the docs program
  (`include_str!`) and shown by `apps/docs/src/bravoguide.rs` in the editor's pane:
  headings, paragraphs, lists and programs are all of Markdown it uses. `bravotest` checks
  that every program fenced with ```` ```bravo ```` passes the checker and is in the
  standard form, and that every one of Theos's own functions and every sub-language's
  word is in it. F1 looks up the word the caret is on (`TextEd::word_at_caret`,
  `Guide::look_up`: a word's own line in the lists of every word, or the part of the
  guide a word like `while` belongs to).
- **STATUS.md** at the top of the project is the one page that says where things stand
  and what's next; it's to be brought up to date with each piece of work, like the
  feature list.
- Not made: a place for files many programs share; `sort by` backwards; `any` types that
  can be compared or added (a way to say "any type that can be put in order"); searching
  the guide; the guide for the Terminal.

## Bravo as instructions, and tasks (2026-12-15, later)

Asked for: "work on what you've recommended three first under the order you'd take" (the
program as instructions with tasks on it; then values across cores and pure work shared
out; then machine code from the instructions). This is the first of the three. What the
words mean is in [language.md](language.md) ("Several things at once", "How it's built").

- **`src/bravo/lower.rs`** runs at the end of `compile`: each function's checked tree
  becomes a `code::Chunk` (`ops: Vec<Ins>`, a line for each, the trees and places-to-put
  the instructions name, how many places its frame has and how many of those are the
  function's own names). The trees are used up (`Function::body` is left empty). An app
  gets three kinds of chunk that share one frame: `App::start` (the state), `App::draw`
  (the window's description, which ends by giving the title) and one for each button.
- **What stays a tree, and the order things happen in.** `busy(e)`: does working `e` out
  call a program function, wait (`ask`, a sub-language word marked `kit::Waits`), or
  `try`? If not, it's `Ins::Eval(tree, place)`. If so, the busy parts are worked out by
  instructions into working places, and the tree is made over to read those
  (`Expr::Take(place)`, which empties the place as it reads). Whatever is written before
  a busy part and isn't written out in full is worked out before it too (`leaves`,
  `args`): `[random(1, 6), roll()]` must throw the first die first. A local that
  something later hands over to be changed is copied first (`changes`).
- **Working places are emptied by reading.** A list left lying in a working place would
  stay shared, and the next change to the list would copy it. So instructions *take* from
  working places and copy from the function's names (`grab!` in `run.rs`); the ones with
  a comparison in them read without taking, and are only made for values that take no
  room (`plain`, `comparable`).
- **`run.rs`**: `Machine::run_task` is the loop. `Frame { chunk, pc, base, dst }`; a call
  moves its arguments from the caller's working places to the new frame's first places. A
  `change` argument: `Ins::Open` finds the place when its turn among the arguments comes
  (`Task::found`), the call takes what's there (`hand_over`) and notes that it's out
  (`Out`), and returning, or a failure on its way up, puts it back. `for each change` uses
  the same note for the item it's on. `try`: `Ins::Try` pushes a `Handler` (how many
  frames, how many things out, how many places found); `Ins::Fail` pops one and unwinds
  to it (`caught`), or, with none, the program has failed.
- **Tasks.** `Task` is a stack, frames, handlers and outs of its own. The running one's
  stack is `Machine::stack` (so `eval` and the rest are as they were); `next_task` swaps.
  `drive` gives turns in order. `Ins::Start` makes a task for a function (its arguments
  moved in, its answer's place in the starter's stack noted); `Ins::Join` puts the
  starter down until its tasks are done. A word that waits, with others going, asks the
  host without waiting (`Host::kit_soon`, `ask_soon`: `Ok(None)` is "not yet", and the
  instruction is tried again on the task's next turn); when a whole round gets nowhere,
  `Host::idle` waits for something to happen. Alone (`Machine::awake` is 1), the same
  words simply wait as before, so a program without `together` is untouched. A host that
  knows nothing of tasks still works: its waits block, one after another.
- **The hosts.** `apps/docs/src/bravorun.rs`: each waiting task's time (`waits`), who
  waits for the frame (`frame_waits`; the picture is marked fresh in `idle`, when everyone
  has drawn), who's asking (`asker`; a second asker waits its turn). `next_in` no longer
  says "wait for the person" while other tasks have a time to wait for. The interpreter's
  side stack went from 12 MiB to 2: calls aren't on it now. `tools/bravotest`: a pretend
  clock in millionths of a second (`idle` moves it to the next thing waited for), so what
  tasks do comes out in the order the clock gives and is the same every run.
- **Measured** (Pi 4, `bravotest bench`, tree against instructions in the same hour):
  fib 154 → 131 ms, primes 277 → 170, balls 190 → 127, words 446 → 430. The interpreter's
  own stack, 10,000 calls deep: 3 KiB (it was about 490 KiB a few hundred deep).
- **What's next on this** (the other two of the three): values that can be handed from
  core to core and work that only works values out shared over the cores; then machine
  code from `Ins`. For the second the frame's places want to be told apart (those that
  only ever hold a whole number, a number or a truth, and the rest), so that machine code
  can write to one without first asking what was there.

## Bravo on every core (2026-12-15, night)

The second of the three: "values that can cross cores, then work that only works values
out shared out automatically". What a program's writer sees is in
[language.md](language.md) ("Work on every core", "Values and cores").

- **`src/bravo/share.rs`: `Counted<T>`** takes `Rc`'s place for every text, list, table,
  record and case (and the texts written in a program). Its count is an `AtomicUsize`
  whose top bit says "other cores may see this". Unmarked, cloning and dropping are a
  plain load and store; marked, `fetch_add`/`fetch_sub`. `Counted::show` marks; the
  interpreter's rule is that whatever another core can reach is marked, with all that's
  in it, before that core starts (`cores::show`, which stops at what's already marked: a
  marked value's insides are always marked, because changing a value in place goes
  through `make_mut` on every value on the way to it, and `make_mut` unmarks). This is
  the only `unsafe` in `src/bravo` (the pointer itself, and `Places`: a row of cells each
  written by one core). Tried first: `Arc` everywhere, 6% to 32% slower on one core;
  with the rare paths out of line (`let_go`), `Counted` measures the same as `Rc` did.
- **`pure.rs`** reads purity off the checked trees before `lower.rs` uses them up: a
  function is impure if it has a `change` parameter, shows, starts tasks, asks, takes a
  number at random, uses a sub-language word not marked `pure` in `kit.rs`, reads what's
  kept, or calls one that is (round and round until nothing changes). `fail` and `try`
  are allowed: a failure nobody catches on a core is "something went wrong", below.
- **A question that can be shared** (`pure::question`: its parts pure, and nothing of the
  function's changed in them) is lowered twice. Its *own instructions* are a chunk of
  their own (`code::Share::chunk`, after all the others): run with an item in its place
  they give true if it's kept, and leave what it's sorted by and what's made of it in the
  two places after the function's names. They use the function's own frame layout, so
  what they read of the function is where it always is (`Share::reads`). In the function
  itself: the list into a place, `Ins::Shared`, then the question the ordinary way
  (reading the list from that place). `Shared` either does the whole thing on the cores
  and jumps past, or falls through.
- **`cores.rs`.** `share_question`: `crate::math::par::run(threads, &work)` (the runner
  Theos's apps already have; `tools/bravotest` gives it threads). Each core makes a
  `Machine` with a host that has nothing (`Quiet`), takes the next run of items
  (`next.fetch_add(take)`: four at first, then about a sixteenth of a round's worth by
  how many steps an item took), runs the chunk for each, and puts what it found in its
  place. A round is about 200,000 steps; between rounds this core asks the real host for
  room and whether to carry on. `share_tasks` (at `Ins::Join`): the tasks just started,
  if all are pure functions not yet begun, are each carried on by a core's machine
  (`carry_on`), a round at a time; a machine told to pause (`Halt::Pause`, only from
  `Machine::round`, at a loop's round or a call) puts its task down (`put_down`) for
  another to pick up. 3,000 steps of each are done here first, so quick ones never wake
  a core.
- **When anything goes wrong on a core** (a stop, memory, more than forty rounds in one
  item, anything said to the host) the cores' work is dropped and the ordinary way is
  taken: the question's instructions that follow `Shared`, or the tasks put back in the
  row as they were when started. The ordinary way then says what's wrong, about the
  first item, with the line. Nothing about sharing has a sentence of its own.
- **Is it worth it?** `pure::weight` (how much is written in the question's parts; a call
  counts sixty) times the items must pass 150,000, and there must be thirty-two items.
  Set by measuring on the Pi, where waking three threads costs about 0.15 ms.
- **Pitfall met:** counting steps for the cores in every loop round (`worked += 1`, and a
  compare for pausing) made everything 5% to 10% slower on one core. It's all in the
  path taken every thousand steps now (`Machine::asked`).
- **Measured** (Pi 4, `bravotest cores`): question 222 ms on four cores, 846 on one;
  tasks 286 and 1,019; the light question 203 and 268 (most of that program is making the
  list, which isn't shared).

## Machine code from Bravo's instructions (2026-12-15, last)

The third of the three. What it is and what it isn't: [language.md](language.md),
"Machine code" under "How it's built", and "How fast".

- **The shape: a trampoline.** `native::make` writes one stretch of machine code for all
  of a program's chunks. For each instruction there's a label; an instruction that has
  machine code (`Maker::one` returns true) is its code, one that hasn't is "back to the
  interpreter at this instruction" (`Asm::leave(pc)`). So every jump is between labels,
  and falling into an instruction without machine code leaves by itself. Anything that
  can't simply be done jumps to a second label for its instruction (`Maker::out`) that
  leaves at that same instruction, which the interpreter then carries out whole. The
  interpreter side is one instruction, `Ins::Native(offset)`, standing in a copy of the
  chunk's instructions (`Chunk::fast`) wherever two or more in a row have machine code
  and the interpreter can arrive (the first of a run, or a jump's target). After machine
  code comes back, the instruction it named is taken from the instructions themselves
  (`ops`), not the copy, so a way in can't be re-entered for the instruction it gave up on.
- **Nothing is called from machine code.** It reads and writes the frame (x0 / rdi) and
  the items of lists and records, and returns. Rounds of loops are counted down in
  `native::Ctx::left` (given as the rounds left before the host is next asked); at nothing
  it leaves at the loop's instruction, and the interpreter does the asking.
- **What kind of value is where** (`native::follow`): a forward pass over the
  instructions, a row of `Holds` (nothing, whole, number, truth, "one of those", other)
  for each instruction and working place, joined where ways meet. Named places are by
  type (`Chunk::kinds`, from `Function::types`, which the checker now records as it
  declares). What a field or an item read gives is by type too (`Chunk::reads`). First
  tried with one kind for each place for the whole function: the working places are
  reused for different kinds from statement to statement, so almost nothing qualified
  (only the sieve got quicker). Following them instruction by instruction is what made
  records and lists work. **It has to list every instruction that writes a place**: the
  match in `follow` has no catch-all for that reason; a new instruction that writes must
  be added there. A place wrongly said to hold a number would be read as one.
- **A question's own instructions** (`cores.rs`) run many times in one frame; the working
  places are emptied before each item now, so `follow` may take them as empty at the top.
- **Layout.** `Value` is `repr(u8)`, `Items` `repr(transparent)`, `share::Inner`
  `repr(C)`; `native::layout` then checks all of it on values made for the purpose and
  finds which of a `Vec`'s three words are its pointer and its length (not something Rust
  promises). Anything unexpected: no machine code.
- **The assemblers** (`arm64.rs`, `x64.rs`) implement `native::Asm`: about thirty pieces
  (load and store a place, sums that jump on overflow, divide rounding down, compare and
  jump, numbers' sums and comparisons with "not a number" going the right way, a round).
  Both build on any computer; which one `make` uses is by the processor it's built for.
- **Runnable memory on Theos:** `call::CODE` (the seventieth call): the app hands the
  bytes over, the kernel copies them into new memory of the app's mapped to run and not
  to write (`Memory::code`, at `layout::CODE`, 32 MiB in all, never given back while the
  app runs), and tells the processor (`arch::code_written`). Machine code is made in
  `bravorun::Runner::with`, when a program is about to run, not when it's only checked
  (the editor checks at every pause in typing). After some thousands of runs in one
  sitting an app has used its 32 MiB and programs run without machine code.
- **Checked:** `tools/bravotest` makes machine code for every program it runs and holds
  each test program against the interpreter alone; `tests/run/native_*.bravo` are aimed at
  it (and at each way it hands back: too big, no such item, divided by nothing). The
  Terminal's `selftest` runs the same four with and without machine code on the computer
  it's on and writes the verdicts to the log (`bravo selftest: ok ...`): that's how the
  PC's assembler was tried, in the test machine, since this computer can't run it.
- **Pitfall met:** `follow` went round for ever on a function with no working places
  (nothing "changed", so it couldn't tell it had been there): `come`.
- **A fault that got out (in edea33b, put right the same day):** going into machine code,
  the interpreter gave it "the rounds left before the host is asked, or one if there are
  none". A loop whose every round goes into machine code and comes out again (its body
  has an instruction machine code doesn't do) then always had that one round, so the
  count never passed through the interpreter's own asking, and the host was never asked:
  the program couldn't be stopped and its window stopped answering. None left now means
  none: machine code comes straight back at its round, and the interpreter counts it and
  asks. Found by `bravotest`'s damaged programs (one of them was such a loop with its
  `leave` moved away); `never ending: a loop that's partly machine code stops when the
  host says so` is the check for it, and `spin.bravo` in the test library tries it with
  Esc. A loop that's all machine code, which the first checks had, was never affected.
- **Measured** (Pi 4, `bravotest bench`, with machine code against without): sieve 78 ms
  and 163, balls 57 and 137, fib 126 and 128, words 433 and 433. In Theos on the Pi's
  image: counting primes below 92,000, 59 ms (742 the day before).

## More in an app's window (2026-12-15, after the three)

Asked for: "work on the next few Bravo steps to complete app capability". What an app's
writer sees: [language.md](language.md), "Apps", and the guide's example.

- **Five more things in a window's description**, all words that are only words in a
  window (`parse.rs`: `WIDGETS`): `pick words into name`, `every N seconds does ... end`,
  `canvas W by H ... [pressed x, y does ...] end`, `menu "Name"` with `item "Words" does
  ... end`, `dialog "Title" ... end`. In the checker, everything with a `does` goes
  through `Checker::does` (as a button always did: it may change the state, and sees what
  the description had named so far). A canvas's drawing is part of the description, so
  it may not change anything; `pressed`'s two names are two places in a row
  (`Checker::pressed_at`).
- **Instructions:** `Ins::Every`, `Pick`, `CanvasOpen`/`CanvasClose`, `DialogClose`,
  `MenuClose` (a dialog and a menu open as a column does, with `ColumnOpen`; a menu's
  items are `Ins::Button`). `lower::Scope::Open(Ins)` remembers what closes each, so a
  `return` on the way closes it.
- **`ui.rs`:** `Widget::{Pick, Every, Canvas, Dialog, Menu}`, `Event::{Picked, PressedAt,
  Tick}`. `Host::canvas` / `canvas_done`: between them the program's drawing words go on
  the canvas. In `bravorun.rs` that's done by putting the program's own paper aside
  (`Link::aside`) and a new one in its place, so every drawing word, and a game's
  `draw()`, works on a canvas with no code of its own. The pictures go to the stage with
  the window (`Window::pictures`).
- **By the clock:** `Hand::window` keeps when each `every` is next due (`Link::clocks`, by
  the order they come in the description; a new one starts from now) and answers
  `Event::Tick` when one is; `Runner::next_in` no longer says "wait for the person" while
  there's one.
- **`stage.rs`:** `placed` (a clock, a menu and a dialog take no room where they're
  written), `menus` and `bar` (the names along the top), `let_down` (the open one),
  `laid_dialog`, `draw_thing` (one thing drawn, used for the window and for a dialog's
  inside), `usable_now` (with a dialog up, only what's in it). The wheel moves a long
  list's words when the pointer is over it (`picks`, noted as they're drawn). With no line
  being typed on, an app's window is told which keys are down, as a program that draws
  is, so `key("left")` works in what a clock does.
- **`tools/bravotest`:** `.in` lines `choose N`, `at X Y`, `wait S` (the pretend clock:
  whatever comes round in the time is done, soonest first); a canvas is written as its
  drawing words between `[canvas N: W by H]` and `[canvas done]`.
- **Tried** in the test machine as a Pi and as a PC with `dots.bravo` (the guide's
  example): pick at (375,291), canvas pressed, menu "Picture" at (369,220), its items at
  (367,255) and (380,287), the dialog's field (565,390) and Done (435,432), in a window
  launched from the Terminal at 1024x768.

## The rest of what an app needs: more windows, a box to write in, sliders, pictures, the pointer held (2026-12-15, night)

Asked for: the five in order, of which this is the first ("Finish what an app needs").
What an app's writer sees: [language.md](language.md), "Apps" and `graphics`; the guide's
Sketch example.

- **In the language** (`src/bravo`): `field ... lines N` (`Widget::Field` has how many
  lines; `Ins::TypeOn` a third number), `slider words from a to b into name`
  (`Widget::Slider`, `Ins::Slider`: the least and most in two places side by side, the
  state's place with its top bit for a whole number's; `Event::Slid`, `Action::Slide`
  keeps what's answered between the two), a canvas's `dragged` and `released` after
  `pressed` (`ui::Held`: three numbers to answer with, each its own `Action::PressAt`;
  `Ins::CanvasHeld` just before `CanvasClose`), `window "Title" when truth` for an app's
  other windows (the checker hangs each on the end of the first window's description as
  an `if` round a `Stmt::Window`; `Ins::WindowClose` makes a `Widget::Window` with which
  window it is, from 1, so whoever shows it knows it from one description to the next;
  `Event::Shut` makes the truth false), and `graphics`' `picture`, `picture_sized`,
  `picture_wide`, `picture_tall`. A new instruction that reads places is in
  `native::follow`'s match, as ever.
- **Shown by the stage** (`apps/docs/src/stage.rs`): a box of several lines is laid out by
  `wrapped` (lines broken at spaces by letters' widths, which are remembered) with
  `page_top` kept so the caret is in sight; `Sliding` and `Holding` are a knob and a
  canvas the pointer went down on. What's done to a window now goes through `send`: a
  line of things the app hasn't been told yet (`todo`), told one at a time as it comes
  back to its window (`pass`), where a knob slid or the pointer moved again takes the
  place of the last such, and a press or a letting go never does. (Before, something
  done while the app was busy was let go.) Typing still settles first (`settle`), so a
  letter can't land on a line the app has since emptied.
- **Pictures** (`bravorun.rs`, `Hand::picture`): by name, in the program's own folder
  first, then anywhere in Theos storage; read and made into dots once a run
  (`Link::pictures`), limits in `PICTURE_*`. `Paper::picture` draws one at any size, only
  the part on the paper, averaging up to 4 by 4 places for one made much smaller.
- **Several programs at once.** The desktop knows a window by its app (`App`), one window
  an app, and that stays: there are now six program windows (`App::Program` to
  `Program6`, `apps::PROGRAMS`), each with its own `Hosted` for the docs program's
  "Program". `Desktop::free_program` finds one nothing is running in; the menu and the
  Terminal's `launch` open a program there (`app_to_open`).
- **An app's other windows** are those same six. `call::LEAF` (70; `appabi::leaf`): the app
  asks for window 1 to 7 with a title and a size, and hands over its picture. In the
  kernel each is a `Link` of its own with nothing running for it (`Link::leaf_of`): the
  desktop gives it to a free program window (`Turn::leaves`, `Hosted::adopt`), which then
  draws that link's picture and posts what happens there as it would to any app;
  `Link::post` passes it on to the app whose window it is, with the window's number in
  the next byte up of the event's kind. So everything the desktop does with a window
  (moving, sizing, the dock, focus, closing) works for these with no code of its own.
  Closing one tells the app (`event::CLOSE` with its number) and it's gone; the app
  ending closes them all (`Link::close_leaves`). In the app kit: `theos_app::leaf` and
  `App::leaf`. The stage keeps what it knows about each window apart (`Pane`, changed
  places with the one being seen to by `Stage::with`) and asks Theos for the windows the
  app describes (`see_to_leaves`), so Bravo's editor shows them too.
- **`tools/bravotest`:** `.in` lines `slide Label: 5.5`, `drag X Y`, `release X Y`, `shut
  Title`, and `\n` in what's typed into a box of several lines; every picture is 64 by
  48 there but one whose name begins "missing". Tests `run/app_parts`,
  `reject/app_parts`, `format/app_parts` (416 checks then).
- **Tried** in the test machine as a Pi (KVM) with `sketch.bravo` from the Terminal at
  1024x768 (`cd Programs`, `launch sketch`): drawing with the button held on the canvas
  (275-795 x 198-438), the Pen slider (322-482, y 171), Enter and typing in the Notes
  box (600,560), Help (771,169) opening a second window with its own title bar, its
  Thanks button (473,430), its close button (698,325), closing the first window with it
  open, and `launch tally` then `launch dots` side by side.
- **Not done:** a window that isn't the desktop's own kind (no title bar, always on top),
  a picture as a thing in a window by itself, programs on a USB drive finding their
  pictures beside them, and more than six program windows.

## A Bravo program a line at a time (2026-12-15, late)

Second of the five Bravo items in STATUS.md. What it is for the person:
[features.md](features.md), "A line at a time"; how it's built: [language.md](language.md),
"How it's built".

- **Where it is.** `src/bravo/step.rs` (`Stepper`, `lines`, `holds_at`); `Ins::Line` and
  `code::Name` in `code.rs`, put there by `lower.rs` and `check.rs` only for a program made
  with `compile_for(.., true)`; `Host::line` and `Line` in `run.rs`. In the docs app:
  `bravorun.rs` (`Hand::line` waits on the side stack; `Runner::step`, `go`, `stop_soon`,
  `set_marks`, `with_halt`), `stage.rs` (the same handed on, `Turn::halted`),
  `bravoedit.rs` (buttons, marks, the stopped line), `bravoseen.rs` (the panel), and
  `textedit.rs` (the margin's dots, the band, F9 to F11).
- **Decisions.** A program is made for stepping only when it's stepped or has a marked
  line, so Run costs nothing it didn't. Such a program gets no machine code and shares
  nothing out, enforced in `run` and `native::make` and not left to hosts. The host
  decides what stopping is; `Stepper` decides whether. A mark is a line of the program's
  own file; one beside a line where nothing's done slides to the next where something is
  (`holds_at`), as soon as the text has been checked and found right. Marks follow their
  lines through edits by the words on them: looked for near where they were when the
  number of lines has changed, left where they stand when it hasn't.
- **Not done.** Changing a value while stopped; stopping on a condition; marks in a file
  the program uses (stepping into one works, and says the file and line, but its text
  isn't shown); opening a list or record up (a value is one row of up to 200 letters); the
  loop's own name at a loop's top line (it shows from the next line on); stepping from the
  Terminal or in a program opened from the menu. The text can be changed while the
  program is stopped; the lines are then the old ones, and the pane says so.
- **Tests.** `tools/bravotest`: 509 checks (9 programs in `tests/step`, each `.bravo` with
  `.steps` and what must be seen in `.stepped`; every `tests/run` program also made for
  stepping and looked at line by line; where a mark holds). `bravotest bench`: the
  "stepped" column (Raspberry Pi 4: balls 60.5 ms plain, 198.5 stepped; fib 128.5, 178.7;
  primes 78.2, 280.0; words 426.8, 475.1).
- **In the test machine** (`~/.cache/theos-test/tools/termtest.sh TAG bravo ...`, 1024x768,
  both kinds of computer). The library's `asteps.bravo` (the program in the guide's
  manner: `twice`, `total`, `main`), `a2tally` (an app), `a3forever`, `a4greet` (asks),
  `a5ball` (draws). Rows of the list at y = 161 + 46k. A line's margin is at x = 14, and
  line n at y = 110 + 24(n - 1) while the text hasn't scrolled. Step (353,64) while
  stepping, (326,64) before. With a program stopped, the panel's calls are at x = 655,
  y = 460 + 20k. Seen there: F10 and F11 into `twice` three calls deep, Shift+F11 back
  out, F5 to the end; a mark by click and by F9, one moved off an empty line with its
  sentence; a mark following its line when a line is put in above; Run to a mark three
  times round a loop; an app stopped in a button's lines when the button is pressed; a
  program that never ends stopped by Step at 9.5 million rounds; one that asks, answered
  and stopped at the next line; one that draws stopped by F10 while the keys were its
  own; the Terminal's `selftest` (the deepest still 3 KiB of the interpreter's stack).
- **Found on the way: Enter after a click.** In the Text Editor and Bravo, Enter pressed
  straight after a click started no new line. A click leaves the place a selection would
  start from; Enter put in the new line, and then the line's indent, which took the new
  line for a selection and replaced it. `insert_str` now leaves nothing selected. (Paste
  after a click also left the pasted words looking selected, for the same reason.)
- **The toolbar.** Fifteen buttons didn't fit 1024 dots; `button_rects` now narrows each
  a little, then the gaps, when they wouldn't all fit (any editor built on the Text
  Editor's).

## Calls, and counted values, in machine code (2026-12-15, last of the day)

Third of the five Bravo items in STATUS.md, its first part. How it works and what was
measured: [language.md](language.md), "Calls" and "Texts, lists, tables and records in
machine code" under "How it's built", and "How fast".

- **Still nothing is called from machine code but machine code.** A call is a jump: the
  callee's frame is written after the caller's in the stack's spare room, a note goes in
  `Ctx::calls` (`native::Called`, 32 bytes: where to come back to, the caller's frame, the
  chunk and the caller's next instruction, the answer's place), and `Ctx::made` counts the
  notes. A function gives back by reading its note and jumping to the address in it. The
  processor's own stack isn't used, so going back to the interpreter from any depth is
  still one `ret`.
- **The interpreter's side** (`run.rs`, at `Ins::Native`): before going in it lends 256
  notes, makes sure of 512 spare places at the stack's end, and gives `Ctx::room` (how
  many calls may still be inside each other, never more than the notes) and `Ctx::limit`
  (where frames may not reach past). When machine code comes back with `made` above
  nothing, each note becomes a `Frame` (the caller's instruction put in the frame before
  it), the stack's length is set to cover them (`set_len`: machine code wrote every
  place), and the loop starts again on the innermost with `plain` set, so the instruction
  handed back is carried out from `ops` and can't be a way back in.
- **A frame machine code made has only ever been in machine code** until the interpreter
  is told of it. That's why giving back from one needs no thought for what the
  interpreter keeps by frame (things out of their places, `try`s): none can exist for it.
  A frame the interpreter knows of (`made` is nothing) is the interpreter's to give back
  from: machine code goes back at the `Return`.
- **`Kind::Counted`** (`code.rs`; `lower.rs`'s `kind_of`): a name whose type is a text,
  list, table or record (or `maybe` one) holds one of those or nothing, and all four keep
  their count at the same place (`native::layout` now looks at a text and a table too,
  and finds the byte that says "nothing"). `Holds::Counted` follows working places the
  same way; where it meets anything else but empty it's `Other`. `Maker::hold` (one more),
  `let_go` (one fewer, and the place marked empty at once, so that going back to the
  interpreter afterwards finds nothing to let go of twice), `fetch` (an item or field
  read). Both leave to the interpreter when the count is marked for other cores (its top
  bit, so "less than" catches it), and `let_go` when it's the last holder.
- **Order inside a piece matters now.** Anything that can go back to the interpreter at
  the same instruction has to come before anything that can't be done twice, or leave
  things so that doing the instruction again is right. `give_back` asks its questions
  first, then lets go (each place emptied as it goes), then reads its note again.
- **A call's answer has the kind its function's type says** (`Chunk::gives`, from
  `Function::returns`), whoever carried the call out; `follow` uses it, so a sum after a
  call stays machine code.
- **Ways in** (`Chunk::fast`): also at a call standing alone, and at the instruction after
  a call (where the interpreter arrives when it was the one to give back); never at a
  `Return`.
- **The assemblers** have eight more pieces each (`ctx_load`, `ctx_store`, `frame_plus`,
  `set_frame`, `address`, `jump_to`, `store_kind_at`, `load_byte_at`) and `sound`: ARM's
  short jumps reach a million bytes, and a program whose machine code would need more
  now gets none, where before it would have been made wrong. (Never seen; found by
  reading.)
- **Checked.** `tools/bravotest`, 604 checks then: `native_calls` (deeper than the notes and
  the spare room, functions calling each other in turn, answers nobody takes, loops of
  calls longer than a turn) and `native_held` (texts, lists and records handed over, kept
  by the caller or made for the call and gone after it); every run program must leave
  nothing held when it's over, with machine code and without (a count gone wrong shows
  there); the whole run again with the C library's guards on (`MALLOC_CHECK_=3
  MALLOC_PERTURB_=165`: memory given back twice stops it, memory used after it's given
  back is overwritten) passed too. In Theos, the Terminal's `selftest` runs both new
  programs with machine code and without, on the Pi's image and the PC's: all six "the
  same as the interpreter alone shows" on both, which is the only trial the PC's
  assembler gets here. On the PC under the test machine `selftest` needs more than the
  four minutes a first try gave it (the memory check before those lines is slow there):
  `termtest.sh TAG terminal --x86 wait:6000 type:selftest key:ret wait:420000`.
- **Measured** (Pi 4, `bravotest bench`): fib 19.8 ms with machine code, 132 without (126
  with, that morning); three functions called 300,000 times each 47 and 394; sieve 81 and
  175; balls 65 and 145; words 449 and 440. A profile of words (`perf`): the interpreter
  itself about a fifth, the rest tables, memory and the texts' own work; so nothing was
  made for those.
- **Left.** `for each change`; a counted value written into a list or a record (`Put`,
  `SetItem`, `SetField`, `Push`: what was there has to be let go of at an address, not a
  place of the frame); texts compared (needs a text's own layout looked at, and a loop);
  values kept in registers from one instruction to the next.

## The Calculator in Bravo, and what Bravo needed for it (2026-12-16)

First of the six under "Theos on its own feet" in STATUS.md. The Calculator people use is
now a Bravo program, and the Rust one is deleted.

- **Where things are.** `apps/bravo/calculator.bravo` is the app. `apps/docs/src/player.rs`
  has its text (`BUILT`: name and `include_str!`), and the desktop starts the docs program
  for it with the number `BUILT_FROM` (10) and on (`src/desktop.rs`, `hosted_apps`;
  `user::programs::CALCULATOR` is `doc("Calculator", ..)`). The player's stage has
  `own_window` set: the whole window is the app's, however big, and Esc is the app's.
  To add another: its `.bravo` file in `apps/bravo`, a line in `BUILT`, a `Program` and a
  line in `hosted_apps` with the next number, and a script in
  `tools/bravotest/tests/apps`.
- **How the app is written.** Everything it remembers is one record (`Sum`), and every
  button is a function from a sum to the sum afterwards (`pressed_on`), so nothing but
  the window's three `does` touches the state: `sum = pressed_on(sum, button)`. Drawing is
  a function called from the canvas; where a button is on a paper of a given size is a
  function both the drawing and the press use (`button_place`). That shape is worth
  keeping for the next apps: it's what made the whole thing testable off Theos.
- **New in the language** (`src/bravo`): `typed key does` (`StmtKind::Typed`,
  `Ins::Typed`, `Widget::Keys`, `Event::Key`, `Action::Key`: the key's name goes into a
  place as a press's two numbers do); `canvas fills` (`Held::fills`, `Host::canvas_room`,
  `Event::Sized`, which does nothing but have the window described again); `copy` and
  `copied` (`Builtin::Copy`, `Copied`; `Host::copy`, `copied`); in `graphics`:
  `round_box`, `written_wide`, `bold`, `room_wide`, `room_tall`.
- **In the docs app.** `stage.rs`: `laid` gives a filling canvas the whole inside when
  it's the only thing placed, else the width and what height the others leave; the room is
  noted as it's drawn (`Stage::room`) and `tick` tells the runner (`Runner::set_room`),
  which answers whether it changed, and then `Event::Sized` goes to the app. For one frame
  after a resize the old picture is shown dot for dot. Keys: `on_key` sends `Event::Key`
  when what can be used now has a `Widget::Keys` and no line to type on has the caret.
  `paper.rs`: `round_box` (by rows, as the other shapes), `bold`, `written_wide`.
- **Tests.** `tools/bravotest`: the apps check (above all, `tests/apps/calculator.in`: 79
  things done, sums against what they should come to, the history, copy and paste, the
  window made big); `run/app_keys`, `reject/app_keys`, `format/app_keys` for the language
  parts. In the test machine (`termtest.sh TAG calculator ...`, 1024x768, both kinds of
  computer): the window is at 332..692 by 130..610; "7" (383,409), "+" (641,516), "="
  (598,568), the root sign (383,300); maximise (634,111), after which the history's first
  sum is at about (850,120). `key:shift+equal` types +, `key:shift+8` types *.
- **Measured.** Reading, checking and making machine code for the Calculator's 833 lines:
  about a hundredth of a second (Raspberry Pi 4, the test tool: 16 ms for the whole run
  against 6 for a ten-line program). The Rust program was 211 KB on a PC and 264 KB on
  ARM; the text is 24 KB.
- **Not as it was.** Esc on a clear Calculator closed it; now it only clears (an app
  can't close itself yet). The Rust Calculator drew at the screen's own scale at Large
  and Extra large text; a Bravo canvas was drawn in the window's own dots and scaled with
  the window, until later the same day ("Sharp at the larger sizes", in these notes).

## The Game Studio, in Bravo (2026-12-16, later)

Second of the six under "Theos on its own feet". What it does: [features.md](features.md),
"Game Studio"; where it stands against the plan: [games.md](games.md).

- **Where things are.** `apps/bravo/studio.bravo` is the app; it's the second line of
  `BUILT` in `apps/docs/src/player.rs`, started with the number 11. `App::GameStudio` is
  the last of `apps::ALL` (new apps go at the end: an app's place there is its number);
  its name, words and size in `apps.rs`, its picture in `icons.rs`, its program
  (`user::programs::GAME_STUDIO`) and its place in the menu (More) in `desktop.rs`.
- **How it's written.** The level is the `game` world itself, not a copy: the studio
  changes the world with the same words a game uses. The chosen thing's panel is the
  state (`kind`, `wide`, `turned`...): choosing a thing reads the thing into the state, and
  every description makes the thing what the state says (`rename`, `resize`, `turn`...).
  That costs a dozen calls a description and saves every "apply" button. Play keeps
  `scene()` in the state and Stop loads it back. The view is the studio's own
  (`look_at(look_x, look_y)`), so a place on the canvas is a place in the world by a sum.
- **New in the game layer** (`src/game`): `Thing::picture`, and `Draw::picture`, `size`
  and `turned` for whoever draws; `World::resize`, `rename`, `bouncy`, `grip`; a scene's
  `picture "file"`. In Bravo's `game` (`kit.rs`, `play.rs`): seventeen words, listed in
  language.md under "Pictures on things" and "For a tool that lays levels out". In the
  docs app: `Paper::picture_turned` (each dot turned back into the picture's own way up,
  between four of its pixels), and `Hand::game` finds the pictures before it draws.
- **Tests.** `tools/bravotest` (627 checks): `run/game_tools` for the words, and
  `tests/apps/studio.in`, 27 things done to the studio with the world told after each
  (the apps' short telling now tells a drawn world as it tells written words: only what's
  new or has changed). In the test machine (`termtest.sh TAG Game_Studio ...`, 1024x768,
  both kinds of computer; `open=` takes an app's name with `_` for spaces): Play (46,70),
  Block (120,70), Ball (192,70), Example (277,70), Save (881,70), Open (956,70). The
  canvas is 16..1008 across and 131..686 down with nothing chosen (a place in the world
  is then the pointer's less (272, 258)), and starts at 263 down with a thing's panel
  open. In the example the crate is at (422,508) before anything is chosen. The Open
  dialog's first level is at (471,361), its Open at (446,401). The Picture box is at
  (800,203); `sunset.jpg` is in the test library.
- **Measured.** Read, checked and made ready in 33 ms on the Pi's image under the test
  machine (the log's `bravo: Game Studio read and checked in ...`, which every Bravo app
  opened from the menu now writes); 300 ms on the PC's, which is emulated there.
- **What the language lacked, found by it.** A window's things side by side with a
  filling canvas (the panel has to be rows above the canvas; a column beside it would be
  better); a list to pick from that lies along a row (colours are a button that goes
  round them); a way to say "this state follows that thing" without writing each line
  twice (the panel's eleven names are set in three places). Noted in STATUS.md.

## `for each change` in machine code, and `machine` (2026-12-16, afternoon)

Third and fourth of the six under "Theos on its own feet".

- **Keeping machine code was measured and dropped.** The log now says how long a Bravo
  app took to make ready (`bravo: Calculator read and checked in ...`): 33 ms for the
  Game Studio under the test machine, about 10 ms for the Calculator off Theos. Nothing
  to gain by keeping it.
- **How the next target was found.** A counter put in `run.rs` for an afternoon (and
  taken out again) of every instruction the interpreter carried out itself, by kind, with
  machine code on. Balls: `ChangeNext`, `ChangeBack` and the `Field`s after them, 200,000
  each. Words: `Eval` (Theos's own functions and the table). Sieve: `Do` (the `add` that
  builds the list). So `for each change` first. Worth doing again before the next round:
  it's ten lines (`*self.left.entry(name).or_insert(0) += 1` before the `match`, and the
  sorted counts shown at the end of `run`).
- **The loop's state is in the frame.** `ChangeOpen(p, slot, state)` has three working
  places: how many items have been taken out, whether one is out, how many the list had.
  The interpreter's `Out` for a loop only says where they are (`Out::state`), and
  `put_back` reads them. Before, they were fields of the `Out`, which machine code can't
  reach. `ChangeNextIn(list, slot | state << 16, to)` and `ChangeBackIn(list, ..)` are
  what `lower.rs` writes when the list is one of the function's own names; the
  interpreter carries them out exactly as `ChangeNext` and `ChangeBack`.
- **What machine code leaves to the interpreter there:** the loop's end (the `Out` is the
  interpreter's to drop), a list that somebody else holds too (it has to be copied
  first), and a place in the list that isn't empty when the item goes back.
- **`tree_kind`** (`lower.rs`): what kind of value an `Eval`'s tree gives, where its shape
  says (a number, a comparison, a sum, a name, a record's field, a minus before one of
  those). Without it one `-b.vx` in a loop made its working place "anything" for every
  instruction that used the place afterwards, round the loop.
- **`machine`** (`kit.rs`): `MACHINE`, with `machine()` doing the words that only work
  values out (`kit::here` says which) and whoever runs the program doing files and what
  the computer has. In Theos: `Hand::machine` in `bravorun.rs`; memory and the battery
  through a new call, `call::ABOUT` (71; `appabi::about`), cores from what the app may
  use. Kits can now take and give a list of whole numbers and maybes of it
  (`T::Wholes`, `MaybeWholes`, `MaybeWhole`). The interpreter looks over a byte file's
  name as it does `store`'s.
- **`&` joins lists** (`check.rs`, `binary`; `run.rs`, `Op::Join`): needed the moment
  bytes were put together, and missing from the language until then.
- **Tests.** `tools/bravotest` 648 checks: `run/native_change` (also in the Terminal's
  `selftest`), `run/machine`, `run/stop_machine`, `reject/machine`. In the test machine:
  `a1machine.bravo` in the test library (`cd Programs`, `run a1machine` in the Terminal)
  showed 2 cores, 929 MB of memory, no battery, and its bytes read back, on the Pi's
  image; the same on the PC's (910 MB), where the selftest's seven machine-code lines are
  also all "ok".
- **Measured** (`bravotest bench`, Raspberry Pi 4, nothing else running): balls 25.3 ms
  (65 before; 153 the interpreter alone, 205 stepped), calls 46.5, fib 19.9, primes 79.5,
  words 419.

## The kernel into Bravo: the first part, and what the compiler learned (2026-12-18, night)

Asked: "Is the kernel still in Rust? I would like you to work on replacing that ... research
options for simplicity and speed". It is: 248,000 lines in 410 files (1,068 `unsafe`
blocks, 181 of machine code written in), with 60,000 more in the apps and 4,000 in the boot
loader; Bravo's compiler is 15,000 of the kernel's lines. Looked at first: Project Oberon
(a whole system, its compiler included, in its own language, in about 12,000 lines),
Microsoft's Singularity (programs in a checked language kept apart without the processor's
protection: hardware isolation measured at 25 to 33% of the time, the language's checks
under 5%), TempleOS (one language from the kernel to the shell, compiled as it's used), and
learning in systems (LinnOS's small network deciding per disk read, Google's MLGO steering a
compiler's choices). The choices put to the person, and what they chose:

- **Bravo all the way**: Bravo grows what a kernel needs and an optimising compiler, and the
  kernel moves into it a part at a time, each held against the Rust one in tests and timed,
  the Rust core last;
- **first, one engine part in Bravo**, to measure the distance;
- **Bravo programs kept apart by the language**, not the processor, for speed;
- **learning**: measured rules as now, a learned read-ahead at start, small neural
  predictors where they measure better than rules, and learning in Bravo's compiler.

**The first part** (`tools/bravotest/tests/engine/inflate.bravo`): deflate unpacked, step for
step as `src/flate.rs` does it (bits read lowest first, canonical Huffman codes looked up by
ten bits at once, the fixed and the stored blocks, matches that run into themselves),
about 300 lines. `bravotest engine` packs text, bytes that don't pack, a short phrase and
long runs with Theos's packer, has the Bravo program unpack them, holds the result against
the original, and times both; Bravo's regular checks now include it (with machine code and
without). It gave back every byte the first time.

**How far it was**, on the Pi 4's processor (77 KB of text): Rust 0.54 ms; Bravo 132 ms with
machine code, 155 ms without: machine code barely helped. `bravotest ins` showed why: every
`bits_and`, `shift_left` and `low_bits` was handed back to the interpreter as a word of
`machine`, as were `count(b.data)` and `b.data[b.pos]` (a field's list) and every
`add(change out, s)`, each a tree the interpreter walks between pieces of machine code.

**What the compiler learned**:

- **Bits as sums** (`Op::AndW`, `OrW`, `XorW`, `ShlW`, `ShrW`, `LowW`): the lowering makes
  `machine`'s words for bits into instructions (`bits_not` an exclusive-or with every bit),
  the interpreter does them with the very sentences the words say for a count out of
  range, and machine code does them on both processors (`Asm::bits`: and, or, eor, lslv,
  asrv on ARM; and, or, xor, shl and sar by `cl` on a PC), handing a count past 63 back to
  the interpreter to say so (or, for `low_bits` 64, to keep all of it).
- **A field of a field, and an item or the count of a field's list**: the outer part into
  a working place, the instruction, and the working place emptied at once (something still
  holding a list would have it copied the next time it changed).
- **Something added to one of the function's lists** (`add(change list, x)`): the `Push`
  instruction, where it was a tree.
- Checked: all of Bravo's checks (661 now), and a new test program
  (`tests/run/native_bits.bravo`: every bit word, counts at and past their edges, numbers
  below nothing, fields of fields, items added, a shift past 63 stopping the program) the
  same with machine code and without; it's also in the Terminal's `selftest`, which is how
  the PC's machine code is tried: in the test machine as a PC, all eight of its programs
  showed what the interpreter alone shows, the new one to the last sentence.

**Results**: the text in 64 ms instead of 132 (121 times Rust, from 246), long runs in 7.8
instead of 20 (32 times Rust). The profile of what's left says where the rest goes: the
interpreter's own loop is 46% of the time, and most of the remainder is the work around
calls that hand a record over to be changed (`fill(change b)`, `take(change b, k)`,
`read(codes, change b)`: frames, handing over, letting go of values) and adding to a list.
Machine code itself hardly shows. So the next lessons, in order: calls that hand a record
over, in machine code, with small functions written into their callers; adding to a list
and `count` in machine code; values kept in the processor's registers across
instructions. A part moves into the kernel only once it's as quick as the Rust it
replaces.

## Small functions written in, and lists in machine code (2026-12-18, last)

Asked: "Please continue work on whats recommended first". The first of "What I'd do next"
needs the laptop (its next log), so this is the second: the compiler's next lessons, in
the order the unpacker's profile gave them.

**Timed the same way before and after.** `bravotest engine` now gives each run the
quickest of five, as it does Rust's (a single run was what it gave before), and
`bravotest engine native` runs only the machine code, the text fifty times over, for a
profiler. Timed that way, the last commit's unpacker took 64.9 ms for the 77 KB of text
(126 times Rust), 104.5 ms with the interpreter alone.

**Small functions written into their callers** (`lower.rs`: `inlinable`, `Lower::inline`).
Before any function is lowered, each that's small enough (160 statements and values, 40
names) and plain enough (no `for each change`, whose item out of its list a failure would
leave out; no question, which has places of its own in a frame laid out as its
function's; no window; no call of itself) is kept as it was read. Each function that calls
one gets extra places, enough for every such call in it and for those in them, two deep
(`inline_room`). At a call, if there's room, it isn't a window's description or an app's
part, and what's handed to `change` is each a name of the caller's own with no two the
same, the body is written in: its names moved to the extra places (`renamed`), except a
`change` parameter, which becomes the caller's name itself; what it's handed worked out
into its places first, in order; then the body. A `return` is the answer put where the
call's goes and a jump to the end; a `fail` needs nothing, since a `try` stands in a stack
shared by every frame and the nearest is the caller's, as it would have been. Its counted
values are let go of after it, as its frame's would have been (wholes, numbers and truths
are left, to be written over). A program made to be stepped through has nothing written
in. In the unpacker, `fill`, `take`, `to_byte`, `reversed` and `read` vanish into `block`
and `dynamic`, and `inflate` and `unpack` into `main`; `codes_of`, `block` and `dynamic`
are too big and stay calls. **35.7 ms** (one run), and the interpreter alone gains too
(104.5 to 85 ms, one run): the calls that handed `b` over were much of what it did.

**Adding to a list and `count` in machine code** (`native.rs`). `Layout` now finds a
list's kind byte and where its room is kept (a list of three made with room for seven, as
the other places were found). `Count` of a list is two loads; of anything else (a text's
letters, a table's entries) it's the interpreter's. `Push` of a whole number, a number
or a truth writes the item and then the new count, when the list is held only here and
has room; a list held twice (which gets a copy first) or full (which moves to a bigger
place) is the interpreter's. **29.0 ms** (one run).

**A record's list known to be one.** `bravotest ins` now shows the kind each instruction
reads, which showed `b.data[b.pos]` as an `Item` of unknown kind: the list was read from
the record into a working place, and only the function's own names had types. The kinds
pass (`kinds`) now carries a field's type to the instruction right after the one that read
it (never to one that's gone to from elsewhere), so a list's items read from a field, a
field of a field, and their counts are machine code's. **15.8 ms**, the quickest of five.

**What still went back to the interpreter.** A counter added for the purpose and taken
out again (where machine code handed back, by function and instruction) gave the rest:
the `Clear`s of a written-in function's whole-number places, 400,000 times each in a run
(a `Clear` of a name's place is the interpreter's; now there's none for a whole, a
number or a truth), and `c.quick[j + 1] = ...` in `codes_of`, 122,000 times (an item of a
field's list, set by following a place the interpreter's way). That's now lowered with
the item's number worked out first, and machine code sets it when the record and the
list are each held only here and the item holds the same kind (`put_item`). After both,
machine code hands back under a thousand times a run.

**Results** (Pi 4, quickest of five):

| | Bravo with machine code | the interpreter alone | Rust | times Rust |
|---|---|---|---|---|
| 77 KB of text, before | 64.9 ms | 104.5 ms | 0.52 ms | 126 |
| 77 KB of text, now | 10.7 ms | 75 ms | 0.53 ms | 20 |
| long runs (60,000 bytes) | 8.0 to 2.7 ms | 12.4 to 11.8 ms | 0.28 ms | 29 to 10 |
| a short phrase | 1.3 to 0.3 ms | | | |
| bytes that don't pack (20,000) | 3.0 to 1.3 ms | | | |

**Checked**: Bravo's checks, 673 now, with machine code and without; two new test
programs, `tests/run/written_in.bravo` (a `return` from inside two loops, a `fail`
caught where the call is, with what was changed before it staying changed, a parameter's
own copy, one function twice in one sum, three deep, a function that calls itself,
choices, maybes, a table gone round, a list made and let go of a thousand times, an
answer thrown away, and a stop inside one naming its own line) and
`tests/run/native_lists.bravo` (a list held twice added to, a full one, counts of a
list, a text and a table, a record and its list each held twice when an item is set, an
item that isn't there); each is also held against itself stepped through line by line
(where nothing is written in) and must leave nothing held. Both are in the Terminal's
`selftest`; in the test machine as a PC all ten of its programs showed what the
interpreter alone shows.

**What's left.** Machine code is now three quarters of the time; the interpreter's own
loop a few per cent; reading the packed bytes into a list a byte at a time 4%; letting go
of lists at the end 7%. What machine code does itself is the rest: each instruction reads
and writes its places in the frame's memory, and a record's field is three loads away
(the place, what it points to, the fields). So the next lesson is values kept in the
processor's registers across instructions, then the optimiser proper.

## Whole numbers kept in registers (2026-12-18, after that)

Asked: "Please work on your next recommendation": values kept in the processor's
registers from one instruction to the next, which the round before found was what was
left (each instruction read its places from the frame's memory and wrote its answer
back, and a record's field was three loads away).

**Registers to keep things in.** The assemblers had four registers for whole numbers,
used inside each instruction's code and never kept across one. Each now has six more and
one for a record's fields (`Asm::mov` moves between them; `store` writes any of them to a
frame's place). On ARM they are x3 to x8 and x16, which nothing else uses and the caller
doesn't want back. On a PC only r10 and r11 are free like that, so the rest are rbx and
r12 to r15, which the caller does want back: they're put on the stack on the way in, and
every way out now goes through one place that puts them back (`leave` jumps there).

**What's kept** (`native.rs`, `Maker::kept`). A whole number an instruction works out
(`put_whole`) goes into a free register instead of the frame, marked as ahead of memory,
when an instruction soon after reads it (`read_soon`: one of the next twelve, before any
call, giving back, or place come to from elsewhere; otherwise there's nothing to gain, and
`fib`, which is nearly all calls, was 7% slower until this was added). Every read of a
frame's place by any instruction's code now goes through the maker (`ld`, `st` and the
rest): a kept place is read from its register (its kind byte is a whole number's), and
a place written any other way stops being kept. One of the function's whole-number names
read from memory is kept too, unchanged, if it's read again soon.

**Where memory has to be up to date.** The interpreter, and code that's jumped to, find
everything in memory, as before. So:

- before any jump to another instruction, each place only in a register is written,
  if anything may read it after (`leaving`);
- where an instruction may be come to other than from the one before it, nothing is kept
  (what the code just above it had is written first, on its way in);
- before going back to the interpreter, at an instruction it hasn't code for, everything
  is written;
- an instruction's way back to the interpreter in the middle of its work (a sum past what
  a whole number holds, a list that's full or held twice, no rounds left) writes what was
  only in registers *as the instruction began* (`snap`, `stubs`), and nothing that
  instruction does may take one of those registers. So the interpreter finds the frame as
  the instruction found it, and carries it out from the start, as it always has;
- a call, giving back, and the few instructions with a way through them that misses
  writing a place (`keeps`) have everything written first and keep nothing.

**Which working places may be read again** (`liveness`): followed back from every
instruction's reads along every way there is to go (`uses` says what each common
instruction reads and writes; any other is taken to read every place, as is giving back,
since a question's part leaves its answer in the frame for whoever ran it, and the end of
the code). A working place nothing reads again is let go of without being written at
all: most of what an instruction works out is read once, by the next.

**A record's fields' address** (`Maker::fields`) is kept in its register for one of the
function's records, so `b.n`, `b.buf` and `b.pos` one after another load the address once.
Whether the record is held only here (which setting a field needs) is remembered once
found, until anything gets one more holder.

**Then, as the machine code showed** (`BRAVO_DUMP=FOLDER` now writes each program's machine
code out, for `objdump -b binary` beside a profiler's addresses):

- a value a written-in function is handed is read from the caller's own name, not copied,
  when the function never changes that name and nothing else handed over changes anything
  (`Lower::inline`, `changed_names`): `read(literal, change b)` no longer copies the
  `Codes` record and lets it go each time;
- a list in a record's field read only for an item or its count (`c.quick[i]`,
  `count(b.data)`), three instructions, is done as one, reading the list where it is
  (`field_list`): no holder more and one fewer, which was most of those instructions'
  machine code;
- a list with nothing counted in it is let go of all at once rather than item by item
  (`Items::drop`), and bytes for a file are written into place (`bytes_in`).

**Results** (Pi 4, quickest of five; the text has grown since the last round, so both are
timed on today's: 80 KB):

| | the last commit | registers | and values read in place | and a field's list read as one | and lists let go of at once |
|---|---|---|---|---|---|
| the text | 10.5 ms (20 times Rust) | 8.0 | 7.9 | 7.2 | 6.7 to 6.8 (12 to 13 times Rust) |
| long runs | 2.7 ms | 2.5 | | 2.5 | 2.2 (8 times Rust) |
| bytes that don't pack | 1.3 ms | 1.2 | | 1.1 | 0.9 |

Bravo's other timed programs, before and after (`bravotest bench`): `balls` 25.0 to 23.5 ms,
`calls` 28.5 to 25.2, `primes` 37.3 to 35.4, `fib` 18.5 to 18.4, `words` (mostly texts
and a table, the interpreter's) unchanged.

**Checked**: Bravo's checks (679 now) with machine code and without, and 100,000 damaged
programs; a new test program, `tests/run/native_kept.bravo`, goes back to the interpreter
in the middle of stretches whose results are only in registers (a list that fills up, a
list held twice, a stop), gives a record another holder and a new value while its fields'
address is kept, makes a call in the middle, reads values where branches meet, and reads
items and counts through a record's list. It's in the Terminal's `selftest` too, which
is how the PC's registers are tried.

**What's left.** The loop's own state (a `for`'s count, where it ends, its step) still goes
through memory at every round, since nothing is kept where code is jumped to; keeping
values across a loop's way back needs each place jumped to to say what it expects in
which register, and every way there to put it so: the optimiser proper. And most of each
instruction's code is still checks the interpreter would also make (is the list held only
here, has it room, is the item there), each instruction by itself.

## A loop's own values kept from round to round (2026-12-18, then)

Asked: "Please work on your recommendation": the optimiser proper, beginning with values
kept across a loop's way back, then a loop's checks made once before it.

**What each place gone to expects** (`native.rs`: `loops`, `Maker::expect`). A loop is an
instruction gone back to and the last instruction that goes back there. Each keeps up to
five whole numbers in registers from one round to the next (`PINS`, of seven kept
registers now: x17 on ARM and rbp on a PC were added, rbp kept for the caller with the
others): those read and written most in it of the ones that may be read as a round begins
and are whole numbers there, with its own going round (a `for`'s count, end and step,
`repeat`'s count) weighing four times as much, since that's done every round. A loop
inside another keeps a place in the register the outer one does where it can. Then every
instruction gone to inside a loop says which of those it expects in which register, and
whether memory may be behind (written somewhere in the loop).

**Every way there puts it so** (`plan`, `carry_out`). A jump writes to memory what's only
in a register and may be read there but isn't expected kept; moves registers into the
ones expected, as if all at once (a register is read before it's written over, and a ring
of them is broken through a working register); and loads what's expected but not kept. An
unconditional jump does that on its way (`go`); a branch that needs any of it goes to a
way made after the rest of the code (`to`, `tramps`), so the way that doesn't branch keeps
everything as it is; one that needs none goes straight there. Coming down from the
instruction above does the same. The interpreter comes into such an instruction by a way
that loads what's expected first (everything is in memory when it's the interpreter's).
`for`'s step, the one instruction that couldn't keep anything (its way out when the count
would go past what a whole number holds missed writing the count), now keeps it: what's
kept on that way is as it was before the sum. And a loop's top is lined up on 16 bytes,
where the processor fetches from.

**Which places may be read again, for every place** (`liveness`, `uses`). Working out
which of the function's own names are read again, not only its working places, showed
that almost everything looked live everywhere: a failure, and the worked-out text before
it (`fail "the packed bytes are damaged"`), counted as reading every place, and there's a
check that fails after nearly everything. Now a worked-out value reads exactly the names
in it (`tree_reads`), a failure reads the function's names and whatever its `try`s' other
ways read, a call or a sub-language's word reads what it's handed and may fail likewise,
and giving back from one of the program's own functions reads its names (a `change`
parameter's is put back where it came from) and the answer; giving back from a question's
part still reads everything (its answer is left in the frame). So `from + i` in the
unpacker's copying loop is no longer written to memory every round.

**The loop's checks, made once: measured, and not built.** Before building it, the most it
could give was measured, by machine code that skipped the checks altogether when adding
to a list (whether it's a list and held only here; unsafe, built and timed only): 6.5 to
6.4 ms on the text, 2.0 to 1.9 on long runs. This processor does those checks nearly for
nothing (they're well predicted branches beside the work), so the machinery to make them
once before a loop, and to check again on every way in, wasn't worth it.

**Results** (Pi 4, quickest of five; both tools timed on the same text, 82 KB):

| | the last commit | now |
|---|---|---|
| the text | 6.8 ms (12 to 13 times Rust) | 6.5 ms (12 times Rust) |
| long runs | 2.2 ms | 1.9 to 2.0 ms (7 times Rust) |
| bytes that don't pack | 0.9 ms | 0.8 ms |
| `bench/calls` | 24.4 ms | 21.4 ms |

`fib`, `primes` and `words` are the same. `balls` is 3 to 5% slower in `bench`, with its hot
loop's code the same instruction for instruction (a `for each change` of numbers: neither
is kept), and run by itself 26.6 against 27.5 ms: where its code lands in memory moved,
as `fib`'s did (its code byte for byte the same, 18.3 against 19.9 ms in `bench` after the
others' grew, the same by itself). Timings this small move 5 to 10% with where code lands;
lining loops' tops up took back part of it.

**Checked**: Bravo's checks (685 now) with machine code and without, and 100,000 damaged
programs. A new test program, `tests/run/native_loops.bravo`, comes into loops and the
places inside them every way there is (from above, from a loop's way back, `leave` and
`skip`, a `try`'s other way, and the interpreter coming back in at a loop's top after
adding to a list held twice), with loops in loops, a call in one, a `return` from inside
one, a count that would go past what a whole number holds, and a stop in one. It's in the
Terminal's `selftest`.

**What's left, as the machine code shows it.** Each instruction still copies what it reads
from a kept register into one of the four it works in, and back (`mov`s are a large part of
a loop's code now); and adding to a list and reading its items go through memory for the
list's count and its items' address every time, so each item added waits on the one
before. So: instructions that work on the kept registers themselves, and a list's count
and items' address kept in registers through a loop, as a record's fields' address is.
And outside the machine code, 9% of the time is turning the list of 82,000 numbers into
bytes for the file, waiting on memory: a list of bytes takes sixteen bytes for each, more
than the processor's cache holds.

## Instructions on the kept registers themselves (2026-12-19)

Asked: "Please work on your recommendation": instructions that work on the kept registers
themselves, and a list's count and items' address kept in registers through a loop.

**Measured first.** A profile of the unpacker's machine code, instruction by instruction
(`BRAVO_DUMP` and the profiler's addresses), said where the time goes before anything was
built: about 17% of all the time was waiting on items read from lists (each item takes
sixteen bytes, and the unpacker's output list, 1.3 MB of them, is more than the Pi's
cache); the register-to-register copies a few per cent; the loads of a list's count a few
per cent. So both halves were to give a few per cent each, and the first, which every
program has, was built first.

**Instructions read where values are kept, and write where the answer goes** (`Maker::src`,
`Maker::dest`). An instruction now reads a whole number from the register it's kept in,
rather than copying it into one of the four it works in first; and writes its answer
straight into the kept register for the place, rather than working it out in one and
copying it over. Not when a way back to the interpreter may still be taken after the
answer's written and that register is the one the way back writes the place from: then
it's worked out aside and copied after, as before. While an instruction reads from kept
registers, none of them may be given to anything else (`busy`). For that the assemblers
grew a few forms (`sum3`: a sum of any two registers into a third; `sum_k` and `if_cmp_k`:
with a whole number written into the instruction itself, which was a load of it into a
register before; on a PC, where an instruction's answer has to go where its first part
is, a sum or product with them the other way round when the answer goes where the second
is, and a difference worked out aside).

**Bits and dividing by a power of two, with how many written out** (`shift_k`, `low_k`,
`logic`, `logic_k`). `q div 4096` and `q mod 4096` on every symbol went through the
processor's division, the slowest of its sums, with the steps after it that round down.
Dividing by a power of two is moving right (which rounds down, as Bravo's `div` does,
below nothing too), and what's left over is the lowest bits. And `shift_right(x, 7)`,
`low_bits(b.buf, 10)` and the like no longer check their count each time (it's written
out), and are one instruction each, as are `bits_and` and the others, straight between
any registers.

**A list's count kept in a register through a loop: measured, and not built.** After the
first half, the loads of lists' counts were about 3% of the samples, and the loads of
items 17.5%: the count isn't what waits.

**Results** (Pi 4, quickest of five, both tools on the same text, 82 KB):

| | the last commit | operands where they're kept | and answers into place | and bits and division by a power of two |
|---|---|---|---|---|
| the text | 6.5 ms | 6.1 | 5.8 | 5.5 to 5.6 ms (10 times Rust) |
| long runs | 2.0 ms | 1.8 to 1.9 | 1.8 | 1.7 to 1.8 ms |

Bravo's other timed programs are the same within how much they move with where their
code lands (`calls`, `primes`, `fib` and `balls` each within 5%).

**Checked**: Bravo's checks (691 now) with machine code and without, and 100,000 damaged
programs. A new test program, `tests/run/native_ops.bravo`, divides and takes what's left
by powers of two below nothing and above, moves bits and takes the lowest at every count
from 0 to 64, uses numbers too big to go in an instruction, puts an answer where one of
its own parts is kept round after round, and ends with a product too big while values
are kept. It's in the Terminal's `selftest`, which is how the PC's new forms are tried.

**What's left.** The machine code's time is now nearly all loads (42% of every sample), the
largest reading items of lists of sixteen-byte values that don't fit in the cache. That's
not the compiler's to fix: it's the language's, a list of bytes a byte each (the kernel
in Bravo, 2: numbers of an exact size as types of their own).

## Lists of bytes, a byte each (2026-12-19, later)

Asked: "Please work on the next recommendation": a list of bytes held a byte each, which
the unpacker waited on most (its lists' items took sixteen bytes each, and 1.3 MB of them
didn't fit in the cache), and which every engine part moving into Bravo needs.

**The language.** `list of byte` is a list of whole numbers from 0 to 255 held a byte each.
`byte` is only a list's item type: a byte by itself is a `whole` (a scalar `byte` type would
have meant a conversion wherever a whole number is wanted, which the checker does in
particular places, not through one rule). So the list's items are whole numbers as they're
read (`read_as` in the checker, at every place an item's type is taken); a whole number
goes where a byte is wanted, and whether it is one is seen as it's put in a list of bytes
(`byte_from`: "a byte is a whole number from 0 to 255, and 300 was to be put in a list of
bytes"); one written out in a list of bytes that isn't is said by the checker before the
program runs. `[]` and `[...]` where a list of bytes is wanted are made one; a list of
bytes where a list of whole numbers is wanted becomes one, copied, as a whole number goes
where a number is wanted; the other way is said with `bytes(list)`, a new word of Theos's
own. `machine`'s words take either, and give lists of bytes: `read_bytes` among them.

**The interpreter** (`run.rs`). A new value, `Value::Bytes` (a counted `Vec<u8>`, still
sixteen bytes a value), with every list instruction and word for it: an item, setting one,
adding, inserting, taking out, clearing, sorting, turning round, counting, going round
(and `for each change`), looking in, first and last, joining with `&`, comparing,
showing, keeping and reading back, and questions asked of it (whose items are made values
for the purpose). An item of a list of bytes isn't a value of its own, so the places a
program changes inside its variables go through two helpers (`take_from`, `put_in`) that
read it as a whole number and put a byte back. A list of bytes shared over cores is marked
as other counted things are.

**Machine code** (`native.rs`). The lowering marks each instruction whose list is a list of
bytes by its type (`Chunk::bytes`), and its item as a whole number. Then an item read, an
item set, adding, counting, and an item or count of a record's list of bytes are machine
code that reads and writes a byte (`step_bytes`, `store_byte_at`; a number put in is
checked to be below 256 as a count without a sign is, which catches the ones below nothing
too). `for each`'s list is in a working place, whose type isn't known: it looks at the
list's kind as it goes, a list of values one way and of bytes the other, both meeting
before what's read is kept. And every list instruction that took a list to be values
without looking now looks, handing anything else to the interpreter. `Layout` finds where a
list of bytes keeps its bytes, count and room as it found a list's.

**The unpacker** takes and gives `list of byte` (`Bits.data`, `out`); its code tables stay
whole numbers (an entry holds a length times 4096 and a symbol).

**Results** (Pi 4, quickest of five, both tools on the same text, now 84 KB):

| | the last commit (lists of whole numbers) | now (lists of bytes) |
|---|---|---|
| the text | 5.6 to 5.7 ms (10 times Rust) | 3.9 ms (7 times Rust) |
| long runs | 1.8 to 1.9 ms | 1.1 ms (4 times Rust) |
| bytes that don't pack | 0.8 ms | 0.3 ms |

Turning the 84,000 numbers into a file's bytes (9% of the time) and letting go of the big
lists are gone from the profile; machine code is 78% of it. Bravo's other timed programs
are the same within how much they move.

**Checked**: Bravo's checks (698 now) with machine code and without, and 100,000 damaged
programs. A new test program, `tests/run/bytes.bravo`, does everything a list does with a
list of bytes, hands one where a list of whole numbers is wanted, makes one with `bytes`,
reads and sets a record's list of bytes, changes one held twice, uses `machine`'s words on
bytes and on whole numbers, and ends with a number put in that isn't a byte; and
`tests/reject/bytes.bravo` holds the checker's sentences for a byte by itself, bytes written
out of range (300 and -1), a list of whole numbers where a list of bytes is wanted, and
`bytes` of something that isn't a list of whole numbers. A test that had a 300 written out
in a row of bytes is now turned down before it runs, and computes its 300 instead. It's in
the Terminal's `selftest` too.

**What's left.** The other numbers of an exact size (`int32` and the like, `array 16 of
byte`), and, for the unpacker, the machine code itself again (78% of the time): the
copying loop and the literals' path, each instruction by itself.

## Made ready once: Bravo programs kept, machine code and all (2026-12-19, night)

Asked for: ahead-of-time compilation and caching as a capability, and as future
development in Bravo and Theos, where it helps. Measured first: a Bravo program is made
ready every time it starts (read, checked, turned into instructions, machine code made),
and on Theos, in the test machine at a Pi 4's speed (`test.sh --arm`, KVM), that's 41 ms for
the Calculator, every time it's opened. Each opening of an app is a process of its own,
ended when its window closes, so a list kept inside the app was lost with it; and each run
of a program in the same window (Bravo's editor, the Terminal) took another 96 KB of the
32 MiB of memory Theos lets an app run machine code from, never given back.

- **A program made ready, as bytes** (`src/bravo/image.rs`): its records and choices, its
  functions' names and types, its constants, what an app is, its instructions and what
  they name, and its machine code with each part's place in it; not the statements only
  checking and lowering use. Numbers take as few bytes as they need. Every kind of
  instruction and of tree is listed (made from `code.rs`), so one added there and not
  here stops the build. Bravo's machine code holds no address of its own (its jumps are
  relative, and the addresses it needs it works out as it runs), so it's put anywhere and
  only the places of its parts are set again; bytes for another processor are read
  without their machine code. The Calculator is 143 KB, read back in 1.5 ms on the Pi
  (`bravotest engine`) against 20.6 ms to make.
- **Theos keeps things for an app** (`call::KEEP`, `call::KEPT`; `theos_app::keep`,
  `kept`): bytes under a 32-byte key, for that program alone, until Theos restarts, in
  memory and never on a drive; 16 MiB each at most, 48 MiB in all or a thirty-second of
  the free memory if that's less, the longest not asked for let go of first. A general
  capability: the first thing kept is a Bravo program made ready.
- **Bravo uses it** (`bravorun::made_ready`): the key is the program's text's BLAKE2b hash
  with its name and how it's made; each file it uses is noted with its text's hash and
  read again before anything kept is used, so a changed file beside it means making it
  again. First the app's own list of the last eight (a program run again in the same
  window), then what Theos kept, then made and kept. Opening a program in the Bravo
  player, running one from the Terminal and from Bravo's editor go this way; checking
  doesn't (the editor checks as you type: nothing made for that).

**Measured:** the Calculator opened, closed and opened again: 41 ms, then 2.7 ms (ARM test
machine at the Pi 4's speed); 1,708 ms, then 189 ms in the PC test machine (emulated, about
a hundred times slower than a PC). Both reopened Calculators did 7 + 8 = 15 with the machine
code that was kept.

**Checked:** in `tools/bravotest`, every test program is also kept as bytes, read back with
its machine code put somewhere else, and run, and must show what it showed (97 more
checks); and every program read back must write the same bytes again (796 checks now).
`BRAVO_IMAGE=1` sends every program the tool makes through the bytes (all 796 pass so).
`bravotest engine` prints the making and reading-back times.

**Not done, and when it would be** (STATUS.md, Bravo): Theos's own programs made ready when
Theos is built (their first opening too: worth it when that costs more than about 50 ms on a
Pi 4, or there are several); the kernel's parts in Bravo made into machine code when the
kernel is built (needed by the first part that moves); kept on the drive between restarts
(only sealed, with a key the drive doesn't hold: the security chip); machine code made for
the very processor it's on, while it's idle.

## Lists of 16- and 32-bit numbers (2026-12-19, late night)

The next of the kernel's needs ("The kernel in Bravo", 2): `list of int16` and `list of
int32`, whole numbers from -32768 to 32767 kept two bytes each and from -2147483648 to
2147483647 kept four, as `list of byte` keeps 0 to 255 a byte each (sound's samples, tables of
codes, anything that's many numbers of a known size). Built by making the list of bytes'
code serve all three rather than by copying it:

- **The checker**: `int16` and `int32` only as a list's items (by themselves they're
  `whole`, and it says so); a whole number goes where one is wanted and is checked when it's
  put in; `[...]` and `[]` where such a list is wanted are made one, every number written out
  checked now ("an int32 is a whole number from -2147483648 to 2147483647, and this is
  2147483648"); `int16s(list)` and `int32s(list)` make a list of whole numbers one (46 of
  Theos's own words now); any of the three goes where a list of whole numbers is wanted, as a
  copy.
- **The interpreter**: `Packed<T>` (`Bytes`, `Int16s`, `Int32s`) and a `Size` trait (what
  one is in words, the least and most, the conversions), so every list word, item, count,
  `for each`, `for each change`, `&`, `is`, showing, keeping (`store`) and sharing over the
  cores is written once and used three ways. What's said when a number doesn't fit names its
  kind: "an int16 is a whole number from -32768 to 32767, and 32768 was to be put in a list
  of int16".
- **Instructions**: each instruction notes how many bytes its list's items take (0 for a
  list of values, then 1, 2 or 4) instead of whether it's a list of bytes.
- **Machine code**: the layout looked at as Theos starts now includes the two new kinds'
  bytes, and a list of 16- or 32-bit numbers must have its bytes, count and room where a list
  of bytes has them (else no machine code at all). Every place machine code read or wrote a
  byte takes the item's size: the address moved on by the size for each item, a 16- or 32-bit
  number read with its sign (`ldrsh`, `ldrsw` on ARM; `movsx`, `movsxd` on PCs) and written
  as its lowest two or four bytes (`strh`, `str w`; a `mov` with the size's prefix), a number
  checked to fit before it's written (two comparisons, against the least and the most), and a
  loop over a list in a working place sees which of the four kinds it is as it goes.
- **The compiled form** (`image.rs`, format 2): the two new types and words.

**Measured** (`bravotest engine`, Pi 4, 87 KB of text): the unpacker with its code tables
in lists of 32-bit numbers, 3.8 ms instead of 4.1 (6.6 times Rust); long runs 1.0 ms
instead of 1.1 (under four times Rust).

**Checked:** `tests/run/ints.bravo` (every list word on both kinds, the least and most of
each, held where a list of whole numbers is wanted, a record's lists read and set, a list
held twice changed, a thousand added, a number that doesn't fit stopping the program) with
machine code and without, kept as bytes and read back, and stepped through; `tests/reject/
ints.bravo` (the two by themselves, numbers written out that don't fit, a list of whole
numbers or of 16-bit numbers where 32-bit ones are wanted, the words given what they don't
take); 804 checks. On Theos, the Terminal's `selftest` runs it with machine code and without
in the PC test machine, which is what checks the PC's new instructions (the tool runs on the
Pi's ARM processor).

## The Clock in Bravo (2026-12-19, last)

The third of Theos's own apps written in Bravo, after the Calculator and the Game Studio,
and the first that Theos itself works with while it's closed: the desktop rings its alarms.

- **What stays in Rust, and why.** Ringing the alarms is the desktop's, the Clock open or
  not: `src/clock.rs` is now only the alarms read from Clock.txt and `due`, which the desktop
  calls at every new minute (100 lines; 620 with the window). The window (the alarms, the
  box for an alarm, the timer, the stopwatch, the sun and the moon) is
  `apps/bravo/clock.bravo`, and the Rust one is gone from `apps/tools` (which numbers its
  tools one fewer now: the Calendar is 5). The two share Clock.txt, a line an alarm, as the
  Rust Clock wrote it, so alarms already on a stick keep working.
- **Theos's own files for a built-in app.** `player::BUILT` gives each app the files it
  keeps where Theos keeps its own (the Clock: Clock.txt; `user::programs::CLOCK` is the docs
  program allowed that file and nothing else, no FILES right). `store`'s `read_file` and
  `write_file` reach those names there (`bravorun.rs`, `Hand::theirs`) instead of the
  program's folder: read once and kept, read afresh when Theos says it changed
  (`App::changed`, to `Player::changed`, `Stage::files_changed`, `Runner::files_changed`),
  written only when the words are new and no more than ten times a second. A write that
  fails is a notice ("Couldn't save Clock.txt") and the app goes on. So the Clock reads
  Clock.txt every second for nothing, and sees an alarm for once that the desktop switched
  off after ringing it.
- **Eight new words in `time`** (`kit.rs`), for any program: `hours24`, `sunrise`,
  `sunset`, `daylight`, `moon`, `moon_lit`, `sound_alarm`, `busy`. The sun and the moon come
  from the kernel, which knows the town (`appabi::about`'s SUNRISE, SUNSET, DAYLIGHT, MOON;
  `user.rs`, `sky_now`; `places::set_chosen`, which the desktop's `apply_settings` calls).
  `sound_alarm` is `call::RING`, as the Rust Clock's timer rang. `busy` is the app's status,
  so the desktop's close only hides it ("The timer is still going"); it's told only when it
  changes, and given up when the program ends however it ends (`Runner::turn`, and its
  `Drop`), so a program stopped while busy can still be closed. In `tools/bravotest` they
  answer for a town where the sun rose at 7:59 and sets at 4:31 under a waxing crescent,
  and `sound_alarm` and `busy` are written down.
- **How it's written.** As the Calculator: everything in one record (`Clock`), and functions
  from a Clock to the Clock afterwards; the window's `does` (a press, a key, every second,
  and every tenth of a second while the stopwatch is shown or every quarter while the timer
  goes) only call them. Times are `seconds()`. Where each thing is on a window of a given
  size is a function both the drawing and the press use, with the Rust Clock's sizes.
- **Not as it was.** The box for an alarm has a border instead of the window dimmed behind
  it (Bravo's colours have no transparency). An alarm deleted is brought back by the
  Clock's own Undo, beside Add an alarm for ten seconds, or Ctrl+Z, not by Theos's notice.
  The name is typed at its end only (letters, Backspace, Ctrl+V): there's no box to type in
  on a canvas that fills the window yet.
- **Tests.** `tools/bravotest/tests/apps/clock.in`, 45 things done: an alarm made with the
  arrows and AM/PM, its name typed and put right, Weekdays, saved; another kept with Enter;
  one switched off; one deleted and brought back with Ctrl+Z; the timer set by a quick
  choice and a minute less, started, paused, carried on, and ringing ten seconds later; the
  stopwatch started, a lap, stopped, carried on, reset; then the window made 1200 wide, where
  the sun and the moon go beside the time. What's written to a file is now in
  an app's told result a line at a time (the Game Studio's levels too), so Clock.txt is
  held against what the desktop reads. 808 checks. In the test machine
  (`termtest.sh TAG Clock ...`, ARM under KVM, 1024x768; the window's inside is at
  192..832 by 110..630): an alarm made (Add an alarm at (302,593), the hour's up arrow at
  (402,210), Save at (692,566)) and listed with its switch; the Timer tab (606,153), 1 min
  (254,516) and -1 min (292,296) for ten seconds, Start (412,580): Theos's alarm notice
  "Timer done (10 seconds)" on time; the Stopwatch tab (746,153) with a lap (Lap at
  (612,580)); the Clock closed with its timer going (its close button at (812,90)) only
  hidden, "The timer is still going - it rings when it's done", and ringing ten seconds
  later. (A notice over the tabs takes a press meant for them: press OK first.)
- **Measured.** Made ready as it opens (read, checked, machine code): 37 to 40 ms in the
  test machine (ARM under KVM, the debug kernel), for 1,107 lines; `src/clock.rs` went from
  620 lines to 100.

## Bravo inside the kernel: the EDID reader first (2026-12-19, after the Clock)

The way for the kernel's own parts to be written in Bravo ("The kernel in Bravo", 3 in
STATUS.md), and the first of them: what a monitor says about itself. Chosen first because it
only works bytes out, it's small, and it's read a few times at start and when Settings opens,
so how quick it is doesn't matter yet; the Settings.txt reader is to come second.

- **Made ready when the kernel is built.** The kernel has no Bravo compiler. `build.rs`
  builds `bravoc` (`tools/bravotest/src/bin/bravoc.rs`) for the computer building it, with
  the host tools' stable toolchain (its environment cleared, so `tools/bravotest`'s
  `rust-toolchain.toml` chooses), and runs it on every `src/parts/*.bravo` for the kernel's
  processor: read, checked, made instructions and machine code, written to
  `target/parts/<processor>/NAME.bravo-made` (the program as `image.rs` keeps one) and
  `NAME.code` (its machine code alone). Machine code for either processor is made on either
  (`native::make_named`; the PC's is made on the Pi it's built on).
- **The layout of values goes with the machine code** (`image.rs`, format 3): the bytes say
  how values were laid out where it was made (`native::Layout`, 32 bytes), and a program is
  given its machine code only where the processor and the layout are the same; otherwise it
  runs as instructions, with every answer the same. (So a Calculator kept by Theos, or a
  part made on another computer, can never run with values read the wrong way.)
- **Carried in the kernel** (`src/parts.rs`): the program's bytes among its data
  (`include_bytes!`), its machine code among its code (`global_asm!` with `.incbin`, on a
  sixteen-byte boundary in `.text`, where code may run); `image::from_bytes` is told to
  put the machine code where that copy is, if it's the same bytes. A part is read back the
  first time it's needed, under a lock (one call at a time). The kernel's host for it only
  shows lines in the log: a part has no screen, files or sound.
- **Called as Rust calls a function**: `bravo::run::call(code, name, values, host,
  limits)` works out the `let`s outside the functions, then calls the function by its name
  with the values it takes and gives back what it gives; one handed something to change
  can't be called so.
- **The EDID reader** (`src/parts/edid.bravo`, 347 lines): `timings`, `is_hdmi` and
  `range_selectable`, step for step as `src/edid.rs`. `edid.rs` keeps its Rust reader (what
  the Bravo one is held against, and the host tools' reader) and asks the kernel's when one
  is set (`edid::set_reader`, as the kernel starts, after its memory): `timings`, `is_hdmi`
  and `range_selectable` go to Bravo, and to the Rust only if the part couldn't answer (then
  it says why in the log). Everything else in `edid.rs` (`pick`, `rates_at`, the AVI
  infoframe, `hz_text`) stands on those three.
- **In the kernel now**: `bravo/` and `game/` (which `bravo/play.rs` stands on) are built
  in, `#[allow(dead_code)]`: only what runs a program made ready is used.
- **Checked.** `tools/bravotest`: the part in the standard form and right; read as Rust
  reads them, with machine code and without, on four EDIDs made as monitors have them
  (`edid::examples`, which `nvtest`'s two became, now shared: a TV, a 1440p gaming monitor,
  an old monitor with a name descriptor and an interlaced timing, an HDMI TV with HDMI's
  vendor block, the range bit, numbers there's no table for and a second extension that
  isn't CTA's), on each of them damaged at random a thousand times (bytes changed, cut
  short, made longer), and on the six real monitors' EDIDs this computer has from Theos's
  logs on real PCs (79 timings; in `~/.cache`, not in the repository).
  822 checks. The boot option `selftest=parts` does the same in Theos on the made ones and
  the computer's own monitor: in the test machine as a Raspberry Pi, "parts: edid ready in
  997 us, with 113056 bytes of machine code" and "4 of 4 EDIDs read the same in Bravo as in
  Rust"; as a PC, with the PC's machine code made on the Pi, "with 166044 bytes of machine
  code" and 4 of 4 the same. (The test machine shows no monitor of its own; the E6530's
  next log will have its panel's and a monitor's, `parts: edid ready`.)
- **Measured.** `bravotest engine` (Pi 4): an EDID read in 53 to 111 us in Bravo, against
  0.7 to 1.5 in Rust: 67 to 95 times as long. Machine code saves only a tenth: a profile has
  nearly all the time in the interpreter (its calls to `machine`'s bit words, records made,
  and the long `when`s aren't machine code yet). In Theos (the test machine, the debug
  kernel) 0.8 ms an EDID. The machine code is big for what it does: 113 KB on ARM and
  166 KB on the PC for 347 lines, and the bytes of the program carry a second copy of it.
  None of it matters for EDIDs; it does for the next parts, which wait for the compiler.

## What the EDID reader taught the compiler, and the alarms in Bravo (2026-12-19, last of the day)

The two things recommended after the EDID reader: what its profile said the compiler
lacked, and the next of the kernel's parts in Bravo.

**The compiler** (`lower.rs`; `bravotest ins` now marks each instruction that has machine code
of its own with `*`, and says how many of a function's have):

- **Comparisons of what instructions work out**: a comparison whose sides are a record's
  field, a `machine` word for bits, `min`, `max` or `abs` of whole numbers, or an item of a
  list of numbers (`bits_and(flags, 0x80) is not 0`, `o.hact is t.hact`) is worked out by
  instructions now, where it was left whole to the interpreter.
- **`min`, `max` and `abs` of whole numbers** are instructions (a move and a comparison);
  `abs` of the most negative whole number stops the program as the subtraction it becomes
  does, with the same sentence. Of numbers they stay as they were (a number that isn't one,
  NaN, makes them other than a comparison).
- **A record's fields** that instructions can work out are worked out into working places
  first, in order; the interpreter then only makes the record of them.
- **Lists written out in full** (every item a number, truth or text written out) are made
  once, as the program starts, among its constants, and shared where they're used (a list
  that's shared is copied before it's changed): the reader's tables built a list or two at
  every call.
- **A part's constants are kept between calls** (`run::call_keeping`): with the lists made
  once, every call had been making all of them first.
- **Copies of a function written in share their places**: each copy of a small function
  written into its caller had places of its own, which every call filled and emptied (the
  reader's `vic` had 108, for its 18 copies of `made`). The next copy of the same function
  (the same types in the same places) now takes the places of one that's over, and how many
  a function needs is found by turning it into instructions once to see: `vic` 23 places,
  `timings` 61 instead of 100.

Measured (`bravotest engine`, Pi 4): an EDID read in 41 to 67 us instead of 53 to 111 (38 to
61 times Rust, from 67 to 95); the unpacker and the Calculator as before (3.8 ms; 6 times
Rust). The machine code is a fifth smaller (89 KB on ARM, 126 KB on the PC, from 113 and
166). And the kernel carries it once now (`image.rs`: a program may say its machine code is
**kept apart**, giving only its length and a sum of its bytes; `from_bytes_apart` takes it
from wherever it's kept, and uses it only if it's the same): 114 KB in the kernel for the
EDID reader on ARM instead of 246. What's left is spread over the interpreter: records and
lists made, calls, and a few microseconds of making a frame for each call from Rust.

**The alarms, the second part** (`src/parts/alarms.bravo`, 160 lines), chosen before the
Settings.txt reader: that one is mostly glue around the 75 fields of a Rust structure, each
checked against a Rust table, so little of it would move; the alarms are all of
`src/clock.rs`, which is deleted. Clock.txt is read, written, and asked every minute which
alarms go off (`due`: the names to ring, and the file again if an alarm for just once
switched itself off) by the same Bravo for the desktop (`parts::Alarms`) and for the Clock,
which uses the file (`use "alarms"`; `player::BUILT` now carries the Bravo files a built-in
app uses, `Beside::Carried`, and `tools/bravotest` finds them for the apps' scripts among
`src/parts`). The Clock's own reading of Clock.txt is gone with it.

- Read exactly as the Rust read it, which `tools/bravotest` holds it against (the Rust kept
  there): on six Clock.txt files made the way the Clock writes them, with carriage returns,
  lines of other kinds, names with spaces, and numbers missing, too big, below nought or
  past a second colon, and on each damaged at random three hundred times; at each alarm's
  minute, the minutes either side and 7:00, on every day of the week (109,179 times asked),
  with machine code and without. The one difference the damaged files found was a carriage
  return at the very end of a file with no new line after it, which Rust left in the name;
  Bravo now has `\r` in texts (a carriage return, for files from elsewhere), and reads it
  as Rust did.
- `selftest=parts` rings two alarms at 7:30 on a Monday (one for just once, which switches
  itself off) and nothing at 7:30 on the Saturday after (the other is for weekdays).

## The days and the sky in Bravo: holidays, daylight saving, the towns, the sun and the moon (2026-12-20)

Four of the five pieces of Rust taken next (asked for: "the next 5 things of rust you would
recommend"), chosen because they're all logic behind a narrow way in, and none needs to be
quick: two parts, `src/parts/dates.bravo` and `src/parts/sky.bravo` (which uses the first).

- **The holidays** (`dates.bravo`, from `src/holidays.rs`'s 566 lines): every country's
  rules, Easter (Meeus/Jones/Butcher) and the Orthodox Easter, the UK's, Australia's and New
  Zealand's days off, each rule in the order the Rust matched them; `month_holidays` gives a
  month's at once. `holidays.rs` keeps the eighteen countries (Settings names them) and the
  last month asked for.
- **Daylight saving** (`dates.bravo`, from `places.rs` and `calendar.rs`): the US's change at
  2 in the morning (the hour that comes twice in November settled by which time the clock
  shows), the EU's, south-east Australia's and New Zealand's by the day. The desktop's
  clock moves by it (`check_dst`).
- **The sun and the moon** (`sky.bravo`, from `math/sun.rs`, which is gone from the
  mathematics core): NOAA's sunrise, sunset, noon and civil twilight, Meeus's moon, the
  Julian day, the phase that falls on a day, and the lines in words ("Sunrise 7:04 AM,
  sunset 4:32 PM", "Waxing crescent, 12% lit"). Bravo gained `asin` and `acos` for it (from
  `real`, as its `sin` and `cos` are, 48 of Theos's own words now).
- **The towns** (`sky.bravo`, from `places.rs`'s table): all 122, with their regions,
  latitudes, longitudes, time zones, kinds of daylight saving and the country whose holidays
  each keeps, as lists written out in full (made once: the compiler's lesson from the EDID
  reader). The latitudes and longitudes are kept to the decimal they're written with (Rust
  kept them in 32 bits), which moves a sunrise by well under a second. `places.rs` is now
  what the kernel asks of them: the towns and regions (kept once read), a town's country,
  its sun and moon on a day (`today`), the moon's phase on a day, the lines in words.
- **The Calendar** (running separately, with its own copies of `holidays.rs` and
  `places.rs` until now) asks Theos for a month's days (`call::DAYS`: for each day its
  holiday, the moon's phase on it and the sun's and moon's lines, for the town chosen in
  Settings, which Theos knows), and keeps the last month asked for. The Bravo `time` words
  (`moon`) take the phase's name from Theos (`about::MOON` carries its number).
- **Checked** against the Rust they replaced, kept in `tools/bravotest/src/reference`:
  every day's holiday from 1950 to 2149 in all 18 countries (1,314,882 days); daylight
  saving for all five kinds on every day of those years, and every hour of the three days
  round each of the US's change days, with the clock either way (422,845 times asked); the
  sun and the moon to the last bit over all 122 towns on the 1st and 15th of every month from
  2020 to 2030 (32,208 days: Bravo's arithmetic is written in the Rust's order, and uses
  the same functions of a real number), with their lines in words; the moon's phases over
  five towns through 2026; each town's country. And what `tools/mathtest` held the Rust to,
  now held against the Bravo (and taken out of `mathtest`): 33 holidays in 13 countries on
  their dates, PyEphem's sunrises and sunsets in Washington, London and Anchorage (worst
  0.11 minutes), the moon's part lit, its eight names. 841 checks. `selftest=parts` adds
  Thanksgiving 2026, the UK's Christmas day off in 2021, summer time's start in 2026 at 1
  and 2 in the morning, and the sun over Washington on midsummer's day.

## The keys in Bravo: the 40 keyboard layouts and what each key types (2026-12-20)

The fifth of the five (after the days and the sky): `src/parts/keys.bravo` turns every key
pressed into what it types, with the 40 layouts in `src/parts/layouts.bravo`.
`src/keymaps.rs` (782 lines of tables) is gone, and `src/keys.rs` is down from 224 lines to
141: what's left is the kernel's side, which layout is in use and the second one on
Alt+Shift, the state kept between keys (as a number for the apps too, through `call::KEY`),
and the clipboard.

- **What a key types** (`keys.bravo`, 230 lines, step for step as `Keys::feed` did): Shift,
  Ctrl, Alt, Caps Lock (only for a key with a letter and its capital), AltGr (the right
  Alt, where the layout gives it characters of its own; an Alt elsewhere), the 0xE0 mark
  before an extended key, the on-screen keyboard's mark (its keys type what they're
  labelled with, the US layout's), an accent that waits for its letter (with a space, or
  twice, the accent itself; the letter alone where Unicode has no such letter), Ctrl
  shortcuts by the key's Latin letter whatever the layout types, the number pad's own `/`,
  `*`, `-` and `+`. The state goes in and comes out as one whole number (the bits the apps
  already had), with the accent that waits as a text.
- **The layouts** (`layouts.bravo`): the scancodes, the names in Settings' order, each
  layout's 192 characters (48 keys at four levels), which keys take Caps Lock, which
  layouts have AltGr, the accents, and what each makes with each letter (483 of them).
  `tools/make-keymaps.py` now writes it, in the standard form, from xkeyboard-config by
  `xkbcomp` as before: run again, it makes the file byte for byte, so a new layout can still
  be added (at the end: Settings keeps the chosen one by its place). The lists are written
  out in full, so the compiler makes each once and the part keeps it from call to call.
- **Checked** in `tools/bravotest` against the Rust that typed them (kept in
  `tools/bravotest/src/reference`): every key, its release, Shift's, Ctrl's, Alt's and
  AltGr's, the 0xE0 and on-screen marks, in all 40 layouts, in every one of the 128 states,
  with each of the layout's accents waiting: 8,732,928 keys, the state after and what was
  typed the same for every one (`bravotest keys`, 4 minutes 41 seconds on the Pi; the usual
  run takes one state in nine). And the 22 checks `tools/edittest` made of the Rust, now made
  of the Bravo: a dozen layouts typed through, AltGr, accents that wait, two layouts, Ctrl
  shortcuts, the right Alt staying an Alt on a US keyboard, every layout typing its
  alphabet and the ten digits (864 checks). `edittest` still drives Writer and Spreadsheets
  by scancodes, now through `keys.bravo` itself (read and checked there, run as
  instructions): its 251 checks pass.
- **In the test machine**: `selftest=parts` types é on a French keyboard and à on the US
  international one (the accent first). As a Pi, the part read back in 3.6 ms with 32,588
  bytes of machine code (49,512 for the PC), and the three keys with the layouts' names
  took 144 µs. Writer, running separately, typed "aéê@1й" on a French keyboard with Russian
  as the second layout (q, 2, the circumflex then e, AltGr+0, Shift+1, Alt+Shift, q), and
  Ctrl+A on the Russian layout chose everything.

What the five moved: about 1,700 lines of Rust (`holidays.rs`' rules, `math/sun.rs`,
`places.rs`' table and sums, `keymaps.rs`, `keys.rs`' rules) are now Bravo, each part exact
against the Rust it replaced. Their machine code is large for what they do (the days 374,776
bytes and the sky 464,792 on ARM, against the keys' 32,588): long lists written out in
full, and functions long and branching, make long machine code, which is the compiler's to
make smaller.

## The SMBIOS reader in Bravo (2026-12-20, after the keys)

What the firmware says the computer is made of (the BIOS, the system and the motherboard,
the processor's socket, each memory slot: Settings > This PC, and the sensors' wiring by
the board's maker) is read by `src/parts/smbios.bravo`. `src/smbios.rs` keeps finding the
tables in memory (where the firmware's entry point is, mapping them, reading their
bytes) and the structure the rest of the kernel reads; where the entry point says the
tables are, everything in them, and the lines for the log are the part's. The Rust's
reading of them (`parse`, `string`, the entry point's two kinds) went to
`tools/bravotest/src/reference/smbios.rs`.

- **Step for step as the Rust**: each structure's type and length, its strings after it
  (ended by two zero bytes), the n-th string (anything that isn't a letter, figure, mark
  or space a "?", the spaces round it gone, the placeholders firmware leaves, "To Be
  Filled By O.E.M." and seven more, as nothing), the first socket with a name, a memory
  slot's size in MiB (or in KiB, or past 32 GB in four bytes further on), its kind (DDR3
  to LPDDR5) and speeds, the end at type 127. One difference, on purpose: an entry point
  saying the tables are at an address with its top bit set is taken as none (the Rust would
  have tried to map it).
- **Checked** in `tools/bravotest` against the Rust, on tables made as five kinds of
  computer's firmware lays them out: the test machine's (QEMU with EDK II, SMBIOS 3), a Dell
  laptop's (SMBIOS 2.7, two DDR3 sticks, a part number padded with spaces), an ASUS
  desktop's (SMBIOS 3.3, the system's names left as placeholders, the first socket too,
  two of four slots empty), a server's (a 64 GB stick by its extended size, one in KiB, one
  of unknown size, DDR5 and LPDDR5, a short structure of SMBIOS 2.3, names with letters past
  ASCII and a tab, a string asked for that isn't there, kinds of structure not read) and an
  old desktop's (SMBIOS 2.0, short structures, no end). Two of them are laid out so the Rust
  reads them into exactly what Theos's log said of the test machine as a PC and of a Dell
  Latitude E6530. Each made one is damaged at random a thousand times (5,000 tables), with
  machine code and without; and 1,617 entry points of both kinds, at places and sizes worth
  reading and not, and damaged. 881 checks.
- **In the test machine**: the part's log lines are the Rust's, letter for letter, as a PC
  and as a Pi; `selftest=parts` adds tables made in the kernel (a 64 GB DDR4 stick), read in
  202 µs as a Pi, and says what the computer's own said. Its machine code is 71,280 bytes on
  ARM and 100,702 on the PC.

## Shorter machine code, cheaper calls, and values made by Rust for machine code (2026-12-20, later)

The compiler's lessons from the parts. Measured with two new ways of looking:
`bravotest sizes FILE [aarch64|x86_64]` says how much machine code each function makes,
and `bravotest engine edid` calls only the EDID reader, a hundred thousand times, for a
profiler (`bravotest engine` also times a bare call from Rust and a key typed).

- **Ways back to the interpreter shared.** Each instruction that may go back had its own:
  for every register holding a value not yet in memory, the value and its kind written (three
  instructions on ARM), then the instruction's number given back. Now ways back that write
  the same registers share that code: each is two instructions (its number into a working
  register, a jump), and the shared code writes the registers, puts the kinds down with one
  load of the kind, and goes back with the number. The days' machine code 374,776 bytes on
  ARM to 280,984, the sky's 464,792 to 368,632, the EDID reader's 89,192 to 76,256.
- **Written in at most three times.** A small function was written into every call of it:
  the holidays' rules (`holiday`) call `same`, `nth_weekday` and `shifted` over a hundred
  times, and came to 9,144 instructions and 320 KB of machine code, for calls each made
  once. A function is now written into another at most three times outside its loops,
  unless it's no bigger than twelve statements and values; in a loop, as before. `holiday`
  is 2,649 instructions and 73 KB; the days 116,196 bytes, the sky 197,684, the EDID reader
  66,848. The bench programs and the unpacker take as long as before (the differences are
  within what one run differs from the next).
- **A call from Rust keeps its room.** Each call from Rust (as the kernel calls its parts)
  made a machine afresh: the constants copied, and the stack, the room for machine code's
  calls and the frames' list asked for and given back (16 KB grown and zeroed). Now they're
  kept with the constants (`run::Kept`, which `call_keeping` takes) and used again; a stack
  a deep call made bigger than a megabyte is let go of. A bare call: 1.74 µs to 0.39. The
  EDID reader on a TV's EDID: 41.7 µs to 27.1 (`is_hdmi`, which does little, 5.8 to 1.9).
- **Records, lists and constants made by Rust for machine code.** Machine code couldn't make
  anything that takes memory, so making a record went back to the interpreter, and the
  instructions after it (often giving it back) stayed the interpreter's. Now machine code
  calls a function of Rust's for it (`native::help`, its address handed over in the `Ctx`,
  so machine code made ahead of time for the kernel works too): a record, a list or a case
  made of values written out, places' values and constants, or a constant by itself. It
  checks everything it reads is there and that the memory is within what the program may
  take before whoever runs it is asked; if not, the interpreter does it, as before, and
  asks. What it takes is counted as the interpreter counts it. On ARM the frame's and the
  `Ctx`'s registers and the return address are kept on the stack across the call; on a PC
  the frame's and the `Ctx`'s, the stack put on sixteen. The EDID reader 3 to 11% quicker
  (on a 1440p monitor's EDID 51.7 µs to 48.5), a key typed 6.3 µs to 5.9.
- **All told**, the kernel's parts carry 546,072 bytes of machine code on ARM instead of
  1,057,368, and 736,507 on the PC instead of 1,415,940. In the test machine as a Pi, the
  days and sky checks of `selftest=parts` take 5.2 ms instead of 7.4. Everything in
  `tools/bravotest` passes with machine code and without (881 checks, every program held
  against the interpreter and checked to leave nothing held), the parts as a PC and as a
  Pi, and the Terminal's own test of machine code in an app as a PC.
- **What's left in the EDID reader's time** (by the profiler): calls whose answer is a
  record (`detailed`, `vic`), which machine code doesn't make because the place for the
  answer still holds the last one; adding a record to a list; and a value handed to a
  function written in being copied rather than moved. Those are next.

## Records for answers, records added to lists, and Rust letting go for machine code (2026-12-20, last)

The next lessons from the EDID reader, found by counting where machine code handed back
to the interpreter (a counter per instruction for a while, then taken out again) and
fixing the most frequent first. `bravotest engine edid`'s time an EDID, at each step:
33.5 µs, 29.0, 24.3, 21.8, 18.0, 17.7.

- **A call whose answer is a record.** Machine code called a function only when the place
  for its answer was a working place known to be empty; a name's place (the answer of
  `detailed` goes straight into `add_new`'s `found`, written in) is known only by its
  type. Now such a place is emptied first (one holder fewer), or looked at: if it holds
  anything but nothing, the call is the interpreter's.
- **A record added to a list.** `add` of something counted is machine code's: moved in
  from a working place, or one more holder of it from a name; a list adding itself is
  left to the interpreter.
- **`min`, `max` and `abs` of what functions give back**, and comparing (`is`, `is not`)
  anything whose type says it's a whole number, a number or a truth, a function's answer
  among them, are instructions now, not trees; the lowering knows the kind of each
  function's answer. Records, lists and cases with a sum or a call among their parts have
  those worked out into working places first, so Rust can make the rest for machine code.
- **Room made in a working place.** An instruction writing a whole number into a working
  place that held something counted on some way there (a loop's copy of a list, left by a
  `return` out of the loop) went back to the interpreter; now machine code lets go of what's
  there, or checks it holds nothing counted (two comparisons: the plain kinds are 0, 1 and
  2), and carries on.
- **Places nothing writes.** A place kept for a function written in that its copy didn't
  need (its parameter read where it was) has no type, and was "anything", which stopped
  machine code giving back from every function such a copy was in. It's `Kind::Nothing`
  now: nothing to let go of.
- **Rust letting go, and lists growing, for machine code.** The last holder letting go of
  something, and a list with no room for one more, went back to the interpreter. Now
  machine code has Rust do both (`help`, called keeping every register values are kept in,
  on the stack across the call): letting go through a piece of code for each place, shared
  by every instruction that lets go of it there, and gone to with the way back in a
  register; a list given room for twice as many, counted as the interpreter counts it.
- **Identical ways of giving back shared.** The holidays' rules give back a text from about
  three hundred places; each did the same, and now they're one piece of code. Without it,
  with the places above to let go of, `holiday` came to 1.3 MB of machine code, past what
  a short jump on ARM reaches, so the days and the sky had none at all and ran as
  instructions (the holidays check took 55 s instead of 7). `bravotest` now checks every
  part has machine code for both processors.
- **Going into machine code for at least three.** With more instructions having machine
  code, the interpreter went into it for two and straight out again in the bench's word
  counter, 9% slower; now a way in needs three in a row (following jumps), a loop going
  round in them, or a call.
- **Figures** (Pi, `bravotest engine`): the EDID reader on a TV's EDID 27.1 µs to 12.6 (39
  to 19 times Rust), on a 1440p monitor's 48.5 to 25.6, on an old monitor's 24.1 to 15.3, on
  an HDMI TV's 38.4 to 18.2; a key typed 5.9 µs to 5.2; the bench programs and the unpacker
  as before. More of each function is machine code now (`holiday` 2,570 of its 2,601
  instructions, from 1,941), so the parts carry more of it: 666,544 bytes on ARM, from
  546,072 (still well under the 1,057,368 of before the last round). A new test program,
  `tests/run/native_made.bravo`, goes through each of these (records given back into a name
  again and again, records added to lists, one held twice, a list shared elsewhere, a list
  of lists added to, cases, lists made of sums, `min`, `max` and `abs` of calls, a list
  grown to a thousand records, records let go of by their last holder); 889 checks.
- **Left:** a value handed to a function written in is still copied, not moved (moving
  needs to know the name isn't read again, which machine code doesn't follow for names
  yet); and the outermost call from Rust gives back through the interpreter, once a call.
  Next for the compiler: registers for a whole function, for the unpacker.

## Fields held through loops, steps written out, and shorter instructions (2026-12-20, after)

For the unpacker (`tests/engine/inflate.bravo`), whose time the profiler put three quarters
in one function, `block`: a fifth in its copying loop (bytes copied from earlier in what's
unpacked, about 55 of the processor's instructions a byte) and a fifth in reading a code.
`bravotest sizes` now says where each function's machine code begins, to put the
profiler's addresses to functions.

- **Shorter instructions everywhere.** A value's kind and a count of holders compared with
  a number written in the comparison, not loaded first; a record's field read and written
  through the register its fields' address is kept in, not copied to another first; an
  item's number less one with no check for going past the least whole number (the count
  it's compared with as a count catches that).
- **A step written out.** A `for` with no `step`, or one written out, has the instruction
  before its top put the step in its place, which nothing else writes while it goes round:
  machine code knows it, compares only against the end each round, and adds it as a number
  written in.
- **The copying loop.** A byte just read from a list of bytes by the instruction before
  (which nothing else comes to) fits in a list of bytes or bigger numbers without a check,
  and the list it was read from isn't checked again for being a list of bytes.
- **A record's fields held by a loop.** A loop with one way out, its condition (no call,
  `fail`, `return`, `leave` or `try` in it, nothing that waits), keeps each whole-number field
  of a record it uses only by such fields (read and set: not handed over, not set as a
  whole, not the loop's own name, not set by `let`, `have` or a case) in a working place of
  its own: read before the loop, written back after it. A stop ends the program, so nothing
  sees the record in between. Those places are whole numbers going round a loop, which
  machine code already keeps in registers. For `while`, `for`, `repeat` and `for each`; not
  in a program made to be stepped through, where what's looked at has to be where it is.
  The unpacker's `fill` (`while b.n <= 48 and b.pos <= count(b.data)`) is such a loop.
- **Figures** (Pi, best of five): the unpacker on the language guide 4.1 ms to 3.7 with the
  first three, then 3.5 to 3.6 (7 times Rust to 6); long runs 1.0 ms to 0.8; the interpreter
  alone 84 ms to 74 (it reads fewer fields too). The EDID reader and the bench programs as
  before. New checks: a `for` counting by one up to the greatest whole number and down with
  no step; bytes copied within a list and into lists of bigger and smaller numbers; a
  record's fields held through `while`, `for` and `repeat`, one used whole, a loop setting
  the record itself, one loop in another (`native_made.bravo`); and an item asked for by the
  least whole number in machine code (`native_least.bravo`). Every test program is also run
  made to be stepped through, where nothing is held apart, against the same expected
  output. 896 checks.
- **Left:** the decoding loop itself calls `read`, `take` and `fill`, which are written in
  only as the lowering reaches them, so the loop's look at what it uses sees calls and holds
  nothing; its fields stay in memory. Next: functions written in on the program's tree,
  before loops are looked at, so a loop sees what it really does; then the round counter and
  a record's fields' address kept in registers too.

## Six more parts in Bravo: Later.txt, People.txt, contacts, the sensors, the battery and spelling (2026-12-20, last)

Six pieces of the kernel that read, write or work something out, each moved into Bravo
whole and held step for step against the Rust it replaces (kept in
`tools/bravotest/src/reference/`). What touches the machine or the screen stays Rust.

| Part | In Bravo | Left in Rust |
|---|---|---|
| `later.bravo` | "Later.txt" (the big files an install left on the stick) read, written, and looked in for a file | copying them from the stick |
| `people.bravo` | "People.txt" read and written, the number for someone new, each person's files' names ("Notes-3.txt", their picture) and which files are someone's | asking who's using the computer, the PIN |
| `contacts.bravo` | vCard files read (versions 2.1, 3.0 and 4.0, as phones write them) and written; birthdays in words ("June 4, 1945 (81 today)") and read as typed | the Contacts window, the file |
| `hwmon.bravo` | which sensor chip an ID is (six families), which registers to read, and what their values mean: each family's formulas and the boards' names for the sensors | finding the chip, reading the ports it's told |
| `battery.bravo` | what the firmware's battery packages say (`_BIF`, `_BIX`, `_BST`), the charge, the time left, the health, and whether the computer is on its battery | running the firmware's code |
| `spell.bravo` | how far a typo is from a word (as keys lie on the keyboard), words' sounds, the spellings one edit away, sounds that may be swapped, and the suggestions' order | the dictionary and looking words up in it, the personal word list |

- **`parts::ask`**: the kernel asks a part by its name and a function's, with values (a
  whole number, a text, a list, a record by its name...), and gets one back. What's handed
  over is checked against the function's parameters' types before anything runs (the
  lowering keeps them now), records made by name; anything else is turned down. Each part
  is read and made ready the first time it's asked.
- **Apps ask too** (`call::PART`, 75): the Contacts app and every app's spelling (Writer,
  Text Editor, text boxes) compile the same `src/contacts.rs` and `src/spell.rs` as the
  kernel, and their asking goes to the kernel's parts. Only the functions listed for apps
  can be asked (four of the contacts', six of spelling's), with at most 8 MB; the answer
  comes back in the app's memory, the app asking again with more room if it didn't fit.
- **The host tools** that compile kernel files (`tools/edittest`, `tools/acpitest`, which
  runs `src/battery.rs` against other laptops' ACPI tables) have a stand-in for `parts::ask`
  (`tools/bravotest/src/host_parts.rs`): it compiles the part from `src/parts` and runs it.
  `acpitest` over the 92 laptops' tables says exactly what it said before, but for the
  firmware's own counters.
- **Checked** in `tools/bravotest` (`bravotest six` runs just these), with machine code and
  without: 2,207 Later lists, made and damaged at random; 1,657 People lists and 31 file
  names; 616 vCard files (80 as Theos writes them, 8 as phones and other programs do, from
  version 2.1 to 4.0, each damaged six times), 180 birthdays said and 38 read as typed;
  2,386 chip IDs and 19,200 readings (pretend chips' registers made at random, on four
  kinds of board); 51,240 battery questions; 364 words' suggestions and 2,912 other
  questions of spelling's. 914 checks in all.
- **What holding them against the Rust found.** The Rust's number for someone new went past
  what a 32-bit number holds when the highest used was the greatest one; Bravo's doesn't
  (the kernel keeps it within). A Later.txt size past the greatest whole number was kept by
  the Rust (as a 64-bit unsigned one) and is passed over now. And a fault of machine code's:
  `let id = f() or else -1`, for a name typed a whole number, left the name holding nothing
  for an instruction, which machine code, sure of the name's kind, read as a number. The
  lowering now puts what may be nothing in a working place first.
- **Spelling's one difference**: the spellings one edit away are worked out on a word's
  bytes, as the Rust did, and come back as texts. For a word with letters past ASCII (é,
  ß), an edit that splits a letter's bytes comes back with "�" in its place: no word, as
  before, but an edit of that edit (which the Rust might have made a word again) isn't the
  Rust's.
- **Figures** (QEMU as a Pi): each part made ready in 0.2 to 1.2 ms the first time it's
  asked; machine code later 13,052 bytes, people 33,300, contacts 54,744, sensors 102,580,
  battery 17,160, spelling 69,508 (on the PC 17,885, 45,730, 74,729, 141,022, 23,130 and
  94,652). `selftest=parts`, as a Pi and as a PC, checks each on something it should know,
  and that what an app hands over wrongly is turned down. In the Writer as a Pi, F7 on
  "teh" offers "the" first, as before. The six Rust files are 691
  lines shorter; asking (in `parts.rs`, `appabi.rs` and `user.rs`) took 338, which the next
  parts share.

## Seven more parts in Bravo: slips of the fingers, the search, Notes, the Calendar, the processor, the temperatures and the screen's brightness (2026-12-20, later still)

The six recommended after the last six, as seven files (the fuzzy matching is a part of its
own, which the search's and Notes' use). Each is held step for step against the Rust it
replaces (kept in `tools/bravotest/src/reference/`; `bravotest seven` runs just these).

| Part | In Bravo | Left in Rust |
|---|---|---|
| `fuzzy.bravo` | what was meant despite a slip of the fingers ("calender", "Jonh"): the edit distance with swaps, against a word or its start, "ph" heard as "f"; replaces `math::fuzzy` | nothing (Photos and Music ask it, a list at a time) |
| `search.bravo` | the words typed, and how well each file, person and note matches them in the Applications menu | the index of files, what opens each |
| `notes.bravo` | Notes.txt read and written, the notes' order (pinned, then newest), what the search box finds | the window, each note's title for its row |
| `calendar.bravo` | Calendar.txt read and written, which days an event falls on (once, every week, month, year; the 31st on the last day of shorter months, February 29 on the 28th), reminders due, the lines under the clock, whose birthday it is | the window; the clock's own day count (moved to `rtc.rs`) |
| `processor.bravo` | what the firmware's `_PSS`, `_PCT` and `_CST` mean (speeds, how they're asked for, idle states and how they're gone into), what the system tells the processor it handles, the cap for the speed control, what Settings shows, the log's line | running the firmware's code |
| `thermal.bravo` | which temperatures make sense, the log's lines, and each look every ten seconds: fans on past a level and off 2 °C below, sleep past a hot limit, turning off after two looks past a critical one, the processor held down a step at a time past a passive limit | reading the temperatures, switching the fans |
| `brightness.bravo` | the screen's brightness levels from `_BCL`, the one nearest to what's asked for | running the firmware's code |

- **Asked a list at a time.** The search, Photos, Music, Contacts' search box and the
  Applications menu hand every name over at once (`ranks`, `near_alls`) instead of one
  request each. Apps reach `calendar`, `notes` and `fuzzy` through `call::PART` like
  `contacts` and `spell`.
- **One new word in Bravo**: `words_in(text)` in the `data` sub-language, a text's words
  (runs of letters and figures in any alphabet), as Rust's `is_alphanumeric` splits them.
  The fuzzy matching needed it to be exact on names like "Zoë" and "李 小龍".
- **Checked**, with machine code and without: the fuzzy matching on the checks `mathtest` made
  of the Rust and 9,000 more (distances within every limit, typed words against names with
  slips and starts, letters past ASCII); the search's ranking 9,000 times; 635 Notes files
  (made, as odd lines can be, and damaged) with 2,540 searches; 535 Calendar files, 3,000
  dates' day numbers and weekdays from the year nought, 40 sets of events on every day of
  five years (73,080 days), and reminders at 2,400 moments; 3,000 sets of processor tables
  made and broken at random and 4,000 processors' capabilities; 18,000 looks at 300 sets of
  thermal zones, temperatures wandering about the limits; 10,000 brightness questions. 914
  checks in all. `acpitest` over the 91 laptops' tables says what it said before, but for
  times and the firmware's own counters.
- **A fault of machine code's, found by the checks.** When a function is written into
  another, what's handed to it was worked out into its parameter's place before the place
  had its type, so `low32(number_at(e.items, 1) or else 0)` let "nothing" into a place
  machine code took for a whole number, and read a pointer's bits as the speed's power
  (1,946,423,192 mW). The place has its type first now; `native_made.bravo` has the case.
- **A file that couldn't be read or made is never written over.** Holding the parts' answers
  up showed that if a part didn't answer (an app's request is at most 8 MB, and a fault
  would do it too), Contacts.vcf, People.txt and Later.txt, and now Notes.txt and
  Calendar.txt, would have been saved empty. Now each reader says when it couldn't read,
  nothing is saved over such a file, and a text that couldn't be made isn't saved.
- **Speed.** The edit distance was first written on one-letter texts: 5,000 names in 502 ms
  on a Pi 4, 20 times the Rust's 25 ms. On the letters' numbers (decoded from the text's
  bytes), its rows in one list: 128 ms, 5 times the Rust. What's left is calls (to `data`'s
  and `machine`'s words, and between functions, those handing a list to change most of all)
  going back to the interpreter: the compiler's next lessons. The search only looks for
  slips among names that don't match as typed, and a library of 5,000 files is a lot.
- **Figures** (QEMU as a Pi): each part ready in 0.04 to 1.2 ms the first time it's asked;
  machine code fuzzy 75,948 bytes, search 96,716, notes 128,620 (each with fuzzy's), calendar
  92,096, processor 26,324, thermal 10,376, brightness 3,140 (on the PC 102,661, 130,165,
  172,645, 127,345, 35,364, 13,939 and 4,292). `selftest=parts`, as a Pi and as a PC, checks
  each on something it should know (13.3 ms as a Pi). In the test machine
  the Calendar draws December with Bins out every Sunday and Rent on November 30, Mum's
  birthday says "46 years"; the desktop shows today's events under the clock; the menu finds
  the Calendar from "calender" and a note by its text; Notes finds "Garden plans" from
  "gardn" and saves through the part; Contacts finds Anna Forester from "forrester". The
  Rust is about as long as before: handing values over and the new guards took the lines the
  moved logic gave back (`math::fuzzy`'s 131 among them).

## What slows Bravo, measured; and five more parts: the firmware's devices and tables, the network's words, email's headers and the settings (2026-12-20, last of all)

### The compiler's next lessons, tried and measured

The fuzzy matching was 5 times slower than its Rust, and the guess was that machine code
going back to the interpreter was why: for Bravo's own words (`words_in`, `bytes_of_text`,
`contains`, `count` of a text), for calls that hand a list over to be changed, and for a
`return` of a list to a call the interpreter made. Counted (a counter for each instruction
for a while, taken out again), 5,000 names looked through ten times went back about 900,000
times: 200,000 returns of a list, 300,000 counts of a text, 300,000 of Bravo's words, and
100,000 places let go of whose kind wasn't known.

- **Tried:** `native::help` carrying out the words that only work a value out (`data`'s,
  and `machine`'s but the files and the computer's) and the words on texts, counted as the
  interpreter counts them; their parts worked out first; the kinds of their answers known.
  Going back fell from 900,000 times to 320,000, and the time didn't change: 130 ms before
  and after. Typing a key with the keys in Bravo was 5% slower (5.5 µs to 5.9), from the
  words on texts done by `help` and from knowing their answers' kinds. Calls handing a list
  over to be changed were no slower than calls handing values (1.45 s against 1.50 for the
  bench).
- **Kept** (each costs nothing measured): a whole number or number written with a minus
  sign is a constant (`-1` was worked out each time), and the answers of the words Bravo
  itself does (`data`'s, `machine`'s) have known kinds, so a place holding one is let go of
  in machine code.
- **Taken out again:** the rest. A profile of the bench found where the time is: making and
  letting go of values. Machine code is under 3% of it. Asking for memory and giving it back
  is a fifth, a tenth is `bravotest`'s own count of memory (an atomic sum each time, which
  the kernel doesn't have), and every list and text is two pieces of memory, its count and
  its items. So the next lesson for speed is values themselves: one piece of memory for a
  short list or text, and fewer made at all. Compiler work on machine code alone won't close
  this gap.

### Five more parts in Bravo

| Part | In Bravo | Left in Rust |
|---|---|---|
| `devices.bravo` | EISA IDs, what kind of device the IDs make one (lid, buttons, a HID-over-I2C touchpad or touch screen), the resources a device lists (`_CRS`: its I2C bus, the GPIO pin or interrupt it calls with, a range of memory, a PCI link's IRQ), the touch-screen guess, the built-in screen's brightness control first, where each PCI device's interrupt pins go (`_PRT`) and the log's line | running the firmware's code, looking its names up |
| `tables.bravo` | the RSDP, the root table's pointers and each table's length; the MADT's I/O APICs, ISA overrides and routes, local APICs, the GIC and the cores; the HPET, the ACPI timer, ECAM, the serial port, PSCI, the DSDT's place, which Raspberry Pi, RP1's place | mapping the tables' memory (the list of tables now worked out once) |
| `network.bravo` | what a network card is called (makers and models by PCI ID), "WiFi.txt" read and written | everything a card does |
| `mail.bravo` | a message's headers (folded lines joined), words in them in any character set (`=?charset?B?..?=` and `?Q?`), who it's from as a name, its date as a moment (any time zone), each part's type, encoding, character set, boundary and file name (RFC 2231's too), names for attachments without one and made safe | the bytes: mailboxes, parts, base64 and quoted-printable bodies, attachments |
| `settings.bravo` | Settings.txt read (every choice checked), written, and made for a new computer (bigger text on a very big screen) | the settings as the kernel reads them; the lists Settings shows, whose lengths it hands over (`Lists`) |

- **`parts::ask` takes `list of byte`**, a byte each, from a list of whole numbers from 0
  to 255, and gives one back the same way: the firmware's tables (a DSDT can be megabytes)
  aren't sixteen bytes an item on their way in.
- **The firmware's tables are read through Bravo at start**, before anything else runs: on
  a PC the part finds the I/O APIC, the HPET and the ACPI timer the timer is measured
  against; on ARM the serial port, the interrupt controller, the cores and PCI's
  configuration space. A part made ready that early isn't timed (`cpu::us_known`): on a PC,
  measuring the clock then would wait for timer ticks that hadn't started (the first test
  boot stopped there).
- **Mail asks the kernel's part** through `call::PART` for a message's headers, then each
  part's (`message`, `part_head`, `default_name`, `safe_name`), and keeps who it's from as a
  name (worked out once, not each time a row is drawn). `tools/mailtest`, which hadn't built
  since Mail moved to `apps/tools`, builds again, with `tools/bravotest`'s stand-in for the
  parts.
- **Checked** in `tools/bravotest` (`bravotest five`), with machine code and without: 3,000
  IDs, 2,000 lists of IDs and kinds, 3,000 resource templates (made as firmware writes them,
  a third damaged), 2,000 touch-screen guesses and backlight orders, PCI routes and their
  lines (24,113 asked); 3,000 MADTs (a third damaged) with every ISA route, and 3,000 each
  of the other tables at lengths round where their fields are, RSDPs, root tables, Pi
  headers, 300 DSDTs (102,300 asked); what 984 cards are called, and 1,050 WiFi.txt files;
  2,400 header blocks as mail programs write them, damaged too; 1,200 settings files and
  630 screens' sizes. 950 checks in all. Against the Rust it replaces, `acpitest` over the
  91 laptops' tables says what it said before (but for times and the firmware's own
  counters), and `mailtest` over real .eml and .mbox files gives the same names, subjects
  (German, French, Japanese), dates and attachments, to the byte.
- **What holding them against the Rust found.** The Rust read the DSDT's place from bytes 40
  to 43 of the FADT however short it was: a FADT of fewer than 44 bytes would have stopped
  the kernel at start; Bravo says there's no DSDT. Mail stopped on a time zone whose first
  letters cut a letter in two ("+aé0"; 4 of the 2,400 blocks). Bravo calls a date with a
  number of ten figures or more unreadable (0), where the Rust worked on and ran past what
  its numbers hold.
- **Nothing written over that couldn't be read**, as with the last parts: WiFi.txt, and the
  settings (a settings file the part can't read keeps every settings file as it is, this
  start).
- **In the test machine**: both kernels start with their tables, devices and settings read
  in Bravo, and `selftest=parts` checks each of the five on something it should know (6.0
  ms as a Pi). Mail opens a message with its subject in German, French and Japanese read by
  the part; `selftest=people` writes each person's settings through it. (That selftest had
  failed since Notes became an app of its own; it reads the desktop's copy of the notes now,
  as the search does.) Ready as a Pi in 0.4 to 1.6 ms; machine code devices 50,728 bytes,
  tables 49,528, network 26,732, mail 170,364, settings 38,012 (on the PC 67,346, 67,688,
  35,167, 227,476 and 52,160).

## Values, measured as the kernel runs them; lists that start with room (2026-12-20, night)

The first of six bigger pieces: what Bravo's values cost, since the last account found the
time "in making and letting go of values". Measured again, that was only partly so.

### Measured as the kernel runs

`tools/bravotest` counts every piece of memory taken and given back (an atomic sum each
time, to check programs let go of what they take); the kernel counts nothing of the kind.
`bravotest engine` now counts nothing while it times, and times the fuzzy matching as well
(5,000 names, as `bravotest seven` holds it against the Rust). The fuzzy matching went from
128 to 134 ms to 122 ms; the key, the EDID reader and the unpacker moved less than their own
noise (5.6 to 5.7 µs, 12.2 µs, 3.7 ms). Rust's fuzzy matching went from 24.5 ms to 19.4, so
Bravo was 6.3 times Rust there.

### What the four make, counted

Counted for a while in `Counted::new` and the allocator, by kind and by length, then taken
out again:

| | Pieces of memory | Made bigger | Values made |
|---|---|---|---|
| A key typed | 4 | 0 | a text and a list of 4 to 7 |
| A TV's EDID read | 22 | 1 | 6 lists or records (2 empty), 3 lists of bytes |
| 5,000 names looked through | 209,989 (42 a name) | 85,142 (17 a name) | 35,001 texts (nearly all 4 to 23 letters), 49,995 lists (39,995 made empty), 19,997 lists of bytes |
| docs/language.md unpacked | 171 | 202 | 62 lists, texts and lists of bytes, and 30 others |

None was copied to be changed: a value about to change was always its holder's own.

### Where the time goes, profiled

`perf` at 4,000 samples a second on a Pi 4, nothing counted:

| | Machine code | Memory taken, given back, made bigger | The interpreter, `help`, the call |
|---|---|---|---|
| 5,000 names looked through | 35% | about a quarter | about a fifth |
| A TV's EDID read | 29% | about an eighth | about a quarter |
| A key typed | 8% | about a sixteenth | about seven tenths |

The last account's "machine code is under 3%" counted machine code an address at a time;
taken together it's the biggest single share. The unpacker takes almost no memory at all, so
its 6 times Rust is all machine code. A key is mostly the interpreter: the keys' part
compares texts, which machine code leaves to it.

### Changed, and kept

- **An empty list starts with room for eight** with its first item (it was four, then
  eight, sixteen...), in the interpreter (`run::push_own`) and for machine code
  (`native::help`); the memory counted against a program for it is as before. Most lists
  made empty get more than four items: the fuzzy matching's lists were made bigger 45,147
  times instead of 85,142.
- **A call's places are made in one sweep and let go of in one** (`run::places`,
  `run::let_go_down_to`): a place holding a number, a truth or nothing owns no memory, so it
  isn't let go of on its own.

| | Before | After | Rust |
|---|---|---|---|
| 5,000 names looked through | 122 ms | 110 ms | 19.4 ms (5.7 times) |
| A TV's EDID read | 12.2 µs | 10.7 µs | 0.6 µs |
| An HDMI TV's EDID | 17.7 µs | 14.7 µs | 0.7 µs |
| A key typed | 5.6 to 5.7 µs | 5.2 µs | |
| docs/language.md unpacked | 3.7 ms | 3.7 ms | 0.62 ms |

### Left, and why

- **A list's count and items in one piece of memory** would halve the pieces (the fuzzy
  matching's 42 a name to 21) and save at most half of its quarter, but every piece of
  machine code that reads a list's items, and the way a list grows under it, would change.
  The machine code itself is the bigger share.
- **Short texts inside the value itself** (16 bytes hold 14 letters, enough for nearly every
  word the fuzzy matching makes) would change every word of Bravo that reads a text.
- So the next work for speed is the machine code itself (the unpacker, a third of the fuzzy
  matching) and texts compared in machine code (most of a key).

## Notes, Contacts and the Calendar in Bravo (2026-12-20, night)

The second of six bigger pieces: three of Theos's everyday apps, 1,900 lines of Rust windows
(`notes.rs`, `contacts.rs`, `calendar.rs`, run in `apps/tools`), are Bravo apps now, as the
Calculator, the Game Studio and the Clock were before them. Their files were already read
and written by the kernel's parts in Bravo; now the windows are Bravo too, and use those
same parts directly.

| App | Bravo, lines | Made ready (Pi test machine) | Rust taken out |
|---|---|---|---|
| Notes (`notes_app.bravo`) | 810 | 143 ms | 432 lines of `notes.rs` |
| Contacts (`contacts_app.bravo`) | 859 | 182 ms | 476 of `contacts.rs` |
| Calendar (`calendar_app.bravo`) | 976 | 165 ms | 535 of `calendar.rs` |
| The box all three write in (`writing.bravo`) | 456 | | |

And 257 lines of `apps/tools`, which ran the three windows: 1,700 lines of Rust in all.

### What Bravo gained for them

- **`writing.bravo`**, the box all three write in, in Bravo: lines broken to fit at spaces
  (anywhere in a word too long for a line), the caret by the arrows, Home, End and a press,
  Enter, Backspace, Delete, Ctrl+V and Ctrl+C, kept in sight as it goes; and Notes'
  checklists (a line starting `[ ] ` or `[x] ` shows a box, pressed to tick it; Enter
  starts the next item). The lines are worked out again only when the words or the width
  change.
- **Reading aloud** (`use sound`): `say(words)`, `saying()`, `stop_saying()`, in Theos's
  voice as Read aloud reads a document.
- **A day as the calendar has it** (`use time`): `holiday_on`, `moon_change_on`, `sun_on`,
  `moon_on` (Theos knows the town: `call::DAYS`, one month at a time, kept).
- **Three new things a window can say**: `scrolled x, y, steps does` on a canvas (the wheel,
  where the pointer is and how far; turns before the app has heard of them are added up),
  `opened place does` (Theos opening the app at one of its things: the Applications menu's
  search finds a note or a person and opens it), and `closing does` (what's done as the
  window is closed, before the app ends; two seconds at most). An opening asked for before
  the app has described its window waits until it does. In `tools/bravotest`'s scripts:
  `wheel X Y STEPS`, `open N`, and `[closing]` before the window closes.
- **A person's own files**: a built-in app's files written with `~` before them in `BUILT`
  are each person's own (Notes.txt, Contacts.vcf, Calendar.txt), read and written through
  Theos's own-file calls; the Clock's Clock.txt stays the computer's.

### What was found on the way

- **A name taken for itself**: Theos ran a built-in app under its own name, so Notes'
  `use "notes"` (the kernel's part) was taken to mean Notes itself, and nothing in the part
  was found. Built-in apps run under no file name of their own now, and their files are
  named `_app` so that `bravotest` (which finds what's used beside the program) can't
  confuse them either.
- **Names two files had both**: the fuzzy matching's `letters` (the graphics word for the
  letters' size), the calendar part's `weekday` (`time`'s word), and its `Birthday` record
  and `figures` (the contacts part's), each renamed in the part (`letter_codes`,
  `weekday_of`, `BornOn`, `figures_upto`), with the kernel and `bravotest`'s checks.
- **Notes' colours ran under its Checklist button** in its usual 640-dot window (the six
  colours reached 364 dots across, the button began at 220). In Bravo the colours have a row
  of their own when there isn't room beside the buttons.
- **Undo** is the apps' own now, as the Clock's is: a bar with Undo, or Ctrl+Z, for ten
  seconds after a note, a person or an event is deleted (it was Theos's notice's Undo).
- **The kernel keeps only what the desktop reads**: `notes.rs`, `contacts.rs` and
  `calendar.rs` are down to reading the files for the search, the birthdays and the
  reminders; apps may no longer ask the notes, contacts and calendar parts through
  `call::PART`, since no app needs to.

### Checked

- `tools/bravotest`: each app driven by a script (`tests/apps/notes_app.in`,
  `contacts_app.in`, `calendar_app.in`): notes made, typed in, checked, pinned, searched,
  coloured, deleted and brought back, saved after typing stops and as the window closes;
  people added (a name needed, a birthday typed as 6/4/1945, one that isn't a date turned
  down), changed, deleted and brought back; events made with a time, how often, a reminder
  and a colour, changed, deleted and brought back, the days gone through by the arrows and
  the wheel, the holidays on their days. Every file written is held against what it should
  be, with machine code and without. A test app for the new words (`tests/run/app_wheel`)
  and programs turned down for them (`tests/reject/app_keys`). 971 checks.
- In the Pi test machine, on a library with real notes, people and events: each app
  opened, a note typed and saved by itself, a search, the window closed (Notes.txt read back
  from the disk with what was typed), an event made by a day pressed twice (Calendar.txt
  read back), the Applications menu's search opening Notes at "Garden plans" and Contacts at
  Ben Miller, and `selftest=people` (each person's own files). The PC's kernel likewise.

## The spreadsheet's formulas in Bravo (2026-12-21)

The third of six bigger pieces: the formula engine Spreadsheets works with, and Writer's
table formulas too, is Bravo now. It was the biggest piece of Rust in the documents code:
the reading of formulas and some 270 functions, from SUM to XIRR, NORM.INV, MINVERSE and
SUBTOTAL (`formula.rs` and `formula_more.rs`), with Goal Seek's search, the fill handle's
patterns and the functions' help beside it.

| Piece | Bravo, lines | Rust taken out |
|---|---|---|
| Reading formulas, references, the first 33 functions (`formulas.bravo`) | 2,079 | 1,993 lines of `formula.rs` |
| Lookups, dates, text, statistics, money (`formulas_more.bravo`) | 2,179 | 912 of `formula_more.rs` |
| Maths, bases, Roman numerals, times, holidays (`formulas_extra.bravo`) | 1,735 | |
| Matrices, fits, the distributions, where a sum comes to nought, Goal Seek (`formulas_maths.bravo`) | 990 | 388 of `math/stats.rs` and `math/solve.rs` |
| The fill handle's patterns (`sheet_fill.bravo`) | 336 | 109 of `fill.rs` |
| The functions' help, and what's being typed (`sheet_help.bravo`) | 393 | 298 of `fnhelp.rs` |

3,700 lines of Rust out, and 393 in: `formula.rs` is now only the handing over (the
workbook in, every formula's value back, made ready once, with machine code where the docs
program can make some). `fill.rs`, `fnhelp.rs` and `goal.rs` keep the sheet's side: the
cells taken and put back with their styles, formulas moved, the help handed to the window,
the answer put in. The Bravo is twice as many lines as the Rust: the Rust was dense, a
`match` arm to a line, where Bravo says each step on its own line.

### Held to the bit

`tools/doctest formulas` holds the Bravo engine against the Rust one, kept in
`tools/doctest/src/reference/` (with the Rust Fill, help, statistics and root-finding):

- 586 formulas, each as words and each in a cell of a workbook of numbers, words, truths,
  dates, blanks and tables over three sheets: every value the same to the bit (599 formula
  cells).
- 592 fills: 72 blocks (numbers, dates by days and by months, numbered words, day and month
  names in each way of writing them, words, formulas, gaps), each carried each of the four
  ways, by one cell and by four, beside another block: the sheets after the same.
- 3,103 help checks: the table, the kinds, the names found for every start of every name,
  and what's being typed at every place in 24 formulas.

All with the engine run as instructions, and again with machine code (`formulas native`).
The rest of `doctest` (369 checks, Goal Seek's among them) and `edittest` (251) pass on it,
and mathtest's checks of the bell curve's inverse moved to `doctest`, on the Bravo.

### What Bravo gained for it

- **`use maths`**, a sub-language of the functions numbers need beyond the built-in ones:
  `exp`, `ln`, `log10`, `atan`, the hyperbolic functions and their inverses, `erf`,
  `erfc`, `log_gamma`, rounding to a whole number each way (`rounded`, `rounded_down`,
  `rounded_up`, `truncated`, giving numbers, so a number too big for a whole number stays
  one), `finite`, `decimals(n, places)` (a number written with so many decimals, as Rust
  writes it) and `divided(a, b)` (a division that may be by nought, giving infinity or "not
  a number" as the sheet needs, where `/` stops the program). All from Theos's own `real`
  maths, so the same bits on the PC and the Pi.
- **`alphabetic(words)`** in `use data`: whether every letter is a letter in any alphabet,
  as a cell's column letters must be.

### What was found on the way

- **The sum of nothing is −0** in the Rust the engine was held to (an empty sum starts at
  −0.0 on this Rust), and answers built on an empty sum carry it. The Bravo starts its sums
  at −0 too: held to the bit, a different nought is a different answer.
- **Rust's `as i64` holds a number to what 64 bits hold**, where Bravo's whole numbers stop
  a program when they'd go past; the dates' and the bases' functions say what Rust did
  (`saturated`), and dates past any calendar are held to a thousand million million days.
- **Every formula made the list of all 270 function names** to look its functions up in
  (`known()`) and went through it name by name: 194 ms of the workbook's time became 110
  ms without it. The names are three tables now, written out in full, made once.
- **Formulas read again at every change**: working a workbook out reads every formula, and
  reading was half the time. The engine now hands back what it read, the docs program
  keeps it for the next working out, and only formulas that have changed are read again
  (the ones no longer in the workbook are let go). Goal Seek reads the workbook's formulas
  once for all its tries, where it read them at every try.

### How fast

On the Pi test machine, the A/B workbook (599 formula cells, many of them matrices,
distributions and money's searches), each working out:

| | Machine code | As instructions |
|---|---|---|
| Rust | 3.8 ms | |
| Bravo at the start of this piece | 194 ms | 226 ms |
| Bravo, every formula read | 115 ms | 119 ms |
| Bravo after an edit (formulas read before kept) | 47 ms | 49 ms |

Twelve times the Rust after an edit, about 80 µs a formula: a household budget of a hundred
formulas is worked out in 8 ms here. Machine code covers 75% of the engine's instructions
(`COVER=1 doctest formulas native` lists what it doesn't, function by function), but
gains little: most of the time is in what both share, the comparing of texts (the function
dispatch goes name by name through up to 270), tables and the making of records. The ways
on: dispatching on a number given each function name as the formula is read, reading
formulas by their bytes rather than a text per letter, and Bravo's machine code doing more
of records and texts itself (`LOOP=1` works the workbook out 200 times, for a profiler).

The engine is made ready (read, checked, made into instructions and machine code) the
first time a docs window needs a formula worked out: 189 ms on the Pi test machine with
machine code, 107 without. Theos's own programs made ready when Theos is built (on the
to-do list for programs over 50 ms) would take that away.

### Checked in Theos

In the Pi test machine, on the editors' test library: the Excel household budget opened
with its three sheets' formulas worked out (Left over by month, totals, averages and the
best month by INDEX and MATCH; ages by YEAR and the days people were born on by TEXT's
"dddd"; means by ROUND and AVERAGE, Pass or Try again by IF, and those passed by COUNTIF);
`=SUM(` typed with the help showing SUM's arguments, the first in bold, and the sum shown
when the bracket was closed; and Mon carried down four rows by the fill handle to Fri.

## Songs' tags and photos' EXIF in Bravo (2026-12-21)

The fourth of six bigger pieces: what a song file says about itself (title, artist, album,
year, track, disc, genre, comment and its cover) and what a photo's EXIF says (when it was
taken, which way up it goes) are read by a kernel part in Bravo, `src/parts/tags.bravo`:
ID3v2 (2.2, 2.3 and 2.4, with unsynchronisation, extended headers and frame flags) and ID3v1,
Vorbis comments with their pictures (FLAC, Ogg Vorbis, Opus and Ogg FLAC), WAV's LIST/INFO,
AIFF's and CAF's information, MP4 metadata (M4A and videos), JPEG EXIF and TIFF orientation.

| | Lines |
|---|---|
| `tags.bravo` (the genre list a line each, as the standard form writes it) | 1,585 |
| Rust taken out: `media/tags.rs` (610 to 102), `image::exif_date` and `imgfmt`'s orientation readers | about 700 |
| Rust put in: asking the part (`media::tags::asked`) | about 110 |

The menu's search (in the kernel), Music, the Sound Editor, Photos, picture reading
everywhere, and the docs program's PDFs and Writer ask it; `image::exif_date`,
`imgfmt::jpeg_orientation` and `tiff_orientation` keep their names and ask it too.

### A part that reads files without reading them

A kernel part reads no files: it's handed what it works on. But a song's tags can be
anywhere in it (a WAV's after its sound, an MP4's `moov` after its video, ID3v1 in the last
128 bytes), and the Rust read pieces of the file as it went. So the part works from the start
each time with the pieces it has been given, and when it needs bytes it hasn't, it stops and
says which (`wanted` at, length); the asking side reads them and asks again. Each read is the
one the Rust made, so a file that ends early or a read that fails is met at the same place.
An MP3 takes three or four askings; the most any song took was 90 (a WAV of many chunks).
A photo, in memory already, is handed in blocks of 16 KB as they're needed: one asking for
nearly every JPEG.

For apps, a list of bytes now crosses `call::PART` as bytes (`Val::Bytes`: a length, then
the bytes), where it was a whole number of nine bytes each: a 500 KB tag would have been
4.5 MB each way. Bravo's `use machine` gained `bytes_at(bytes, place, count)`, some of a list
of bytes as a list of its own (none to all of them), as `text_at` makes a text of them.

### Held to the Rust, and what the Rust crashed on

`tools/bravotest tags` (also in the full run) holds the part against the Rust it replaced
(`src/reference/tags.rs`):

- 1,500 songs made of every kind (ID3 of each version with texts in each encoding, comments,
  pictures, unsynchronised, compressed frames; FLAC blocks; Ogg pages across packets and
  other streams' pages between; WAV, AIFF and CAF chunks; MP4 boxes with 64-bit sizes and
  `moov` before or after the sound), and the songs in this computer's test libraries; each
  damaged at random four times; a third read again with reads failing: 10,834 readings, every
  one the same (3,758 of them with tags).
- 2,000 JPEGs made by cameras' rules (EXIF in either byte order, dates in range and out,
  every way up, fill bytes) and the test libraries' photos, each damaged three times, and
  each one's TIFF structure on its own (as a WebP's or a raw file's): 8,512 JPEGs, every date
  and way up the same.

**The Rust crashed on 226 of the damaged songs**, every one in `ogg_comments`: an Ogg page
whose laces promise more bytes than the file still has made it slice past the end. In the
kernel that is a crash screen, from the menu's search indexing someone's cut-short `.ogg`.
The part stops on the same files, and the song is just shown without tags. Making two
deliberate mistakes in the part (where a date's fourth letter ends, and the orientation's
tag number) made both checks fail.

### How fast

On the Pi test machine, the test libraries' 125 songs read from memory: Rust 2.6 ms, Bravo
59 ms with machine code (about half a millisecond a song; a library of a thousand songs is
read in about half a second, each time Music opens). Made ready in Theos in 8.2 ms.

The part is big: 763 KB of machine code on ARM (1.05 MB on the PC), the most of any part (the mail part's is 170
KB; all of them together 2.5 MB, in a 38 MB kernel), about 60 bytes an instruction, with its
small functions written into their callers. Smaller machine code is the compiler's next
work, not this piece's.

### Checked in Theos

In the Pi test machine, on a library of the seven demo songs (MP3, M4A, Ogg Vorbis, Opus,
FLAC, each tagged and with its cover) and three photos, one given an EXIF turn of a quarter
and a date of 4 July 2019: Music listed every song with its title, artist and album, and the
album's cover on its Albums tab (through `call::PART`); Photos put the turned photo under
July 2019 and turned it; the Applications menu's search (the kernel's copy of the part)
found "Canon in D, Song, Johann Pachelbel" for "pachelbel", a name only in the Ogg file's
comments. The PC's kernel likewise.


## The FAT family's reading in Bravo (2026-12-21)

The fifth of six bigger pieces, reading first: what the bytes of a FAT12, FAT16, FAT32 or exFAT
volume say is worked out by a kernel part in Bravo, `src/parts/fat.bravo` (564 lines): whether
a boot sector is one, the volume's geometry and label, a folder's entries (FAT's long names
with their checksum and short names with Windows' small-letter marks, exFAT's sets of File,
Stream and Name records), and where a file's chain of clusters goes. Theos storage is exFAT,
so every file anyone opens in Theos is now found through it, as are USB sticks, SD cards and
the boot partition.

The Rust keeps what moves bytes: reading sectors through the volume's cache, reading a
file's clusters (runs of neighbouring ones in one command), the walk-on for a fragmented file
read in parts, contiguous exFAT files (simple sums), and all the writing ("Copy to USB",
Theos storage), which has its own copy of the long-name walk to find the records it changes.
About 270 lines of reading Rust went out of `fs/fat.rs` and `fs/exfat.rs`, and 160 of asking
came in.

### A chain a sector at a time

A file's clusters are a chain through the FAT, one entry each. The Rust read the entries one
at a time through the sector cache. The part is handed the rest of the FAT sector the next
entry is in, follows the chain as far as that sector goes (128 clusters of FAT32 in a 512-byte
sector), and says where it got to and whether the chain ended; the Rust hands it the next
sector. So the same sectors are read as before, in the same order, and a one-cluster file on a
USB stick doesn't make it read more of the FAT than it did.

### Held to the Rust

`tools/bravotest fat` (also in the full run) compiles the readers as they were
(`src/reference/fat.rs`, `exfat.rs`) and as they are now, side by side, over a stand-in for
the rest of the file systems' code (`fsshim.rs`), and reads every volume both ways:

- 36 volumes made: FAT12, FAT16 and FAT32 (formatted by the test as a PC formats them, FAT32
  as Linux makes small ones, a label in the root folder now and then) and exFAT (formatted by
  Theos's own formatter, with 512- and 4096-byte sectors), filled by Theos's own writers with
  files and folders under every kind of name (long, short, small letters, accents, Japanese,
  emoji, dots), files deleted and more added after so later ones are scattered;
- each damaged six times (bytes changed in the boot sector, the FATs and the first folders
  mostly, and anywhere, sectors cleared);
- the disk images on this computer (the test libraries, the release image's partitions).

For each: whether it's FAT or exFAT, what mounting it says (kind, label, size), every
folder's entries four deep (names, sizes, first clusters, whether in a row, where their
records are, times), and sixty files read whole and in three parts. 258 volumes, 4,017
entries and 12,803 reads, every one the same. Changing two things in the part on purpose (a
small letter in a short name, the length of an exFAT name) made it fail on both.

### How fast

On the Pi test machine, with the part's machine code as the kernel runs it (`bravotest fat`
times it):

| | Rust | With the part |
|---|---|---|
| A FAT32 folder of 1,000 long-named files listed | 1.44 ms | 13.1 ms |
| An exFAT folder of 1,000 files listed | 1.40 ms | 9.3 ms |
| A FAT32 file of 8,192 clusters read (its chain followed) | 4.19 ms | 4.00 ms |
| Every test volume above, all read | 589 ms | 731 ms |

Reading is as quick as it was: a sector of the FAT a call is little to ask. Listing is
about 10 µs an entry, a millisecond for a folder of a hundred. The part's own work on that
folder of 1,000 was 38.6 ms at first, 17.4 ms and then 11.0 ms after these changes: the
2- and 4-byte numbers and the bit tests are now worked out from the bytes themselves rather
than asked of `use machine`'s words (each a call out of machine code), a long name's letters
are decoded where they are in the folder rather than copied into lists and sorted, and its
pieces (nearly always last first) are read backwards rather than sorted. Handing a name in
the making to a small function as one record with its bytes inside was tried and was slower
(Bravo still copies a value handed to a function written into its caller); three plain
values handed to it are what's kept.

### Checked in Theos

In the Pi test machine, with Theos storage (exFAT) holding the demo songs and photos and a
disk made as a PC with Windows makes one (a FAT32 boot partition and a FAT32 data partition)
plugged in by USB: Files listed Theos storage and found both FAT32 partitions with their
labels ("ESP", "WINDOWS"), went into WINDOWS, Users and Someone, and the photo there
(2400 by 1600) opened in Photos, read whole through its chain; Music listed the songs from
Theos storage and played one, read a piece at a time. The part was ready in 1.1 ms, with 89
KB of machine code (124 KB on the PC). The PC's kernel likewise.

## The ACPI interpreter in Bravo (2026-12-21)

The last of six bigger pieces: the firmware's own code, the AML in a computer's DSDT and
SSDTs that Theos runs for the battery, the lid, the buttons, the screen's brightness, the
processor's speeds and idle states, the temperatures and fans and the PCI interrupt routes,
is run by a kernel part in Bravo: `src/parts/acpi.bravo` with `acpi_values.bravo` and
`acpi_fields.bravo` (3,281 lines). They take the place of `src/aml/interp`'s `run.rs` and
`field.rs` and most of the rest (2,431 lines of Rust, of which 565 are left).

### How it's split

The part holds the whole interpreter as one value, handed to it and given back by each
call: the namespace (a table of each name's path to its object), the objects themselves in a
list (where the Rust shared one object between places, the part keeps its number in the
list), the tables' code, and what's been worked out once and kept (a device's PCI address,
whether the embedded controller is connected). Objects nothing can reach any more are
cleared away between calls once the list holds more than twice what was left the last time
and 4,096 more (`tidy`), every number then renumbered. Everything AML does is in it: loading a table's definitions (and skipping one
that fails to load, as before), methods with their arguments and locals, every operator,
`If`, `While` (stopped at a million rounds or two seconds), calls 48 deep at most, packages
and buffers handed to methods to be changed, fields in memory, I/O ports, PCI configuration
space and the embedded controller, index and bank fields, buffer fields, mutexes and events,
`Notify`, `Load` and `LoadTable`, `_OSI`, and starting the namespace (`_STA` and `_INI`).
Each failure is said in the words the Rust said it in, so the rest of Theos, and its logs,
read the same.

The kernel's side (`src/aml/interp/mod.rs`, kept kernel-free so `tools/acpitest` runs it)
keeps that value between calls and answers what the part asks of the computer: the
firmware's own sub-language, `use firmware` (memory, I/O ports and PCI configuration space
read and written; a region read or written through Theos, which is how the embedded
controller is reached; the clock, waiting, a device told something, a line for the log, and
a table found for `Load`). It turns what a method gives back into the values `battery.rs`,
`laptop.rs`, `processor.rs`, `thermal.rs` and `pciroutes.rs` have always read, so none of
them changed. Only the kernel answers `firmware`: apps can't ask this part.

AML's numbers are 64 bits without a sign, Bravo's whole numbers have one, so `use machine`
gained the words for numbers as the hardware has them: `add64`, `sub64`, `mul64`, `div64`,
`mod64`, `below64`, `shift_down`, `unsigned_text` and `hex_text`.

### Held to the Rust

`acpitest ab` keeps the Rust interpreter as it was (`tools/acpitest/src/reference/interp`)
and gives both the same pretend hardware, which writes down everything it's asked: memory
keeps what's written to it, ports read 0, PCI space reads all ones, the embedded controller
has 256 registers of made-up numbers, and the clock moves a tenth of a second each time
it's read. On each machine's tables, both load every table, connect the embedded
controller, list the devices and start the namespace, then run 44 of the methods the rest
of Theos and the firmware itself use (`_STA`, `_HID`, `_CRS`, `_PRT`, `_BST`, `_BIX`,
`_TMP`, `_PSS`, `_CST`, `_DSM` and the rest) on every device. After each step, what each
gave back and everything each asked of the hardware, in order, must be the same. The part
runs as machine code, as the kernel runs it.

On the 90 laptops' tables of the corpus, the Dell Latitude E6530's (with the tables its
firmware loads later) and acpitest's own machines: 94 the same, over 57,580 steps.

Three mistakes were made in the part on purpose. A field's access width off by one was
caught on every machine, at the first thing asked of the hardware. But `Match`'s "less or
equal" wrong only for equal values, and a shift by 32 to 63 places giving nought, weren't:
no laptop's firmware does either. So `tools/acpitest/tests/corners` holds a table written
for what firmware seldom does (compiled by `iasl`; `corners32` is the same table as revision
1, where AML's numbers are 32 bits): sums and products that wrap, shifts of 0 to 100
places, every kind of `Match` with equal values, conversions between numbers, strings and
buffers both ways, `Concatenate` of every pair, fields of every width and every way of
updating in memory, ports and PCI space, an index field, a bank field, buffer fields that
straddle bytes, `Switch` on numbers, packages and strings, recursion, mutexes and events,
stores that convert, `CopyObject`, references through arguments, a package of names, and
fourteen methods that each fail (dividing by nought, an index past the end, calls too deep,
a loop that never ends, a region nobody handles, a name that isn't there...). Both mistakes
are caught there. Some of what the Rust does there isn't what the specification asks
(`DerefOf(5)` gives 5, `FromBCD(0xFA)` gives 0xA0, a local never set reads as nothing): the
part does the same, so that nothing a laptop does changes with it.

`acpitest`'s own readings (the battery, the lid, the brightness levels, the processor's
speeds and idle states, the thermal zones and the PCI routes, through `battery.rs` and the
rest, as the kernel reads them) were taken on the same 95 machines with the last commit's
acpitest and with this one: the same on all but four, and those four only where the real
clock is read. Three machines' firmware prints the timer, which differs. The fourth is the
ASUS N53's lid: its `_LID` waits on a port, sleeping 5 ms between looks, up to 65,535 times.
acpitest's sleep doesn't sleep, so the Rust got through all 65,535 rounds inside the
interpreter's two seconds and the part didn't. In Theos the sleep is a real one, so both stop
at the two seconds after about 400 rounds, and a working embedded controller answers at the
first look.

### How fast

`acpitest ab` times each side, on the Pi test machine, with the part's machine code:

| | Rust | Bravo |
|---|---|---|
| Loading the tables and starting the namespace (a machine's, the middle one of 94) | 11.9 ms | 256 ms |
| The same, the slowest machine | 177 ms | 5.5 s |
| The 44 methods on every device (a machine's, the middle one) | 21.3 ms | 1.19 s |
| The E6530: loading and starting | 5.9 ms | 113 ms |
| The E6530: the methods | 46 ms | 1.27 s |

So the firmware's code runs about 20 times slower than it did when loading and 55 times
slower on the methods. It's a slowdown nobody waits on: the firmware's code runs on a core of
its own, the first reading in the background (the E6530's took 1.4 s with the Rust, most of
it waiting on the embedded controller), and after that a reading every few seconds, a
method or two each.

Machine code makes the part only 8% quicker than its instructions, where it made other
parts several times quicker. The part is 888 KB of machine code on ARM (1.17 MB on the PC,
the most of any part) and three quarters of its instructions have some, but the time goes on
three things machine code can't do yet, all of which this part does on nearly every line: a
call to a function handed something to change (`change st`, the whole interpreter) goes back
to the interpreter, which hands it over and puts it back; `when` on a choice that holds
values (every object is a `Thing`) has no machine code; and a function holding such a choice
can't give back in machine code. Those three are the compiler's next work.

A profile found one slowdown that was the part's own. Where a line handed the interpreter
over to one function and then, in the same line, to another to change (`logical(st, try
compare(change st, ...))`), the first still held it as the second changed it, so Bravo
copied the whole list of objects: once a round of a loop whose condition stores a value.
Six such lines now work out the changing call first. An HP Pavilion's SMBus wait went from
3,160 rounds in its two seconds to 15,694 (the Rust: 901,413). One copy is left at each call
from the kernel (`var st = st0` keeps the one handed over); Rust handing over a value for a
part to change would end it, which goes with the compiler's work above.

### Checked in Theos

In the PC test machine (an x86 emulated on the Pi), with acpitest's thermal table: the zone
read 40 °C and a degree warmer each second, its fan went on at 50 °C, the processor was held
down past 60 °C, and past 75 °C twice in a row Theos turned the computer off. With the
laptop table: the lid, the ten brightness levels and the PCI routes read as before, and the
lid closing at 70 s ran the firmware's `_PTS(3)` and put the computer into deep sleep. The
part was ready in 194 ms there (1.17 MB of machine code), and the first reading took
1,972 ms where it took 164 with the Rust; nothing waited on it. The ARM build starts on
four cores as before; the virt machine's firmware describes no battery or lid, so Theos
doesn't run its code there, but the part's ARM machine code is what `acpitest ab` ran on the
Pi, through all 94 machines.

What the E6530's next log should show: `parts: acpi ready in N us`, then the line `battery:
3 bay(s), 1 charger(s), EC ... (N ms)` (1,402 ms with the Rust on 19 December, more now),
and the battery, the lid, the brightness levels, the processor and the temperatures as in
that log.

## Machine code for what the kernel's parts do most (2026-12-21, later)

The step recommended after the six bigger pieces: the ACPI interpreter in Bravo ran 20 to 55
times slower than the Rust it replaced, and machine code made it only 8% quicker than its
instructions. Profiled, the reasons were the compiler's, not the part's, and each is now
done. Every check below holds the parts to the Rust they replaced, so none of this changed
what anything does: `acpitest ab` the same on all 94 machines (57,580 steps), the formula
engine on all 586 formulas, 592 fills and 3,103 help checks, the FAT readers on 258
volumes, and `bravotest` (989 checks, each test program with machine code and without).

### What machine code couldn't do, and does now

- **`when` on a choice that holds values.** A case of a choice is held as a record is (its
  values counted, at the same place), or holds nothing (nought there). Choices are now
  counted values to machine code: holding one and letting it go check for nought first, the
  layout found at start says which byte marks a case and where its number and its choice's
  are, and `UnlessCase` and `Held` are an instruction or two each. A case that holds nothing
  (`uninit`, `dot`) is written straight into its place. With that, a function holding a
  choice can give back in machine code too. (Machine code kept with a program records the
  layout it was made for: the format is now 4, and anything made before is made again.)
- **Calls that hand something over to be changed.** These went back to the interpreter at
  every call, which took each place out, made the frame, and put each back after. Now a call
  whose places are the caller's own names is made by machine code itself: the places are
  opened just before the call (the compiler works out the call's other values first when
  they only read), moved into the new frame, and moved back when it gives back. If machine
  code stops inside such a call (a failure, or an instruction it doesn't do), the
  interpreter takes over the frames from the calls' notes, now with where each place goes
  back to, so a failure caught further up puts everything back as before.
- **Functions too big for machine code.** Machine code reaches 250 places of a frame (a
  byte read on ARM reaches 4,095 bytes). The part's function that works out a term's value,
  `arg`, had 484: about 90 names of its own, and copies of small functions written in. Copies are now left as calls
  where they'd take a function past that, and a function with more than 150 names of its
  own has names that are never in sight together share places (only there: sharing a place
  made loops that keep a record's fields at hand 3% slower). The ACPI part's two biggest
  functions, and the formula engine's `more`, have machine code now.
- **An item of an item** (`st.codes[c.code + 1][c.at + 1]`, the next byte of the firmware's
  code, the commonest thing the interpreter did): two instructions now, not a tree for the
  interpreter.
- **Rust handing a part something to change.** Each call from the kernel handed the part
  its whole state, which the part copied before changing it (`var st = st0`): the list of
  objects and the namespace, thousands of each, at every call. `run::call_changing`
  (`parts::run_changing`) hands it over to be changed instead, as a call in Bravo does, and
  gives it back after, even if the part stops.

Coverage of the ACPI part by machine code went from 53% of its instructions to 87%.

### How fast now

`acpitest ab` on the Pi test machine (each side timed, the part as machine code):

| | Rust | Bravo before | Bravo now |
|---|---|---|---|
| Loading and starting, the middle machine | 12 to 13 ms | 256 ms | 173 ms |
| The 44 methods on every device, the middle machine | 11 to 21 ms | 1,193 ms | 152 ms |
| The E6530: loading and starting | 6 to 7 ms | 113 ms | 93 ms |
| The E6530: the methods | 45 to 47 ms | 1,270 ms | 915 ms |
| The whole A/B, 94 machines | | 248 s | 113 s |

(The Rust's own figures fell too when the copies went, run beside them.) So the methods are
now about 14 times the Rust on the middle machine, from 55; loading 13 times, from 20.
Most of that came from the last step: the copies were most of the time.

Elsewhere: listing a folder of 1,000 FAT32 files 13.1 ms to 11.9; the spreadsheet's
workbook after an edit 47.0 ms to 45.6 (113.8 to 111.9 the first time); the unpacker, the
fuzzy matching, the EDID reader and a key the same as before. The ACPI part's machine code
grew with what it covers: 2.1 MB on ARM (0.9 before) and 2.8 MB on the PC (1.2).

### Found on the way

- Making items of items reachable sent one more kind of index down a path that emptied the
  working place a list was read from, and here the list was one of the function's own
  names: the spelling part's distances came out -1. The part's check against the Rust found
  it at once; a name is never emptied that way now (`Lower::clear_working`).
- Counting what the interpreter still does on the E6530 (a temporary count, taken out):
  891,000 trips into machine code and back, 232,000 `return`s, 205,000 items of items,
  196,000 of Bravo's own words, 115,000 cases made, 103,000 `shift_down`s. Most of the
  returns were the interpreter finishing a function it had come back into for one of the
  others.

### Left

Measured on the E6530, what still sends the ACPI part back to the interpreter: `machine`'s
64-bit words (`shift_down` 103,000 times, `below64` 14,000, `add64`), adding to a list
that's a record's field (`add(change st.objs, ...)`, 102,000), removing a list's last item
(42,000), joining texts (35,000) and `try ... else` (32,000). An HP Pavilion's SMBus wait
(field writes and reads through the embedded controller in a loop) gets through 16,738
rounds in its two seconds against the Rust's 901,413: the field code is mostly those words.
The 64-bit words need instructions of their own on both processors, and the PC's can only
be run here in the test machine: they're next.

### Checked in Theos

In the PC test machine (emulated): acpitest's thermal table (the fan on at 50 °C, the
processor held down past 60, off past 75 twice) and laptop table (the lid, ten brightness
levels, the lid closed, the firmware's `_PTS(3)`, deep sleep) as before; the Calendar, a
Bravo app full of choices, opened at start and drawn right (the month, today, the moon's
phases, Christmas and New Year). In the ARM test machine (four cores): the desktop and the
Calendar, made ready in 124 ms. Both kernels built without a warning.

## The rest of what kept the parts in the interpreter (2026-12-21, night)

The next step after machine code for choices and handed calls: what a count of the
interpreter's work on the E6530's firmware still showed. Each is machine code now, and every
check is as before: `acpitest ab` the same on all 94 machines (57,580 steps), the readings
through the kernel's own battery, lid and thermal code the same as the Rust's, the formula
engine, the FAT readers and the tags the same, and `bravotest` (1,010 checks).

### What's machine code now

- **`machine`'s 64-bit words** (`add64`, `sub64`, `mul64`, `below64`, `shift_down`), which
  were calls out of machine code every time, are operations of their own, as `bits_and` and
  the shifts already were: sums that wrap round as the hardware's do (an `add` with no
  overflow check on either processor), a comparison with no sign (two conditions new to
  both processors, below and not below), and a shift right with noughts coming in (`lsr` on
  ARM, `shr` on the PC). Kept with a program, the format is now 5.
- **Adding to a list that's a record's field** (`add(change st.objs, v)`, which made every
  new object): the record and the list each held only here, the value worked out first,
  added by machine code; a full list made room in by Rust for machine code, as a list of
  the function's own is.
- **The last item taken off** (`remove(change l, count(l))`, a stack popped), the item let go
  of in machine code unless it's its last holder.
- **Texts joined** (`join(parts, ".")`, every name's path in the namespace), made by Rust for
  machine code (`native::help`) without going back to the interpreter.
- **`count(x)`** is known to be a whole number, so `count(x) is 0` and `x[count(x)]` are
  instructions rather than a tree for the interpreter.

### How fast now

`acpitest ab` on the Pi test machine, from where the last step ended:

| | Rust | Before | Now |
|---|---|---|---|
| Loading and starting, the middle machine | 13.5 ms | 173 ms | 150 ms |
| The methods, the middle machine | 11 ms | 152 ms | 128 ms |
| All 94 machines' loading, together | 2.2 s | 36.2 s | 28.9 s |
| All 94 machines' methods, together | 3.2 s | 62.3 s | 47.0 s |
| The E6530: loading / the methods | 7.3 / 45 ms | 93 / 915 ms | 80 / 735 ms |

So the firmware's code is about 11 times the Rust now on the middle machine (it was 55 on
the methods before machine code was taught choices and handed calls). Elsewhere: a FAT32
folder of 1,000 files listed in 11.2 ms (11.9), exFAT 9.1 (9.6), the spreadsheet after an edit
45.4 ms, the songs' tags 57 ms; the rest as before.

### Found on the way

- A call from Rust had become 0.04 µs dearer (0.35 to 0.39) since Rust could hand a part
  something to change: the function was looked up by name three times, and the room for
  what's handed over made even when nothing was. Once each now (0.37).
- The PC's machine code can't be run on the Pi, so it's checked in the PC test machine by the
  Terminal's `selftest` (typed in the Terminal; hidden from `help`): each of its programs run
  with machine code and by the interpreter alone, on the processor Theos is on, and held to
  each other. It now has twenty, the handed calls, the 64-bit words, records' lists and the
  lists and texts above among them, and in the PC test machine all twenty showed the same
  both ways.

### Checked in Theos

In the PC test machine, the thermal table (the fan, the processor held down, off when too
hot) and the laptop table (the lid, the brightness levels, deep sleep through the
firmware's `_PTS`) as before, with the part's new machine code (2.9 MB on the PC); in the
ARM test machine, the Calendar made ready in 127 ms and drawn right. Both kernels built
without a warning.

### Left

What sends the firmware's code back to the interpreter now, on the E6530: words that whoever
runs the program answers (`use firmware`'s memory, ports, regions, the clock, waiting),
which machine code can't call yet; `try ... else` (32,000 times); a table's entry read
(`st.names[k]`, 55,000); a text compared with nothing (`why is ""`, 31,000). The first is
what holds hardware's loops back: an HP Pavilion's SMBus wait, every round a sleep and
five of the embedded controller's registers, gets through 17,783 rounds in its two seconds
(16,738 before) against the Rust's 901,413.


## The FAT family's writing in Bravo (2026-12-21, night)

The first of the next five pieces: what writing FAT12, FAT16, FAT32 and exFAT volumes puts
on the disk is worked out by a kernel part, `src/parts/fatwrite.bravo` (1,017 lines):
whether a new name is in a folder already, the short name a long name gets (in capitals
where it fits, with Windows' marks for small letters, or its first letters and `~1`,
`~2`...), a new name's records (FAT's long-name pieces with the short name's checksum, then
the short record; exFAT's File, Stream and Name records with the name's hash and the set's
checksum), where a name's records are in a folder and where a folder has room for new ones,
the FAT's entries packed as each kind packs them (a FAT12 entry sharing bytes with its
neighbour, a FAT32 entry keeping its top four bits), exFAT's up-case table both ways, and a
fresh exFAT volume's layout and the bytes of its first sectors. Every file Theos saves to
its own storage (exFAT) and every file copied to a USB drive or card goes through it.

The Rust keeps what moves bytes and what it holds in memory: reading and writing the sectors,
in the order they were (data first, then the FAT, then the folder's records, so a power cut
leaves the old or the new), exFAT's allocation bitmap with its search for free clusters
(handing a drive's whole bitmap over for every new file would copy megabytes each time), the
up-case table a volume's names are compared by, and the health check. 455 lines of Rust
went out of `fs/fat.rs` and `fs/exfat.rs`, and 214 of asking came in.

### Held to the Rust

`bravotest fat` (also in the full run) does every write both ways, with the writers as they
were (`src/reference`) and as they are, from the same dice, and compares the disks byte for
byte:

- 48 exFAT volumes formatted, from too small to hold one (refused alike) to 300 MiB, with
  512- and 4096-byte sectors, and labels empty, accented, Japanese and too long;
- 36 FAT12, FAT16, FAT32 and exFAT volumes, first filled by the old writers, then written
  step by step: files and folders made under every kind of name (long, short, mixed case,
  accents, Japanese, emoji, a tab, names with `~1` already in them, names that may not be
  made), folders filled until they need another cluster, files deleted, a file's data swapped
  into another's as Theos updates its boot files, and on exFAT files written in parts and then
  finished or let go of, renamed (in another case, too) and moved, and folders deleted whole:
  1,867 steps;
- new names in 160 FAT folders of records no writer leaves all at once (short names like
  the numbered ones and nearly: a nought before the number, a small letter, a tab, a first
  byte of 5; long names whole and damaged: a wrong sum, pieces changed over or first piece
  first, a mark missing or one too many, half a pair of UTF-16; records deleted, labels, the
  dot names, the folder's end with records after it), the names aimed at each folder's own
  (each as its bytes say and a little changed), and in 11 crowds of names of one kind, files
  taken out in between, so the numbers pass `~9` and `~99`, and in one crowd of 1,100
  `~999`: 8,138 steps;
- new names on 48 exFAT volumes, 90 of their names damaged where they lie (a
  letter made half a pair, a nought or another letter, the name's length or its count of
  records wrong), among them crowds of 300 names of one kind: files made, begun and let go
  of, and renamed to names aimed at the folder's own (capitals and small letters of any
  alphabet): 3,995 steps.

Each step's answer the same and the disk the same after it. Eighteen mistakes made on
purpose were each caught: a wrong byte left out of exFAT's set checksum; short names
numbered from `~2`; eleven in a new FAT name (numbers of three figures not seen, a nought in
front counted, one number too few looked at, endings not compared, letters' case, a tab, a
first byte of 5, the dot, the pieces' sum, names past the folder's end, a name that has to
be listed never listed); five in exFAT's (only one of a place's two letters allowed, the
name's length not kept to, a name as long as the wanted one turned down, a name with no
nought after it never taken, records that aren't name records read on). Three of the
sixteen weren't caught at first (the first byte of 5, the dot, the records read on): the
names tried came nowhere near them, which is why names are aimed at each folder's own
records now, and at every damaged name.

In the PC test machine, `selftest=copyto` wrote to a FAT32, a FAT16 and an exFAT card plugged
in by USB (a file, an empty one, 300 KB, an accented name, 3.2 MB in pieces) and read each
back right.

### A thousand files in one folder

The disks being the same said nothing of the time, and timing it (the check's last lines)
found a thousand long-named files made in one FAT32 folder taking 17.5 s with the part
where the Rust took 1.4 s. Two things, both the Rust's own ways carried over word for word,
which machine code that isn't a C compiler's paid ten times over for:

- the short name's number was found by trying `~1`, `~2`... each against every short name
  in the folder, so the thousandth file of a kind walked the folder a thousand times (11 s
  of the 17). Now the numbers taken are marked in one walk: each short name in the folder is
  asked which number's name it is, if any (`number_of`), and the first number not marked is
  the one. The answer is the same (the eleven crowds), and no longer grows with the square
  of the files;
- whether the name was there already was found by listing the whole folder, a thousand
  names made as text to compare one (5 s). Now one asking (`fat_new_name`) says whether the
  name is there, from the records where they lie (a long name's letters against the name's
  as UTF-16, a short name's against it as the list would show it), and gives the short name
  with it. Only a long name whose pieces aren't in order, or with half a pair of UTF-16
  where it differs, is listed to see, by `fat_list` itself on its own records, so what's
  the same is what the list says is.

exFAT's names are the same or not by the volume's up-case table, which the Rust holds. For
each letter of a new name the Rust now says which letters the table turns into it (worked
out once for the volume), and the part gives back only the folder's names that might be it
(`exfat_like` in `fat.bravo`: as long, every letter one of those its place allows); the
Rust says which is, as it did of the whole list.

On the Pi 4, the quickest of three, each on a fresh volume:

| | The Rust as it was | With the part |
|---|---|---|
| FAT32, a thousand long-named files made in one folder | 1,450 ms | 1,057 ms (17,507 before) |
| exFAT, the same | 103 ms | 181 ms (386 before) |
| FAT32, a file of 8,192 clusters written | 3.41 ms | 6.50 ms |
| exFAT, the same | 1.91 ms | 1.99 ms |

FAT32's is quicker than the Rust was because the Rust tried each number in turn. exFAT's
is slower by 0.08 ms a file, the part asked three more things for each: where the folder has
room for the new records (48 ms of the thousand files' time), the records themselves (27 ms)
and the folder's clusters followed (18 ms; the three timed before the names' change, which
didn't touch them). The FAT32 file's 8,192 entries are packed a sector of the FAT at a time
by the part; the writing itself, on a real drive, takes thousands of times that.

Left of the file systems: partition tables (with the GPT that installing Theos writes),
ext2/3/4, HFS+, NTFS and UDF; and exFAT's health check.


## Machine code that needn't be left (2026-12-21, late)

The compiler's next piece, taken first of the next ones because the devices' protocols were
to wait on it: a program's machine code calling the words whoever runs the program answers
(the kernel's `firmware` words, an app's drawing) without going back to the interpreter.
Counting first showed that was a small part of something larger, so the piece became: machine
code that isn't left for anything the interpreter's own code can do from where it is.

### What was counted

On the E6530's own firmware (the ACPI part, `acpitest ab`), machine code went back to the
interpreter 606,751 times. By what it had come to:

| What | Times |
|---|---|
| An item of a list of lists (`codes[k][i]`: every byte of the firmware's code read) | 203,874 |
| A function done whose frame the interpreter knew of (what follows from the others) | 104,005 |
| A table's entry read | 39,041 |
| Something added to a list held twice, or a full list of bytes | 32,585 |
| A case made with what it holds worked out | 32,408 |
| A `try` begun | 31,957 |
| `bytes_at` and `text_at` | 46,006 |
| A value moved into a place whose old value had to be let go of | 15,836 |
| A call handing over a name with a call among its other values | 22,123 |
| A table's entry and an item of a record's list put | 11,321 |
| A `repeat` round, a field set, a key removed, a text compared, the `firmware` words, the rest | about 67,600 |

The `firmware` words, which the piece set out for, were about 4,000 of them.

### What's done from machine code now

- **The first line cost one line.** What a working place holds is known from the instruction
  that filled it, and was forgotten at the next instruction whatever that was: between
  `codes[k]` and its `[i]` another working place is emptied, so the byte's read was always
  the interpreter's. The knowledge is kept across an emptying of another place
  (`lower.rs`).
- **Any tree is worked out by the interpreter's own code, called from machine code**
  (`native::help` to `run::helped`, which calls the same `eval` the interpreter calls, on
  the frame machine code is in). No tree calls one of the program's functions, tries, asks
  or waits (those are instructions), so working one out reads and writes the frame's places
  and nothing else: a table's entry, texts compared and made of parts, every word for texts,
  lists and tables, a question asked of a list, and every sub-language's word that doesn't
  wait, whoever answers it. So the kernel's `firmware` words, and an app's `graphics` words,
  are called without machine code being left. A tree that stops the program part way isn't
  worked out twice: what stopped it is kept, machine code hands the instruction back, and
  the interpreter stops with it there, on the same line with the same sentence.
- **`try` is begun and ended in machine code**: the note the interpreter keeps of how things
  stood is made by its own code, with the calls machine code has made and not come back
  from counted as the frames they'll be when it's told of them. A failure itself is still
  the interpreter's (it has to find who catches it).
- **The plain instructions that had no machine code as things stood** (a place whose
  contents aren't known to be something machine code deals with: put, set, moved, counted,
  emptied) are done by the interpreter's own code from machine code (`Machine::plain`, the
  same lines as the interpreter's). And where an instruction's machine code comes at run
  time to what it doesn't do (a field set in a record held twice, an item set in a list of
  bytes held twice, a text's letters counted), that instruction alone is done the same way
  and machine code goes on at the next, what it keeps in registers read back from memory.
- **A list that's held twice, or full, is made the frame's own with room by Rust for
  machine code** (as a full list of values already was), lists of bytes too, counted as the
  interpreter counts memory and given the room the interpreter's way would have given.
- **More is known of what places hold**: what a sub-language's word gives, for the words
  the host answers too (the interpreter now makes sure the answer is of the kind the word
  gives before anything goes by it); `x or else y`; the program's own values made as it
  starts (`max_depth` in `if depth >= max_depth`); `has`, `contains`, `starts_with`,
  `ends_with`; a text with worked-out parts; and a `maybe`'s value taken into a name of its
  type.
- **A call handing over names with a call among its other values**
  (`deep(change st, at(st, k))`) has the values worked out first and the names opened last,
  so machine code makes the call: finding a name by itself works nothing out, so it's the
  same found after as before.
- **A function with a `maybe` among its places gives back in machine code**: such a place is
  looked at as the frame goes and let go of by Rust if it holds something. (Two functions
  the firmware's loops go through at every round never gave back in machine code for this.)

### What it found wrong

Making the knowledge of working places exact where a failure is caught (it was "nothing is
known there"; it's now what the `fail`s and the calls inside the `try` can leave) made the
ACPI part crash. The debugger showed machine code letting go of a place that held the number
94: a whole number used from a working place is left where it was (machine code doesn't wipe
what's plain), the place is said to hold nothing, and where that met "something counted" on
another way in, the two together were taken as "nothing, or something counted" and let go
of. That was there before this piece; nothing had reached it. Letting go now passes over a
plain value left in a working place.

To hold the maker's knowledge to the truth from now on there's **a build that watches**
(`--features watched`, which only `tools/bravotest` turns on): the interpreter, running the
program by itself, looks at every instruction at what each working place really holds
against what machine code would be made to go by there, and stops the program if they
differ. The whole of `bravotest` passes under it (1,036 checks: every test program, the
parts' checks, 30,000 damaged programs), and a rule broken on purpose (a count said to be a
truth) is caught at once.

### How much it changed

| | Before | Now |
|---|---|---|
| Machine code left, the E6530's firmware | 606,751 times | 27,020 |
| Machine code left, an HP Pavilion's two seconds in a hardware loop | 190,670 | 1,439 |
| The methods, the middle machine of 94 | 128 ms | 117.6 ms |
| Loading and starting, the middle machine | 150 ms | 140.9 ms |
| The E6530: loading / the methods | 80 / 735 ms | 73.8 / 727.7 ms |
| The HP's loop, rounds in two seconds (the Rust: 901,413) | 30,316 to 31,361 | 34,494 |
| The spreadsheet's workbook, first time / after an edit | 111 / 45.4 ms | 106.0 / 44.4 ms |
| The part's machine code on ARM: ACPI / tags / mail | 2.18 MB / 966 KB / 185 KB | 2.62 MB / 1.42 MB / 256 KB |

So machine code is left a twentieth as often and a hundredth as often in the loop, and the
time is 5 to 12% less: **leaving machine code wasn't where the time went.** The other parts'
times are as they were (a FAT32 folder of 1,000 listed in 11.2 ms, the tags 55 ms). The
machine code is a fifth to a half bigger: each tree and each plain instruction done this way
is a call written out (about ten instructions on ARM).

Two things said before were wrong, and are put right here and in STATUS.md:

- "A hardware loop gets through 2% of the Rust's rounds" (17,783 against 901,413) was the
  interpreter alone: `acpitest`'s ordinary mode made no machine code for the part, as only
  its `ab` mode did. It does now, as the kernel does. With machine code the loop got through
  3.4% before this piece and 3.8% after.
- "Words answered by whoever runs the program are what holds hardware's loops back": they
  were 4,000 of 606,751.

### Where the time is

The HP's loop, by the profiler, with machine code no longer left: 54% in machine code, 32% in
Rust called from it (the trees worked out, values made, tables looked in), 14% taking and
giving back memory. A round of the firmware's loop is 55 calls of Bravo functions whose
frames have 82 places on average (`term` 223, `arg` 231, `ext_term` 242: small functions
written into them brought their names along), each place emptied as the frame is made and
looked at as it goes; a new value for most things a round works out; and a table looked in
by a text made for the purpose. The Rust does the round in 2.2 µs and Bravo in 58. What
would close that is the compiler's ordinary work, not one thing: frames that cost what
they use, values that needn't be made, the call to Rust shorter (STATUS.md, "What I'd do
next").

### Checked

`bravotest`: 1,036 checks (three new programs, `native_try`, `native_trees` and
`native_plain`, each the same with machine code as without: failures caught from calls down
with names handed over, a changing loop left by a failure, a tree that stops the program,
lists and records held twice changed), and the same under the build that watches.
`acpitest ab`: the 94 machines the same (57,580 steps). The readings through the kernel's own
battery, lid and thermal code as the Rust's on 95 machines, with machine code now. The
spreadsheet's formulas: 0 different.

In the PC test machine: the Terminal's `selftest`, now 23 programs with the three new ones,
each the same with the PC's machine code as by the interpreter alone; the thermal table and
the laptop table as before (the ACPI part's machine code is 3.4 MB on the PC);
`selftest=copyto` on a FAT32, a FAT16 and an exFAT card. In the ARM test machine, the
Calendar, a Bravo app, made ready in 126 ms and drawn as before.

## NTFS's reading in Bravo (2026-12-22)

The hardest of the file systems Theos only reads, and the first piece taken hardest first:
what an NTFS volume's bytes say is worked out by a kernel part, `src/parts/ntfs.bravo` (612
lines): whether a boot sector is NTFS's and the volume's sizes (a sector's, a cluster's and
a record's bytes, each given as a count or as a power of two); a record of the Master File
Table checked and put right (the "fix-ups": the last two bytes of each 512, swapped for a
check value when the record was written, so a half-written one shows); a record's
attributes, each one's name, and the content of one kept inside the record; a run list read
(lengths and signed steps of one to eight bytes each, holes among them); what one record
holds of an attribute (its content inside the record, or encrypted, or so many runs, with
the content's length, how much of it has been written, and how many clusters a compressed
file packs together); a file's attribute list and the other records it names; a folder's
index nodes, in the record and in blocks of their own, with what isn't shown (NTFS's own
files, the short 8.3 names, what Windows hides as its own, links to other folders,
encrypted files); a name's UTF-16 letters; and a Windows time as FAT writes one.

The Rust keeps what moves bytes and what it holds in memory: reading sectors and runs of
clusters, the records read lately, a file's pieces put together in order, holes and the
part never written read as noughts, compressed pieces unpacked (LZNT1 is a decoder, and
stays with the decoders for now), and the free space counted. `fs/ntfs.rs` went from 612
lines to 469.

### Held to the Rust

`bravotest ntfs` (also in the full run) holds the reader as it is to the reader as it was
(`src/reference/ntfs.rs`), the two compiled side by side over the same stand-in for the
rest of the file systems, three ways:

- **The part's own functions asked one at a time** with made-up bytes, each held to the
  Rust's own function for the same (or, where the Rust did it in the middle of a longer
  function, to those lines copied out): 40,000 Windows times (where FAT's years begin and
  end, to the second; leap days and days that aren't; any second of twenty centuries; any 64
  bits), 20,000 names (letters of one, two and three bytes of UTF-8, halves of pairs alone
  and together, the second half of a pair lying just past a name's end), 20,000 run lists,
  20,000 blocks' fix-ups, 10,000 records (their attributes, each one's name and content,
  the table's own runs, what the record holds of seven attributes, its attribute list),
  20,000 attribute lists (the records each names for an attribute, names a letter out and
  numbers given twice among them), 20,000 boot sectors (whether NTFS's, and the sizes),
  20,000 index nodes, 20,000 folders' root nodes and 20,000 index blocks with their
  fix-ups applied.
- **Thirteen volumes on this computer**, made by `mkntfs` and filled through Linux's own
  NTFS: folders of thousands, names in every alphabet with emoji, compressed files, files
  with holes (one of 5 GB on a 40 MB volume), a file longer than what was written, deleted
  files, Windows-like disks with partition tables; and five made for this: a volume whose
  free space was 5,932 holes with one file written into 5,341 of them (its run list in
  twenty records more, named by an attribute list too long to fit its own record) and
  another into 300 (an attribute list that fits), volumes with 512-byte, 8 KB and 128 KB
  clusters, and one with 4,096-byte sectors and records. Each as it is: everything
  listed, files read whole and in four parts, the free space.
- **Each of those damaged**: 60 times a few bytes of a few of its records and index blocks
  (and the boot sector now and then, its long numbers whole among them), and 60 times with
  one mistake aimed at one thing a record or a folder's entry says: an entry made a short
  8.3 name, hidden and system, a link, encrypted, a folder; its record's number one of
  NTFS's own; its name's length; a letter made half a pair; its time and its length; a
  node's own lengths and marks, and how big a folder says its index blocks are; how much
  of a file was written, its length, whether it's packed and how; a byte of its run list;
  one attribute given the kind and name of another in the same record; an entry of an
  attribute list (the record it names, the bits kept with that number, its kind, its
  name); the check bytes at a sector's end and the values kept for them.

1,573 readings of volumes, 2.1 million entries listed and 308,000 reads, each the same both
ways.

Forty-seven mistakes made on purpose in the part are each caught, and it took the three
ways together. The volumes as they are and damaged at random let six of the first fourteen
through (short 8.3 names shown, hidden system files shown, how much of a file was written
not read, a pair of UTF-16 read as two halves, only the first of two pieces of an
attribute in one record taken, a file's own record named among its attribute list's
others). With mistakes aimed at one thing, eight of the first thirty-one still got
through, each at an edge the dice seldom land on: a name ending in the first half of a
pair, the years 1979 and 2108, a fix-up's second check byte, the table's runs taken from
a named attribute too, a root node's block size not checked, a run stepping back before
the volume's start. Asking the functions one at a time catches every one, most within
seconds, and the one that changes nothing a reader shows (the file's own record again, its
runs read twice) by what the function answers.

### What it found in the Rust

The Rust that was replaced stopped on 31 of the damaged readings of volumes, and the
part's reader on none of them; asked one at a time, the Rust's lines stopped 459 times.
The kernel checks its sums and its lists' ends (a clear crash screen rather than a wrong
number carried on), and the old reader multiplied what a boot sector says without
looking: a boot sector saying the volume has more than 2^55 sectors, or clusters of 2^55
sectors, or that its table of records lies past the 2^52nd cluster; a run list whose steps
add up past 63 bits; or an attribute marked compressed and cut shorter than 35 bytes: any
of them would have stopped Theos when the drive was plugged in or the file opened. Now a
boot sector's numbers are multiplied in ways that can't go past the top (the part's
`mul64` for the volume's length, which is only shown; the Rust's `checked_mul` for where
the table is: such a volume isn't mounted), and the rest stop the part's function, not
Theos: the Rust is told the part can't say, and takes the volume or the file as damaged.

### How long it takes

The disks being read the same says nothing of the time (the FAT family's lesson), so the
check times it. On the Pi 4, the quickest of five, the test tool's own counting of memory
off (the kernel counts none):

| | The Rust as it was | With the part |
|---|---|---|
| A volume mounted | 0.02 ms | 0.18 ms |
| A folder of 5,932 listed | 8.4 ms | 33.5 ms (54.2 at first) |
| A folder of 3,000, long names | 4.1 ms | 19.7 ms (31.0 at first) |
| A folder of 2,500 | 3.4 ms | 16.2 ms (24.9 at first) |
| A file of 8.4 MB in 5,341 pieces read | 12.4 ms | 12.4 ms |
| A file of 13 MB read | 18.5 ms | 18.2 ms |
| A file of 9 MB, mostly holes, read | 12.7 ms | 12.8 ms |

Reading a file costs the same either way: the part is asked once where the file's pieces
are, and the bytes are the Rust's to move. Listing a folder is where the part is asked the
most, a block of the index at a time. It took 54 ms for the folder of 5,932 at first, six
times the Rust. A profile by Bravo function and instruction (below) showed machine code
itself was 8% of that: the rest was Rust called from it and memory taken and given back,
eight times for every name. Three changes to how the part asks for things, none to what it
answers:

- eight bytes are read as two halves joined (`bits_or` and `shift_left`, which machine code
  does by itself) instead of by `machine`'s `signed`, a word Rust answers;
- a time's seconds are an ordinary division instead of `div64`, also Rust's: a Windows time
  past 63 bits is tens of thousands of years on, no time FAT has, and is said to be none
  before any dividing;
- a folder's entries are read where they lie in the block: no copy of the node and none of
  each entry's key. `entries_in` is handed where the node begins.

And the Rust takes each name as the part made it, where it made a copy. 33.5 ms now, four
times the Rust: 5.6 millionths of a second a name. What's left is in the making of things:
each name is a list of bytes, then a text, then a record, each made by Rust for machine
code, and then made again as the Rust's own values. The compiler's next steps are aimed at
that ("What I'd do next" in STATUS.md).

### A map for the profiler

`BRAVO_MAP=FILE` has the test tools write where each function's and each instruction's
machine code lies in memory (`native::laid`, the offsets the maker of machine code gave
them), and `tools/bravotest/perfmap.py` puts Linux's `perf` samples to them: the share of
the time in machine code, in the Rust it calls and in memory taken and given back; then
machine code's time by Bravo function, by kind of instruction, and the instructions with
the most. It was made for this piece and used at once on the firmware's loop: there, 42%
of machine code's time is giving back from functions and 20% making calls with names
handed over, which is the frames' cost said to be next, measured.

### In the test machines

`selftest=files` has Theos read every file on every drive plugged in and log each one's
length and CRC-32, and `bravotest ntfs files IMAGE` prints the same lines as the old Rust
reads the volume on this computer. In the PC test machine Theos read the 5,934 files of the
volume of holes (the file in 5,341 pieces among them), and in the ARM test machine the
4,520 of the volume with the folders of thousands, the compressed files and the files with
holes: every length and CRC-32 as the old Rust has them. The part's machine code, made
when the kernel is built, is 252 KB for the PC and 187 KB for ARM, and was made ready in
1.6 ms on the Pi. `cdtest ntfs`, which now runs the part as the kernel does, read a
volume's 2,518 files against the folder they were copied from.

`bravotest`: 1,040 checks. The deleted-photo finder, which reads the file table's records
through the same fix-ups, finds what it found on the test drives (`cdtest recover`).

Left: listing's speed (above); the unpacker of compressed files, with the decoders; and
the other file systems, ext2/3/4 next, where the one-at-a-time askings come first this
time: they found in seconds what reading whole volumes found by luck or not at all.

## Frames that cost what they use (2026-12-22, later)

The first piece of going over what's been moved for speed, and the one the measurements
put first. The profiler's new map (above) showed that in a firmware's loop 42% of machine
code's time went on giving back from functions and 20% on making calls with names handed
over: a third of all the time there, in the two places where a function's frame is made
and unmade.

What they did: a call wrote "nothing" into every place of the new frame past what it
handed over, two instructions a place on ARM, at every call written out; and a function
giving back looked at every place of its frame that might hold something counted, by its
type, to let it go. The ACPI part's `arg` has 231 places (small functions written into it
brought their names along): every call of it wrote 231 places, and every way out of it
looked at about 150, whether it had got as far as its fifth line or its five hundredth.

Now a frame costs what's put in it:

- **The room past the last frame is kept empty.** The interpreter's stack is a type of its
  own (`run.rs`: `Stack`) that knows how far past its end every place holds nothing.
  Everything that shortens the stack leaves what it gives up holding nothing (it let go
  only of what was counted before, and left numbers where they lay); machine code is
  handed room that's empty to its end, emptied once as the stack grows; and a frame the
  interpreter makes there is made by saying where it ends.
- **A call writes only what it hands over.** The frame is where the last one ended.
- **A function giving back leaves its frame empty again, looking only at what was put in
  it.** For every instruction, which places some way there may have put something in is
  worked out as the machine code is made (`native.rs`: `assigned`, from what each
  instruction writes, along every way through the function, a `try`'s other way and a
  shared question's among them). Giving back lets go of those that are counted and says
  "nothing" of the rest, one instruction each; a place no way has reached is as it was
  when the frame was made. Names handed over to be changed are emptied by the caller as it
  takes them back.
- **A jump to the function's `return` gives back from where it is**, where only that way's
  places are looked at; at a `return` that every way comes to, all of them would be.

Programs kept made ready have a new format number (6): machine code made before would
neither leave its frames empty nor find them so.

### What it found

Holding it to the interpreter needed something new. The whole of `bravotest` passed with
the change as first written, and it was wrong. A loop keeps its whole numbers in registers
and writes them back as it's left, with "a whole number" said of each place. Where a loop
gives one of the function's names a value only on a way that then gives back (`if found
then ... return it end`), and is left through its end instead, that name's place was
written back all the same, with whatever the register held: a place no instruction had
put anything in, saying it held a number, left behind past the frames, where the next
function to have its frame there would take it for one of its own names. If that name
were a text or a list, letting it go would have followed a number as an address. Nothing
in the tests went on to do that.

What found it is a new way to run a program, **made sure of** (`Limits::sure`; the tools
turn it on for everything with `BRAVO_SURE=1`, and the Terminal's `selftest` always runs
that way): each time machine code comes back to the interpreter, every place of the room
past its frames is looked at, and the program stops if one holds anything. Five checks
failed under it (the Calendar, the SMBIOS reader, email's headers, the songs' tags, the
photos' EXIF), all for that reason. What a loop keeps is now counted, from the loop's top
on, among what may have been put in a place. And **the build that watches** has one thing
more to watch: at every instruction the interpreter carries out, a place of the function's
frame that holds something has to be one that `assigned` says may.

`tests/run/native_frames.bravo` is aimed at all of it: a function of many names giving
back on its first lines and on its last, loops left before their names were given values
(the shape above among them: without the loop's kept names counted, the run made sure of
stops at it), calls 1,500 deep (past the room machine code is handed at once), names
handed over to functions that give back early and late, failures caught with frames above
them, and all of it two thousand times over with frames made where others were.

### How much it changed

On the Pi 4, every timing line the tools have, taken before and after with nothing else
running:

| | Before | Now |
|---|---|---|
| A firmware's hardware loop (an HP Pavilion's), rounds in its two seconds (the Rust: 901,413) | 34,494 | 52,251 to 53,295 |
| The firmware's methods, the middle machine of 94 (the Rust: 10.6 ms) | 116.4 ms | 92.2 ms |
| The same, all 94 machines together | 43.5 s | 32.8 s |
| Loading and starting, the middle machine (the Rust: 13.5 ms) | 139.1 ms | 128.5 ms |
| The test laptop (E6530): loading / the methods | 73 / 724 ms | 65 / 543 ms |
| The table of what firmware seldom does (`tests/corners`), its methods | 344 ms | 183 ms |
| The spreadsheet's workbook, first time / after an edit | 107.9 / 44.4 ms | 102.4 / 43.1 ms |
| The songs' tags, 125 songs | 55.7 ms | 54.6 ms |
| A FAT32 folder of 1,000 listed; an NTFS folder of 5,932 | 10.6; 33.3 ms | 10.9; 32.6 ms |
| The unpacker, the fuzzy matching, the EDID reader, a key typed | 4.0 ms, 106 ms, 11.1 µs, 5.5 µs | 4.0 ms, 108 ms, 10.8 µs, 5.4 µs |

The firmware interpreter, which is all calls, is a fifth to a half quicker; the formulas a
little; the rest are as they were, their time being elsewhere (below). The interpreter by
itself is as it was, within 2% (a call writes nothing now, and giving back writes
"nothing" over every place, where it wrote only over what was counted). The unpacker's
machine code is 5% smaller (no emptying written out at each call); the Calculator's 5%
bigger (a way of giving back for each jump to a `return`).

### Every part against the Rust it replaced

Taken the same day, after this piece, for where things stand:

| | The Rust | Bravo | Times the Rust |
|---|---|---|---|
| A file read: FAT32 (8,192 clusters), NTFS (8.4 MB in 5,341 pieces) | 4.1; 11.1 ms | 4.0; 12.2 ms | 1; 1.1 |
| A file written, 8,192 clusters: exFAT; FAT32 | 1.9; 3.4 ms | 2.1; 6.5 ms | 1.1; 1.9 |
| A thousand files made in one folder: FAT32; exFAT | 1,405; 106 ms | 1,062; 179 ms | 0.8; 1.7 |
| A folder listed: NTFS, 5,932 names | 8.3 ms | 32.6 ms | 3.9 |
| A folder listed: exFAT; FAT32, 1,000 names | 1.4; 1.5 ms | 8.7; 10.9 ms | 6.4; 7.2 |
| The fuzzy matching, 5,000 names | 19.3 ms | 107.6 ms | 5.6 |
| The unpacker (deflate), 100 KB of text | 0.67 ms | 4.0 ms | 6 |
| The firmware's methods, the middle machine | 10.6 ms | 92.2 ms | 8.7 |
| The firmware loaded and started, the middle machine | 13.5 ms | 128.5 ms | 9.5 |
| The spreadsheet's workbook after an edit | 3.8 ms | 43.1 ms | 11 |
| The test laptop's firmware methods | 45.6 ms | 543 ms | 12 |
| A firmware's hardware loop (rounds in two seconds) | 901,413 | 52,251 | 17 |
| The EDID reader | 0.5 µs | 10.8 µs | 20 |
| The songs' tags, 125 songs | 2.0 ms | 54.6 ms | 27 |
| The spreadsheet's workbook, first time | 3.8 ms | 102.4 ms | 27 |

Where bytes are moved and the part is only asked where they are, Bravo costs nothing a
person would see. Where the part makes something for every item (a folder's names, a
song's tags, a formula's values), it's four to thirty times the Rust, and the profiles say
why: the things are made by Rust called from machine code, one at a time, and made again
as the Rust's own values.

### Where the time is now

The firmware's loop again, by the profiler's map: machine code is 38% of the time (it was
52%), the Rust it calls and the system 52%, memory taken and given back 10%. Of machine
code's share, giving back is 24% (it was 42%), half of that at the one `return` every way
through each of the two biggest functions comes to, where all their places may have been
written (what would shrink it: the names of functions written into a function sharing
places with each other, so a frame of 230 places becomes one of 40); calls with names
handed over 9% (it was 20%); reading records' fields 14%. Outside machine code the largest
single thing is `native::help` itself, 7.5% of all the time, with the values it makes and
lets go of and the memory they take around it: the call to Rust for a tree, and the making
of values, are what's first now, as they are for a folder's names in the file systems
(NTFS's listing: machine code 16% of the time, everything else Rust called from it).

### Checked

`bravotest`: 1,047 checks (seven from the new program), the same made sure of
(`BRAVO_SURE=1`), and under the build that watches (with its new look at every
instruction) as far as that run got in an hour and a half: every test program, every app
and every part's check through NTFS's functions asked one at a time, 1,034 checks, none
failing. `acpitest ab`: the 94 machines the same (57,580 steps), and the same made sure
of. The formulas: 586 formulas, 592 fills and 3,103 help checks the same. In the PC test
machine the Terminal's `selftest`: 24 programs, each the same with machine code as with
the interpreter alone, and made sure of, on x86-64; the firmware interpreter as the kernel
carries it (machine code made when the kernel is built) reading a thermal zone and
working its fan, and a laptop's lid and brightness; `selftest=copyto` on a FAT32, a FAT16
and an exFAT card; and the NTFS volume of holes' 5,934 files read as the old Rust reads
them. In the ARM test machine: the other NTFS volume's 4,520 files the same, and the
Calendar (a Bravo app) made ready in 127 ms and drawn as it should be.

## ext2/3/4's reading in Bravo (2026-12-22, night)

Linux's own file systems, the second of the file systems taken hardest first: what an ext2,
ext3 or ext4 volume's bytes say is worked out by a kernel part, `src/parts/ext.bravo` (500
lines): whether a superblock is one and the volume's sizes and features (blocks of 1 KB to
64 KB, inodes of 128 bytes and up, 32- and 64-bit block counts, which of the three it is);
which groups keep a copy of the superblock; where a group's descriptor lies, after the
superblock or, with "meta_bg", at the start of the groups it describes, and where it says
the group's table of inodes is; what an inode says of its file (its kind, length, when it
was changed, whether it's encrypted, where its data is); block numbers joined into runs,
holes among them; a node of an extent tree, with the runs set aside but not written; data
kept inside an inode (its first sixty bytes and the rest in an attribute); the names in a
folder's blocks, with and without a byte for each file's kind; and a time as FAT writes
one.

The Rust keeps what moves bytes and what it holds in memory: reading blocks and inodes,
following block maps from a list to the lists below it and an extent tree from a node to
its children, a file's pieces put together with holes read as noughts, the last file's
runs, and where the groups' tables of inodes are once found. `fs/ext4.rs` went from 452
lines to 427: less than NTFS's reader lost, the going from block to block being most of
what an ext reader is. The writer (`fs/ext4w.rs`, still Rust, next) uses the same reader,
and so asks the part too.

### Held to the Rust

In the order NTFS taught: the part's functions asked one at a time first, then whole
volumes, then mistakes made on purpose. `bravotest ext` (also in the full run) holds the
reader as it is to the reader as it was (`src/reference/ext4.rs`):

- **The part's own functions asked one at a time** with made-up bytes, each held to the
  Rust's own function for the same: 40,000 times (seconds since 1970 around where FAT's
  years begin and end, leap days, before 1970, any 64 bits); 20,000 superblocks, every
  field of them of every sort, each mounted both ways (its sizes, features, name and kind
  the same, or refused alike), and for each that mounts, 24 groups asked whether they keep
  a superblock and six groups' tables of inodes and inodes found both ways on a drive
  whose every byte is made from where it lies, so two readers that look in the same place
  read the same and those that don't, don't; 20,000 rows of inodes (lengths, kinds, what's
  shown of each); 20,000 lots of block numbers joined into runs, a list's worth at a time
  as the reader hands them over, and onto runs that they follow on from and runs that
  they don't (elsewhere in the file, elsewhere on the volume, a block apart, a hole);
  20,000 leaves of extent trees; 20,000 inodes' own data, in inodes of 128, 256, 512 and
  1,024 bytes with their attributes made every way; 6,000 files' blocks found through
  block maps and extent trees made up for it (lists of small numbers and holes so that
  runs join, trees up to three nodes deep); 20,000 folders' blocks of names.
- **400 volumes made by hand in the test**, a superblock, one group and 64 inodes each:
  blocks of 1, 2 and 4 KB, inodes of 128, 256 and 512 bytes, descriptors of 32 and 64 bytes,
  names with and without kinds, and files and folders kept every way there is (block maps
  with one, two and three levels of lists, extent trees with their runs in the inode, in a
  node of their own and two nodes down, data inside the inode with and without its
  attribute, holes), each read whole both ways as it is and damaged twelve times where its
  superblock, descriptor, inodes, folders and maps lie.
- **The fifteen ext volumes among this computer's disk images**, six of them made for this
  with `mke2fs` and clean by `e2fsck`: ext2 with 1 KB blocks, 128-byte inodes and no kinds
  in its folders, a file of holes whose last blocks are found through lists three deep;
  ext3; ext4 as `mke2fs` makes it today; ext4 with 96 groups whose later descriptors are
  kept apart and small files inside their inodes; ext4 without the 64-bit descriptors and
  with 512-byte inodes; and ext4 with 64 KB blocks; each with a folder of 2,500 names,
  names in every alphabet, and a file written every other block, in 3,000 runs. And 51
  more places in those images where a copy of a superblock lies, each read as a volume
  that begins there (so one whose every place is wrong). Each as it is and damaged forty
  times in its first megabytes.

All of it agrees: 166,000 made-up cases asked both ways one at a time (and within the
superblocks' cases, 126,192 groups asked whether they keep a superblock and 63,090 tables
of inodes and inodes found), and 7,906 readings of whole volumes (558,939 entries listed,
477,422 reads of the drive), each file read whole and in parts.

**Mistakes made on purpose.** 67 of them, one at a time, in the part (`mutate.py`, kept
with the work files): a time an hour out, a century's leap day, blocks of 128 KB taken, the
oldest volumes' inodes not 128 bytes, the block count's top half read without the 64-bit
mark, a last short group not counted, powers of 7 forgotten, the later descriptors a block
early, a table's top half read from a short descriptor, links shown as files, thirteen
first blocks, a hole joined to the block before it, blocks set aside read as written, a
node's place from the wrong bytes, an attribute's entry not rounded up, deleted names
shown, a name read a byte along, and so on. Every one is caught, and every one by the
one-at-a-time askings alone, most in a few seconds (those in a folder's names take a
minute and a half: their askings come last). It took three passes to get there:

- The first pass let four through. Three were the check's gaps: the made-up inodes for
  "data inside the inode" were all the oldest kind, of 128 bytes, which have no
  attributes (two mistakes), and no made-up superblock had descriptors of between 32 and
  64 bytes (a table's top half is read only from 64 on). The fourth, and one more in the
  next pass, couldn't be seen because the lines they changed could never matter, and
  those lines went (below).
- Six more were caught only by whole volumes, minutes in: the check had no asking of its
  own for a file's blocks found through maps and trees. It has now (6,000 made-up files on
  a drive with some blocks written over what its places would say), and all six are
  caught at once.
- The two refusals at mount (below) weren't held by anything at first: the check counted
  where the Rust stopped but let the part's reader do as it liked there. Now a volume the
  Rust stopped on must not mount.

### What it found in the Rust

The kernel is built to stop at a sum that doesn't fit its number, and the Rust that was
replaced had three such sums that a drive's bytes could reach. Each would have stopped
Theos, the first two as the drive was plugged in:

- **A volume longer than 64 bits count** (`blocks * block` as it mounted): a superblock
  with the 64-bit mark and a block count's top half of anything big. 537 of the 20,000
  made-up superblocks. The part doesn't mount such a volume.
- **A group's descriptor bigger than a block** (a division by nought at the first inode
  asked for, which is the first folder listed): 85 of the made-up superblocks. The part
  doesn't mount such a volume either; Linux refuses it too.
- **A table of inodes placed past what 64 bits of bytes reach** (`table * block`): 6 of
  the made-up volumes' inode reads, and 165 readings of the real volume with 64-bit
  descriptors and 1 KB blocks, damaged at random in its first megabytes. The reader now
  says the volume is damaged there, and what else of it can be read still is.

### What changed on the way

Four things in the part came from the checks and the timing, not from the Rust:

- **Block numbers are joined a list at a time.** The first version gathered every block
  number of a file (four bytes each) and had the part join them all at once: 4 MB held
  for a file of 4 GB, and 62 ms for its million numbers where the Rust took 15. Now each
  list's numbers are handed over as they're read, with the run the blocks before them
  ended with, and the part keeps the run it's growing in three names until it ends:
  38 ms, and nothing held but one list.
- **Two guards went that could never matter**, each shown by a mistake made on purpose
  that nothing could catch: times before 1970 were rounded down with care and then given
  no time anyway (they're before FAT's years; now that's said first), and the attributes
  weren't looked for in a 128-byte inode, which has no room for them (past an inode's end
  everything reads as nought, which isn't the attributes' mark).
- **An empty name stopped the part.** `text_at` asked for no bytes stops, and a volume
  with no name has none: the first real volume tried didn't mount. The part asks only
  when there's a name. (The one-at-a-time askings had only made names up to then.)
- **The two refusals at mount** above: the part's first version mounted a volume longer
  than can be counted with its length wrapped round, and stopped itself (a division by
  nought, which a part survives: the reader then says "damaged") at each inode of a
  volume with over-big descriptors. Both worked by accident; now both are said.

### The writer's name check

Timing the writer through the new reader showed something that was there before: for
every file it adds, `ext4w.rs` listed the whole folder to see whether the name was taken,
reading the inode of every name in it; and because the listing leaves out what Theos
doesn't show, a name held by a link, a device, an encrypted file or `lost+found` wasn't
seen. A file of a link's name was added beside it: two entries of one name, which
`e2fsck` reports as an error (made with `mke2fs -d` from a folder with a link in it, and
tried with the writer as it was: "Rename to note.t~0?"). The writer now looks through the
names in the folder's own blocks (`name_taken`), every one of them, and reads no inodes:
the link's name is refused, and the volume stays clean.

It's also much quicker, which is how it was found: with the listing three and a half
times slower through the part, the test that adds 300 files to a folder of 3,000 and
reads them back went from 2.5 s to 7.7 s. Now, the copying alone (`cdtest ext4write`
says how long it took), the quickest of three:

| | writer and reader before | now |
|---|---|---|
| 300 files into an indexed folder of 3,000 | 1,252 ms | 69 ms |
| 1,514 files onto an empty ext2 volume | 1,282 ms | 229 ms |
| the same onto ext3 | 1,289 ms | 238 ms |
| the same onto ext4 | 1,317 ms | 259 ms |
| 300 files onto ext4 | 69 ms | 51 ms |

Ten writes (300 and 1,514 files onto ext2, ext3, ext4 with 1 KB and 4 KB blocks, with
descriptors kept apart and with files inside inodes, and 300 into two folders of 3,000
with Linux's index) leave volumes byte for byte the same as the old reader and writer
left (the tool built once more from the commit before, for this), each read back whole
and clean by `e2fsck -fn`.

### How long it takes

`bravotest ext speed`, each the quickest of five on this computer (a Raspberry Pi):

| | the Rust before | with the part |
|---|---|---|
| a volume mounted | 0.01 ms | 0.05 to 0.07 ms |
| a folder of 2,500 names listed | 3.3 to 3.7 ms | 11.8 to 12.4 ms |
| a 71 MB file of holes read (ext2, lists three deep) | 81 ms | 81 ms |
| a 5 MB file in one run read (ext4) | 7.7 ms | 7.8 ms |
| a 24 MB file in 3,000 runs read (ext4, 1 KB blocks, its tree two nodes deep) | 18.1 ms | 19.5 ms |
| a 4 GB file's runs found through its block maps (ext3: 1,049,612 block numbers in 1,026 lists) | 15.0 ms | 37.8 ms |

Files are read at the Rust's speed. Listing a folder takes three and a half times the
Rust's time, 3.4 millionths of a second more a name, and the profile (`bravotest ext
profile` with the profiler's map) says where: machine code is 8% of it, and over half is
memory taken and given back. Each name is a list of bytes, then a text, then a record the
part makes, then made again as the Rust's own values, and its inode's three numbers
likewise. That's the same as NTFS's and FAT's listing, and the compiler's next piece (a
part's answer handed to Rust as it is, and records made by machine code).

### In the test machine

The kernel reads every file of four of the volumes as the old Rust did (`selftest=files`
logs each file's path, length and CRC-32; `bravotest ext files IMAGE` gives the same lines
from the Rust that was replaced): as a PC, ext2 with block maps and the file found
through lists three deep, ext4 as `mke2fs` makes it, and ext4 with 64 KB blocks; as an
ARM computer, ext4 with 1 KB blocks, 96 groups with descriptors kept apart and small
files inside their inodes. 2,521 files each, none different. The part is ready in 0.9 ms
on the ARM machine, with 86,540 bytes of machine code (118,435 on the PC).

The kernel's own copy test (`selftest=copyto`) adds a folder, four files and a 3.2 MB
file in pieces to an ext2, an ext3 and an ext4 drive in the PC test machine, through the
new reader and the writer as it is now: all read back right, and `e2fsck` finds each
clean.

## The songs' tags, looked at for speed (2026-12-22, night)

The slowest part against the Rust it replaced: the test libraries' 125 songs are read in
54.7 ms where the Rust took 2.2 (25 times; 0.44 ms a song). Looked at with
`TAGS_PROFILE=1 bravotest tags` (only the real songs, forty times over, with how many
askings each kind of file takes) and the profiler's map:

- **Machine code is a tenth of the time.** The rest is in how the part is asked. It reads
  no files: it's handed the pieces of a file it asks for. A song takes 3 to 9 askings, a
  WAV file of many chunks up to 67, and each asking starts again from the file's first
  bytes, looks through every piece handed over so far for each one it wants, and ends in a
  failure whose words are then split to find the place and length wanted next.
- **Done now:** three loops that copied bytes one at a time copy them at once
  (`bytes_at`), and `text_at` makes its text straight from the bytes it's handed, with no
  row of its own for them between (every part's names are made by it). Neither moves the
  songs' figure (54.6 to 55.7 ms before, 54.7 after): the time isn't there.
- **What would:** the place wanted kept in the reading's own state, and the reading taken
  up where it left off rather than failed and begun again. It's a change to every reader
  in the part (ID3, FLAC, Ogg, WAV, AIFF, CAF, M4A, EXIF), to be held to the Rust as
  before. And in the kernel and the apps each asking copies every piece so far from
  Rust's values into Bravo's: the same handing over that makes a folder's listing slow,
  which is the compiler's next piece.

## A part's answer handed to Rust as it is (2026-12-22, late night)

The second piece of going over what's been moved for speed, and the first item of what the
profiles asked of the compiler: a folder's listing through a part was three and a half to
seven times the Rust's time, in every file system moved so far.

### Counted before timed

A timing wobbles with whatever else the computer is doing; how many times a piece of work
takes memory doesn't. `bravotest` now counts it (`taken`, in the tool's own allocator, on
only while asked), and the speed lines of `bravotest fat speed`, `ntfs speed` and `ext
speed` say it beside each listing's time. Before this piece, a folder listed:

| | the Rust before | | with the part | |
|---|---|---|---|---|
| | ms | memory taken | ms | memory taken |
| ext4, 2,500 names | 3.4 | 11,336 times | 11.8 | 21,338 times |
| NTFS, 5,932 names | 8.2 | 19,063 | 33.0 | 73,382 |
| FAT32, 1,000 long names | 1.4 | 5,042 | 10.7 | 25,224 |
| exFAT, 1,000 long names | 1.4 | 4,022 | 9.1 | 17,140 |

The old Rust's listings are little else than that (3.4 ms for 11,336 of them, 0.3
millionths of a second each all told: the drive is memory here, so there's little else to
do). Through the part, the profiler put taking memory and giving it back at about half of
ext's listing.

**Who takes it** is a profiler's question, and `tools/bravotest/takers.py` answers it:
`perf` records who called whom (`--user-callchains --call-graph fp`, which this computer
allows where whole-system call chains aren't), and the script keeps the samples that lie in
taking memory or giving it back and puts each to the first caller that isn't memory's own
code. For the ext listing, of all its time: 11% taken in making the part's answer again
as Rust's own values (a record's name as a text of its own for every record, its fields
in a list of their own, every name copied), and 5% more giving those back; 8% in the
texts the part makes (`text_at`); 8% in its records; the rest of memory's 48% in letting
all of it go.

### What changed

- **`parts::ask_values`** (and the tools' stand-in for it): a part's function asked with
  Bravo's own values, and what it gives back as it is. What's handed over is still held
  to the function's types, inside lists and records too (machine code counts on each
  value being what its type says), but looked at where it lies (`fits`) instead of made
  again. `ask`, with values that can cross to an app, stays for the apps and for the
  small askings.
- **Bravo's values can be read and taken apart by Rust** (`run.rs`: `whole`, `truth`,
  `text`, `bytes`, `items`, `field`; `into_items`, `into_text`, `into_bytes`, which hand
  over what a value holds without copying when nothing else holds it; `of_bytes`,
  `of_items` to make them). A folder's name is the text the part made, moved into the
  entry Files is given.
- **The readers**: ext2/3/4's and NTFS's ask everything this way (the volume's sizes
  that ext hands back for every group's descriptor are a count and a pointer to hand
  over, where they were sixteen fields made again each time); FAT's and exFAT's ask
  their listings this way.

### What it gave

Each the quickest of five, with nothing else running:

| a folder listed | the Rust before | with the part, before | with the part, now |
|---|---|---|---|
| ext4, 2,500 names | 3.4 ms, memory taken 11,336 times | 11.8 ms, 21,338 times | 8.9 ms, 13,830 times |
| NTFS, 5,932 names | 8.2 ms, 19,063 | 33.0 ms, 73,382 | 29.7 ms, 54,346 |
| FAT32, 1,000 long names | 1.4 ms, 5,042 | 10.7 ms, 25,224 | 9.2 ms, 21,220 |
| exFAT, 1,000 long names | 1.4 ms, 4,022 | 9.1 ms, 17,140 | 7.3 ms, 13,138 |

A quarter off ext's listing, a fifth off exFAT's, a seventh off FAT32's and a tenth off
NTFS's. Ext's reader now takes memory a fifth more often than the old Rust did, and yet
takes two and a half times as long: what's left isn't mostly memory any more.

The parts' own checks pass as before (`bravotest fat`, `ntfs`, `ext`: every volume and
every damaged one read the same both ways; the whole of `bravotest`, 1,052 checks, and
`acpitest ab`'s 94 machines). The kernel reads every file as the Rust that was replaced
does: as a PC, an NTFS volume's 4,520 files and a FAT32 folder of a thousand long names;
as an ARM computer, an ext4 volume's 2,521 and an exFAT folder of a thousand
(`bravotest fat files IMAGE`, new, gives the lines to hold it to, as `ntfs files` and
`ext files` do; `FAT_KEEP=PATH bravotest fat speed` writes the two volumes it times out
as images). And its copy test (`selftest=copyto`) adds its files to a FAT32, a FAT16, an
exFAT and an ext4 drive and reads them back, each clean by Linux's checker after.

### Its holder's alone

A value a part hands back can hold something the part keeps for itself: a text or a list
written out in its program is made once and handed out again each time (a volume with no
name is given the same empty text every time). Counts of holders are plain numbers, kept
right by the lock the part runs under; a value Rust took out from under that lock and let
go of later would change such a count while the part might be at work on another core.
Nothing does that today (the file systems all ask under one lock), but that isn't a thing
to lean on. So `ask_values` makes its answer its holder's alone before the part's lock is
let go (`Value::own`): anything in it that something else holds too is copied, and the
rest, which is nearly all of any answer, is only looked at. `bravotest ext owned` (also
in the full run) holds it: made-up values with pieces held elsewhere, each of which must
come out a copy with the other holder's left as it was, the pieces held nowhere else left
where they lay, a value nested 300 deep refused, and the ext part's own answers; with the
step left out on purpose it fails on the volume with no name.

### In the kernel, and its small blocks

`selftest=parts` now times this in Theos itself. In the ARM test machine, which runs on
this computer's own processor: twenty names of an ext folder asked of the part take 60
millionths of a second made again as Rust's values, and 43 handed over as they are.

The same selftest times what a part's work stands on, the kernel's own taking and giving
back of memory: 32 bytes took 132 billionths of a second. Small blocks come from a list
for each size under that size's own lock, a few instructions; what else there was, was a
count of the bytes in use kept with a sum made safe for every core at once, on each take
and each give back. A size's count is only ever changed by whoever holds that size's
lock, so it's read and written back plainly there now, and the sizes are added up when
Settings asks: 101 billionths. That's every small block in Theos, not only the parts'.

### What's left of a listing

After this, where a listing's time is (the ext one: `bravotest ext profile`):
machine code 11%, memory 38% (the part's texts 8%, its records 7%, and letting go), and
the Rust the part calls for each value and each of `machine`'s words about 15%. NTFS's and
FAT's have more in machine code (18 and 23%: their names are UTF-16, put together letter
by letter) and in the calls out of it (`native::help` alone 3.5 and 7%). So the next
gains are the compiler's: texts and records made by machine code itself, and `machine`'s
words called without the interpreter between. Those are the first item of what's left on
the compiler's list.

**The songs' tags** stay as they were: the asking (`media/tags.rs`) is built into the
apps too, where a part is asked across the app's boundary with values made for that, so
it can't keep its pieces as Bravo's values. Their time is in how the part is asked (the
section above), and that's a change to the part.

## ext2/3/4's writing in Bravo (2026-12-22, last)

The hardest file-system piece that was still Rust: what Theos writes to a Linux volume
when it adds a file or a folder. It's worked out now by a kernel part,
`src/parts/extwrite.bravo` (1,762 lines, 87 functions; it uses the reader's part,
`ext.bravo`, for the volume's sizes and where a group's descriptor lies, and a file of
its own, `ext_sums.bravo`, for the two checksums):

- **the superblock**: the number every checksum starts from (the one the volume keeps, or
  its UUID's), the counts of free blocks and inodes, the marks "in use" and "clean" with
  the time, whether Theos may write to the volume at all and why not, whether there's
  room, and the superblock's own checksum;
- **a group's descriptor**: its counts, its marks for inodes and blocks never used yet,
  the bitmaps' checksums and its own (CRC-32C with "metadata_csum", CRC-16 on volumes
  with only "uninit_bg");
- **the bitmaps**: a free inode found and marked, free blocks found and marked in as few
  runs as there are (a run grown when the next group's blocks follow on), blocks given
  back, and a never-used group's block bitmap made as Linux makes it (the superblock's
  and descriptors' copies, the group's own bitmaps and table of inodes, the bits past the
  volume's end);
- **a new inode**, with its blocks as extents (up to four in the inode, more in a leaf
  block with its checksum) or as block maps (the first twelve pointers in the inode, then
  blocks of pointers one, two and three levels deep), its owner taken from the folder's,
  and its checksum; and the folder's own inode after (its times, a link more for a new
  folder inside it);
- **a folder's blocks**: a new folder's first block ("." and ".."), whether a name is
  there already, the first gap a name fits and the block with the name put there, a block
  of names packed, and every block's checksum;
- **a folder's index** (Linux's "htree"): what its first block says, the way down through
  it by a name's hash, a full block of names split in two by hash as Linux's `do_split`
  splits it, the index given the new block, and, when the index's own block is full, the
  index given a level (the root's entries moved to a block below it) or its block split
  in two; each index block's checksum;
- **the three hashes** an index may go by (the old one, half MD4 and TEA, each with a
  name's bytes taken as they are or with the top bit meaning minus);
- **a folder given a block more**: the last extent grown, a new extent, four extents moved
  out of the inode into a leaf, a leaf grown, another leaf, or (ext2 and ext3) a pointer
  in the inode or in its block of pointers.

The Rust (`fs/ext4w.rs`, 1,535 lines before, 833 now) keeps the reading and writing
of blocks, in the order it did them, and what's asked of the part between: for each group
looked in, where its bitmap is; then the bitmap handed over and the bitmap, descriptor
and superblock taken back as they're to be written.

### Held to the Rust

`bravotest ext writes` (also in the full run), the writer as it was (`reference/ext4w.rs`,
on the reader it stood on) beside the part's:

- **The part's own functions asked one at a time**, each held to the Rust's own for the
  same or, where the Rust did it in the middle of a longer routine, to those lines copied
  out: 4,000 stretches of bytes summed both ways (CRC-32C and CRC-16, any stretch, any
  sum to carry on from); 30,000 names hashed, all six ways, names of every length from
  none to 255 bytes, with and without the volume's own numbers to start from; 20,000
  names put into folders' blocks made every way (gaps, names taken out, lengths that don't
  add up); 6,000 blocks of names packed; 20,000 extents added to nodes; 20,000 inodes,
  descriptors, folders' blocks and index blocks given their checksums, with each kind of
  checksum and with none; 20,000 superblocks made up from a real one (whether the volume
  may be written to and why not, the room, the number checksums start from, the marks "in
  use" and "clean", whether a file fits to the block); the block maps of files of up to
  131,000 blocks, which need pointers three levels deep and which no test volume has room
  for; 6,000 full blocks of an indexed folder split, with names given twice so that
  hashes meet where the split falls, and 6,000 index blocks gone down by a hash some
  entry has; 6,000 each of four smaller sayings (runs cut into extents, a folder's links,
  a name's fitness, whether a folder can grow); a never-used group's bitmap for every
  group of every volume here (444 groups); and free blocks taken from 6,000 bitmaps made
  up, after runs they follow on from and runs they don't.
- **37 volumes written both ways, step by step from the same dice**: this computer's ext
  volumes and twenty-two made for this with `mke2fs` (no checksums, so CRC-16 and groups
  made lazily; a tiny one that fills up; each of the three hashes, with the bytes' sign
  both ways; ext2 and ext3 with 1 KB blocks, whose folders grow through a block of
  pointers; 2 KB blocks with 512-byte inodes; one with hardly any inodes left; two whose
  big folder's index is nearly full at its root and one whose index has a level below it
  already; one that keeps the number its checksums start from though its UUID has changed
  since, and one that keeps none; five of many small groups whose first ones are full, so
  that what's added lands in groups never used, with descriptors kept apart, with CRC-16,
  with a short last group; one that asks for no extra fields in its inodes), most with a
  folder of a thousand names and more given an index by `e2fsck -D`. Sixteen steps a
  round, two rounds each: files of every size that matters (none, one byte, a block less
  one, a block, twelve blocks and one more, a megabyte and more), folders, files added a
  piece at a time and given up part way, names of every kind (255 bytes, every alphabet,
  there already, impossible), over a hundred small files at once, then hundreds more into
  the big folder, twice. After every step the two answers and **every byte of the two
  disks** must be the same, and what's left at the end goes to Linux's own checker.
- **The power going part way**: three more things begun on each disk with a drive that
  takes no more writes after the first few. Both writers must have written the same
  things in the same order up to there: the bytes on the drive at that moment are held
  the same.

All of it agrees: 1,184 steps on the 37 volumes, 82,069 files and folders added (2,148
blocks of indexed folders split, an index given a block or a level 24 times), 32,164
things turned down alike (names there already or impossible, volumes Theos doesn't write
to, no room), every answer and every byte the same after each; all 74 disks clean by
`e2fsck -fn`; and 222 things begun with the power going, the same bytes both ways.

**Mistakes made on purpose**: 60, one at a time, in the part and its checksums
(`mutate_w.py`, kept with the work files). The first pass caught 39. Every one of the
other 21 was something the check couldn't see yet, and each showed what to add:

- the number checksums start from, taken the wrong way: every checksummed volume here
  kept it ready-made and matching its UUID, so both ways gave the same (two volumes
  made: one that kept it through a change of UUID, one that keeps none);
- a volume with errors noted, written to; the room asked for a file, three blocks out;
  the marks "in use" and "clean again": no volume here had the state, the tightness, or
  showed a mark that's gone again by the time a step is over (the direct askings of the
  superblock, and the power going);
- a never-used group's bitmap made wrongly, three ways: what was added never reached
  such groups (volumes of many small groups whose first are full; then every group's
  bitmap asked for directly, since Linux itself never leaves a short last group unused);
- blocks that follow on from one group into the next not joined; extents cut a block
  short; pointers three levels deep; a folder's 64,999th link; a name of exactly 255
  bytes; an index entry of the very hash looked for; a split between two names of one
  hash: each a boundary that dice on real volumes don't land on (the direct askings with
  the Rust's lines copied out).

59 are caught now. The sixtieth (the free count's upper half written whether or not the
volume counts in 64 bits) can't show on a volume under 16 TB.

### What it found

- **A mistake of mine**: the two numbers the oldest of the three hashes starts from,
  mistyped when written out in decimal. The first round of dice passed (no folder with
  that hash was added to); the second didn't. Every other constant in the part was then
  worked out by machine from the Rust's and looked for in the part: all there. And the
  direct asking of the hashes, written after, would have shown it at once: the order NTFS
  taught wasn't followed here, the whole-disk check having come first.
- **One more place the Rust could have stopped Theos**: a folder's entry that says it's
  shorter than its own name (`rec - used` going below nought where a name is put in).
  1,799 of 20,000 made-up blocks. The part passes such an entry by. And the room for
  files on a superblock whose counts make no sense (a sum past 64 bits: 1,849 of 20,000
  made up).
- **A table written outside the functions is slow to look in.** The checksums' tables
  are 256 numbers written out in full (a `let` outside the functions can't call a
  function to make them). Looked up there for every byte, each look went through the
  interpreter: a volume with checksums took 47 times the Rust's time. Each checksum now
  takes its table into a name once, and looks there: seven times. (Machine code reading
  such a table where it lies is on the compiler's list.)

### How long it takes

In the check, where the drive is memory, the steps take the Rust 8.2 s and the part's
writer 52 s: a file added costs 0.63 thousandths of a second of working out where the
Rust took 0.10. By the profiler, most of it is the part's own machine code going through
bytes one at a time: looking through a folder's blocks for the name (28% of its machine
code), a folder's block summed after the name's put in (20%), a bitmap searched and
summed (17% and 7%), the superblock summed twice (9%). The checksums run at about 60 MB a
second in Bravo on this computer; the Rust's ran at several hundred.

The copying alone, as `cdtest ext4write` times it (the quickest of three):

| | writer and reader before 22 December | the Rust writer after its name check was put right | the part's writer |
|---|---|---|---|
| 300 files into an indexed folder of 3,000 | 1,252 ms | 69 ms | 263 ms |
| 1,514 files onto an empty ext2 volume | 1,282 ms | 229 ms | 651 ms |
| the same onto ext3 | 1,289 ms | 238 ms | 645 ms |
| the same onto ext4 | 1,317 ms | 259 ms | 761 ms |
| 300 files onto ext4 | 69 ms | 51 ms | 179 ms |

On a real drive each file added is half a dozen blocks written, which takes far longer
than either. But it's six times the working out, and it's the same thing the listings
showed: loops over bytes in machine code (each byte looked at with its checks) are where
the compiler has most to give.

### In the test machine

The kernel's own copy test (`selftest=copyto`: a folder, four files and a 3.2 MB file in
pieces added to every drive it may write to, and read back) with the part's writer: as a
PC, on ext2, ext3, ext4 and an ext4 volume without checksums; as an ARM computer, on ext4,
ext2 and the one without checksums. All written and read back right, each drive clean by
`e2fsck -fn` after. The part is 652,652 bytes of machine code on ARM (889,477 on a PC),
made ready in 6 thousandths of a second the first time a Linux drive is written to. And
an ext4 volume's 2,521 files are read by the PC kernel as before (the reader lost the two
fields and the function only the old writer used).

## Machine code: which places are read again, said exactly (2026-12-22, evening)

It began as the measuring step of the next piece for speed (a list of bytes' place and
length kept in registers across a loop), and found something nearer first.

**Three loops over bytes, by themselves**, as the ext writer has them: the checksum's table
loop, a folder block's names looked through, a bitmap's bits looked through
(`perf stat`, a Pi 4, what the program costs before its loops begin taken off):

| | Processor instructions | Cycles |
|---|---|---|
| The checksum, a byte | 41 | 15.8 (16.5 ns) |
| A folder's entry passed | 71 | 31.4 |
| A bitmap's bit | 62 | 23.2 |

That's the loop in a function of its own. The same checksum loop written where the
function also shows its answer took 65 instructions and 29.5 cycles a byte: every round
ended by writing five working values to memory that nothing would read, and two of the
loop's values had no register left.

**Why.** Which places of a frame may be read again (`liveness`) decides what machine code
may leave in a register and drop. An instruction `uses` couldn't describe was taken to
read every place, and that went back through everything before it, loops included.
`show` is one such. So was every tree that hands a place over to be changed:
`add(change st.names, n)`, `remove(change l, count(l))`, `insert`, a value put where an
item's number is worked out, though each reads only what it names (and machine code
does the first two itself). In the ACPI part that was 382 instructions, in the
spreadsheet's formulas 216, in the Game Studio 90, in the Calculator 50.

**Now** those say what they read (`reads`, for `liveness` alone: a tree's places with the
ones it hands over, whose names are read and still there after, `tree_reads_with` and
`place_reads`; `show`, `ask`, what a question found put in order). Of the ACPI part's 382,
366 are exact and 16 stay as they were: questions, whose parts read the frame as they
like, and the questions' own givings-back. Tasks and a window's description stay so too.

**What it gains**, measured the same way, each build run in turn:

| | Before | After |
|---|---|---|
| The checksum loop beside a `show`, a byte | 65 instructions, 29.5 cycles | 41, 15.8 |
| The name search beside a `show`, an entry | 92, 42.2 | 71, 31.4 |
| The bitmap search beside a `show`, a bit | 77, 28.0 | 62, 23.2 |
| The Calculator's machine code | 203,972 bytes | 203,716 |
| ACPI, the methods of 94 computers (the middle one; all) | 92.2 ms; 32.0 s | 91.1 ms; 32.6 s |
| ACPI, the E6530's methods (three runs each, in turn) | 483 to 489 ms | 493 to 541 ms |
| The spreadsheet's 599 formulas (first time; read before) | 103.3; 43.6 ms | 102.9; 43.2 ms |

So a program written the ordinary way, its loops in the function that shows what they
found, runs its loops 1.2 to 1.9 times as quick; and the kernel's parts gain nothing
(the E6530's firmware is 2% slower by its best runs, which I can't explain by anything
but where the code now falls in memory). Their time isn't in registers written to
memory: it's in what Rust makes for them and in each read of a list, which is the piece
this was the first step of.

**A check that holds it.** The watching build of `bravotest` (the interpreter by itself,
looking at every frame as every instruction is come to) now also spoils every place that's
said not to be read again and holds a whole number, a number or a truth: another number,
the other truth (`Believed::spoil`). That's the worst of what machine code does to such a
place, which is to leave its memory behind; if one were read after all, the program would
go on with a value it never had, in front of every check that holds programs to what
they should say.

It found one at once, older than today: when a `for each change` loop is cut short (a
failure, the function giving back, the program stopping where it is) the interpreter
puts the item that's out back in its list, and reads how the loop stands from the
loop's three places of the frame to do it (`put_back`). No instruction says so. Machine
code never had those three in registers only, so nothing went wrong; but they were
"not read again" on the way to a `fail`, and spoilt there, a list lost its item
(`native_try`). They're now read at every instruction of a function that has such a loop.

**The ext writer's askings one at a time, in machine code.** Looking for where the writer's
time goes, I found that `bravotest ext writes` asked the part's functions one at a time
(checksums, hashes, superblocks, block maps, splits, bitmaps: the made-up cases no volume
reaches) of the part run as instructions, and only wrote the volumes with its machine
code. They're asked of the machine code now, which is what the kernel runs: all the same
as the Rust there too, in half the time (`EXTW_PLAIN=1` for the old way). And the
profile, with everything in machine code: reads of a list's item are 41% of the part's
machine code, the checksum's loop (written into six functions) about 28% in these checks
and about 14% when volumes are written, where machine code is itself under half of the
writer's time. So the processor's own checksum instruction, next on the list because it
was asked for, should make the checksum itself many times quicker (to be measured) and
the writer about a twentieth; I'd said it would lift the writer most, before measuring,
and that was wrong.

**Checked.** A new program for it, `tests/run/native_read_again.bravo` (loops beside a list
added to, its last item taken off, a value put where an item's number is worked out, a
`show`; `for each change` loops left by a giving back, by a failure caught further up, by
`leave`, and by the program stopping): the same by the interpreter alone, with machine
code, under the watching build, and, in the Terminal's `selftest` on the PC test machine,
with x86 machine code (25 programs there now, all the same as the interpreter alone
shows). The watching build, spoiling as it goes: the 1,038 checks of the whole run that
it reached in an hour and a half, and after them NTFS's reading, ext2/3/4's reading and
(with the newer parts) its writing each by themselves, none wrong. Every check of `bravotest`: 1,072, none failed, with machine code made sure of
(`BRAVO_SURE=1`). The ACPI part against the Rust interpreter on 94 computers' firmware:
57,580 steps the same. The spreadsheet's formulas: 586 formulas, 592 fills and 3,103
help checks the same. The kernel's own `selftest=parts` and its copy test on the PC and
the ARM kernels, whose parts are this machine code.

## The processor's own instructions as words of `machine` (2026-12-22, night)

Asked that day: are things quicker run as 16-bit or 32-bit instructions than as 64-bit,
and is anything quicker still. The answer given: a narrower mode of the processor isn't
quicker (64-bit mode has twice the registers on a PC); narrower numbers in memory are,
because more of them fit in the processor's cache, which Bravo's lists of bytes and the
16-bit drawing filter already use; dividing is the one sum that is slower in 64 bits on
older PCs; and quicker than any of it are the instructions made for one job. Then:
"please complete the last thing recommended", which was those as words of `machine`.

**The words.**

- `count_ones(a)`, `first_one(a)`, `last_one(a)`: how many of a whole number's 64 bits
  are 1, and the place of the lowest and of the highest (64 and -1 when none is). Three
  operations of the instruction set (`OnesW`, `FirstW`, `LastW`, each of one number: the
  other side of the sum is written out as nought), so the interpreter does them as it
  does sums and machine code makes them: on ARM `fmov`, `cnt`, `addv`, `fmov` for the
  count (its vector unit counts a byte at a time), `rbit` and `clz` for the lowest,
  `clz` and a subtraction for the highest; on a PC `popcnt`, and `bsf` or `bsr` with a
  conditional move for the answer when no bit is set. A PC's processor from before about
  2008 has no `popcnt`, and a kernel part's machine code is made when Theos is built, not
  where it runs: so machine code asks first (a bit of `Ctx::can`, which whoever runs the
  program fills in from the processor once) and hands that one instruction to the
  interpreter's own code if the answer is no.
- `crc32c_over(bytes, place, count, sum)`, `crc32_over(...)`, `crc16_over(...)`: a checksum
  over so many bytes from a place, carried on from a running value. The mathematics core
  does them (`math::check`, eight tables each), and CRC-32C by the processor's own
  instruction where it has one (SSE4.2's `crc32` on a PC, the CRC extension's `crc32cx`
  on ARM: eight bytes an instruction). As with AES, the instruction is used only once
  whoever starts Theos has said the processor has it and it has agreed with the tables
  (`set_hardware`: 4,816 stretches, of every length to 300 from every start within
  eight); the kernel's log says which (`cpu: CRC-32C by the processor's own instruction
  (it agreed with the tables)`). A running value that couldn't be one stops the program.
- Dividing on a PC: when both numbers are from 0 to 4,294,967,295 (which a division's
  nearly always are) the 32-bit instruction is used, which processors made until about
  2019 do in a half to a quarter of the 64-bit one's time. Five more instructions decide.
  (Not timed here: the test machine's emulated processor doesn't show it.)
- Found beside them: `bits_and(n, 255)` and its like (keeping the lowest bits) was two
  instructions on ARM and is one (`ubfx`).

The kept form of a program's machine code is format 7 for it.

**Measured** (a Raspberry Pi 4):

| | |
|---|---|
| CRC-32C over a megabyte, by the processor's instruction | 0.20 ns a byte |
| the same by the mathematics core's tables (Rust) | 2.64 ns a byte |
| the same by the ext part's table loop in Bravo | 16.5 ns a byte |
| The word asked for 4 to 64 bytes | 383 to 394 ns each time, whatever the length |
| The part's loop over 4, 16, 32, 48, 64 bytes | 85, 190, 339, 479, 618 ns |
| A block of 4,096 bytes: the loop, then the word | 35.9, then 0.95 thousandths of a millisecond |
| The ext writer, 1,514 files onto ext4; 300 onto ext4; 300 into an indexed folder | 775, 181, 271 ms before; 720, 170, 261 after |
| The same onto ext2 and ext3, which keep no such checksums | 653, 660 ms before; 663, 663 after |

So the instruction is eighty times the Bravo loop, and what's left of a checksum is the
asking: a word of `machine` that Rust works out costs about 390 ns to ask however little
it does (machine code calls the interpreter's code, which works the word's tree out,
finds the word by its name and counts what it's given against the program's memory). The
ext part therefore sums fewer than 48 bytes itself and asks for the rest
(`ext_sums.bravo`), and that asking is the next thing worth making short: every part asks
such words all the time. The writer is 4 to 7% quicker onto a volume with checksums (with
the tables in place of the instruction, 732 and 172 ms: the instruction itself is a
sixtieth of it), which is what the profile had said and not what I'd said before taking
it.

**In the ext writer.** Its checksums go through the word, and its two searches of a
bitmap (a free inode, free blocks) find the first bit that isn't set in a byte with
`first_one` where they tried each bit in turn. The searches gain little by it: they
already passed over full bytes a byte at a time, and to pass over eight at once needs a
number read out of eight bytes in one instruction, which is the piece after this.

**Checked.** Three programs, each run by the interpreter alone, with machine code, kept as
bytes and read back, and under the watching build: `native_bit_words` (6,264 numbers' bits
counted and found by the words and by a loop over every bit: single bits, all but one,
runs, sparse and dense numbers made up; the three checksums by the values they're known
by, E3069283, CBF43926 and BB3D of "123456789", and against a bit at a time on 162
stretches of 0 to 2,048 bytes from every start within nine; a stretch summed in two
pieces; 121 divisions of numbers at, across and far from 32 bits, above and below nothing,
their answers also worked out apart from Bravo), `native_bit_search` (1,500 made-up
bitmaps, full, empty and between, of lengths that aren't whole bytes: 80,935 searches a
bit at a time and a byte at a time, always the same), and `stop_checksum` (what's said of
a running value that can't be one). The mathematics tool holds the processor's
instruction to a bit at a time and to the tables on 4,800 stretches and on a megabyte,
and with it switched off again. Every check of `bravotest`: 1,093, none failed, machine
code made sure of. The ext writer's part with its checksums and searches through the
words: every function asked one at a time and all 37 volumes written both ways, every
answer and every byte the Rust's, each disk clean by `e2fsck`; the same under the
watching build on the ext4 volumes. The ACPI part on 94 computers' firmware and the
spreadsheet's formulas: the same as the Rust, as before. In the test machine: the
Terminal's `selftest` on the PC kernel, 27 programs now, all the same with x86 machine
code as the interpreter alone shows, on a processor without the instruction for counting
bits (the interpreter's code counts) and on one with it; the PC kernel says "with
tables" on the first and "by the processor's own instruction (it agreed with the
tables)" on the second, and the ARM kernel says the second on this Pi; the kernel's
copy test onto ext4, ext2 and ext3 drives as a PC, and onto ext4, a big indexed folder
and a drive with the older CRC-16 as an ARM computer (its checksums by the
instruction): all right, each drive clean by `e2fsck`.

## A Bravo app as it was (2026-12-23, early afternoon)

Decided on 23 December ("Built differently", 1, in STATUS.md): a Bravo app says what its
state is, so Theos can keep it, and nothing a person did in an app is lost by closing it,
by the app going wrong or by the power going. Save stays, for giving something a name
and a place. This is the first step: the state kept and put back, for any app written in
Bravo, and the Calculator of Theos's own.

**In the language** (`src/bravo`): one word, `fresh`, before a thing of the `state`
(`fresh typed: text = ""`): it starts as the program says every time and isn't kept. It
means that only there; anywhere else it's a name (the parser looks for it only before a
name in a `state`). Everything else is the app as it was already written: no app had to
be changed to be kept. A compiled app now knows its state's names and kinds when it runs
(`code::App::fresh`, and `types` no longer emptied once the instructions are made), so a
program kept ready on the drive carries them too (the kept form's number went to 8).

**Kept as words** (`keep.rs`: `write_state`, `read_state`). The file is `As it was.txt`
in the program's own folder: two lines of notes, then a line for each thing, `name:
value`, the value as `keep` has always written values. It's read back by the names and
kinds the program has *now*: the words are cut into things at each line that starts with
a name and a colon before anything is read, so a bracket never closed in one thing spoils
that thing alone; a thing whose words aren't a value of its kind, or that's missing,
starts as the program says; a name the program no longer has is passed over; of a name
written twice the first counts. No program can keep, read or forget anything under the
file's name, and `file_names()` leaves it out.

**When** (`run.rs`, `app_loop`; `Host::keeps_state`, `Host::state_waits`,
`Event::Settled`). After each thing the person does (a press, typing, a tick, a pick, a
key, the wheel) the interpreter tells its host that the state waits; the host answers
with `Settled` once two seconds have passed with nothing more done, and the state is
written then, and again when the window is closed, if its words aren't the ones on the
drive already. What the clock does by itself (`every`) never starts the wait: an app
that counts seconds would be written to the drive for as long as it's open. Where apps
are tried out rather than used (Bravo's Run), nothing is kept.

**Where.** A person's own program keeps it in its folder,
`Documents/Bravo/<name>/As it was.txt`, beside what it `keep`s. One of Theos's own apps
keeps it with the person's own files, as `<Name> as it was.txt` (so each person's
Calculator is their own), which the kernel hands only to that app (`user.rs`), Files and
the search don't show (`library::is_theos_file`), and the part that names a person's
files knows (`parts/people.bravo`, held to its Rust as before).

**What was kept can't leave an app unable to open.** A state that the program can't
live with (the program has been changed since, the file mended wrongly, one damaged
thing starting afresh beside others that didn't) would stop the app every time it was
opened. So until the person has done something in an app that was opened as it was, a
stop is put down to what it remembered: the program's own stop; one go that takes more
than two hundred million steps (loop rounds and calls: no app's go takes a thousandth of
that; the interpreter stops it, machine code as well, since both count the same steps);
or the window closed on a go already a tenth as long. What it remembered is then written
back as notes under lines that say why, and forgotten: for a person's program that puts
the file in the Recycle bin, where it can be read and taken out again; for Theos's own
the notes stay in the file until the state is next kept. The stop says so in a sentence,
and the next time the app starts as it's written. After the person's first doing a stop
is the program's and that doing's, and what was kept before it stays.

**Theos's own apps, gone over.** The Calculator's state is all the person's (the sum,
what's held, the history): kept. The Clock, Notes, Contacts and the Calendar each hold
one record that has in it what they read from their files, and the Game Studio's 23
things follow its level and its canvas: all marked `fresh`, so they open as they did
before. Parting what the person was doing from what's read is the next step for each.

**Checked.**
Eight programs in `bravotest` (`tests/run/app_as_it_was*` and `stop_keep_own_name`, each run
with machine code and without, kept as bytes and read back, a line at a time, and in the
standard form): an app used, closed and opened twice, its count and its list as they
were, what's marked `fresh` as written, a line half typed not kept; a file mended by
hand with a wrong kind, a name the program doesn't have, a record with a field missing,
a bracket never closed and a name written twice, each costing only itself; an app that
stops on what was kept, set aside and open the next time, and a stop after the person's
doing that leaves what was kept; one that never finishes, given up on by its steps; one
closed well into such a go (set aside) and one closed at once (left, then given up on
the next time, and open the third); a file of set-aside notes read as nothing; and the
file's name refused to a program. A test's lines can say that states are kept, put a
file in the program's folder, open the app again, lower the steps and close the window
on a go (`keeps state`, `file NAME`, `open again`, `gives up after N`, `closed after K
asks`). Every check of `bravotest`: 1,149, none failed.

In the test machine (the ARM kernel on this Raspberry Pi 4's own processor): the
Calculator with a sum half worked out (`42 ×`, then `2`), the power cut three seconds
later: opened again, the same; closed by its button in the middle of another and opened
from the menu: the same, and nothing of its file in the menu's search. A person's own
program opened by the Terminal's `launch`, its count taken to 2 and its window closed
within two seconds: opened again at 2; taken to 3 and the power cut: `count: 3` in
`Documents/Bravo/tally/As it was.txt`. A program with a kept state it stops on: the
stop's line and sentence in its window, with what was set aside said after it; Run
again opened it as it's written; a program that never finishes on what was kept was
stopped by its steps with the same said. Both files were in the Recycle bin afterwards,
each with its lines of why at the top and the folder it came from on the bin's list.
On the emulated PC: a sum half worked out in the Calculator, the power cut six seconds
later, Theos started again on the same disk: the Calculator's window was the one before
the cut, pixel for pixel. What it had kept was 296 bytes:

```
-- What "Calculator" was like when it was last used: Theos keeps it here, and the app is the
-- same when it's opened again. Each line is something the program's `state` remembers.
sum: Sum(numbers: [42.0], signs: ["*"], entry: "2", answered: false, answer: 0.0, wrong: false, tape: [])
held: ""
```

The log says when what an app remembered is read (`bravo: Calculator: what it remembered
was read (296 bytes), to open as it was`) and when it's set aside, for a real computer's
log to show.

**Measured** (this Raspberry Pi 4, the test tool): the two hundred million steps an app
is given before it's given up on take 0.8 s of machine code and 24 s where the loop is
left to the interpreter alone; closing the window sets the state aside from a tenth of
that on. The state's file is written once for each pause of two seconds in what the
person does, when its words have changed (the test's counter writes 185 bytes, the
Calculator 296).

**Not done.** Five of Theos's own six apps in Bravo still open as they did (above). What
a state can't say isn't kept: a game's world, a canvas's picture, where a list is
scrolled to and which line is being typed on. An app that's open when the power goes
loses what was done in its last two seconds. The state is written whole each time (an
app with a very long list writes all of it for one more item), and one over 4 MB of
words isn't kept at all. The apps written in Rust keep what they kept before. Going back
through earlier states (undo through days) waits for storage that can go back in time.
And nothing of this has run on a real computer.

## Shaders written in Bravo, drawn by the processor (2026-12-23, afternoon)

The first stage of "the part every maker's graphics driver needs" (docs/graphics.md,
"Every maker's chips"; decided on 23 December): a shader is written once, in Bravo, and
made into a form that any chip can be made code for. The processor is the first to work
that form out, and its picture is what every chip's will be held to. No chip's driver
takes the form yet, and nothing of Theos draws with a Bravo shader by itself yet: this
stage is the form, the making of it, the processor's working out, and the proof that it
gives the picture the Rust it stands for gave.

**A shader is an ordinary Bravo program** with two functions (docs/language.md, "shade,
and shaders"): `corner`, asked for each corner of a triangle, gives its place on the
screen and what's carried to the dots between; `colour`, asked for each dot, gives its
red, green, blue and how solid it is, or nothing. Records say what the shader is given
for a drawing, what a corner brings and what's carried. Nothing was added to the
language for it but four words for looking in a picture (`use shade`). The places,
directions and maps a shader needs are a file of Bravo, `src/g3d/shaders/space.bravo`,
which any program on Theos can `use "space"`; its sums are written in the order the Rust
does them.

**Made into instructions** (`src/bravo/shade.rs`, 990 lines; `bravo::shader`). After the
checker has passed the program, `corner` and `colour` are each gone through as they'd
run, but with numbers that aren't known yet: every call is written in, every record is
its numbers one by one, a loop is gone round as many times as it says, and an `if` goes
down both ways and chooses, name by name, between what each way made. A `return` inside
an `if` is a choice too. What comes out is a row of single sums, each making one number
that's never changed, with the same sum never made twice; then whatever no answer needs
is dropped (a function written in often works out more than its caller uses: a place
through a map has four numbers, a direction wants three), and what the shader is handed
is fetched just before it's first needed. The lit shader's two stages come to 132 and
126 instructions, 1,300 words. What a shader can't have is said about shaders, in the
shader's own line ("a shader can't have `while`: how many rounds a loop takes has to be
known when the shader is made").

**The words** (`src/g3d/shade.rs` says what each means): ten to begin with, then five an
instruction: what to do, where the answer goes, up to three numbers it's worked out
from. Twenty-nine kinds of instruction: a number written in, a number handed in or
given, whether the triangle faces the eye, the four sums, the least and most of two, a
power, eight of one number (the square root, the sine and so on), four comparisons,
three on truths, a choice, a picture looked in, an answer given. Each is one IEEE 754 operation on 32-bit numbers, never
joined with another. `Program::read` looks at every word before anything is worked out:
each instruction works from numbers made before it, of the kind it needs, and every
answer is given once; so the working out itself checks nothing, and a chip's code maker
will be able to take the words at their word.

**Worked out by the processor**, three ways that mean the same:

- what's the same for every dot of a drawing (what's given, what's written in the shader,
  and whatever is worked out from those alone) once for the drawing: 52 of the lit
  shader's 132 instructions for a corner, 19 of its 126 for a dot;
- a run of up to 64 dots of a row at once: each number has a place holding it for every
  dot of the run, and an instruction is a short loop over those, which the compiler turns
  into four dots to an instruction of the processor's. Numbers needed at the same time
  share places (the lit shader's dots need 16), and an answer never takes the place of
  what it's worked out from;
- one dot or corner by itself, for the dots at a triangle's edge that the 3D core colours
  singly.

**Held to the Rust.** The 3D core's lit shader (`Lit`, `src/g3d/mod.rs`) is written in
Bravo (`src/g3d/shaders/lit.bravo`, 82 lines). `tools/g3dtest shade` draws a cube, a ball
and a ring with both, plain, without a highlight, with a picture on them and with their
back faces too, each at three angles: 36 pictures, 662,684 dots, every dot's colour and
depth the same bit for bit. A run of dots at a time gives what the same shader gives a
dot at a time, bit for bit; next to the Rust shader's picture, 131 of those dots differ,
by one part in 255 (the 3D core places a run's dots along the row by another sum than a
single dot's, as it does for its own shaders that take runs). Eight shaders that have
something a shader can't are each told so; one that leaves dots out, with a loop and a
`let` of its own, does what its lines say. 20,000 copies of the lit shader's words,
each damaged in one to three places, were turned down (16,236) or worked out without
harm (3,764), a corner, a dot and a run of each. Every check of `g3dtest`: 305, none
failed. `bravotest` holds the shaders too (each in the standard form, the library a
program by itself, the lit shader made into its 1,300 words), and the guide's own
shader with the rest of the guide's programs: every check of it, 1,157, none failed.
In the test machine (the ARM kernel): a program of a person's that says `use "space"`,
run from the Terminal, gave a length, how far one direction lies along another and the
direction square to two (5, 0.6 and 0, 0, 1), and the guide's shader passed the
Terminal's `check`.

**The same on every computer.** Inside Theos, `selftest=shade` makes the lit shader's
instructions with the kernel's own Bravo and draws nine pictures with it and with the
Rust shader: each the same bit for bit, on the emulated PC (SSE2) and on this Raspberry
Pi's processor (NEON), and the nine pictures sum to the same on both
(`f67695becaa31576`). A second sum, of the dot's stage's raw numbers on 4,000 made-up
dots, came out different on the two (`2942531a148e2a0d` on the PC, `371aafdd78bcc02a`
on ARM), with every picture the same. Two things were looked at. The first was a
looseness, and was closed: the larger of two numbers was the processor's own (Rust's
`f32::max`), which of two noughts of different sign gives one on a PC and the other on
ARM, and a result that isn't a number has a different pattern on each; the words now say
exactly what the larger and the smaller are (the first unless the second is larger, or
smaller, or the first isn't a number) and give one plain "not a number". That changed
neither sum. The second was the cause: Theos's kernel has a PC's processor take numbers
too small to be normal (below about 1e-38) as nought, because on Intel's and AMD's an
operation on one takes a hundred times as long (`cpu::tiny_as_zero`), and leaves an ARM
one to keep them; the lit shader's highlight is a 32nd power and goes that small in 6 of
those 16,000 numbers. `g3dtest shade` works the same dots out on this Raspberry Pi both
ways, its processor set as the kernel sets a PC's for the second: `371aafdd78bcc02a` and
`2942531a148e2a0d`, the two kernels' sums exactly. So the working out is the same bits
on both kinds of processor, and what differs is one setting of Theos's own, which no
dot's colour can show (a dot has 256 steps of each colour). (An app on a PC is given the
processor as it comes, and keeps such numbers: the Terminal's self-test there, later the
same day, said the ARM sum.)

**What it costs** (`g3dtest shade bench`, this Raspberry Pi 4, one core, 960 by 600):

| | The Rust shader | The Bravo shader | |
|---|---|---|---|
| A cube (12 triangles, 148,172 dots), plain | 23.2 ms | 37.1 ms | 1.6 times |
| The same with a picture on it | 42.3 ms | 57.5 ms | 1.4 times |
| A ball of 9,216 triangles (229,413 dots), plain | 40.9 ms | 133.0 ms | 3.2 times |
| The same with a picture on it | 70.7 ms | 168.8 ms | 2.4 times |

Where triangles are big, a run is 64 dots and the instructions' loops do the work.
On the ball a run is 9.7 dots on average (21,267 runs), and 24,007 of its dots are at
triangles' edges and come one at a time: there most of the time goes on telling 107
instructions apart, once for each run and once for each single dot, about 13 ns an
instruction on this processor. A dot at a time throughout, the ball takes 290.9 ms.
The first working out took 163.7 ms for the plain ball and 566.8 ms a dot at a time;
what brought it to 133.0 and 290.9: the numbers that are the same for a whole drawing
worked out once for it and not for every run; the loops over a run handed to the compiler
as rows that can't overlap, so that it does four dots to one of the processor's
instructions; and single dots given a way of their own, every number in one row and each
instruction's places looked up once beforehand (a first try at that way, which looked
them up as it went, was slower than what it replaced: 574.5 ms against 393.8).
What takes the telling apart
away altogether is machine code made from the instructions, which Bravo has both
processors' assemblers for: the next stage, and the first of the code makers the chips
need.

**Not done.** No chip's driver takes the words yet, and the way in for one (memory,
pictures, programs, draws) isn't made: Ivy Bridge still fills in the stage's scenes its
own fixed way. Nothing of Theos draws with a Bravo shader outside the checks, since it
would only be slower. The other nineteen shaders are Rust. A corner brings what a
mesh's corner has and no more; how fast a carried number changes from dot to dot (which
a picture's smaller copies are chosen by) isn't handed to `colour`; a branch on
something the shader is given is worked out for every dot both ways, where it could be
decided once for the drawing; a number written in a shader goes from 64 bits to 32 by
way of the nearest 64-bit number, which for a rare number is one step off the nearest
32-bit one.

## The processor's own code for a shader, made by a code maker written in Bravo (2026-12-23, late afternoon)

The second stage of "the part every maker's graphics driver needs". The first left the
processor working a shader's instructions out by telling them apart, 1.4 to 3.2 times as
slow as the Rust shader. Here the instructions are made into the processor's own machine
code, so there's nothing to tell apart; and the program that makes it is itself written
in Bravo (the rule of 23 December: nothing new in Rust). It's the first of the code
makers, and the others, one for each maker's chips, will be written the same way: a
Bravo program that's handed a shader's instructions and gives back a chip's code.

**The code maker** is `src/g3d/makers/arm64.bravo` (303 lines), for 64-bit ARM
processors. Its `made(placed, places)` is handed one stage's instructions as the 3D core
has placed them (`Stage::placed`: six whole numbers each: what to do, which of what it
works from are numbers kept once for the drawing, the answer's place, and the three it
works from) and gives back machine code as a list of bytes, or none where it has no
instruction for something (a power, a sine, cosine or tangent, or more than 19 places):
such a stage is worked out the plain way, as before.

The code works out **four dots at a time**: the processor's NEON registers hold four
32-bit numbers each, and one of its instructions adds, multiplies, divides or takes the
square root of all four. A place is a register (v0 to v7 and v16 to v26; v8 to v15 are
the caller's to keep), three more are worked in, one holds 1.0 and one "not a number". A
number kept once for the drawing is fetched into a register four times over when it's
needed. What the words leave no choice about is done exactly so: the larger of two is
four instructions (which is larger, is the first a number at all, either of those, then
the one or the other chosen bit by bit), a comparison gives all ones and is made 1.0 or
0.0, an answer that isn't a number is given as the one plain "not a number". Looking in a
picture is the one thing the processor has no instruction for: every place is written to
its row, the 3D core's own function is called for the four spots, and the places are
read back. Each of the processor's instructions was taken from this computer's assembler
(`as`, then `objdump`) rather than from memory, the fixed ones compared word for word.

**The 3D core runs it** (`src/g3d/shade.rs`): `Stage::set_made` takes the code, and both
`work` (a run of dots) and `work_one` (a dot by itself, as a run of one) use it from then
on. It's called as C code is, with the rows of what the stage is handed, the numbers kept
once, the rows for the answers, rows to work in, and the function that looks in
pictures.

**Held to the working out it stands for.** `g3dtest shade` (24 checks now): the lit
shader's 36 pictures drawn by the instructions worked out and by the processor's own
code (860 bytes for a corner's 80 instructions, 1,168 for a dot's 107): the same, every
bit of every dot, a run of dots at a time and a dot at a time. Then 3,000 made-up
shaders, of every instruction the maker has code for in random order, on numbers of
every sort (noughts of both signs, the very small and the very big, infinity, what isn't
a number), a run of 1 to 64 dots and a dot by itself: 2,501 got code of the processor's
own (the rest held more than 19 numbers at once), and every answer of every dot was the
same bits both ways. The code gave the right bits the first time it was run. Every check
of `g3dtest`: 310, none failed; of `bravotest`, which holds the code maker to the
standard form and the checker and asks it for a sum and for a sine: 1,161, none failed.

**Inside Theos.** An app can have machine code put where it may be run (`theos_app::
code`, as Bravo's own programs do); the kernel can't, having none made as it runs. So the
check is shared (`src/shadecheck.rs`): the kernel's `selftest=shade` holds the Bravo
shader to the Rust one as before, and the Terminal's `selftest` ends by doing the same
and then drawing the pictures again with the processor's own code, made there by the
code maker run by the app's own Bravo (three pictures there, not nine: an app does it in
one go of its own, which mustn't be long on a slow computer). On the ARM kernel in the
test machine: `bravo selftest: ok    shaders: 3 pictures, 18466 dots, each the Rust
shader's bit for bit and the same again by 2028 bytes of the processor's own code, made
by the code maker written in Bravo`. On the emulated PC the same step passes with the
instructions worked out, there being no code maker for its processor yet (and the whole
self-test takes eight minutes there, under emulation).

**What it costs now** (`g3dtest shade bench`, this Raspberry Pi 4, one core, 960 by 600):

| | The Rust shader | Bravo, instructions worked out | Bravo, the processor's own code | |
|---|---|---|---|---|
| A cube (12 triangles, 148,172 dots), plain | 23.2 ms | 36.3 ms | 18.4 ms | 0.79 times the Rust |
| The same with a picture on it | 42.3 ms | 57.0 ms | 38.1 ms | 0.90 times |
| A ball of 9,216 triangles (229,413 dots), plain | 41.1 ms | 135.3 ms | 55.5 ms | 1.35 times |
| The same with a picture on it | 70.8 ms | 171.4 ms | 90.7 ms | 1.28 times |

Where triangles are big the shader written in Bravo is now quicker than the one written
in Rust, which colours a dot at a time. On the finely made ball it's a third slower:
there a run is under ten dots and a tenth of the dots come singly, and each call has its
own cost (the registers the caller keeps, put by and brought back; the rows set up; for a
single dot, four worked out to use one).

**Not done.** The PC's processor has no code maker yet: there the instructions are
worked out the plain way. Nothing of Theos draws with a Bravo shader yet. Theos's own
shaders could be made into their instructions and both processors' code when Theos is
built, as the kernel's parts are, so nothing is made as it starts; that isn't done, and
the kernel can't use code made as it runs. A stage that holds more than 19 numbers at
once, or has a power or a sine in it, gets no code (its places could go to rows, and
those functions be called as the picture's is). A corner is worked out by itself, as a
run of one.

## A PC's processor's own code for a shader, and a picture lookup that can't stop an app (2026-12-23, evening)

The same stage as the one before, for the processors Theos mostly runs on: `src/g3d/
makers/x64.bravo`, the code maker for a PC's processor (x86-64), written in Bravo as the
ARM one is, and handed the same thing.

**How it differs.** A PC's processor has sixteen registers of four numbers where an ARM
one has thirty-two, and its instructions work on a register and one other thing, the
answer taking the register's place. So here a place isn't a register: it's its row among
the rows to work in, and an instruction fetches what it works from into two registers,
works it out, and puts the answer in its row. That's three or four of the processor's
instructions where ARM's code has one, and it needs no looking after at a call (nothing
is in registers across one) and no limit on places but the rows there are (22). It uses
SSE, which every 64-bit PC has; rounding down and up, which older PCs have no
instruction for, make a stage go the plain way, as powers and sines do.

**Its instructions' bytes** came from the Rust compiler's own assembler for x86-64, an
instruction at a time (this Raspberry Pi has no PC assembler; `rustc --target
x86_64-unknown-none --emit obj` on a one-line `global_asm!`, then the object's bytes),
not from memory.

**Where it could be tried.** Nothing on this Raspberry Pi runs a PC's code but the test
machine's emulated PC, and there only an app can be handed code to run. So the check of
made-up shaders moved from the tool into Theos's own check (`src/shadecheck.rs`:
`made_up_both`), which the tool now calls as well, and the Terminal's `selftest` runs it:
the lit shader's pictures and a hundred made-up shaders, by the instructions worked out
and by the processor's own code, every answer the same bits. `selftest shade` runs that
part alone (the whole self-test takes eight minutes on the emulated PC).

**It gave the right bits the first time it ran**, as the ARM one did. On the emulated PC,
in the Terminal: `bravo selftest: ok    shaders: 3 pictures, 18466 dots, each the Rust
shader's bit for bit and the same again by 6415 bytes of the processor's own code, made
by the code maker written in Bravo; 100 made-up shaders (90 with code of the processor's
own), every answer the same bits both ways`. (6,415 bytes where ARM's code for the same
two stages is 2,028: three times the instructions, and longer ones.) On the ARM kernel the
same step: 2,028 bytes, and 81 of its hundred made-up shaders with code of the
processor's own, the same bits. Every check of `g3dtest`: 310, none failed; of
`bravotest`, which holds this code maker as it holds the other: 1,164, none failed.

**What the check found on the way: a picture lookup that could stop an app.** The first
run on the emulated PC didn't get as far as the code maker: `Terminal stopped: attempt
to add with overflow`, in the 3D core's picture lookup (`Texture::sample`). The made-up
shaders hand it spots that are infinitely far off, or not numbers at all, on purpose; the
lookup made a whole number of the spot and added one to it, and Theos stops whatever
runs over a whole number's end (the tool on this computer, built without that watch, had
gone on). A shader written in Rust could do the same by dividing by nought on the way to
a spot, so it's a fault that was there before any of this. A spot that isn't a number, or
is more than a thousand million of the picture's dots away, now has nothing at it; every
picture the 3D core's checks draw is unchanged (310 checks).

**How fast it is on a PC isn't known.** There's no PC here but the emulated one, whose
times say nothing. It can be expected to gain less than ARM's code does over working the
instructions out, since each instruction fetches and puts back through memory. So the
Terminal's `selftest shade` times it where it runs: a cube and a ball at 320 by 200, the
quickest of three goes each, by the Rust shader, by the instructions worked out and by
the processor's own code, said with the rest and put in the log. On the ARM kernel in
the test machine (a debug build, so the figures are only good against each other): the
cube 4.2 ms, 8.6 ms and 2.8 ms; a ball of 2,304 triangles 9.5 ms, 32.1 ms and 11.7 ms.
A real PC said its three the same evening: about the Rust shader's time for the cube, and
1.5 times it for the ball ("The E6530's log of 23 December").

**Not done.** The same as after the ARM one, less the PC: nothing of Theos draws with a
Bravo shader yet; Theos's own shaders aren't made ahead when Theos is built; the kernel
can't use code made as it runs. On a PC a stage with rounding in it goes the plain way
(SSE4.1 has the instruction, from about 2008: the maker could be told the processor has
it). Places kept in registers where there are enough would shorten a PC's code.

## The Clock as it was: a timer and a stopwatch that go on without it (2026-12-23, night, later)

The second of Theos's own apps in Bravo to come back as it was, and the first where
something goes on meanwhile. Its owner was asked what a running stopwatch and a running
timer should do with the Clock closed: both keep running, and the timer rings, as on a
phone.

**Where it's kept.** Not in an app's `As it was.txt` but in `Clock.txt`, beside the
alarms, because Theos has to ring the timer without the Clock. A line each
(`src/parts/alarms.bravo`, the one file that reads Clock.txt for the Clock and the
kernel):

```
timer going 60 1797123479 72.4
watch going 0 1797123423 16.8
laps 1.2
tab 3
```

The timer is set for 60 seconds and ends at that moment known two ways: by the clock on
the wall, and by how long Theos has been running (`uptime()`, a new word of `time`).
Where the two agree, to 2.5 seconds, Theos has been running all the while and the second
counts, exactly; where they don't, it has been off or asleep, and the first does, to the
second. So a stopwatch is exact from one opening to the next, and right to a second after
a power cut. The lines are written when something is pressed, not two seconds later, and
only when they change; while a timer or a stopwatch runs nothing is written.

**Who rings.** The kernel: it asks the part (`ringing`) when Clock.txt is read or written
and when the computer wakes, keeps the moment, rings at it, and writes the file without
the running timer (`rung`), which the Clock sees within a second. One that ended more
than a minute before is said in a notice. The Clock still only hides while a timer runs,
and rings it itself if nobody has two seconds after its end: that's for a computer with
no Theos storage, where there's no file.

**Checked.** The Clock's script in `bravotest`, and a second one that closes it and opens
it again five times, a minute later, after hours with Theos started again, with the timer
running, paused, and beside the stopwatch (a script can say `open again` and `away 60`,
or `away 60 restarted`). Of the part: a moment right on every day from 1970 to 2099; the
timer just started, a minute on, after a restart, after a sleep, and long over; an alarm
that switches itself off leaving the timer's line; 4,000 damaged files, each with an
answer that can be gone by and nothing that rings twice; and the alarms still ring what
the Rust rang. Every check of `bravotest`: 1,178, none failed. In the test machine
(ARM): a ten-second timer with the window closed rang; a minute's timer and the stopwatch
going when the power was cut had 27 seconds left and 20.4 counted when the Clock was
opened again, and the timer rang when its minute was up; on a copy of the same disk
started later, `"Timer done (1 minute)" while Theos was off or asleep`.

**Not done.** Setting the computer's clock (or its going to summer time) while a timer or
the stopwatch runs makes them wrong by as much after a restart; while Theos stays on they
aren't touched. Notes, Contacts, the Calendar and the Game Studio still open afresh.

## Whole file systems in Bravo: CDs, DVDs, the Mac's and Windows' drives, partition tables (2026-12-24)

Asked on 24 December: a lot of the Rust replaced. Going over the last moves showed why the
Rust shrank so little: NTFS's and ext's parts say what bytes *mean*, but the Rust round
each still reads the blocks, follows the trees and puts a file together (`fs/ext4.rs` is
429 lines after its move). So this time the part does all of it.

**One word more.** `drive`'s `read_drive(place, bytes)` lets a part read the volume it's
asked about ([language.md](language.md#drive)). With it a file system is five functions in
Bravo, the same five for every one: is this volume yours; open it; the names in a folder;
where on the volume a file's bytes lie; how much is free. `src/fs/told.rs` (365 lines) is
all the Rust there is for any of them: it answers the word, keeps the last few things read,
brings a file's bytes in from where the part says they lie (so films and big copies go at
the speed they did, no byte passing through Bravo), and reads ahead on discs.

| Moved | Rust it was | Bravo it is |
|---|---|---|
| CDs (`parts/iso.bravo`): Joliet's and Rock Ridge's names, DVD films shown whole | 258 | 267 |
| DVDs and Blu-ray data discs (`parts/udf.bravo`) | 482 | 547 |
| The Mac's drives (`parts/mac.bravo`, `mac_tables.bravo`) | 720 | 863 |
| Partition tables (`parts/partitions.bravo`): GPT, MBR, Apple's; and every change Theos makes to one | 512 | 590 |

| Windows' drives (`parts/ntfs.bravo`), the reading round the part of 22 December | 486 | 465 more |

(And 275 lines they share, `volume.bravo`.) Of the 2,458 lines of Rust, 550 are
there now in other forms: `told.rs`, and `part.rs` with 176.

**A table is never half thought out.** The part doesn't write. It works a change out whole,
as a list of writes in their order, and `part.rs` carries them out: the table's copy at the
end of the disk first, block 0 last, as before. One thing is safer than it was: the
installer's table read block 0 only after four of its five writes; now a disk whose block 0
can't be read is left as it was.

**Held to the Rust** (`bravotest discs`, `bravotest partitions`), which is kept there:

- 23 real volumes gone through side by side in two sizes of block: every name, length, date
  and place, and every file read here and there and whole (up to 7,584 things on one); then
  each damaged where the old reader looks, 150 times, and with places that can't be read.
  On six of the damaged ones the Rust stopped the program; the Bravo never does.
- 600 made-up CDs, 7,316 names as a Mac takes them apart, 1,500 files at made-up places.
- 120 made-up drives, each told of alike (partitions, free room, Theos's own), and each
  change done to a copy by both: the same answer, the same writes in the same order, the
  same drive byte for byte.

Then twenty mistakes were put into the Bravo on purpose. Of the first twelve, five went
uncaught, so the made-up CDs, names, files and tables at the edge were added; all are caught
now but for four that change nothing a disc can show.

**What it found.** In the old Rust: write-once discs and UDF 2.50's metadata partitions were
never known for what they are (the names of such partitions begin with a star the Rust
didn't expect), so it read none of nine discs made here with their blocks moved about, as a
write-once disc's are once something on it is changed. The Bravo reads all nine. In the new
Rust, before it was ever used: a DVD's film shown whole and its first piece begin at the
same place, and were taken for the same file; a file's length is part of which one it is now.

**In the kernel** (test machine, a PC): 1,755 files on a CD and a Mac's drive, each read whole,
the same as the old reader's to the bit (`selftest=files`); a new stick's first start, its
table grown to the stick and Theos's partition made, which `sfdisk` finds no fault with,
and its second start.

**How long it takes** (Raspberry Pi 4, everything in memory): a CD's folders listed in 7 to
13 times the Rust's time, a DVD's 8, a Mac's 10: 0.03 to 0.05 ms a name, where a disc drive
takes a tenth of a second to begin a reading. Files are read at the speed they were.

**Windows' drives, the same night.** NTFS's part knew what the bytes mean; now it reads them:
records found through the table's own runs, an attribute put together from every record
that has some of it, big folders' blocks, files with holes and never-written ends, the free
space counted. It has a sixth function, `piece`, for files whose bytes don't lie on the
drive as they are: packed ones (NTFS's own compression, unpacked in Bravo now, at 450 MB a
second for a packed text) and tiny ones kept inside their record. All 13 test volumes, as
they are and damaged 120 times each, read as by the Rust: 1,573 goings-through, 2.1 million
names, 308,000 reads; the Rust stopped the program on 31 of the damaged ones, the Bravo on
none; and 2,518 files alike in the kernel. Files are read a little quicker than before
(what's read goes straight where it's wanted); a folder's names take 7 millionths of a
second each where they took 5, because all of a big folder's names are now kept until the
last is made (42 ms for 6,000 files). Handing them over a few hundred at a time would put
that back, and isn't worth its trouble yet.

Not tried on a real disc, a real Mac's drive, or (this way) a real Windows drive. About 170 lines nobody used went as well (a text
box from before the apps were programs of their own, `textarea.rs`, is another 346): found
by building everything with nothing allowed to be unused.

## Reading aloud's words in Bravo (2026-12-24, night)

What a voice says isn't what's written: "Dr. Smith paid $1.01 at 3:05" is nine words, three of
them nowhere on the page. The 1,790 lines of Rust that knew how were `speech/text.rs` (where
sentences end; numbers, years, money, times, percentages, ordinals, Roman numerals and
abbreviations into words; a word's stress), `rules.rs` (the US Navy's 310 letter-to-sound
rules of 1976), `words.rs` (311 words those get wrong) and `ipa.rs` (a word in the phonetic
alphabet a natural voice takes, from a dictionary of 124,099). They're `parts/speaking.bravo`
now, with the rules and the words as lists in files of their own (`speaking_rules.bravo`,
`speaking_words.bravo`), which is where to put right how Theos says something. 99 lines of
Rust are left, which ask.

**Letters.** What a letter, a digit, a capital or a space is, in every alphabet, wasn't
something a part could ask; `characters.bravo` has it for this part and the next that take
writing apart, from tables made from Unicode's own.

**A sentence at a time.** The Rust worked a whole text out before the first word was said. Now
a text is split into sentences at once, and each one's sounds are made when its turn comes
(on the main core, before the voice makes them sound on another).

**Held to the Rust** (`bravotest speaking`): every character of Unicode; every word of the
dictionary looked up, and a fifth of them said by the rules alone; Theos's own documentation
and 1,200 pieces of writing made up of everything that's said otherwise than it's written:
over 30,000 sentences, each its words, its place, every sound with its stress and pause, and
its IPA. All the same the first time it was run. Of fourteen mistakes then planted, eight went
uncaught until sentences long enough to be split, numbers past 63 bits and a few short words
were added to what's made up; the two still uncaught change nothing that's said.

**How long it takes** (Raspberry Pi 4): 100,000 characters split into 1,525 sentences in 127 ms,
where the Rust took 121 for the splitting and all the sounds; then 4.3 ms for a sentence
(3.6 without the IPA), 57 times the Rust's, most of it the rules made ready again for each
sentence. A sentence takes seconds to say.

**In the kernel** (the ARM one, in the test machine): both test sentences read with the natural
voice (`saytest`), and a speech recogniser that listened wrote them down but for two small
words ("canoe" as "can", "glue" as "blue"). Not tried on a real computer.

## Linux's drives in Bravo from end to end, written as well as read (2026-12-24, morning)

ext2, ext3 and ext4 had two parts in Bravo since 22 December: `ext.bravo` knew what the bytes
mean, `extwrite.bravo` what to write. 1,262 lines of Rust round them (`fs/ext4.rs`,
`fs/ext4w.rs`) still read and wrote the blocks, went from list to list and tree to tree, and
kept the order. That's `parts/linux.bravo` now (1,172 lines), which uses the other two; and
the Rust is `fs/told.rs`, the same as for a CD or a Windows drive. It's 179 lines longer for
being the first time a part *writes*: files and folders added to any file system that will
have it, not only this one.

**Three more words.** `drive` has `write_drive`, `flush_drive`, and `write_data`: the bytes of
the file that's being added, put at a place, which the part never holds
([language.md](language.md#drive)). The kernel refuses all three unless it asked the part to
add something, and refuses any write past the volume's end, which the Rust before never
looked at. What the part keeps in hand of the drive is changed as it's written.

**Held to the Rust** (`bravotest ext`, `ext writes`), which is kept there:

- 466 volumes (66 real ones, 400 made up), as they are and damaged: 7,906 goings-through,
  558,939 names, 477,422 reads. And drives some of whose sectors can't be read any more,
  which hadn't been checked before.
- 39 volumes written to both ways: 83,523 files and folders added, every byte of the disk the
  same after each of 1,248 steps, all 78 disks clean by Linux's own checker.
- **The order.** What a drive holds when the power goes depends on what had been written by
  then. Before, that was sampled: 222 things cut off after a few writes. Now both write
  through a drive that notes every sector: 2,582,454 of them, in the same order.
- The edges: files as long as the free space and a little over and under, files of two
  gigabytes on a volume that says it has none, a file finished when the last inode has
  gone, a folder whose index is full on both levels.

Then fifty mistakes were put into it on purpose. The first pass caught 37. Of the rest, one
only makes it read more slowly, one changes nothing at all, and one I hadn't planted right;
the other ten are what the worn drives, the order of the sectors, the edges and two volumes
made for it (a folder in a later group than there's room in; free space only before the
folder's own) are for. All are caught.

**What it does better.** A folder's files were looked up one at a time, up to one reading of the
drive for each; they're read 32 KB of the table at a time now. A bitmap was written a sector
at a time, and is written whole: 937,449 writes to the drives where there were 1,696,315, for
the same sectors. A drive that can't read the whole block a file's inode is in is asked for the
inode alone. And a damaged volume whose lists of blocks name one another says it's in a
thousand million pieces, for each of which the Rust would have taken 32 bytes; a map of more
than a million is given up on.

**How long it takes** (Raspberry Pi 4, everything in memory): copying 1,512 files onto an empty
ext4 volume 1.10 s (1.05 before). A folder of 2,500 names 14 ms (9 before, 3.4 in Rust): the
part makes each file's entry itself now. The map of a 4 GB ext3 file 37 ms, as before. Files
are read and written at the drive's speed.

**In the kernel** (the ARM one, in the test machine): 5,042 files on an ext2 and an ext4 drive,
each with the length and checksum the old reader gives; five files copied onto each of an
ext3, an ext2 and two ext4 drives, read back, and the drives clean by Linux's checker. Not
tried on a real drive.

**Put right on the way.** `cdtest`, which reads disk images as the kernel does, hadn't built
since NTFS moved the night before: nothing builds every tool. It builds again.

## FAT and exFAT in Bravo from end to end: sticks, cards and Theos's own storage (2026-12-24, afternoon)

The last two file systems, kept till last because Theos keeps a person's own files on the
second. What the bytes mean (`fat.bravo`) and what to write (`fatwrite.bravo`) have been
Bravo since 21 December; the 1,684 lines of Rust round them (`fs/fat.rs`, `fs/exfat.rs`) are
now `parts/fatdrive.bravo` (648 lines: FAT12, 16 and 32) and `parts/exfat.bravo` (1,252).
exFAT's does more than any part before it: files are renamed, moved and deleted, a folder
goes with everything in it, the volume's health is looked at and put right, a file is
written over where it lies (a hibernation), and a drive is made into an exFAT one.
`fs/told.rs` is 222 lines longer for that, `fs/mod.rs` 54 shorter. **Every file system Theos
knows is Bravo from end to end now**; BitLocker's unlocking and an audio CD's tracks aren't.

**One more word.** `drive` has `read_stretches`: several stretches of the volume as one row of
bytes ([language.md](language.md#drive)). A folder that lies in pieces is read in one go, and
the last one is kept and changed as it's written to, so that putting a thousand files in a
folder doesn't read it a thousand times.

**Held to the Rust** (`bravotest fat`, `fat more`), which is kept there:

- 240 volumes of every shape cards and sticks come in: sectors of 512 to 4,096 bytes,
  clusters of 512 bytes to 128 KB, one FAT or two, exFAT's map and its table of capitals in
  pieces, tables of every kind and none, free space so scattered that nothing new lies in a
  row. Every other one is filled first, and half of those then damaged. 9,435 steps on them,
  1,199,122 changes to the drives, all the same and in the same order, which is what decides
  what's there when the power goes.
- Drives with sectors that can't be read any more: the part reads everything the Rust could,
  and 173 things more.
- 120,000 searches for free space, against the plainest way of looking.
- Volumes as big as the drives people have, nearly full: exFAT of 20 GB, 130 GB and 3 TB,
  FAT32 of 30 GB, 128 GB and 2 TB (on a pretend drive that keeps only what's written to it).
- 16 volumes written all over by the part, clean by Linux's own checkers.

Then 103 mistakes were put into the two on purpose. Of the first hundred, the checks caught 82;
what's in the list above that goes past plain volumes is mostly there for the rest. All are
caught now but eight, which change nothing anybody could see. The last to be caught was a
fresh drive's map not wiped past its first 64 KB: every volume the checks had made until
then was too small to have more than that, and every stick of 16 GB or over has.

**What the Rust got wrong**, found by holding the two together and by Linux's checkers; all put
right:

- A file whose name found no room (a full drive) kept its clusters, marked as used with
  nothing to show for it, and left the volume marked as being changed.
- A folder that has itself in it (a damaged volume) kept the health check, and the deleting
  of a folder with everything in it, going for ever.
- Nothing at all written over part of a file that lies in pieces wiped a cluster of it.
- A very long name didn't fit in a folder where clusters are 512 bytes.
- A name that FAT or exFAT can't keep was said to be "there already", and control characters
  were let into names. It's said for what it is now. And a file from a Linux or Mac drive
  with such a name (a colon in a photo's time) couldn't be copied into Theos at all: it
  gets a dash there instead.

**How long it takes** (Raspberry Pi 4, everything in memory): a thousand files put into one
folder take 983 ms on FAT32 (1,466 in Rust) and 204 on exFAT (101). A folder of a thousand
listed takes 9.7 and 7.2 ms (1.5 each): the part makes each file's entry itself. Files are
read and written at the drive's speed. A 3 TB drive's map of what's free is read in 133 ms
(260), a 2 TB FAT32 drive's free space counted in 1.7 s (4.6); the health check of 3 TB with
nearly all of it to be put right takes 7.1 s (1.1).

**In the kernel** (the ARM one, in the test machine): 2,001 files on a FAT32 and an exFAT drive
with the checksums the Rust gives; files copied onto a FAT32, an exFAT and a FAT16 drive; and
with Theos storage written by the part, the self-tests of locked files, the vault, photos'
originals, kids mode and people, each disk clean by Linux's checker afterwards. The PC's: a
fresh stick's first start, which makes its storage; Theos updated from within Theos; a
hibernation, and the coming back from it. Not tried on a real computer.

**Found on the way**, by those last three:

- **An update could have been refused.** Theos knew a kernel by the first place in it with its
  mark's letters, and a kernel has those letters in the code that looks for them too. Which
  comes first is up to the compiler: the test kernel's had it the wrong way round, the
  ones on the sticks happen to be right. The first place that says a build is taken now.
  And kernels of 64 MB or more weren't looked at, with Theos's at 48 and growing; it's 128 now.
- **Apps stopped after a hibernation** ("Notes stopped working and was closed"), and would have
  after a deep sleep on a PC whose counter starts again then. Apps read the processor's
  counter for themselves, without asking the kernel; it began from nought, time went
  backwards, and the first subtraction stopped them. The kernel had allowed for that in its
  own time only. It tells the apps what to add with everything that happens now. Tried: a
  note open in Notes, a hibernation, and the typing goes on where it was.
- **The five background photos were in the kernel three times over**, once for each place that
  uses them (a `const`, not a `static`): 4.8 MB of the test kernel's 55.
- **Notes' first words** ran out of its window at both ends when it opened small.
- **A damaged Mac drive could have used all of a computer's memory.** A leaf of its list of
  names that names itself, or one before it, as the next was gone through up to a million
  times, its names added each time (in the Rust too). Each is gone through once now, and
  what was found is shown. The run of all the checks that came upon one restarted the
  Raspberry Pi it was on, twice; it's kept within a part of the memory since.

## Keyboards, mice, touchpads and controllers in Bravo (2026-12-24, evening)

What input devices say, made into what Theos does, is a kernel part now: `parts/hid.bravo`
(1,443 lines). USB and I2C devices are understood by the report descriptors they give of
themselves (tablets, touch screens, touchpads, media keys, gamepads, mice and keyboards with
more than the simple report), plain USB and Bluetooth keyboards by the report every one of
them can send, Xbox 360-style controllers by theirs, and laptops' PS/2 touchpads (ALPS and
Synaptics) by their makers' own packets; the gestures of a touchpad's fingers are one piece
of code for all of them. 1,248 lines of Rust are gone, 185 are there now: each device's
reports handed over, and what the part says of each passed on, six numbers for each key,
movement, place or touch. The interrupt handler gathers a PS/2 touchpad's bytes into packets
itself, as before; no part is asked with interrupts off.

**Held to the Rust** (`bravotest hid`), which is kept there: 1,500 report descriptors (real
devices' of eleven kinds, made-up ones, broken ones), every one of their 6,836 fields the
same; 179,572 reports to them, 18,000 reports of hands moving on touchpads, 29,700 packets of
PS/2 touchpads, 12,000 reports of controllers and plain keyboards, and 77,747 keys, movements,
places and touches told, the same and in the same order. `tools/hidtest`, which has known
devices' reports and what each must give, asks the part through the kernel's own files.
118 mistakes were planted: 106 of the first 117 were caught, and what the checks lacked is in
them now (a tap of exactly a quarter of a second, a stick at just what counts as pushed, a
screen of twelve fingers, the odder packets); five are left that change nothing.

**The smoothing's sums.** A finger's place is smoothed (the 1 euro filter, and a small circle a
resting finger can wobble in). The Rust worked in 32 bits, Bravo's numbers have 64, so the
Rust was built twice for the check, with each: the part does exactly what the one with 64
does, and the one with 32 was the same in 17,918 of 18,000 reports and never more than 4
points of the pointer's way off after 500.

**What the Rust got wrong**, put right:

- **A media key worked once.** Most keyboards say which media key is held as one number, and
  0 when none is. The 0 wasn't taken as saying anything, so the key was never let go of: the
  second press of "louder" did nothing, until another media key was pressed.
- When more keys are held than a keyboard can tell of, it says so in place of the keys; the
  Rust took them all to be let go of, and pressed again after.
- A key numbered past those there are was taken for the one 256 before it.

**How long it takes** (Raspberry Pi 4): a mouse's report 14 millionths of a second (1.6 in
Rust), a gamepad's 21, a two-fingered touchpad's 34 (2.6), the fullest, a keyboard's with a
bit for each key, 84 (8). A touchpad sends about 125 a second: under half a hundredth of one
core's time.

**In the kernel** (the ARM one, in the test machine; 232 KB of machine code, ready in 2 ms): a
note typed on a USB keyboard, capitals and signs too, and pointed at with a USB tablet; a
pretend ALPS touchpad's packets, a finger moving the pointer, two scrolling and the
pointing stick (`testtouchpad`); two taps and a swipe on a pretend touch screen (`testtouch`).
Not tried on real ones: the E6530's touchpad and pointing stick are this part's from now on.

## PDF files in Bravo: the way round one, its locks, and saving (2026-12-24, night)

The part of the PDF reader that finds its way round a file is a program in Bravo now, and so is
the part that writes a new one: `src/pdf/pdf.bravo`, five files of 3,746 lines behind it. A PDF
is numbered things (dictionaries, rows, streams of packed bytes) and a table at the end of where
each one is.

- `things.bravo` (588 lines) reads things from text, however crookedly they're written.
- `unpack.bravo` (682) undoes how streams are packed: deflate, LZW, letters for bytes, runs, and
  the predictors PNG has.
- `locks.bravo` (704) opens protected files that ask for no password: MD5, SHA-256, SHA-384 and
  SHA-512, RC4 and AES, for all five ways files have been locked since 1994.
- `document.bravo` (1,102) follows the tables, plain ones, packed ones and both at once, back
  through every time the file was written to again; looks through the whole file when they're
  damaged; and gathers the pages, each with what it takes over from the lists that hold it.
- `save.bravo` (670) writes pages of one or several files as a new one, turned, in any order, with
  photos as pages and with what was added on top.

1,310 lines of Rust are gone, 373 are there now: `file.rs` keeps the open file as the program
gives it and turns each thing asked for into what the drawing takes, `edit.rs` hands over what's
to be saved. Drawing a page (its fonts, pictures and shapes) and writing the PDFs Writer and the
scanner make are Rust still.

**The first program carried by an app.** Until now what's ready made in Bravo was the kernel's.
How a program is carried and read back (`partrun.rs`) is shared now, the build makes the parts
before the apps, and the docs program carries this one. The kernel no longer has the PDF reader in
it at all: it was there for a self-test, which `tools/pdftest check` does now.

**Held to the Rust** (`bravotest pdf`), which is kept there: the locks' and packings' sums 4,833
times; 14,717 things read from odd text; 422 files, 22 of them real ones, the rest made up in
every shape (tables of both kinds, straight and crooked, things packed in streams, files written
to again, every lock, lengths said elsewhere, loops), and those damaged 5,430 times: whether each
opens, what it says if not, its pages, its title and every thing in it, 850,732 things. Then 795
files saved from their pages, 9 MB, the same to the byte. 146 mistakes were planted; 138 were
caught (after the checks were made to look harder, twice), and the other 8 change nothing that's
read or written: three only make it slower, one leaves a line out of the log.

**What the Rust got wrong**, put right:

- **Most letters were missing from PDFs made with LaTeX**, as papers and manuals often are.
  Their fonts (PostScript's own, "Type 1") share pieces between letters, and the reader stopped
  at the word before the first piece, so it never had any: a letter drawn with one wasn't
  drawn. In other Type 1 fonts the slight curves came out wrong. This was in the drawing, not
  in what moved, and none of the checks had seen it, since both readers draw with the same
  Rust: it was found by looking at the pages on the screen. A 19-page manual's pages are as
  poppler draws them now; the other 21 pages drawn from the PDFs here are the same to the dot
  as before; and `tools/pdftest check` draws a made-up font that shares its pieces.
- A protected file's thing that had been written over (its "generation" isn't 0) was unlocked
  with the wrong key.
- Something added to a page whose last entry is a dictionary of its own (a transparency group,
  say) wasn't in the saved file.
- Two streams that each say the other is their length were read round and round until the program
  stopped.

**How long it takes** (Raspberry Pi 4): a 290-page book of 58 MB opens in 106 ms (13 in Rust),
19 pages made with LaTeX in 14 (1.5), a one-page form in 1.2 (0.1); the program itself is made
ready in 20 to 50 ms, the first time a PDF is opened. An ordinary page is then drawn in 8 to
15 ms, everything on it found and unpacked (5 to 10).

**In the kernel** (2.0 MB of machine code on ARM, 2.7 on a PC, the most of any but the firmware
interpreter's: what a part's machine code weighs is the next thing to work on). The ARM one, in
the test machine: the book, a plain PDF, files protected with RC4 and with AES-256, the LaTeX
manual, and a file cut short, which says it has no pages left. The AES one was then
highlighted, written on and drawn on, its second page turned, and saved over itself: poppler
and Ghostscript open what was saved, its title kept, and the drive is clean by Linux's checker.
On the emulated PC a protected file opened. Not tried on a real computer.

## The parts' machine code, in less than half the space (2026-12-24, late)

The kernel's parts in Bravo, and the PDF reader's, had grown to 19.0 MB of machine code in what a
PC starts from (14.0 on a Raspberry Pi), some 600 bytes for each line of Bravo, all of it read from
the stick at every start. They're 8.6 MB now (6.1), and nothing got slower for it. The file a PC
starts from was 51.1 MB on the stick, and is 40.8.

**What it was.** A throwaway count of every byte by what it was for said it wasn't the programs'
work that weighed so much, but what every function does at every turn, written out each time (on
ARM; a PC's is much the same):

| What | Times | Bytes each | Of the whole |
|---|---|---|---|
| letting go of what a place holds | 27,000 | 93 | 18% |
| Rust asked to do an instruction, and coming back from it | 18,483 | 94 | 12% |
| calls to Rust, with registers put away and back | 48,860 | 39 and 72 | 17% |
| calls between functions | 5,189 | 236 | 9% |
| registers written to memory on the ways back to the interpreter | | | 7% |
| one more holder of something | 10,315 | 36 | 3% |

(Some of it counted twice: the asking is itself a call to Rust.)

**What's done now.** Those are pieces of code at the front of each program's machine code
(`native.rs`: `Shared`), a dozen of them in 1 KB, gone to and come back from: an address and a
call, 8 bytes on ARM where letting go was 93. The way back to Rust is kept on the stack for it, so
that the processor's own call and return are free, and its guess at where a return goes is right
every time. Some things became simpler on the way:

- **Letting go never fails.** The last holder letting go, and something other cores may be
  counting too, were the interpreter's to do. Rust does both when it's asked, and machine code
  goes on. Nor does one more holder: a count other cores may be changing is changed in one step
  nothing can come between. So thousands of ways back to the interpreter weren't needed at all.
- **The ways back that write registers to memory share their endings**: what most of a
  function's write is written last, by one piece of code they all come to.
- A whole number is written with its kind in one instruction on ARM, and a PC's instructions
  are the short ones wherever the number or the distance in them fits a byte.

**Is it still right?** The whole of `bravotest` passes, and made sure of (`BRAVO_SURE=1`: nothing
left past a frame), on ARM; and in the build that watches (what the maker of machine code goes by
held to what's really there, at every instruction) the language's checks and those of the input
devices, partition tables and the eighteen small parts. **A PC's machine code goes through the same checks here now**, which it
never could before: `bravotest` is built as a PC program (`x86_64-unknown-linux-musl`, linked by
Rust's own linker) and run by `qemu-x86_64`, Debian's emulator for programs, about 25 times slower:

    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-C linker-flavor=ld.lld -C link-self-contained=yes"
    cargo build --release --target x86_64-unknown-linux-musl
    qemu-x86_64 target/x86_64-unknown-linux-musl/release/bravotest language

`bravotest language` is new: everything but the parts, which take most of the time.
(`BRAVO_SLOW=30` gives programs that ought to end thirty times their twenty seconds there.)
All 1,005 of the language's checks pass on a PC's code so, and the checks of every part tried
there: partition tables, input devices, PDF files, songs' tags, Windows' drives (54 minutes) and
the eighteen small ones. The other file systems' checks would take most of a day at that speed;
the PC's kernel reads and writes drives in the test machine instead (below).

**How fast** (Raspberry Pi 4, the code before and after timed in turn): a drive's folders
listed 2 to 6% quicker, PDFs opened 4 to 8%, a word looked for despite a slip 5%, the unpacker
4%, input devices' reports the same; nothing slower by more than chance. A part is read back a
fifth quicker.

## What needn't be asked of Rust (2026-12-24, last)

A profile of the input devices' part said machine code was 15% of its time: most of the rest was
Rust, asked to do some small thing. The question was which things, so they were counted. Working
through the timing's reports asked Rust 3.6 million times; PDFs, 6.2 million.

- **Three quarters of the asking was for constants**, the program's own values: a list or a number
  written once at the top of the file (`kinds[c + 1] is white` asked for two). One that's a whole
  number, a number or a truth plain to see (`1024 * 1024` is) now simply is that value wherever
  its name is, as if it had been written out. The rest are read where they lie.
- **Something read out of a list or record that's itself in a record, or a constant, is read
  where it lies** (`d.lists[k]`, `a.b.c`, texts and lists as well as numbers): nothing gets one
  more holder and one fewer again.
- **Sums, items and fields inside something bigger** were worked out by Rust with the whole of it,
  a tree gone through node by node. They're worked out by instructions first now, in the order
  the tree would have, so that what goes wrong first is what did (`lower.rs`: `quick`).
- A record's field or a list's item set to a text, a list or a record; a whole number made a
  number; and a working place with something still in it from another way through the function,
  at which machine code used to give up (FAT's check of a name did, once for every letter).
- A list of bytes that grows starts with room for 32, not 8.

Working through the same reports asks Rust 0.38 million times now, and the PDFs 1.26. What's left
is mostly making things (records, lists, a case of a choice, a text out of bytes) and comparing
texts.

**How much quicker** (Raspberry Pi 4, against the code this evening's push had):

| | Before | Now |
|---|---|---|
| a mouse's report | 13.6 millionths of a second | 7.3 |
| a gamepad's | 20.1 | 12.8 |
| a two-fingered touchpad's | 33.8 | 19.9 |
| a keyboard's with a bit for each key | 78.5 | 21.3 |
| a PDF of 290 pages opened | 103 ms | 69 |
| 19 pages made with LaTeX | 13.5 ms | 9.6 |
| a thousand names on FAT32 listed | 9.1 ms | 7.8 |
| the same on exFAT | 7.0 ms | 6.4 |
| on NTFS, in blocks of the usual size | 22.8 ms | 19.4 |
| a thousand files made in a FAT32 folder | 5.6 ms | 4.8 |

Linux's drives and CDs are as they were: their time goes in making the names and entries
themselves.

**A mistake made on the way, and what showed it**: one line rewritten lost that an item of a list
of bytes is a whole number, and every byte compared went to Rust again. Every check passed, since
the answers were right; PDFs took 70% longer. Timings after each step are a check too.

**Both in the kernel.** The ARM one, in the test machine: the PDF reader's program is 796 KB
of machine code where it was 2.0 MB, the input devices' 123 KB (232). A locked PDF highlighted,
written on, drawn on, a page turned, and saved: poppler reads what was saved; the 290-page book;
a file cut short; a note typed on a USB keyboard, capitals and signs too; the pretend touchpad
and touch screen; the self-tests of the parts, of people and of the vault, their drives clean by
Linux's checker after; and 11,391 files on two Linux and two Windows drives read from end to
end, every checksum the one the tool gives. The PC's, emulated: the parts' self-test; the
firmware's own code run by the part (a zone that warms until Theos turns the computer off; a
battery, and a lid that puts it to sleep); a PDF locked with AES-256 opened from a stick; a note
typed. And beside the Rust they were: the firmware interpreter on 94 computers' tables, every
one of 57,580 steps the same, a tenth quicker than before; the spreadsheet's 586 formulas; the
editors' 251 checks. Not tried on a real computer.

## BitLocker's unlocking and audio CDs in Bravo: every file system now (2026-12-25)

The last two readers of drives that were still Rust. With them, everything Theos knows about
what's on a drive, a card or a disc is Bravo's.

**BitLocker** (`parts/bitlocker.bravo`, 900 lines, where `fs/bitlocker.rs` had 711; 210 lines of
Rust are left, which ask the part and read the drive for it). The part finds the volume, reads
the three copies of what Windows keeps about it and takes the first whose sum is right, says
what opens it, and opens it: a recovery key's 48 digits or a password stretched by 1,048,576
rounds of SHA-256, a startup key file, or the clear key of a volume whose protection is
suspended, each opening the volume's own key (AES-CCM), which opens the key the sectors are
locked with. Then reading: AES-XTS, AES-CBC, and Windows 7's AES-CBC with its diffuser; the
first sectors from where BitLocker moved them, and noughts where it keeps its own things.

**Four more words of `machine`**, which the part is made of: `sha256_of(bytes)`,
`aes_locked(key, bytes)` and `aes_opened(key, bytes)` (whole blocks of sixteen, each by itself,
with the processor's own AES instructions where it has them), and `bytes_xor(a, b)`. The PDF
part had a function called `aes_opened` of its own; it's `cbc_opened` now (and `aes_closed` is
`cbc_closed`), which is what they do.

**Audio CDs** (`parts/audiocd.bravo`, 249 lines, where `fs/audiocd.rs` had 173; 73 are left,
which read the sectors the part says a file's bytes lie in). The part reads a disc's CD-Text
(the album, who plays it, each track's title), names each track as a WAV file, writes the
file's first bytes (with the title, the artist, the album and the track's number in them), and
says where on the disc any stretch of a file is.

**Held to the Rust.** `bravotest bitlocker`: the pieces by themselves 8,401 times (recovery
keys, passwords, keys locked by AES-CCM, key files, the stretching); 900 volumes made up, of
every method, with sectors and blocks of 512 and 4,096 bytes, To Go or not, opened by a clear
key, a key file or nothing, with entries that are odd, too short, or past what counts, and
each of them damaged five times (13,887 things: what each says of itself, what's written in
the log, what opens it, and its bytes from many places); and the 21 volumes of cryptsetup's
test set, which Windows 7 to 11 made, opened every way each can be and read whole: the Rust's
bytes, and the SHA-256 Windows' own reading gives (`bravotest bitlocker all`; 19 open, and the
two that can't be read are refused for the same reasons). `bravotest audiocd`: 2,500 CD-Texts,
whole and damaged, 3,353 tracks as files, and 20,118 readings off a pretend drive, one sector
of which can't be read: the same bytes, and the same number of commands to the drive.

**Mistakes planted.** Of 70 in the BitLocker part, 57 were caught at first. Four of the
thirteen change nothing that can be seen. The other nine were real gaps in the made-up volumes,
which had no entries too short to be what they say, nothing past the end of what counts, no
second key or description, no key file's key of no bytes, no key file's protector before a
clear key, and no first sectors kept between two blocks; with those added all nine are caught.
Of 28 in the audio CD part, 24 were caught at first; with a disc of more texts than it has
tracks, a track said twice, and a file said to be shorter than its track, 27 are; the last
(how many sectors of a track are left) can't matter by itself, since the file's end stops the
reading first.

**What the old Rust had wrong**, found by the checks and not carried over: two tracks at the
same place on a disc (no real disc has that) took the reading past the track, and a reading
from past a file's end inside its first bytes stopped the program (nothing asks for one).

**How long it takes** (Raspberry Pi 4). Opening a volume with a recovery key or a password:
2.46 s, where the Rust took 1.66 (it is meant to be slow: each of the million rounds is asked of
Rust by itself now). Reading: AES-XTS 128 39 MB a second (the Rust: 77), AES-XTS 256 34 (60),
AES-CBC 128 39 (71), with the diffuser 9 (46), AES-XTS on a drive with sectors of 4,096 bytes
43 (85). A 4 KB reading takes 80 to 105 millionths of a second (44 to 62), 401 with the diffuser
(84). So a BitLocker drive is read at about half the speed it was, and one from Windows 7 with
the diffuser at a fifth.
Left to do: a whole run of sectors opened by one word instead of a word for each sector, and
the diffuser's sums by machine code.

**The host tools.** The kernel has a lock for each part, so one part can be asked while another
is waiting for Rust's answer: a file system's part reads a BitLocker volume through the
BitLocker part. The tools held all their parts under one hold and stopped there; each part has
its own now (`host_parts.rs`). `cdtest bitlocker` opens the 21 volumes with the part and finds
the file system inside each.

**In the kernel** (both, in the test machine): a volume with a clear key opened by itself; one
with the diffuser by its recovery key, one with AES-XTS 256 by its password, a To Go stick by
its recovery key, each with the file system inside found and its name read through the part;
a wrong recovery key opened nothing. The pretend audio CD's three tracks were listed with
their CD-Text names and read whole. cryptsetup's volumes hold no files (Linux's own NTFS tools
refuse them too: only their first sectors are real), so no file has been read through
BitLocker in the kernel, only on the host. Not tried on a real computer: no real BitLocker
drive or audio CD has been read by Theos yet.

## The Settings window's pages in Bravo (2026-12-25, afternoon)

What's on each of the Settings window's eleven pages, where each thing is, and what a press on
it asks for: 1,180 lines of `src/settingsui.rs`, the window's 2,124. They're
`parts/settingsui.bravo` now (3,060 lines in the standard form, which gives every thing a
button is told a line of its own): the cards and rows, the joined buttons, switches, sliders
and lists, the calendar, the picture of two screens, the words cut short where a window is
narrow, the lists that drop down and where their choices go.

**Not an app of its own yet**, though the to-do list said "as Bravo apps", and this should be
said plainly. The window is still the kernel's: the desktop's Rust draws the things the part
lists and carries out what a press asks for. An app outside the kernel would have to be handed
everything the pages show (the sound outputs, the screens, Bluetooth, the people, the
processor's readings) and be let change the clock, the people and the settings, which is the
permissions work that hasn't been done (Safety, 1). The layout is what could move now, and it's
the Bravo such an app would run.

**What's left in Rust**, 1,196 lines of `settingsui.rs`: gathering what the kernel knows for the
part (some 320 lines: `facts`), drawing each kind of thing, carrying out a press, the background
chooser. Beside it `settingsacts.rs` (323 lines: the window's own kinds of things, each made
from what the part gives) and `settingsfacts.rs` (745 lines, made by a tool, below). Counted
honestly, the Rust written by hand went from 2,124 lines to 1,519: less than the part's size
suggests, since what a page shows has to be asked of the kernel's Rust by Rust until those
pieces move too.

**Records made from the part's own text.** A part is handed records by place, not by name:
`Facts` has 28 fields, `Computer` 55, `Screens` 40, and one out of order is a page that
doesn't show. `tools/partrecords.py` makes the Rust records from the part's, with the two ways
across, so they can't differ. (The first piece of Rust in Theos made from Bravo.)

**How wide words are** is the one thing the part asks while it works: a part may `use
graphics`, and whoever asks it answers `written_wide` (here with the window's own letters).

**Held to the Rust** (`bravotest settings`): the old layout is kept line for line in the test
tool, and what it read from the kernel it reads from a stand-in that answers out of the same
facts the part is handed. 3,000 rounds of made-up kernels, settings and windows (33,000
windows of every page, 2.3 million things on them, 363,000 lists that drop down, 125,000
places of their choices), every one the same; and each thing as the window's Rust keeps it,
made from the part's, is what the old layout made (so the table of 70 presses is held too).
The first whole run differed only where the made-up facts said what no kernel would (the
same resolution twice; one Bluetooth address on two devices).

**Mistakes planted** by a script at places picked by chance (`mutate_s.py`: a number one more,
plus for minus, `is` for `is not`, `and` for `or`, `<` for `<=`, one ink for another, a text's
last letter gone, another act): 720 of the 2,649 places such a mistake could be, in three lots
of 240, of which 229, 234 and 229 were caught at first. What got through showed what the made-
up facts lacked: a February in a year that ends a century, a found Bluetooth device that's
known already, a nought among the numbers that may be unknown, two screens arranged in next to
no room, windows so narrow that a row's buttons come up against its words, letters of more than
one width (wide ones never left room for three dots and a letter where words are squeezed most;
narrow ones never ran onto a third line), words that end in a space, a memory module's speed of
1, a voltage ending in .100, a region of exactly as many towns as fill a column. With those,
706 are caught; the other 14 change nothing a page shows (a number never used, a guard against
what can't be). One of the first missed showed where the Bravo was less faithful than it
looked: the Rust began with "the open card" being the first thing in the window, the Bravo with
none, which would have stopped it had a row ever come before a card.

**In the kernel** (both, in the test machine): the kernel as it was and as it is, started the
same way, every page pictured at its top and scrolled twice, then through a run of presses (the
highlight colour, bold text, the region's list opened and chosen from, the town's, a slider's
step, the scrolling, the keyboard layouts listed, kids mode): 44 pictures of each kernel on ARM
and 44 on a PC, the same dot for dot but for This PC's (the memory in use and the timings of
"How it feels" are never the same twice) and three on the PC where the pointer was caught drawn
in one and not yet in the other. The part's machine code is 656 KB on ARM and 926 KB on a PC
(it carries the settings part's records and functions with it).

**How long it takes** (Raspberry Pi 4): a page laid out by the part takes 0.45 to 1.45
thousandths of a second, where the Rust took 0.002 to 0.08: a fixed 0.4 or so for handing the
facts over and back (every page's facts, each time), then some 8 millionths for each thing on
the page. The window asked for its layout several times for each picture (to draw it, for its
scroll bar, for how far it scrolls), which showed in "How it feels" at once: a picture usually
13 ms where it had been 10. It remembers its last three layouts now, with what they were made
from, and asks again only when something has changed. With that, and with only the shown page's
facts gathered (at first every page's were, each time: the sun and the moon, the towns, the
sensors), a picture of the window takes usually 12 ms in the test machine where it took 10, and
a press reaches the screen as quickly as it did. Left to do: the facts kept as the part's own
values between askings, and a thing's fields set as it's made.

Not tried on a real computer.

## Fax pictures in Bravo: the first of PDF drawing (2026-12-25, evening)

Many scanned PDFs are pictures packed as faxes are (CCITT Group 3 and Group 4): runs of white
and black, each row told by the row above. The 266 lines of Rust that unpacked them
(`src/pdf/ccitt.rs`) are `src/pdf/fax.bravo` now, one of the PDF reader's own files (937 lines
in the standard form, 590 of them the tables of codes, a number to a line). It's the first
piece of drawing a page to move; the rest (the page's instructions, its fonts and pictures,
some 3,800 lines) is still Rust.

**The same bytes, found another way.** The Rust tried every code of every length against the
next bits, a bit at a time, and painted a row a dot at a time. The part looks a run's code up
by the next thirteen bits in a table it makes at the start (the shortest code that fits, which
is what trying the lengths in turn found), paints a row a byte at a time, and joins the rows
two by two. Held to the Rust all the same, so what comes out is its bytes for any run of bytes,
whole or damaged.

**Held to the Rust** (`bravotest fax`): the check has an encoder of its own, so pictures of
every kind (blank, black, noise, strokes that carry on from the row above as writing does, long
runs) are packed all three ways, with rows begun at a byte or not, then unpacked by both: as
they are, damaged four ways, and bytes that are no fax at all, each told the right width and
height and wrong ones. 1,500 pictures, 81,000 unpackings, every byte the same; and where a
picture was whole and told right (2,265 times) it came back as it was drawn, so the encoder is
a fax's. And three PDFs made with libtiff's packing rather than the check's own are drawn by
Theos's reader to the same picture, byte for byte, before and after (`tools/pdftest`); poppler
draws them the same.

**Mistakes planted** by the script written for the Settings window, pointed at this file: 200
of the 918 places such a mistake could be (the tables of codes among them). 196 were caught at
first; one more once pictures of every width were made up (a run of 1,472 white dots has a code
of its own, which no picture had needed); one the language's checker turned down; the other two
change nothing (a guard that can't be needed).

**How long it takes** (Raspberry Pi 4), a page of 1,728 by 2,200 dots of writing: Group 4, 373
ms where the Rust took 117; Group 3 in one dimension, 286 where it took 254; in two, 350 where
it took 149. So a scanned page's picture is unpacked in about a third of a second. Left to do:
where the row above changes is looked for from its beginning for every piece of a row, as the
Rust looked; kept from one piece to the next it would be found at once, but only where the
row above is in order, which a damaged one needn't be.

**Names.** A program's files share their names: `Bits`, `row` and `white` were taken by the
PDF reader's other files, and the checker said so when `pdf.bravo` first used this one.

**In the kernel** (both, in the test machine): the PDF app opened pages packed by libtiff from
a stick, a Group 4 one on ARM and a Group 3 one on a PC, and showed them as poppler does. Not
tried on a real computer.

## A page's streams unpacked in Bravo, and what it costs (2026-12-25, night)

A page's own instructions, its fonts and its pictures are streams, nearly all of them packed
(deflate, LZW, bytes written as letters, runs). The PDF reader's Bravo program has unpacked
them since 24 December for finding its way round a file; drawing a page still went through
the Rust that did the same (`src/pdf/filter.rs`, 241 lines). That's gone: the drawing asks the
program (`file.rs`, `unpacked`), handing it the stream's dictionary as the program keeps one,
and says itself only which picture's packing is left (JPEG, fax, JBIG2, JPEG 2000), by the
same rule. `file.rs` is 66 lines longer for it.

**Held to the Rust.** The unpackers were (24 December). What's new is the way to them: every PDF
this computer has and 120 of the check's made-up ones (117 that open, 587 pages) drawn by
`tools/pdftest` before and after, every picture the same byte for byte; and `bravotest pdf`,
which reads every stream of its 422 files both ways.

**What it costs**, measured as the app runs it (each file's second opening: the tool makes a
function's machine code the first time it's used, which the app, carrying it ready made, never
does; my first timings had that in them and were wrong by as much as a page's worth). All 587
pages took 5.45 s to draw with the Rust's unpacking, and take 7.66 s: 1.40 times. Nearly all
of the difference is one file, a page that is a single picture of 150 MB unpacked (4.6 s where
it took 2.7); without it, 1.11 times, most pages a few thousandths of a second longer.

**Two things found by measuring, and put right.** A picture written as letters (ASCII85) took
2.2 times as long as the rest of its page: the unpacker joined each four bytes onto all it had
so far, writing the whole out again each time; a byte at a time it's as quick as the Rust (a
first page in 130 ms, the Rust's 125). And the loop that puts back what a predictor took away
read the byte to the left and the byte above for every byte, whatever the row needed; a loop
for each kind of row took the big picture from 6.0 s to 4.7.

**What's left is the compiler's.** In the big picture's 4.6 s, 44% is that loop and 33% the
unpacker copying bytes it has seen before, and in both the time is reading one byte out of a
list and adding one to a list, a dozen of the processor's instructions each. That's the first
item of the compiler's list (a list's place and length kept in registers through a loop), and
this is the plainest case for it yet.

**Mistakes planted** in the two functions changed (the script written for the Settings window,
pointed at them): 120 of the 152 places such a mistake could be; 111 caught at first, six more
once the check made first rows of every kind, letters just past the last that counts and
short last groups (its streams' packings are tried 12,833 times now, not 4,833); the other
three change nothing.

**In the kernel** (both, in the test machine): the PDF app opened a file whose page, fonts and
picture are all written as letters over deflate or JPEG, from a stick, and showed its pages as
before. Not tried on a real computer.

## The Files window drawn by a part (2026-12-25, late)

What the Files window draws and what a press on it lands on: the places on the left, where one
is, the tools and which can be pressed, a folder's rows with their signs, and the nine dialogs
(a name, a locked drive's key, picking a folder, being sure, something said, locking, unlocking,
opening the vault). It was 650 lines of `src/files.rs`, drawing straight onto the screen; it's
`parts/filesui.bravo` now (1,438 lines in the standard form). The part doesn't draw: it lists
the strokes (a box, a round box, a disc, a line, a triangle, words, a line to type on), in the
order the Rust made them, and `files.rs` makes each on the screen. A press is the same way
round: the part says what it landed on, and the Rust does what that asks for.

**What's left in Rust**, 1,763 lines of `files.rs` where there were 2,147: everything Files
does (listing folders, copying, the Recycle bin, ZIPs, locks, the vault, the keyboard), what's
to be shown gathered for the part (108 lines), and its strokes made (35). Beside it
`filesfacts.rs` (272 lines, the part's records, made by `tools/partrecords.py`) and
`filesacts.rs` (21). It is not an app of its own, for the reason Settings isn't. One line of
where things are is still said twice: where a row is, which the keyboard's arrows need.

**Only the rows in sight are handed over.** A folder may have thousands of rows; the part is
given those that may be in sight (it says where the list is first, since that depends on how
many rows the tools take), and how many there are in all.

**Held to the Rust more closely than pictures would** (`bravotest files`). I had expected to
hold this one by pictures of the two kernels only, the old drawing not being a list of things.
It didn't need that: the old drawing is kept line for line in the test tool and draws onto a
canvas that writes each call down as the stroke the part would list, so the two are compared
stroke for stroke. 4,000 made-up windows (every place, folders of none to hundreds of rows,
each dialog, windows of every size down to ones too small to show anything): 270,000 strokes;
249,000 presses, at spots all over each window and in the middle of everything drawn; the
tools; and where the rows go. All the same, and the same the first time it was run.

**Mistakes planted** by the script written for Settings, pointed at this part: 600 of the 1,695
places such a mistake could be, in two lots of 300, of which 287 and 297 were caught at first.
Five more were once the made-up windows had names of every length (so that the place words are
cut short is come to from both sides), every kind of document, and the heights at which "Try
again" just fits above Drives; one the checker turned down; the other ten change nothing.

**In the kernel**: both, in the test machine, the kernel as it was and as it is played the same
run of presses on Theos storage and a stick: a row picked, the dialogs for a new name, moving,
deleting and locking (with letters typed), a folder put in the vault, a new folder made, a
folder of books opened, the vault, the stick's files, the dialog that picks a folder gone
through, the Recycle bin. 27 pictures of each on ARM and 27 on a PC, the same dot for dot. (My
first run of presses closed the window half way, and its last pictures matched all the same,
being of the desktop: the pictures were looked at, not only counted.)

**How long it takes**: (Raspberry Pi 4) the window drawn by the part takes 0.3 to 0.7
thousandths of a second where the Rust took 0.02 to 0.12, with what's shown gathered in 0.008
to 0.016 of that. The window keeps what was last drawn with what it was drawn from, and asks
the part again only when something to be shown has changed.

Not tried on a real computer.

## A list of bytes kept in a register round a loop, and numbers read out of bytes in one instruction (2026-12-26)

The compiler's item that drawing a PDF's pages was waiting for (the notes of 25 December, night:
in the slowest page, 77% of the time was a byte read out of a list or added to one, in two
loops). What machine code did for one byte read: looked at what kind of list the name holds,
fetched where it's held, how many items it has, where they are, moved along to the item, and
read it: eleven of the processor's instructions and four reads of memory besides the byte.
Every time, though the list was the same list all the way round the loop.

**What's kept now.** Where a list of bytes is held (one of the function's own names) is kept in
a register, one of the seven that keep whole numbers, from one instruction to the next and
from one round of a loop to the next. What kind of list it is is looked at once, as the
register is given it. If the name doesn't hold a list of bytes then (nothing yet, or an empty
list written out, which is a list of values until something is added), the register is given
a stand-in instead: nobody's list, with no items and no room (`native::NOUGHT`). Whatever
reads or adds through it finds the item isn't there, or that there's no room, and goes the way
it always went for anything out of the ordinary. A read through the register is six
instructions; adding to the list and changing an item of it use it too, and adding keeps it
right when making room has moved the list.

**When it's forgotten.** After any instruction that may put something else in the name or take
what's there out (`uses` and `puts` say which; one they can't speak for forgets every list),
at a call (where nothing is kept as it is), and wherever the interpreter does an instruction:
the way back into machine code fills the registers afresh. A loop keeps a list only if nothing
in it puts another in the name, besides adding to it or changing an item where it is.

**What a loop keeps, chosen by what it saves.** A list read or added to counts four times what a
whole number read does. Two things were found in the choosing as it was: the step of a
counting loop had a register though it's written into the code and never read (every `for`
loop gave one of its five away), and the loop's own name wasn't counted, though it has a
register all the way round, so a sixth thing was kept that the loop's passing values pushed
out again every round. Registers are given up in a better order as well: a loop's own aren't
taken for a passing value while anything else will do, and a value worked out by the last
thing an instruction does may take the register of something that isn't read again.

**Smaller things.** An item is read, and written, through where the items are and its number
in one instruction (it was two). A byte made by `low_bits(x, 8)`, or fewer bits, isn't looked
at again before it's added to a list of bytes.

**Numbers out of bytes.** `machine`'s `unsigned(bytes, place, count)` and `unsigned_big`, where
the list is one of the function's names and how many bytes is written out as 1, 2, 4 or 8, are
an instruction of Bravo's now (`Op::Un1` to `Big8`) and one load of the processor's, with the
bytes turned end for end and moved down where the highest comes first. They went through
Rust before, as every word of a kit does: 1,408 instructions for four bytes. Whether the
bytes are there is seen to as the word's own Rust sees to it, and anything else (not a list of
bytes after all, bytes that aren't there) is the interpreter's, which asks the word's Rust: so
a program stops where it stopped, saying what it said. The parts that read numbers a byte at
a time (the file systems do: `d[o + 1] + d[o + 2] * 256 ...`) aren't changed to the word yet.

**A PC's code maker never read memory through r12**, one of its seven registers, and couldn't
have: that register needs a byte more in the instruction, which wasn't written. Nothing read
through a kept register before today. Found by reading the code, before anything was run.

**What it takes now** (a Raspberry Pi 4; the processor's own count of instructions and of
cycles for each byte, or each number, from two lengths of run of a little program; the
programs are in `~/.cache/theos-test/work/loops/bench`, not in the project):

| A loop that | instructions, was | now | cycles, was | now |
|---|---|---|---|---|
| reads a byte and sums it | 25 | 20 | 9.0 | 7.1 |
| reads a byte from one list and adds it to another | 39 | 28 | 15.2 | 10.2 |
| puts a picture's row back (a byte from each of two lists, summed, added to the second) | 65 | 48 | 21.9 | 17.2 |
| adds bytes again from further back in the same list | 38 | 30 | 13.3 | 11.2 |
| reads a number of four bytes a byte at a time, in a little function | 91 | 71 | 38.2 | 30.1 |
| reads it with `unsigned(d, o + 1, 4)` | 1,408 | 29 | 890 | 11.3 |

Drawing every page of the PDFs kept to test with (587 pages, each file's second opening by
`pdftest`): 7,601 thousandths of a second with the compiler as it was, 6,904 now; the Rust that
unpacked streams took 5,453 (25 December). The slowest page, one picture of 150 MB: 4.61
seconds, now 3.93; the Rust took 2.72. The parts' own timings, the tool as it was against the
tool as it is, each twice: most within 3% either way; a folder's names listed on NTFS 5 to 7%
quicker and on exFAT 10%, the deflate unpacker on the language's guide 3.9 thousandths of a
second where it took 4.4, the runs of a 1 GB file found on ext4 in 31 where it took 36.

**One timing reads worse and isn't.** "A key typed by the keys in Bravo" (`bravotest engine`)
says 5.0 millionths of a second where it said 4.5, every time. The key's own work is 8,183 of
the processor's instructions where it was 8,145 (counted with the same key typed 100,000 times
by a Bravo program), half a hundredth more, and the machine code of the functions it goes
through differs by a few instructions on ways rarely taken. I put the timing down to where
the tool's code lies in memory, as on 21 December, not to anything a key does.

**What I'd said, and what it came to.** I'd put this first because it's what a PDF's slowest
page waits for, and it has won back a part of that, not all: every page of the test PDFs drawn
takes 1.27 times what the Rust took, where it was 1.40; the slowest page 1.44 times, where it
was 1.70. In the two loops, a byte added still asks whether the list is nobody else's and has
room (seven instructions), every round of a loop counts down how many it may still do (four),
and every sum is looked at for going past what a whole number holds (one each). And I chose one
register a list (where it's held) over two (where its items are, and how many): a PC has only
the seven, and the loops that matter keep two lists and three or four numbers. With two, a read
would be four instructions on a Pi, not six.

**How it's held.** Three new programs among the language's checks
(`tests/run/native_byte_lists`, `native_bytes_past`, `native_bytes_before`), run with machine
code and without, kept as bytes and read back, and looked at line by line: a list changed for
another as a loop goes, handed over to be changed in the loop that reads it, read and added to
in one loop from nothing, two names for one list with one of them changed, a list emptied and
filled again in the loop, more names than there are registers with two lists, a list in a
record's field beside a name's, lists of 16- and 32-bit numbers, and every `unsigned` and
`unsigned_big` at every place of two lists, held to the same number worked out a byte at a
time; then a number read past the last byte, and before the first, each stopping as it did. The
language's 1,026 checks pass made sure of (`BRAVO_SURE=1`), and as a PC's machine code under
emulation (`pcbravo.sh`: the language, the songs' tags, the input devices and the six); the
whole suite: 1,342 checks, none failed. Both kernels built without a warning. On ARM in the
test machine: a locked PDF changed, saved and read by poppler, the book, a file cut short, a
note typed, the touchpad and the touch screen, the self-tests of the parts, graphics, people
and the vault, every file of four drives (ext4 and NTFS, 11,391 files) read as the tool reads
them, and the Terminal's `selftest` with the three new programs in it. On the emulated PC: the
firmware's zones and its lid and battery, a locked PDF from a stick, a note typed, and the
Terminal's `selftest`. Not tried on a real computer.

**Next for these loops** (asked for on 26 December): the processor's wide registers, sixteen
bytes worked on in one step, as words of `machine`: STATUS.md, Speed, 6.

## Films' and songs' files read in Bravo: MP4 and MOV first (2026-12-26)

What's inside a film's or a song's file, as far as its packets: the first of "(e) what's inside
films' and songs' files". Until now each kind of file had a reader in Rust (`src/media`: MP4 and
MOV, MKV and WebM, AVI, the MPEG streams, and the sound files), each giving the decoders the
same thing: what the pictures and the sound are, and packet after packet of each. They're to be
one program in Bravo, `src/media/media.bravo`, with one piece of Rust that asks it whichever
kind of file it is (`src/media/told.rs`, 191 lines), as the file systems have one. This is that
program and that Rust, with the first kind of file in it: MP4, MOV, M4V, M4A and 3GP
(`src/media/mp4.bravo`, 1,173 lines in the standard form; `film.bravo`, 85, what every kind of
file is read into). `src/media/mp4.rs` is gone (230 lines) and `src/video/mp4read.rs`, which
read the index, asks the program for it (166 lines where there were 354: the Video Editor's
types and the asking). The decoders are Rust still.

**Where it runs.** The kernel plays songs itself and the Videos and Music apps are a program of
their own, so each carries the films' program ready made, as the docs program carries the PDF
reader's (`src/mediapart.rs`, built into the kernel and into the apps' library, which has
Bravo's runtime in it for this now). The program reads the file itself by `drive`'s word
(`read_drive(place, bytes)`), which `told.rs` answers from whoever opened the file. On ARM the
Videos and Music program is 3.59 MB where it was 2.98, and the kernel's file with every app in
it 41.7 MB where it was 40.7; the program's machine code is 177 KB on ARM and 249 KB on a PC.

**One thing done otherwise, on purpose.** The Rust wrote out where every sample is as a film
was opened, 32 bytes a sample. A camera's MOV has its sound unpacked, one sample for each
1/48000 of a second: ten minutes of film were 29 million samples and 900 MB before the first
picture. The Bravo leaves the tables as they lie in the file and finds a sample in them when
it's wanted (by halving, in rows of numbers kept eight bytes each), remembering where the last
one lay for the one after. Every packet it gives is the packet the Rust gave. Only the Video
Editor, which goes to and fro among all the samples, still has them all written out
(`mp4_indexed`), by the same tables.

**How it's held** (`bravotest media`). The Rust that read these files is kept in the tool, and
every file of a folder is read both ways with everything said of it written down as text: what
its pictures and sound are, every packet of both (when, whether a key picture, its bytes), what
going to fifty times in it gives and the two packets after each, the index with every sample's
place as the Video Editor has it, and every read of the file that was asked for, in order. The
two texts have to be the same. The folder (`~/.cache/theos-test/films`, not in the project) has
988 files: the films and songs on this computer, 53 that FFmpeg made in every way it packs one
(each picture and sound packing, a camera's MOV with every kind of unpacked sound, B pictures,
pictures turned, a changing frame rate, two minutes, forty seconds of unpacked sound), and 895
written by a script from those, of the kinds FFmpeg won't write: tables out of order, short of
their samples and past them, 64-bit places and headers, what describes a packing written with
every length and flag the rules allow and cut short at every byte, every four letters the
reader knows and near misses. 986 are the same both ways, 9,395,677 packets, read for read; the
other two the Rust stopped on (a header with nothing in it) and the Bravo calls damaged. The
first run of the first five real files was the same; nothing found since was a difference, only
a slowness (below).

Then every file damaged once by chance (cut short, bytes of its index changed, counts made
huge), each way reading it in a process of its own with a limit on its memory: of 987, 980 read
the same, to the words said of a file that can't be opened; on the 7 the Rust stopped on, the
Bravo said the file was damaged.

**Mistakes planted** in the Bravo by chance (`mutate_media.py`): 300 of the 930 places a
mistake of 23 kinds could be. The check caught 218 at first, and what it missed showed where
the files were thin: nearly all the odd files above were written after that, for the misses.
With them it catches 265; one the checker turns down; the other 34 change nothing that can be
seen (a starting value always written over, a halving that's right either way, a reading that
only looks whether a table is all there).

**What the planting found in the Bravo itself:** nothing wrong, but one thing slow. A sample's
place was found by adding up the sizes of the samples before it in its chunk, each time; an odd
file with twenty-two thousand samples a chunk took over five minutes where the Rust took a
second. The last place is remembered now for the next sample (and the Video Editor's list goes
chunk by chunk).

**What it costs** (Raspberry Pi 4, `bravotest media speed`):

| | the Rust | the Bravo |
|---|---|---|
| a clip of three seconds opened | 0.04 thousandths of a second | 0.38 |
| a film of two minutes opened | 5.9 | 5.0 |
| forty seconds of a camera's unpacked sound opened | 245 | 0.28 |
| a packet given (a film) | 0.3 to 0.45 millionths of a second | 5.9 to 6.6 |
| a packet given (unpacked sound, a sample each) | 0.13 | 5.2 |

A film is seventy packets a second, so a packet's five or six millionths aren't felt. A
camera's unpacked sound is 48,000 packets a second, a sample each, as the Rust gave them: that
is a quarter of one of a Pi 4's cores for the reading alone, where it was under a hundredth.
It should be handed over a chunk at a time; that changes what the players are given, so it's
left for when the players' side moves, and said here.

**Where the Rust crashed.** It read numbers out of a table without looking whether they were
there, so a film whose index was cut short, or whose counts were wrong, stopped the program
that opened it; and one count could make it ask for sixteen thousand million bytes. The Bravo
stops at the same places, and `told.rs` says "Damaged video file"; a count that asks for too
much is only a number until a sample is wanted. One limit is new: a film with more than twenty
million pictures (a week of film) isn't opened, since each picture is gone through once for
the key pictures' times.

**In the kernels** (the test machine, ARM and an emulated PC, a library of seven films and
three songs): Videos lists them with their pictures and lengths (one turned, a camera's MOV, an
older packing, B pictures), plays the two-minute one, goes forward in it by the keys to where
the picture's own clock says, and plays the others to their ends; Music plays an AAC song, goes
to the middle of it by the bar, and plays a lossless one. One film showed black at first: it
had been caught in its first instant, and played the same on the kernel as it was and as it is
when opened the same way. `mediatest`, `videotest`, `pdftest` and `edittest` build with the
program. Not tried on a real computer.

**Not moved yet:** MKV and WebM (595 lines of Rust), the sound files (Ogg, FLAC, MP3, AAC, WAV
and AIFF, CAF, AMR: 1,464), AVI (331) and the MPEG streams (772). Each is a file beside
`mp4.bravo` and a function for `told.rs` to ask; the Rust that asks and the check are done.

## MKV and WebM films read in Bravo (2026-12-26, evening)

The second kind of file in the films' and songs' program (`src/media/mkv.bravo`, 1,125 lines in
the standard form): Matroska's elements, its clusters of blocks with their frames laced
together three ways or not at all, blocks in groups, clusters and segments whose size isn't
known (a recording as it was made), the bytes taken off every frame's front put back, the Cues
for going to a time or, without them, the clusters gone along, and every packing by its codec's
name. `src/media/mkv.rs` is gone (595 lines); `told.rs` asks `mkv_opened` and nothing else of it
changed, which is what it was written for. (Pictures packed as a Windows header in the track
says are still the AVI reader's to name, in Rust, until that moves.)

**Held as MP4 was** (`bravotest media`, the same check, which tells the two kinds apart by a
file's first four bytes). The folder has 497 files of this family now: the films of it on this
computer, 42 that FFmpeg made (each picture and sound packing, WebM, sound alone, a recording
as it's made with no Cues and no sizes, clusters of every length), 85 that mkvmerge re-packed
from those (frames laced together and not, blocks in groups with their durations, no Cues and a
Cue for every packet, other scales of time, packed with zlib), and 359 written from nothing, an
element at a time, by a script: each way of lacing with its odd cases (one frame, a size too
big, a lace cut short), blocks in groups, sizes that aren't known at every level, numbers with
nothing in them and of twelve bytes, a child whose size is cut off wherever a child can be,
Cues out of order and twice and for the sound alone, ten thousand things before the tracks,
every codec's name the reader knows and near misses. 495 are the same both ways, 137,644
packets, read for read; the first 138 (FFmpeg's and mkvmerge's) were the same on the first run.
The other two the Rust stopped on (below). Every film of both kinds together: 1,481 the same,
9,533,321 packets; damaged once each by chance, 1,483 tried: 1,469 the same, and on the 14 the
Rust stopped on the Bravo said 13 were damaged and read one.

**Two things the files found.** A film that says it lasts exactly 2 to the 63rd thousandths of
a second (written to look at that edge) opened in the Rust and stopped the Bravo: `floor` won't
make the lowest whole number there is, so the top bit is put on by itself now. And a damaged
MP4 whose sample lies past the top of a whole number: the packets were the same, but the Rust
had asked the file for the place and `told.rs` hadn't; it asks now, so the two are the same
read for read again.

**Mistakes planted** in `mkv.bravo` by chance: 150 of the 696 places. 125 were caught at first;
the 25 misses showed what the files lacked (a number with nothing in it, a rate of exactly one,
frames of pictures laced together, a block that says it may be dropped, a cluster with no time
of its own), and the files for those were written. With them 135 are caught; the other 15
change nothing that can be seen (a starting value written over, a limit no real film comes
near, two ways round that give the same).

**What it costs** (Raspberry Pi 4): a film opened in 0.4 thousandths of a second (the Rust
0.02); one with a Cue for every packet of two minutes, 62 (2.7); a packet given in 26 to 83
millionths of a second (0.7 to 2.8). A packet costs more than an MP4's because a cluster's
packets wait in the film as it's kept between askings, and what's kept is looked through each
time it's handed back to Rust; at a film's hundred packets a second that's under a hundredth
of a core. Where the Rust stopped: its sums are looked at for going past what a number holds
in the kernel as it's built now, so a header of unknown size or a time scale of 2 to the 62nd
stopped the app; the Bravo says "Not a Matroska file" of the first and reads the second.

**In the kernel** (ARM, the test machine, a library of six such films and an MP4): Videos lists
them with their pictures and lengths, plays a two-minute MKV and goes forward in it to where
the picture's own clock says, plays a WebM and one with its sound laced to their ends, and an
MP4 after them; Music plays a Matroska song's neighbour as before. The Videos and Music program
carries 361 KB of the films' machine code now (177 before MKV). **Found on the way, and the
same before:** a film that doesn't say how long it lasts (a recording as it was made) shows
black in Videos, in the kernel as it was too; the reader gives its packets (the check holds
them), so it's the player's, and on the list. Not tried on an emulated PC this time (MP4 was,
that afternoon, by the same compiler), nor on a real computer.

**Not moved yet:** the sound files (Ogg, FLAC, MP3, AAC, WAV and AIFF, CAF, AMR: 1,464 lines of
Rust), AVI (331) and the MPEG streams (772).

## Pinch, a cook book written in Bravo, and the words on a PDF's pages (2026-12-26, night)

Asked for by Theos's owner on 26 December: an app for keeping recipes, "A pinch of me" (Pinch
on the desktop), with a button and a wizard for building a recipe with photos, films,
documents and sounds and its ingredients, steps and comments; a button and a wizard for taking
one from a web page (kept as a PDF, which is how a page gets onto a computer that never goes
online); a search (by voice too); and browsing from A to Z, by food type, and by what goes
well with what.

It's written in Bravo, as everything new is since 23 December: 5,499 lines of it in three files, and about 250 lines of Rust (four new words answered by whoever runs a Bravo program,
the app's name in the lists, and its icon).

### The app

`apps/bravo/pinch.bravo` (2,823 lines) is the window; `apps/bravo/recipes.bravo` (1,609) is
the book: its file, the search, the pairings, and a web page's lines sorted into a recipe.
Like Notes and Contacts, everything the app knows is one record, the functions take it and
give it back, and the window at the bottom draws what they say. It has five views (the book, a
recipe's page, the wizard, a file being chosen, a web page's lines being sorted).

A recipe's page is long and nothing on it is in a fixed place (lines are broken to fit, files
and pairings are as many as there are), yet a press has to find what's under it. So the page
is laid out once into a list of its things, each with its place (`page_bits`), and both the
drawing and the press go through that list: nothing can be drawn in one place and pressed in
another.

The book's file, "Pinch.txt", is among Theos's own files (which Files doesn't show and Backup
copies), and is the household's: asked on 27 December, one book whoever is using the computer,
and each person's own only where Settings says so. So it's in the list of files that can be a
person's own (`src/parts/people.bravo`), and what a name means is asked with the setting
(`people::own_file_of`): off, "Pinch.txt" for everyone; on, the first person keeps that one
and the others have "Pinch-2.txt" and so on. The setting is the computer's, not a person's
(`Settings::with_computer`), with a switch on Settings' People page; a setting is in eight
places, four of them the references the settings file's part and the Settings window's layout
are held to, which the switch went into as well (33,000 made-up windows the same again). A
recipe that's being written is always the person's own. Tried in the test machine with two
people: the second saw the first's recipe; with the switch on, an empty book of their own, and
the first's untouched. The file is words: each recipe under a line of its name after "== ", a
line each for what's known of it (`Type:`, `Serves:`, `Takes:`, `Photo:`, `Film:`, `Sound:`,
`Document:`, `Goes with:`, `Added:`), then `Ingredients:` (a line each, after "- "), `Steps:`
(numbered) and `Comments:`. It's read back to the same recipes it was written from (checked by
writing, reading and writing again). Photos and other files are kept by their names and stay
where they are in Theos storage: a film can't be copied into a program's folder (4 MB at the
most), and needn't be.

A recipe in the wizard is kept as it's written, a moment after each change and as the window
closes ("Pinch draft.txt", the book's own form with the name of the recipe being changed on
its first line), and the book offers it when the app is next opened: a long recipe typed in
isn't lost to a window closed by mistake or to the power going. Saving it or giving it up
empties the file. Nothing is kept of a wizard that nothing was written in, or of a recipe
opened to be changed and left as it was.

The search ranks: every typed word in the name; then in the food type, the ingredients or what
it goes with; then anywhere; then names, then ingredients, with words near the typed ones but
for a slip of the fingers (the kernel's `fuzzy` part, which Notes and Contacts use).

What goes well with what is three things. A table Theos carries, 38 lines by a word of the
dish's name ("curry", "pie", "salmon") and 11 by food type, of sides and drinks often served
with such a dish: written by hand, as Theos's other knowledge is. The recipes of the person's
own book that might go beside this one (`book_ideas`): those of the food types that go beside
its own, the ones the table names first. And what the person says: a press pairs two recipes,
each then says so of the other, and when one is renamed or deleted the others follow.

### The look

Asked for the same night, with a picture: an icon like it, to be easy to pick out; more colour
in the app; and wavy lines in its design, matching the icon in some way. The picture was a
stock drawing (a mixing bowl with a whisk in it and a cup pouring in), which is its maker's
and wasn't copied; the idea is anyone's, and Theos's own drawing of it is the icon now
(`src/icons.rs`: thirteen shapes). The cup has a handle, asked for an hour later so that it's
told for a cup at once: a ring, half hidden behind the cup. A square with a ring on it is
taken for a lock, as the first try showed, so the cup is wider at its mouth than at its base,
and its mouth's rim is marked.

In the app: the bar along the top is in the icon's colour, with three wavy lines along it and
a wave for its lower edge, and the same bowl, whisk and cup beside the app's name, drawn again
in Bravo (`draw_bowl`: the icon's shapes at any size, in white on the bar and in colour,
large, on a book with nothing in it yet). A wavy line is `wave`: straight pieces seven dots
long along a sine. Every food type has a colour and a paler one: a dot beside it down the
side, the type's name on its colour on each recipe's row, the wavy lines under a recipe's
headings and the rings to tick, the waves across a recipe that has no picture. What a picture
of the window costs with the waves in it wasn't timed; in the test machine nothing was felt.

And the Applications menu: with Pinch it has sixteen tiles, which five across left as three
rows and one tile by itself. It's four across when that fills every row
(`Desktop::menu_cols`).

### What a Bravo app couldn't do, and now can

Four words were added, the least that the app needed (`src/bravo/kit.rs`; answered in
`apps/docs/src/bravorun.rs`, 163 lines, over code that was there):

- `files_of(kind)`: the names of the files of a kind anywhere in Theos storage, the newest
  first. An app could list its own folder and nothing else, so there was nothing to choose a
  photo from.
- `open_file(name)`: a file opened in the app that opens such files, as a double click in
  Files does.
- `pdf_words(file)`: the words on a PDF's pages (below).
- `picture_filling(file, x, y, wide, tall)`: a picture made to fill a box, its middle kept.
  `picture` keeps each picture at up to 2,000 dots a side and stops the program at the 65th,
  which is right for a game's pictures and wrong for a list of photos. These are kept small
  instead, in two sizes (200 and 720 dots a side at the most, times the screen's scale), a
  camera's photo read at an eighth of its size (`image::decode_preview`, which Photos uses
  for its own), up to 400 of them, the ones drawn least lately making room.

Found by reading before it could happen: every name given to a `store` word is looked over as
a name to keep things under (60 letters at the most), and a name that fails stops the program.
A web page's PDF is named by the page's title, and "The Best Soft Chocolate Chip Cookies
Recipe - Pinch of Yum.pdf" has 62. The three words that reach past the program's folder take
the names files have, and aren't looked over that way.

A name that can't be a file's (one with a slash in it, in a book changed by hand) is a file
that isn't there, to these words: nothing written in the book can stop the app.

Pinch is the first of Theos's own Bravo apps that may read the person's files
(`right::FILES`): Notes, Contacts, the Calendar and the Clock reach only their own.

### The words on a PDF's pages

`src/pdf/pagewords.bravo` (1,067 lines), a file of the PDF reader's own program, which until
now could draw a page but not say what's written on it. It follows a page's drawing as far as
words go: the fonts, where words are put and how big (the drawing's measure and the words'
own), drawings kept apart and shown by name, pictures written into the drawing (passed over),
and stretches that say what their letters are to be read as (a "fi" drawn as one shape). A
font says which letters its codes are in a table of its own (nearly every font a web browser
puts in a PDF has one), or by letters' names; one that says neither has a one-byte code taken
as the letter it most often is, and a two-byte code left out.

Each run of words comes with where it starts and ends; runs side by side are joined into a
line, with a space where there's room for one. What `pdf_words` gives is those lines with the
size of their letters and where each starts and ends across the page, which is what lets a
program tell a heading from what's under it, and a line broken to fit from one that ends.

Three things real pages showed, each wrong the first time:

1. **Letters shown one at a time.** A page from BBC Good Food had 1,719 runs for 336 words:
   every letter placed by itself. Joining by place makes words of them. (`pdftotext -raw`
   runs such words together: "topitwith170gstrawberryjamandsandwichthesecondspongeontop".)
2. **A heading drawn after what's under it.** On that page "Ingredients" was drawn after its
   list (a heading that stays put as the page is scrolled), so in the order shown the list
   had no heading. First rule tried: put a line back above the lines that stand under it and
   are in its way across the page. The heading was in the middle of the page and the short
   lines of the list at its left: none was in its way. Second: on a page where few lines
   have another beside them, take the lines from the top down. Eight of that page's sixty
   did (the browser's own line at the top, a row of four things about the recipe), which was
   over the mark set. What's in now: a page is in columns if five lines or more start at one
   place and five or more that start well to the left stand beside them and end before it; a
   page that isn't is read from the top down; one that is keeps the order shown (nearly
   always a column at a time), with the first rule for a line shown late.
3. **What the browser prints at a page's top and bottom** (the date, the title, the address,
   "3/14") comes in the middle of a list that goes over a page. Lines that are the same but
   for their figures on two pages or more, at a page's start or end, are left out by whoever
   sorts the lines.

Held to poppler's `pdftotext` on the 27 PDFs here (7 that were on this Pi, 20 web pages
printed by Chromium): of 33,759 words it reads, 33,718 are read by this too; the 41 others are
4 in a document made by LaTeX and 37 on the page above, which are the words `pdftotext` ran
together. And 14 made-up pages (`bravotest pdf words`: each way words are shown, each way a
font says its letters, the order lines are read in), whose answers were worked out by hand
first, came out as worked out on the first run.

What it costs, on this Pi: 13 to 300 thousandths of a second for most of the files; 1.3 to 2.1
seconds for the longest (27 and 45 pages), where the cost is following the drawing a letter at
a time, 76 millionths of a second a run. Nothing was done about that: a recipe is taken once.
The PDF reader's program is 368 KB bigger as machine code for it (ARM: 838 to 1,206 KB).

### A web page's lines sorted into a recipe

`sorted_page` in `recipes.bravo` takes its best guess, and the app then shows every line with
what it was taken for, to be put right with a brush (Ingredient, Step, Comment, Leave out) by
a press or a drag. The guess doesn't have to be right for the import to be worth having; it
has to save most of the work.

The rules, each from a real page:

- The recipe is at the last "Ingredients" heading that has a steps heading after it
  (Instructions, Directions, Method, Preparation, and the same in German, French, Spanish
  and Italian). Pages have the same headings higher up: in a list of what's on the page, and
  over a talk about the ingredients.
- A heading of ingredients or steps in smaller letters than the recipe's own headings is a
  heading inside the steps ("Prep ingredients:"), and doesn't end them. A line as big as the
  headings that isn't one of them ends the recipe.
- Left out: buttons' words ("Print", "Jump to recipe", "Cook mode"), web addresses, who
  wrote it, a page's number, the lines printed on every page.
- Lines broken to fit are made one again: a line runs on into the next if the next one's
  first word wouldn't have fitted before the edge the other lines reach.
- Steps' numbers are taken off: "1. ", "Step 2: ", and a bare "3 " where it's the next in
  turn. Where steps are numbered, a line among them that isn't numbered and doesn't run on
  from the line before is something the page put in between, and is left out.
- How much, on a line of its own, joins what it's of on the next ("200g", "caster sugar");
  what's said of an ingredient in smaller letters under it joins it after a comma ("4 eggs,
  beaten").
- The name is the line in the biggest letters before the ingredients that shares most words
  with the file's title; the food type is guessed from the name.

Measured on 8 real pages (BBC Good Food, BBC Food, King Arthur Baking, Love and Lemons,
Natasha's Kitchen, Once Upon a Chef, Pinch of Yum, RecipeTin Eats) against what each page says
of its own recipe for search engines (JSON-LD): the name right on 8; 85 of 88 ingredients
found as lines of their own, with 15 lines taken for ingredients that the pages' own lists
don't have (headings such as "For the filling", and notes); 51 of 58 steps as lines of their
own, with 6 others.

How the pages were got matters to what that says. Chromium on this Pi hangs on anything from
the network, so each page was fetched with curl, its style sheets put inside it, everything
else that would be loaded taken out, and the file printed to PDF by Chromium from the disk:
the sites' own words, headings and layout, without pictures and without anything a site only
draws with scripts. Twelve of the twenty sites asked refused or gave an error page. A PDF
printed by a person from their own browser hasn't been tried.

### Tried

- `tools/bravotest`: the app goes through a script of 230 lines, presses and keys
  (`tests/apps/pinch.in`: a recipe typed in with a photo and a document, its page, a second
  recipe, a letter, a food type, a search with a slip and without, two recipes paired, an
  import with the brushes, delete and bring back, two renames, opened again, a recipe begun
  and the window closed, one given up, and the wizard opened and nothing written), the same
  with machine code as without, nothing left held. A second script opens a cook book written
  by hand (a food type that isn't one, a photo that isn't there, a recipe with no name,
  lines that say nothing): the app takes what it can and stops at nothing. The language's checks: 1,033, none failed; the whole suite, 1,363.
- The test machine, as a 64-bit ARM computer: the book, the wizard's six pages, the chooser
  with nine photos (one broken, one not a picture: a grey box and an empty one, no stop), a
  recipe with two photos, a film, a sound and a document, its page, an ingredient ticked, a
  search with a slip ("rise" finds Coconut rice), and an import of King Arthur's page from
  its PDF (521 lines, the recipe's twelve ingredients and nine steps taken rightly, two
  lines of a box between the steps taken for steps, which the rule above was then written
  for).
- The test machine as a PC (without KVM, so slowly; the app is made ready in 4.5 seconds
  there where the ARM one, with KVM, takes 0.23): the book, and a recipe taken from the
  made-up page's PDF, from the chooser through the brushes' page and the wizard to its own
  page, the words the same as on ARM.
- A recipe kept as it's written, on the ARM test machine: a name and two ingredients typed,
  the machine ended under it six seconds later; started again, the book offered "Lemon
  cake", and the wizard had the name and both ingredients.
- Not tried on a real computer. Reading aloud wasn't listened to. A film's or a sound's
  opening from the page was tried by script only.

For the test machine at 1024 by 768 the window's inside starts at (32, 40): New recipe (782,
72), Import (912, 72), Next (724, 662), Save recipe (867, 662), a recipe's first row (432,
170).

### Not done

- **Finding a recipe by saying it.** Theos doesn't listen yet (listening is one of the two
  uses of a small network that are in view: STATUS.md). The search is typed.
- A recipe's photo taken out of the web page's PDF; PDFs and photos chosen straight from a
  stick (Files copies them into Theos storage first); printing a recipe; the Applications
  menu's search finding recipes.
- A page of columns shown out of their order isn't put right (Food Network's: the
  ingredients are drawn after the directions, and all of it is taken for steps; the brush
  puts it right).
- A font with two-byte codes and no table of letters shows nothing (none met). Letters above
  127 in a font that names no set are taken as Windows' (an old Mac's would be wrong).
- 80 pages of a file are read, and a file up to 96 MB.

Tools kept outside the repository (`~/.cache/theos-test/tools`): `fetchrecipes.py` (the
pages), `pinchguess.py` (what Pinch would make of a PDF, or every line with its mark),
`pinchscore.py` (held to the pages' own data), `pdfwordscmp.py` (held to `pdftotext`),
`pinchlib.sh` (a Theos storage to try it with). In it: `bravotest app FILE.bravo SCRIPT.in`
(an app run as a script says), `bravotest pdf-words FILE` (`PDF_WORDS_PLAIN=1` the words only,
`PDF_WORDS_RUNS=1` the runs before they're lines), `bravotest pdf words` (the made-up pages).



## Dictation: a small network that listens, written in Bravo on the maths core's sums (2026-12-27)

Asked for by Theos's owner on 26 and 27 December: "speech to text in the most efficient but
accurate method, possibly using a small model or net". Pinch had been asked for with "a
searching capability with voice dictation", and its search line had been left room for a
button.

What's there now: a microphone on the taskbar; click it, and what's said is typed where the
keys go, in any app. The listening is a network of 9.8 million numbers that Theos runs
itself, on the processor's cores, offline. This is the second network Theos carries (the
natural voice is the first), under the rule of 23 December: a network only where a small one
working offline beats anything written by hand, which hearing speech is the plainest case of.

### Which network, and why

A network of NVIDIA NeMo's **Citrinet** family, the smallest that's published
(`stt_en_citrinet_256_ls`: 256 rows wide, taught on LibriSpeech, a thousand hours of books
read aloud; its makers' own figure is 3.78 words wrong in a hundred on LibriSpeech's clean
test recordings). Why this one:

- **It's made of two sums and nothing else.** Every layer is either taps along each row (a
  convolution over time, each row by itself) or a table of weights across the rows (the same
  for every moment). No attention, nothing that remembers from one moment to the next, no
  second network to turn sounds into words. So what Theos has to be able to do quickly is
  two loops, and the rest is saying which loop runs on which numbers, which is Bravo's.
- **It's small for what it does**: 270 million multiply-and-adds for a second of speech, and
  an answer every 80 thousandths of a second (it thins time eight times over before most of
  its work).
- **Its licence lets Theos carry it**: Creative Commons Attribution 4.0. The file says whose
  it is on its second line, and the stick's CREDITS.txt says so with what was changed.

What was looked at and not taken: the same network taught on seven thousand hours of more
kinds of speech is in NVIDIA's catalogue under the catalogue's own terms of use, not an open
licence, so it wasn't downloaded (a person may fetch it for their own computer: the tool
below would make a file of it, once it's taught the catalogue's way of writing word pieces).
Networks that listen with attention (Whisper, Moonshine; both under the MIT licence) hear
more kinds of speech and write their own commas, and need a second kind of layer and a
second network that writes the words one at a time: the next thing to try, not the first.

### The file Theos listens with

`tools/listentest/make-listening.py` makes it from the network as its makers publish it (a
`.nemo` file, unpacked): `english.listen`, 19.5 MB. A first line says what it is and how
long its head is; the head is plain lines (whose network it is, how sound is cut up, a line
for each of the 23 blocks, the 256 pieces of words); then the numbers, two bytes each, in
the order the part takes them. Each layer's normalising (four numbers a row, applied after
the table) is worked into the table and a bias when the file is made, which is the same sum
done once instead of at every moment. Two bytes a number changes what's heard in none of
the 200 recordings tried.

The checkpoint is read without PyTorch (`ckpt.py`: numpy only). A checkpoint is a pickle,
which can ask for any code to be run; the reader hands out the four things a table of
weights needs and refuses everything else.

`tools/get-listening.sh` fetches the network and makes the file, once, beside the voice
(`~/.cache/theos-voices`), and `tools/make-usb.sh` puts it in an image's voices folder.
(Since that afternoon there are three files: this one and Moonshine in two sizes, below;
an image carries all three unless it's made with `THEOS_LISTEN=tiny`, which leaves the
bigger Moonshine and its credit out.)

### The sums, and the words for them

`src/math/nn.rs` (the maths core, Rust): `across` (every column through a table of weights)
and `along` (every row with taps of its own), and the small things between: nothing below
nought, two sheets added, a logarithm, each row brought level, each row's mean, a squash to
between nought and one, each row times a number, which row is biggest; and `spectra`, a
sound's power at each pitch every hundredth of a second, which is where listening starts.
Numbers are kept in sheets: so many rows, all as long as each other, four bytes a number.

`across` is nine tenths of the work. It takes the columns thirty-two at a time: those
columns of every row are copied side by side (32 KB for 256 rows, which stays in the
processor's nearest cache), and each row of the table then runs down them with its eight
sums of four held in registers. The blocks of columns are shared out over the cores.

These are Rust because Bravo's machine code works a number at a time. The ear's filter
(below) is this kind of loop written in Bravo, and takes 18 thousand-millionths of a second
for each multiply-and-add, where `across` takes less than half of one: forty times. That
closes when Bravo has the processor's wide registers (planned: STATUS.md, Speed). They're reached from Bravo by a new sub-language, `nets`
(fourteen words), so that everything about *this* network (how many blocks, what each is
made of, which numbers of the file are which) is in the part, and another network of the
kind needs no Rust.

Held to the same sums done one number at a time, on sheets made up at random: 730 of them,
with the rows, strides and sizes that don't divide evenly.

### The part: `src/parts/listen.bravo`

275 lines. `net_of(file)` reads a file into a `Net` (its head's lines, then each block's
tables as sheets), refusing a file whose head doesn't add up or that ends before its numbers
do. `likeliest(net, sound)` is the network: the sound's spectra, through the 80 mel filters
(a table across, like any other), the logarithm, each row levelled; then the blocks, each
its rounds of taps-along and table-across with a ramp between, its rows weighed by what all
of them hold (the mean of each row through two small tables), and what came into the block
added on through a table of its own; then the last table, and for every column the row
that's biggest. `words_of` makes words of those rows: a piece said several times running is
said once, "nothing" parts two sayings of the same, a piece marked as going on is joined to
the one before.

It hears what the network's own software hears. A plain rendering of the same network in
numpy (not in the project: 160 lines, on the weights as published, four bytes a number and
the normalising not worked in) was run on the same 200 recordings: every one came out with
the same words.

### The ear and the typing: `src/parts/dictation.bravo`

381 lines, a part of its own because the listening part is busy on another core for as long
as a saying takes, and this one is asked a hundred times a second meanwhile.

**The sound.** The sound card gives 48,000 samples a second, left and right; the network
wants 16,000 of one. Left and right are added, a filter of 63 taps takes away what's above
a voice (a windowed sinc: whole up to 5,500 a second, 32 decibels down at 8,000, over 60
beyond 8,500), and every third sample is kept. The filter's slope doesn't matter to the
network, which levels each pitch's row over the whole saying; what's folded back from above
8,000 would.

**Where something is said.** The sound is measured fifty times a second. The room's own
loudness is the quietest measure of the last second and a half: speech dips to it between
words, a fan that starts is known a second and a half later, and nothing has to be guessed
at the start. A measure is loud at six times the room's power. Three loud measures running
begin a saying, with the third of a second before them (a word's first sound is seldom
loud); four fifths of a second without a loud one end it, and a fifth of a second of that
quiet is kept. A saying with less than a sixth of a second of loud in it is a knock, and is
dropped. One that goes on is cut at the next short pause after twelve seconds, or at twenty
wherever it is.

**What's typed.** The words as heard, a space between them; a capital for "I" and where a
sentence begins; and the marks that are said by name, as the marks. The network was taught
on books, where nobody says "comma": it hears "ful stop" and "questioned mark" often enough
that those two are taken for the marks as well, and "comma" it mishears in too many ways to
mend ("comer", "command"), so a comma is sometimes words.

**A lesson in the ear's speed.** The first ear took a tenth of a second for each second of
sound. Not the filter: reading the samples. `signed(bytes, place, 2)` costs 640
thousand-millionths of a second a time, where `unsigned` costs 20, because the compiler
makes machine code of its own for `unsigned` and still asks Rust for `signed`. The ear now
reads each sample with `unsigned` and brings it down itself, and takes 0.04 s for a second
of sound (a Pi 4, one core), most of it the filter's million multiply-and-adds a second, a
number at a time. `signed` wants the same treatment in the compiler (STATUS.md).

Checks (`bravotest listen`): sounds made up of bursts of tone in a quiet room, with a click,
a knock, a steady hum and twenty-five seconds without a pause, come out as the sayings that
are in them; each saying is, sample for sample, a stretch of what the filter's formula gives
(worked out apart, in Rust); the sound in pieces of 1 to 48,000 frames makes no difference;
and twelve recordings one after another, made 48,000 a second and stereo as a microphone
would give them, come out as twelve sayings with 7 of 284 words wrong.

### The kernel's side

`src/listen.rs`, 520 lines of Rust: what has to be the kernel's own. The listening file is
looked for ten seconds after start (Theos storage's Voices folder, then the stick's), and
read only when dictation is first switched on, 4 MB a turn of the main loop, then gone
through on another core (a sixth of a second); what's said meanwhile waits. While dictation
is on, each turn of the main loop hands the microphone's sound to the dictation part; a
saying that ends goes to the listening part on another core (the desktop never waits for
it); what it heard is typed a few letters a tick, as keys pressed, each marked to type what
an American keyboard has there whatever layout is in use (the on-screen keyboard's way).
An app that starts recording has the microphone, and dictation gives way; sleep stops it.

The taskbar's microphone shows where there's a listening file and a second core. For apps:
one more thing `call::SPEAK` does, and four words in Bravo's `sound` (`can_dictate`,
`dictate`, `stop_dictating`, `dictating`). What's said arrives as typing, so no app needs
anything more; Pinch's search line has a microphone that switches it on and off, starts the
line afresh for each saying, and stops listening when the book's list is left.

Pinch's search also learned to find a name that was heard roughly: after its other ranks,
recipes whose name is, with the spaces out, within two slips in every five letters of the
whole line. "shokate chip cuckies" (what the network made of a computer's voice saying it)
is six slips from "chocolate chip cookies" and further from everything else.

**Boot option `hear=NAME`**: a sound in a Voices folder (48,000 a second, stereo, two bytes
a sample, nothing before them) heard in place of the microphone, at the pace it would come,
as soon as there's a listening file. An emulator's microphone hears nothing; this is how
dictation is tried there, from the sound card's side of the ear to the keys.

### What was measured

On the Raspberry Pi 4 this is developed on.

| | |
|---|---|
| 200 recordings of LibriSpeech's clean test set (25 minutes, people it was never taught on) | 160 of 3,993 words wrong: 4.0 in a hundred |
| The same, by how long the saying is | under 3 s: 7.8; 3 to 6 s: 4.9; 6 to 12 s: 3.3; over 12 s: 3.6 |
| Heard otherwise than the network's plain rendering in numpy | 0 of 200 |
| 12 of them as a microphone would give them, through the ear | 12 sayings, 7 of 284 words wrong |
| 40 standard test sentences in a computer's voice (the natural voice's own test) | 25 of 313 words wrong: 8.0 (the recogniser that test was made with: 9.3) |
| Work for a second of speech, as a program on the Pi's four cores | 0.09 s |
| The ear, for a second of sound | 0.04 s of one core |
| In Theos's ARM kernel, in the test machine on the same Pi, three cores helping the one that listens | 2.5 s of sound heard in 0.24 s, 3.2 s in 0.27 s, 4.2 s in 0.37 s |
| The same with one core listening and none helping | 0.41 s, 0.61 s, 0.73 s |
| Of the 0.37 s: tables across, taps along, spectra, all the other sums | 0.27, 0.05, 0.01, 0.04 s |
| Going through the file once (19.5 MB into a network) | 0.18 s |

What it's poor at: names and food words, which books seldom say; short sayings; and a
computer's voice saying only a few words ("apple pie" came out "a will pa"). It has not
been tried with a person at a real microphone: every figure here is from recordings.

### The ARM kernel reads four numbers in pieces

The first run in Theos took five times as long as the same Rust did as a program on the same
Pi: 1.8 s for 4.2 s of sound with three cores helping, 4.0 s with one. So the log now says
after each saying how long each kind of sum took (`kit::nets_spent`), and it was all in
`across`: 3.6 of the 4.0 seconds.

The machine code showed why. Theos's ARM kernel is built for Rust's bare-metal ARM target,
which has a rule the PC's doesn't: nothing is read across a boundary (`strict-align`),
because on ARM such a read can fault where memory isn't mapped the ordinary way. The maths
core's `f4::load` reads four numbers from wherever they lie in a row, which the compiler
can't know to be a boundary of sixteen bytes; so, under that rule, it made each such read
out of sixteen reads of one byte, shifts, a store and a read back: some forty instructions
where one would do, in the innermost loop.

The fix here is in the sums themselves: what the innermost loops read is first copied into
fours that *are* on boundaries of sixteen (`f4::Kept4`, read by `f4::load_kept`), which
`across` did anyway to keep its block of columns near, and `along` now does by keeping each
row four ways, each begun one number further on, so that wherever a tap reads from there's a
four that starts there. The same words came out of all 40 recordings of the check, the 730
sums still agree with the plain ones, and the kernel went from 4.0 s to 0.73 s on one core
and from 1.8 s to 0.37 s with three helping: as quick as the program. As a program (where
reads across boundaries were always one instruction) it costs nothing that can be measured:
0.089 s for a second of speech against 0.084.

This is wider than listening. Everything in the ARM kernel that reads through `f4::load`
pays the same, and so does anything else that reads a vector register's worth from a place
it can't show to be a boundary: the 3D core's filters, the photo and sound tools, and very
likely the natural voice's convolutions (a layer of the voice took 69 ms in Theos and 32 ms
as a program, which STATUS.md has carried as unexplained; that hasn't been looked at there
yet). The PC's kernel doesn't: its processors read from anywhere in one instruction, and its
target has no such rule. Putting it right for all of them at once means telling the compiler
that Theos's ARM kernel may read across boundaries (it may: Theos runs with the processor's
alignment check off, and maps ordinary memory the ordinary way), which is a change to how
the whole ARM kernel and its apps are built, and wants its own careful round and a real Pi:
memory that belongs to devices does fault on such reads, and every place that reads it would
have to be looked at. It's in STATUS.md, under Speed.

### A mistake of mine worth keeping

For an hour the ear looked as if it lost the first word of a saying ("o bertie" for "hello
bertie"). It didn't. The test sound had been joined from its pieces by a tool that, given a
piece of silence first, quietly made everything after it eight bits deep. A test sound has
to be looked at (its loudness, measure by measure, against where it came from) before what
hears it is doubted.

### What's not done

- Tried with real voices at a real microphone, on a PC and on a Pi.
- Words held to a dictionary while they're heard, so that what's typed is always words
  (the voice's dictionary of 124,099 is there to use); a network that has heard more than
  books; other languages.
- A line in Settings saying what Theos listens with, and a switch.
- The ear's filter and the network's sums in Bravo, when Bravo has wide registers.
- `signed` as quick as `unsigned` in Bravo's machine code.

## PDF colour functions in Bravo (2026-12-27, later)

Asked for on 27 December, after the listening: the PDF reader's colour functions. A PDF
works some colours out rather than naming them: a tint's colour from its strength, the
colours along a gradient from how far along. The standard has four kinds of function for it
(a table of samples; an exponential; several stitched end to end; a small program in
PostScript's words) and files use all four. `src/pdf/func.rs` was 333 lines of Rust; it's
now `src/pdf/func.bravo`, 809 lines in the standard form, in the PDF reader's program, and
`func.rs` is 28 lines that keep a function as the program made it and ask for its value.
The drawing itself (`render.rs`) is still Rust and wasn't touched: it asks as it did.

### The same bits

The drawing works in numbers of 32 bits, and a colour function's answer goes straight into
a colour, so the Bravo has to give the bits the Rust gave. Bravo's numbers are 64 bits.
Two things make that exact:

- **Sums.** Adding, taking away, multiplying, dividing and the square root, done in 64 bits
  and then rounded to 32, give the 32-bit answer (the 64-bit one is near enough to the true
  one that rounding twice can't land elsewhere). So every sum in `func.bravo` is rounded
  where the Rust's was a 32-bit sum, in the same order: `rounded32(c0 + rounded32(t *
  rounded32(c1 - c0)))`.
- **What isn't a sum.** A power, a sine, a logarithm rounded twice can land elsewhere. Six
  new words of `maths` hand those to the maths core's own 32-bit functions, the ones the
  Rust called: `sin32`, `cos32`, `ln32`, `log10_32`, `power32`, `atan2_32`. And `single(n)`
  (`machine`) rounds a number to 32 bits in one go. That's the new Rust in this piece: some
  twenty lines.

Small things had to be matched as they are: degrees to radians is a multiplication by a
32-bit constant that is itself a 32-bit division; a whole number is made of a number
towards nought, with the largest and smallest there are for one beyond them and nought for
what isn't a number; `roll` turns the pile's top the way Rust's `rotate_right` does.

### What it's held to

The old Rust is in the test tool word for word (`reference/pdf/func.rs`), and `bravotest
pdf functions` asks both the same things:

- **Functions made up**, eight a file: every kind, with limits missing, the wrong way round
  and out of range; tables of one and two directions with samples of every size, too few
  bytes and too many; calculated functions of every word, braces inside braces, words that
  aren't words; functions inside functions. Each asked for its value on twelve sets of
  numbers. In 6,000 rounds: 48,004 functions, 499,474 answers, every one the same bits.
- **Forty programs written to go at each word's edges**, on numbers that fill all of 32
  bits (where a sum that wasn't rounded at once shows).
- **The functions in the PDFs here**: only five, in three files. Those files' ten pages
  were drawn before and after: the pictures are the same byte for byte.
- **Thirty mistakes planted** in `func.bravo` one at a time (a sign, a limit, a rounding
  left out, two words swapped): the check caught 27 at first. The three it missed (a shift
  by 31 places, a product not rounded before it was added to, the pile's limit) are what
  the forty programs were then written for; it catches all thirty now.

### Where the Rust stopped, and what's different on purpose

The Rust stopped the program (a panic, which in the app is a fault) on 11 in a hundred of
the made-up functions. The Bravo stops on none:

1. **Limits the wrong way round** (`/Domain [1 0]`): Rust's `clamp` refuses them. Now what's
   given is left as it is.
2. **The smallest whole number divided by minus one**, in a calculated function's `idiv`
   and `mod`. Now it goes round, as the processor's own division would.
3. **Samples of 12, 24 and 32 bits** were read as 8 bits from the wrong place. They're read
   as the standard says now (held to answers worked out by hand), and a size there's no
   such thing as makes no function instead of colours from nowhere.
4. **Functions inside each other without end**, and braces likewise, used up the Rust's
   stack. Sixteen deep and a hundred deep are the limits now.
5. A table that says it has more than a million samples one way has a million.

### How long it takes

A value takes 6 millionths of a second for an exponential function, 13 for a calculated
one and 22 for a table, where the Rust took 0.17, 0.44 and 0.47: thirty to forty-five times
as long. A gradient is 256 values, so a millisecond and a half; a page's worth of tints,
about the same. Nearly all of it is one thing: each of a sub-language's words that isn't
the compiler's own code (`single`, `power32`, `rounded_down`) costs about half a millionth
of a second to reach from machine code, because it's found by its name, as text, every
time, and an exponential function's value is ten of them. `single` in place of
`float_at(float_bytes(x), 1)` (two words and a list of four bytes made for each rounding)
took the three from 10, 18 and 40 millionths to what they are. Reaching a word by its
number, and making the commonest the compiler's own, is in STATUS.md (Speed, 8), with
`signed`, which is the same thing.

### What's left of the PDF reader in Rust

The drawing (`render.rs`, 1,704 lines), the fonts (`fonts.rs`, `type1.rs`, `ttf.rs`: 1,279)
and new PDFs written (`write.rs`, 333). Type 1 fonts are next, then the others, the drawing
last.

## Films' files in Bravo: AVI (2026-12-27, last)

The third kind of film file to move into the films' program (`src/media/media.bravo`), after
MP4 and MKV on the 26th: AVI, what older cameras made and what Xvid and DivX films came in.
`src/media/avi.rs` was 331 lines of Rust; it's `avi.bravo` now (564 lines), and nothing of
the AVI reader is Rust any more.

### What an AVI is, and what's read of it

Chunks inside lists: four letters, a length, that many bytes. The head list says what
streams there are, each with a Windows header for its pictures or its sound. The chunks of
pictures and sound lie in `movi` lists, named by their stream's number. Where each chunk is
has three ways of being told, and files in the wild use all three: OpenDML's index (a list
of lists, in files over two thousand million bytes and from newer programs), the old `idx1`
(which counts places either from the file's start or from the `movi` list's, and doesn't
say which: the first line gives it away), and no index at all, where the chunks are walked.
From that the program makes, for each stream, a row of three numbers a chunk (where, how
many bytes and whether a picture can be made from it alone, when it's shown), and the rest
is looking things up in the rows: the next packet, the key picture at a time or before.

A film's pictures by their Windows header (which four letters mean which packing: 62 names)
moved too, into `film.bravo`, since an MKV made from an AVI carries the same header: that
was the one thing MKV still asked Rust (`told.rs` knew a packing "100", meaning "ask the
AVI reader"). It's gone.

### Held to the Rust

`bravotest media` reads every file both ways and writes down everything each says of it:
what the pictures and sound are, every packet's time and bytes, going to fifty times and
what follows, and every read of the file, in order. The two texts have to be the same.

FFmpeg makes 36 AVIs here every way it packs one (`makeavis.sh`). But FFmpeg leaves
OpenDML's index out of small files, and never writes a file with no index or a header cut
short, so `craftavis.py` writes 451 more, chunk by chunk: OpenDML's index written from
idx1 (one list, two, nine; its kinds, lengths and counts wrong), idx1 counted either way,
with no key pictures, with a ragged end, no index at all with empty chunks and lists inside
the chunks, a second RIFF after the first, every one of the 62 names and five that aren't
letters, the pictures' header cut at every length, twenty kinds of sound header, stream
heads with rates and scales of nought and of four thousand million, sizes that lie, files
cut at forty places, and ninety with bytes of the head or the index changed at random.

The first 466 came out the same on the first run, read for read. With the 21 written after
the planted mistakes (below): 487 files, 88,639 packets, every one's time and bytes, the
same; and each damaged once more by chance, the same again.

**Where the Rust stopped**, on 9 of them, and the Bravo reads the film. A pictures' header
of 20 to 39 bytes (6 files) made it ask for a number between 40 and something smaller,
which Rust refuses: such a header is taken to have no settings after it now. And three
where a sum went past what 64 bits hold (a time's scale of four thousand million; an
index whose places start at the largest number there is), which Theos's Rust checks for
and stops at: the Bravo's sums go round there (`mul64`, `add64`), and the film is read
with times or places that mean nothing, which is no worse than not at all.

**One thing matched step for step.** Rust's lists find "how many chunks are at or before
this time" by halving, which gives an answer even where the times aren't in order. The
Bravo halves the same way, so that a file with its times out of order is gone about the
same, to the packet.

**Mistakes planted**: a hundred in `avi.bravo`, of the kinds the films' script plants (a
number one more, plus for minus, `<` for `<=`, a `not` left out...), at places picked by
chance. The check caught 91. Five of the nine it missed showed what the files hadn't
tried, and 21 files were written for them (times that go round, a stream's list ending in
a chunk that's only a head, a stream head of exactly 48 bytes, an index that says it has
fewer lines than it has, a second RIFF that ends in a scrap of an idx1); four of those five
are caught now, and the fifth is in sums the Rust stops at, so there's nothing to hold it
to. The other four can't matter (a limit of 99,999 chunks for 100,000; "none" written as
-2 for -1; what the sound is called when there isn't any; an index of no lines).

**In Theos**: three AVIs in the test machine's Videos (an Xvid film with MP3 sound as FFmpeg
packs it, one found by OpenDML's index, a Motion JPEG one with PCM sound and no index at
all) get their pictures on the first page and open, on the ARM kernel; the films' program is
426 KB of machine code there with AVI in it.

### What's left of the films' files in Rust

The sound files (Ogg, FLAC, MP3, AAC, WAV and AIFF, CAF, AMR: 1,464 lines) and the MPEG
streams (772); then the decoders, which are another matter.

## Listening with a network that has heard more kinds of speech: Moonshine, in Bravo (2026-12-27, afternoon)

Asked for on the morning of the 27th, hours after dictation's first version: "a different
network that has heard more kinds of speech, but stick with the open-source options to not
mess up the licence". The first network (NVIDIA's Citrinet-256) was taught on a thousand
hours of books read aloud, and it showed: names, food words and anything books seldom say
came out as it sounded ("shokate chip cuckies"). Its bigger sibling, taught on seven thousand
hours, is in NVIDIA's catalogue under terms of use, not an open licence, and stays out.

### Which network, and its licence

**Moonshine**, by Useful Sensors (Moonshine AI), taught on some two hundred thousand hours of
speech of many kinds. Its makers' licence file says in so many words that the English Tiny
and Base models are under the MIT licence (their models for some other languages are under a
non-commercial one, and aren't used). The MIT notice travels with each file Theos makes of
it, in the voices folder's CREDITS.txt. Whisper's small forms (MIT too) were the other open
choice; they listen to thirty seconds whatever was said, which is several times the sums
for a short saying, where Moonshine's sums grow with what was said.

It comes in two sizes that Theos can carry: **tiny** (27.1 million numbers, a 54 MB file)
and **base** (61.5 million, 123 MB). Both were made into files and measured; which one a
computer listens with is decided on the computer (below).

### What kind of network it is

Unlike the first, which says for each moment the likeliest piece of a word, this one takes
the whole sound in and then writes: a piece at a time, each from the pieces before it and
all of the sound, capitals and marks included, until it writes "done".

- **Taking the sound in.** The samples themselves go through three tables, each over a
  stretch of what's before it: 127 samples at a time, every 64th; 7 at a time, every 3rd; 3
  at a time, every 2nd. About 42 columns of 288 numbers (416 in base) come out for a second
  of sound. Then six layers (eight) in which every column attends to all the others.
- **Attention**, the one new kind of sum: from every column three things are made by three
  tables: what it asks, what it's known by, and what it answers with. A column's question
  is matched against what every column is known by (a sum of products), the matches are made
  shares of one, and it gets that much of each column's answer. The numbers are in eight
  groups ("heads") that do this each by themselves. So that near and far can be told apart,
  where a column stands is turned into its numbers first: pairs of them are turned through
  an angle that grows with the column's place.
- **Writing.** Starting from a mark that says "begin", six layers (eight): the pieces
  written so far attend to each other, then to the sound taken in, and a last table (one row
  for each of 32,768 pieces) says which piece is likeliest next. No more pieces are written
  than six and a half for each second of sound, the makers' limit against going round in
  circles.

### In Bravo, on the maths core

`src/parts/listen_writer.bravo`, 534 lines, part of the listening part: the file read (its
head, the table of word pieces, the numbers by layer), the sound taken in, the pieces
written, and words made of the pieces. `listen.bravo` gained the **listener**: what Theos
listens with, a network of the first kind, one of the second, or both.

The sums are the maths core's, as before, through Bravo's `nets` words. Twelve are new, each
a sum that any network of this family is made of, none knowing of Moonshine: `sound_row`,
`unfolded` (stretches of every row laid side by side, so that a table across them is a
convolution of any shape), `bent`, `eased`, `swished` and `multiplied` (the curves between
layers), `evened`, `column_levelled` and `row_shifted` (numbers brought level), `turned`
(places turned into numbers), `attended`, and `with_column`. They're Rust, in
`src/math/nn.rs`: 690 lines where there were 271, the one place new Rust is still written
(decided 23 December: the maths core's sums, said plainly). They're held to the same sums
done a number at a time, on sheets made up at random: 1,758 of them now (`bravotest
listen`).

The file (`tools/listentest/make-listening.py`, which tells the two kinds of network apart
by what's in the folder it's given): a first line "theos listening 2 N", the head's lines,
the table of word pieces (a length and the bytes of each), and the numbers two bytes each
in the order the part takes them. Rounding the numbers to two bytes changes nothing that
was measured: the same 105 of 2,111 words wrong with them as with the makers' four.

### Held to the network worked out plainly

`tools/listentest/ref2.py` is Moonshine in numpy, written from its makers' description and
checked against their own program on two recordings (the same words; theirs is a newer copy
of the network, whose numbers differ a little). The part writes, letter for letter, capital
for capital and mark for mark, what that writes: **40 of 40 recordings** (`bravotest
listen`; the numpy with the file's two-byte numbers). The first network's plain form is
beside it now (`ref.py`).

### It writes words for sounds that have none

Given noise, a tone, knocks or a tune, Moonshine writes "You", or "Thank you for watching.",
as sure of itself as when it hears speech (how sure it is doesn't tell the two apart: that
was measured). The first network, given the same, writes nothing, or a letter or two. So
where Theos has a file of each, **the first is asked first**: if it heard fewer than two
letters, nothing was said; and what the second writes is typed only if it isn't more than
three times as many letters as the first heard.

Nine sounds made up in the test (noise, a quiet room, a tone, a hum, knocks, clicks, a
sliding pitch, notes, a breath): the second network alone writes words for all nine; the
two together, nothing for any (the notes are heard as "oo" by the first, and "Thank you for
watching." is too much for two letters). And nothing real was lost to it: on 40 of the
books' recordings the two together wrote exactly what the second writes alone, and on the
500 sentences by the five speakers below they got the same number of words wrong as the
second alone, speaker by speaker (36, 48, 96, 45, 42): no sentence was dropped.

### What was measured

Words wrong in a hundred, on recordings none of them was taught on (the first network; tiny;
base):

| | first | tiny | base |
|---|---|---|---|
| Books read aloud (LibriSpeech test-clean, 100 recordings, 2,111 words) | 4.17 | 4.97 | 4.03 |
| An American man (CMU ARCTIC `bdl`, 100 sentences, 895 words) | 3.91 | 4.02 | 3.58 |
| A Scottish man (`awb`, 905 words) | 5.52 | 5.30 | 3.31 |
| An Indian man (`ksp`) | 15.31 | 10.73 | 7.26 |
| An Indian woman (`slp`) | 6.93 | 5.03 | 3.58 |
| A German speaking English (`ahw`) | 3.91 | 4.69 | 2.68 |
| The five together (4,485 words) | 7.11 | 5.95 | 4.08 |
| Thirty kitchen and household phrases by the Piper voice (182 words) | 27.5 | 16.5 | 10.4 |

Some of what counts against the second kind is its way of writing, not its hearing ("Mr."
for "mister", "etc." for "et cetera", "schoolboys" for "school boys": a dozen of tiny's 105
on the books). Said plainly: tiny is no better than the first network on clear American
speech and a little worse on the books it was taught on; it's better where the first was
worst (Indian speakers, kitchen words); base is better nearly everywhere, and gets about
half as many words wrong as the first on the accents.

### How long it takes, and where the time goes

On the Raspberry Pi 4 this is written on, four cores, a second of speech takes (in the test
tool, on 40 of the books' recordings): the first network 0.06 s; tiny 0.20 s; tiny with the
first as its check 0.27 s; base 0.41 s, and 0.49 s with the check. (The first figures
taken were a quarter more: the test tool started a thread for every piece of a sum, which
was mended that afternoon, when the suite ran into its limit on memory for it.)

- **Taking the sound in** is tables across sheets, as the first network is: ten seconds
  take tiny 0.96 s (tables 0.58 s, attention 0.17 s, the curves 0.12 s). The tables run at
  2.6 thousand million multiplications a second on one core, which is nearly all this
  processor has: a small C program with the same loop and everything in registers does one
  multiply-add of four numbers every 1.6 cycles, 0.9 thousand-millionths of a second, and
  with the numbers read from memory 1.3; the maths core's loop takes 1.6.
- **Writing** is the other half, and it's memory, not sums: every piece goes once over every
  table of the writing layers and over the 32,768 rows of the last one, 73 MB of numbers,
  and the Pi fetches 2.4 GB a second: 30 thousandths of a second a piece, some four pieces
  for a second of speech. A PC's memory is several times quicker. Keeping those tables two
  bytes to a number would halve it (to do: Speed).
- Two things were changed in the sums themselves. A sum too small to be worth sharing out
  (under a million multiplications) is done by the core that has it: waking the others cost
  more than the sum, and writing a piece is hundreds of small sums. And a table across a
  sheet goes over the sheet's rows 128 at a time, so that what's read again for every row
  of the table stays in the memory nearest the processor. On the Pi that last changes
  nothing measurable (the processor is the limit there, as above); it's for PCs, whose
  processors are several times quicker against memory that isn't.

### Which of two that write: tried on the computer

Base gets fewer words wrong and takes twice the sums: right for a quick computer, too slow
for a slow one. So where there's a file of each, Theos **tries the computer** the first
time dictation is switched on, before any file is read: `sums_tried` in the listening part,
sums like a network's on numbers made up (tables across a sheet as wide as a layer, and a
big table gone over six times), on another core, timed by the kernel. The Pi 4 takes 296
thousandths of a second over it in Theos (about 140 in the test tool on Linux). Where it takes
180 or less (`brisk_enough`: two thirds again as quick as the Pi, so that base takes no
longer there than tiny does on the Pi), the bigger file is read; otherwise the smaller.
That number is a first guess from one computer, to be set again by what real PCs take. The
log says how long it took and which was chosen.
Files this computer hasn't the memory for are left out, the biggest first (a file is in
memory once while it's read and twice over as numbers; 128 MB are left for everything
else). Boot options `listen=exact` and `listen=quick` choose without trying.

Since that evening an image carries both sizes (`tools/get-listening.sh` fetches both, and
`THEOS_LISTEN=tiny` leaves the bigger out), so it's the trial that decides on every
computer. That's 123 MB more on a stick, 112 MB more in a download as a release compresses
it (the numbers are two bytes each already, and squeeze little).

### What's typed

`written_marked` in `dictation.bravo`: the words as the network wrote them, a space between
sayings. A mark said by name is still the mark and takes the place of one the network put
there, in the same saying or, with Backspace, at the end of the one before. "New line" and
"new paragraph" are Enter; the word after one, or after a named mark that ends a sentence,
gets a capital if it has none. "Period" is the mark only where it's all that was said or
follows a mark: nobody has to say it to this network, and it's a word far more often.
37 lines of what's typed for what's heard are checked.

The network was taught on people talking, not dictating. A mark's name comes out its own
way sometimes ("I'm fineful, stop new line, two cups of flour." for a computer's voice
saying "I'm fine full stop new line two cups of flour"): the line break was typed, the full
stop wasn't.

Pinch's search line leaves the network's marks out while it listens, and finding a name by
its likeness goes by letters alone.

### In Theos

`src/listen.rs` (Rust, the kernel's own side: 699 lines where there were 525): every
listening file found and asked of the part what kind it is by its first 64 bytes; the trial
run on another core; the files read 4 MB a turn; the listener made of them on another
core; `heard_by` asked for each saying; Backspace among the keys it presses.

In the test machine (the ARM kernel as it's shipped, four cores, the Pi's own processor
under it), a sound heard in place of the microphone, typed into the Text Editor:

- With the first network's file and tiny's: `listen: "english + english-2" is ready to
  listen with (two networks: ...)`; three sayings of 2.5, 3.2 and 4.2 s heard in 0.82, 1.11
  and 1.12 s, as the test tool hears them; typed `How Bertie, any good in your mind? I'm
  fineful, stop` and, on the next line, `Two cups of flour. A cold, lucid indifference
  reigned in his soul,`.
- With base's file there too: `listen: sums like a network's take 296 ms here: the smallest
  of 2 networks that write`, and the same as above.
- With `listen=exact`: base, the files gone through in 1.5 s, the sayings heard in 1.64,
  2.06 and 2.01 s (which is why the Pi isn't given it), typed `Hello, Bertie,, any good in
  your mind? I am fine.` and `Two cups of flour. ...`: base wrote "full stop" as it was
  said, so the mark was typed in place of the comma the network had put before it.
- The PC's kernel as it's shipped, on an emulated PC (no KVM: every sum emulated, 42 to
  55 s a saying, which says nothing of a real PC): the same three sayings heard, and the
  same two lines typed, letter for letter.

### Not done

- Tried by a person at a real microphone. Every figure here is from recordings.
- The writing layers' tables kept two bytes to a number (half the memory fetched for each
  piece, and 37 MB less kept for tiny, 77 MB for base).
- Settings saying what Theos listens with, and a switch.
- Other languages: Moonshine's other languages aren't under an open licence.

## PDF Type 1 fonts in Bravo (2026-12-27, late afternoon)

The next piece of the PDF reader to move, after the colour functions that morning: Type 1
fonts, PostScript's own, which nearly every paper made with LaTeX carries. `src/pdf/type1.rs`
was 433 lines of Rust; it's `type1.bravo` now (728 lines), a file of the PDF program, and
the Rust left is 112 lines that keep a font as the program made it and ask it things.

### What a Type 1 font is, and what's read of it

A program in PostScript, most of it scrambled. In the clear: which letter each of the 256
codes is (Adobe's standard table, or lines of `dup 65 /A put`). Then, after the word
`eexec`, everything else scrambled a byte at a time with a number that each scrambled byte
changes (and written as bytes or as hex; a font from a PC comes in pieces with six bytes
before each). Unscrambled, it's PostScript again: `/lenIV`, how many bytes of nothing lead
each program; `/Subrs`, the routines the letters share; `/CharStrings`, each letter's name
and its program, which are scrambled once more, each by itself.

A letter's program is numbers and one-byte words: where the letter starts and how wide it is
(`hsbw`), the pen moved, lines, curves, a shape closed, a routine called. Three things in it
are stranger. A slight curve ("flex") is drawn by calling one of PostScript's own routines
between seven moves of the pen, which gather the points. Numbers come back from those
routines by a word of their own (`pop`). And an accented letter may be built of two others
(`seac`): the letter, and the accent moved over it, both found by the standard table's codes.

### In Bravo

`type1_of` reads the font: the pieces of a PC's font joined, the codes' names, the
scrambled part unscrambled (from hex if it's hex), the routines and the letters' programs
found by the same words the Rust looked for and unscrambled. `type1_letter` and
`type1_encoded` answer which letter a name or a code is. `letter_run` runs a letter's
program and `type1_width` and `type1_outline` hand back what came of it: the outline as
numbers (1 and a point, the pen put down; 2 and a point, a line; 4 and three points, a
curve; 5, the shape closed), which `type1.rs` draws with.

Every sum is rounded to a number of 32 bits where the Rust's were (`rounded32`: a move
added to where the pen is, an accent's place worked out in two sums, a quotient), so an
outline comes out the very bits it did. The names of Adobe's standard table are still the
kernel's (`fonts.rs`, which hasn't moved): they're handed over with the font.

### Held to the Rust it was

`bravotest pdf type1` (the old Rust is kept as `tools/bravotest/src/reference/pdf/type1.rs`):
whether a file is a font at all, each letter's place by its name, the letter each code is,
and for every letter its width and its outline, bit for bit.

- **This computer's own Type 1 fonts**: URW's thirty-five as Ghostscript carries them and as
  ReportLab does (72 files, some 58,000 letters).
- **Fonts made up**, 600 a run: letters' programs of every word there is with as many
  numbers as it takes, and now and then fewer or more; routines that call routines (and
  themselves); slight curves with seven points and with other counts; PostScript's other
  routines with any numbers; letters built of two; numbers of one, two and five bytes;
  programs cut short in the middle of a number. The font's own text written every way: RD
  and ND or -| and |-, "noaccess put", with "array" or without, tabs and a PC's line ends
  between its words, a lead of 0, 1, 4 or 7 bytes or one that isn't a count, lengths with a
  plus or noughts before them, names with brackets in them, codes named while the standard
  table is too, hex in either case, scrambled bytes that begin like hex and aren't, a PC's
  pieces with a length that's wrong and with more after the last. And damaged: bytes of
  the font's text changed, taken out, put in.
- **Fonts written to go at each word's edges**, 41 of them and six more by hand: numbers
  that 32 bits don't hold exactly added up, quotients, a number divided by nought, one too
  big for 32 bits used as a count; words with too few numbers; shapes left open and closed
  twice; a routine that finishes the letter, one that calls itself, one that ends in the
  middle of a number; a letter built of a letter that's built of letters.

All of it the same: 724 fonts, 60,451 letters. Then **mistakes were planted** in the Bravo,
one at a time (a constant one out, a sum not rounded, two numbers swapped, a limit moved by
one, a word left out). The first run of the check caught 58 of 75. Of the other seventeen,
thirteen showed what the made-up fonts lacked, which was put in (tabs between words, hex in
capitals, a name with a bracket, a count of twenty-one figures, a letter built of two with
four numbers, and so on); four were mistakes that change nothing, of which three were
replaced by ones that do and one dropped. All 74 are caught now.

### Where the Rust stopped

A letter built of itself: the Rust followed it until its stack ran out, which in Theos is
the PDF app stopped by a file. (A page's font is the file's to choose, so a PDF made to do
that would have done it.) The program in Bravo follows letters built of letters four deep
and draws the rest: a letter built of itself twice over comes out as 31 letters, 93
strokes, and that number is checked. The Rust kept for the check has one line more than it
had, which stops it with a word at the fifth, so that the check can go on.

### How long it takes

On the Raspberry Pi 4 this is written on, by `bravotest pdf type1 speed` and the page-drawing
tool, with nothing else running: a font is read in 10.5 thousandths of a second where the
Rust took 1.9 (URW's whole fonts, some 850 letters each, half of them written in hex); a
letter's outline is made in 152 millionths of a second where the Rust took 9. So `type1.rs`
keeps each letter's outline and width once it has asked for them: a page draws the same
letters over and over.

(The font read was given here as 39 thousandths until that evening. That was wrong: the
yardstick's first font had the PDF program's own compiling in its time, a third of a
second, once, which is no part of reading a font. See "A figure put right first", two
sections on. The letters' and the pages' figures were timed after the program had been
asked for something, and stand.)

What that comes to on pages (every one of them the same picture, byte for byte, before and
after: 2 pages with twelve whole fonts, 8 pages of a paper made with LaTeX): the paper's
first three pages, where its seven fonts are first met, are drawn in 38, 25 and 26
thousandths of a second where they took 18, 14 and 16, and its later pages in 11 to 15
where they took 10 to 14; the page with eight whole fonts on it takes 229 where it took 45.
That's the price of the Bravo's machine code as it is, from five times the Rust's (a font
read) to seventeen (a letter's outline) for work like this, a byte or a number at a time;
it's what's worked on next (STATUS.md, "What I'd do next", 2), and these two figures are
among what it's measured by.

In the test machine (the ARM kernel as it's shipped) both PDFs open in the PDF app and are
drawn: the page of twelve whole fonts, and the paper made with LaTeX.

### Found on the way, and not put right yet

On the page of twelve fonts, letters with accents ("Café", "naïve", "Über") come out as the
font's first letter, before this change as after it (the pictures are the same). It isn't
the Type 1 fonts' doing: `fonts.rs`, which is still Rust, has no name for an accented letter
where a PDF gives a font Windows' table of codes and no names of its own (ReportLab does;
LaTeX names every letter, and its papers are right). It's put right when `fonts.rs` moves,
which is next in the PDF reader, with a check that holds it.

### Not done

The other fonts a PDF carries (TrueType and OpenType's tables, the compact font format CFF,
and which letter a code means: `fonts.rs`, `ttf.rs`, 846 lines), then a page's instructions
themselves.

## Bravo's machine code made quicker: where the time goes, and rounding to 32 bits as a sum (2026-12-27, towards evening)

Asked for that afternoon ("would there be a way to have machine code written for this
project to be more efficient or fast", then "start an option for machine code for Bravo to
be worked on after finishing"), with a Type 1 font's letters just drawn in Bravo at a
seventeenth of the Rust's speed. This is the first step, and the measuring that says what
the next ones are.

### Where the time goes

Two of the day's yardsticks under the profiler (`BRAVO_MAP=FILE` and
`tools/bravotest/perfmap.py`, which says how much of the time is in Bravo's own machine
code and how much in the Rust it calls), on one core of the Pi 4:

| | machine code | memory taken and given back | the Rust it calls, and the system |
|---|---|---|---|
| A colour function's value (100,000 of each of three kinds) | 8.8% | 5.1% | 86.1% |
| A Type 1 font read and its letters drawn (twelve fonts) | 8.9% | 7.8% | 83.3% |

(In the second, a fifth of the whole is making the program's machine code, once.) So the
machine code isn't what's slow: leaving it is. Of the colour functions' time, 19% went on
words of sub-languages asked of Rust (found by name, eight places made for what's handed
over and let go again, six functions deep), 11% on getting from machine code to Rust and
back, 16% on values let go, copied and counted (each count by an instruction that locks),
13% on the interpreter working out what machine code had left to it and on functions
called, 5% on memory.

### The first step: `single`

The PDF's sums round to a number of 32 bits after every step, so that they come out the
bits the Rust's did: `single(n)`, a word of `machine`, 68 times in the two files (as
`rounded32`). It was a word like any other: asked of Rust each time, half a millionth of a
second. It's now a sum, as `machine`'s words for bits have been since 22 December: the
lowering makes `single(x)` the operation `SingleN` on `x` and a nought that means nothing,
the interpreter does it in its loop, and machine code does it itself, in two instructions
(a PC's `cvtsd2ss` and `cvtss2sd`; `fcvt` twice on ARM). The format of a kept program is
12.

On the Pi 4, before and after (millionths of a second; the Rust's in brackets):

| | before | after |
|---|---|---|
| An exponential function's value (0.17) | 5.5 | 2.9 |
| A table of samples (0.47) | 20.9 | 10.4 |
| A calculated function (0.44) | 13.6 | 10.7 |
| A Type 1 letter's outline (9) | 152 | 68 |
| A Type 1 font read (1,900) | 10,500 | 10,500 |

(The font read's row said 39,000 until that evening: the first font read had the program's
own compiling in its time. Read rightly it's 10,500, which was measured only after the
step; the step didn't touch a font's reading. See "A figure put right first" in the next
section.)

The same bits as before: every colour function and every letter still as the Rust gave them
(`bravotest pdf functions`, `pdf type1`). A test program of its own
(`tests/run/native_single.bravo`: numbers four bytes keep and numbers they don't, a tie
between two neighbours, the biggest and past it, the smallest and under it, what isn't a
number, sums rounded as they go in a record's fields and a list) gives the same 21 lines
with machine code and without, on ARM and as a PC's code under emulation, and they are what
Python gives rounding the same sums to 32 bits.

Tried and not kept: `single` written straight into the two files in place of the function
`rounded32` that wraps it. Nothing measurable came of it (2,956 against 2,966 thousand-
millionths of a second), so the files stay as they were.

### What the profile says is next

After the step, the colour functions spend 13% of their time in machine code. The rest, in
the order it weighs: functions called and their frames (some 15%, with what machine code
itself spends opening and leaving them); values counted, copied and let go (12%: a count
kept without a lock where a value never leaves its core would take most of it); the words
of sub-languages still asked of Rust (10%: reached by number, and the plain ones done by
machine code as `single` now is); memory taken and given back (8%: a list emptied in place
where it's nobody else's, a record of plain parts made by machine code); and what's left to
the interpreter (7%). The font read is another matter: bytes gone over one at a time,
which is the wide registers' work (STATUS.md, Speed, 6), and, as counting showed that
evening, a small record made for every word it looks at.

## Bravo's machine code made quicker, the second step: lists emptied where they are, `maths`'s words called straight, a pile's top taken off (2026-12-27, evening)

"Please continue work on the machine code as well" (27 December, late afternoon). The
first step's profile said what weighed; this one took the three things that weighed most
in the two yardsticks, and first found out more exactly what they were.

### A figure put right first

The font read's figure in the two sections before this one was wrong. The yardstick
(`bravotest pdf type1 speed`) reads twelve fonts and gives the average, and the first of
them was the first thing asked of the PDF program: so its time had the program's own
reading, lowering and machine code in it, a third of a second, once, which is no part of
reading a font. A font read took **10.5 thousandths of a second**, not 39 (the Rust: 1.85):
five and a half times the Rust's, not twenty. The yardstick now reads a font before it
times anything. The letters' outlines and the colour functions were timed after the
program had been asked for something, and their figures stand; so do the pages', which
were timed a page at a time after the file was opened.

It was found by counting, not by timing (below): the first font's reading took memory
639,080 times, the others some 20,000 each.

### Seeing more: the trees left over, and who takes memory

Three things added to the test tool, each a few lines:

- **The trees left to the interpreter, named.** The map that says where each instruction's
  machine code lies (`BRAVO_MAP`) now has, after each instruction that's a tree for the
  interpreter to work out, the tree itself and its line. A function's leftovers can be
  read off: in the calculator of a PDF's colour functions they were words of `maths` on one
  number, `floor`, `abs`, a minus sign, and `remove(change pile, n)`.
- **Memory takings counted.** The speed yardsticks say how many times a piece of work takes
  memory, each way. A count doesn't wobble as a timing does (between two builds of the
  same program the timings here move by a twelfth, as the code lands differently in
  memory).
- **Who takes it.** `BRAVO_TAKERS=20 bravotest pdf type1 speed` notes every twentieth
  taking's chain of callers and prints the commonest by how often.

What they showed, before anything was changed (the Pi 4):

| | the Rust | Bravo |
|---|---|---|
| Memory taken, a font read | 1,526 times | 19,748 |
| a letter's outline (40 of them the test's own, each way) | 40 | 189 |
| a colour function's value: exponential, samples, calculated | 1, 3, 2 | 6, 16, 8 |

A letter's program empties its pile after nearly every word (`s.pile = []`), and each time
that was a new list made, room for its first numbers taken at the next `add`, and both let
go of at the next emptying: four takings and givings-back for nothing. A font's reading
makes a small record for every word it looks at (where the word begins and ends), some
4,000 of them, and a list of bytes for every letter's program.

### A list set to `[]` is emptied where it is

`name = []` and `r.field = []` (and `var name: list of ... = []` come to again, in a loop)
are now a step of their own, which the lowering writes and no program does
(`Builtin::Empty`): if the place holds a list of that kind, held nowhere else and without
much room (4,096 bytes: 256 values, or as many bytes of a list of bytes), the list is
emptied where it is and keeps its room; otherwise the empty list is made and put there, as
it always was. Whatever else held the old list still has its items, since a list held
twice isn't touched; a big list still gives its memory back. `clear(change list)` does the
same. The interpreter does it (`run.rs`: `cleared`), and machine code does it itself for a
list of numbers, whole numbers or truths in one of the function's names or in a field of
the record in one: is it a list, held once, with room for 256 at most; then its count is
nought.

A letter's outline takes memory 75 times where it took 189.

### `maths`'s words of numbers are sums that call Rust straight

`sin32`, `power32`, `rounded_down`, `divided` and the rest of `maths` that make a number of
one number or two (24 of its 26 words; not `finite`, which gives a truth, nor `decimals`,
which gives a text) were each a tree: machine code asked Rust, Rust walked the tree, found
the sub-language and the word by their names, put the number in a place made for it, and
came back with the answer in another. They're now the operation `Maths` with the word's
number in it, as `single` became an operation that afternoon: an instruction for the
interpreter, and for machine code a call of one function of Rust's (`kit::maths_number`)
with the word's number and the two numbers as they are, in the registers a function takes
them in (d0 and d1 on ARM, xmm0 and xmm1 on a PC), the answer back the same way. What a
register keeps from one instruction to the next is put on the stack round the call. The
function's address is in the `Ctx`, as `help`'s is. The same function is what `maths` gives
when a word is asked for by name, so there's one place each word is worked out; a list
beside it holds each name to its number, and is looked at whenever a word is asked for by
name.

Every one of these words gives a number whatever it's given, so nothing in the call can
stop a program, and there's no way from it to the interpreter.

### A pile's top taken off

`remove(change list, count(list))` was machine code already. A pile is more often written
with how high it is in a name:

    let n = count(pile)
    let top = pile[n]
    remove(change pile, n)

and that was a tree, twice for every word of a calculated function that takes two numbers.
Machine code now takes the item off itself where `n` turns out to be the last item's
number, checking that as it goes; any other item is Rust's to take out, as before.

### When things aren't as usual: Rust asked from where machine code is

Each of these has a usual case that machine code does and others it doesn't (a list held
twice, an item from the middle, nothing in the place yet). A step with code of its own that
meets one of the others goes back to the interpreter, as a rule, which carries on by
itself until the next loop or call. For the two new steps on lists, Rust is asked to do
the one step from where machine code is instead (as it already was for a field set in a
record held twice), and machine code goes on. A name's first `= []`, which finds nothing there, comes this way every time,
so it had to be cheap.

### Also

- **A part's function found by its name**: a part of Theos is asked for by name each time,
  and the PDF reader has 231 functions. From a part's second asking they're kept in the
  order of their names and the name is looked for by halves. Measured gain: none to speak
  of. The search through 231 names was cheaper than it looked (most are told apart by
  their length), and eight looks cost about what it did. It stays, since it can't be
  slower for a bigger part, and it's said here so that nobody looks there again.
- **The PDF reader's own source**: looking for letters in a file's bytes
  (`comes_at`) made the letters a list of bytes again at every place it tried. They're
  made bytes once now (`bytes_come` in `things.bravo` is asked with the bytes). A font
  read takes memory 15,347 times where it took 19,748.

### What was measured

The Pi 4, nothing else running, three runs of each (the middle one given; millionths of a
second but for the font read):

| | the Rust | before | after |
|---|---|---|---|
| A calculated colour function's value | 0.45 | 11.0 | 5.4 |
| A table of samples | 0.47 | 10.6 | 8.9 |
| An exponential function | 0.18 | 2.8 | 2.4 |
| A Type 1 letter's outline | 10.3 | 73.5 | 45.3 |
| A Type 1 font read (thousandths of a second) | 1.85 | 10.5 | 9.4 |
| Memory taken, a letter's outline | 40 | 189 | 75 |
| Memory taken, a font read | 1,526 | 19,748 | 15,347 |

A calculated function takes half the time it did, a letter's outline three fifths. The
exponential function and the table of samples gained a sixth each (`power32`, `divided`
and `rounded_down` called straight); the font read a tenth. The format of a kept program
is 13.

### Held to what it was

- Every colour function and every letter's width and outline still the bits the Rust
  gave: 35,591 answers of 3,249 functions, 59,160 letters of 424 fonts (`bravotest pdf
  functions 400`, `pdf type1 300`).
- Three test programs, each the same with machine code and without, kept as bytes and read
  back, and stepped through:
  - `tests/run/empty_in_place.bravo`: a name, a record's field, a list of bytes, of texts,
    a name made anew each round of a loop (kept in a list of lists, and not), a list handed
    to change, one with much room, `clear`; and, each time, a second holder of the old list,
    which keeps its items. Its sums were reckoned by hand as well (10,008.5; 14,993.5).
  - `tests/run/native_maths.bravo`: every word on thirteen numbers (nought, numbers below
    it, infinity both ways, what isn't a number), the second number written out and worked
    out, in a loop and in a record's fields, one word's answer handed to the next. Besides
    the fifteen figures shown, every bit of each answer goes into a sum, so one bit's
    difference between the two ways would show. And 334 of the numbers were worked out
    again in Python, apart from Theos: all as shown. (That is what would catch a word
    numbered as another: both ways here would agree on the wrong answer.)
  - `tests/run/remove_at_place.bravo`: a pile's top taken off 21,000 times, items taken
    from the middle and the front by a number in a name, a list held by two names, texts,
    lists in a list, an empty pile, and an item that isn't there, which stops the program
    with the same words and the same line each way.
- **As a PC's machine code** (the test tool built for a PC and run under emulation): the
  four test programs give the lines they give on ARM, with machine code and without,
  every sum of bits among them (but for "not a number", whose bits each kind of processor
  writes its own way: the first run showed that, and the test now leaves them out of its
  sum); 7,460 answers of 529 colour functions and 58,023 letters of 164 fonts as the Rust
  gave them. A PC's own speed hasn't been measured: under emulation a timing says nothing.
- **In Theos itself** (the ARM kernel as it's shipped, in the test machine): the PDF app
  opens the page of twelve Type 1 fonts and the paper made with LaTeX, and the pictures
  are the afternoon's but for the clock; and two PDFs whose colours are worked out by
  functions (a recipe's page, a chapter with a heading in pink) are drawn as they should
  be. The PC's kernel as it's shipped, on an emulated PC (no timing there means anything),
  makes two million bytes of a PC's machine code for the PDF app and draws the same two:
  the pages are the ARM machine's pictures, dot for dot.
- The whole of `bravotest`, every program's machine code made sure of as it comes back:
  1,418 checks. One failed on the first run, and it was the third test program's own
  expected last line: a program's stop is written in brackets there, and it wasn't (the
  language's suite hadn't been run again after that test was added). Put right, and the
  language's suite run again, made sure of: 1,063 checks, none failed.

### What it didn't gain, and what's next

A table of samples still takes memory sixteen times a value and an exponential function
six: nothing here touched the asking itself (the list handed in, the list handed back, the
frames) nor the numbers read out of a table's bytes by a word asked of Rust. A font's
reading gained a tenth only.

By the counts and the trees left over, in the order they weigh:

1. **A call that hands over a record's field to be changed** (`taken_off(change s.pile,
   0.0)`): machine code makes such a call only for one of the function's own names, so
   this one is the interpreter's, which takes memory twice for it. Five times a letter.
2. **Small records made for one use**: where a word begins and ends, made by a function
   written into its caller and read from twice. Some 4,000 a font read, two takings each.
   Kept as their parts in places, they'd never be made.
3. **The rest of the trees with numbers in them**: `finite` (done later that evening,
   below), `floor`, `abs`, the square root and a minus sign, as sums machine code does
   itself.
4. **The asking itself**, and words of `machine` that read bytes with the count in a name.
5. The counts without a lock, and functions' frames, as the first step's profile said.

### Later that evening: `finite` as a sum, and dividing by a power of two

Two small things more, each timed by itself as well as on the yardsticks, since one of
them shows on no yardstick and the other shows nowhere at all.

**`finite(n)` is a sum machine code does itself** (the operation `FiniteN`). A number less
itself is nought, unless it's infinity or isn't a number, when the answer isn't a number
either; and nought is under one, which what isn't a number never is. Three of the
processor's instructions and a comparison, where it was a tree asked of Rust. Five million
of them in a loop took 1,051 thousandths of a second and take 55 (the whole program, its
start with it): a fifth of a millionth of a second each before, a few thousand-millionths
now. The PDF's yardsticks don't move for it: `finite` guards a number being made a whole
one, which none of the three timed functions does on its way. It's every place a number is
tested before it's used, in the spreadsheet's formulas above all.

**A whole number divided by a power of two written out** (`x div 256`), and what's left
over (`x mod 8`), are the bits moved down and the low bits, as `machine`'s `shift_right`
and `low_bits` are: the lowering writes those two operations in the place of the division,
so the interpreter and machine code both do them, with nothing new to make code for. They
give what dividing gives for every whole number, those below nought and the smallest there
is too. Theos's own Bravo does this 566 times in its source (a file's bytes are taken
apart with it). **On the Pi 4 it gains nothing that can be measured**: five million rounds
of four such sums took 38 thousandths of a second before and after, and a font's reading,
which does two for every byte it unscrambles, is as it was (9.4 to 9.7). This processor
divides small numbers nearly as quickly as it shifts them. A PC's processor of the test
laptop's age takes far longer over a division of 64 bits than over a shift, by its makers'
own tables; that hasn't been measured here, where a PC's code only runs emulated. It's
kept because it's exact and can't be slower, and said here so that nobody expects more of
it than was found.

Held to: `tests/run/div_mod_powers.bravo`, in which every such sum with the divisor
written out is held against the same sum with the divisor in a name (which is a
division), for 14,000 whole numbers, the biggest, the smallest and their neighbours among
them; a row of bytes put together and taken apart; and the sum a font is unscrambled with.
Its lines are what Python's own division gives. `finite` went into the test of `maths`'s
words: in a loop, in what an `if` asks, turned over, beside other things asked, and of a
record's field, on twelve numbers of every kind. Every colour function and every letter
still the bits the Rust gave, on ARM, and the colour functions as a PC's machine code too
(7,460 answers); both tests the same lines as a PC's code and by a PC's interpreter. In
Theos itself (the ARM kernel as it's shipped, in the test machine) the PDF app draws the
two Type 1 PDFs and the two of colour functions as it did before the change, dot for dot:
its program has some hundreds of these divisions in it. The whole of `bravotest`, every
program's machine code made sure of as it comes back: 1,425 checks, none failed. The
format of a kept program is 14.


## Every part against its Rust again, and what machine code asks Rust for (2026-12-28)

The first piece of a night's plan. Before anything more is taught to the makers of machine
code, every timing line the tools have was taken again on the Pi 4 with nothing else
running, twice over: by the tools as they were built the morning before (commit 09d8b25,
before that day's three lessons) and as they are now (9ac785c). Then the parts a person
might wait for were looked into, so that the next lesson is chosen by what was found and
not by a guess. (The guess, written down the evening before, was "the asking itself, or
small records never made". What was found is below, and it's neither as it was put.)

### What the day's lessons moved

| | The Rust | Bravo, the morning before | Bravo now |
|---|---|---|---|
| A PDF's colour function, one value: exponential; a table of samples; calculated | 0.18; 0.47; 0.45 µs | 5.6; 21.4; 13.5 µs | 2.5; 8.8; 5.5 µs |
| A FAT32 folder of 1,000 listed (and how many times memory was taken) | 1.54 ms (5,042) | 8.16 ms (21,087) | 6.59 ms (12,092) |
| The same on exFAT | 1.47 ms (4,022) | 6.02 ms (11,053) | 5.13 ms (7,055) |
| An NTFS folder listed: 5,932 names; 3,000; 2,500 | 8.6; 4.3; 3.6 ms | 38.6; 20.1; 16.6 ms | 35.9; 18.9; 15.6 ms |

The colour functions are what the lessons were aimed at. The folders are what else moved:
a list emptied where it is takes memory about half as often there. Nothing else moved by
more than two runs of the same tool differ: the firmware's methods are 80.5 ms for the
middle machine of 94 before and after, the spreadsheet's workbook 94.7 and 94.0 ms, the
fuzzy matching 108.8 and 107.3, the songs' tags 67.4 and 66.7.

### Every part against the Rust it replaced, now

The table of 22 December again, with the parts moved since. Times are the Pi 4's; "times
the Rust" below 1 means the Bravo is the quicker.

| | The Rust | Bravo | Times the Rust |
|---|---|---|---|
| A file read: NTFS, 8.4 MB in thousands of pieces; 13 MB in a few; FAT32, 8,192 clusters | 12.6; 18.3; 4.2 ms | 10.8; 14.2; 4.7 ms | 0.85; 0.8; 1.1 |
| A file written, 8,192 clusters: exFAT; FAT32 | 1.9; 3.4 ms | 2.0; 4.8 ms | 1; 1.4 |
| A thousand files made in one folder: FAT32; exFAT | 1,445; 101 ms | 804; 191 ms | 0.56; 1.9 |
| A FAT32 drive of 2,000 GB: its free space read; 40 files added | 4,552; 4,139 ms | 1,535; 3,301 ms | 0.34; 0.8 |
| An exFAT drive of 3,000 GB: its free space read; its health looked at | 250; 1,082 ms | 142; 4,091 ms | 0.57; 3.8 |
| A scanned page of 1728 by 2200 dots unpacked: Group 3; Group 3 in two dimensions; Group 4 | 252; 153; 123 ms | 269; 332; 356 ms | 1.1; 2.2; 2.9 |
| A TrueType font cut down to 150 shapes, for a new PDF (fonts of 1 to 4 MB) | 0.6 to 3.7 ms | 1.8 to 4.9 ms | 1.3 to 3 |
| A locked Windows drive (BitLocker): unlocked; read; read with the older scrambling | 1.66 s; 77; 46 MB a second | 2.36 s; 44; 9 MB a second | 1.4; 1.75; 5 |
| A folder listed: exFAT, 1,000 names; NTFS, 5,932; FAT32, 1,000 | 1.5; 8.6; 1.5 ms | 5.1; 35.9; 6.6 ms | 3.5; 4.2; 4.3 |
| A PDF's font: its dictionary read; a PostScript font read; one letter's outline | 0.42 ms; 1.85 ms; 10.3 µs | 1.83 ms; 9.4 ms; 45 µs | 4.3; 5.1; 4.4 |
| The unpacker (deflate), 126 KB of text | 0.82 ms | 4.2 ms | 5 |
| The fuzzy matching, 5,000 names | 19.8 ms | 107.3 ms | 5.4 |
| The Files window's strokes: a folder of 3,000; of 6 | 119; 21 µs | 694; 302 µs | 5.8; 14 |
| The firmware's methods, the middle machine of 94; loaded and started | 9.8; 13.4 ms | 80.5; 113.4 ms | 8.2; 8.5 |
| The test laptop's firmware methods | 46.6 ms | 474.7 ms | 10 |
| The spreadsheet's workbook after an edit | 3.8 ms | 39.3 ms | 10 |
| A PDF's colour function, one value: calculated; exponential; a table of samples | 0.45; 0.18; 0.47 µs | 5.5; 2.5; 8.8 µs | 12; 14; 19 |
| The EDID reader | 0.6 to 1.7 µs | 11.8 to 20.6 µs | 12 to 23 |
| 100,000 characters split into sentences for reading aloud | 6.8 ms | 124.5 ms | 18 |
| A film's packets found (the test's own made-up films) | 0.8 µs each | 19 µs each | 23 |
| The spreadsheet's workbook, first time | 3.8 ms | 94.0 ms | 25 |
| A Settings page laid out: This PC; Sound; Bluetooth | 66; 35; 2 µs | 1,405; 1,089; 462 µs | 21; 31; 230 |
| The songs' tags, 200 songs | 1.8 ms | 66.7 ms | 37 |
| One sentence's sounds worked out for reading aloud | 0.07 ms | 3.96 ms | 57 |

### What a person would feel

Most of the table is too short to feel whichever way it's done: a Settings page at a
thousandth of a second, a sentence's sounds at four thousandths before a voice takes a
hundred times that to say it. What's left, in the order a person would meet it:

- **A big spreadsheet.** 599 formulas are worked out in 94 ms the first time and 39 ms
  after each edit, on the Pi. Five times as many would be a fifth of a second after every
  key. This is the one that's felt while working.
- **Scanned pages in a PDF.** A page takes a quarter of a second longer than it did (356 ms
  where the Rust took 123, for Group 4, which is what scanners write).
- **A big music library read for the first time.** A third of a thousandth of a second a
  song: 10,000 songs are three seconds where they were a tenth of one.
- **A locked Windows drive.** Reading it is about half as fast as it was, and a fifth as
  fast with the scrambling Windows 7 used. Felt when copying something big off one.

### What machine code asks Rust for

A profile says where the time goes but not which lines send it there. Two things were
added to find out. The profiler's call chains summed by what stands under `native::help`
(the one way out of machine code into the interpreter); and a build of the tools that
counts: `cargo build --features counted` in `tools/bravotest`, `tools/acpitest` or
`tools/doctest` makes a tool that says, as it ends, how many times each instruction was
asked of Rust and what the instruction is (`ASKED=60` for the sixty most asked). Nothing
of it is in Theos: the lines are there only in such a build.

**The spreadsheet.** 71% of its time is under `help`, and 7% in machine code itself. In
the tool's run the engine's machine code asked Rust 19,199,822 times, from 2,256 places.
Fourteen and a half million of those were expressions handed to the interpreter whole
(the rest: 3.4 million values made, 1.1 million plain instructions, the room for lists
to grow). The most asked, in the engine's reading of a formula:

    Binary(GeT, Local(5), Text("A"))      is this letter "A" or after
    Binary(Eq, Local(5), Text("#"))       is this letter "#"
    Binary(Join, Local(7), Local(8))      these words and this letter, joined
    Text("")                              an empty text to begin from
    Clear(16)                             a working place emptied

A letter in Bravo is a text of one letter, and the engine looks at a formula a letter at
a time, so nearly everything it does is one of those five; and for each, machine code
calls Rust, which finds the instruction, takes the expression apart, copies both texts,
compares them, and lets the copies go. A third of a millionth of a second each, on
average, for something a processor does in a few instructions.

**The firmware's interpreter** (the test laptop's tables, 321 steps): 51% of its time
under `help`, 21% in machine code. 651,886 askings from 630 places, and half of them
(312,418) are values made: a record of two fields that wraps every result (`Record(8,
[Whole(0), Take(27)])`, 50,000 times and more from four places), an empty list, an empty
text. 171,118 are expressions (a name looked up in a table most of all), 67,148 room for
a list to grow, 64,532 a `try` begun or ended, 36,670 plain instructions; and Rust let go
of a place's value for machine code 179,067 times more.

**A scanned page.** Here the time is in machine code itself (35% of the tool's run, where
the Rust beside it takes 32%), and a quarter of the whole run is three instructions: the
loop that looks along the row above for the next change of colour, an item of a list of
whole numbers at a time. Each round is about forty-five of the processor's instructions
where a compiler would write eight: the list's place and count are read again each round,
a working place is emptied by a call each round, and what's true or false is written to
memory and read back. And the loop starts again from the row's beginning for every run of
dots, as the Rust's does, where it could go on from where it was.

**The songs' tags** are slow for the reason found on 22 December and not for any of
these: the part is asked again from a file's first byte for every piece it wants.

### What's chosen, and what's noted

The next lesson for the makers of machine code is **texts**: a text written out made
without asking, two texts compared without asking (the same, or which comes first), a
working place emptied without asking, and two texts joined by a call straight to Rust as
`maths`'s words are called. Every Bravo program compares words with words written out
(`if key is "enter"`), so it's the widest thing there is to teach, and the spreadsheet,
which is what a person feels, is made of little else.

Noted for after, each by what it would move:

- Records and lists made by machine code itself, and a record that only carries two
  results back not made at all: half of what the firmware's interpreter asks.
- A loop over a list of whole numbers kept as a loop over bytes is (the list's place and
  count in registers, nothing emptied by a call inside it): the scanned page's loop.
- In the parts themselves, not the compiler: the scanned page's search going on from where
  it was; the tags read without starting again; and a row of bytes gathered with `&`
  (`out = out & more`), which copies the whole row every time: 40,000 joins of eight
  bytes take a second and a half and twice as many four times that, where the same 320,000
  bytes pushed one at a time take two thousandths of a second. Machine code could join
  onto a row nobody else holds where it lies; until it does, a part that gathers many
  pieces pushes them.

## What a PDF's fonts say, in Bravo, with letters with accents put right; and a font cut down for a new PDF (2026-12-28)

The second piece of the night's plan, and the last of the PDF reader's fonts: after the
PostScript fonts of the day before, everything else a font's dictionary says, and the
cutting down of a TrueType font that a new PDF carries.

### What moved

`src/pdf/fonts.rs` was 696 lines. What a font's dictionary says is now `src/pdf/fonts.bravo`
(part of the PDF program, which the documents program carries): the usual tables of
letters (Adobe's, Windows', the Macintosh's, a font of signs), the list of letters' names
and the letter a name means ("eacute", "uni00E9", "u1F600", "f_f_i", "A.sc"), which of
Theos's own fonts stands in for a font a file doesn't carry, what a font's Encoding and
its list of other names say, a two-byte font's widths and its own table of codes, where a
font's program is among the three places a file can put it, and a drawn font's drawings by
the names of its codes. Rust asks twice a font: `font_begun` (what the dictionary says
before the program is looked at, with the program unpacked) and, for a font of one-byte
codes once it's known what kind of program it has, `font_letters` (which letter each of
the 256 codes is, and what the font calls it). What's left in `fonts.rs` (453 lines)
keeps what was said, reads the program with Theos's own font reader (which is Rust still)
and looks each code's shape up in it, and answers the page's drawing: codes, widths,
outlines.

`src/pdf/ttf.rs` (150 lines) made a TrueType font smaller for a new PDF: only the shapes
used, and those they're built from, with the shapes' numbers as they were. Theos carries
that as well as the documents program (a window's picture printed to a PDF; Writer's "Save
as PDF"), so it's one of Theos's own parts, `src/parts/ttf.bravo`, which an app may ask as
Theos does (`call::PART`: it only works bytes out). The Rust is twenty lines that ask.

### Letters with accents

Found the day before and left for this move, as decided: a PostScript or compact font that
a file gives Windows' table of letters and no names of its own had "é" looked up by the
name the letter goes by, and the list had no names for letters with accents. The letter's
shape wasn't found, and the font's first shape was drawn: "CafAdAjAvu, naAve faAade" for
"Café déjà vu, naïve façade". ReportLab writes its PDFs so.

Now a letter with one of six accents is the letter and the accent's name, as Adobe's list
of glyph names has it ("eacute", "Udieresis", "aring"), and eight more are written out
("Ccedilla", "ntilde", "Scaron", "zcaron" and their other cases): 58 letters. It's the one
thing the Bravo does that the Rust didn't, so it's checked by itself, against the names
written out in the check apart from both: every one of the 58 goes by Adobe's name, the
name means the letter again, no other letter up to U+3100 goes by anything but what it
went by, and every one of this computer's PostScript fonts that has letters has a shape of
each such name (33 fonts, 1,914 shapes).

### Held to the Rust

`bravotest pdf fonts` (and `pdf fonts speed`), four checks, with the old `fonts.rs` kept
beside the tool as it was (`reference/pdf/fonts.rs`):

- **Every function by itself**, 52,360 answers: the four tables' 1,024 letters; the name
  of every letter up to U+3100; the letter of every name the list has, of names written
  as numbers at every edge ("uniD7FF", "uniD800", "u10FFFF", "u110000", "uni+041"), and of
  24,000 names made up of the pieces names are made of; figures in hex as Rust reads
  them; a name's bytes as words; the stand-in for 3,600 made-up font names and flags; and
  a two-byte font's table of codes, 3,600 made up.
- **The names of letters with accents**, as above.
- **The fonts of this computer's PDFs**, 241 of 36 files, loaded both ways and held
  together field by field, then asked what a page's drawing asks: the codes of rows of
  bytes, and each code's number, width and outline. 93 with a TrueType program, 28
  compact, 7 PostScript, 14 with a stand-in, 19 drawn fonts, 80 of two-byte codes.
- **Fonts made up**, 1,522 in 600 files, every kind there is (237 TrueType, 121 compact,
  197 PostScript, 362 stand-ins, 328 drawn, 277 of two-byte codes), carrying this
  computer's own font programs whole, cut short and damaged, or rubbish, with everything a
  dictionary can say said rightly and wrongly: things referred to where they're usually
  written out, numbers past what 32 bits hold, names of bytes that aren't letters, a
  program of the wrong kind for its place.

All the same, to the bit. Mistakes planted in the Bravo one at a time: 123, of which 117
were caught as the check was first written. Three of the six it missed were gaps (a small
"g" taken for a figure in hex; a plus by itself read as a number; a width past 16 million
in a drawn font, which 32 bits round), closed since; three change nothing a font is asked
for (the right quote's name is the list's first for that letter anyway, as it was in the
Rust; a file's numbers are 32 bits before they get here; the usual matrix's first number
times a thousand rounds to one either way).

`bravotest ttf` (and `ttf speed`): the font cut down both ways on this computer's 56
TrueType fonts with shapes picked every way, on the same fonts damaged where the cutting
looks, and on 4,000 small fonts made up (tables missing, twice, or said to lie past the
file's end; shapes built from themselves, from each other, from shapes there aren't;
places that go backwards): 5,576 cuttings, byte for byte. And by itself, apart from the
Rust: what's made is a font Theos's own reader reads, in which 6,204 shapes asked for are
drawn stroke for stroke as in the font they came from, and it's smaller than the font was.
Mistakes planted: 62, of which 59 are caught; the other three change nothing (a font with
no `head` is turned down a line later for a short one; a shape that ends where it begins
isn't built from others; past a shape's end the bytes read as nought, which ends the
loop).

### What the check found in the Rust

- **A name that stopped the documents program.** "uni" and then four bytes that end in
  the middle of a letter ("uni00é") cut the name where it can't be cut, and Rust stops
  the program for that. A PDF can put any name it likes in a font's list. In Bravo the
  bytes aren't figures, and the name means no letter.
- **Three sums that went round.** A two-byte font's widths begin at any number a file
  writes, and two sums there and one in the font's own table of codes can pass what 32
  bits hold. The documents program is built without the check on sums, so they went round
  and nothing was seen; the tools are built with it, and stopped 71 times on the made-up
  fonts. The Bravo goes round as the documents program did, the copy of the Rust kept in
  the tool is written to go round too so that there's something to hold the Bravo to, and
  the one of the three still in Rust (`cid`) says so in its own line.
- **A font too short to cut down.** A `head` table of fewer than 52 bytes stopped the
  Rust where it wrote into it (in Theos itself, that's a stop of everything). None of
  Theos's own fonts is like that, and nothing else is cut down; the part says the font
  can't be read, and the whole font goes into the PDF, as for any other it can't read.
- **A row gathered with `&`** was copied whole each time (above): the part pushed a
  shape's bytes one at a time where the Rust copied them at once, and takes 2 to 5
  thousandths of a second where the Rust took 1 to 4. (Mended in the compiler before
  morning, below, and the part joins them on again.)

### Pages, and Theos itself

The first eight pages of each of 39 PDFs (this computer's own, the test ones, twenty
recipes from the web) drawn by `pdftest` before and after: 96 of 98 pages the same to the
byte, and the two that aren't are the pages of twelve PostScript fonts with a line of
accented letters each, which now read as they should. The pages take 10.35 s where they
took 10.27 (the file of twelve whole fonts 307 ms where it took 269; no other more than
8 ms). A font's dictionary by itself, over the 241 fonts: 0.42 thousandths of a second in
Rust and 1.83 in Bravo for a font of one-byte codes, 0.29 and 1.04 for two-byte codes,
0.34 and 1.75 for a drawn font; once a font, when a document's page first uses it.

Writer's "Save as PDF", in the tool that drives the editors (`edittest`, 251 checks):
the two PDFs it saves are the same files, byte for byte, with the font cut down by the
part as with the Rust.

In the ARM test machine (the release kernel, under KVM): the PDF reader's list, the file
of twelve PostScript fonts and the LaTeX paper, opened as on the 27th. The list and the
paper's page are dot for dot what they were; the twelve fonts' page differs in its lines
of accented letters, which read "Café déjà vu, naïve façade; Über straße Ångström ñoño" in
every font. And Writer there: a new document, two lines typed, "Save as PDF". The log:
`parts: ttf ready in 319 us, with 33064 bytes of machine code`, then `Writer: saved new
"Untitled.pdf" (12587 bytes)`: the font in it cut down by Theos's part, asked by the
documents program (the whole font would be half a megabyte). The PDF reader opens that
file and shows both lines.

On the emulated PC (the PC's release kernel, its parts' machine code made for x86-64:
`pdf ready ... with 2284582 bytes of machine code`): the list and both files opened, each
picture dot for dot the ARM machine's but for the clock. And both checks run as a PC's
machine code under emulation (`pcbravo.sh`): `ttf 30`, 1,224 cuttings the same; `pdf fonts
60`, all four checks.

### Left

Of a PDF's fonts, what's Rust now is Theos's own reader of TrueType, OpenType and compact
fonts (`src/fontfile`, 2,300 lines), which everything Theos draws goes through, and the
few hundred lines in `fonts.rs` that ask it. Of the PDF reader: a page's instructions
(`render.rs`, 1,700 lines), and new PDFs written (`write.rs`, 330).

## Texts in Bravo's machine code: written out, compared, emptied and joined without the interpreter (2026-12-28, towards morning)

The third piece of the night's plan: the lesson the counting chose (above). A Bravo
program compares words with words written out all day (`if key is "enter"`, `c >= "a"`),
and for every one of them machine code asked the interpreter: the expression handed over
whole, both texts counted once more, compared, and let go of again. A text written out by
itself was made by a call. A working place that might hold anything was emptied by a
call. And two texts joined were a call that copied both.

### What machine code does now

- **A text written out is one of the program's constants.** The lowering keeps each
  different text once (`Lower::text_constant`, beside the lists written out in full that
  were kept so already), made as the program starts; where a program wants the text as a
  value, machine code reads the constant where it lies and counts one more holder, which
  it did for lists already. (Not in a program that's being stepped through.)
- **Something compared with a text written out is an instruction of its own**: six new
  operations, `EqC`, `NeC`, `LtC`, `LeC`, `GtC`, `GeC`, whose second side is the text's
  number among the constants. Nothing is counted or let go of. With the text written first
  the comparison is turned round.
- **Two texts compared, or two things of any kind that takes room** (lists, records, a
  text a function gave back) **compared for being the same**, are the instructions there
  were for numbers, where they were expressions for the interpreter.
- **Machine code asks Rust's own comparison straight** for all of those: a new address in
  what machine code is handed as it's gone into (`Ctx::straight`), called with the frame,
  the places and which question it is, as `maths`'s words have been called since the day
  before. The answer is yes or no; or "can't say" where a comparison of texts is handed
  something that isn't one, and then the interpreter is gone back to and says what's
  wrong.
- **A working place that may hold anything is emptied by machine code** (`Clear`): what's
  counted is let go of by the piece of code frames are emptied with.
- **Two things joined (`a & b`) are an instruction**, asked of the same function. And
  **onto a name's own value, what's joined on is added where the first lies**, if nothing
  else holds it (`run::join_onto`: texts, lists, lists of bytes and of numbers of a size),
  with the interpreter as with machine code. A row of pieces (`s = s & line & "\n"`) has
  every piece worked out first, in the order written, and then each joined onto the
  name's own value; into another name, the first two are joined in a working place and
  the rest onto that. Until now every join copied everything joined so far.

Programs kept made ready have a new format number (15).

### A fault it uncovered in the ARM code maker

The spreadsheet's own check failed on the first try: `DEC2BIN(10)` came out "N#N#". The
engine's text of figures ("0123456789AB...") had become its 290-somethingth constant, and
machine code on the Raspberry Pi's processor read the constant 256 before it. The
instruction that moves an address on by a number of bytes takes twelve bits of them, and
only those twelve were written: an address moved on by 4,096 bytes or more wasn't. It had
been so since constants were first read by machine code; no program had 257 of them
until every text written out became one. Now the bits above the twelve are added by a
second instruction (`arm64.rs`: `plus`). A PC's code never had the fault (its instruction
takes the whole number). `tests/run/native_many_texts.bravo` has 300 texts written out and
looks at every one.

### Held to

Three new programs in `tests/run`, each run with machine code (made sure of) and without,
kept as bytes and read back, and on a PC's code under emulation; all three come out the
same lines as the tool built before the change gives, which is what says nothing a
program can see has changed:

- `native_texts.bravo`: letters sorted into kinds with the text written second and first;
  texts compared six ways as values kept in names and as what an `if` and a `while` go by;
  a text that may not be there; texts in a record's fields; the same text written out
  thirty thousand times; lists and records compared for being the same. Every line worked
  out by hand as well.
- `native_joins.bravo`: texts, lists, lists of bytes and of 16- and 32-bit numbers
  gathered a piece at a time, with a copy kept part of the way through (which must stay as
  it was: where something is held twice it's never changed where it lies); joined into
  another name, before a name's own value, onto itself; rows of several pieces, with a
  piece that reads the name it's joined onto; a name handed over to be changed and joined
  onto there; a record's fields; and a piece that fails part of the way along a row, where
  whoever answers the failure must find that nothing of that row had been joined on.
- `native_many_texts.bravo`: the 300 texts.

`bravotest language`, made sure of: 1,091 checks, none failed. The spreadsheet's own check
(586 formulas, 592 fills, 3,103 help answers against the Rust engine, to the bit): none
different; it's what caught the fault above.

### What it changed

Counted first, by the build that counts. The spreadsheet's machine code asked Rust
19,199,822 times in its tool's run and asks 4,023,721 times now. Working the workbook out
220 times with its formulas read (which is what happens after an edit) asked 22,584,692
times and asks 7,695,822: for each going over of 599 formulas, 35,000 askings where there
were 103,000. What's left there, in the order it weighs: a table's entry read (a fifth), a
record, a list or a case made (a sixth), `abs` and a minus sign of numbers (a seventh),
a `try` begun and ended, something put in a table.

Timed on the Pi 4 with nothing else running, by the tools as they were after the fonts
(59ff29f) and as they are now, every timing line there is:

| | The Rust | Bravo before | Bravo now |
|---|---|---|---|
| The spreadsheet's workbook, first time | 3.8 ms | 94.0 ms | 64.8 ms |
| The same after an edit | 3.8 ms | 39.3 ms | 31.7 ms |
| The firmware's methods, all 94 machines together | 3.0 s | 28.1 s | 27.4 s |
| The firmware loaded and started, all 94 | 2.1 s | 18.8 s | 18.5 s |
| The table of what firmware seldom does, its methods | 9.1 ms | 164 ms | 146 ms |
| The songs' tags, 200 songs | 1.8 ms | 66.7 ms | 63.2 ms |
| A key typed, by the keys in Bravo | | 4.57 µs | 4.43 µs |
| 40,000 pieces of eight bytes joined onto a row, one at a time | | 1.5 s | 0.02 s |
| A million of them | | (not waited for) | 0.2 s |

The workbook is a third quicker the first time and a fifth quicker after an edit. The
firmware's interpreter gains 2 to 3%: its askings are records made, not texts. The rest
are as they were, to within what two runs differ by: the folders' listings, files read and
written, the fuzzy matching, the unpacker, scanned pages, the Files window, Settings'
pages, reading aloud, locked drives. And one reads slower, said plainly: a PDF's colour
function takes 4 to 8% longer in this build (2.7, 9.4 and 5.8 millionths of a second
where the build before took 2.5, 8.8 and 5.5), while the processor's instructions for it,
counted, are 0.3 to 0.6% more (1,363.7 million where there were 1,356.1, for the first):
the same work laid out otherwise in memory, which is how two builds of this code have
differed before, by up to 8% either way.

A font cut down for a new PDF joins each shape's bytes on again (it pushed them a byte at
a time while joins copied everything): the same bytes as before.

### In Theos itself

In the ARM test machine (the release kernel, under KVM), with every part's machine code
made again by the new makers: the PDF reader's three pictures of the night before, dot
for dot; the Terminal's `selftest`, which now runs 38 programs with machine code and with
the interpreter alone (the three new ones, and the five of the 27th that weren't in it
yet): 39 lines, every one "the same as the interpreter alone shows", and the shaders bit
for bit; Writer's "Save as PDF", the same 12,587 bytes and the same page shown; and the
Calculator, which is a Bravo program, working a sum out (12 × 34 + 5: 413).

On the emulated PC (the PC's release kernel, every part's machine code made for x86-64 by
the same makers): the Terminal's `selftest`, the same 39 lines, each "the same as the
interpreter alone shows". And as a PC's code in the tool, under emulation (`pcbravo.sh`):
the three new programs, the same lines with machine code and without; the font cutter's
check (968 cuttings), the fonts' and the colour functions', as before.

### Left

What the count says is next, in the order it weighs in the spreadsheet's going over of a
workbook: a table's entry read by a straight call; records, lists and cases made by
machine code; `abs`, a minus sign and rounding of numbers as sums the processor does; a
`try` begun and ended without Rust. And, noted while reading the profile, a loop over a
list of whole numbers as tight as a loop over bytes is.

## Bravo's machine code made quicker, a further step: numbers with a sign read out of bytes, and `machine`'s words reached by their place (2026-12-29, night)

Step (a) of the order in STATUS.md ("a sub-language's word reached by its number, not found
by its name every time"), and the half of it that was left on 27 December: "`signed` and
the other words of `machine` that read bytes".

### `signed` and `signed_big`, the compiler's own

`unsigned(bytes, place, 2)` has been one instruction of machine code since 26 December;
`signed` of the same bytes left machine code, was found by its name, took the bytes out
into a row of their own and read them there. Five more operations (`Si1`, `Si2`, `Si4`,
`SiBig2`, `SiBig4`: of eight bytes a number with a sign is the same bits as one without)
read a number with a sign where the bytes lie: the same load, then the number moved up to
the top of the register and down again with the sign coming in (highest byte first: turned
end for end and moved down the same way). Nothing new in either processor's instructions:
both shifts were there for `shift_left` and `shift_right`. As with `unsigned`, it's only
where the bytes are one of the function's own names and how many is written out as 1, 2,
4 or 8; anything else, and bytes that aren't there, are the word's own Rust's, which says
what it always said. Programs made ready before are made ready again (format 17).

### `machine`'s words reached by their place

A word of a sub-language that isn't the compiler's own code was found by its name, as
text, every time: the sub-language's name compared with four, the word's with up to forty,
and on the way there with a dozen more that only matter to other sub-languages (a file's
name looked over for `store`, a note's for `sound`). `machine`'s words are the ones the
parts are full of. They're reached by their place among the sub-language's words now
(`kit::machine_at`): the places are worked out as Theos is built (`machine_word`: a word
that isn't there stops the build), and where a program calls one, nothing is compared
with anything (`kit_given` goes straight there). Whoever has only a name
(`kit::machine`) finds the place first.

### How fast (Raspberry Pi 5, each three times)

| | Before | After |
|---|---|---|
| Eight million numbers with a sign read out of bytes (`signed` of two, `signed_big` of four, in a loop) | 1.80 s (220 thousand-millionths of a second each) | 0.033 s (4) |
| Four million of a `machine` word that isn't the compiler's own (`div64`) | 0.538 s (128 each) | 0.454 s (107 each) |

So a sixth off every `machine` word that's still asked of Rust, and what's left of such a
word's time (107 of the 128) is not its name: it's leaving machine code, the values handed
over and what's made of the answer. That's the next thing to look at under the profiler
(which isn't on the Pi 5 yet), and it says the same as the 27th did: the words used most
are worth making the compiler's own one at a time. By how often the parts use them, the
next are `bytes_at` (176 places), `bytes_of` (181), `bytes_of_text` (120) and `text_at`
(62), which make a row of bytes or a text: step (c).

The parts read numbers with a sign in fourteen places (the input devices' reports, the
dictation's samples, films' and songs' tables); not all of them write the count out.

### Held to

- **`tests/run/native_signed.bravo`**: every place of a made-up row of 26 bytes read as a
  number with a sign of 1, 2, 4 and 8 bytes, lowest byte first and highest, each held
  against the word's own Rust (asked by handing the count over, which machine code can't
  see through), and the program stopped by bytes that aren't there. What it should show
  was worked out apart, in Python, from the bytes. The suite runs it five ways (with
  machine code and without, kept as bytes and read back, nothing left held, line by line).
- **Everything else**: the whole of `bravotest` on the Pi 5 after each of the two changes,
  1,482 checks, none failed (seven more than that morning: this test's).
- **In the test machine** (ARM under KVM): the Terminal's `selftest`, 48 checks, the new
  program among them ("74 lines, the same as the interpreter alone shows"); the walks of
  the PDF app, Files, Photos and Music.
- **A PC's machine code**: the same `selftest` on the emulated PC (built on the Pi 5, run
  on the Pi 4), after each change: all 48, the new program's 74 lines the same by the PC's
  instructions as by the interpreter. (`bravotest` as a PC's program, by `qemu-x86_64`,
  which checked a PC's code off Theos in December, isn't set up on either Pi.)

## Bravo's machine code made quicker: the profiler and the counting build on the second Pi, and what they say (2026-12-29, late night)

The last step ended with "that's the next thing to look at under the profiler (which isn't
on the Pi 5 yet)". It's there now, and so is what a PC's machine code is checked with.

### The tools, set up without the administrator's password

- **`perf`** (Debian's `linux-perf`, with the two libraries it wants): fetched with `apt
  download`, unpacked with `dpkg-deb -x` into `~/.local/opt`, started by a small script in
  `~/.local/bin`. A person's own programs can be profiled on the Pi 5 as it's set up.
- **`qemu-x86_64`** (Debian's `qemu-user`), the same way; and Rust's
  `x86_64-unknown-linux-musl` target (`rustup target add`). With them `bravotest` is built
  as a PC's program and run here ("A PC's machine code goes through the same checks",
  above, has the commands).
- **The counting build** (`cargo build --features counted --target-dir target/counted`):
  it was always in the repository; it says, as a timing ends, what machine code asked of
  Rust most.

### What they say

**A word of `machine`'s asked of Rust** (four million of `div64`, under `perf`): a quarter
of the time was in `Machine::kit` itself, a fifth in working out what the word is given
(`eval`), a sixth in getting from machine code to Rust (`helped`), a tenth in letting
values go, and under a tenth each in `kit_given` and in the word's own sum. `kit` made a
row of eight places for what the word is given, filled one or two, handed all eight on by
value and let all eight go.

**What machine code asks of Rust most**, in four of the parts' own timings:

| Timing | Askings | The most asked |
|---|---|---|
| A PDF's colour functions (300,000 values) | 2,167,338 | `unsigned_big` with the count not written out: 600,006. A list set to `[]` in a place that held nothing: 400,004. The jumps out of a `when`'s cases and the `return` they go to, walked by the interpreter: 600,068 |
| Input devices' reports (15,000) | 446,477 | `contains` of a list of whole numbers: 87,735. Six lists set to `[]` at the top of every report: 89,861. `unsigned` with the count not written out: 44,538. A small record made: 29,621 |
| A Type 1 font read, its letters' outlines | 229,056 | Things made (a record of two numbers, five times a word; a list of six numbers for a curve): 73,725. A list of bytes added to with no room: 33,199. A sum of whole numbers made a number: 12,476 |
| A TrueType font cut down | 19,265 | `bytes_at`: 8,240. A four-letter name read as a number and compared: 4,370 |

Only `machine`'s words are among them: no other sub-language's word is in a part's loop,
so reaching those by their place too would gain nothing that could be measured.

### Two things done about it, both in the Rust a word is asked through

- **A word of `machine`'s given one to four things** is given a row just that long
  (`Machine::kit`, `machine_given`), not a row of eight.
- **`unsigned`, `unsigned_big`, `signed` and `signed_big` with the count not written out**
  read where the bytes lie; they took the bytes out into a row of their own first.

| (Raspberry Pi 5, each three times) | Before | After |
|---|---|---|
| A `machine` word asked of Rust (`div64`), each | 107 thousand-millionths of a second | 78 (128 that morning) |
| A number read out of bytes, the count not written out, each | 210 | 131 |
| A PDF colour function's value from a table of samples | 3,255 | 2,790 |
| A touchpad's report, five fingers | 9.85 millionths of a second | 9.1 |
| A gamepad's report | 5.75 | 5.65 |

(An exponential and a calculated colour function, which read no bytes: as they were.)

### Held to

- **The whole of `bravotest`** on the Pi 5 with both: 1,482 checks, none failed.
- **A PC's machine code, off Theos, for the first time on the Pis**: `bravotest` built as
  a PC's program and run by `qemu-x86_64` on the Pi 5. The language's checks: 1,112, none
  failed, in ten and a half minutes (the new program of numbers with a sign among them,
  five ways). And four parts' checks: the input devices', the PDF window's (1,500 made-up
  windows), the PDF colour functions' (400 rounds) and the Settings window's (300): all
  as they should be, seven and a half minutes.
- **In the test machine**: the Terminal's `selftest`, 48 checks, as a Pi (ARM under KVM)
  and as a PC (built on the Pi 5, run on the Pi 4); the walks of the PDF app, Files and
  Music.

### What's next, by what the counting says

In the order it weighs, each a piece of step (c) or of "the asking itself":

1. **A list set to `[]` in a place that holds nothing** (the top of nearly every function
   that gives a list back; *done the same night, by the first of the two ways: the next
   section*): Rust is asked to make it. Machine code empties a list where
   it is already; making one needs memory, so either Rust's maker called straight (as
   `maths`'s words are), or one empty list for everybody, held once more, until it's
   added to.
2. **The end of a function whose `when` gives the answer**: the jump out of each case and
   the `return` are the interpreter's (why machine code has left by then isn't looked
   into yet).
3. **A number read out of bytes with the count not written out**: three things handed
   over where an instruction has room for two. Called straight, it would be a tenth of
   the 131.
4. **`contains` of a list of whole numbers**: a loop machine code could make.
5. **Small records and short lists of numbers made**: step (c) proper.

## Bravo's machine code made quicker: an empty list made by Rust's maker, called straight (2026-12-29, last)

The first of "what's next, by what the counting says" above: a name set to `[]` where
there's no list yet. It's the top of nearly every function that gives a list back
(`var out: list of whole = []`), and the interpreter was asked for the whole instruction:
400,004 of the 2,167,338 askings in the colour functions' timing, six at the top of every
input report.

Two ways were open: one empty list for everybody, held once more until it's added to
(nothing made at all, but it changes how every value is counted and what "nothing left
held" means); or Rust's maker called straight. The second was chosen (asked, and
answered: "the direct call first").

### What's made

`straight` (the Rust function machine code calls by an address the `Ctx` keeps, for
comparing two things and joining them) has a thirteenth thing to do: a place that holds
nothing is given an empty list of values, counted as the interpreter counts one it makes
(`run::HEAD` bytes against what the program may make without asking). Machine code for
`name = []` (`empty_here`) looks at what the place holds first: nothing, and it calls
`straight`; a list, and it empties it where it is, as before (held only here, without
much room); anything else, or Rust saying it's more than may be made without asking, is
the interpreter's, as before. Only where the list is of whole numbers, numbers or truths,
which is where machine code was already; a list of texts or records is still the
interpreter's. Nothing in the instructions a program is made of changes, so nothing is
made ready again.

### How fast (Raspberry Pi 5, each three times)

| | Before | After |
|---|---|---|
| A gamepad's report | 5.65 millionths of a second | 5.25 |
| A touchpad's report, five fingers | 9.1 | 8.73 |
| A PDF colour function's value: exponential | 998 thousand-millionths | 922 |
| from a table of samples | 2,790 | 2,605 |
| calculated | 1,980 | 1,905 |

Since that morning: a five-finger touchpad report 9.85 to 8.73, a value from a table of
samples 3,255 to 2,605.

### Held to

- **`tests/run/native_empty_made.bravo`**: functions that begin with an empty list of
  whole numbers, of numbers, of truths and of texts, called 41 times each and what they
  give back added up; three lists made at the top of one function, one never added to,
  one emptied again and again; a list held elsewhere too when it's set to `[]` (the other
  holder keeps what it had); one with much room. What it should show was worked out
  apart, in Python.
- **That it can fail**: Rust's maker made to give a list with one thing in it. The
  program shows it at once, in every list of plain numbers (and not in the list of texts,
  which doesn't go that way).
- **The whole of `bravotest`** on the Pi 5: 1,482 checks before the new program was
  added, none failed; and the language's checks with it, 1,119 (the new program seven
  ways: with machine code as without, kept as bytes and read back, nothing left held,
  line by line, in the standard form).
- **A PC's machine code** (`bravotest` as a PC's program, by `qemu-x86_64` on the Pi 5):
  the language's 1,119 checks, the input devices' and the PDF colour functions': none
  failed.
- **In the test machine**: the Terminal's `selftest`, 49 checks now, the new program
  among them ("11 lines, the same as the interpreter alone shows"), as a Pi (ARM under
  KVM) and as a PC (built on the Pi 5, run on the Pi 4); the walks of the PDF app, Files,
  Music and Settings.

### What it leaves

By the same counting, the next are as they were listed: the end of a function whose
`when` gives the answer; a number read out of bytes with the count not written out,
called straight; `contains` of whole numbers; small records and short lists made. And of
this one: an empty list of bytes (`bytes([])`, which a Type 1 font's reading sets 9,694
times a font) and a list of texts or records still go to the interpreter.

## Scanned pages at the old speed again, and `abs` and a minus sign as sums (2026-12-28, morning)

Two things the night's counting and profiles had pointed at, done once the texts were in;
and one more thing the counting build says, which gives the order from here.

### A scanned page's search goes on from where it was

A page a scanner wrote (Group 4, and Group 3 in two dimensions) is unpacked a row at a
time against the row above: for each run of dots, the next change of colour in the row
above, right of where this row has got to. The part looked for it from the row's first
change every time, as the Rust it was held to does; and where a loop over a list of whole
numbers is 45 of the processor's instructions a round in Bravo's machine code, not the
handful a compiler would write, that search was a quarter of all the time and the reason a
page took three times as long as in Rust.

Where this row has got to never goes back on a page that isn't damaged, so every change
already passed stays passed: `fax.bravo` now keeps how far along the row above it had
looked and goes on from there. If this row does go back (a damaged page can make it), it
looks from the beginning again, so what's found is what was always found, for any page.

Held to the Rust as before (`bravotest fax`): 1,500 pictures packed three ways, whole and
damaged, unpacked 81,000 times, every dot the same. Mistakes planted in the new lines
(`mutate_fax_from.py`): eight, of which the five that change anything are caught, the
ones about going back among them (so damaged pages do go back, and it's tried). The three
scanned test PDFs are drawn the same pictures by `pdftest` with the lines as they were and
as they are.

Measured on the Pi 4 with nothing else running, by the same tool with the part as it was
and as it is:

| A page of 1728 by 2200 dots | The Rust | Bravo before | Bravo now |
|---|---|---|---|
| Group 4 (what scanners write) | 117 ms | 356 ms | 127 ms |
| Group 3, two dimensions | 157 ms | 331 ms | 160 ms |
| Group 3, one dimension (no such search in it) | 291 ms | 266 ms | 266 ms |

A scanned page costs what it cost before it moved to Bravo, to within a tenth. This one
was the part's own doing, not the compiler's: the loop over a list of whole numbers is as
long as it was, the page only goes round it far fewer times.

### `abs` of a number and a minus sign before one

A seventh of what the spreadsheet's going over still asked Rust for (above) was `abs` of
a number and a number with a minus sign before it: each an expression handed to the
interpreter. They're two more of the sums that have a number on one side only
(`Op::AbsN`, `Op::NegN`): the interpreter does them as instructions, and machine code in
one of the processor's own each (the sign's bit taken off, or turned over, whatever the
number is: nought with either sign, infinity, what isn't a number). A kept program's
format is 16.

One thing the first try of it got wrong, found by the list of instructions that have no
machine code (`COVER=1`), not by a check: a name that a function which can fail was
written into is known to the maker only as "a plain thing or nothing", not as a number,
and for those the new instructions had no machine code, where the expression they
replaced had been asked of Rust without leaving machine code: one function of the
engine's had gained a way out. Now, where what's known isn't enough, the code looks at
what the place holds as it runs, and only something that isn't a number goes back to the
interpreter (which says what's wrong with it, as before). The same would serve the other
sums whose side isn't sure (below).

`tests/run/native_signs.bravo` holds them to the interpreter and to the tool before the
change on every kind of number, by the numbers' own bytes: nought and minus nought, the
smallest and biggest, infinity both ways, what isn't a number with its sign taken off
(with its sign turned over it depends which sign the processor gave it, as found on the
27th, so that isn't shown), and numbers that come from functions that can fail, some of
which did. `bravotest language`, made sure of: 1,098 checks, none failed. The
spreadsheet's own check: none different.

What it changed: the spreadsheet's going over of its workbook asks Rust 6,384,639 times in
220 goes where it asked 7,695,822 (29,000 a go where there were 35,000), and takes 64.3
thousandths of a second the first time where it took 65.0, and 31.1 after an edit where
it took 31.9: a hundredth or two, since what's saved is the cheapest kind of asking. (The
workbook the tool tries has statistics in it that take `abs` a great many times; a
household's sums would gain less.) Of the engine's 34,769 instructions, 1,459 have no
machine code now; there were 1,802 before the texts and 1,474 after them.

### What the interpreter still carries out, counted

The build that counts (`--features counted`) says one more thing since this morning:
every instruction the interpreter carried out itself in a function that has machine code
(lines beginning `walked`), because machine code has none for it or had left just before
it. For the workbook gone over 220 times that's 1,084,064 instructions, 4,900 a go, beside
the 29,000 askings: a function's `return` reached after a way out, a call that hands
something over to be changed where the maker couldn't see it through, a failure, and the
instructions after a sum whose side isn't known to be a whole number until it runs.

And where the time of that going over is now, by the profile (every sample's chain
summed by what stands above it):

| Where | Share of the time |
|---|---|
| What machine code asks Rust for (the 29,000 askings a go) | 39% |
| Machine code itself | 22% |
| The interpreter with no machine code above it | 18% |
| The tool around it, and the Rust engine it's compared with | 13% |
| Comparisons, joins and `maths`'s words called straight | 8% |

The interpreter's 18% is mostly its own loop (7%), a failure carried back to the `try`
that answers it and the frames between emptied (3%), and values let go of and held again
around those. Failures are common in this engine by the way it's written: its three files
ask each other for a formula's function in turn, and a file whose function it isn't says
so by failing (291 times a go, by the count), besides the formulas of the tool's workbook
that end in an error on purpose (199 a go).

### In Theos itself

In the ARM test machine (the release kernel, under KVM), with every part's machine code
made again by the makers as they are now: the Terminal's `selftest`, which runs 39
programs now (the signs' is the new one): 40 lines, every one "the same as the interpreter
alone shows", and the shaders bit for bit; the three scanned test PDFs opened in the PDF
reader and drawn, to the eye what `pdftest` draws of them (and dot for dot what the run
before the last change to the makers showed, but for the clock); and the Calculator, a
Bravo program that takes `abs` of every answer before it shows it, working 12 × 34 + 5
out: 413, the picture it showed after the texts, but for the clock.

On the emulated PC (the PC's release kernel, the same makers' x86-64 code): the Terminal's
`selftest`, the same 40 lines, each "the same as the interpreter alone shows". And as a
PC's code in the tool, under emulation (`pcbravo.sh`): the signs', the texts' and the
joins' programs, the same lines with machine code and without; and the scanned pages'
check (5,400 unpackings with the new lines, and 3,240 more once the last of the makers'
changes was written).

### Left

By the count and the profile together, for the spreadsheet's going over, in the order
they weigh: a table's entry read (a quarter of what's still asked: a straight call would
do it, with one thing to mind, that the table isn't held by a working place when it's
next changed, or the whole table is copied); records, lists and cases made (a fifth); a
`try` begun and ended, and a failure carried back to it, without the interpreter (a tenth
of the askings, and the larger part of the interpreter's own share); the sums whose side
isn't sure looked at as they run, as `abs` is now. And, for other parts, the loop over a
list of whole numbers that the scanned page no longer leans on.

## A try on the laptop: started by UEFI; Photos stopped, the menu's box to type in, and what the second screen's engine drops (2026-12-28, midday)

The stick came back from the Latitude E6530 with build 1293 (the morning's) and four things
said: Photos failing, the menu's box to type in closing the menu when clicked, a blue box
with Secure Boot on, and the second screen. The log on the stick is of its last start
there, in which Theos was installed onto the laptop's own disk: nothing of Photos or of
the menu's search is in it, so those two were found in the test machines.

### What the log says went right

- **The laptop started Theos by UEFI, for the first time** (`theos: started by UEFI,
  Secure Boot off`): every start logged before was by its BIOS, and by UEFI it had shown a
  lit black screen. The loader was made safe for old firmware on the night of the 23rd;
  what in it the laptop needed still isn't known, only that it starts. The new start was
  counted and proved (`starts: on trial (Try 1)`, then `boot/starts.txt says good`), in 3.6
  seconds from the loader, 26 from the power button.
- **The look for a newly plugged-in monitor no longer holds the desktop up**: `nothing in
  14 us`, `nothing in 3007 us`, where it had stalled 90 thousandths of a second every four
  seconds (mended on the 23rd, untried until now).
- Theos was installed from the stick onto the laptop's disk: 159 files copied, none
  failed, three big ones left for later.

### Photos stopped: a photo decoded on another core asked one of Theos's parts

In the ARM test machine, on a library whose thumbnails weren't remembered:
`user: Photos stopped: a part of its shared work asked for something parts may not (call
75)`. Photos makes its thumbnails several at once, a photo to a core, as shared work; the
decoder asks which way up a photo is; and since 21 December that reading is one of Theos's
parts in Bravo, which an app asks Theos for (call 75). An app's shared work could ask
Theos for the time, for memory and to write in the log, and nothing else: so Photos was
stopped at its first new thumbnail, for a week. It showed only where thumbnails had to be
made (a library seen before has them remembered), which is why a stick that had been to
the laptop before went on showing its photos, and why none of the checks told: none opens
Photos on a library it hasn't seen, on more than one core.

Mended in Theos, not in Photos: an app's shared work may ask the same functions of Theos's
parts that the app's own turn may (those that only work values out: `PARTS_FOR_APPS`),
answered on the core that asks (`user.rs`). And so that a part has the same room wherever
it runs, a PC's other cores have stacks as big as the first core's, a megabyte each (they
had 64 KiB, made by Theos as it starts them; a Raspberry Pi's already had a megabyte, from
the boot loader). The stacks are made once and kept: a new one was made for every core at
every waking from deep sleep, and the old never given back.

`tools/appcheck.sh` is new, for before a new Theos goes onto a stick: each of the apps a
person opens first, opened once in the test machine on a fresh copy of a library with
photos, songs, films and books in it, and the log read for an app that stopped, a fault,
or a line that should be there and isn't.

### The menu's box to type in

Whatever is typed with the Applications menu open goes into the box at its top, clicked or
not; but a click on the box closed the menu, as a click on any empty part of it does. Now
a click there leaves the menu open, and the mark where typing goes is in the box from the
first, so it says of itself that it's ready. (On a touch screen with no keyboard the box
still wants the on-screen keyboard brought up beside it: not done.)

### The log, saved by itself when an app stops

Asked the same day: is there a crash log that can be made and saved when testing. There
was the log saved by hand (F12, then S: `THEOSLOG.TXT`) and the one Theos leaves when it's
turned off or restarted from its menu (`LASTLOG.TXT`); neither was any use for Photos,
which was stopped in a start that ended some other way, and whose words ("a part of its
shared work asked for something parts may not") were only ever in memory.

Now, when an app stops working and is closed (one of Theos's own that failed or never ended,
or one that runs separately and was stopped), the log is saved at that moment as
`STOPPED.TXT`, with everything F12 then S saves beside it, on the drive Theos started from;
and, started from the computer's own disk, on a Theos stick too if one is plugged in. The
notice that says the app was closed ends "Log saved: STOPPED.TXT." A start from the stick
brings an installed Theos's `STOPPED.TXT` over as `DISK-STOPPED.TXT`, as it does its other
two logs; `tools/update-stick.sh` keeps a copy of all of them.

What it doesn't cover: Theos itself failing (the red screen: nothing can be trusted enough
to write to a drive then, so a photo of it is still the record), and a computer that's
switched off by its button with no app having stopped. And one risk taken knowingly: work
that failed inside Theos is abandoned where it stood, with any lock it held still held, so
a save right after it could wait for ever on such a lock, as a save by hand could.

### The second screen: what the engine keeps and what it drops

The laptop's HDMI socket is the NVIDIA chip's, whose display engine has refused every mode
change since 6 December as "invalid state" (code 0x0e). Since the 17th Theos has asked
each head first whether it keeps a timing it's sent, and went on when the head kept its
pixel clock and its raster's size. This log has, for the first time, everything the head
held when the change was refused, and the register dump beside it:

| Sent to the head | What it held of it, at each of the six tries |
|---|---|
| The pixel clock; the raster's size; how long the blanking lasts; the picture's format and the name of its memory; the cursor's control; the viewport's size in | kept |
| Where the raster's sync ends, where its blanking ends and where it starts | dropped: it held what it starts with (1, 0; 3, 1; 4, 3) |
| The picture's place and its size; the viewport's two sizes out; what the base channel may show | dropped |
| The picture's pitch | dropped, until the fifth try (the first after the base channel was started), then kept |

A raster 2200 by 1125 whose blanking starts at 4 and ends at 3 agrees with nothing, and
"invalid state" is what an engine would say of it. So the question was never the update:
it's why the head drops some of what it's sent, and what makes it keep them (one of them
it did start keeping, once the base channel ran). The dump has one more thing to say: the
head's pixel clock generator had never been set (its register still holds what the chip
starts with; nouveau sets it in the middle of the mode change, at the engine's asking).
Values that belong to the part of a head that runs on the pixel clock may want that clock
running to be taken. That is a guess. Setting the clock beforehand was already one of the
things Theos tries in turn; but it stopped at the first where a head "kept its timing",
and by the clock and the size alone that was the first.

Changed (`evo.rs`):

- A head counts as keeping its timing only with all five kept (the clock, the size, the
  three places), so the things tried in turn go on past the first: the cursor channels
  started, the display taken from the chip's VGA side, **the pixel clock set**, the base
  channels started.
- After each of them the head is sent everything the mode change will send it (no output
  attached, nothing updated), and what it holds of each is said in the line the refusals
  already had (`head 0 (sent, being put together/in use): ...`): which settings each thing
  makes it keep is then in the log, not only the timing's.
- If none makes it keep its timing, what the raster's registers take is tried five ways
  and said (each value in a command of its own; from the last back to the first; a small
  raster that agrees with itself; one a single step from what the engine starts with; the
  mode's own again), which tells whether the engine takes no such value just now or turns
  these ones down.

The longest way through all of that fills 2,780 of the 4,044 bytes the engine's command
buffer has.

`tools/nvtest` holds the driver to a pretend engine that does what the laptop's did (keeps
the clock and the size, drops the three places until one more thing is done, refuses an
update with such a raster in the laptop's own words): 41 checks with the laptop's VBIOS,
none failed (36 before). What the pretend engine wants there is whatever the check says;
what the real one wants only the next log can say. If it lights nothing, the register dump
from Linux is the way on, and `nvdump.py` is on the stick's boot partition for it (as
`docs/real-pc-guide.md` asks a person to put it).

### The blue box with Secure Boot on

It's shim's ("Verification failed: (0x1A) Security Violation"), and it is the one question
a PC asks once for each boot loader of Theos's it hasn't met: the stick's loader was
replaced on the 23rd, and this laptop had not been asked since. The stick's
`THEOS-SECURE-BOOT.efi` is the loader it carries, byte for byte (checked on the stick), so
the steps in `docs/real-pc-guide.md` accept it: Enter, any key within ten seconds, "Enroll
hash from disk", the stick, that file, Continue, Yes, Reboot. The disk Theos was installed
onto carries the same loader, so the one approval serves both.

### Noticed, not changed

- A Theos installed from a stick takes the stick's own logs with it (the whole boot
  partition is copied), and the next start from the stick brings them back as
  `DISK-LASTLOG.TXT`, as if the installed Theos had written them. They're written over at
  the installed Theos's first shutdown.
- Once, just after the first click, Theos was busy for 0.68 of a second "on the desktop's
  small jobs" (the first write to the stick, or the disk asked for its health: the log
  doesn't say which).

### Held to

- **Photos**, in the ARM test machine (the release kernel under KVM, four cores) on a
  library whose thumbnails weren't remembered: stopped before, with the words above; after,
  26 photos decoded four at a time, `all photos loaded`, and one opened. On the emulated PC
  (the PC's release kernel, four cores) the same, and once more with apps' memory kept
  apart from Theos's as the laptop keeps it (boot word `pti`).
- **`tools/appcheck.sh`** on the ARM build: 15 of 15 apps as they should be; and its search
  finds the stop in the log of the morning's failing run.
- **The menu's box**, in both machines: clicked, the menu stays; "calc" typed finds the
  Calculator; Enter opens it.
- **The log saved when an app stops**, on the emulated PC started from a stick image made
  of the stick's own boot loader and the new kernel, with the Calculator made to fail
  (`failtest=fault:Calculator`): `user: Calculator stopped: it used memory that isn't its
  own ...`, `diagnostics: Saved STOPPED.TXT on the Theos stick`, and the file in the
  stick's root folder afterwards, the stop's own line near its end.
- **The second screen's driver**: `tools/nvtest`, 41 checks, none failed. On the chip itself
  nothing can be tried here.
- **Secure Boot's approval**, in the test machine with Secure Boot on and Microsoft's keys,
  from a stick image of the stick's own shim, key manager, boot loader and kernel (build
  1293): the blue box, the guide's steps, a restart, then `theos: started by UEFI with
  Secure Boot on (the kernel's signature checked)` and the desktop.
- The language's and the parts' suite wasn't run again: nothing it holds was changed (no
  Bravo, no part).

## The second screen lit on the laptop, with rows of older pictures left in it; blank pages in the PDF app (2026-12-28, afternoon)

The stick came back a second time that day, with build 1299's log and a photo of the HDMI
monitor: lit, the desktop on it, and streaks of other pictures all through it.

### What this log says went right

- **Secure Boot on**: `theos: started by UEFI with Secure Boot on (the kernel's signature
  checked)`, after the one approval of the stick's boot loader.
- **The Terminal's `selftest`** on the laptop's own processor: forty lines, every one "ok":
  the 39 programs the same with machine code as by the interpreter alone, and the shaders
  bit for bit.
- **Writer's "Save as PDF"**: `parts: ttf ready in 155 us`, then `Writer: saved new
  "Untitled.pdf" (9818 bytes)`: the font cutter in Bravo, asked for by an app, on a PC.
- **The HDMI monitor lit**, on the NVIDIA chip, for the first time since the work on it
  began on 3 December: `head 0 as it is after start-up: it keeps its timing`, the three
  supervisor requests, `HDMI 1: lit, 1920x1080 at 60.00 Hz, and the desktop can draw to it
  through BAR1`, `theos: second monitor "ASUS VG249" (1920x1080): showing the desktop`.
  Mirror and Extend, and which screen is the main one, were changed in Settings and taken.

### Why it lit

The head kept all of its timing at the first asking, where that morning it had dropped
where the sync and the blanking lie. One thing was different in what it was sent: the
raster's four values (size, sync end, blanking end and start) went in one command, the
first time the head heard of a raster at all. Until then the check sent the size alone
first, and the rest came later with the mode. So the likeliest reading, and only that: a
head given a raster's size by itself holds the places it already had against the new size,
finds they don't fit, and from then on takes no others. None of the things tried in turn
was needed; they and the five ways of handing the raster over stay, for a chip that wants
them.

### The picture on the monitor

The photo shows the desktop right in the large (the sky, the trees, the taskbar's place)
and wrong in the small: dark streaks along rows, and pieces of the taskbar several times
over at different heights. Those are older pictures: rows that were written once, changed
since, and never written again on the monitor. Theos sends a screen only the rows that
changed, so a row that doesn't arrive stays wrong until it changes again. Two things could
lose them, and the log can't say which:

- **What's written through BAR1 doesn't all reach video memory.** Theos mapped the
  picture by 4 KiB pages (2,025 of them), written across by eight cores at once; nouveau
  maps video memory that's lined up for it by the chip's big pages (64 or 128 KiB), a few
  dozen for a picture. A chip never started by its firmware may not take a write that
  misses its table of pages.
- **The record of what changed missed rows.** A second screen showing the same as the
  first is sent by the first screen's record of changes, and on this laptop the first
  screen goes by the graphics chip's blitter, a pairing no computer had had before.

Changed, so that the next log says which and the likelier is mended:

- **BAR1 by the chip's big pages**, and both ways tried each time the monitor is lit: a
  whole picture of made-up pixels written through BAR1 on every core, as the desktop
  writes, and read back through BAR0, then the test picture written back the same way.
  How many pixels of each didn't arrive is said for the small pages and for the big, and
  the big are used unless they lose more.
- Whether what's written **waits to be flushed** is looked at with one pixel (read back
  before a flush and after); where it does, the desktop flushes after each picture.
- **The test picture stays four seconds** before the desktop is drawn there: a picture
  put into video memory directly, so a person looking can tell whether the way from memory
  to the glass is right by itself.
- **`NVFB.BIN`** is saved with the diagnostics: the lowest quarter of what the monitor's
  picture holds at that moment. Beside a photo, it says whether what's wrong is in the
  picture or after it.
- **A mirrored second screen is compared whole every 32nd picture**, not every 256th, and
  says in the log if the record had missed rows (`display: the change map missed ...`).

`tools/nvtest`'s pretend chip maps BAR1 either way and can be told to lose a word in a few
hundred through the small pages, or to have no big pages: 45 checks with the laptop's
VBIOS, none failed (41 before).

### Blank pages in the PDF app

Asked for with the photo: a new PDF should begin with a blank page, and more should be
addable. "New empty PDF" made a PDF with no page at all, in which nothing could be done
until another PDF or photos were added. Now it begins with one blank sheet of Letter paper
to write, draw and sign on, and **Add page** puts another after the page in view, lying as
that page lies. If the first thing done in a new PDF is to add a PDF or photos, they take
the untouched blank page's place.

A blank page is kept as a photo page whose photo is one white dot (the pages of photos are
the only ones the editor makes itself), so the saved PDF's program in Bravo is as it was.
This much is Rust, in the app's window, which hasn't moved to Bravo yet; a blank page can
be a page of its own kind when it does. It's Letter whatever the other pages are.

### Held to

- **The second screen's driver**: `tools/nvtest`, 45 checks, none failed. On the chip
  itself nothing can be tried here: every line above about what the next log shows is what
  the code does, not what the laptop did.
- **The PDF app**, in the ARM test machine at 1600 by 900: a new PDF opens on a blank
  page; "Add page" twice makes three; words typed on the third; saved. The saved file read
  by another program (poppler): three pages of Letter paper, the first two wholly white,
  the words on the third.
- **`tools/appcheck.sh`** on the ARM build, the PDF app added to its fifteen: 16 of 16 as
  they should be.
- **The emulated PC** (the PC's release kernel from the same source): started, the PDF app
  opened, a new PDF on its blank page.
- The language's and the parts' suite wasn't run again: no Bravo and no part was changed.

### Asked the same day: could the blue box of Secure Boot's approval never show

Not by anything Theos does before it's approved: the approval is the firmware's and shim's
way of making sure a person at the computer agrees to a boot loader Microsoft hasn't
signed, and a way round it would be a hole in Secure Boot. What can be had:

- **Already so:** installing Theos from an approved stick asks nothing more (the disk gets
  the same boot loader), and a new Theos asks nothing (only a new boot loader does).
- **Once for each computer, for good:** approve Theos's signing key instead of one boot
  loader's fingerprint, so later boot loaders need no approval. Shim then wants the loader
  to have what it starts checked through shim, which only knows Windows-style files:
  Theos's loader would hand shim a small signed file that names the kernel's fingerprint,
  and check the kernel against that. A piece of work in the loader and the image tools,
  with one more approval on each computer the day it lands.
- **Never:** a boot loader of Theos's signed by Microsoft (through the shim review that
  Linux distributions go through, or its own signing account). Not something done from
  this desk; the loader is written so that it could be (its licence, its SBAT section).

## The save to the stick that couldn't, the screens dragged into place, the recommended resolution, and the monitor's picture looked at from inside (2026-12-28, later afternoon)

A third time that day the stick came back, with two photos and nothing new on it: the
installed Theos (build 1303, updated from the stick) had been asked to save its log and
said `diagnostics: to USB: This drive is read-only`.

### The save to a stick, from a Theos on the computer's own disk

F12, then S, on a Theos started from the disk, saves on the disk and on a Theos stick or
USB drive too. On the drive, a file of the same name already there was taken away first
with the call that takes files away on exFAT; a Theos stick's boot partition is FAT32, where
that call answers "read-only". So the save worked on a stick that had never been saved to,
and failed on every one that had: since the day it was written (12 December), and never
seen, because it was first tried on a real computer today. FAT has its own taking-away,
which the same save already used when Theos runs from the stick; now it's used here.

What the laptop saved that time is on its disk. A start from the stick brings an installed
Theos's logs over as `DISK-...`; the chip's registers and the picture's memory saved beside
them come too now (`DISK-NVREGS.BIN`, `DISK-NVFB.BIN`).

### The Display page: screens dragged to where they stand

Asked for: put the monitors in place by dragging them, and keep buttons only for which is
the main one and whether they mirror or extend. The page had a picture of the two screens
(pressing one made it the main one) and under it four rows: how they're used, which is the
main one, which side the second is on, and how the two line up. The last two rows are
gone. With the desktop across both, a screen in the picture is picked up by pressing it and
follows the pointer; a pale shape shows where it would come to rest; let go, it's put on
the side of the other screen it was left on (left, right, above or below, whichever it's
furthest out on for its size) and lined up the nearest of the three ways (tops, middles or
bottoms; or left edges, middles, right edges). Let go where it was pressed, it's made the
main one, as before. The settings kept are the ones there were (a side and a lining-up), so
nothing else changes.

The page is the part in Bravo (`settingsui.bravo`): the two rows out, a line under the
picture saying what to do. Following the pointer is the window's own code, in Rust with the
rest of its presses (`settingsui.rs`: `ScreenDrag`), which the desktop hands the pointer to
while a screen is held.

### The monitor's picture, looked at from inside

The afternoon's photo of the HDMI monitor: Theos's test picture clean for its four seconds
(said by the person looking), then the desktop wrong again, and differently from before:
the taskbar five times across at one height, the trees' outline five times, rows streaked.
What the two ways of mapping lost was in the log, and the log was what couldn't be saved.

So nothing is changed in how the picture is made, and one thing is added so that the next
log settles it whatever the monitor shows: a few times in the monitor's first minute, its
memory is read back (through BAR1, and through BAR0, the way the test picture goes in) and
held against what the desktop last sent it, pixel for pixel. The log says how many pixels
differ each way, and of the rows that differ, how many are what was sent so many columns
along (a row turned round on itself, which is what the photo looks like) or are a row some
rows away, or are like neither (`nvidia: the monitor's picture against what the desktop
sent it ...`). If the memory is what was sent and the monitor still shows otherwise, the
fault is after the memory, in how the engine reads the picture out, and not in how Theos
writes it.

### The recommended resolution, to start in

Asked while this was being done: start at the recommended resolution by default. With no
resolution chosen, Theos showed the desktop at whatever the firmware had started the
screen in. That is normally the monitor's own, but not always. Now, with none chosen:

- where Theos switches the card itself (virtual machines' cards), the desktop is at the
  monitor's own resolution from the first;
- elsewhere, if the firmware started the screen smaller than the monitor's own and offers
  that, it's written into the boot settings for the next start, as a resolution being
  tried like any chosen in Settings: that start asks "Keep this resolution?", and goes
  back if nobody answers. A note in the boot settings says it's been done, so it happens
  once, and a person who goes back isn't asked again at every start. A notice says so.

The first start on such a PC is still in the firmware's size: to start in the monitor's
own from the very first is the boot loader's to do, which is for the next time the loader
changes. On the Latitude E6530 the firmware starts the panel at its own 1920 by 1080, and
nothing changes there.

### Held to

- **The save**, on the emulated PC started from a disk image (the stick's own boot loader
  and the new kernel on an internal drive) with an ordinary FAT32 stick plugged in that
  already held a `THEOSLOG.TXT` and a file of its owner's: F12, then S: `diagnostics: Saved
  THEOSLOG.TXT on USBSTICK (and on this computer's disk)`; on the stick afterwards the new
  log (8,376 bytes) where the old one's 26 were, and the other file as it was.
- **The Display page**: `bravotest settings`, the part against its reference with the rows
  gone from both: 33,000 windows of every page, 2,285,988 things on them, the same. On the
  emulated PC with two screens (the firmware's second one): the second screen dragged to
  the left of the first and let go (`screens: Extend ... first Some((1280, 16, 1024, 768)),
  second Some((0, 0, 1280, 800))`), dragged above it (`desktop 1280x1568 ... first
  Some((128, 800, ...))`), and pressed without moving (`main screen 2`); the pictures taken
  while it was held show it under the pointer and the pale shape where it came to rest.
- **The monitor's memory against what was sent**: `tools/nvtest`, 45 checks, none failed,
  with the new look built in; what it says can only be seen on the laptop.
- **The recommended resolution**: read, not run where it matters: the test machines'
  firmware starts at the monitor's own already, as the laptop's does.
- **`tools/appcheck.sh`** on the ARM build: 16 of 16 apps as they should be.
- The language's and the parts' whole suite wasn't run: the one part changed was held to
  its reference by its own check.

## The second screen's five copies and the chip's two orders of memory; the Terminal's tests listed and found (2026-12-28, evening)

The stick came back a fourth time that day, with a log this time (build 1307) and, a few
minutes after, a film of the HDMI monitor as Theos lit it, 24 seconds long. The film settled
in ten minutes what three logs hadn't.

### What the log says went right

- **The save to a stick from a Theos started off the disk** (mended that afternoon):
  `diagnostics: Saved THEOSLOG.TXT, FWEDID.BIN, NVVBIOS.ROM, NVREGS.BIN, NVEDID4.BIN,
  NVFB.BIN on THEOSBOOT (and on this computer's disk)`, on a stick that held a log already.
- **Display's screens dragged into place**: the settings change side four times, the
  desktop following each time (3840 by 1080, then 1920 by 2160, and back).
- Photos opened on the installed Theos, in 163 thousandths of a second. It had its
  thumbnails remembered, so the mending of that morning (a photo decoded on another core)
  still hasn't been seen on the laptop itself.
- The Wi-Fi joined the house's network by itself and found its printer.
- The Terminal was opened, 103 turns were taken in it, and it was closed: looking for the
  tests, which `help` didn't mention. That is the second half of this section.

### What the log didn't say, and why

Two things were put in that afternoon to say whether the monitor's memory holds what the
desktop sent. Neither did:

- **The comparison never ran.** It was set going where a monitor is lit after the desktop
  has started. On the laptop the monitor was lit before the desktop was ready, the desktop
  took it as it started, and nothing set the comparison going. In the test machines the
  order is the other one. My miss: the two ways in weren't both thought of.
- **`NVFB.BIN` was one colour**, all 518,400 pixels of it: the lowest quarter of the
  "Shutting down" message, which is what the monitor held when the last log was saved. As
  it should be, and no use.

And the check that was there said the wrong thing, in good order: `a whole picture written
through BAR1 by 4 KiB pages on 8 core(s): 0 of 2073600 pixels didn't arrive`, then `by 64
KiB pages ...: 1944064 of 2073600 pixels didn't arrive (the first at row 0, pixel 256: wrote
0x3779b101, video memory holds 0x779b1001)`, so `BAR1 is used by 4 KiB pages`.

### What the film shows

Held against the log's lines, second by second:

| In the film | What Theos was doing | The monitor shows |
|---|---|---|
| 8.0 s | lit; the test picture was written through the BAR0 window before | five copies of the test picture side by side, rows mixed |
| 8.5 to 9.5 s | the made-up picture written through BAR1 by 4 KiB pages | noise, as it should |
| 10 to 14.5 s | the test picture written back by 4 KiB pages | the five copies again |
| 15 to 17.5 s | the made-up picture by 64 KiB pages | noise |
| 18 to 21.5 s | the test picture written back by 64 KiB pages | **the test picture, right** |
| 22 s on | the desktop, drawn through BAR1 by 4 KiB pages | five copies of the desktop, rows mixed |

So the one way the log called wrong is the one way the monitor shows right. The check read
every picture back through the BAR0 window and took that reading as what is in the
picture's memory. **The display engine reads that memory in another order than the BAR0
window does**, and BAR1 by the chip's big pages goes by the engine's order; BAR1 by small
pages goes by the window's.

The two orders can be worked out from the one line of the log. A made-up pixel's value says
which pixel it is, and `0x779b1001` is pixel 4096's: with the big pages, what's written at
byte 16,384 of the picture is found by the window at byte 1,024. And 1,944,064 of 2,073,600
is fifteen in sixteen, to within 64 pixels. Both fit one rule: **inside each 64 KiB, the
kibibytes change places; the one numbered n (0 to 62) one way is the one numbered 4n mod 63
the other way** (16 goes to 1; four of the sixty-four stay where they are, which is one in
sixteen). Worked out for a picture 7,680 bytes a row, that rule puts the picture's left edge
on the monitor at columns 0, 384, 768, 1,152 and 1,536, each on every fifth row or so:
which is where the film has the test picture's white edge, five times. So the rule is
right for the whole picture, not for one pixel.

Why the chip has two orders isn't known here. Nouveau always maps a picture by big pages
and never looks at one through the BAR0 window, so it would never meet the other.

### What I had wrong before, said plainly

- After the second try: "what's written through the chip's second window doesn't all
  arrive". It all arrived, in an order the engine doesn't read.
- After the third try: "the test picture is clean, the desktop wrong". The clean test
  picture that was seen was the one written back through the big pages at the end of the
  check, a moment before the desktop took the monitor through the small ones. The first
  test picture, written through the BAR0 window, was as wrong as the desktop: it was on the
  monitor for half a second.
- The rule "use the way that loses least" then picked the wrong way every time it ran.

### Changed (`src/nvidia/evo.rs`)

- **BAR1 is mapped by the chip's big pages** (64 KiB on this chip, 128 where the chip is
  set so), which is what the desktop then draws through. Small pages only where a pixel
  written through the big ones doesn't arrive at all, and the log then says a picture may
  be shown cut up.
- **The test picture is written through BAR1**, as the desktop's pictures are, once BAR1
  shows the memory. Before the monitor is lit the picture's memory is made one plain colour
  through the BAR0 window (one colour is the same in any order), so that is what a monitor
  shows for the moment between.
- The two-way trial with its made-up picture is gone (some four seconds of noise on the
  monitor at every lighting, by the film), and so are the comparison that never ran and
  `NVFB.BIN` (two megabytes more written to the stick at every save of the log).

All of this is Rust, in a driver that will move to Bravo with the other graphics chips'.
The kernel's Rust is 188 lines shorter for it.

`tools/nvtest`'s pretend chip is the laptop's now: its engine reads the picture's memory
by the rule above, and so does its BAR1 when mapped by big pages. The checks ask what the
pretend *monitor* shows, pixel by pixel at places the two orders put differently, where
they asked what the window reads; and one check holds that, mapped by small pages, the
pretend monitor shows the picture cut up, as the laptop's did (so the check above it can
fail). 45 checks with the laptop's VBIOS, none failed.

**Not tried on the laptop yet.** What the next try should show: the monitor one dark colour
for a moment, then the test picture, right, for four seconds, then the desktop, right. In
the log: `nvidia:   BAR1 at 0xe0000000 (256 MiB) by 64 KiB pages: ...` and `nvidia:   the
test picture, written through BAR1, stays for 4 seconds; then the desktop is drawn there`.

### The Terminal's tests, listed and found

Asked with the stick: something in the Terminal for organising and finding the test
scripts, and in `help`. The Terminal had one word for them, `selftest`, which ran all 46
and which `help` never mentioned.

Now:

- **`tests`** lists them in groups, with how many each holds and what it holds Theos to:
  `limits` (6: programs that must be stopped), `machine` (39: machine code against the
  interpreter alone) and `shaders` (1). **`tests machine`** lists a group's tests, each with
  its number. **`tests find words`** (or `tests words`) lists the tests with those words in
  their names.
- **`test`** runs them: `test all`, `test machine`, `test 12`, `test 7 9 12`, or `test
  texts joined` for every test with those words in its name. Each says `ok` or `FAIL` as
  before, and a last line says how many checks were as they should be.
- **A person's own**: Bravo programs put in a folder called Tests, at the top of Theos
  storage, are listed as the group `yours`, numbered after the Terminal's, and `test` with
  one's name or number runs it, as `run` would.
- `help` lists both words and says so in its last two lines. `selftest` and `selftest
  shade` still do what they did.

**The listing, the finding and the picking are a Bravo program**
(`tools/bravotest/tests/used/terminal_tests.bravo`, 289 lines, kept with the language's own
tests the way the 39 machine-code programs the Terminal carries are). The Terminal's Rust
hands it the tests' names, the person's programs' names and the line typed, shows what it
shows and runs what it picks: about 95 lines of Rust that weren't there, said plainly, in
an app that is itself still Rust.

What it doesn't do: a person's own programs are run one at a time and get no `ok` or
`FAIL` of their own (a program that stops says where, as with `run`); the checks Theos
makes of itself as it starts (the boot words `selftest=...`) can't be asked for from the
Terminal; and Tab doesn't finish a test's name.

### Held to

- **The finder**, off Theos: `tools/bravotest/tests/run/terminal_tests.bravo` asks it 25
  lines with a made-up set of tests (every way of listing, finding and picking, a number
  that isn't there, words nothing has, capitals and stray spaces, with and without programs
  of one's own) and holds all it says to the file beside it; with the suite's other checks
  on it (the same with machine code as without, kept as bytes and read back, nothing left
  held, the standard form). The whole suite with it: 1,469 checks, none failed (1,462
  before, and these seven).
- **In the test machine** (ARM under KVM): `help` shows both words; `tests`, `tests
  machine`, `tests find texts` (6 found); `test texts joined` ran two and said `all 2 checks
  as they should be`; `test limits` ran its six; `test 46 3` ran the shaders and one of the
  limits. With three programs copied into a folder Tests: listed as 47 to 49, `test hello`
  and `test 48` ran it, `test broken` said the two things wrong with that program, `test
  yours` said they're run one at a time; `selftest shade` as before.
- **The second screen's driver**: `tools/nvtest`, 45 checks, none failed. On the chip
  itself, nothing here can try it.
- **`tools/appcheck.sh`** on the ARM build, with the PDF app and the Terminal added to its
  usual fifteen: 17 of 17 apps as they should be.
- Not run: the emulated PC with this kernel (its second-screen driver can only be tried on
  the chip), and nothing on the laptop yet.

## Secure Boot approved once for each PC: the boot loader signed with Theos's key (2026-12-28, night)

Asked on the laptop tries of that day: could the blue box of Secure Boot be approved by
itself, so that it never shows. It can't (a PC's owner at its keyboard is the whole point of
it), and "once per PC is good for now" was the answer. It wasn't once per PC, though: it was
once for every boot loader of Theos's a PC hadn't met, because what a PC was asked to accept
was the loader's own fingerprint. The laptop was asked again that morning for that reason.

### What's built

- **The boot loader is signed with a key of Theos's own**, the way Windows programs are
  signed, and **the key's certificate is on the stick** (`THEOS-SECURE-BOOT.cer`). A PC with
  Secure Boot on is asked once to accept it ("Enroll key from disk"); after that it starts
  that loader and every later one signed with the same key, with no question.
- **The loader takes part in shim's checking**, which shim requires of a loader it approved
  by a key and not of one approved by fingerprint (that was why Theos used fingerprints):
  before it takes the computer it hands shim its own file through shim's protocol, and goes
  on checking the kernel itself, with the key it carries, as before. Shim can't check the
  kernel: it only understands Windows-style programs. (`tell_shim`, `loader/src/main.rs`.)
- `tools/make-usb.sh` signs the loader (`sbsign`) and puts the certificate on the stick
  wherever sticks and images are made; `tools/update-stick.sh` brings the certificate with a
  new loader. The key is made the first time, in `~/.config/theos/secure-boot.key`, beside
  the one kernels are signed with, and never in the repository.
- The fingerprint way is still there (`THEOS-SECURE-BOOT.efi`, "Enroll hash from disk"), and
  is all a stick offers whose loader couldn't be signed: one made on Windows, where there's
  no `sbsign`.

This is 71 lines of Rust more, in the boot loader, said plainly: the loader is Rust, and
moves last.

### The fault found on the way

The first loader that called shim stopped the test machine dead: a general protection fault
inside shim. Shim's own functions are called the way Unix programs call theirs, not the way
the firmware's are, and nothing in the protocol's shape says so. Called the right way, it
went through.

### The recommended resolution, left where it is

The plan for this round had the loader choose the monitor's recommended resolution at the
very first start too (that afternoon's work has Theos offer it from the second start, on
PCs whose firmware starts smaller). Looked at again, it stays as it is: Theos's way puts
the resolution on trial, once, and goes back if the screen didn't come up; a loader that
picked a mode the firmware lists and can't show would leave a black screen at a first
start, with no way back. Nothing was changed there.

### Held to

All in the test machine, with Secure Boot on and Microsoft's keys except where said:

- A new PC, the certificate enrolled ("Enroll key from disk", `THEOS-SECURE-BOOT.cer`, the
  second file listed): `theos: started by UEFI with Secure Boot on (the kernel's signature
  checked)` and the desktop. Done once with a test key and once with the real key and the
  files as `tools/make-usb.sh` leaves them.
- **A changed loader** (one letter of one of its messages, so another fingerprint), signed
  with the same key, on the firmware settings that held the certificate: started, no blue
  box. That is the thing asked for.
- A loader signed with somebody else's key, on those settings: "Verification failed: (0x1A)
  Security Violation".
- The signed loader accepted by its fingerprint on a new PC ("Enroll hash from disk"):
  started.
- Secure Boot off: started as before (`started by UEFI, Secure Boot off`); the ARM test
  machine the same; and under `tools/oldfirmware` with all six faults of old firmware at
  once, the kernel entered and the desktop reached.
- `sbverify` accepts the loader against the certificate; the stick's copy
  `THEOS-SECURE-BOOT.efi` is the same file as `EFI/BOOT/grubx64.efi`.

### Not done

- **It isn't on any stick.** Replacing a stick's loader means one more approval on each PC
  with Secure Boot on (this time "Enroll key from disk"), and that is asked first. It needn't
  be done for its own sake: the next time a loader has to change anyway costs the same one
  approval, and is the last.
- Not tried on a real PC. The Latitude E6530's firmware is old, and its start by UEFI was
  only made to work on the 23rd; the old-firmware check passes, which isn't the laptop.
- A stick made on Windows carries an unsigned loader and the fingerprint way.
- The test first failed for a reason of its own worth knowing: the test machine keeps the
  firmware's settings in the `--out` folder, so a second start under another folder's name
  met a PC with no key enrolled.

## The windows into Bravo, a first piece: the dragging of Display's screens (2026-12-28, late)

The work taken up that evening is to move the windows themselves into Bravo: what a press,
a drag and a key do, and what's drawn. This is its first piece, and the smallest that could
be whole: the dragging of the two screens in Settings > Display, written in Rust that same
afternoon because the Settings part could lay a page out and nothing more.

What moved into the part (`src/parts/settingsui.bravo`, 160 lines):

- `Held`, a record: the screen that's held, where it was pressed, where the pointer is,
  whether it has moved further than a click's wobble, and where the two screens were;
- `held_moved`, the pointer moved; `held_now`, where the two screens are drawn;
  `held_stands`, the side the second is left on and the nearest of the three ways of lining
  up; `held_rest`, where the held one would come to rest;
- `stood`, two screens put next to each other (what `Settings::arrange` does in Rust, which
  still arranges the desktop itself).

The window's Rust keeps the record between the pointer's moves and hands it back to the
part each time: it's 48 lines shorter (70 out, 22 in). That is the shape the rest will
take: what a window remembers is a record of the part's, and each press, move and letting
go is a function of the part that's given the record and gives back the next one, with
what it asks Theos to do.

One thing differed between the languages and was met before it could bite: halving a
negative number. Rust's goes towards nought (-7 gives -3), Bravo's `div` goes down (-4),
and a second screen taller than the first lines up in the middle by half a negative number.
The part has `half_in` for it.

### Held to

- **`tools/bravotest ... bravotest settings`**: the Rust that was taken out is the
  reference now (`reference/settingsui.rs`, `held`). 60,000 made-up pictures of two screens
  (of any sizes, now and then of none; the second anywhere, or where one of the twelve
  arrangements has it, or a dot or two off that; or right over the first), each moved one
  to four times: 598,576 answers, every one the Rust's. The pages' own check as before:
  33,000 windows, 2,285,988 things.
- **That the check can fail**: six mistakes put into the part one at a time (the halving,
  the wobble's five dots, the lining-up in use not preferred, a screen above put a dot off,
  a tie between beside and above, and one more). Four were caught at once; the tie wasn't,
  because no made-up picture had one, so pictures with the second screen right over the
  first were added, and then it was. The sixth changes nothing that's ever asked (where the
  whole arrangement's corner is: only the difference between the two screens is used), so
  nothing could catch it.
- **In the test machine**, the emulated PC with a second screen, as that afternoon: the
  second screen dragged to the left of the first (`first Some((1280, 32, 1024, 768)),
  second Some((0, 0, 1280, 800))`: let go four dots higher than it was taken, so their
  lower edges line up), pressed without moving (`main screen 2`), dragged to above
  (`desktop 1280x1568 ... first Some((128, 800, 1024, 768))`, as in the afternoon); the held
  screen drawn at the pointer over its pale resting place.
- **The whole of `tools/bravotest`** with this in it: 1,470 checks, none failed (1,469
  before, and the held screen's one). **`tools/appcheck.sh`** on the ARM build: 17 of 17
  apps as they should be.
- Not tried on the laptop.

### What's next in this work

Presses, keys and the wheel given to a part the same way; a part's own strokes drawn for
Settings as the Files window's are; then the Settings window whole.

## A press in Settings is the part's; a monitor plugged in later told by the chip's interrupt (2026-12-28, last thing)

The first stage of the windows' move into Bravo, taken up that night for ten to fourteen
hours' work in five stages; and, before it, what the laptop's owner said of the evening's
try, with the two things asked for with it.

### From the laptop: the monitor that was missed, and Secure Boot onto the stick

- **The key-signed boot loader is on the stick**, asked for that night (`tools/update-stick.sh`
  with `THEOS_STICK_LOADER=1`; the loader, its copy at the top and the certificate checked
  byte for byte against what was built; the loader it had is beside it as `grubx64.old`). On
  a PC with Secure Boot on, the one question is now "Enroll key from disk",
  `THEOS-SECURE-BOOT.cer`. The stick's exact loader was started once more in the test
  machine, Secure Boot off as the laptop has it.
- **The ASUS Q524U had Secure Boot off**, its owner believes: so shim stops there whatever
  Secure Boot is set to, and the stick's entry without "UEFI:" (with CSM on) is the way to
  try.
- **The HDMI monitor wasn't lit at first**: "missed at boot", then unplugged and plugged in
  again, and still dark until, as the log shows, the diagnostics were asked for (F12), which
  start the NVIDIA chip for the log's sake. At start-up its hot-plug pin said nothing was
  there (`HDMI 1 ...: nothing plugged in`), the chip was left unstarted, and nothing looked
  again. Once lit, the picture went through the chip's big pages and nothing more was said
  against it.

### A monitor plugged in later, told by the chip itself

First a look at the pins every two seconds was written; its owner asked for the chip's
hot-plug detection to be looked up and used, so that nothing is checked all the time. Looked
up in nouveau (`subdev/gpio/g94.c`, `mc/gt215.c`, `mc/gf100.c`, `pci/nv40.c`, Linux 6.6) and
in envytools' notes on the chip's interrupts:

- a hot-plug pin's change is switched on in register 0xe050 (pins 0 to 15: going high in
  the low half, going low in the high half) and 0xe070 (pins 16 to 31), and shows in 0xe054
  and 0xe074, where writing it back puts it away;
- the pins are bit 21 of the chip's interrupts (0x100), let through by the same bit of
  0x640; 0x140 switches hardware interrupts (bit 0) and the software one (bit 1) on;
- bit 31 of 0x100 is an interrupt software raises itself;
- after each interrupt by MSI the chip is told it may send the next: 0xff to byte 0x68 of
  its PCI configuration.

So (`optimus.rs`, `listen` and `plugged_in`): a chip left unstarted is given an interrupt of
its own (MSI, through `irq.rs`, as the USB and sound chips have theirs), both changes of
its sockets' pins are switched on, and **the interrupt is proven before it's relied on**:
the software interrupt is raised and must arrive within a twentieth of a second. Proven,
nothing is looked at until the chip says a pin changed; then, a second later (a monitor
just plugged in can't say what it is at once), the pins are read, and if a monitor is there
the chip is started and the monitor lit, as at start-up, with the registers put back as
they were. Not proven (or no MSI to be had, or the interrupt switched off by the guard
against storms), the pins are read every two seconds, and the log says which it is. After
deep sleep the listening is set up again.

This is Rust, 186 lines of it, in a driver that moves to Bravo with the other graphics
chips': written because the fault was met on the laptop that day.

**None of it can be tried here** (the test machines have no such chip, and
`tools/nvtest`'s pretend chip stands in for the display engine, not for this file): it
builds, and the PC and ARM kernels start with it. What the laptop's log should show, with
the monitor plugged in after Theos has started: `irq: NVIDIA hot-plug interrupts by MSI on
vector ...: proven`, `nvidia: a monitor plugged in later is told by the chip's hot-plug
interrupt (pins 0x...): nothing is looked at meanwhile`; then, at the plug, `nvidia: the
chip's hot-plug interrupt came (pins changed: ...)`, `nvidia: starting the chip (a monitor
was plugged into one of its sockets)` and the lighting. If it says `couldn't be proven`
instead, the monitor is still found, by the look every two seconds, and the line says what
to mend.

Why the pin said "nothing plugged in" at that start, with the cable in, isn't known: a
monitor asleep, or slow to say it's there. Either way it's caught now when it does say so.

(The built-in Intel chip's sockets are still looked at: their hot-plug bits read every
second, and a socket asked over its I2C lines every two. On this laptop none of them is a
real socket. That could go to the chip's interrupt the same way; not done.)

### Stage 1: a press, a choice from a list, the wheel

What the Settings window does with a press was 200 lines of Rust (`on_press`, `choose`): find
the thing under the pointer, and a `match` of seventy-one arms for what each asks. It's the
part's now (`settingsui.bravo`, 541 lines more with the wheel's):

- **`pressed(facts, shown, settings, window, x, y)`** gives back an `Outcome`: what the window
  remembers afterwards (`Shown`, the record it already told the part for laying a page
  out), the settings afterwards (the `Settings` record of the settings' own part, which
  this one uses), a screen of Display's picture taken hold of, whether to draw again, and
  **what's asked of Theos**: the sixteen things only Theos can do (set the clock, read it
  again, open the Photo Frame or the Recorder, choose a PIN, People's five, speak, check
  the computer, take a spelling word out, a test sound, the brightness, Bluetooth's three,
  start again in another resolution, open the background chooser).
- **`chosen`** is a choice from an open list; **`wheeled`** the wheel; **`furthest`** how far
  a page scrolls.

The window's Rust hands the part what it remembers, takes it back, and does what's asked:
`settingsui.rs` is 151 lines shorter (215 out, 64 in; 1,110 left, most of it the drawing
and the gathering of what the computer knows, which are stages 2 and 3). `settingsacts.rs`
has the asks as an `enum` the kernel and the check both read (64 lines more).

`tools/partrecords.py` learnt one thing: a record's field that is a record of another
file's (here the settings) is kept as the part gave it, for whoever knows that record.

Two things met on the way:

- The reference stood in for "the chosen town" by its place among the towns, the kernel
  too; the part first looked for the town by its number. The same thing wherever a town's
  number is its place, which it always is; written the kernel's way all the same.
- `number` and `step` are Bravo's own words: a name can't be either.

### Held to

- **`bravotest settings`**: the Rust that was taken out is the reference
  (`reference/settingsui.rs`: `on_press`, `choose`, `on_wheel`, `max_scroll`, word for word
  but for naming what they did to the kernel). In each of 33,000 made-up windows: a press
  somewhere, two on things that ask for something, one on a choice of the open list where
  there is one, a turn of the wheel, and how far the page goes. **175,531 presses and
  turns, each leaving what the Rust left**: what the window remembers, the settings, what's
  asked. With the pages' own check as before (2,288,915 things) and the held screen's
  (598,576 answers).
- **That it can fail**: ten mistakes put into the part one at a time (a switch that doesn't
  switch, the mouse's older speeds a step off, a press let through outside the page, an
  afternoon hour wrong, the wrong refresh rate, the kids' switch asking for a PIN when it
  shouldn't, the wheel's sixty dots made fifty, a list's box remembered after it's put
  away, the next town for the one chosen, a kids' app switched the wrong way). Seven were
  caught in 660 windows, two more in 6,600, the last only in the full 33,000: which is what
  the full size is for.
- **In the test machine** (ARM under KVM, the Settings window opened): the sidebar's pages
  by presses; on Date & time, "24-hour" and "Show the date" (`settings: clock24 true`, then
  `show_date false`); the Region list opened above its box, "US Central" chosen, the towns'
  list then showing that region's towns in three columns, Esc putting it away, "Chicago,
  IL" chosen (`settings: ... place 36`, with its sunrise and sunset under it); the scroll
  bar dragged; back to Appearance, at its top. The wheel isn't carried to the test
  machine's pointer, so `wheeled` was seen only in the check.
- **On the emulated PC with two screens** (the PC's release kernel): a press on a screen of
  Display's picture, through `pressed`, let go where it was (`main screen 2`); then held and
  dragged to the left of the other (`first Some((1280, 16, 1024, 768)), second Some((0, 0,
  1280, 800))`).
- **The whole of `tools/bravotest`** with this in it: 1,470 checks, none failed (the
  presses are counted in the Settings window's one line). **`tools/appcheck.sh`** on the ARM
  build: 17 of 17 apps as they should be.

## The Settings window drawn by its part, and one piece of Rust that draws for every such window (2026-12-29, small hours)

Stages 2 and 3 of the windows' move into Bravo. After them the Settings window's Rust does
three things: gathers what the kernel knows, remembers what the part gave it between
whiles, and carries out what only Theos can do. The rest is the part's.

### Stage 2: every stroke is the part's

The window was drawn by 330 lines of Rust: a `match` of fourteen kinds of thing on a page
(a card, a button, a switch, a slider, a screen of Display's picture...), the sidebar, the
page's name, an open list over everything, and the background chooser with its small
pictures. All of it is `drawn` in the part now (`settingsui.bravo`, 724 lines more), which
gives a list of strokes in the order they're made, as the Files window's part has done
since 25 December: a filled box, a rounded one, a disc, a triangle, words, a clip. Three
kinds are new to both (a box's outline, a shadow, the clip taken off), and two are the
Settings window's own, drawn by the kernel from what only it holds: **a background's small
picture** (a photo made small, or a colour's shading) and **a person's face**.

With the drawing went the rest of what the window did for itself:

- **The background chooser** is the part's: that it's open is one more thing the window
  remembers (`choosing`), a press on a small picture, on "Done" or on a page's name is
  `chooser_pressed`, and it's no longer something asked of Theos.
- **A key** is `keyed` (Esc puts an open list or the chooser away).
- The part is told six more things for it: the highlight colour, whether there's a
  battery (the line under "This PC"), the photos' and the colours' names with each
  colour's ink, and whether there's a desktop picture of one's own.

The kernel's Rust lost its own idea of what's on a page altogether: `It` and `Act` (the
things and what a press on each asks, as Rust kept them), `thing` and `act_of` that made
them from the part's records, the remembered layouts, and the drawing. **The Settings
window's Rust was 1,636 lines that afternoon (`settingsui.rs` and `settingsacts.rs`); it's
951**, of which some 340 are the gathering of what the computer knows.

A division was the thing to watch again: Rust's goes towards nought and Bravo's `div` goes
down, and the drawing halves and shares out widths that are less than nothing in a window
too narrow for them (a background's small picture is a fifth of what's left of the page).
The part's `shared` divides as the Rust did.

### Stage 3: one piece that draws for every window

`src/strokes.rs` (50 lines): `play` makes a list of strokes on the canvas, whatever part
they came from, and hands back to the window the kinds that are its own. The Settings
window and the Files window both draw through it now (the Files window had the same
`match` of its own). The next window to move brings a part and nothing for drawing.

The other half of what was meant by "one shared piece", a window's memory kept and its
presses passed on by code that isn't the window's own, is not done: each window still
hands its own records over. What the two windows now share is the drawing.

### Held to

- **`bravotest settings`**: the Rust that drew the window is the reference
  (`reference/settingsui.rs`: `draw`, `draw_item`, the chooser, word for word), on a canvas
  that only notes what's drawn. In each of 33,000 made-up windows the part's strokes are
  held to it, each in its turn: its kind, its six numbers, its colour, its words. With the
  background chooser open in one window in eight, and with one of Display's two screens
  held (not moved, wobbled, or dragged) in half of those that have two. **3,986,746 strokes,
  all the same.** Presses, keys and the wheel with it: 249,869, with the chooser's.
- **That it can fail**: eleven mistakes put into the drawing, the chooser and the key, one
  at a time. Five were caught in 660 windows. Of the six that weren't, two fell at window
  heights the check had never tried (where the sidebar's names lose their second lines,
  and where the words under the sidebar stop fitting): given those heights, it caught one
  of them at once and the other at the full size. Two more wanted only more windows (a
  background's small picture in a window too narrow for it, 6,600; a screen's second line
  of words, 33,000), and one was caught as soon as it was typed rightly. One is caught at
  no size: a list's choice exactly 61 dots wide, which no made-up window has.
- **In the test machine, against pictures of the Rust's drawing** (ARM under KVM; the same
  presses made before stage 2 and after it, and the pictures held pixel against pixel):
  Appearance, Date & time, Mouse & keyboard, Sound and Display; a list open over the page,
  the towns' list in three columns, a list put away with Esc, a page scrolled. In each of
  the nine the only pixels that differ are the clock's digits in the taskbar (272 to 287
  of them, in rows 716 to 730).
- **The background chooser**, there: opened from Appearance; "Green" pressed (`settings:
  background 1`, the desktop green behind, the ring round Green); "Sunset" pressed
  (`background 6`, `theos: wallpaper Sunset`); "Done"; Esc puts it away too. The People and
  This PC pages after it.
- **On the emulated PC with two screens** (the PC's release kernel): a screen of Display's
  picture pressed, held and dragged to the left of the other, as before; the picture taken
  with the screen held (drawn at the pointer over its pale resting place) and the one after
  differ from the evening's, drawn by the Rust, in 211 pixels each: the clock's.
- **The whole of `tools/bravotest`** with it: 1,470 checks, none failed (the strokes are
  counted in the Settings window's one line). **`tools/appcheck.sh`** on the ARM build: 17
  of 17 apps as they should be.
- Not tried on the laptop.

### Noticed, not changed

- On the People page, in a window 840 dots wide, two of the longer lines run to the card's
  edge and past it. The part lays them where the Rust did (the check holds it to that), so
  it's as it was; a line of words stops short only where a button stands in its way.
- `tools/appcheck.sh` opens its apps on the Family Pack's library, which has photos and
  films and nothing else: Music, Books, Mail and Writer open on "nothing yet". The walk
  through the apps (stage 4) uses a library with something in every folder.

## A walk through the apps: one thing done in each, and come back for (2026-12-29, small hours)

Stage 4 of the night's work. On 28 December two faults were found by hand on a laptop that
nothing here had ever looked at: Photos stopped at its first new thumbnail (for a week), and
a log couldn't be saved to a stick that already held one (for two weeks). `tools/appcheck.sh`,
written that day, opens each app and looks no further. **`tools/appwalk.sh`** does one thing
in each, and looks for what it left.

A walk is a few lines in the script: what's pressed and typed, the lines Theos's log must
then hold, the files that must be in the library afterwards (read out of the library's
image as another computer would read them, with words they must hold where that's said),
and, for some, a second start of Theos on the same library with the lines its log must
hold then. An app that stops, or Theos failing, fails any walk. Fifteen so far:

| App | What's done | What's looked for |
|---|---|---|
| Photos | a photo opened | every photo loaded and its small pictures kept; at the next start, that many remembered |
| Videos | a film pressed | `videos: playing "..."` |
| Music | a song double-clicked | `music: playing "..."` |
| Books | a book pressed | `books: reading "..."` |
| Writer | a new document, a line typed, Ctrl+S, a name | `Writer: saved new "Walk.docx"`, and the file in the library |
| Spreadsheets | a new sheet, a number, Ctrl+S, a name | `docs: saved new "Walk.xlsx"`, and the file |
| Paint | a new picture, a stroke, Ctrl+S, a name | `Paint: saved new "Walk.png"`, and the file |
| PDF | a new empty PDF, Ctrl+S, a name | `PDF: saved new "Walk.pdf"`, and the file |
| Files | "New folder", a name | `files: Created "Walked"` |
| Calendar | "Add an event", its name | `Calendar.txt` in the library holds it |
| Notes | "New note", a line | `Notes.txt` in the library holds it |
| Calculator | a sum | at the next start, `what it remembered was read` |
| Settings | the clock set to 24 hours (a press that goes through the Settings part) | the setting changed; at the next start, still so |
| Terminal | `test limits` | `all 7 checks as they should be` |
| Save to a stick | on the emulated PC, started with Theos on its disk and a stick that holds an old log and somebody's notes: F12, then S | `Saved THEOSLOG.TXT ... on USBSTICK`; the stick's log is the new one; the notes are still there |

The fourteen on the ARM build take a minute or two each under KVM; the last, some four
minutes more on a Raspberry Pi. `tools/appwalk.sh --list` names them; any can be run alone.

The library is `~/.cache/theos-test/review.img`, which has something in every folder
(photos, a film, seven songs in five formats, four books, documents, notes, contacts). The
Family Pack's library, which `appcheck.sh` uses, has photos and films and nothing else, so
there Music, Books and the editors only ever opened on "nothing yet".

### What it found

Nothing wrong in Theos. The first run had three walks fail on my own account: Writer, Paint
and the PDF app say `saved new "..."` under their own names, not under `docs:` as
Spreadsheets does, and the lines looked for were written for the latter.

### Held to

- **All fifteen walks went as they should** on the kernel with the night's work in it (the
  fourteen on the ARM build under KVM, the stick's on the emulated PC with the PC's kernel
  as shipped).
- **The stick's walk fails on the fault it's there for.** The save was put back as it was
  before 28 December (the old file taken away the exFAT way on a FAT stick), the PC's kernel
  built so, and the walk run: `FAIL  Save to a stick`, the log saying what the laptop's
  screen said, `diagnostics: to USB: This drive is read-only`. Then the file was put back.
- **An app that stops fails its walk**, by the same words `appcheck.sh` looks for, which were
  tried on the log of Photos stopping the day it was written.

### Not done

- No walk yet for Pinch (its new recipe is a wizard of several pages), Mail (the library has
  no mail), Discover, Show me how, the games, the Recording Studio or the Camera.
- A walk looks for what Theos says and what it leaves in the library, not at the picture: a
  page drawn wrongly passes. The pictures are kept (`test-out/appwalk-<App>/`) to be looked
  at by eye.
- The walks press at fixed places on a screen 1,024 by 768: a button that moves needs its
  walk changed.

## A blank page of its own kind in the PDF app (2026-12-29, small hours)

Stage 5 of the night's work, and a start on the PDF app: the one thing in it that was a
makeshift of the day before. A new PDF's blank page, and each one added, was kept as a photo
page whose photo was one white dot, because photos were the only pages the editor made
itself; and the PDF saved held that dot, stretched over a Letter sheet.

Now a blank sheet is a page of its own kind, all the way down:

- **In the part that writes PDFs** (`src/pdf/save.bravo`): a sheet to be written is from a
  file, a photo, or (new) blank, upright or on its side; `blank_page` writes a Letter page
  with no picture, only what was added on top.
- **In the thin Rust that hands the part its pages** (`src/pdf/edit.rs`): `PageSrc::Blank`.
- **In the app** (`apps/docs/src/pdfui.rs`, still Rust): `Src::Blank`, drawn as white paper
  of the sheet's size. The white-dot photo is gone.

A new PDF with its one blank page was 1,031 bytes saved; it's 775.

The rest of the PDF app's window (its two rows of buttons, the pages down the side, the
presses) hasn't moved: that is the next piece of the windows' move, with what the Settings
window now has to build on (a part that owns what the window remembers, its presses and its
strokes, and `strokes.rs` to draw them).

### Held to

- **`bravotest pdf`**: the saving check holds what the part writes to the Rust that wrote
  PDFs before, byte for byte, for pages of files and photos (795 made-up savings); the Rust
  never wrote a blank sheet, so there's nothing to hold one to but what it must be. Each
  saving is done once more with a blank sheet put among its pages, upright or on its side,
  turned or not, with things added on top: it must open again with one page more, that
  page a Letter sheet lying as asked, turned as asked, with no picture on it. All 795 do.
- **That it can fail**: four mistakes put into `blank_page` and where it's called (the
  paper a point short; a sheet on its side written upright; the turn left out; a photo's
  page written in its place): each caught in thirty savings.
- **In the test machine** (ARM under KVM): a new PDF saved as it opens; another program
  (poppler) reads one Letter page, wholly white, with no picture in the file. A second page
  added ("A blank page added, as page 2"), words typed on it, saved: two Letter pages, the
  first wholly white, the second with the words, which read back as text. Theos started
  again on the same library: the PDF app lists the file and opens it with its two pages.
- **The walk's PDF** (`tools/appwalk.sh`) now adds a page before it saves, and looks in the
  saved file for two pages of Letter size.
- **Everything else**: the whole of `bravotest`, 1,470 checks, none failed. The apps check
  (`tools/appcheck.sh`), 17 of 17: the first time through it said 16, and the one was my
  doing. Photos' turn is the one that builds Theos, and the build was stopped for want of
  memory, because the whole of `bravotest` had been set going beside it; by itself
  afterwards Photos passed. The walk through the apps, 15 of 15.

### Noticed, not changed

- With words being typed on a page, Ctrl+S does nothing until Esc ends the typing: what's
  typed next goes onto the page.
- In a window 1,024 dots wide the second row's last button shows as "Add": "Add page" is cut
  off at the window's edge.

## The PDF window's frame drawn and pressed by a part the docs program carries, its buttons on as many lines as they need (2026-12-29, early morning)

The next piece of the windows' move, begun as soon as stage 5 was pushed: the PDF app's
window. Not all of it; its frame. And the first window's part that an app carries, where
the Settings and the Files windows' parts are the kernel's.

### What moved

`apps/docs/src/pdfui.bravo` (584 lines) says, for a window of any size:

- **Where each of the 26 buttons is** (`buttons`): the upper row (back to the list, Save,
  Save as, Print, Undo, smaller, bigger, Fit width) and the lower (the five tools, the five
  inks, turn, move, delete and the three that add pages).
- **How tall the buttons' part is and where the pages go** (`buttons_tall`, `pages_area`).
- **Every stroke of the frame** (`drawn`): the ground, the strip the small pages go down,
  each button (the tool and the ink in hand ringed, Save red while there's something to
  save, the pages' size written between "-" and "+"), the line of words along the bottom
  (which page, a hint for the tool in hand, cut short with dots where the window's narrow),
  and over everything the box a signature is written in, with its three buttons.
- **What a press lands on** (`pressed`): a button, the strip of small pages, or with the
  signature's box open the place to write, Clear, Cancel, Use this.

What only the window can draw are three strokes handed back to it, each with the box the
part has for it: the pages (with what's been added to them, and what's being drawn just
now), their small pictures down the side, and a signature as it's written. The Rust for
those is what it was, in three functions of its own.

What hasn't moved: what a button *does* once it's pressed, where each page and each small
page is, the wheel and the keys, and the drawing of the pages themselves.

### A part an app carries

The kernel's build makes this part ready with the kernel's own (`build.rs` hands
`bravoc` its file: read, checked, made into instructions and into the processor's code),
and the docs program carries it in its own code beside the PDF reader's (`pdfpart.rs`). On
the ARM test machine it is 49,024 bytes of machine code, and it's read back in about a
thousandth of a second (992 and 1,017 millionths, two starts) the first time the PDF
app's window is drawn.

Two pieces of Rust that the kernel's two windows each had were made one, so that the docs
program could use them and not write a third:

- **`src/strokes.rs`**, the piece that makes a part's strokes on the canvas, now also holds
  the one that answers a part's own question while it lays a window out (how wide are these
  words?) and the few lines that say a part's `Stroke` record is a stroke. The Settings
  and the Files windows each had their own of both.
- **`src/partrun.rs`**, which carries a part in a program's code, now also asks one with
  values as an app hands them and with somebody answering its questions (`ask_hosted`,
  moved from `parts.rs` with the two functions that turn values one way and the other).
  The kernel asks its windows' parts through it, and the docs program its own.

**How much Rust**: written by hand, the same as before to the line (the docs program 7
lines more, the kernel 9 fewer, the build 2 more). The frame's own reasoning is gone from
it (the buttons' places, the bars, the signature's box, the first part of a press: some
170 lines), and about as much came in to ask the part and to play what it gives. 121 more
lines are the part's records as Rust, made by `tools/partrecords.py` from the part's text
(`pdfuifacts.rs`). So this piece moves reasoning out of Rust; it doesn't yet make the
Rust shorter. That comes when what a button does moves too, and the Rust's own names for
the buttons go with it.

### What's different to use: the buttons no longer run out of the window

The Rust put each row of buttons on one line whatever the window's width. The lower row
is 1,286 dots long in Theos's letters (measured on the picture), so in a window 1,280
wide "Add photos" lost its last dots, and in one 1,024 wide "Add page" was cut at the
edge and "Add PDF" and "Add photos" couldn't be reached at all (found by the walk through
the apps, the night before).

The part goes on to another line: a button that would pass the window's right edge (ten
dots short of it) begins a line 45 dots lower, without the gap that set its group apart.
"-" and "+" stay on one line, with the size between them, and so do the five inks. The
buttons' part of the window grows by a line, and the pages begin lower. In the window
1,024 wide: three lines, "Add page", "Add PDF" and "Add photos" on the third, the pages
beginning 141 dots down where it was 96.

Where both rows fit, nothing is anywhere else than it was.

### Held to

- **`bravotest pdfui`** makes up windows (from 100 to 2,700 dots wide, with letters one,
  two and three times as wide, every tool and ink, with and without pages, the signature's
  box open in one in four) and holds the part to the Rust it replaced, kept as the reference
  (`reference/pdfui.rs`: `buttons`, the frame's part of `draw` on a canvas that only notes
  what's drawn, the signature's box, the first part of `on_press`):
  - where both rows fit the window, to that Rust as it was;
  - where they don't, to the same Rust with its buttons put on more lines by the rule
    above, which the reference states in Rust (`wrapped`; it's checked to move nothing in
    rows that fit). And there the part's answer is looked at by itself too: every button
    inside the window where there's room for the widest, none over another, in their
    order, and a line begun only where the next button had no room.

  60,000 windows, 36,102 of them too narrow for two rows: the places of 1,560,000 buttons,
  5,933,689 strokes and what 2,400,000 presses land on (anywhere, and a dot inside and
  outside every corner of everything that can be pressed) are the same. The suite runs
  20,000 windows.
- **That it can fail**: 22 mistakes planted in the part, one at a time (a button a dot
  narrower, a gap kept at a line's beginning, the inks let apart, the strip a dot higher
  for a press, the shadow a little darker, ...). 21 were found within 3,000 windows. The
  last (the two size buttons kept together by a dot less) shows only in a window of
  exactly one width in some thousands, and was found with 60,000.
- **In the test machine** (ARM under KVM, 1,600 by 900), the same walk before and after: a
  new PDF, the Text tool and the red ink chosen, a page added, a word typed, the pages made
  smaller, the Sign tool, the signature's box opened and written in. Six pictures of the
  whole screen: each the same before and after, but for the clock's digits (296 to 306
  dots of 1,440,000).
- **In a window 1,024 wide**: three lines of buttons; "Add page" pressed on the third adds
  a page; a small page pressed is gone to; a line drawn with the mouse lies where the
  pointer went; "Add photos" opens its list.
- **The walk's PDF** presses "Add page" at its new place, and passes.
- **On the emulated PC**, with the kernel as it's shipped: the part is read back (68,405
  bytes of the PC's machine code); in a window 1,024 wide, three lines of buttons, "Add
  page" pressed on the third adds a page, and a highlight dragged out lies where the
  pointer went. And the part's PC machine code through the same check, run here by an
  emulator of the PC's processor: 1,500 windows, the same.
- **Everything else**: the whole of `bravotest`, 1,473 checks (three more: this part's
  form, that it passes the checker, and the check above on 20,000 windows), none failed.
  The apps check, 17 of 17 (its fifteen, then PDF and the Terminal). The walk through the
  apps, 15 of 15; and its stick step again by itself on this piece's own PC kernel, for the
  reason below: passed.

### What I got wrong on the way

- **The walk's stick step didn't try the kernel it was meant to.** The walk builds the test
  machine's kernel once, before its first step, and takes that for done; the stick's step,
  the last, is on the emulated PC and needs the PC's kernel built too, and took "done" as
  its own. So in both whole walks of the night (after stages 4 and 5) the save to a stick
  was tried with whatever PC kernel the push before had left: a Theos one push old. What
  those walks said of the stick was true of that kernel, not of the one being pushed.
  Found here because a PC run of the PDF app showed no line for the new part: the kernel's
  date was an hour old. `tools/appwalk.sh` builds the PC's kernel for that step by itself
  now, whatever came before, and the step was run again on this piece's kernel (below).

- The walk's PDF failed the first time I ran it here ("doesn't hold /Count 2"): I'd told
  it not to build, and it ran the kernel built before this piece, where "Add page" is
  elsewhere. Nothing wrong in Theos; run as it's meant to be, it passed.

## What each press in the PDF window comes to, said by its part (2026-12-29, morning)

The step after the frame: the part that says where a press *landed* now also says what it
*comes to*. With it the window's Rust loses its own names for the 26 buttons and the
reasoning about them.

### What moved

`press` in `pdfui.bravo` answers a press with an `Outcome`:

- **What the window says of itself afterwards**: the tool in hand, the ink, whether the
  pages are fitted to the width, whether the signature's box is open, whether there's a
  signature. Sign opens the box if there's no signature yet, or if it's pressed again for a
  new one; Cancel shuts it, and goes back to Select if there's still nothing to sign with;
  Use this shuts it and takes Sign, if anything's written.
- **Which button it was**, and **what's left for the window to do**, one of 23 things, with
  a number and words where they go with it: back to the list, save, save under a name,
  print, undo, the pages smaller or bigger, held to the width, the ink given to what's
  chosen, the page turned (by 270 or 90), moved (up or down), deleted, a blank one put in
  (and where), pages added from a PDF or from photos, a message, a notice, and of a
  signature a line begun, the box cleared, what's written taken.
- **Whether there's anything to do at all**: nothing to save with no pages ("Add some
  pages first."), no page to turn with none, the first page not moved up nor the last
  down, the only page not deleted ("A PDF needs at least one page"); and the notices'
  words ("Page 3 deleted (Undo brings it back)", "A blank page added, as page 2").

The window's Rust carries that out (`carry_out`, `asked`): it changes the pages, the file,
the signature; it works out how big "bigger" is; it doesn't decide. Ctrl+Z, Ctrl+= and
Ctrl+- ask the part what pressing Undo, "+" and "-" comes to (`comes_to`), where they
called the buttons' Rust.

Gone from the Rust: its names for the buttons (`Btn`), their order, `press_button`, and the
signature's box's own presses. `pdfui.rs` is 1,140 lines, where it was 1,150 after the
frame and 1,157 before it.

### Held to

- **`bravotest pdfui`** asks, for each of its 40 presses in every made-up window, what the
  press comes to, of the part and of the Rust that decided it before, kept as the
  reference (`press` and `press_button` in `reference/pdfui.rs`: what the window says of
  itself is changed there as the window's Rust changed it, and what it did to the pages
  and the file is told and not done). The made-up windows now also have a signature or
  none, and something written in the signature's box or nothing. 60,000 windows: what
  2,400,000 presses come to is the same (and the places of 1,560,000 buttons and
  5,935,442 strokes, held as they were). The suite runs 20,000.
- **That it can fail**: 14 more mistakes planted, in what a press comes to (Cancel going
  back to Select when there is a signature, Use this taking an empty box, Sign pressed
  again opening no box, the first page moved up, the only page deleted, a notice naming
  the page before, Add photos doing nothing, ...), 36 with the frame's. All 14 were found
  within 3,000 windows, and all 36 with 60,000.
- **In the test machine** (ARM under KVM, 1,600 by 900): the frame's walk of six pictures
  again, each the same as before the frame moved but for the clock. And a second walk, for
  what the buttons come to: a page added, a signature written, used and put on the page,
  undone with Ctrl+Z, the pages made smaller and bigger with Ctrl+- and Ctrl+=, the page
  turned, moved up, deleted, the deleting of the last page refused with its notice, Sign
  pressed again and its box cancelled, Fit width. Ten pictures of the whole screen with
  the Theos of before this step and with this one: each pair the same but for one digit of
  the clock (108 to 116 dots). (The earlier Theos was the test machine's other kernel,
  built the quicker way an hour before; the docs program inside it is built the same
  either way.)
- **On the emulated PC**, with the kernel as it's shipped: the part is read back (78,671
  bytes of the PC's machine code); a page added from the third line of buttons, a highlight
  dragged out, the page deleted and the deleting of the last one refused, the pages made
  smaller with Ctrl+-: as they should be. And the part's PC machine code through the
  check, by an emulator of the PC's processor: 1,500 windows, what 60,000 presses come to,
  the same.
- **Everything else**: the whole of `bravotest`, 1,473 checks, none failed. The apps
  check, 17 of 17. The walk through the apps, 15 of 15, of which the stick's step counts
  only from its second run (below).

### What went wrong on the way

- **The stick's step was tried on an old kernel once more, by another road.** An hour
  after the walk was mended to build the PC's kernel for that step, the build was stopped
  for want of memory: the whole of `bravotest` was running beside it, which I had taken for
  safe once its own build was over (it had been, earlier that morning). The walk didn't
  look at how the build ended, went on, tried the stick with the kernel of the push
  before, and said ok. Seen by the kernel's date again. The step now stops and says the
  PC's kernel couldn't be built; and it was run again by itself, with nothing beside it,
  on this step's kernel: passed. From here on nothing that builds a kernel is set going
  while the whole of `bravotest` runs.

## Where the PDF window's pages are, the wheel and the keys, said by its part (2026-12-29, evening)

The step after the presses: the part now also says where the pages lie and where the window
is among them. The first piece of Theos written on the second Raspberry Pi (a Pi 5), with
the first one testing the PC's build.

### What moved

Seven more things `pdfui.bravo` answers, from the pages' sheets (each page's size in points
after turning: `Sheet`) and the view (`View`: fitted or not, how big, how far down the pages
and down the strip, the page the window's at):

- **`laid`**: how big the pages are shown (fitted: the widest page as wide as the pages'
  part of the window less its edges, between a fifth and two and a half dots to a point),
  how tall they all are one under another, where each page is and where each small one.
- **`page_at`, `small_page_at`**: which page a place in the window is on.
- **`held`**: the view no further down than the pages go. **`brought_to`**: at a page.
  **`fitted`**. **`resized`**: a quarter bigger or smaller (between a fifth and four
  times), as far down the pages, of the whole, as it was.
- **`wheeled`**: eighty dots a notch, and the page the window's at is the first that
  reaches below the top third.
- **`keyed`**: what a key comes to, while no words are being typed onto a page. The keys
  are named as an app in Bravo hears of them ("esc", "delete", "left", "ctrl+s"; and
  "pageup", "pagedown"). It answers a `Step`: whether the window takes the key, the view
  afterwards, and the rest as a press's `Outcome` (two more things left to the window:
  what's chosen removed, and let go of).

The sums are the Rust's own, bit for bit: it worked in numbers of 32 bits, so every product
and quotient in the part is rounded to one (`single`), and a number is cut to whole dots as
Rust cuts one (`dots`).

The window's Rust keeps what was typed onto a page, the pages' pictures, and the file. It
asks `laid` once for a window, its letters, a view and the sheets, and remembers the answer;
`moved` asks for the view after any of the moves and takes it. Gone from it: `zoom_now`'s,
`page_rect`'s and `total_h`'s sums, `clamp`, `scroll_to`, `thumb_rect`, the wheel's and the
keys' reasoning. `pdfui.rs` is 1,117 lines, where it was 1,140; the part 1,089, where it
was 772. A page's size no longer copies the page's whole description each time it's asked
(it was asked once for every page above, for every page drawn).

`tools/partrecords.py` learnt a record's field that is a `number`, and `Val` has `number()`.

### One fault found, and mended

With a PDF of no pages (one can be opened), Page Up and the arrows up and left stopped the
program: they looked for the first page's place. The part does nothing then, and the
reference says so of itself.

### Held to

- **`bravotest pdfui`** has a second check. The Rust that did it before is kept as the
  reference (`reference/pdfpages.rs`). For made-up windows (the same kinds as the frame's)
  with none to forty pages (Letter and A4, upright and on their sides, and any size), any
  size shown, any place down them: everything `laid` says; which page twelve places are
  on, and which small page; the view after each move; and what each of twenty keys comes
  to (the three that are buttons by the frame's reference). 5,000 windows: 38,958 pages
  laid, 120,000 places, 38,299 moves, 100,000 keys, all the same. The frame's check
  beside it, as it was: 20,000 windows the same.
- **That it can fail**: ten mistakes planted in the part. Seven were found within 1,500
  windows (a page's height not rounded to 32 bits; the fitted size not rounded; the small
  pages not moved by the strip's place; the wheel's page chosen at the third's very dot;
  the resize's fraction not rounded; the right arrow not heard; Ctrl+= taken for Ctrl+-).
  Three weren't mistakes among what's asked: a third worked out downwards where the
  window is less than nothing tall; times 0.8 for divided by 1.25, which differ in one
  product in a hundred million; a page before the first of fewer pages than the window's
  at, which the window is never at.
- **In the test machine** (ARM under KVM on the Pi 5, 1,024 by 768): the PDF's walk
  (`tools/appwalk.sh PDF`: a new PDF, a page added, saved, two Letter pages in the file).
  And nine pictures: three pages added; Home; Page Down twice; End; Ctrl+- twice (136% to 87%, Fit width let go); the arrow up; a press on the second
  small page (the line of words: "Page 2 of 4", that page at the top); Ctrl+=. Each as it
  should be. (The wheel was among the things sent, and wasn't tried: the test machine had
  a tablet for a pointer and no mouse, and QEMU gives a wheel's notches to a mouse. Tried
  with the strip, below.) The part is read back in 893 millionths of a second, 96,544 bytes of ARM
  machine code.
- **On the emulated PC** (built on the Pi 5, run on the Pi 4): the part is read back
  (134,036 bytes of the PC's machine code); a page added, Page Up
  ("Page 1 of 2", the first page at the top), Ctrl+- (136% to 109%): as they should be.
- **Everything else**: the whole of `bravotest` on the Pi 5, 1,381 checks. Six failed
  there, none of them this piece's: the checks of NTFS's reading and of ext's reading and
  writing that need the made-up volumes in `~/.cache/theos-test`, which that computer
  didn't have yet (the suite counts 1,473 where they are).

## The PDF window's strip of small pages moves (2026-12-29, night)

Seen while the pages' places moved into the part, and mended there: the strip of small
pages down the window's left stood still. In a PDF of more pages than the strip has room
for (four, in a window 768 dots tall), the rest couldn't be seen or pressed. The window's
Rust had a number for how far down the strip was and never changed it.

### The rule, which is the part's own

- **It follows the page the window's at.** After a page is gone to (a small page pressed,
  a key, a page added or moved, the wheel bringing another page up), the strip moves no
  further than it takes for that page's small picture to show whole with ten dots above
  and below; its top before its bottom, where the strip is shorter than that.
- **The wheel moves it while the pointer's over it** (`wheeled_at`), eighty dots a notch
  as the pages; anywhere else the wheel moves the pages, as before.
- **Never past its ends** (`strip_held`), whatever else moves.

The window's Rust gained eight lines: it hands the pointer's place over with the wheel.

### Held to

- **`bravotest pdfui`**: the Rust that was never did this, so the rule is stated in the
  reference (`strip_hold`, `strip_follow`, `strip_wheel` in `reference/pdfpages.rs`, as
  `wrapped` states the buttons' lines) and the part held to it; and the part's answers are
  looked at by themselves: the strip never past its ends, the small page of a page gone to
  in sight wherever the strip is 156 dots tall or more. 5,000 windows: 40,097 pages,
  120,000 places, 53,328 moves (the wheel now also with the pointer somewhere, half the
  time on the strip's own edges), 100,000 keys.
- **That it can fail**: five mistakes planted (ten dots less room under the small page;
  the strip's top edge taken for the strip; Home not followed; the strip's end ten dots
  short; the wheel's new page not followed). Four were found within 1,500 windows. The
  edge wasn't, until the check put the pointer on the strip's edges; then it was.
- **In the test machine** (ARM under KVM, 1,024 by 768, a mouse beside the tablet): a new
  PDF of eight pages: the strip has gone down with the pages added, the eighth small page
  marked at its bottom. The wheel up three notches over the strip: small pages 4 to 7.
  Up twelve notches over the pages: "Page 7 of 8", its small page marked, the strip
  following. Down over the strip and a press on the seventh small page: as it should be.
- **On the emulated PC** (built on the Pi 5, run on the Pi 4, a mouse beside the tablet):
  six pages; the wheel up three notches over the strip (small pages 2 to 4 where 4 to 6
  were); up ten over the pages ("Page 5 of 6", its small page marked, the strip
  following). 161,905 bytes of the PC's machine code.
- **What was wrong with the try before**: the wheel hadn't been sent (above). With a
  mouse plugged in, the pages' wheel was tried here too.

## What's added to a PDF's page, said by the window's part (2026-12-29, late)

The last of the PDF window's reasoning to move: what a press on a page begins, and what
becomes of what's typed, dragged out and signed.

### What moved

Seven more things `pdfui.bravo` answers. What's on a page is handed to it as `Added`
(words: where, how big, what they say; a line drawn: how thick, its points; a highlight:
two corners), in the page's points:

- **`added_at`**: which of them a place on the page is on, the last added first. Words
  are taken to be as wide as their longest line's letters at 0.55 of their size each, no
  narrower than twenty points, with four points' room left and right; a line is found
  near any of its points.
- **`box_of`**: the box round one, for the mark that it's chosen.
- **`page_press`**: what a press begins, by the tool in hand: Select chooses what's there
  and begins moving it, or lets go; Text goes into words that are there, or begins new
  ones ten points under the pointer, 14 points big, in the ink (black for the yellow);
  Draw and Highlight begin a line and a box; Sign puts the signature there (blue for the
  yellow, 1.6 thick), or opens its box if there's none.
- **`highlight_colour`**: the colour of a highlight let go of (yellow for the black), or
  that the box is no more than two points wide or tall and is none.
- **`typed`**: what a key types into words (a letter, Enter, Backspace, Ctrl+V, Esc), and
  **`worth_keeping`**: that words with nothing in them aren't kept.
- **`signature_of`**, **`signature_at`**: what's written in the signature's box as a
  signature one wide, and that put on a page 150 points wide under a place.

In numbers of 32 bits again, each sum rounded as the Rust rounded it.

What's left in the window's Rust (`pdfui.rs`, 1,095 lines; the part 1,441): the pages'
pictures and their keeping, the strokes only it can draw (the pages, the small pages, the
signature as it's written), a drag's points as they come, undo, the file read and written,
and the carrying out of what the part says. It makes no decision about the window any more.

### One fault found, and mended

With the Text tool, a press on other words while empty words were still being typed went
wrong: the Rust found what the press was on, *then* threw the empty words away, and went
on to type into whatever now stood at that place in the list: the next thing added, or
nothing. Words being typed are now done with first, and the part is told what's on the
page after that.

### Held to

- **`bravotest pdfui`**, a third check. The Rust that did it before is kept
  (`reference/pdfadded.rs`). For made-up pages with none to six things added (words of
  any size from one line to seven, with letters of other alphabets; lines of up to three
  strokes; highlights): the box round each; ten places each (anywhere, and at and beside
  every thing's corners and points) asked what they're on; a press at each with each of
  the five tools, any ink, a signature or none, and the signature's lines where one is
  put; a highlight let go of far away and about two points off; eight keys typed into
  words; ten kinds of empty and not empty words; a signature taken from its box. 5,000
  pages: 14,976 things, 50,000 places, 250,000 presses, 40,000 keys, the same.
- **That it can fail**: twelve mistakes planted. Nine were found at once. Two more once
  the check had letters of any size, words of seven lines and the keys with two-letter
  names ("up" typed as a letter was one of them). One wasn't: a line's reach worked out
  without rounding to 32 bits differs for a pointer within a ten-millionth of a point of
  the reach's end, which none of the places was.
- **In the test machine** (ARM under KVM, 1,024 by 768): the PDF's walk. And ten
  pictures: two lines typed with a letter taken back; a line drawn; a highlight dragged
  over the words (yellow, in the black ink); a signature written in its box, used, and
  put on the page; the highlight chosen with Select (its box round it), deleted, brought
  back with Ctrl+Z; with Text, a press, and another elsewhere without typing (the empty
  words gone), then words typed there. Each as it should be.
- **On the emulated PC** (built on the Pi 5, run on the Pi 4): "Hello" typed, a highlight
  dragged over it, chosen with Select, its box round it. 198,425 bytes of the PC's
  machine code.
- **Everything else**: the whole of `bravotest` on the Pi 5, 1,475 checks, none failed
  (two more: this piece's and the pages'). The Pi 5 has the first Pi's made-up volumes,
  libraries and recordings now (`~/.cache/theos-*`, kept on its array), so the six checks
  it couldn't make that afternoon are made there too.
- **A try that showed nothing, and why**: the first time, nothing dragged. The test
  machine had a mouse beside its tablet (for the wheel, above): the button went to the
  mouse and the movement to the tablet. With the tablet alone, as the walks have it,
  everything dragged.

## Settings whole: the last of its window's reasoning in its part (2026-12-29, last)

Stage 2 of the windows' move. Nearly all of it had gone already (the pages, the presses,
the drawing, the dragging of Display's screens). Three things were still decided in the
window's Rust, and are `settingsui.bravo`'s now:

- **`held_let_go`**: a held screen let go of. One that was moved stands on the side of the
  other it was left on, lined up the nearest of the three ways; one that wasn't is made the
  main screen. It's handed the settings and gives them back as they are afterwards. (The
  Rust asked the part for the side and the lining-up, and decided between the two itself.)
- **`scroll_bar`**: the bar a long page is moved by: whether there is one (not while the
  background chooser is open, nor where the page fits), where it goes, how far the page
  goes.
- **`is_live`**: whether the page shows what changes by itself and is drawn again now and
  then (This PC, Sound).

`settingsui.rs` is 756 lines, where it was 770: what's left is the gathering of what the
computer knows (`facts`), the two things only it can draw (a background's small picture,
a person's face), and the carrying out of what only Theos can do.

### Held to

- **`bravotest settings`**: letting go is tried after every move of a held screen in the
  60,000 made-up pictures (the Rust's `on_release` is the reference, on settings of every
  kind): 749,640 answers the same, where there were 598,576. The bar and "live" are asked
  for every one of the 33,000 made-up windows: 315,869 presses, keys, turns of the wheel
  and askings, where there were 175,531.
- **That it can fail**: six mistakes planted (a move forgotten at the letting go; the side
  worked out from where the screen was; the other screen made the main one; the bar four
  dots high; a bar where the page fits; a page live under the background chooser). All six
  found within 300 rounds.
- **In the test machine** (ARM under KVM): the Settings walk (the clock set to 24 hours,
  kept at the next start). Appearance, a long page: its bar down the side, and the wheel
  four notches moving both. About, a short page: no bar. A second screen can't be had in
  the test machine, so letting go of one rests on the check.
- **On the emulated PC** (built on the Pi 5, run on the Pi 4): This PC, a long page that
  changes by itself, with its bar; Display. The part is 1,166,163 bytes of the PC's
  machine code.

## What a window remembers, and what its part was last asked: one piece for every window (2026-12-29, night)

The other half of "one shared piece" (stage 3 gave the windows one piece that draws). Each
window whose part is in Bravo had its own of two things, and they're `src/strokes.rs`'s now:

- **`Asked`**: what a part was last asked, and what it said. A window asks for its strokes
  with every picture; the part is asked again only when what it's asked for differs. The
  Settings window had a record and a lock for that and another for its page's bar, the
  Files window a record and a lock, the PDF window two of its own. One piece does it for
  all five, and looks at the letters' width for every window (only the PDF window did: a
  window laid out for thin letters and drawn after "Bold text" was switched on would have
  kept the old layout until something else changed).
- **`Kept`**: what a window remembers from one picture to the next, kept as its part's own
  record and not taken apart. The part is handed it with every press, key and turn of the
  wheel and says what it is afterwards; `take` takes that, says whether it's other than
  before, and leaves the window as it was if the part couldn't say.

  The Settings window remembered eleven things in eleven fields of its own, put them into
  the part's record before every asking and took them out again after (`shown`,
  `remembers`: forty lines, and a field forgotten in either was a setting that didn't
  stick). It keeps the record now. The PDF window keeps its part's `View` (fitted, how big,
  how far down, the page it's at) the same way, where it had five fields and two functions.

Lines of Rust: `settingsui.rs` 695 (756), `files.rs` 1,715 (1,726), `pdfui.rs` 1,070
(1,095), `strokes.rs` 183 (118): 32 fewer, and the next window brings neither.

One thing behaves better: the wheel in the PDF window says the picture changed when the
page the window's at changed, where it only said so when the pages moved.

### Held to

Nothing the parts say has changed, so the checks that hold them to the old Rust say what
they said. What changed is the Rust between a part and the screen:

- **Pictures before and after**, in the test machine (ARM under KVM, 1,024 by 768): 24 of
  them. Settings: each of its eleven pages, a long page wheeled, the background chooser
  opened and shut by Esc, the clock set to 24 hours. Files: the first sight, a folder
  opened, the list wheeled. The PDF app: a page added, words typed, the signature's box.
  Every pair the same to the pixel but for the clock's digits (and, in one, a notice
  fading).
- **The walks** of Settings, the PDF app and Files: as they should be.
- **On the emulated PC** (built on the Pi 5, run on the Pi 4): Settings, Date & time, the
  clock set to 24 hours by a press (`clock24: true` in the log), This PC.

## Four more walks: Mail, Discover, Pinch, Show me how (2026-12-29, morning)

With the hours left of the night's work, the walk through the apps (`tools/appwalk.sh`) was
given four apps it had no walk for. Nothing in Theos changed for it. Nineteen walks now.

- **Mail**: a message saved as a file (`Walk.eml`, as a mail program saves one) is brought
  on a USB stick, made for the walk and plugged into the test machine; Mail must say it
  found one mail file, and on a press open it with its one message. (A walk can now have a
  stick of its own: what fills it is a few lines in the script.)
- **Discover**: the day's article is read ("Read more"); the log must name an article and
  its size, and the file of articles read (`Discoveries.txt`), read out of the library's
  image, must hold one.
- **Pinch**: a recipe is written (its name typed, "Soups and stews" pressed, "Save
  recipe"); the cook book's file (`Pinch.txt`) must hold the recipe under its name, and
  its type.
- **Show me how**: a guide is pressed ("Play music"); the log must say that guide opened.

All four went as they should. **That they can fail**: with another kind of file on the
stick, Mail's walk says the log has no line for a mail file found; with the press for
"Save recipe" put elsewhere, Pinch's says the library has no `Pinch.txt`.

Then the whole walk with the script as it now is: 19 of 19, the stick's step on a PC kernel
built in that same run (its date looked at, after the morning's two lessons).

Still without a walk: the games, the Game Studio, the Recording Studio, the Voice Recorder
and the Camera (the test machine has no camera, and its microphone hears nothing), Backup,
Printers, and the windows that are a few lines each (the Clock, Contacts).

## The laptop's log of 29 December, the hot-plug watcher mended, a current shim, and Secure Boot kept as simple as it can be (2026-12-29, forenoon)

The stick came back from the Latitude E6530 with a log of build 1351 and a question:
should Secure Boot be dropped from Theos altogether, a free system for homes having little
to fear?

### What the log says

- **Started by UEFI**, Secure Boot off, with the key-signed loader put on the stick the
  night before: `theos: started by UEFI, Secure Boot off`.
- **The HDMI monitor**, plugged in from the start, was seen at the first look and lit once:
  `nvidia: HDMI 1: lit, 1920x1080 at 60.00 Hz, and the desktop can draw to it through
  BAR1`, the desktop spread over both (3,840 by 1,080).
- **The chip's interrupt works on the chip**: `irq: NVIDIA hot-plug interrupts by MSI on
  vector 0x92: proven`. That is the software-raised interrupt arriving. Whether a pin's
  change raises one hasn't been seen: no monitor was plugged in after the start.
- **The Settings and the Files windows' parts** were read back in 3,419 and 1,081
  millionths of a second (1,155,427 and 242,096 bytes of the PC's machine code), and used:
  the screen saver's settings were changed three times, Wi-Fi switched on and a network
  joined. Photos (30 small pictures remembered), Writer, Music, Videos and Experiments were
  opened. Nothing stopped. The PDF app wasn't opened.

### A fault it shows: the watcher listened while the chip was being started

The chip is started on another core once the desktop is ready, when a monitor was there
from the beginning. The watcher for a monitor plugged in *later* looks once a second; its
first look came while that start had begun and the chip's registers didn't yet say
"started", so it took the chip for an unstarted one, wrote its own interrupt settings into
it, and was promptly told `the chip's hot-plug interrupt came (pins changed: 0x2100200,
0x0)`. Those are pins 4 and 9, which belong to no socket (the sockets' are 1, 15 and 19):
the start's own scripts moving the chip's other pins, with the chip's interrupts as the
scripts were leaving them. A second later the watcher would have written the interrupt
registers back as it had found them, in the middle of somebody else's start. Nothing went
wrong that time. It could have.

Mended (`src/nvidia/optimus.rs`, Rust in a driver that will move with the other chips'):

- The watcher does nothing once a start has been begun (the mark `start` sets is the
  module's now, where it was `start`'s own).
- If a monitor is there at its first look and no start has begun, it doesn't listen: a
  second later the chip is started for that monitor, if nothing else has by then.
- The pins are read quietly. Looking at the sockets the full way writes a page into the log
  each time (the whole display table), which the every-two-seconds reading, used where the
  interrupt can't be had, would have done thirty times a minute. Now it reads the pins'
  levels (four registers at most) and looks the full way only when one has changed.
- **A net under the interrupt, for now.** That a pin's change raises the interrupt on a
  chip nobody has started is believed (from nouveau and envytools) and unseen. So while it
  listens, Theos also reads the pins every five seconds, and the log says so if that, and
  not the interrupt, is what noticed a monitor (`the sockets' pins changed and no hot-plug
  interrupt came`). When a laptop's log shows the interrupt line for a real plug, the
  reading goes. This is checking again, which was asked not to be; it's there so that the
  next try lights the monitor either way and says which way it was.

Not tried anywhere: nothing here has the chip. What the next log should show, started with
the HDMI cable out and plugged in afterwards: `nvidia: a monitor plugged in later is told
by the chip's hot-plug interrupt`, then at the plug `the chip's hot-plug interrupt came`
(or the line above), `starting the chip (a monitor was plugged into one of its sockets)`,
and the lighting.

### Secure Boot: kept, and kept small

The answer given, and taken: the threat is as small as it's thought to be, and that isn't
what Secure Boot is kept for. A PC with it on starts nothing unsigned, and nearly every PC
sold with Windows since 2012 has it on. Without it, a person would have to turn it off in
the PC's own setup before Theos would start, and on a PC whose drive Windows locks
(BitLocker, usual on Windows 11) Windows then asks for a 48-digit recovery key the next
time it starts. So it stays, as the one reason warrants and no further: the BIOS, UEFI and
UEFI with Secure Boot on all stay as ways in, shim is kept current, and nothing more is
built on it. (The only way for nobody to have to do anything would be a shim of Theos's
own that Microsoft signs: a yearly certificate and a review, for when Theos is public.)

What had made it feel costly was mostly one old program of somebody else's:

- **The shim on the stick (Ubuntu's 15.8) is what stopped the ASUS Q524U** the night
  before ("import_mok_state() failed: Volume Full"). A known fault: after large security
  updates the PC's record of its own start fills up, and that shim took it for fatal, with
  Secure Boot off too. Shim 16.0 says so and goes on.
- **It carried only Microsoft's older signature**, whose certificate ran out in June 2026.
  PCs that have it still accept it; new ones may be made without it.

**Debian's shim 16.1 is in its place** (`secureboot/`), signed by Microsoft with both
certificates, with Debian's key manager. Fetched from Debian and held to Debian's own
signed list of packages before it was trusted (the sums are in `secureboot/README.md`).
Ubuntu, whose build was used until now, publishes nothing newer than 15.8.

In the test machine, Secure Boot on with Microsoft's keys: the blue screen, "Enroll key
from disk" with the same keys pressed as before, and `theos: started by UEFI with Secure
Boot on (the kernel's signature checked)`; started again, no question; Secure Boot off,
straight to Theos.

**What the change costs.** Ubuntu builds shim to ignore the words some firmware hands a
program it starts from a stick; Debian doesn't. Started from the firmware's shell with
stray words after its name, the new shim looks for a program called that, doesn't find it,
says "Failed to open ... falling back to default loader" for two seconds, and starts Theos.
The E6530 does this from its F12 menu (it's why Ubuntu's was chosen on 12 December), so
those two lines may show there. The guide says they mean nothing.

`tools/update-stick.sh` replaces a stick's shim and key manager along with its loader, when
told to (`THEOS_STICK_LOADER=1`, asked of the stick's owner each time), the old ones kept
beside them and on this computer; tried on a folder standing for a stick (replaced with
the yes, left alone without it, nothing done the second time).

### Held to

- **The mended kernel**: it builds for the PC and for ARM. The apps check, 17 of 17; the
  walk through the apps, 19 of 19, its last step on the emulated PC started through the
  new shim, with the PC's kernel built in that run. The whole of `bravotest` wasn't run
  again: nothing it holds was touched (the last run, on the commit before, was 1,473
  checks with none failed). The watcher itself runs only where the chip is.
- **On the stick**: the Memorex stick's shim, key manager and loader were
  replaced that forenoon (asked, and answered yes), and read back: each the same as the
  project's, byte for byte, the loader's signature good by Theos's certificate, the kernel
  left as it was. The ones it had are beside them (`BOOTX64.old`, `mmx64.old`,
  `grubx64.old`) and on this computer. The loader is a new build of the same source, signed
  with the same key: a PC that accepted the key doesn't ask again.

### To try

- **The E6530 with the HDMI cable out as it starts, plugged in once the desktop is up.**
  The monitor should light within a couple of seconds; F12 then S either way.
- **The E6530 from its F12 menu**: whether the two lines and two seconds show.
- **The ASUS Q524U** again: the new shim should say its piece about a full log and go on.

# Games and 3D

## The games in 3D

All six games are drawn by the 3D graphics core (`g3d`). The pinball table, the card games,
Mines and Sudoku share a stage, `src/g3d/stage.rs` (it was in the games' own folder until the Experiments needed it too; the games themselves are now `apps/games`, a program of their own): a camera over a table (`look_down` moves it
back until a given box just fits), one lamp, and meshes (`block`, `plate`, `drum`, `prism`,
`bar`, `card`). What the first versions taught, measured on one core of a Raspberry Pi 4
at 840x600 (the kernel spreads a draw over all four):

- A Mines board drawn the obvious way took 225 ms a picture. Three quarters of that was
  work per pixel that didn't need doing there: the light is now worked out at each corner
  (`Matt`, one interpolated vector instead of three: for a flat face it's the same at every
  pixel anyway), and only chrome keeps the per-pixel stage (`Surface`); pictures are sampled
  by a bilinear filter in whole numbers from the full-size picture (the core's own sampler,
  with its smaller copies and slanted surfaces, cost three times as much and the games'
  pictures are seen nearly face on at about their own size); things are drawn front to
  back, shadows last, so what's hidden is rejected by depth before it's coloured; and the
  table itself is the backdrop, not a plane across the whole picture. 45 to 55 ms.
- Every draw call is spread over the cores, which costs something each time: a board's 480
  tiles are gathered into one mesh (`Batch`) and drawn at once; their faces (numbers,
  cards) are parts of one sheet of pictures drawn with the 2D canvas.
- A shadow is the thing flattened onto the table along the light and drawn dark and
  see-through with depth written and "nearer only" compared, so overlapping shadows darken
  a pixel once. Each thing's shadow is that of a plain plate, not of all its faces (a
  quarter of Sudoku's time went on shadows before). And no depth nudge: at the camera's
  distance the smallest one lifted shadows over the lowest cards.
- While nothing moves the picture is drawn four times a fraction of a pixel apart and
  averaged (`g3d::post::Gather`), so a board at rest has smooth edges; a game says what its
  picture depends on with one number (`begin(w, h, key)`).
- The pinball never rests, so what never moves on it (cabinet, playfield, rails, bumpers) is
  drawn once (four times over, smoothed) and kept with its depths; a frame starts from a
  copy of that and adds the lit lamps (their pictures laid over the playfield, one draw),
  targets, flippers, spinner, plunger, balls and the see-through ramp: 11 to 14 ms a
  picture on one core at 690x720, against 7.5 ms for the flat table it replaces.
- The pointer: a pixel's line of sight is taken to the table (`on_table`), so a click finds
  its tile or card through the camera. The card games keep their flat layout in window
  pixels and show it a card's width to the unit.

Neon Grill is now physical in three dimensions too (2026-12-08): `pinball/machine.rs`
builds the table in `math::rigid3`, in millimetres, on a playfield leaning 8 degrees
(gravity 1,400 mm/s² along it and 9,710 into it) under glass. Every wall, post, guide and
slingshot is a solid bar with round ends (`bar_points`, the same shape `table3d.rs` draws
face by face from the body); the bumpers are 20-sided drums; the flippers tapered bars the
game turns about their pivots (kinematic: their middle's speed is the turning about the
pivot, and each step they're put exactly where the game's angle says); the ramp is slabs
and side walls 3 mm thick following its path, rising to a hairpin 66 mm up (level at both
ends of the climb, so the ball meets no step), walled down to the playfield where it's low
and closed across where it becomes ball-high, so nothing gets under it; the spinner and
the gate are plates hung on two pins (the gate with a stop behind it on the lane's side, so
it swings only out of the lane); the drop targets and the plunger are blocks the game
moves. The rules read the step's hits as before; the ramp, the spinner, the gate and the
plunger are no longer scripted. What the robot player (`gamebench pinsim`, outside the
tree) and single shots found on the way:

- The flat table's walls had no thickness. Solid rails 3 to 5 mm thick left the inlanes'
  slanted channel narrower than a ball, and the robot's balls wedged there: the inlane
  guides and the slingshots' bottom corners moved 5 and 6 mm apart.
- The gate's flap first overlapped the walls at its ends and jammed open; it stops 9 mm
  short of each now.
- A rolling ball was being held back by the engine itself: on a plain slope it levelled off
  under 700 mm/s, where it should keep speeding up at five sevenths of the slope's pull. A
  ball's touching point was found afresh at the start of each small step, but the solver's
  second pass, after things had moved, pushed at that point as it had turned with the ball,
  up and forward of where it touched, against its turning. It's found afresh for both
  passes now (`World::prepare`), and a ball on an 8-degree slope reaches 2,000.0 mm/s after
  2 s, as five sevenths of the pull gives, slipping 0.07 mm/s (`mathtest`, 40 solid-body
  checks).
- With rolling right, the plunger's strike was too hard: a ball struck from rest skids,
  keeping five sevenths of its speed, then slows at five sevenths of the pull. Struck at
  1,600 mm/s it just gets through the gate, at about 2,000 it tops the arch slowly enough to
  fall into the E-A-T lanes, harder it goes round the orbit (strike 1,600 + 850 × pull).
  The plunger's face doesn't bounce the ball: it leaves at the plunger's speed.
- The smooth arch let a ball follow it all the way round and down the left wall into the
  outlane, where the flat table's 28 corners had knocked it off the wall; a rubber on the
  wall above the outlane turns orbit balls in towards the inlane, leaving room for a ball
  from the playfield to reach the outlane.
- The ramp's lip first stood over the right inlane guide's top, which threw balls over the
  slingshot; its end moved over the middle of the inlane, and the inlane walls stand 46 mm
  (as a machine's metal inlane walls do), so every ramp shot from 1,800 to 2,700 mm/s drops
  into the inlane. At 1,200 and 1,500 mm/s the ball climbs 29 and 53 mm and rolls back out.
- Flippers turn at 30 radians a second (a real one's 60 degrees in about 35 ms); a shot off
  the left one leaves at 2,700 mm/s.

The robot over ten games: 40 s and 151,347 points a game (the flat table: 68 s and
50,356), no ball outside the table, none stuck, the energy brake acting twice in all;
1.15 ms of physics a 10 ms tick on the build computer. In the ARM build in a virtual machine
on a Raspberry Pi 4: 1.45 ms of physics a tick (290 bodies, one core) and 17 ms a picture
at 692 by 655 on four cores. Nudging (N or the Up arrow) jolts
the balls and shakes the picture; V shows the whole machine three quarters on, with the
backbox showing the dot-matrix display drawn into its glass.

Starbase Breach (`games/shooter3d.rs`) uses the core directly: the deck is one mesh (a
wall face wherever something solid meets open floor, a floor and a ceiling square over
every open place), every square showing its part of one sheet of the game's 64-pixel
textures (the nearest pixel, as they were meant to be seen). Each frame the squares in
front of the player are sorted nearest first and drawn in one call, so a room behind a
wall is rejected by depth before it's coloured; the light is the ray caster's (dimmer
with distance, walls facing up and down the map a little darker), worked out at each
corner. Robots and pick-ups are boxes, drums and balls gathered into one mesh a colour,
lit facing the player. About 12 ms a picture on one core at 512 by 333 (the ray caster
drew 320 across). A robot's pieces are bodies in a small `rigid3` world with a floor;
one that gets into a wall square is sent back the way it came.

Its doors (2026-12-08). A report from a real PC, of open doors shutting and keeping the
player from going on or going back, could not be made to happen with a scripted player in
the harness: each of the 34 doors from both sides, on and off line, standing in the
doorway (1,224 passages), and nearly three hours of wandering play with the robots awake, never
left him held. So the rule was changed to one that can't do it, whatever the cause was. A
door opens for whoever walks up to it (the first thing within a square and a half the way
he is moving, forwards or backwards; Space and E still open it), stays open while the
player or a robot is within 1.3 squares of its middle and a second and a half after the
last has gone, and one that is shutting opens again for whoever comes near. With a player
who never presses Space: the same 1,224 passages, none failed; 2,733 doorways walked
into while wandering, never held, and no door shut within a square of him.

Sudoku takes 59 to 65 ms and the card tables 70 to 100 ms a picture on that one core (the
cards cover most of the table). The games' rules were not touched. A harness outside the
tree compiles these files with the real canvas, fonts, `g3d` and `math` on the build
computer, plays moves and writes the pictures, which is how they were shaped without a
kernel build for every look.

## The Experiments in 3D (2026-12-08)

All nine experiments (ten since 2026-12-11: "A beach" added, and "A pool" in place of the two glass-tank scenes) are now drawn in 3D on the same stage as the games. The stage moved
from the games' `stage.rs` into the 3D core (`src/g3d/stage.rs`), free of the kernel: it hands
its picture over as pixels (`show_into`) and takes its clock from the kernel (`set_clock`),
so `tools/mathtest` draws the scenes on the build computer with the real stage
(`mathtest scene <name> out.ppm`). The games keep a thin `games/stage.rs` (the canvas side).
The stage gained what the scenes needed: `draw` with a shader of the scene's own (the pond's
water, the coat on the ball); `shadows`, many things' shadows marked in a mask first and each
pixel darkened once (whole solids could not be given before: their faces overlap in
shadow, and darkened twice they speckled); `behind` (the ground drawn, then forgotten by
depth, so shadows needn't be told from it at a distance); `facing_point` (moving a thing at
the depth it was picked up at); pictures that repeat (`Look::tiled`); and `g3d::mesh`'s
`icosphere`. What the scenes share is in `src/sim/view.rs`: a solid's mesh from its faces,
the line of sight into a convex solid, sticks between two points, wood and grass, and
glowing things added to the light (halos, trails, ribbons).

What each became, and the mathematics it needed:

- **Blocks and balls** moved from the plane (`rigid`) to space (`rigid3`): a tower of 45
  wooden blocks laid crosswise, a pyramid of 55 cubes, 30 dominoes along an S, a bridge of
  14 planks each hinged to the next at both sides (two pins, so it swings but doesn't
  twist), Newton's cradle with each ball on two rods to the frame, and a shower of solids
  (balls, boxes, stones and cans as hulls of points, pyramids). Boxes have every edge
  bevelled, in the physics as well as the picture. The hand moves the held place towards
  the pointer a tenth of a second behind and leaves the body free to turn, so it hangs from
  where it's held. The tower settles and sleeps within 3 s.
- **Cloth, rope, jelly** in space. The flag's wind is now a sail's: each triangle pressed by
  half the air's density times its area times the square of the wind across it, and
  dragged a little along it, on cloth of a quarter of a kilogram a square metre. (The old
  wind pushed with the triangle's area as if a particle weighed a kilogram: about four
  hundred times too weak, so the flag only hung.) `pbd` gained tetrahedra keeping their
  volume (each corner's gradient the opposite face's area along its normal) and a jelly
  block cut into five tetrahedra a cube, alternate cubes mirrored so faces agree; and
  friction as positions (Macklin and others, 2014): pushed back out of the floor by a depth
  d, a particle's sliding along it is undone up to the friction times d. Checked: a dropped
  block keeps 99.9% of its volume at rest and 97.6% at the worst moment of landing; on a
  20-degree slope with friction 0.5 a particle doesn't move, on 35 degrees it slides 3.218 m
  in 2 s where Coulomb's law gives 3.214.
- **Spots and stripes** on a ball: `rd::OnSurface`, Gray and Scott on a mesh's corners with
  the cotangent Laplacian. With each corner's area a third of its triangles', spreading the
  height up the ball came back as a multiple of itself only to within 14.5% (the
  icosphere's triangles change shape near its twelve five-way corners); with Meyer and
  others' mixed (Voronoi) areas, to within 0.5%. The weights are scaled so a corner's add up
  to 1 on average, as the grid's do, and the patterns come out the same size in corners. A
  leopard's coat grows 33 separate spots on 10,242 corners; the shader mixes the chemical
  between corners and decides the colour at each pixel, so spots stay sharp.
- **Planets** in space: `orbit` is three-dimensional (the turning a vector), with `tilted`
  for an orbit's inclination about its line of nodes (Rodrigues' formula). An Earth tipped
  30 degrees comes back within 5e-5 AU after a year with its tilt kept exactly. Each globe is
  lit from where its suns are (the stage's light set per planet, the suns' pulls added by
  one over the distance squared); the comet's tail points away from the Sun, longer nearer
  it.
- **The pond** seen from its side: its surface is drawn by a shader that follows the light
  at each pixel: the slopes and the caustics' light from the wave heights (as before), then
  the reflected ray against the sky with Schlick's Fresnel (two parts in a hundred looking
  straight down), the sun's glint as a small mirror image (a high power of the angle), the
  refracted ray to the floor or a wall, and the water taking each colour by Beer and
  Lambert over the path's length. The grass, stones and their shadows are drawn once and
  kept; a picture starts from them (25 ms instead of 69 on the build computer). A pebble
  throws up drops that fall back and make rings; rain falls as drops.
- **The Mandelbrot set** as a landscape: the counts' logarithm averaged over a grid of 240 by
  180 (half while moving) for heights, from the least to the 97th centile so a few slow
  points don't flatten the rest; the colours at 1024 by 768 as the model's picture; a click
  found by stepping along the line of sight until it's under the ground.
- **Water in a tank**: the same two-dimensional drops, now in a narrow glass tank (as a wave
  flume is, where water moves only along and up and down): the field as a picture on the
  front, the top of the water as a strip across the tank, the tank tipping as gravity
  swings.
- **The sandbox**: 112 by 84 by 48 cubes with the old rules in three dimensions (eight ways
  round to slide) and wet sand: water soaks down into dry sand, wet sand slides only where it
  would drop two cubes (twice as steep), and water runs on what's wet. Only the faces that
  show are drawn. (Without soaking, water poured on sand lay scattered a cube deep all over
  it.)
- **Ink** in a dish on a table, the ink's picture worked out at three pixels a cell and laid
  on the water; the screensaver keeps the flat picture across the whole screen.

Surface tension in the tank was tried and left out. The pond has it exactly (in water's
dispersion relation); the tank's drops have none (they are only ever pushed apart). Two
ways were tried, each measured on a strip of water three times as long as wide with no
gravity, which surface tension pulls round: Akinci, Akinci and Teschner's forces (2013)
and Macklin and Müller's own, letting a drop's pressure pull where it has too few
neighbours. At the tank's spacing (0.56 of a drop's reach, under two drops a reach) neither
behaves as surface tension: Akinci's curvature force puts energy in (the strip flew apart
faster than with nothing, drops reaching 9 reaches a second against 1.6), and cohesion of
either kind holds the water together but stiffly (the strip still 2.5 to 2.9 times as long
as wide after 20 s, and the tank's dam settling 10.6 deep against the 9.7 its area makes).
At 0.3 apart the pressure's pull does behave so (the strip round to 1.08 and as compact as
a round drop, no drop astray), but the tank then has 3.5 times the drops each with 3.5
times the neighbours: 116 to 130 ms a frame on the build computer against 14, too slow for
the Pi. A drop's wobble against Rayleigh's formula could not settle its strength either: at
these sizes the drops' own jitter is as large as the wobble.

In the ARM build in a virtual machine on a Raspberry Pi 4 (KVM, four cores) at 828 by 605,
a step and a picture: ink 5.6 and 46 ms; the pond 1.2 and 24; the tank 15 and 44; the flag
2.5 and 34; the coat 10 and 53; planets 17 ms a picture; the sandbox 6.5 and 77; still
blocks and a still Mandelbrot landscape are shown again without being drawn once their
edges are smoothed. On the build computer (the same Pi, four threads) at 840 by 600:
blocks 2 to 4 ms and 23 to 30 ms; the flag 2.1 and 27; jelly 2.5 and 22; the coat 3.8 and 33;
the pond 1.1 and 25 (840 by 700); the tank 13 and 38; the sandbox 5.2 and 62; ink 4.3 and 43;
planets 12 ms a picture; the Mandelbrot set 76 ms when the view changes at full size, 41 ms
while it dives. `mathtest experiments` runs only the experiments' 21 checks.

### A beach (2026-12-11)

`sim/beach.rs`, to show two ways of doing a sea and four lights on one beach: 60 m of shore
across (the open sea at 0, the water's edge at 42 m, a slope of 1 in 15 under the sea and
1 in 9 above it, a sandbar at 27 m higher in some places than others) by 40 m along,
repeated along the shore as far as the eye sees; the far sea out to 2.4 km joined to it.
Surf is 40 strips of 160 columns of `shallow` over that floor (on all the cores), the sea
coming in at the left as three waves of 8, 7.1 and 5 seconds leaning across the shore.
Each strip on its own ran up the sand differently from its neighbours and the water's edge
was a staircase; water now passes between neighbouring strips, from the higher surface to
the lower, a share each step (as fast as a wave crosses a strip), with its flow: the edge's
step from strip to strip went from 1.1 columns on average to 0.45. Foam is made where a
front is steep and fast and where the swash runs thin and quick, carried with the water and
fading; the sand darkens where it's been wet and dries over half a minute. Swell is six
waves added up at every point, each at deep water's speed for its length, through the
floor as if it weren't there. The sea is drawn by its own shader, as the pond's is: Schlick's
Fresnel against a sky of the light's colours, the sun's glitter as two lobes (tight close
by, wide far off, where each pixel covers many small waves), the sand below through Snell's
law with the sea taking red out by Beer and Lambert (0.45, 0.075 and 0.05 a metre), the
deep sea's own colour scattered back, and foam as lace. The sky is a dome of glowing bands
in the same colours (`view::glow`), with the sun or the moon and, at night, stars. The
stage gained `camera_range` (the near and far planes chosen: the horizon is 2.4 km off).
Drops were not made a third choice: the tank's drops are 2 cm apart, and a beach's sea in
them would be millions. On the build computer (the Pi, four threads) at 840 by 580, surf
1.2 ms a step and 60 ms a picture, swell 60 ms a picture; in the ARM build in a virtual
machine on the Pi (KVM, four cores) at 604 by 437, about 120 ms a picture (the Experiments
are an app now, built for size, and pictures there take about twice the build computer's
time: ink 44 ms at that size). The pixels' ripples, sand marks and lace use the quick sine
(`math::trig`, 54 to 45 ms a picture against `libm`'s), and the sand's mesh is made once.
(Floors in `shallow` first made the tank's columns 1.7 times slower, 0.6 ms a frame: a
face's sums were in closures the compiler didn't inline; as a function marked to be
inlined they're back to 0.35 ms.) `mathtest scene beach`
(and `beachnoon`, `beachsunset`, `beachnight`, `beachswell`, `beachswellsunset`) draws it.

## A pool (2026-12-11)

The two glass-tank scenes ("Pouring water": drops; "Waves in a tank": columns along the
tank) looked rough (a flat blue slice seen through the glass) and were replaced by one:
"A pool" (`sim/pool.rs`), a tiled basin 1.6 by 0.9 m set into a terrace, seen from above.

- **The water**: `math::basin`, the shallow-water equations both ways over a flat floor,
  128 by 72 columns (1.25 cm), on a staggered grid (Müller's height-field water, 2008):
  speeds carried along with the water (looked up where it came from), sped up down the
  surface's slope, then each face passing its upstream column's water, a column never
  giving more than it holds. No water is made or lost, no depth goes below zero, still water
  stays still. Each row on a core of its own (3.7 ms a frame on four of the Pi's, 9 short
  steps; 9 ms in the app under KVM). `mathtest basin` (5 checks): still water; the pool's
  first slosh 2.284 s against 2L/√(gh) = 2.285 s; a pebble's ring going out at 1.360 m/s
  against √(gh) = 1.401, the same along x and y, within 4% along the diagonal (a dent
  narrower than three columns made squarish rings: the pebble, rain and pour dents are
  2-3.5 cm); water kept to a part in 100,000. What it doesn't do: a dam let go onto a dry
  floor gets the depth where it stood right (0.4575 m against Ritter's 0.444) but its front
  runs well behind (2.2 m out after 1 s, Ritter 5.3): this way of working the water out
  doesn't keep its momentum. `math::shallow`'s Kurganov-Petrova scheme is the one for that
  (it stays, for the beach); the pool is never dry.
- **The light**: the surface drawn with a shader of its own: the normal from the water's
  slope plus a breeze's small ripples (four sines, 3-9 cm), Schlick's Fresnel, the sky or
  the walls above the water mirrored (the reflected ray followed to the wall it meets), the
  sun's glint where the walls don't shade the water, and through it (Snell) the floor or a
  wall reached by the bent ray (or a toy, as a ball), the water taking red out by the path
  (0.9, 0.16, 0.10 a metre) and giving back its own colour. The caustics: every corner of
  the surface refracts the sun and is followed down to the floor; each little patch lands as
  a patch of floor, brighter by how much smaller it lands (its area against the patch's),
  added up on a 256 by 144 picture of the floor (each patch filled as two triangles) and
  softened. Corners the walls keep the sun from land nowhere: the walls' shadow falls on the
  water and the floor. Night: two lamps in the long walls (inverse square, through the
  water), the moon's caustics fainter. 83 ms a picture in the app under KVM at 604x437.
- **The toys**: ducks and beach balls float at the water's level (a damped spring to it),
  lean with its slope, drift with it and slide down its waves, push it along where they move
  through it, bump into each other and the walls; dropped in, they splash.
- **QEMU** (ARM KVM, 800x600, `open=Experiments`): the list's "A pool" at (60, 165); the
  buttons along y = 67: Again 247, Rain 321, Pour 391, Waves 469, Slosh 549, Ball 619, Light
  705. `mathtest scene pool|poolevening|poolnight|poolpour|poolwaves|poolslosh|poolrain|
  poolball out.ppm [w h seconds]` draws it on the build computer.

## Smoother edges, shadows, contact shading in 3D (2026-12-14)

The user asked for the three steps offered after "would leaving Vulkan's design give better
graphics?" (no: the processor is the limit). Details and timings in
[3d-graphics.md](3d-graphics.md).
- `src/g3d/mod.rs`: `Target::samples` (1 or 4), `Target::multisampled`, `Resolve`,
  `SAMPLES4`, `Pipeline::write_alpha`; `raster::<S, NS>` with spans, stepped edges, `f4`
  varyings; a depth-only target (empty `color`) for shadow maps.
- `src/g3d/stage.rs`: `Quality`, `auto_quality`, `phases_us`, `take_note`; buffers split
  into `work` (samples) and `px` (the finished picture, only after `end`); `flat_shadows`
  (table shadows by numbered marks, turned-away faces culled), `cast_shadows` (shadow map),
  `contact` (ambient occlusion), `sample_mip`, `from_kept` (the pinball's per-picture start;
  it now calls `end` each picture). The apps set the stage's clock themselves
  (`g3d::stage::set_clock` in apps/games and apps/tools: each app has its own copy of the
  core), or pictures time as 0 ms and nothing is ever left out.
- `tools/g3dtest`: `multisampling()`, `stage_rules()` (150 checks), `g3dtest stagebench
  [out]` (per phase; `STAGE_ONLY=plain` etc. for one setting). The old core's timing came
  from a copy of `src/g3d` at the last commit with the same scene.
- AVX2 wasn't used: apps' registers are saved with FXSAVE (128 bits), so 256-bit code in the
  shared core could be corrupted on a task switch; `math::f4` (SSE/NEON) instead.

## 3D speed (2026-12-14, later)

"Please continue working on the speed." What and how fast: [3d-graphics.md](3d-graphics.md).
- `src/g3d/mod.rs`: `Tri` holds edge values and planes; `Spans`; `raster::<S, NS>` with the
  `scan` (a call a pixel) and run paths; `Shader::RUNS`/`run`, `Run`, `run_by_fragment`,
  `use_runs`; assembly in parallel parts (a triangle's number: part << 11 | place).
- `src/math/f4.rs`: `to_int`, `I4` with `to_i4`, `splat_i4`, `pack`, `part::<SHIFT>`, `part0`,
  `load_i4`, `store_i4`, and `sqrt1`.
- `src/g3d/stage.rs`: `Matt::run`, `Mark::run`, `Caster` runs; `mixed_px`, `sample_mip_px`;
  `Lamp` (the shadow map and `hidden`), `finish` (samples into pixels with shadows),
  `fill`, `check_runs`; `first_waits` (lazy averaging). `post::Gather` keeps its tables.
- `tools/g3dtest`: `parts` (a pixel's and a triangle's cost; `PARTS_ONLY=floor|picture|
  blocks|shadows` for a profiler), a waiting-thread runner for timings, checks of runs
  against the fragment stage (160 checks).
- Found by the apps' overflow checks in QEMU, not by g3dtest: `1u64 << 64`. g3dtest was then
  run once with `CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true
  CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true` (checks, `stagebench`, `parts`): clean.
- Profiling on the Pi: `. ~/.cache/theos-vp9/perfenv`, then perf record/annotate on
  `target/.../g3dtest parts` built with `CARGO_PROFILE_RELEASE_DEBUG=true`.

## The game layer, and Bravo's `game` and `game3d` (2026-12-15)

Asked for: "start working on the game support side of software with the math core,
graphics engine and sub Bravo prepared for a game studio to be built on top", and then
"I would like the sub language to be 3d as well for games". The layers, what was decided
and the order of work towards the studio: [games.md](games.md).

- **`src/game`** (kernel-free, like `src/math` and `src/bravo`): `World` (flat, on
  `math::rigid`) and `space::Space` (on `math::rigid3`), each a list of `Thing`s beside
  the physics' own list of bodies, the two kept in step (`things[i]` is `bodies[i]`; the
  physics moves bodies down when one is removed, and so does the list). A thing's number
  only ever goes up, so the list is in order and a number is found by halving
  (`place_of`); a number that isn't there is a thing that was taken away.
- **What a game's words become**: *fixed* is no mass; *upright* is no moment of inertia
  (`rigid3::Body::weigh_as`, new, since the 3D body keeps its inertia to itself);
  *driven* is a kinematic body; a *ghost* is a sensor that is also kinematic (a sensor
  with mass would fall for ever). `weigh` sets all of it afresh from what the thing now
  is.
- **Two things the physics doesn't do that a game needs**: it puts resting bodies to
  sleep and then reports no contacts for them (switched off: `sleeps = false`), and it
  only tests pairs one of which forces can move (the layer tests the others itself after
  each step, with `rigid::touching`, new, and `rigid3::touching`, after a quick check of
  how far apart their middles are).
- **Scenes** (`scene.rs`): a line a thing; what's said about a thing after its place and
  size is read by one function for both kinds of world (`said`), each world then doing
  what was said. A scene is read into a fresh world and only then takes the old one's
  place, so a scene that can't be read changes nothing.
- **Bravo's side**: `Thing` is a type only the checker knows (`Type::Thing`); to the
  interpreter a thing is its number, a whole. So nothing in the interpreter changed but
  the room for what a word is handed (eight things now: a block in space takes seven).
  `game` and `game3d` have the same words with other numbers of things; a file uses one
  or the other, which the checker holds it to. `play.rs` hands each word to the world;
  whoever runs the program keeps the worlds and does `draw` itself.
- **Drawing**: flat, `Paper::thing` (a block by its corners, a ball with a mark that
  shows it rolling, its caption in black or white, whichever shows); in space,
  `apps/docs/src/view3.rs` puts the things on `g3d`'s stage (a block's mesh made once a
  size, the core's sphere scaled) and hands the picture to the paper, so what a program
  writes over it with the `graphics` words still works. The docs program now builds the
  3D core in.
- **Checked** by `tools/bravotest` (which now builds `src/math` and `src/game` too): a
  ball's fall lands in the frame the sum says (43), a tower of five bricks stands, a
  driven cart takes four coins in the frames it reaches them, a scene comes back the
  same, a crate in space comes to rest on the ground at its own half height. Tried in the
  test machine as a Raspberry Pi and as a PC: `roll` and `space` from the test library,
  by `launch`.
- Not made: pictures for things, joints, other shapes, tiles, behaviour that belongs to a
  kind of thing, picking through the eye in space; see games.md's table.

## Things joined in a game (2026-12-15, evening)

The game-studio list's third item, the first half ([games.md](games.md)).

- **`src/game`:** `World::{hinge, pin, rod, rope, hang, let_go, joined}` on the core's
  `rigid::Joint` (`Link::Pin`, `Rod`, `Rope`): a hinge is a pin between two bodies at a
  point of the world (each body's own point for it worked out with `Body::local`), a pin
  the same against the world itself, a rod and a rope between middles. Taking a thing
  away takes its joins (the core's `remove` already did). `draws` adds a line for each
  rod and rope and a small mark at each hinge (`Outline::Line`; a mark is a `Round` with
  `id` 0), over the things.
- **Scenes** keep joins as lines after the things, naming them by their place among the
  lines above: `hinge 5 4 200 200`, `pin 3 300 80`, `rod 6 7`, `rope 8 7 80`,
  `hang 2 60 60 60`. An older Theos stops at the first of these with "isn't something
  this Theos knows", as a scene from a newer one is meant to.
- **Bravo:** `hinge`, `pin`, `rod`, `rope`, `hang`, `let_go` in `use game`, and four words
  that read a thing's look back for a studio's panel: `colour_of`, `caption_of`,
  `wide_of`, `tall_of`. Not in `game3d` yet.
- **Tried** with `tests/run/game_joined.bravo` (a pendulum stays its rope's length from
  its nail, a door hangs under its pin, crates stay a rod apart, a scene's words read
  back give the same words) and `swing.bravo` in the test machine.

## Smaller numbers where a computer gains: the grain filter in 16 bits (2026-12-17, late)

The first step of the to-do in [STATUS.md](../STATUS.md), "quicker 3D and 2D with smaller
numbers". The ray-traced view's grain filter (`g3d::post`, the à-trous filter in
[3d-graphics.md](3d-graphics.md)) reads, for each of the 25 taps of each of its five
passes, planes of numbers about the pixels round it: the surface's normal and depth (and
how far apart depths may be), and the light being filtered, written again after each
pass. Those planes can now be kept as 16-bit floats instead of 32-bit; every sum is still
done on 32-bit floats, four pixels at a time as before.

- **`src/math/half.rs`**: to and from 16-bit floats in software (`to_f16`, `from_f16`:
  nearest, ties to even, small numbers and infinities as IEEE 754 says), and four at a
  time by the processor's own instructions where it has them (`load4`, `store4`): F16C on
  a PC (`vcvtph2ps`, `vcvtps2ph`; Intel since Ivy Bridge, the E6530's, AMD since 2012;
  `available` also asks that the AVX state they live in is switched on) and NEON's
  `fcvtl`/`fcvtn` on every 64-bit ARM. `half::check` holds the software against all
  65,536 halves and the halfway points between neighbours, then every half and 100,000
  random floats through the processor's own conversions. One difference is allowed: Theos
  runs a PC's vector unit flushing numbers too small to be normal to nothing (for speed),
  and QEMU's PC then gives nothing for a number under 2^-14 (about 0.00006), even one
  that would round up to 2^-14; nothing else differs. The kernel's `selftest=grain` runs
  this and the 16-bit filter's check on a PC (`./test.sh --cpu max --cmdline
  selftest=grain`: both passed), `tools/g3dtest` on ARM.
- **`post::Num`**: the filter is generic over how its planes are kept, `f32` or
  `post::Half`, which loads and stores four at a time through `half::load4`/`store4`
  (values past 65,000 held there). `post::Grain` is `Full` or `Half`.
- **Each computer chooses** (Settings > Display > Drawing, "Smaller numbers": Automatic,
  On, Off; `numbers=` in Settings.txt; moved to This PC > Processor on 18 December, when it
  came to cover the natural voice too). On Automatic the first pictures' filters go one way
  and then the other, each timed a pixel; after three each way 16-bit is kept if its best
  was at least 5% quicker, else 32-bit, for as long as the app runs. The 3D Viewer says
  once in the log what was found ("3d: the grain filter took X ns a pixel with 16-bit
  numbers, Y with 32-bit: ... kept on this computer"). Where the processor can't convert
  them itself 16-bit is never used and the row is greyed.
- **Held to the full path** by `tools/g3dtest`'s checks: on a made-up picture the 16-bit
  filter's light is within 3% of the 32-bit filter's at worst and 0.2% on average;
  `g3dtest denoisebench` puts both on the screen: 0.015 of 255 apart on average, 2 at
  most.
- **Measured on the Pi 4's processor** (Cortex-A72), a 1280x800 picture: on one core
  16-bit is the slower (2,531 ms a filter against 2,053: the conversions cost more than
  the memory they save); on all four it's the quicker (789 against 848 ms, 7%), because
  with four cores reading at once memory is what holds them back. That is why it's
  measured where it runs rather than decided by the processor's name.
- Left of the to-do, in order: 16-bit depth for the lamp's shadow map; the desktop's
  glass, shadows and scaling in 16-bit whole numbers; 8-bit sums where the processor has
  dot-product instructions. The E6530's log will say what its own processor found.

## A beach that looks more real (2026-12-17, late)

Asked for: "see if you can make the ocean in experimental look more real, the waves look
pretty good but I think the water, sky and beach are missing color or texture". The waves
(the shallow-water strips and the swell) are as they were; everything drawn over them is
new or changed (`src/sim/beach.rs`). How it looks: [features.md](features.md),
Experiments.

- **A flat horizon.** The sea was drawn over the worked-out stretch three times over, 120 m
  along the shore, and out to sea from there: seen at an angle, its far end rose into a
  hill against the sky. The sea and the sand now go on along the shore to the horizon on
  either side (`rows_along`: the stretch's rows, then rows further and further apart).
- **The far sea.** It was a flat mirror of the pale horizon, because the small ripples are
  only drawn near by. They're still counted further off: a sea in a light wind leans about
  0.15 either way on average (as Cox and Munk measured from the sun's glitter on it), so it
  faces the eye more squarely, mirrors less, and mirrors the bluer sky higher up. The
  floor goes on down beyond the stretch (a metre in twenty) and the water's own murk
  (`CLOUDY`, every colour 0.10 a metre, beside the red, green and blue it takes) hides it a
  few metres down: turquoise over the sand and the sandbar, deep blue further out.
- **The shallows.** The floor is the sand (lighter than wet sand in the air), lit through
  a moving net of caustics (`caustic`): each ripple is a little lens, the light through a
  point of the surface lands where the slope there sends it, and a patch of floor is as
  bright as one over how much the landing squeezes it, the Jacobian, worked out from seven
  ripples' curvatures. Where it comes near nothing are the bright lines. Sharp in the
  shallows, softer deeper, and left out where a pixel is too big to show them. The
  regular stripes the floor had are gone.
- **Clouds.** A layer 1.5 km up drifting on the wind, at every pixel of a sky dome drawn
  by its own shader (`SkyDome`), looked up in a square of noise made once with the scene
  (`Tile`: 256 by 256, smooth noise at five sizes, then spread evenly from 0 to 1 so that
  a light's cover of 0.3 covers 30% of the sky). Greyer where thick, in their own shade on
  the side away from a low sun, their thin edges shining near it; gold and pink at sunset,
  moonlit at night. They dim the sun or moon in front, hide the stars behind, and the sea
  and the wet sand mirror them. The sun's tight glow was widened by a second, tighter one
  in its place (the whole sky had gone the sun's colour at sunset).
- **The sand** has its own shader (`SandLook`): patches from 10 m to half a metre; grains
  near by, now and then a dark one or a pale bit of shell; ripples the wind has made, 13 cm
  apart, where it's dry; darker where wet; and where the sea has just drained off, a film
  that mirrors the sky and the sun. Detail is shown only where a pixel is a quarter of its
  size or less (`shown`; how far a pixel reaches comes from the triangle's own rates of
  change, `DERIVATIVES`), so nothing shimmers. It's lit by the sun and by the sky's colour,
  at the brightness the eye settles to (`Lit`): not dim in the morning's low sun, darker
  than the sky with the sun low in front.
- **Haze**: the sea and the sand fade towards the horizon's colour that way with distance
  (half by 3 to 6 km, by the light).
- **Cost.** Timed by `tools/mathtest scene beach...` on the Pi 4's processor: one core at
  the app's 604 by 437, 237 ms a picture before and 326 after; four cores at 840 by 580,
  121 before and about 160 after. To get there: a quick 2 to the x (to a part in 10,000;
  `real`'s is right to the last bit and too slow for every pixel), fewer noise lookups,
  and no haze nearer than 25 m (it would change less than 1%).
- Tried in the test machine (64-bit ARM, KVM): all four lights and both waters. In QEMU at
  800x600 the beach's row in Experiments is now at (52, 211), Water at (345, 67) and Light
  at (475, 67).

# Graphics cards, screens and boards

## More NVIDIA cards: HDMI and Turing (2026-12-13, later)

`src/nvidia/light.rs` lights a second monitor on RTX 20 and GTX 16 cards (Turing, chipsets
0x162..=0x168) as well as RTX 30 (0x172..=0x177), and on HDMI or DVI sockets as well as
DisplayPort. Followed nouveau; nvdriver was only looked at for facts (its HDMI goes through
NVIDIA's GSP firmware, so nothing there was used). Neither is tried on hardware yet.
- HDMI/DVI: `choose()` takes DCB outputs of type 2 (TMDS) too, in the VBIOS's order, asking
  for the EDID over the socket's I2C lines (`optimus::ddc_edid`: gf119 bit-banged port
  0x00d014 + port * 0x20; a pad shared with an AUX channel switched to I2C and put back).
  No link training; the head's HDMI packets and scrambling off (`dvi_mode`, gv100
  `hdmi_ctrl` disabled and gm200 `scdc` 0), protocol 1/2 (TMDS A/B, one link); pixel clock
  up to 340 MHz for an HDMI monitor (its vendor block's limit if lower; `hdmi_max_khz`),
  165 MHz for DVI. So no sound and full-range RGB, as DVI.
- Turing's differences from Ampere (`turing()`): pixel clock registers (tu102
  `devinit_pll_set`: 0xef10/0xef04/0xef0c/0xef00), output clock (gf119 `sor_clock`:
  0x612300, TMDS speed 0x0a << 18), DisplayPort link clock (`bw << 18`), BeforeLinkTraining
  one script after the spread script (Ampere's table by rate is `AMPERE_IED_HACK`), and
  window storage MEMORY_LAYOUT = PITCH (C57E bit 4; C67E has no such field).
- `mod.rs`: Turing's video memory size from 0x100ce0 (gp102 `fb_vidmem_size`; the RTX 3080
  reads 0x288 = 10240 MiB there too), hot-plug pins at 0x00d610 before Ampere, and HDMI/DVI
  monitors' EDIDs in the connector report (names in Settings, and "waiting" monitors).
- Checked on the host: `hdmi_max_khz` on the EDIDs saved from earlier tries (ASUS VG249
  340 MHz, the LG's HDMI EDID 300 MHz, its DisplayPort EDID and laptop panels none).
- Read in a first log: "DCB output N (connector C, HDMI/DVI): a monitor answers on I2C",
  "HDMI monitor: pixel clock up to 340 MHz", "HDMI packets were ...: off", the supervisor
  steps, "output clock ...", then the window's lines as on DisplayPort.

## Two screens at start: the loader's black screen (2026-12-13, last)

The RTX 3080 PC went black straight after its firmware's logo with the ASUS on HDMI and the
LG on DisplayPort (no log: Theos never started). Reproduced with
`QEMU_EXTRA="-device secondary-vga" ./test.sh` (OVMF lights both cards): the loader stopped
with "the screen has no 32-bit framebuffer". It took the console's graphics output, which with
two screens is EDK2's ConSplitter: Blt only, no picture memory. Limine (which this PC last
started with, in November) uses the real outputs.
- `loader/src/main.rs` `screens()`: every graphics output with 32-bit pixels at an address,
  the console's first, the same picture only once (at most 4); all are passed on as
  framebuffers, mapped write-combined, and listed in the memory map (`convert` takes a list
  and allocates nothing after leaving the firmware).
- `fail()`: white on red on a cleared screen for 30 s, then `Exit` back to the firmware (its
  next boot entry) instead of hanging on a dark screen.
- Kernel: a second framebuffer from the firmware (`display::set_firmware_second`) gets the
  desktop (`use_second`), as a monitor Theos lights does; with "Main screen only" it's
  cleared to black. `display::screens()` counts it, so the NVIDIA driver doesn't try to light
  a monitor the firmware already shows.

## NVIDIA: the laptop's dark HDMI, and sound over HDMI (2026-12-15)

[graphics.md](graphics.md) has the account; this is how it was worked out.

- **Reading the laptop's dump.** `NVREGS.BIN` is ranges of (start, count, values). The
  engine's copy of each head setting is at the address nouveau's own table gives
  (`g84_disp_core_mthd_head`, kept as `evo::HEAD_REGS`): the value being put together
  there, the one in use four bytes on, head 1 0x540 further. Reading that table from
  memory had several addresses wrong, which is why the 7 December notes disagree with
  the 15 December ones about what was kept; the 15 December ones are right. The reset
  values are worth knowing (a raster of 8 by 5, a cursor control of 0x20000000, usage
  bounds 0x300 and 0x100): a setting that "was kept" may only have been sent its own
  reset value. Head 1, never touched, shows them.
- **Comparing with nouveau means all of nouveau.** The mode set's commands had been
  held against `head507d.c` and found the same more than once. The step that was missing
  is in none of the display files' mode-setting code but at the end of the engine's
  start-up in `nvkm/engine/disp/base.c`.
- **`tools/nvtest`** says what a VBIOS's start-up scripts leave undone (`nvtest ROM run`
  prints each I2C step passed over and each clock asked for), and its pretend engine now
  has heads that drop their timing (`Faults::timing`, `Faults::head1`). The ROM is the
  laptop's own, from the stick's log folder; it's never put in the repository.
- **Sound over HDMI** is `nvidia/hdmi.rs` (the sums: kernel-free, checked) and
  `audio.rs` (`hdmi_on`). envytools' register files for this engine are kept beside the
  other references (`~/.cache/theos-nv/ref/envy`): they name the head-in-use flags
  (0x610050) and the register for single commands (0x610300) used above.

## Raspberry Pi 5 (2026-12-13)

Written from the community firmware's sources (worproject/rpi5-uefi v0.3 and its
edk2-platforms `rpi5-dev` branch, kept in ~/.cache/theos-pi5/src); no Pi 5 to try it on.
- Detection: `firmware::raspberry_pi5()` (a table with OEM "RPIFDN", table ID "RPI5").
- RP1: `firmware::rp1_base()`: the DSDT (`firmware::dsdt()`, from the FADT) holds
  `Name (PBAR, <qword>)` patched by the firmware (0xABCDEF0123456789 = not found); else
  0x1F_0000_0000; accepted when RP1_SYSINFO's chip ID ends in 0x1927. The USB controllers
  (DWC3, generic xHCI at offset 0) at PBAR + 0x20_0000 and + 0x30_0000, 1 MiB each
  (`Xhci::init_mmio`; the firmware's PCIe inbound window is 1:1, 64 GB, so DMA addresses are
  physical); non-coherent (`_CCA 0`): `memory::set_dma_uncached`.
- No PCI on a Pi 5: the MCFG points at each controller's EXT_CFG_DATA window (bus 0 only,
  one device at a time), not ECAM.
- SD: SDIO1 at 0x10_00FF_F000, 200 MHz (Raspberry Pi's device tree: clk_emmc2).
- Cores: the MADT's MPIDRs (0x000, 0x100, ... on the A76; the loader masks MT/RES1 bits).
- Image: `tools/get-pi-firmware.sh --pi5` (sha256 checked), `RPI5_EFI.fd` +
  `bcm2712-rpi-5-b.dtb` on the Pi stick, config.txt in `[pi4]`/`[pi5]` sections.
- QEMU check of the non-PCI xHCI path: boot option `testmmioxhci=<BAR>` (the controller's
  address is now in its "xhci ...: registers at" line; QEMU ARM's is 0x8000008000): keyboard,
  mouse and a click worked.
- Read in a first Pi 5 log: "theos: Raspberry Pi 5 (N MiB)", "rp1: peripherals at ... chip ID",
  the two "xhci RP1 USB n" lines and their ports, the SD card, "smp: ... cores".

## More from the firmware: processors, temperatures, fans, interrupts (2026-12-17, later)

Now that the reader of the firmware's code is Theos's own, more of what laptops' firmware
says is read and used. First, the E6530's log of this morning's build (de00494) settled
the reader on real hardware: the lid, 96 brightness levels, three battery bays and the
embedded controller found, the battery read (93%, discharging, "DELL 5CGM4A7" LION
Samsung SDI), the NVIDIA chip's VBIOS from the firmware's `_ROM` (59 KiB in 27 ms); the
first reading took 657 ms where the crate took 1,498 ms on the same laptop.

- **Tables loaded at run time.** The reader does `Load` (a table the firmware keeps in
  memory, from an operation region or a buffer, checked for its kind, length and check
  sum) and `LoadTable` (by signature and names, through `firmware.rs`). Many laptops keep
  their idle states and their other cores' speeds this way, loading them only once told
  what the system handles.
- **The processor** (`src/processor.rs`). Each processor object is told what Theos
  handles: `_OSC` (Intel's processor UUID), else the older `_PDC`, with the capabilities
  Linux gives (C-states by MWAIT, speeds by the processor's own register, worked out from
  CPUID). Then the first one's speeds (`_PSS`), the fastest allowed now (`_PPC`), how
  speeds are asked for (`_PCT`) and its idle states (`_CST`: each one's MWAIT hint,
  latency and power) are read. Used: the speed control goes no faster than `_PPC` allows
  (Intel's ratios, AMD's states; the firmware lowers it when hot or on a weak charger, and
  says so with `Notify (CPU, 0x80)`, which is followed), and deep idle no deeper than the
  firmware lists. The E6530's tables list one state deeper than Theos's own choice (C7,
  MWAIT 0x30, against C6); Theos keeps its own there.
- **Temperatures and fans** (`src/thermal.rs`). Thermal zones: `_TMP` every ten seconds
  (at once when the firmware notifies the zone), and its limits. Past `_CRT` twice in a
  row Theos turns the computer off, safely, as from the menu (before the hardware cuts
  the power); past `_HOT` it sleeps; past `_PSV` the processor is held down a step each
  look (no boost, half speed, the slowest) and let go a step at a time 2 °C below; past
  each `_ACx` its fans (`_ALx`: power resources or fan devices) go on, and off again 2 °C
  below. Zones are asked to prefer fans (`_SCP (0)`), as Linux asks. Fans (PNP0C0B): their
  speed from `_FST`. A zone whose `_TMP` fails three times in a row is left alone.
  Settings > This PC has a new card, "Inside the computer": each zone's temperature (and
  where Theos turns off), each fan's speed; and the processor card the firmware's speeds
  and idle states.
- **Interrupt routes** (`src/pciroutes.rs`). Every bridge's `_PRT`, through link devices
  (PNP0C0F: their `_CRS`) where it says so, after telling the firmware the I/O APIC is in
  use (`\_PIC (1)`). Theos polls its devices, so nothing takes these yet: they're kept
  (`aml::pci_route`) for drivers that will.
- **Names in packages** keep where they point: a power resource or link device named in a
  package becomes its path (found by the search rules, since a package may name what's
  defined after it), so `_ALx` and `_PRT` can be followed.
- **Checked** with `tools/acpitest` on the 90 laptops: the battery and laptop readings
  exactly as before. Of the 79 that get that far, 65 accept the capabilities (64 by
  `_OSC`, one by `_PDC`; the other 14 have nothing to tell, mostly AMD laptops and two
  Chromebooks), 15 load more tables when told, 77 list idle states, 75 speeds, and 67
  have thermal zones (one to ten; their temperatures are made up, the embedded controller
  being pretend). Four ThinkPads' `_TMP` waits on hardware the pretend one doesn't have.
  The E6530's tables laid out as on the laptop (the three it loads itself in `dynamic/`,
  handed over when its code asks): told by `_OSC`, the firmware loads Cpu0Cst, ApIst and
  ApCst; idle states C1, C2 (MWAIT 0x10, 80 µs) and C3 (MWAIT 0x30, 109 µs); the zone
  THM, critical at 107 °C; 100 interrupt routes straight to the I/O APIC.
- **In the test machine:** `tools/acpitest/tests/qemu/thermal.aml` (`./test.sh --smp 4
  --acpi-table tools/acpitest/tests/qemu/thermal.aml --expect-exit --seconds 160`), a zone
  that warms a degree a second: its fan went on at 50 °C, the processor was held down
  three steps past 60 °C, and past 75 °C twice Theos turned the computer off. QEMU's own
  128 interrupt routes go through its link devices to inputs 20 to 23. The battery and
  laptop tables as before.
- **Left:** deep idle as deep as the firmware lists (C7 on the E6530), tried as carefully
  as deep idle was; interrupts taken through these routes (a laptop with nothing polling
  sleeps deeper); desktops, whose firmware's code Theos still leaves alone. (The first two
  are taken up in the next section.)

## Devices that wake Theos, and a check of this computer (2026-12-17, evening)

Two pieces of work from one list, aimed at fast, frugal and safe.

**Devices that interrupt** (`src/irq.rs`). Theos's drivers look at their devices in the
main loop, and until now the loop also had to wake every 30 ms just to ask a USB keyboard
or mouse, a Bluetooth adapter or the joined local network whether they had anything (2,004
wake-ups a minute, idle, in the test machine with a USB keyboard and mouse). Now a device
with message-signalled interrupts (MSI-X or MSI: every PCI Express device has one) can
wake the first core itself, on a vector of its own (0x90 to 0xCF, handed out in turn).
Three rules:

- **The interrupt only rings a doorbell.** No driver code runs in it: it notes which
  device it was (one bit), counts it, acknowledges the local APIC and returns; the driver
  runs in the main loop as before. Nothing a device sends reaches further than that bit.
- **Proven before trusted.** Each device is made to send one interrupt on purpose when
  it's set up: the USB controller a command that does nothing (No Op, type 23), the Intel
  network card a link change it raises itself (ICS). Only if it arrives within 50 ms (or
  is waiting at the local APIC) is the device trusted; otherwise its interrupt is
  switched off and it's asked as before, and the log says which.
- **A storm guard.** More than 2,000 interrupts in a tenth of a second from one device
  (a fault, or a device that means harm) and it's silenced: masked at once where that
  needs no lock (an MSI-X entry's own mask; MSI where configuration space is memory,
  ECAM, which every PCI Express PC has), else at the main loop's next turn; its old-style
  interrupt line held off too (the command register's "interrupt disable"); its devices
  asked again; a line in the log.

The devices moderate themselves too: the USB controller sends at most one a millisecond
(IMOD 4000, in 250 ns steps), the network card the same (ITR 3906, in 256 ns steps), so a
burst is one wake-up. After deep sleep and hibernation every proven source is set up
again (the firmware restores a device's header, not its interrupt registers); a device
set up again keeps its vector and is proven again.

Done for USB 3 controllers (xHCI, interrupter 0) and Intel's wired network cards (MSI
only: on the 82574 MSI-X wants its causes mapped to entries, IVAR). After the
controller's interrupt the driver clears "event handler busy" even when the events were
read before it came, or no other would come; the network card's causes are read (which
clears them) before its ring. With them heard, the main loop's longest sleep is a tenth
of a second, as with a PS/2 keyboard; while sound plays it's now 50 ms (it was 10: sound
is queued 300 ms ahead); with the screen asleep and nothing to ask, a second (it was a
quarter).

In the test machine (4 cores, a USB keyboard and mouse, idle, a minute after start):
631 wake-ups a minute, against 2,004 before. With the local network on as well (an
e1000e card on QEMU's network): 629. Typing into Notes and the pointer as before. Deep
sleep and back: the controller set up and proven again on the same vector. Boot option
`irqstormtest` floods the USB controller's vector 40 s in: silenced after 2,000 in a
tenth of a second, and the keyboard and mouse asked again (2,211 wake-ups that minute).
The log: `irq: USB 1b36:000d interrupts by MSI-X on vector 0x90: proven`, and once a
minute `irq: interrupts in the last minute: USB 1b36:000d 0, network (Intel) 0`. On the
Raspberry Pi nothing changes yet (`src/irq_none.rs`: its PCI Express controller's MSI
isn't set up).

**The firmware's deeper idle state, measured** (`cpu::DeeperTrial`). The E6530's firmware
lists C7 (MWAIT 0x30) below Theos's own choice from the processor (C6). Deeper isn't
always cheaper (a core woken often fills its emptied caches again), so it's measured on
the computer: once deep idle itself is confirmed, 90 seconds after start, a minute at
Theos's own depth, then (the mark `deeper_idle=1` saved first) a minute at the
firmware's, each with the package's energy counter (RAPL), the first core's time awake
(MPERF) and the C7 residency counters. Kept (`deeper_idle=2`, and used at once at later
starts) unless both minutes were quiet (the core awake under 5%) and the deeper one drew
over 5% more (`=4`: back to Theos's own). A start that finds `1` leaves it off (`=3`);
switching off from the menu during the trial puts `0` back. The two minutes go to the log
(`cpu: idle at MWAIT hint 0x20: package 2.31 W, ...`). Also fixed: the firmware's limit
on idle depth is read on another core and could arrive before Theos chose its own depth,
in which case it was lost; now whichever comes second applies both. Boot option
`fakedeepidle` plays the E6530's case in QEMU (the cores only halt): the trial ran its two
minutes and kept the deeper state, and the next start used it at once.

**The processor's guards** (`cpu::guards`, every core as it starts, and again after deep
sleep): SMEP (the kernel never runs code from an app's memory) and UMIP (an app can't run
SGDT and the like) where the processor has them. Theos's loader never marks the kernel's
own pages as reachable from an app, so nothing of the kernel's is affected. The E6530's
Ivy Bridge has SMEP, not UMIP. SMAP (the kernel touching an app's memory only on purpose)
is left for later: every place the kernel reads an app's memory would have to say so.
Tried with `--cpu max`: the desktop, a game running separately (Neon Grill), deep sleep.

**Check this computer** (`src/checkup.rs`; Settings > This PC, "Check now"; boot option
`checkup`). Fourteen steps, each short, one a turn of the main loop so the screen shows how
far it has got:

| Group | Steps |
|---|---|
| Safe | the processor's guards (no-execute, write protection, SMEP, UMIP; SMAP offered); known flaws (Meltdown from ARCH_CAPABILITIES' RDCL_NO, else any Intel processor is taken as open to it; MDS; the microcode revision); the firmware's own protection (Intel: BIOS_CNTL's write enable, lock and SMM-only bits at 0xDC of the SPI controller 0:31.5 or the LPC bridge 0:31.0; SMRAMC's D_LCK at 0x88 of the host bridge from Sandy Bridge on); the TPM (the TPM2 or TCPA table; its maker from the TIS registers where it has them); random numbers (RDRAND and RDSEED: 64 words each, no repeats, no all ones or zeros, ones within four spreads of half; Theos's own store) |
| Quick | one core and all of them (a multiply-and-shift loop, 20 million rounds, alone and on every core); the memory (copying 32 MiB, and a random walk through 32 MiB for how long a read takes); encrypting (AES over a megabyte, eight times); each internal disk and the stick (read only: up to 32 MiB from the start, then 4 KiB from all over for a second) |
| Frugal | which devices wake Theos themselves, and the last minute's wake-ups; how deeply idle cores sleep (and the deeper trial's result, and the last minute's residencies); the power drawn and the battery |
| Devices | a second monitor, sound, the disks' own health reports, the battery's health |

The report goes to CHECKUP.TXT on the stick's boot partition (an installed Theos's own),
in plain words: each finding's line, then what it means and what could be done. Three
things make it more than a list:

- **It survives what it finds.** Before each step the report so far is written with
  `Under way: <step>` at its end. A start that finds that line records the step as the one
  that stopped Theos and carries on after it, with what was found before it (its lines,
  explanations and figures read back). Switching off from the menu during a check writes
  "Not finished" instead. Boot option `checkuphang=<step>` hangs that step on purpose: in
  the test machine the next start said `Theos stopped during "The memory's speed" last
  time; carrying on after it` and finished.
- **It compares.** The last finished report is kept as CHECKPREV.TXT; each figure (a list
  of `name=value` at the end of the report) that moved by more than 5% says what it was
  ("at the last check, encrypting was 20 MB a second").
- **It names nothing personal**: no serial numbers, network addresses, names or file
  names, so it can be passed on to get help.

In the test machine, as a PC with `--cpu max` from a stick image: 10 good, 3 worth knowing
(no TPM, no IOMMU table, idle cores only halt), 1 problem (QEMU's chipset leaves the flash
chip unlocked), in 48 seconds (most of it the memory walk, slow when emulated). On the
Raspberry Pi kernel the six safe steps and two frugal ones say they aren't checked there
yet. On the E6530 it should say: SMEP on, UMIP not on this processor; open to Meltdown
(see below); a TPM 1.2; VT-d listed; the firmware's lock as Dell set it.

**What the check already found to do**, now on the to-do list (STATUS.md): on processors
open to Meltdown (the E6530's), keep the kernel's memory out of an app's address space
while it runs (page table isolation); SMAP; the IOMMU, so a device on an ExpressCard or
Thunderbolt port can't read all memory; Secure Boot's state passed to the kernel (the
loader knows it, the kernel isn't told; it waits for the next change to the loader, since
each one has to be enrolled again on computers with Secure Boot); a TPM 2.0 for storage
keys, with the locking plan.

**Left of the interrupts:** the Realtek network card, Intel Wi-Fi, HD Audio, SATA and
NVMe with their own interrupts (the same three rules); devices without MSI (USB 2's EHCI,
older sound chips) through the firmware's interrupt routes (`pciroutes.rs`), level
triggered; the Raspberry Pi's PCI Express interrupts; and the desktop working out when it
next has something to do, instead of looking every tenth of a second. (Most of this is taken
up in the next section.)

## Theos's memory out of apps' reach, devices kept to it, sound by interrupt, waking by deadline, Secure Boot said (2026-12-17, night)

The three recommendations after the check of this computer, then Secure Boot's state.

**Page table isolation** (`src/pti.rs`, `x86.rs`'s entry stub, `user.rs`'s `enter` and
gates). On a processor open to Meltdown (an Intel one that doesn't say RDCL_NO in
ARCH_CAPABILITIES; boot options `pti` and `nopti` force it), every app's address space
comes as two top-level tables side by side, 8 KiB-aligned: the full one, and a shadow with
the app's half and only what the processor touches on the way back into Theos: the entry
code (the 256 vector stubs, the common stub, `enter`, the two gates: the linker puts
`.text.theos_entry` on pages of its own, 8 KiB), a page holding the flag the entry code
reads, the interrupt table, each core's segment table and task state (now a page each), and
each core's trap stack and double fault stack (now whole pages). The app runs on the
shadow; the entry code clears CR3's bit 12 before it touches anything else, and sets it
again just before `iretq` back to ring 3; `enter` builds the way out on the trap stack
rather than the kernel's. The kernel's own table is copied to an 8 KiB boundary first, so
bit 12 only ever means a shadow, and global pages are switched off (CR4.PGE) while it's on.
The shadow's kernel half is 256 tables made once and shared by every app. No PCID yet:
each switch empties the processor's address cache.

In the test machine (`pti`): 22 pages of Theos's in an app's view at start, 76 with four
cores (Settings shows it); Neon Grill runs as before; all ten ways an app can fail
(`failtest=fault,kernel,forbidden,stack,nonsense,greedy,panic,hang,parthang,partfault:Mines`)
end the app with the right reason and nothing else; deep sleep with the game running (it
entered Theos 5,431 times the minute after); hibernation with the game running (back after
201 s, 15,000 entries a minute after). A test note: `--expect-exit` stops QEMU 3.5 s after
the last event, so hibernation needs a long `wait:` after the click (or it's cut off while
writing).

**Devices kept to Theos's memory** (Intel VT-d) was the second of the three: every device
there at start given tables that let it reach only Theos's two pools, tried under a
settings mark and switched off at the first refusal. It worked in the test machine and on
the E6530 (20 devices, 19 December). It was taken out again on 22 December 2026 (see
"Simpler for a home computer"): a family's computer with no internet has no plugged-in
device to guard against, and it was one more thing tried at every start.

**Sound by interrupt** (`hda.rs`). The output ring (a second) is now ten pieces of a tenth
of a second (19,200 bytes each, a multiple of 128 as their addresses need), each marked to
interrupt when played. The controller's MSI is proven with a codec's answer (the response
ring's interrupt, on for that one answer); then only the output stream interrupts, its
status cleared each time in `hda::poll`. While sound plays on a chip whose interrupt is
proven, the loop needs no timer for it; and an app that says it's playing (`status::AWAKE`)
no longer keeps the loop to every tick when its window is out of sight and the sound is on
such a chip. One fix on the way: a minimised app's asked-for frame counted as due although
frames only go to visible (or busy) apps, so the loop turned every tick for nothing
(`Hosted::soon` now knows whether the window shows).

Music playing a song, minimised, in the emulator: the timer woke Theos 30 times a minute
instead of 6,051, the sound chip 606 times (ten a second). The emulator can't decode in
real time in a debug kernel either way, so the captured sound has gaps; of 5,385 stretches
of 20 ms after the start, 1,916 were silent this way against 2,044 the old way (`nomsi`).

**Waking by deadline** (`Desktop::quiet`, `next_due`). With no window open, the loop sleeps
until the next thing due: the clock's next minute, a notice's end; a second at most. Idle,
a USB keyboard and mouse: 91 wake-ups a minute (631 before, 2,004 before the devices' own
interrupts). With a window open it's a tenth of a second as before (an app may count time).
And once a minute the log says what kept the loop to every tick (`timer: kept to every tick
by: an app's turn or frame 6577, something moving on the screen 19`): what found the frame
bug above.

**Secure Boot said** (`loader/`, `main.rs`'s `secure_boot`). The loader puts
`theos.secureboot=1`, `=0` or `=bios` at the end of the kernel's command line, after taking
out any such word the settings had (nothing signs the settings). The log's second line
says how Theos was started; Settings > This PC has a Security card (Secure Boot, Theos's
memory, devices and memory, the processor's guards); the check of this computer has a
first step, "Started safely". Tried: UEFI with Secure Boot off, PC and ARM. Not tried: with
it on (that needs the signed image and MokManager's enrolment: the code is the same with
the other word). The BIOS's was seen in the release's BIOS boot test (`theos: started by
the BIOS (no Secure Boot)`). The loader changed, so a computer that enrolled the old one
asks once more.

A test note: typing with `type:` holds each key 100 ms and sends the next 60 ms later, so a
letter typed again two letters later can overlap its own earlier press and be lost; the old
polled way lost more than the interrupt way (`Kept_to_its_meorm` against
`Kept_to_its_memorym`). It's the test tool, not the drivers.

**Left:** AMD's IOMMU (AMD-Vi, the Ryzen PC); PCID, so the switches don't empty the address
cache; SMAP; the Realtek card, Wi-Fi, SATA and NVMe with their own interrupts, and devices
without MSI through the firmware's routes; the waking by deadline for open windows (each
app saying when it next needs to change); a Secure Boot try with the signed image.

## NVIDIA: the laptop's HDMI, the base channel's picture (2026-12-17, late)

[graphics.md](graphics.md) has the account. The E6530's log of 17 December settled the
question of the 15th: both heads now keep their timing after start-up (they wanted their
outputs powered for normal use, `evo::powers`). The whole mode set was then refused on all
five ways tried, "invalid state", code 0x0e, on the final UPDATE, the engine having read
every command.

Held word by word against nouveau's `core507d`, `head507d`, `head827d`, `sor507d` and the
GT214 display class headers, everything Theos sends matched: each head method, the
picture's context DMA object (0x0009_003d), its entry in the hash table. One thing nouveau
does on these chips that Theos never did: it never updates the core channel alone. It
gives the base channel the same picture (`base827c_image_set`) and the two updates wait
for each other (`base507c_update` with INTERLOCK_WITH_CORE, `core507d_update` with
INTERLOCK_WITH_BASE0, bit 1 for head 0, bit 9 for head 1). That is now a sixth way
(`Step::BasePicture`): the base channel started if it isn't, its picture (no tearing, the
context DMA, the place, size, layout and format) and its interlocked update written to its
own command buffer in video memory and handed to it, then the core channel's mode set with
its update interlocked with the base. `tools/nvtest light`: 36 checks.

*What the next log must show:* `nvidia:   head 0's base channel given the picture (60
bytes, read; state ...)`, then either no refusal and `HDMI 1: lit`, or the refusal's code.
If it's still refused, the next step is a register dump from Linux's nouveau on the same
laptop after it has lit the monitor, compared word by word with Theos's.

## The E6530's log of 19 December: 3D on its chip, and the graphics clock (2026-12-19)

The stick came back from the Latitude E6530 with build 9994a7a's logs (THEOSLOG.TXT, and
LASTLOG.TXT from its shutdown; the DISK-*.TXT beside them are an older build's, from the
laptop's own disk). Read against the list in STATUS.md:

- **The graphics chip drawing 3D: works.** `intelrender: scenes work` (two draws in a job
  in 33 us, holes in pictures and shadows on a table too); the Experiments' scenes went to
  the chip (1724 x 917, 5 draws, 3,390 triangles), shadows from the lamp too. But slowly:
  the first twenty jobs took on average 0.03 ms on corners, 2.0 ms copying to the chip,
  **17.2 ms for the chip's drawing** and 10.2 ms copying back, and the stage's quality
  steps dropped to plain pictures, at times back to the processor.
- **Interrupts by MSI**: the USB 3 controller's and the sound chip's are proven, and counted
  each minute (384 and 205 in the first). The timer still woke the processor about 6,000
  times a minute, kept to every tick by something moving on the screen (the Experiments
  were running), so the cores' deepest sleep was under 1%.
- **PTI and the IOMMU** (the second since taken out: 22 December): both on; 20 devices kept to Theos's memory, the setting kept
  after the trial minute (`iommu` 1, then 2); USB, the disk, sound, Wi-Fi (it joined the
  home network) and the video engine (H.264, its pictures matching Theos's decoder's) all
  worked with them.
- **The firmware**: 8 processor objects, speeds 1200 to 2701 MHz in 16 steps, idle states
  C1, C2 and C3 from `_CST`; one thermal zone (critical 107 °C); 100 interrupt routes on 14
  bridges.
- **The voice**: a test layer took 13.4 ms with 32-bit weights and 13.0 ms with 16-bit, so
  its big weights are kept in 16 bits there.
- **HDMI on the NVIDIA chip**: an ASUS VG249 was found on HDMI 1 (1920 x 1080 at 60 Hz),
  the chip started, both heads kept their timing, the base channel was given the picture,
  and the update was refused on all six ways, "invalid state" (code 0x0e), the base
  channel's own commands "not all read yet" when the core's update came.
- Not tried: sleep, reading aloud, the ray-traced view, the checkup.

**What was done about it.**

- *HDMI*: every way nouveau has of doing it has now been tried as nouveau does it, so the
  next step is to see the engine as nouveau leaves it. `tools/nvdump.py` is a small script
  for a Linux live stick on the laptop: with `sudo`, and the monitor lit by nouveau, it
  reads the chip's registers through the file Linux gives for them (`resource0`, read only,
  32 bits at a time) and writes the very list Theos saves in NVREGS.BIN, in the same form,
  as NVREGS-LINUX.BIN. (Checked here: its list is held against `optimus.rs`'s SNAPSHOT, the
  same 27 ranges; with no NVIDIA chip it says so.)
- *The graphics clock*: Theos had never asked the chip for one, and on Sandy and Ivy Bridge
  the graphics runs at whatever the firmware left until a driver asks (Linux's i915 does).
  Now `intelgt` reads the clock's range at start (`RP_STATE_CAP`, 0x145998, the memory
  controller's register mirrored in the chip's; RP0, RP1 and RPn in steps of 50 MHz) and
  where it is (`RPSTAT1`), and logs it; while 3D jobs come it asks for the fastest
  (`RPNSWREQ`, 0xA008, the step in bits 31 to 25, as i915 asks on these chips), logging the
  first time what the clock was and what it became; two seconds after the last job it asks
  for the clock the firmware left (never lower, so the blitter that puts the desktop on the
  screen is no slower than before); after deep sleep it asks again. Untried: the test
  machine has no Intel chip.

*What the next log must show:* `intelgt: the graphics clock runs at N MHz (it goes from N to
N MHz, N for long)`, `intelgt: 3D jobs: the fastest graphics clock asked for: N MHz before,
N MHz now`, and the jobs' times again; and, from Linux, NVREGS-LINUX.BIN.

## Installed on the E6530, its stick unseen; the clock helps 3D (2026-12-19, night)

The Memorex stick came back from the Latitude E6530 with four logs: its own two from
starting off the stick (THEOSLOG.TXT, LASTLOG.TXT) and the installed Theos's two
(DISK-THEOSLOG.TXT, DISK-LASTLOG.TXT, which the stick's Theos copies over from the disk). The
report: after installing, the stick couldn't be seen in Files or anywhere else to save to.

**Why.** Started off the stick, Theos finds it on the USB 3 controller's port 6
(`0718:7722 Super "USB Flash Drive"`). Started off the disk, `usb: 6 device(s), 0 drive(s)`,
and at the end of the start the port reads `0x000a1203`: a device connected (CCS), its port
enabled (PED) at USB 3 speed, link up (U0), and two change bits still set, the connection's
(CSC) and the warm reset's (WRC). Theos had never looked at it. A USB 3 controller is meant
to say, as an event, whenever a port changes; Theos lists the ports that have a device 50 ms
after powering them, and takes the rest from those events. This stick's link came up later
than that, and no event came: while a port's change bits are left set from before (the
firmware's, or the controller's reset), a new change isn't announced. Started off the stick,
Theos waits up to three seconds for its own stick, polling, which is why it was found there.
(The `port 2 ... device setup failed: Failed(4)` in both logs is something else, gone by the
end of the start; it was the same before.) The installer's three big files left to copy
later (`later: 3 big file(s) ... still to copy`) were waiting for the same stick.

**Fixed, two ways** (`xhci.rs`, `usb.rs`):
- At start, a port with nothing on it yet has any change bits left from before cleared, so
  a device that comes along afterwards is announced.
- `Usb::sweep`, once a second: any port of a USB 3 controller with a device connected but
  not set up is set up then (logged: `usb: USB 3 port 6: a device the controller didn't say
  was there (status ...): setting it up`); a device that can't be set up is tried three
  times and then left until it's plugged in again, as behind a hub.

*Checked* in the test machine with a new boot option, `testdeafusb`, which ignores the USB 3
controller's word about its ports altogether: the drive, the keyboard and the mouse were all
found by the sweep, and Files listed the drive. Without it, a drive plugged in after the start
is set up once, by the event, and the sweep finds nothing to do.

**The rest of the logs:**
- **The graphics clock** works as meant: `the graphics clock runs at 350 MHz (it goes from
  350 to 1300 MHz, 650 for long)`, then `3D jobs: the fastest graphics clock asked for: 350
  MHz before, 1300 MHz now`. The Experiments' 3D jobs on the chip (1724x917): drawing 5.6 ms
  a picture instead of 17.2, copying up 1.9 ms, copying the picture back 10.4 ms, which is now
  the largest part (next: the picture shown straight from the chip's memory, not copied back).
- **The grain filter** chose by itself: 629 ns a pixel with 16-bit numbers against 245 with
  32-bit on this processor (no F16C), so 32-bit is kept here.
- Started in 4.5 s from the disk and from the stick (20.9 and 24.6 s after power on).
- Not tried this time: sleep, a reading aloud, the vault, Bravo's made-ready-once, and HDMI's
  register dump from Linux.

*What the next log must show:* the stick found after installing (a `usb: port 6 ...
"USB Flash Drive"` line, or the sweep's line), `later: copying 3 file(s) ...`, and
diagnostics saved on the stick from the installed Theos.

## The stick found on the E6530; Try again for a device that won't be set up (2026-12-19, last)

The stick came back from the E6530 with build 941 on it: Theos started from it and
installed itself on the disk again. Its log has the new look at work on real hardware:
`usb: USB 3 port 6: a device the controller didn't say was there (status 0x00021203):
setting it up`, then `0718:7722 Super "USB Flash Drive"` and Theos storage on it. So even
started from the stick, the controller never announced it; the once-a-second look is what
found it there, where before the three seconds Theos waits for its own stick happened to.
(This time the voice's test layer measured 12.90 ms with 32-bit weights and 12.98 with
16-bit, and kept 32-bit: the two within 1%, so either is right there.)

Asked for: a button to look for USB devices by hand, but only if it can't be done reliably
by itself. Finding a device is by itself now (the controller's word, and the look once a
second for what it doesn't say). What can't be is a device that's plugged in and won't be
set up: after three tries it's left alone until it's plugged in again, as a hub's is, so a
broken device doesn't hold the computer up every second. That's when the button is offered,
and only then:

- `Usb::stuck`: how many devices are left alone so; a device becoming so is reported as a
  change (`poll` true), so Files is drawn again, and the desktop says "A USB device that's
  plugged in isn't working - Files can try it again".
- Files, under the drives on the left: "A plugged-in device isn't working." and **Try
  again** (`Usb::look_again`: what's been given up on forgotten, every port looked at
  afresh at once; logged with what came of it), then "Looked again: it's working now" or
  "It still isn't working: unplug it and plug it in again (or try another port)".

*Checked* in the test machine with `testfailusb=4` (the first four set-ups fail): the event's
try and three of the look's failed, the device was left alone, the notice and the button
appeared, and Try again set the drive up ("0 still not set up").


## Simpler for a home computer: VT-d, writing to Mac drives and the 32-bit UEFI start taken out (2026-12-22)

Asked on 22 December: could Theos be simpler if it left out hardware virtualization and
whatever else a home computer doesn't need, and would that make it faster. What the code
said, and what was chosen.

**There was no virtualization to take out.** Theos has no code for running virtual
machines (nothing of Intel's VT-x or AMD-V), and never had. What it had from the same
family were three walls built on the processor's protection: devices kept to Theos's
memory (Intel VT-d, 599 lines), page table isolation on processors open to Meltdown (218
lines and the entry code), and the apps as separate programs (about 8,300 lines with their
SDK and the ARM side).

**None of them costs speed anyone would notice.** VT-d's tables were made once at start and
nothing was done for a read or a write. Page table isolation empties the processor's
address cache at each entry into Theos from an app, and a running game entered 5,400 to
15,000 times a minute in the test machine (17 December). What taking things out gains is
elsewhere: that day 312,000 lines of Rust were still to be rewritten in Bravo, against
44,000 lines of Bravo, and a piece that's gone needn't be rewritten, tried on real
computers or kept right; and there's one thing fewer tried at every start.

**Asked and chosen.** The choices were put as questions, each with what I'd do:

| | Chosen | I'd said |
|---|---|---|
| Devices kept to Theos's memory (VT-d) | taken out | take out |
| Page table isolation | kept | take out |
| Apps as separate programs | kept | keep (the Rust apps need it now, programs from elsewhere would later) |
| Old PCs: starting by BIOS, IDE disks, USB 1.1 | kept | keep |
| RAID volumes | kept | take out |
| Writing to Mac drives | taken out (they're still read) | take out |
| Starting on 32-bit UEFI | taken out | take out |
| BitLocker drives | kept | keep (new Windows laptops lock their drive by default) |

**What went.**

- *VT-d*: `iommu.rs`; its trial in the main loop (the mark saved first, the look every
  second, the minute after which it counted as working), its switching off before power-off
  and restart, its setting up again after deep sleep and hibernation; the `iommu` line of
  the settings, in the kernel and in the part (`settings.bravo`: the record's field, the
  line read, the line written); the line in Settings > This PC; the checkup's step (fourteen
  steps now); the boot options `iommu`, `noiommu` and `iommufaulttest`. A `Settings.txt`
  written before today still has its `iommu=` line: it's passed over as any name that means
  nothing is, and it's gone at the next save. A checkup report from before that names the
  step is carried on from as before (steps are found by name).
- *Writing to Mac drives*: `fs/hfsw.rs` (917 lines: records put into the catalog's B-tree and
  its nodes split, the allocation bitmap, both volume headers, names taken apart as a Mac
  stores them), the tables for taking names apart (358 lines of `hfs_tables.rs`; the order
  of names and the pairs that put names back together stay, for reading), and the writer's
  share of `fs/mod.rs`. A Mac drive now says "Theos only reads Mac (HFS+) drives" where it
  said why it couldn't be written to that day; its free space is still shown (the volume
  header's count, with the reader now). Backup no longer counts Mac drives among those that
  take a big file in pieces. `cdtest hfswrite` is gone, and `tools/hfs-tables/make.py` makes
  the two tables that are left.
- *Starting on 32-bit UEFI*: the loader is no longer built for `i686-unknown-uefi`, nor put
  on sticks and in test boot folders as `BOOTIA32.EFI` (`make-esp.sh`, `make-usb.sh`,
  `make-usb.ps1`). Hardly a line of the loader went with it: its 32-bit code is the old
  BIOS's loader's too (the switch to long mode in `x86.rs`), and that stays. What's saved is
  one of the loader's builds at every test and every push, and a way of starting that had
  never been tried on a real computer. (A stick made before today keeps its `BOOTIA32.EFI`:
  only 32-bit firmware would start it, and it starts the kernel as it did.)

The kernel's Rust is 2,008 lines shorter for it (36 added: the free-space count moved to the
reader, and comments put right).

**A mistake of mine on the way.** Taking `mod iommu;` out of `main.rs` I left the line above
it, `#[cfg(target_arch = "x86_64")]`, which then stood over the next item: the ARM kernel's
stand-in for devices' interrupts (`irq_none.rs`). The PC kernel built all the same (it has
`irq.rs`), the ARM one didn't. Building both, as every change is, found it; a look through
the changed files for two such lines in a row found no other.

**Checked.** Both kernels build with no warnings, and the loader builds for 64-bit UEFI, for
ARM and for the old BIOS. The settings part without its field is still what the Rust it's
held to says, on 1,200 made and damaged files, lines of the old name among them
(`bravotest five`). In the test machine:

- A Mac drive read end to end by the PC kernel (`selftest=files`, a journaled volume):
  1,515 files, the 1,512 that came from a folder the same in size and CRC-32 as the folder's,
  the hard link reading as the file it links to. Four Mac volumes (plain, journaled,
  case-sensitive, 512-byte blocks) read by `cdtest hfs` as before.
- The copy test (`selftest=copyto`) with a Mac drive and a Linux drive both attached to be
  written: as a PC (journaled HFS+, ext4) and as an ARM computer (case-sensitive HFSX,
  ext2). Each time the Mac drive was passed by ("read only: Theos only reads Mac (HFS+)
  drives") and every byte of it was as before, and the Linux drive took the five pieces
  and came out clean by `e2fsck -fn`.
- A PC whose firmware lists VT-d (`QEMU_EXTRA="-device intel-iommu"`) starts as any other,
  and "Check this computer" runs its fourteen steps there (10 good, 3 worth knowing, 1
  problem; nothing said of devices' memory).
- A library whose `Settings.txt` has `iommu=2` and a line of nonsense: the settings beside
  them are read (the 24-hour clock, the volume), and the file Theos writes back has
  neither line.

Not tried: a start by BIOS (it needs the stick's image, made at a checkpoint; the BIOS
loader's code is as it was, and builds).

## A screen that stands on its side: the Steam Deck's first stage (2026-12-23)

Asked for on 22 December: Theos on the Steam Deck. What its parts are, and what a Deck's
log should say, is in [hardware.md](hardware.md#the-steam-deck-what-its-parts-are-2026-12-22).
This is the first stage: the desktop the right way up, and touches with it. Tried in the
test machine on both kernels; not on a Deck.

**The idea.** The Deck's panel is 800 across and 1280 down and stands on its side in the
case. Nothing above the screen needs to know: the desktop is drawn 1280 by 800 into its
own memory as on any computer, and the picture is turned only as it's sent
(`screen.rs`). `Screen` now has two sizes, the desktop's (`width`, `height`: what
everything else asks for) and the panel's (`fb_w`, `fb_h`), and a `Turn`: none, a quarter
turn clockwise (the Deck's: the desktop's (x, y) is the panel's (its width - 1 - y, x)),
a quarter turn the other way, or upside down. `Turn::spot` is the one place that says
where a pixel goes.

**Sending.** A row of the desktop is a column of the panel, so a turned picture can't be
sent a row at a time: each pixel would land 3,328 bytes from the last. `blit_turned`
takes a band of the desktop sixteen columns at a time, reads each of the band's rows
along those sixteen pixels into sixteen lines being made for the panel, and writes each
line in one go. So memory is read in order and the panel is written in order, which is
what video memory wants. Single rows and the pointer go a pixel at a time through
`spot`. Only what changed is sent, as before. Measured on a Raspberry Pi 4's own
processor at 1280 by 800, over the same minute of use (Settings scrolled, the
Applications menu opened and closed four times): plain, 88 pictures, sending 5.1 ms each
on average, 19.4 ns a pixel sent; turned, 66 pictures, 8.7 ms, 24.6 ns a pixel. About a
quarter more per pixel. (The pictures differ in number because the two runs fell
differently against the clock's animation; the pixels sent were the same to within 1%.)

**Which computers.** `screen::turn_of(maker, product)` is the table: "Valve" with
"Jupiter" or "Galileo" is a quarter turn clockwise. The firmware's SMBIOS tables are now
read before the first thing is shown, so the start-up bar is already the right way up.
The same entry holds the Deck's one oddity: its firmware can name the size "1280 by 800"
over memory that is 800 by 1280 with 3,328 bytes a row. Then the memory is mapped again
at its true length and taken as that; if the firmware's own row length fits a width of
800 and not 1280, the firmware's is used rather than the table's. The firmware's words
are logged first, whatever is made of them. Boot option `turn=right|left|over|none` says
it for any computer, and overrides the table.

**What else had to know.**
- The start-up bar and the screen Theos shows when it has to stop (`bootscreen.rs`,
  `crash.rs`) write to the panel themselves, without the desktop: both go through `spot`.
- Touch (`ps2.rs`, `panel_place`). A touch screen says where on the panel. That's made a
  pixel of the panel first, then the desktop's pixel that's drawn there, so every pixel
  of the panel is exactly one of the desktop's. Both ways in use it: a pointer that says
  where it is (a tablet, a simple touch screen) and fingers (the gestures in `touch.rs`).
- The graphics chip's own way of sending (Intel's blitter) is left alone on a turned
  picture: the processor turns it.
- The monitor's own "best size" and the firmware's list of sizes are meant for the panel
  as it's built: both are given to Settings the other way round, so it says 1280 x 800
  (best) and not "best at 800 x 1280".
- In the test machine, a change of size switches the card to the desktop's height by its
  width.

**Checked by pictures.** The check for a turned screen is exact: the same things done on
a plain desktop and on a turned panel, the panel's picture turned back, and the two
compared pixel for pixel.
- A still desktop, 1280 by 800, turned clockwise, on both kernels; and on the ARM one a
  spell of use (Settings opened, a page chosen, scrolled, the sound panel, typing),
  compared at three moments: the same but for the clock's minute.
- A touch in the middle, a right click there, and the first and the last pixel of the
  desktop, with a pointer that says where it is (QEMU's tablet), turned all three ways:
  upside down the same everywhere; the two quarter turns the same but for the clock's
  minute (and that minute seen through the menu's glass).
- Two taps and a swipe by pretend fingers (`testtouch`), all three ways: the same (one pair
  a minute apart on the clock).
- The screen Theos shows when it stops (`crashtest`), turned: upright and whole.
- A machine that says it's a "Valve" "Jupiter" or "Galileo": known, turned, and where it
  says 1280 by 800, taken as 800 by 1280 with 3,328 bytes a row. (In the test machine the
  memory under that isn't a Deck's, so this shows the path runs, not the picture.)
- Any other computer: the plain desktop on both kernels is pixel for pixel what the build
  before gave (the clock and the pointer's place aside).

**Found on the way: the first tap missed.** The taskbar gains a keyboard button once a
touch screen has been used, and, being kept in the middle, moves along as it does. It
gained it the moment the screen was touched, so it moved out from under the very tap
that showed there was a touch screen: the first tap on the taskbar after every start
did nothing. (`testtouch`'s first tap had been missing the Applications button since the
keyboard came, and nothing checked.) Now the button comes when that first touch is over
and has been acted on (`touch::touched`, `touch::settle`).

**Found on the way: a stall that wasn't Theos's.** The first touch tests showed the
pointer arriving 0.7 s late, and the new measure of how it feels then said Theos had once
been busy for 6.6 s without looking at the keys. Followed down with time stamps, the
time was in the asking of the USB controller, twice pinned to the once-a-second look at
its ports, which reads eight registers. It wasn't Theos. QEMU writes each screenshot
itself, and the log too, holding the one lock every device access of the guest waits
for; with the folder on an SD card that was busy (a kernel just built, 4 GB just
deleted), the guest stood still at its next register until the write was over: 6.6, 4.9,
2.6, 2.6, 1.0 and 0.6 s, in six runs of nine, each where a screenshot was being taken.
With the pictures written to memory: five runs, thirty-five pictures, no stall. And with
the script timing each picture: one that took QEMU 1.4 s to write, in the run and at the
moment of the 0.6 s. So:
- `test.sh` now has QEMU write its pictures into memory (`/dev/shm`) and makes the PNGs
  in the output folder afterwards, and says so when a picture took long all the same.
- A new event, `point:640,400@1280x800`, puts a pointer that says where it is
  (`--usb tablet`) on that pixel of a picture that size: the first way the test machine
  has to touch a place rather than move towards it.
- For timings, the measure's "longest Theos was busy" on a test machine is only as good
  as the disk under QEMU. The log still goes to the card (it's small); the first line a
  device prints can still wait on it.

**Not done, and what could be wrong on a real Deck.** Nothing here has met one. The
firmware's numbers are from what people have published of theirs; the log's first
`display:` line says what this one gives. The Deck's mouse isn't the simple kind and may
not be taken. Without a driver for AMD's graphics the screen will probably not come back
from deep sleep (Theos tries that once and remembers). Brightness, sound from its
speakers, the microSD slot and the controls read directly are the next stages.

## The E6530's log of 23 December: what it settled, a pointer that stood still, and a beach at 7 pictures a second (2026-12-23, night)

Build 1123 started from its stick on the Latitude E6530, used for a few minutes, its log
saved. The first try on a real computer of four days' work.

**Settled by it.**

- **The version said it was good**: `boot/starts.txt` says `good`. But not by the way
  meant for it: `starts: the boot loader doesn't keep count of a new version's starts`.
  The stick's UEFI loader was replaced that morning and would have said it does, so that
  laptop starts the stick the old way, by BIOS, through the two BIOS stages before the
  boot partition, which are from when the stick was made and which nothing replaces. So
  **the going back to the version before doesn't cover that laptop** started this way.
  (Chosen under UEFI in its F12 menu it shows a black screen: the next account.)
- **A Bravo app as it was**: `bravo: Calculator: what it remembered was read (318 bytes),
  to open as it was`; its file has the sum `2 + 6` and its answer. (The log can't say
  whether the power was cut or Theos turned off between.)
- **A PC's own code for a shader**: `bravo selftest: ok    shaders: ...`, every picture
  and every made-up shader the same bits on a real PC as well, and how fast it is:

  | Core i7-3740QM, 320 by 200 | The Rust shader | Bravo, instructions worked out | Bravo, the processor's own code |
  |---|---|---|---|
  | A cube | 0.3 ms | 1.0 ms | 0.3 ms |
  | A ball of 2,304 triangles | 1.1 ms | 4.8 ms | 1.6 ms |

  So about the Rust shader's time on big triangles, and half as long again on a finely
  made ball: close to what ARM's code does (0.79 and 1.35 times on a Raspberry Pi 4),
  though every number goes through memory. (To a tenth of a millisecond, so the cube's
  is a rough figure.)
- **The firmware's own code run by Bravo**: the battery, the lid, 96 brightness levels,
  the processor's speeds and idle states, the thermal zone and 100 PCI routes, all as in
  the log of 19 December; the battery's reading took 1,479 ms against the Rust's 1,402.
- **The kernel's parts in Bravo**: 24 of them were asked for something, each ready in 0.02
  to 7.4 ms (two before the clock is measured, so not timed).
- **How it feels**: a picture usually 10 ms (drawing 7.1, sending 1.9), the slowest 33;
  the Calculator showed its first picture 54 ms after its click, the 3D Viewer 93, the
  Terminal 117, Experiments 153.

**Still refused:** the monitor on the NVIDIA chip's HDMI, on all six ways, as on 19
December. It waits on a register dump from Linux.

**The pointer stood still for 90 ms every four seconds.** `feel:` said it four times:
`busy for 122 ms ..., 90 ms of it on what was asked of the desktop`, always 90. While
there's one screen the main loop looks for a monitor being plugged in; a VGA socket
can't say, so every four seconds it was asked for its monitor's description, and with it
every other dark socket. That laptop's HDMI and DisplayPort sockets are wired to its
NVIDIA chip, so on the Intel chip those lines lead nowhere and never answer, not even
"no": each was waited for for 20 ms. (Only looks that came with 10 ms of other work were
long enough to be logged, so it had gone unseen: it happened every time.) Now one socket
is asked at a time, VGA every four seconds and the others in turn between, and waited
for for 3 ms, where a monitor's answer takes a fifth of one; only when something answers
are all of them gone through as before. The log says how long the first four looks took.
**Not tried**: there's no Intel graphics chip in the test machine. The next log should
have `intel: looking for a newly plugged-in monitor (I2C pin 2): nothing in N us`, with N
about 3,000 or less, and no more turns of 90 ms. (It said 30,000 for three of the four:
the next account.)

**The beach drew 7 pictures a second** in a full window (1724 by 917; 143 ms each), its
quality lowered as far as it went: its sand, sea and sky are coloured by shaders of the
scene's own, which are the processor's work. There's a step further down now, for the
four scenes it suits (the beach, the pool, the pond, the ink): drawn at half the width
and height and enlarged smoothly as it's shown, when even plain pictures by the
processor take over 45 ms, and at its own size again once they'd be quick. Where the
pointer is and where things are go by the window's size throughout. `g3dtest` holds it
to the sharp picture and tries the going down and up by a pretend clock (7 checks; 317
in all, none failed). On this Raspberry Pi 4 (the ARM kernel in the test machine, at that
laptop's window size): 519 ms a picture drawn plain, 165 at half the size, with the
words over the scene and the window round it as sharp as before. If the laptop gains as
much, its beach draws about 22 pictures a second; its next log says.

**Left alone.** Saving the log (F12, then S) holds everything for 0.85 s: it's asked for,
and rare. The finished 3D picture copied back from the chip is 10.4 ms of every one, as
measured on 19 December. The Theos on that laptop's own disk is build 941, from 19
December: it doesn't have any of this until it's updated from the stick.
