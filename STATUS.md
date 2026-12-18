# Theos: where it stands, and what's next

*Kept up to date with the code. Last brought up to date: 17 December 2026.*

This page is the short answer to "what works, what hasn't been tried, and what's being done
next". The long answers are linked from each part.

## Where it stands

- **What it does.** Everything in [docs/features.md](docs/features.md) works today in the
  test machine (QEMU), as a PC and as a 64-bit ARM computer. The README has the short
  version and the screenshots.
- **How that's known.** Every push builds Theos for both kinds of computer, starts each in
  the test machine (a PC from UEFI and from BIOS), and only then publishes the USB images
  as the release `latest`. The host tools under [tools/](tools/README.md) check the parts
  that can be checked without a computer to run on (file systems, the maths, printing,
  the 3D core, the language).
- **Real computers it has run on:** an AMD Ryzen 7 5800X on an ASUS ROG STRIX B550-F with a
  GeForce RTX 3080 and two monitors, and a 2012 Dell Latitude E6530 laptop
  ([docs/under-the-hood.md](docs/under-the-hood.md), [docs/graphics.md](docs/graphics.md)
  "Tested PCs").
- **Offline, on purpose.** Theos reaches the printers in the house and nothing further
  ([docs/network.md](docs/network.md)). Whether it ever reaches the internet is undecided.

## Waiting for a try on a real computer

These work in the test machine and are written for real hardware, but nobody has seen them
on it yet. The feature list marks each *waiting for a try*.

- Raspberry Pi 4, Pi 400 and Pi 5 ([docs/raspberry-pi.md](docs/raspberry-pi.md))
- 32-bit UEFI computers (some tablets and mini PCs, the first Intel Macs)
- NVMe drives behind Intel VMD; RAID volumes made by Linux's mdadm
- Writing to Linux and Mac drives, with a real Mac or NAS drive
- A real phone over USB; real printers and scanners; real USB sound devices
- Processors and motherboards beyond the two above (sensors, speed control, cores without
  MWAIT)
- A second monitor on Intel graphics other than the E6530's VGA socket; laptops whose HDMI
  socket belongs to a second, NVIDIA chip (lighting it is still being built)
- NVIDIA: HDMI and DVI monitors, sound to an HDMI monitor, and RTX 20 and GTX 16 cards
- The games' and Experiments' 3D pictures filled in by the graphics chip (Intel Ivy Bridge:
  the first of the six advances below)
- Laptop touchpads on I2C
- A Raspberry Pi's own random-number generator (mixed in, and counted as nothing until
  it's been seen working)
- Bravo, its editor, the Terminal, programs as apps and games made in Bravo (new this
  month)
- The start of every computer since 16 December 2026: what the boot loader hands the
  kernel, and the locks every part of Theos shares things with, are Theos's own code now
  (they were libraries). In the test machine both kinds of computer start, from UEFI and
  BIOS, by Theos's loader and by Limine
- Every interrupt on a PC, since the same day: the processor's tables and the way
  interrupts come in are Theos's own, made anew ([docs/development.md](docs/development.md),
  "The PC's processor"). In the test machine: stray interrupts, the old timer and the
  new, faults in apps and in Theos, a double fault, deep sleep and hibernating. A real
  PC's log would settle it: the first lines after "Getting the keyboard and mouse
  ready", and whether sleep still comes back
- Apps at Settings > Size's Large and Extra large on a real big screen, now that 28 of
  them are drawn at its own pixels
- What the firmware says of the processor, the temperatures and the fans (17 December
  2026): its speeds and the fastest it allows, its idle states (on the E6530 loaded only
  once told what Theos handles), its thermal zones (Theos turns off past a critical
  temperature, sleeps past a hot one, slows the processor past a passive one, switches
  fans on past an active one), fans' speeds, and the PCI interrupt routes. Checked on 90
  laptops' tables and in the test machine. The E6530's log would settle it: its
  "processor:", "thermal:" and "pci:" lines
- Theos's own mathematics on both kinds of computer (since 17 December 2026): every app
  that draws or sounds rests on it; in the test machine everything looks and sounds as it
  did
- Devices that wake Theos with their own interrupts (17 December 2026, evening): USB 3
  controllers and Intel's wired network cards; the firmware's deeper idle state (C7 on
  the E6530) measured for a minute against Theos's own; SMEP and UMIP. The E6530's log
  would settle it: its `irq:` lines (proven, and the counts each minute), the
  `timer: woke` counts, and the two `cpu: idle at MWAIT hint` lines three minutes in
- Check this computer (Settings > This PC, "Check now"): its CHECKUP.TXT from the E6530
  is the next thing worth having from it
- Theos's memory out of apps' reach on processors open to Meltdown, devices kept to Theos's
  memory by VT-d, sound by interrupt (17 December 2026, night). The E6530 is open to
  Meltdown and has VT-d: its log's `pti:` and `iommu:` lines, `iommu=2` in Settings.txt a
  minute after start, and whether everything (USB, the disk, Wi-Fi, sound, the NVIDIA chip)
  still works
- 16-bit numbers in the 3D Viewer's ray-traced view and in the natural voice, chosen by
  measuring (17 and 18 December 2026): the E6530's log lines `3d: the grain filter took ...
  kept on this computer` and `speech: a test layer took ...` say what its processor found

What a log from such a computer should show, and how to send one:
[docs/real-pc-guide.md](docs/real-pc-guide.md), [docs/hardware.md](docs/hardware.md).

## Being worked on now: Bravo, the language for Theos apps

Programs for Theos can be written on Theos, in a language made for it
([docs/language.md](docs/language.md); the guide people read on Theos itself is
[docs/bravo-guide.md](docs/bravo-guide.md), which Bravo's Help button shows).

Done:

- The language: reader, formatter, checker, interpreter; tested off Theos by
  `tools/bravotest`.
- An editor (Bravo) and a Terminal on Theos.
- Sub-languages: drawing, figures, keeping things, the clock, sound.
- Programs that ask and are answered, keep files in a folder of their own, sit in the
  Applications menu and run in a window of their own.
- Apps: what an app remembers, and a window described in terms of it: labels, buttons,
  lines to type on and boxes of several lines to write in, boxes to tick, sliders, lists
  to pick from, canvases to draw on that follow the pointer while its button is held,
  pictures from files, things done by the clock, menus and dialogs. An app can have
  more windows than one, each a window of the desktop's own, and several programs can be
  open at once (six windows for people's programs in all).
- Bigger programs: several files, questions asked of lists, functions for lists of
  anything.
- The guide, inside Theos.
- Games, a first version: a world of things on the mathematics core's solid bodies, flat
  (`use game`) and in space (`use game3d`, drawn by the 3D core), with levels kept as text
  files ([docs/games.md](docs/games.md)). Things can be joined in a flat world: hinges,
  pins, rods and ropes.
- Several things at once: `together` starts several of a program's functions as tasks
  that take turns at the words that wait (a guard on his rounds, a clock, a tune and the
  game itself, each with a loop of its own). Under it, a program is now carried out as a
  list of simple instructions and not as a tree, which is also what let go of the limit
  on how deep a program may call (a few hundred before, ten thousand now), made it up to
  1.6 times quicker, and is the first half of a compiler.
- Work on every core, with nothing written for it: a question asked of a long list, and
  tasks under `together`, are shared out over the processor's cores by Bravo itself when
  what they do only works values out (so nothing can come out differently). Measured on a
  Raspberry Pi 4's four cores: 3.8 times quicker for a question with real work for each
  item, 3.6 for four tasks.

- Machine code, a first version: when a program is about to run, the parts a processor can
  do directly (sums, comparisons, loops, and plain values read and written in lists and
  records) are made into machine code, for the PC and for ARM, by Theos itself. The rest
  is still done by the interpreter, and anything that goes wrong is still said by it, in
  the same words. Loops over numbers run 2.1 to 2.4 times quicker for it (Raspberry Pi
  4).
- Machine code, further: a program's functions call one another in machine code, and
  texts, lists, tables and records are handed to them and given back in it. A program
  that's mostly its own functions calling each other runs six to eight times quicker
  for it (Raspberry Pi 4: 19.8 ms where it took 132; 47 ms where it took 394). A program
  that's mostly texts and a table is no quicker: measured, four fifths of its time is
  the work itself.
- Machine code, further still: a loop that changes each item of a list where it stands
  (`for each change`) goes round in machine code. A hundred balls moved 2,000 times took
  25 ms where they took 65 (Raspberry Pi 4; about 150 with the interpreter alone).
- The `machine` sub-language, a first version: a whole number's bits, bytes read as
  numbers and words and made from them, a file read and written as bytes, and how many
  cores, how much memory and how full a battery the computer has. `&` joins two lists
  as it joins two texts.

- A program gone through a line at a time, in Bravo's editor: Step, Step in, Step out and
  Go on; the line it's stopped at marked in the text; its names with what each holds, and
  the functions it's in; lines marked in the margin to stop at; and Step to stop a running
  program wherever it has got to. For plain programs, programs that draw, ask or do
  several things at once, and apps. It costs speed only when it's used (1.1 to 13 times
  as long, measured on a Raspberry Pi 4).

To do, in order (set on 15 December 2026: the five in this order):

1. ~~What an app still needed~~: done (above).
2. ~~Tools for the writer~~: done (above): a program gone through a line at a time.
3. More of a program as machine code ([docs/language.md](docs/language.md), "How fast").
   Done: calls, texts, lists, tables and records handed about, and `for each change`
   (above). Left of it: counted values written into lists and records; items added to a
   list; texts compared; tables. And for the cores: loops that change each item of a list by itself, and a way
   to see what was shared out.
4. The game studio, written in Bravo: a first version is done ("Theos on its own feet"
   below; [docs/games.md](docs/games.md) has the whole list). What was planned: pictures for
   things, more shapes, behaviour that belongs to a kind of thing, then the studio itself
   (scenes laid out by hand, Play).
5. Later: more of Theos's own apps written in Bravo (the Calculator is; "Theos on its
   own feet" below. The translator from Bravo to Rust that stood here is dropped); the
   `machine` sub-language (exact number types, bytes, what the computer has); charts in
   `data`; a place for files many programs share; searching the guide; and a written
   definition of the language with a version 1 that programs can rely on.
9. The visual builder: screens laid out by dragging, then blocks for code.

## Being worked on now: locking things (encryption)

Asked for and decided on 15 December 2026: every part optional, the person chooses what's
locked and how hard, the computer's security chip usable where there is one, and by
default **no key that restores everything** (a forgotten passphrase means the file stays
locked). All of it, with the file's layout and what it doesn't protect against:
[docs/encryption.md](docs/encryption.md).

Done:

- What it stands on: XChaCha20-Poly1305, BLAKE2b and Argon2id in the mathematics core,
  each against its standard's own examples.
- Random numbers nobody can guess, for keys: from the processor's generator where there
  is one and always from the time work takes. Wi-Fi's and Bluetooth's come from it too.
- Locked files: Lock and Unlock in Files, for a file or a folder of Theos storage.
- `tools/theoslock`: the same files opened and made on any other computer.

To do, in order: locked folders that stay folders and open in place; a person's own
things under the passphrase they sign in with; Theos's storage partition; the whole
drive, asked for by the loader; the security chip (TPM) as a way in, which is what makes
a short PIN safe; a recovery code for whoever asks for one; a file locked for someone
else, with an established scheme and a post-quantum one together.

## Done 17 December 2026, evening: devices that wake Theos, and a check of this computer

The first two of the recommendations after the firmware work, with the weight on fast,
frugal and safe ([docs/development.md](docs/development.md), "Devices that wake Theos,
and a check of this computer"):

- **Devices that interrupt.** The USB 3 controller and Intel's wired network cards wake
  Theos themselves (MSI-X or MSI) instead of being asked every 30 ms: proven with one
  interrupt sent on purpose before they're trusted, a storm guard that silences a device
  flooding Theos, set up again after sleep. Idle in the test machine with a USB keyboard
  and mouse: 631 wake-ups a minute, against 2,004; the network on as well: 629. Sound
  playing: 20 wake-ups a second instead of 100; the screen asleep: one a second.
- **The firmware's deeper idle state, measured**: a quiet minute at each depth, with the
  processor's own energy counter; kept only if it works and costs no more.
- **The processor's guards**: SMEP and UMIP on, where the processor has them.
- **Check this computer**: fifteen steps (since the night's Secure Boot step) on safety, speed and power use, written in plain
  words to CHECKUP.TXT on the stick; it carries on after a step that hangs the computer,
  compares each figure with the last check, and names nothing personal.

## Done 17 December 2026, night: Theos's memory out of apps' reach, devices kept to it, sound by interrupt, waking by deadline, Secure Boot said

([docs/development.md](docs/development.md), the section of that name.)

- **Page table isolation** on processors open to Meltdown: an app's address space holds 76
  pages of Theos's (with four cores) instead of all of it. Every way an app can fail, deep
  sleep and hibernation tried with it on.
- **VT-d**: every device there at start reaches only Theos's heap; anything plugged in later
  reaches nothing; switched off at once if a device it let in is refused something.
- **Sound by interrupt**: the sound chip says when each tenth of a second has played; a
  song playing minimised woke the timer 30 times a minute instead of 6,051.
- **Waking by deadline** with no window open: 91 wake-ups a minute idle (631 before).
- **Secure Boot said** by the boot loader: in the log, Settings > This PC's new Security
  card and the check.

Still to do from these, in the order I'd take them:

1. **More devices with their own interrupts**: the Realtek network card, Intel Wi-Fi,
   SATA and NVMe; devices without MSI (USB 2's EHCI, older sound chips) through the
   firmware's interrupt routes; the Raspberry Pi's PCI Express interrupts.
2. **AMD's IOMMU** (AMD-Vi), for the Ryzen PC.
3. **Waking by deadline with windows open**: each app saying when it next needs to change.
4. **PCID** where the processor has it (the E6530's has), so isolation's switches don't
   empty the address cache; then **SMAP** (Broadwell, 2014, and newer).
5. A Secure Boot try with the signed image; a TPM 2.0 for storage keys, with the locking
   plan.
6. The check's safety steps on the Raspberry Pi (its own registers).

## Done 17 December 2026, late: smaller numbers where they pay, zooming in Photos, the volume on the taskbar, the laptop's HDMI, a more real beach

([docs/development.md](docs/development.md): "Smaller numbers where a computer gains", "Zooming
in on photos, and the volume on the taskbar", "NVIDIA: the laptop's HDMI, the base channel's
picture", "A beach that looks more real".)

- **The first step of smaller numbers**: the ray-traced view's grain filter keeps its planes
  as 16-bit floats where the processor converts them itself, chosen on each computer by
  timing both ways (Settings' "Smaller numbers": Automatic, On, Off; now in This PC).
  Within 0.2% of the 32-bit filter on average. On the Pi 4's processor 16-bit is 23% slower
  on one core and 7% quicker on all four.
- **Zooming in Photos**: the wheel round the pointer, - and + buttons, a click to 250% and
  back, dragging round, up to 1,600%, with a sharper copy read when the screen needs it.
- **The volume on the taskbar**: a speaker by the clock and a glass panel with mute, a
  slider, the wheel, where the sound goes and Sound settings.
- **The laptop's HDMI**: its log showed both heads now keep their timing; every whole
  update was refused as "invalid state". A sixth way gives the base channel the picture
  and updates the two together, as nouveau always does. *Waiting for the next log.*
- **The beach in Experiments**: clouds, a flat horizon, haze, deep blue to turquoise water
  with caustics in the shallows, sand with grains, wind ripples and a wet shine; the
  waves as they were. A picture takes about a third longer.

## Done 18 December 2026: smaller numbers, the second step

([docs/development.md](docs/development.md), "Smaller numbers, the second step".)

- **The natural voice in 16 bits**: its big weights stay the voice file's own 16-bit numbers
  where the processor widens them itself and it's as quick (timed as the voice is read);
  its inner loop takes a tap's eight weights at once, in either size. Weights it kept twice
  are kept once. On a Pi 4: 58 MB less memory, as quick, the same sound either way (its
  tiniest weights, under 2^-14, now taken as nothing on every computer: a change of at most
  0.4%, which can't be heard).
- **Settings' "Smaller numbers"** moved to This PC > Processor, and says what the voice
  found.
- The rest of the list measured: the 3D post-processing, the shadow map and the desktop's
  glass would gain too little to see; 8-bit sums wait for a processor with dot products.
  What's left is in "To do: quicker 3D and 2D with smaller numbers" below.

## Done 18 December 2026, later: the voice's tensors fused, on every core, packed once

([docs/development.md](docs/development.md), "The voice's tensors".) The natural voice, Theos's
one neural network, as a framework's compiler would treat it, by hand: the steps between its
convolutions done inside them (activations as the input is read, residual connections as
the result is stored), nothing zeroed that's written anyway, every step on every core, the
attention's dot products along memory and on every core, and the weights packed for the
inner loop once instead of at every convolution. The same sound, bit for bit. 29% quicker
in the speech tool on a Pi 4 (4.68 s to 3.30 s for 12.2 s of speech), 14% inside Theos
(ARM, debug build), 8 MB less memory.

## Done 18 December 2026, evening: the first sound sooner, begun

([docs/development.md](docs/development.md), "The first sound sooner".) The sentence a
reading waits for is made a stretch at a time, each stretch exactly as the whole sentence
would have it (the margin worked out from the voice's own layers, checked on two voices),
and starts playing while the rest is made, but only once the rest is sure to come in time.
On the Pi 4's processor the first quarter-second is ready in about 60% of the time the whole
sentence takes. Where a computer makes the voice too slowly for that to be safe, it's made
whole as before. Boot option `saystream` to hear the stretches on a slow test machine.

## To do: Theos's tensors

Set down on 18 December 2026 after looking into it. In the order I'd take them:

1. **The first sound of a reading sooner** (begun 18 December, above). Next: each layer's
   edge kept from one stretch to the next instead of the margins made again (then a
   stretch costs nothing extra, and slower computers can play early too); the flow a
   stretch at a time as well; and why the same layer took 69 ms in Theos under KVM and 32
   in the speech tool on the same Pi.
2. **The voice packed ahead**: the packed weights kept in Theos storage after the first
   time, so reading the voice is one read, not a read and a packing (about a second on a
   Pi 4).
3. **Fewer multiplications in the decoder** (Winograd's way, for its small kernels): up to
   2 to 3 times quicker per layer on ARM in the papers, but not the same numbers: only if
   the speech checks (`tools/speechtest/check.py`) hear no difference.
4. **The duration predictor and the flow's remaining steps** on every core (the spline flow
   and the grouped convolutions).
5. **For apps with neural networks** (none yet): one copy of a model for every app that uses
   it, its big buffers in 2 MiB pages (apps have 4 KiB ones; Theos's own memory already has
   the biggest), and the processor's speed raised while a burst of tensor work runs.
6. **8-bit sums with dot products** (a Pi 5, Intel and AMD with VNNI), with the smaller
   numbers' list below.
7. **A neural engine in Theos itself** (`src/nn`), beside the maths core, instead of each
   network carrying its own: tensors of any shape kept in 32 or 16 bits; the few
   operations networks are made of (the matrix product, convolution, attention,
   activations) written once, fused and on every core, on the same four-wide vector layer
   and 16-bit conversions the 3D core uses; each model read once, packed once (and kept
   packed in storage), and shared read-only by every app that uses it; one queue for the
   cores, so a sentence and a picture don't fight. The voice would be its first user, and
   the only other networks in view, listening (speech to text) and reading a scanned page,
   would be small models on it, run offline. The matrix product at its centre is also
   what the 3D core's bulk work (many vertices through one matrix) and the photo tools'
   colour transforms are, so they'd share it.

## To do: saving where nobody would notice

Set down on 18 December 2026 after looking into old and new tricks: ways for Theos to do
less at the bottom of the system where no one would see or hear the difference. In the
order I'd take them:

1. **Sound in deep buffers**: when no one is waiting on the sound (a song playing with the
   screen asleep or its app minimised, a reading aloud), pieces of a second or more
   instead of a tenth, so the processor wakes a tenth as often (Android plays media this
   way, in buffers of 100 ms or more, to save power), and the sound chip powered down after
   a few seconds of silence. Measurable in QEMU (wake-ups a minute) before any hardware.
2. **Colour cycling** for screensavers and still scenes: one picture of palette numbers and
   a palette that changes over time, so water runs and the sky goes from day to dusk
   without a pixel redrawn (Mark Ferrari's scenes in the 1990s did this). In software, a
   picture costs one table look-up a pixel instead of a simulation; on Intel graphics the
   main plane can show 8-bit palette pixels itself, and Theos already writes that
   palette (Night light), so an animated screensaver would cost the processor 256 colours
   a frame and it could stay asleep.
3. **A backlight that follows the picture** (as Intel's DPST does in hardware): on a
   laptop, the backlight dimmed a little and the picture's values raised to match wherever
   nothing would clip (most of a dark or middling screen), changing slowly enough not to be
   seen. The backlight is a laptop's largest single draw; Intel claims up to 70% of the
   backlight's power on films (its own figure). Ivy Bridge has the histogram hardware.
4. **Panel Self Refresh** on laptops whose screens have it (eDP 1.3 and later; Intel since
   Ivy Bridge): with the picture still, the panel shows its own copy and the graphics
   link and the memory reads behind it rest.
5. Slow ambient animations at the frame rate they need (a clock's second hand, a glow), not
   the screen's.

## Next: six advances, in this order

Set down on 15 December 2026 as what to work on next. None of them is machine learning:
Theos keeps neural networks to the places where a small one, working offline, beats
anything written by hand (the natural voice today; listening and reading a scanned page
are the only others in view), and has no assistants and nothing that writes or draws
for you.

1. **The graphics chip doing the drawing.** The 3D core and the desktop are drawn by the
   processor today. This is the largest single gain for games and for the desktop, and
   running Steam's games natively rests on it
   ([docs/graphics.md](docs/graphics.md), [docs/3d-graphics.md](docs/3d-graphics.md)).
   **Begun (2026-12-15):** on Intel's Ivy Bridge the chip fills in the 3D stage's scenes
   (the games, the Experiments, a Bravo program's 3D view): solid things, see-through
   things, labels and shadows on a table, with one of the X driver's own pixel programs.
   Checked against a player of the chip's commands, which gives the answers the real chip
   gave for the two tests it has passed; **untried on the chip itself**. Still the
   processor's: chrome, water and other shaders of a scene's own, and the copies between
   the two. Left of this advance, in the order I'd take them:
   - the laptop's log of it, and what it says about the copies;
   - the picture and its depths kept in the chip's memory instead of copied, and the
     chip's own four samples a pixel and smaller copies of pictures;
   - the stage's shaders as the chip's own programs (an assembler for it, checked by the
     same player), so chrome and water go to the chip too;
   - the desktop's windows as layers the chip puts together;
   - other chips: Sandy Bridge and Haswell onwards need their own states. NVIDIA and AMD
     3D is much further off (their newer cards need the makers' signed firmware).
2. **Storage that checks itself and can go back in time**: a check sum on everything
   written, so a failing drive is caught and not believed, and snapshots, so any file can
   be had back as it was on another day ([docs/storage-plans.md](docs/storage-plans.md)).
   It belongs beside the locking above.
3. **Wide instructions and every core in the hot loops**: AVX2 and NEON in the 3D core
   and the video decoders. Begun with the new cipher, which is done: four blocks at a
   time and a file's pieces on every core took locking from 121 MB/s at best to 420 MB/s
   on a Raspberry Pi 4.
4. **Bravo compiled further**: calls are done; `for each change`, texts compared and
   tables as machine code are left (item 3 of Bravo's list above).
5. **Permissions for each app**: an app reaches only what it was given (its own folder,
   a file the person picked, the camera when asked), which also finishes the per-person
   side of locking.
6. **Smooth frames**: variable refresh rates and frames paced to the screen, for games.

## To do: quicker 3D and 2D with smaller numbers (quantization), where a computer gains

Set down on 17 December 2026 after looking at where quantization could help Theos. Much of
the 3D core's and the desktop's time goes on moving numbers through memory, not on working
them out: the 3D grain filter keeps sixteen 32-bit numbers a pixel (about 65 MB a picture at
1280x800), shadow and depth maps are 32-bit, and the desktop's glass, shadows and blurs pass
whole screens of pixels several times. Holding those as 16-bit floats or 8- and 16-bit whole
numbers moves half or a quarter as much. The blur already works this way (16-bit planes,
15-bit weights), and so does finding photos that look alike (a 64-bit fingerprint).

It's to be **a choice made for each computer, not a change for all**:

- **Only where it gains.** Whether it helps depends on the processor: 16-bit floats need
  F16C on a PC (Intel since Ivy Bridge, the E6530's; AMD since 2012) and are always there on
  64-bit ARM; 8-bit arithmetic is only quicker with dot-product instructions (the Pi 5's
  Cortex-A76, Intel and AMD processors with VNNI), and slower than floats on the Pi 4 and
  older PCs. So Theos looks at what the processor has, then measures: the same 3D scenes and
  desktop drawing both ways for a few seconds, kept the quick way only if it's quicker on
  that computer, under a settings mark as deep idle is.
- **Only where nobody can see the difference.** Each quick path is held against the full one
  on the test scenes (`tools/g3dtest`, `selftest=graphics`): no more than a fraction of a
  step of 255 apart on average, as the 3D core's vector paths are now. The last step down
  to the screen's 8 bits is dithered, so gradients don't band.
- **Settings shows it** (Settings > This PC > Processor: "Smaller numbers: automatic, on,
  off", and what the voice found); On and Off are there for comparing.

**Done (17 December 2026, late):** 16-bit floats for the 3D grain filter's planes, measured
on each computer as it runs (three pictures each way, kept if at least 5% quicker); held to
the 32-bit filter by `tools/g3dtest`.

**Done (18 December 2026):** the natural voice's big weights kept in 16 bits where that's as
quick (timed as the voice is read), and the weights it kept twice kept once: 58 MB less on a
Pi 4, as quick, the same sound either way. **Measured and left alone**, as they'd gain
too little to see: the rest of the ray-traced view's post-processing (29 ms of a picture
whose grain filter takes 827), the lamp's shadow map (5 to 9 ms of 72 to 146: at most 2 ms
to save), the desktop's glass (already 16-bit whole numbers, and remembered).

Left, in the order I'd take them:

1. **The ray tracer's tree of boxes in fewer bits**, for big models: each box kept as small
   steps within its parent's (8 or 16 bits instead of six 32-bit floats), as fast ray
   tracers do. Worth it only where the tree is bigger than the caches (a model of hundreds
   of thousands of triangles), so to be measured on such a model first.
2. **8-bit sums on processors with dot products** (a Pi 5's Cortex-A76, Intel and AMD with
   VNNI): none of the computers at hand has them, so it waits for one that can be measured.
3. Sound's last step down to 16 bits dithered, and dithering on the display chip for 6-bit
   laptop panels (for quality, not speed).

## Being worked on now: Theos on its own feet

Recommended on 15 December 2026 and taken up the day after ("work on 1 through 6"), with
two things decided then: **the translator from Bravo to Rust is dropped**, and **the game
studio is to be written in Bravo**.

Asked for on 15 December 2026: what to work on next, with an eye to making Theos simpler,
up to date with what it can now do, and more its own: less resting on Rust and on other
people's code. Where it stood that day: the kernel is about 229,000 lines of Rust and the
apps 59,000; Theos is built on another computer with Rust's tools; and it uses twelve
pieces written elsewhere (a boot hand-over, locks, a fixed-width font, JPEG and PNG
decoders, a JPEG encoder, the deflate packer, a font reader, a mathematics library, the
ACPI reader, a logging frame, and PC processor structures). (Two days later: none; see 6
below.) Bravo is Theos's own, and since this month Theos makes machine code from it by
itself, on the computer it runs on.
The recommendation follows from that: **make Bravo the way Theos is added to**, and let
Rust shrink to the kernel and the engines.

In this order:

1. **One of Theos's own apps written in Bravo, shipped in the image.** **Done for the
   first: the Calculator** (16 December 2026) is `apps/bravo/calculator.bravo`, and the
   Rust program it was is gone (211 KB on a PC, 264 KB on ARM; the Bravo text is 24 KB).
   It's the same Calculator to use. What the language lacked for it, and has now: keys
   pressed in a window (`typed key does`), a canvas that fills its window and is drawn
   again when the window changes size (`canvas fills`), rounded boxes, bold letters, how
   wide words are, and what Copy keeps (`copy`, `copied`). Still lacking, found by it: an app
   closing itself. (A canvas drawn at the screen's own scale on big screens was lacking
   too, as the Rust one had been; it came the same day, with item 5.) Next to move: the Clock, then Notes. This took the place of the
   translator from Bravo to Rust, which is dropped: it would have tied Theos's apps to
   Rust's compiler for good.
2. **The game studio written in Bravo** (item 4 of Bravo's list), on the game layer as it
   is. **Done, a first version** (16 December 2026): the Game Studio is in the
   Applications menu (under More), 351 lines of Bravo. A level is laid out by hand
   (blocks and balls put in, held and moved, each with a panel for its kind, size, turn,
   how it behaves, its colour, words and picture), played and put back, saved and opened.
   Pictures for things came with it. Left: more shapes, joints in the studio, what a
   thing does by itself (behaviour by kind), sizing by the corners, Undo
   ([docs/games.md](docs/games.md)); and a game reaching a level the studio kept
   without the level being copied to the game's folder first. What the language lacked,
   found by it: things side by side with a canvas that fills the window (the panel is
   rows above the level, where a column beside it would be better), and a way to say that
   part of the state follows a thing without writing each name three times.
3. **A program's machine code made once and kept**, so an app in Bravo opens at once and
   not after being read and checked each time; then more of a program as machine code,
   until a program whose types are all known doesn't need the interpreter. **The first
   half was measured and left out:** the Calculator's 833 lines are read, checked and
   given machine code in about a hundredth of a second (33 ms for the Game Studio in the
   test machine), so keeping machine code would save nothing a person could notice. **The
   second half moved on** (16 December 2026): `for each change` in machine code, found by
   counting what the interpreter was still left to do in real programs. What that count
   says is next: items added to a list (which needs the memory a list takes to be
   counted by its room and not by its items), then a record's fields and a list's items
   written when what's written is counted.
4. **The `machine` sub-language**: what lets Bravo read file formats, and so what lets
   work that's Rust's today move over. **Done, a first version** (16 December 2026):
   bits, bytes taken apart and put together, files as bytes, and what the computer has
   (cores, memory, battery). Bytes are a list of whole numbers for now, which is simple
   and costs sixteen bytes of memory a byte: files up to a million bytes. Left: numbers
   of an exact size as types of their own (`byte`, `int32`, `array 16 of byte`), which is
   what makes big files and fast work on them possible; and one of the small pieces
   Theos takes from elsewhere rewritten in Bravo with it.
5. **A round of simplifying.** **Done, a first round** (16 December 2026). The honest
   table is in [apps/README.md](apps/README.md): every app against where it runs,
   whether it's sharp at the larger sizes, what it keeps for each person, and what it may
   reach. Its biggest gap was closed for eleven apps and for everything written in Bravo
   (a program's paper is made for the screen's pixels now, which is what the Calculator
   lacked after it moved to Bravo), and then for Photos (the open photo is fitted to the
   screen's pixels), Videos and the Video Editor: 28 of 41 apps are sharp at Large and
   Extra large, from 14. Found by it and put right: Large was turned down at start on a
   computer whose firmware starts the screen smaller than the resolution chosen in
   Settings. The update's tag has its new name beside the old one, so the old can go
   later; the developer notes are sorted by subject, with a list at the top. **Left:**
   the thirteen apps whose middle is a picture they make themselves (PDF, Paint, the six
   games, the 3D apps, Experiments, the Camera, the Recording Studio), and the pictures
   still enlarged inside the sharp ones (thumbnails, covers, the photo editor's and the
   Video Editor's previews): each needs that picture made for the screen's pixels; the
   six apps still in the kernel; and an app opening a locked file itself. (The first
   stick, made before the rename, was given the new names when its owner asked: it's
   THEOSBOOT and THEOS now. How, for any other such stick, is in
   [docs/development.md](docs/development.md), "The name".)
6. **Fewer pieces from elsewhere**, easiest first, each only when Theos's own gives the
   same answers in tests. **Done** (17 December 2026): the kernel, the apps and the boot
   loader build nothing from elsewhere. The list, kept here:

   **Replaced** (on 16 and 17 December 2026):

   | Piece (the library it was) | What it did | Theos's own now |
   |---|---|---|
   | The boot hand-over (`limine`) | Reading what the boot loader hands the kernel | `src/handover.rs` |
   | Locks (`spin`) | One at a time, made once, made when first wanted | `src/sync.rs` |
   | Logging (`log`) | Carrying the ACPI reader's messages | a hook in the ACPI reader (`acpi::said`) |
   | Fixed-width letters (`noto-sans-mono-bitmap`) | The Text Editor's, Bravo's, the Terminal's and the crash screen's letters | Noto Sans Mono as a font, drawn by Theos's font code |
   | The PC processor's structures (`x86_64`) | Interrupt and segment tables, registers, ports, page tables | `src/x86.rs`, made a better way: one way in for every interrupt, one frame, as on ARM |
   | Packing (`miniz_oxide`) | Packing and unpacking: zip files, Word and Excel documents, e-books, PDFs, PNG and TIFF pictures, the spelling word list | `src/flate.rs` |
   | PNG pictures (`zune-png`, with `zune-inflate`, `zune-core`) | Reading PNG pictures | `src/imgfmt/png.rs` |
   | Reading JPEG (`zune-jpeg`) | Reading photos | `src/imgfmt/jpeg.rs`: the very pixels libjpeg gives (the decoder nearly every program uses), and quicker than the library |
   | Writing JPEG (`jpeg-encoder`) | Saving photos, scans and thumbnails | `src/imgfmt/jpegout.rs`: the very file libjpeg writes, byte for byte; smaller files than the library's, and quicker |
   | The zstd unpacker (`ruzstd`, in the apps only) | Reading the encyclopedias' articles and pictures | `src/zstd.rs`: the same bytes out of all 5,080 clusters of five encyclopedias (10.4 GB) and of files packed every way `zstd` can, twice as quick |
   | The font reader (`ttf-parser`, with `core_maths`) | Letters' outlines, widths and measures from the font files: Theos's own, and those inside PDFs (TrueType, OpenType, CFF) | `src/fontfile/`: the same answers for every character, glyph and name of 127 fonts and 63 CFF fonts, every outline to the last bit |
   | The mathematics library (`libm`) | Sines, roots, powers, logarithms, rounding: 55 functions, in 125 files | `src/math/real` (the `real` crate): every single-precision function correctly rounded, proved on all 4,294,967,296 inputs of each; double precision within half a unit for exp, log, pow, atan2 and hypot, 0.54 for the trigonometric functions; the very same bits on the PC and the Pi; sincos and sincosf new |
   | The ACPI reader (`acpi`, kept in `vendor/` with Theos's fixes, with `bit_field`, `bitflags`, `byteorder`, `lock_api`, `pci_types`, `scopeguard`, `smallvec`, `spinning_top`, `static_assertions`) | Running the firmware's own code for batteries, lids, brightness | `src/aml/interp`: on the 90 laptops' tables, the same 79 read; 81 exactly as before and nine better (brightness on five more, two lids); four to seven times quicker; a fifth of the size |

   **Still to replace:** nothing. Every piece is Theos's own.

   Counting what each brings with it, the kernel builds no piece from elsewhere today (29 at
   the start of 16 December 2026); nor do the apps or the boot loader. The tools that run on
   the computer Theos is made on aren't counted: they aren't part of Theos (some check
   Theos's own pieces against the libraries they replaced).

   The PC processor's structures weren't copied but made a better way, the way Theos's ARM
   side already was: every interrupt comes in through one piece of code that saves the
   whole processor state into one frame and hands it to one function, where the 256 are
   seen to on one page. For that the crash screen shows every register, an interrupt
   during an app can't bring the app's floating-point settings into Theos, and the
   kernel no longer leans on an experimental part of the compiler for its handlers.

   The picture codecs weren't made "close enough" but exact, so they could be checked to
   the last unit: Theos reads a JPEG to exactly the pixels libjpeg gives, and writes the
   file libjpeg writes, byte for byte ([docs/development.md](docs/development.md),
   "Packing, PNG and JPEG"). Reading is a quarter quicker than with the library it
   replaced; writing a little quicker, with files a tenth smaller. Photos' thumbnails are
   now read straight from a big photo at an eighth of its size (libjpeg's very pixels at
   that size too): 3.3 times quicker, in a sixty-fourth of the memory.

   The mathematics wasn't matched but bettered: where the library's single-precision
   functions were a unit off now and then, Theos's give the nearest f32 to the exact
   answer for every input, proved by trying all four billion of each; and the PC and the
   Pi give the very same bits. Powers are 1.8 to 2.8 times quicker than the library's,
   exp and log as quick or quicker, sines within a tenth
   ([docs/development.md](docs/development.md), "Functions of a real number").

   And the ACPI reader, written anew from the specification, reads every laptop the crate
   did, nine of them better, in a fifth of the code and four to seven times as quickly
   ([docs/development.md](docs/development.md), "The ACPI reader").

Found on the way, and put right: a PC whose timer is the old one (no I/O APIC in its
firmware's list) stopped at "Getting the keyboard and mouse ready" from 15 December,
when the random numbers began to be gathered before interrupts were let in; the clock's
rate is measured against the old timer chip itself now. And a real double fault is tried
now (`doublefaulttest`): it does reach the crash screen on its own stack.

Found on the way, and left as found: two of `tools/nvtest`'s 36 checks fail (the pixel
clock's order, and a pretend head that keeps no timing until its clock is set), the same
with this work and without it, so from before it. (`tools/pdftest` and `tools/printtest`
didn't build either, since Photos learned every photo type; they do again since
17 December.) Neither is in what a push checks.

**What I'd do next** (recommended 17 December 2026, now that nothing comes from elsewhere):

1. **The new reader on the E6530**: **done** (17 December 2026): its log of build de00494
   reads the lid, the brightness levels, the three bays and the battery (93%), and the
   VBIOS from the firmware, the first reading in 657 ms where the crate took 1,498.
2. **Four at once, correctly rounded**: `sinf`, `cosf`, `expf` and `logf` for four numbers
   at a time in the vector registers (NEON on the Pi, SSE2 on the PC), giving the very
   bits the one-at-a-time functions give (checked on every input the same way), for the
   3D core's, the pictures' and the sound's loops. The quick path already does each in
   double precision with a check at the end, which is what vectors are good at.
3. **More from the firmware's code**: **done** (17 December 2026, later): `Load` and
   `LoadTable`; the processor told what Theos handles and its speeds, limit and idle
   states read and followed; thermal zones and fans read and acted on (off when critical,
   sleep when hot, slower when passive, fans on when active), shown in Settings > This
   PC; the interrupt routes read and kept ([docs/development.md](docs/development.md),
   "More from the firmware"). What it led to: deep idle as deep as the firmware lists
   (C7 on the E6530), measured before it's kept, and devices' own interrupts (both done
   the same evening, above); interrupts through the firmware's routes for devices without
   MSI are still to come.
4. Then the six advances above, from the first (the graphics chip drawing).

Not recommended: rewriting the kernel itself away from Rust. What Rust gives there
(memory that can't be misused by mistake, in the part where a mistake takes everything
down) is worth more than being without it, until Bravo can promise the same.

## To do elsewhere

- **Apps still to come**, why, and what each needs: [docs/app-plans.md](docs/app-plans.md).
- **Storage and USB still to come** (writing to Windows drives, a mirror for Theos storage
  and more): [docs/storage-plans.md](docs/storage-plans.md).
- **Graphics drivers**, stage by stage (NVIDIA, Intel, two screens, sound to monitors):
  [docs/graphics.md](docs/graphics.md).
- **Hardware**, stage by stage: [docs/hardware.md](docs/hardware.md).
- **3D**: what Theos's own 3D core does and what it leaves out:
  [docs/3d-graphics.md](docs/3d-graphics.md).
- **Games made on Theos**, and the game studio they lead to:
  [docs/games.md](docs/games.md).

## Further off

- Theos fully native, and able to run Steam games natively. What that would take is in
  [docs/3d-graphics.md](docs/3d-graphics.md); it comes after the drivers.
- Whether Theos ever has the internet.

## For people writing code

- Writing programs **on Theos, in Bravo**: [docs/bravo-guide.md](docs/bravo-guide.md) (the
  same guide Bravo's Help shows), then [docs/language.md](docs/language.md) for the rules
  in full and how the language is built.
- Building Theos, running it in the test machine, its boot options and the release hook:
  [docs/development.md](docs/development.md).
- Writing an app in Rust that runs separately, and the calls it can make:
  [apps/README.md](apps/README.md) and [docs/hardware.md](docs/hardware.md), "The app
  engine".
- Everything else: [docs/README.md](docs/README.md).
