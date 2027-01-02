# Theos: where it stands, and what's next

*Kept up to date with the code. Last brought up to date: 31 December 2026.*

This page is the short answer to "what works, what hasn't been tried, and what's being done
next". The long answers are linked from each part; how each finished piece was built, with
its measurements, is in [docs/development.md](docs/development.md), by subject.

## The goal: Theos builds itself, on itself

*Written 30 December 2026, asked for by Theos's owner in these words: "Theos should have a
goal written to be a self sustaining system and Theos building itself. This should allow AI
full capability of efficiency."*

**Theos is to be a system that sustains itself: every line of it written in its own
language, Bravo, and built, checked and changed on a computer running Theos, with nothing
needed from any other system.** Today it's about 308,000 lines of Rust and 86,000 of Bravo,
and it can only be built on Linux with Rust's tools. The road from here to there is "To
do: Theos building itself", below: nine steps, each with what's done when it's done and
how that's known. It's the first thing in "What I'd do next" until it's walked.

**Why, and what "full capability of efficiency" asks.** Most of Theos is written by an AI
working with its owner, and will be. An AI works at its best on a system it can hold
whole: one language, read from the first line to the last with nothing hidden in another
maker's tools; a change built in seconds and checked in minutes, where it was made; and
every result (a check's, a test's on a real computer) written down in words it can read.
Each thing Theos still needs from outside is a place where that work slows or stops: a
second language to keep in mind, a compiler nobody here can change, a build that takes
twelve minutes on one computer and can't be made on the one being tried, a result that
has to be carried back by hand. So the goal is measured from that side too:

1. **One language.** Anything in Theos can be read and changed knowing Bravo and nothing
   else. (Measure: lines of Rust left. 308,000 today.)
2. **Built where it runs.** A change to Theos is made, built and started on Theos.
   (Measure: what still has to be built on another system. All of it at first; since 31
   December a part in Bravo can be changed and built on Theos, and since 1 January 2027 by
   Theos's own compiler, which can be changed and built there too.)
3. **Quick.** A change to one part is running in seconds; all of Theos is rebuilt in
   minutes. (Today: 2 to 12 minutes for any change, on a Raspberry Pi; for a part changed
   on Theos with `build`, 5 milliseconds and up.)
4. **Checked where it runs.** Every check there is can be run on Theos, and says what it
   found in words. (Today: the Terminal's `selftest`, 51 checks, and since 1 January 2027
   `build test`: some 8,400 questions to 56 parts and programs, and 177 programs of the language's tests.
   1,808 run on Linux.)
5. **Nothing by hand.** What a try on a real computer found is in its log, read by a
   tool, not remembered and typed. (Begun 30 December: "Done lately", a test's log.)
6. **The same on every computer.** What's built from the same sources is the same bytes,
   wherever it's built, so a build can be trusted without trusting the builder. (Since 1
   January 2027 `build check` shows it on Theos for 57 parts and programs in Bravo and the compiler.)

(That this is what the sentence about AI means is my reading; the goal itself is as asked.)

## Where it stands

- **What it does.** Everything in [docs/features.md](docs/features.md) works today in the
  test machine (QEMU), as a PC and as a 64-bit ARM computer. The README has the short
  version and the screenshots.
- **How that's known.** Every push builds Theos for both kinds of computer. At each
  checkpoint (a version: 0.9 is the first) the USB images are made, started in the test
  machine (a PC from UEFI and from BIOS, and a Raspberry Pi), and only then published as
  the release `latest`, named by the version (`tools/release.sh`). The host tools under [tools/](tools/README.md) check the parts
  that can be checked without a computer to run on (file systems, the maths, printing,
  the 3D core, the voice, the language).
- **Real computers it has run on:** an AMD Ryzen 7 5800X on an ASUS ROG STRIX B550-F with a
  GeForce RTX 3080 and two monitors, and a 2012 Dell Latitude E6530 laptop
  ([docs/under-the-hood.md](docs/under-the-hood.md), [docs/graphics.md](docs/graphics.md)
  "Tested PCs").
- **Nothing from elsewhere.** The kernel, the apps and the boot loader are all Theos's own
  code (since 17 December 2026).
- **Offline, on purpose.** Theos reaches the printers in the house and nothing further
  ([docs/network.md](docs/network.md)).

## Waiting for a try on a real computer

These work in the test machine and are written for real hardware, but nobody has seen them
on it yet. The feature list marks each *waiting for a try*. What a log should show, and how
to send one: [docs/real-pc-guide.md](docs/real-pc-guide.md), [docs/hardware.md](docs/hardware.md).

**The E6530's logs of 19 December** (builds 9994a7a and 933) settled most of the last list:
the graphics chip draws the Experiments' 3D scenes (shadows too), now 5.6 ms a picture at
its fastest clock (17.2 before); the USB 3 controller's and the sound chip's interrupts are
proven; Theos's memory is kept out of apps' reach and 20 devices are kept to its own, with
USB, the disk, sound, Wi-Fi and the video engine all working; the voice chooses its weights'
size by measuring there, and the 3D Viewer's grain filter rightly keeps 32-bit; Theos installs on
its disk and starts from it in 4.5 s. HDMI on its NVIDIA chip was refused again on all six
ways.

**Its log of 28 December** (build 1293) says: it starts Theos by UEFI, for the first time
(the boot loader was made safe for old firmware on the 23rd), counts a new version's first
start and proves it (`starts: on trial (Try 1)`, then `boot/starts.txt says good`); the look
for a newly plugged-in monitor takes 3 thousandths of a second at most, where it stalled for
90; the keys' and the touchpad's part and the storage's parts in Bravo are made ready and the
library is where it was; Pinch opens from the menu; and Theos installs onto its disk (159
files, none failed). Two things were wrong there and are mended ("Done lately"): Photos was
stopped wherever it had thumbnails to make, and a click on the menu's box to type in closed
the menu. HDMI was refused again, and for the first time the log has what the head held when
it was.

**Its log of 29 December, evening** (build 1360, the first built from work done on the
second Raspberry Pi; started by UEFI, Secure Boot off) says: the HDMI monitor, plugged in
after Theos had started, was noticed by its socket's pin and lit (1920 by 1080 at 60 Hz,
"ASUS VG249", the desktop extended onto it); the chip's hot-plug interrupt still never
comes (`NVIDIA hot-plug 0 (asked)` each minute), so it's the pins, read every two seconds,
that notice. **Settings > Display with two real screens**, which the test machine can't
show: the second screen dragged to the other side and let go (`side: 0` to `side: 1`), and
each screen pressed to make it the main one, six times; every change as it should be
(`held_let_go`, the part's since that evening). **The PDF app** with its window's part
(198,425 bytes of machine code, ready in 870 millionths of a second): a new PDF, things
added to its page, a photo added; nothing stopped. Four things the log shows that want
mending, none of them new that day: (1) in a new PDF every redraw of what's been added
reads a small PDF made for the purpose, and the log has `pdf: rebuilding the
cross-reference table` 89 times; (2) the PDF app gave back 285 MB when it was closed, for
one page; (3) the desktop didn't look at the keys or the pointer for 2.3 seconds while the
network found the printer (`feel: busy for 2348 ms ... on the network`), and for 0.8 of a
second twice on the PDF app's start; (4) the boot loader takes 5.2 seconds to read the
kernel from the stick (47 MB). Whether the HDMI picture is right to the eye isn't in a log.

**Its second log that day** (build 1299): started with Secure Boot on, after the one
approval (`started by UEFI with Secure Boot on (the kernel's signature checked)`); the
Terminal's `selftest` forty lines "ok" on its own processor; Writer's "Save as PDF" by the
font cutter in Bravo; and **the HDMI monitor on its NVIDIA chip lit**, 1920 by 1080 at 60 Hz,
with the desktop on it, Mirror and Extend both taken. The picture there isn't right yet:
rows of older pictures are left in it. **Its next log**, the lines to read:

- **The HDMI monitor's picture** (lit since 28 December; shown as five copies side by side
  on three tries, and a film of the fourth showed why: the chip's display engine reads the
  picture's memory in another order than the way Theos wrote it; "Done lately"). Theos now
  writes it the engine's way; the laptop's log of that night has it lit that way (`BAR1 ...
  by 64 KiB pages`, `the test picture, written through BAR1`), and its owner's word is
  "getting better": what's still wrong to the eye, if anything, isn't said yet. What it
  should show: the monitor one dark colour for a
  moment, then the test picture, right, for four seconds, then the desktop, right. The
  log's lines: `nvidia:   BAR1 at 0xe0000000 (256 MiB) by 64 KiB pages: ...` and `the test
  picture, written through BAR1, stays for 4 seconds; then the desktop is drawn there`. A
  photo or a film of the monitor says more than the log can.
- **The Terminal's tests** (seen on the laptop the same night: `bravo selftest: all 47
  checks as they should be`).
- **An ASUS Q524U** (tried 28 December, night): shim stopped before Theos's loader, "Something
  has gone seriously wrong: import_mok_state() failed: Volume Full", with Secure Boot off as
  far as its owner knows. A fault of the shim the stick then carried (15.8), mended in shim
  16.0; the stick carries 16.1 since 29 December. **To try again on that laptop.**
- **A monitor plugged into the laptop's HDMI socket after Theos has started** (new, 28
  December, last thing; untried): the log's `irq: NVIDIA hot-plug interrupts by MSI ...:
  proven` and `nvidia: a monitor plugged in later is told by the chip's hot-plug interrupt`,
  then at the plug `the chip's hot-plug interrupt came` and the lighting. `couldn't be
  proven` there means it's found by a look every two seconds instead, and says what to
  mend. To try it: start Theos with the HDMI cable out, then plug it in.
- **The stick's new boot loader** (on it since 28 December, night): the laptop starts from
  it by UEFI as before (it has Secure Boot off); with Secure Boot turned on there, the blue
  box once more, "Enroll key from disk", `THEOS-SECURE-BOOT.cer`, and then never again.
- **Photos** on the installed Theos, where it was stopped: the log's `Photos: theos: N
  photos decoded at once on 8 cores`, then `all photos loaded`, and no line with `stopped`
  (on the evening of the 28th it opened there with its thumbnails remembered, so the
  decoding on other cores still hasn't been seen on the laptop: a photo it hasn't seen,
  copied into Theos storage, would show it).
- **The log saved when an app stops** (since 28 December; seen in the test machine with an
  app made to fail): should any app stop there, its notice ends "Log saved: STOPPED.TXT."
  and that file is on the stick's boot partition beside the others (from
  a start off the disk without the stick: `DISK-STOPPED.TXT`, after one start from the
  stick).

- **A PDF with accented letters** from a program that names none of its letters
  (ReportLab's do), if there's one to hand: it should read "Café" where it read "CafA"
  (since 28 December; the rest of that night's work was seen on the laptop the same day:
  the Terminal's `selftest`, forty lines "ok", and Writer's "Save as PDF").
- **The PDF app's blank pages** (since 28 December, afternoon): "New empty PDF" opens on a
  blank page; "Add page" adds another; what's written on them is in the PDF saved.
- **The stick, seen from the installed Theos** (seen from the stick's own on 19 December):
  the installed Theos's log (DISK-LASTLOG.TXT, started from the disk) with the stick's
  `"USB Flash Drive"` line, then `later: copying 3 file(s) ...` and diagnostics saved on
  the stick.
- **A register dump from Linux** on the laptop with the HDMI monitor lit, if the lines
  above don't settle it (`tools/nvdump.py`, [docs/real-pc-guide.md](docs/real-pc-guide.md)):
  then Theos's and nouveau's are held register by register.
- **A monitor plugged into its VGA socket after the start** still lit by itself, within
  four seconds (the look for it was made quick on 23 December; seen quick on the 28th, with
  nothing plugged in there).
- **The beach in a full window** (since then): `3d: Experiments: pictures took long: now at
  half the size, enlarged`, and how many ms a picture takes after it (143 before).
- **Its touchpad, pointing stick and keys through Bravo** (since 24 December, evening): `parts:
  hid ready in N us` at the first touch, and everything as before: one finger points, two
  scroll, a tap clicks, the stick, both rows of buttons.
- **Theos storage read and written by Bravo** (since 24 December, afternoon): `parts: exfat
  ready in N us`, then `library: on ...` with as much free as before, and every photo, song
  and document where it was; Settings and Notes kept over a start; and, with an app open, a
  hibernation or a sleep the app comes back from (it was closed before).
- **Pinch** (since 26 December, night): it opens from the Applications menu (the fifth
  tile); New recipe's Add a photo shows the photos in Theos storage as pictures within a few
  seconds; Import reads a web page's PDF and shows its lines (the log says nothing of it
  unless the reader stops: `pdf: ... stopped`); a film, a sound and a document pressed on a
  recipe's page open in Videos, Music and PDF; Read aloud is heard.
- **The EDID reader in Bravo**: `parts: edid ready in N us, with N bytes of machine code`
  once a monitor is lit by Theos's own driver, with the same sizes and rates in Settings >
  Display as before.
- Not tried yet: **sleep** (with Theos's own interrupts), **a reading aloud** (`starts
  playing while it's made`), **the vault** (Files, To vault, Lock vault), **a Bravo program
  opened twice** (`bravo: Calculator taken as it was made ready before, in N ms`), and
  **CHECKUP.TXT** (Settings > This PC, "Check now").

**Other computers:**

- Raspberry Pi 4, Pi 400 and Pi 5 ([docs/raspberry-pi.md](docs/raspberry-pi.md)), and a
  Pi's own random-number generator (mixed in, counted as nothing until seen working)
- Processors and motherboards beyond the two above (sensors, speed control, cores without
  MWAIT)
- NVMe drives behind Intel VMD; RAID volumes made by Linux's mdadm; writing to Linux
  drives, with a real NAS drive; reading a real Mac drive
- A real phone over USB; real printers and scanners; real USB sound devices; laptop
  touchpads on I2C
- A second monitor on Intel graphics other than the E6530's VGA socket; NVIDIA HDMI and DVI
  monitors, sound to an HDMI monitor, and RTX 20 and GTX 16 cards
- Apps at Settings > Size's Large and Extra large on a real big screen (28 are drawn at its
  own pixels)
- **The going back to the version before, on real firmware** (since 23 December): the
  loader writes one byte to the boot partition through the firmware's own driver and reads
  its keyboard as it starts. The counting is seen on the E6530 (28 December, by UEFI:
  `starts: on trial (Try 1)` at a new version's first start, then `starts: this version has
  reached the desktop`); a version that doesn't reach the desktop, and the one before it
  started in its place, hasn't happened on a real computer
- **A Steam Deck** (since 23 December): the desktop the right way up on its panel, which
  lies on its side, and touches landing where they're made. Its log should say `display:
  the firmware's picture is ...`, then `display: the panel stands otherwise in its case
  than its picture is kept (a Steam Deck, "Galileo")`, and `theos: display 1280x800`; if
  the picture is sideways, slanted or striped, the boot option `turn=` and that first
  line say what to change ([docs/hardware.md](docs/hardware.md), "The Steam Deck's first
  stage"). Turning Theos off from its menu saves the log on the stick, no keyboard needed
- **Dictation** (since 27 December; two networks since that afternoon): heard only from
  recordings so far. With the listening files in the stick's voices folder, the log says
  `listen: "english-2" found (1 of the first kind of network, 2 of the kind that writes):
  dictation is offered` ten seconds after start and the taskbar shows a microphone; a click
  on it, `listen: on, by the ...` (which microphone), `listen: sums like a network's take N
  ms here: the biggest (or smallest) of 2 networks that write` (a Raspberry Pi 4 takes 300;
  180 or less chooses the bigger), `listen: ... is ready to listen with (two networks: ...)`,
  then for each saying `listen: heard "..." (N ms of sound, in M ms: tables across ...,
  attention ...)`. What a first try tells: how quick that computer is at a network's sums
  and which network it chose, how long each saying took and on what, whether the
  microphone's own noise stays under what counts as loud (sayings of nothing, or one that
  never ends, would say not), and how well it hears a person and a room it wasn't taught on
- Bravo, its editor, the Terminal, programs as apps and games made in Bravo

## Done lately

Newest first; each has its account, with figures, in
[docs/development.md](docs/development.md) under the same name.

- **The programs Theos ships, built on Theos** (2 January 2027). The Calculator, Clock, Notes,
  Contacts, Calendar, Pinch and the Game Studio are made ready with their machine code as Theos is
  built, where they were compiled at every opening (Pinch's first picture after 97 ms, not 191), and can be changed on Theos as its parts can:
  their files are in the folder Theos source, `build` makes a changed one, tries it with what people
  do in it in a made-up world, and the next one opened is yours. `build check` makes 57 parts and
  programs now, in the same 9 seconds. What stands in for a window and a drive is one piece of code
  for Linux and Theos (`src/pretend.rs`), so all 147 of the language's tests run on Theos, those
  with windows too, and the 9 stepped through: `build test` makes 177 programs where it was 121.
  The programs' scripts are held to what's drawn now, not only to the words: of 700 planted
  mistakes 515 are noticed, where it was 219.
- **Step 5: records and lists made and let go of by Bravo's own machine code** (2 January 2027).
  What a program makes has been Rust's to make, count and let go of since the first day: 122
  million askings in the largest run there is, the compiler compiling every Bravo file. Now
  machine code makes records, cases, lists and texts written out, moves a full list to more
  room, and lets go of them however deep they go, from a stock of memory of its own that Rust
  fills 190,000 times in that run and gets back when the program ends: 20.6 million askings are
  left, most of them for texts. Anything can be put into an item, a
  field or the end of a list by it, whatever its kind. The compiler in Bravo is a tenth quicker by
  it on the Pi 5 (33.3 seconds for 36.7) and a seventh on the Pi 4 (85 for 99), for a twentieth
  more machine code. In both makers, every byte alike for 86 programs on both kinds of
  processor; the language's 147 tests now also run as the compiler in Bravo makes them
  (`COMPILER_ONLY=runs`), nothing left held after any, and one that makes everything there is
  is told "no more memory" at every one of its askings. Texts put together, tables and lists of
  bytes are Rust's still, and so are the blocks the stock is filled with.
  (`src/bravo/maker.rs`, `compiler_native.bravo`, `compiler_make.bravo`; docs/language.md,
  "What machine code makes and lets go of itself".)
- **Step 5: the kernel's memory handed out by Bravo, with nothing under it** (2 January 2027).
  The first piece of Bravo that stands on nothing but the processor: the allocator for blocks
  over 4 KiB (`src/parts/heap.bravo`), which the kernel's heap has gone by since its first
  line, on ARM and on a PC. `bravoc --alone` makes such a part: whole numbers and two words for
  memory, every line machine code, and how much room it takes written down; the compiler in
  Bravo makes it too, every byte alike, so Theos builds its own allocator (`build check`, 50
  parts). Held to the Rust it was (`bravotest heap`): the same addresses and the same memory for
  680,000 requests made up and for what Theos itself asked while it showed photos, played
  films and built itself. It takes 0.1 µs a request where the Rust took 0.03, which is
  20 ms of building and testing all of Theos. Blocks up to 4 KiB still come from lists in Rust,
  and so does the separate apps' own memory. (`src/alone.rs`, `src/bigheap.rs`,
  `src/bravo/alone.rs`; docs/language.md, "Parts that stand alone".)
- **Theos building itself: what a changed part is asked, asked deeper** (1 January 2027). The
  questions `build` asks a changed part before it's used were weakest where a mistake only shows
  in long data. Four things were wrong, and are mended: only whole answers were asked for, and now
  the calls a part makes inside itself are questions too; long data couldn't be written down
  (a font, an exFAT drive once it's open); a film's or a song's file had no end, so their readers
  were only ever asked what can't be read; and questions were picked for the ways they take, where
  now they're picked as well by which planted mistakes they notice (`tools/share.py learn`, on
  both Pis). On 2,431 mistakes that nothing was picked by, 1,610 are found where it was 1,317:
  films and songs 190 of 300 (91), listening 41 of 60 (3), fonts 24 of 30 (2), exFAT 19 of 30
  (6). Some 7,800 questions, twice as many. Still weak: the PDF reader's document, words and
  fonts, MPEG, and tables of words. 22 films of a few thousand bytes are in the repository
  now, so `bravotest media` has some on every computer. (`tools/bravotest/src/questioncheck.rs`,
  `tools/bravotest/small`, `tools/lists/learn`, `src/questions.rs`.)
- **Step 5 begun: what machine code still left to the interpreter in ordinary work** (1 January
  2027). For Bravo to run with no Rust under it, its machine code may never go back to the
  interpreter. While the compiler compiled every Bravo file there is, it did so 1,080,017
  times; now 616. New as machine code, in both makers, the Rust and the Bravo one, byte for
  byte alike: loops that change a list's items, something held twice and about to be changed,
  steps worked out, tables gone through, comparisons of a value whose kind isn't known, and
  asking whoever runs a program whether it may go on. It isn't quicker by it (an instruction
  costs the interpreter little more): it's the way to having none. What was left of step 5 was
  what machine code asks of Rust, 62 million times in that run: records and lists made,
  counted and let go of. That wants memory in Bravo, which is next. (`src/bravo/maker.rs`,
  `src/parts/compiler_make.bravo`; docs/language.md, "Gone on with, not gone back from".)
- **Theos building itself: the history of its sources, kept and carried on Theos** (1 January
  2027). Step 4 of the road. The Terminal's `history` keeps each state of the folder Theos
  source that's saved (`history save WORDS`), shows what's different line by line, goes back
  to any state, and puts together what was changed on two computers, or on Theos and in its
  repository. What it keeps is one file, `history.bundle`, which git reads as it is, and one
  that git makes is taken in on Theos: so a change goes from Theos to Theos, or to the
  repository and back, on a stick, with its history. What's in the folder is never lost:
  it's saved before anything is put in its place. A part in Bravo does all of it, held to git
  itself. Walked through in the test machine; not yet on a real computer. For now it's the
  sources Theos carries, its parts in Bravo. (`src/parts/history*.bravo`, `packing.bravo`,
  `unpacking.bravo`, `apps/docs/src/history.rs`, `tools/bravotest/src/historycheck.rs`.)
- **Theos building itself: what's built is sealed, a switch in Settings, and the apps'
  parts** (1 January 2027). What was left of step 2 of the road. With Secure Boot on, what
  `build` keeps is sealed with a key that only this computer has: made by the boot loader, kept
  in the firmware where nothing that runs later can read it. A part changed on the stick by
  somebody else, or built on another computer, isn't used; nor is anything kept where there's
  no such key, since an older loader would otherwise be a way around it. Settings > This PC has
  the switch (**Parts built on this computer**). And the parts that apps carry, the PDF
  reader, its window and the films' reader, are built by `build` like the kernel's: 48 in
  all. Walked through in the test machine, an emulated PC with Secure Boot among them; the
  seal not yet on a real computer, and it needs the new boot loader, which the stick gets
  when its owner says so. (`loader/src/ownkey.rs`, `src/own.rs`, `src/partrun.rs`.)
- **Theos building itself: a part tried on Theos before it's used, and the language's tests
  run there** (1 January 2027). Step 3 begun. Theos carries some 3,900 questions for its 48
  parts in Bravo, picked from what their checks ask so that they take the most ways through
  each part, with the answers. `build` asks them of a changed part: one that stops is refused,
  one that answers otherwise is used and the difference shown; a changed compiler has to get
  257 programs of the language's tests right too. `build test` asks everything in use (14
  seconds on the Pi 5), `build anyway` overrules. They find 63 in a hundred of planted
  mistakes, where the whole checks on Linux find nine in ten. (`src/questions.rs`,
  `src/parts/questions/`, `tools/bravotest/src/questioncheck.rs`, `tools/share.py questions`.)
- **Calls that change a record's field, in machine code** (1 January 2027). `add(change
  board.cells, 5)` and a call of a function of one's own handed a field or a list's item to
  change were the interpreter's: machine code stopped there, 17 million times while the
  compiler compiled everything. Now both makers, the Rust and the Bravo one, hand the field
  over themselves. The compiler in Bravo is a sixth quicker by it (itself in 2.5 seconds from
  3.0, every Bravo file in 36.6 from 40); any part that keeps what it knows in a record gains
  the same way. Found on the way, and mended: in a program of more than 256 values written
  out, machine code on ARM looked at the wrong one's kind before reading the right one, and
  left the work to the interpreter for nothing (no answer was ever wrong). (`src/bravo/maker.rs`, `compiler_make.bravo`.)
- **Theos building itself: what Theos builds with is its own compiler, and the Rust one
  leaves the kernel** (1 January 2027). `build` in the Terminal makes Theos's parts with the
  compiler written in Bravo, carried in the kernel as one more part, and 16,600 lines of
  Rust are no longer in the kernel. The compiler can be changed on Theos like any other part:
  a changed one is used once it has made itself the same twice over. New: `build check`, which
  makes all 45 parts and the compiler itself again from the sources Theos carries and holds
  every byte to what's in use (9 seconds on the Pi 5). A build goes on beside everything
  else, and Esc stops it. (`src/own.rs`, `src/parts/compiler.bravo`, `src/bravo/maker.rs`.)
- **Theos building itself: machine code made by the compiler in Bravo, and the compiler
  compiling itself** (31 December, night): **step 1 of the road is done.** The third and
  last stage, seven pieces and 8,038 lines: ARM's instructions and a PC's as bytes, what
  each instruction reads, writes and leaves, what each place is sure to hold, values kept
  in registers, each instruction's machine code, the whole program's. From a program's text
  to its kept machine code, for both kinds of processor, every byte is the one the Rust
  makes: for 63,824 programs, every right one in the repository among them and so the
  compiler itself, which compiles its own 25,000 lines into the bytes the Rust made of them.
  Every piece agreed the first time it was compared. 1,538 mistakes planted in its eight files, 1,350 found. It takes six times as long as
  the Rust: 3.0 seconds for itself, 40 for every Bravo file there is.
- **Theos building itself: a part changed, built and used on the computer it runs on** (31
  December, night): step 2 of the road, its first version. `build sources` in the Terminal
  puts the sources of Theos's parts in Bravo (80 files, carried in the kernel) in a folder,
  they're changed there, and `build` makes the changed ones anew and uses them, that moment
  and at every start after. Off until the person allows it, on each computer, in a window
  of Theos's own. A mistake, or a part that no longer takes and gives what Theos hands it,
  changes nothing; a part that stops is put back there and then; a start that doesn't
  reach the desktop, or Esc as it starts, leaves them out. What's kept is text, never
  machine code. Walked through in the test machine, each of those seen. (`src/own.rs`,
  `apps/docs/src/build.rs`; what it's compiled with is still the kernel's Rust compiler.)
- **A record in one piece of memory** (31 December, night), for the speed of every part in
  Bravo. A record took two pieces of memory, as a list must whose items come and go; its
  fields never do, so it's one now (`share::Row`; what a case holds, too), and machine code
  reads a field straight off the record's own address. The compiler in Bravo makes every
  Bravo file there is ready in 11.8 seconds where it took 13.1 (4.8 times the Rust's time
  where 5.4); the kernel's small parts are as they were. The row by itself was tried at
  random under Rust's address sanitizer, 200,000 and more deep on a small stack, and by four
  threads at once; ten mistakes planted in it, ten found. Records made by machine code
  itself, as recommended, was looked into with that in place and left: it's some 7 parts in
  a hundred of the time, and the largest thing left is the processor waiting for memory.
  Kept machine code says format 20.
- **Theos building itself: stage B done, a program made ready the same byte for byte**
  (31 December, evening). Statements, questions, `together`, apps
  (`compiler_body.bravo`), the tables and the bytes (`compiler_image.bravo`), and what
  makes instructions quicker (`compiler_inline.bravo`: constants kept once, a record's
  fields held through a loop, small functions written into their callers): with those the
  compiler in Bravo goes from a program's text to the image Theos keeps, and the image
  is the Rust's to the byte, made for stepping and made quick, for all 63,797 programs
  with nothing wrong there are to try (every one in the repository among them, the
  compiler itself too). 12,000 of those are made for this, by a generator of right
  programs that aims at what only this stage does. The first try took 32 seconds for
  every Bravo file (with plantings running beside it): one line that handed a record over as it was while changing it (a
  copy of every row, each time), a function's lines moved to new places over and over,
  and functions made twice; now 13 with nothing else running, 5.4 times the Rust's.
  430 mistakes planted, 364 found; what the rest showed wasn't tried is tried now. **The
  checks run side by side**: a share for each core, the whole
  suite's 56 minutes of work in 16 (and on both Pis in 12: `tools/share.py suite`).
- **Theos building itself: values into instructions** (31 December, midday). Stage B's
  third piece, and the first that makes instructions: `src/parts/compiler_steps.bravo`
  (1,343 lines; `lower.rs`'s `value` and what it rests on, some 850 lines). A function's
  instructions are rows of numbers here (a kind, a sum, four numbers, a number with a
  fraction, a line), with one table saying what each of the 78 kinds holds, which the
  listing goes by and the image's bytes will. Every case of how a value becomes
  instructions, in the Rust's order: sums, joins in a row, a small number carried in
  the instruction, `div` by a power of two as bits moved, `and`/`or`/`or else`/`try`
  as jumps, fields and items reached through working places, `min`/`max`/`abs`,
  records and lists made of parts worked out first, calls with what's handed over to
  be changed opened last, and the tree made over to read working places where part of
  it needs instructions. The same as the Rust on the first run. Before planting, every
  one of the 519 made-up values was put where a function's line can have one, ten
  ways, and 9,000 functions of twos of them: the lines' check is 245,270 made-up
  functions, and the checker itself says 180 different sentences in it where it said
  98. 200 mistakes planted: 136 found at first, fourteen more once what they showed
  was tried (something read before what follows changes it; items and fields that
  aren't numbers, inside a word; a place inside a place), and the other fifty change
  nothing that can be seen yet. The tool keeps only the made-up programs it will try
  (it kept all 190,000 to pick from: 400 MB), and has a way to compare instructions
  alone, for planting.
- **Theos building itself: what's asked before instructions are made** (31 December,
  morning). Stage B's second piece: everything the instruction maker asks of a program
  before it makes anything, `src/parts/compiler_asked.bravo` (1,553 lines; in Rust,
  `pure.rs` and some 550 lines of `lower.rs`): of a function, whether it only works
  values out, which names it changes, whether it's small and plain enough to be written
  into its callers and the room that takes; of a value, whether it needs instructions
  of its own, hands something over to be changed, is plain, can be reached where it
  lies, and what kind it's sure to be; of a sub-language's word, whether it's a sum or
  reads a number out of bytes; of a question, how much is in it; of each of the 67 sums,
  what kind it gives. The same as the Rust on the first run, for every right program the
  checks try (35,778 now). 160 mistakes planted: 135 found at first, eleven more once what
  they showed was tried (a question in a function, which the made-up statements had
  never had; something more than a working-out in every place of every statement;
  something handed over to be changed inside a field or a minus; the sub-languages'
  words that are sums), ten no mistakes. **The checker's speed looked into**: counted
  (29.8 million asks of Rust; one function, "does this value fit", made three records
  for every value there is, 6.8 million of them), mended there and in what every sort
  and made thing starts with: 5.8 times the Rust's where 7.0. The measure now says its
  two halves: reading each file with its other files (2.7 s of 6.1) and checking (3.3).
  What's left is memory made and let go of, the code maker's to mend.
- **Theos building itself: the checker finished, and stage B begun** (31 December,
  small hours). The compiler's first stage is all in Bravo: the checker's other three
  pieces, values (`compiler_values.bravo`, 2,766 lines), a function's lines
  (`compiler_lines.bravo`, 837) and an app's state and windows (`compiler_apps.bravo`,
  697), which with what was done on the 30th is the whole of `check.rs` (2,943 lines).
  Each agreed with the Rust on the first run of its check; they stand now at 56,634
  made-up programs of values, 111,116 made-up functions, 46,998 made-up apps, and
  **every one of the 420 programs in the repository's Bravo files, the 150 that must
  be turned down among them, said to be right or wrong in the same sentences about the
  same lines by both compilers**. 610 mistakes planted in the three: all found but
  those that change nothing a program can show, once what the misses showed was tried
  (nine things in all, from a function that gives nothing back by its first way
  through to the state's first name). **One was a real slip**: `- 0.0` is minus nought
  to the Rust and was plain nought to the Bravo, seen only once a made-up program
  named such a `let` in another. Seven times the Rust's time, not looked into yet. **`text_at` called straight**: a text made of a list's bytes is
  an instruction of its own (`Op::TextN`), which machine code has Rust do directly
  where it went back to the interpreter: three million of them in 0.42 seconds where
  they took 0.78; a program's words 2.4 times the Rust's where 2.5 (a kept program
  says format 19). **Stage B (instructions) read through and laid out** in seven
  pieces under "Theos building itself", **and its first done**: the image's bytes for
  what the checker made (`compiler_image.bravo`, 387 lines), the same from both
  compilers for every right program there is to try (24,830 programs; 97 of 120 planted mistakes found, 21 not able to show before instructions are written). The
  mistake-planting ran on whichever Pi was free (`theos-plant-on-pi4`), and the whole
  suite on both.
- **Theos building itself: a program in several files** (30 December). `use "shapes"`
  is `src/parts/compiler_files.bravo`: a program's other files brought in between reading
  and checking, each once, their lines saying which file they're in. Held on 24,190
  made-up programs with files beside them (file names at every edge of what one may be,
  files that use each other, apps, more than sixty files) and on every Bravo file in the
  repository with the files beside it: what 263 of them declare is the same (217 could
  be compared standing alone). **The check stopped the compiler in Rust**: `use "ééé...z"`
  was cut in the middle of a letter to look for `.bravo`, which would have stopped
  Bravo's editor; mended there. 78 of 80 planted mistakes found.
- **Theos building itself: the compiler in Bravo made quicker** (30 December). Its
  front took 5.5 to 7.7 times the Rust's time; it takes 2.5 to 4.2 now (all the Bravo
  there is: its words in 208 ms where they took 607, its trees in 797 where 1,568,
  written out in 1,206 where 2,007), by changing what the Bravo makes. Counted first
  (`bravotest`'s counting build): machine code asked Rust 41 million times for the
  measure, 24 million of them to make a record or a list, at 147 thousand-millionths
  of a second each, where a call that changes a record costs 8. So words are rows of
  numbers now and not a record each, a key word is told by its bytes read as one number,
  a whole number's value is worked out by sums, a tree's node has no lists of notes
  unless it has notes, and every node with nothing in it shares one empty list: 9.6
  million asks. The checks found two slips on the way. What's left is the code maker's:
  `text_at` called straight, an empty list put where one is, records made by machine
  code ("The kernel in Bravo", 1).
- **Theos building itself: the checker begun, with what a program declares** (30
  December). The first of the checker's four pieces is `src/parts/compiler_check.bravo`:
  the sub-languages a file uses, records and choices and what they hold (none holding
  itself but through a list), what each function takes and gives, written types made
  sorts, `main`. The sub-languages' words are a file made from the Rust's list and held to
  it (`compiler_kits.bravo`). Held on 56,967 made-up programs of declarations (52,541
  with something wrong: every sentence the Rust's, in 29 different sentences) and on the
  declarations of the 217 Bravo files the Rust finds nothing wrong with by themselves;
  the same on the first run. 120 mistakes planted: 109 found; the other eleven can't show
  yet (a second file, sixty thousand records, sorts nothing tells apart until values are
  checked). Next: values.
- **Theos building itself: the compiler in Bravo writes the standard form** (30
  December). The formatter (`fmt.rs`, 533 lines) is `src/parts/compiler_form.bravo`:
  every one of the 294 Bravo files, 67,000 made-up programs, lines at the edge of a
  line's width and 4,000 damaged files are written out the same by both compilers, letter
  for letter, and were on the first run. 150 mistakes planted: 144 found (15 of them only
  once planted one by one against the whole check, three after what they showed was
  added); the rest change nothing a program read from text can show. 5.5 times the Rust's
  time (all the Bravo there is read and written out in 2 seconds). The compiler's front
  (words, tree, standard form: 2,246 lines of Rust) is in Bravo; the checker is next.
- **Theos building itself: the compiler in Bravo reads a program into its tree** (30
  December, last). The parser (`parse.rs`, 1,295 lines, and the tree, `ast.rs`) is
  `src/parts/compiler_tree.bravo`: one kind of record for every thing in the tree, since a
  record in Bravo holds itself only through a list. Held to the Rust by `bravotest
  compiler`, both trees listed a line a node and compared: all 293 Bravo files (434,757
  lines of listing) the same on the first run, and 4,000 of them damaged and 61,260
  made-up programs (every kind of statement, value, window thing and item, right and
  wrong, alone and in pairs, and every shape at every depth round the most allowed), with
  the same sentence about the same place where one can't be read. 200 mistakes planted:
  184 found at first; ten showed what the check didn't try and are found now; six are no
  mistakes. All the Bravo there is read
  into trees in 1.5 seconds, 7.7 times the Rust's. Next: the standard form, then the
  checker.
- **Theos building itself: the goal, and the compiler in Bravo begun** (30 December,
  late). Asked for by Theos's owner: a goal written, to be a system that sustains itself
  and builds itself, so that an AI can work on it at its best. It's at the top of this
  page, with six measures, and its road is "To do: Theos building itself": nine steps
  from the compiler in Bravo to all of Theos built on Theos into the same bytes, each
  with what's done when it's done and the check that shows it. The first piece of the
  first step is built: a program's words (`lex.rs`, 418 lines) are
  `src/parts/compiler_words.bravo`, held to the Rust by `bravotest compiler` on every
  Bravo file in the repository (292 files, 612,674 words, the same on the first run) and
  on 26,528 damaged and made-up texts, with the same sentence about the same place where
  one can't be read. 150 mistakes planted: 145 found, the other five no mistakes. It takes
  7.8 times the Rust's time (570 ms for all the Bravo there is). Next: the tree.
- **Music's gaps after it's opened, mended; system folders and TypeScript files left
  alone** (30 December, night; not tried on the laptop yet). All three from the laptop's
  log of build 1371. Looking into a song made 35 reads of its drive, a few hundred bytes
  at a time, and a USB stick's read costs five thousandths of a second: now its file is
  read in pieces of 64 KB, each once (`movie::Kept`), three reads a song, and the sound is
  topped up before the looking as well as after. With 398 songs on a stick held to 200
  reads a second (`./test.sh`'s new `slowdisk:`), the looking takes 4.4 seconds where it
  took 94, and a song played meanwhile never runs dry where it did. A drive with an
  operating system on it doesn't have its system's folders looked in for songs and
  videos (74 of the laptop's 110 "songs" were a Linux desktop's sounds, and four seconds
  of opening), nor `node_modules` and its like anywhere. `x.d.ts` and small `.ts` files
  aren't videos, and a larger one that isn't a stream is taken out of the list.
- **A picture of the screen with each mark, and what the first full log showed** (30
  December, later that evening). F12 then M now also keeps the screen as it was under the
  diagnostics, as `MARK01.PNG`, `MARK02.PNG`, ... beside the log on the stick (tried in
  the test machine as a Pi and, with a stick image, as a PC: the pictures read back are
  right). The laptop's log of build 1371, the first with times and play-by-play, said in
  three minutes: Music's four seconds to open are 1,341 folders of another drive walked
  for songs (173 ms for the stick and Theos storage), Videos' three the same; **the sound
  has gaps for the first twenty seconds after Music is opened**, while it looks into all
  110 songs (26 times dry on the first four songs played, never after: the looking holds
  up the topping-up; mended that night, above); and Videos lists five TypeScript `.d.ts`
  files as videos that can't be opened (mended too). Jumps were quick (sound again in 4 to 78
  ms, a film's picture in 72 to 187), and every song could be played.
- **A test's log that says how the test went** (30 December, evening; tried on the laptop
  that evening: above). The laptop's log of build 1370 showed everything played
  without complaint, and couldn't say more: clicks were pairs of numbers, no line had a
  time, nothing said a pause, a jump, a gap in the sound or how long a picture took. Now:
  the time before every line; what each click landed on (the app and the place in it, a
  window's buttons, the taskbar, the menu); Music and Videos say how long finding their
  files took and where, the kinds found, every file that can't be played and why, how long
  each took to open, to its first sound, to its picture after a jump, each pause and jump,
  the sound running dry, and how each song and film ended. Keys aren't logged. The log
  keeps itself on the stick (`LASTLOG.TXT`): every two minutes when there's something new
  and the keys are still, and after an app is closed, never while sound plays or is
  recorded; so a computer switched off by its button leaves one. F12 then M puts a mark in
  the log ("something looked wrong just now"). `tools/testlog.py` reads a log and gives
  the account of the test. Music took 7.5 seconds to open on the laptop, 2.8 the day
  before: its next log will say where that goes.
- **Films' files in Bravo: the MPEG streams, the last of them** (30 December; not tried
  on a real computer). Program streams (.mpg, .vob from DVDs) and transport streams (.ts,
  .m2ts) are read by the films' program (`mpeg.bravo`); `mpegps.rs`, `mpegts.rs` and
  `es.rs`, 832 lines of Rust, are gone. Nothing inside a film's or a song's file is read
  by Rust any more. Held to the Rust on 829 streams (45 written by FFmpeg, 784 byte by
  byte): 823 the same, read for read; on six the Rust stopped. 200 mistakes planted, 168
  found at first; the ten that showed something to mend are found now. Six streams
  played in Videos in the test machine as a Pi, three as a PC. What it costs is in the
  notes: a transport stream's picture is joined from pieces of 184 bytes at 2.8
  millionths of a second each, a thirteenth of a Pi 5's core for a Blu-ray's 40 megabits
  a second where the Rust took a thousandth; a word that joins part of one row onto
  another would bring it down. Left of the films' files in Rust: telling a film's kind
  by its first bytes (thirty lines), then the decoders.

- **Bravo's machine code: a number read out of bytes with how many not written out,
  called straight** (30 December; not tried on a real computer). `unsigned`,
  `unsigned_big`, `signed` and `signed_big` with the count in a name or a sum (or 3, 5, 6
  or 7) left the whole instruction to the interpreter. Machine code has the word's own
  Rust called straight now, by a new kind of instruction (the list, and two working
  places in a row for the place and how many). A read takes 22 thousand-millionths of a
  second where it took 119; a five-finger touchpad report 7.55 millionths where it took
  8.81, a PDF colour function's value from a table of samples 2,050 thousand-millionths
  where it took 2,700 or more. A new program holds it (`native_read_many`), with what it
  shows worked out apart; a mistake planted in the straight call shows at once. Programs
  made ready before are made ready again (the format's number is 18). And `bravotest
  media speed` passes over a file one way stops on (it ended at the first).

- **Songs' files in Bravo: every kind that's nothing but sound, and Ogg films** (30
  December; not tried on a real computer). The 1,509 lines of Rust that read sound files
  are 20: MP3 and MP2, AAC with a header on every frame, FLAC, Ogg (Vorbis, Opus or FLAC
  inside; and Ogg films, Theora pictures with such sound), WAV, AIFF, CAF and AMR are read
  by the films' program in Bravo (`song.bravo`, `flac.bravo`, `caf.bravo`, `ogg.bravo`:
  2,205 lines), which tells them apart by their first bytes too. Held to the Rust on
  3,809 files (255 written by FFmpeg, 3,554 byte by byte): 3,777 the same, read for read,
  219,711 packets; on the other 32 the Rust stopped (sums past what 64 bits hold, a read
  past the end) and the program reads the file or says what's wrong with it. 620
  mistakes planted, 554 found at first; the ten that showed something to mend are
  mended, one of them a hole in the check itself. A song the program stops on is called
  a damaged sound file, where it was called a damaged video. Every kind played in Music,
  and an Ogg film in Videos, in the test machine as a Pi and as a PC. A new tool,
  `tools/bravotest/plant.py`, plants mistakes in any part's Bravo. Left of the films'
  files in Rust: the MPEG streams (772 lines).

- **The taskbar and the Applications menu, drawn by their parts** (30 December; stage 4
  of the windows' move, the last). `dockui.bravo` and `menuui.bravo` say where everything
  in them is and every stroke; the desktop draws only the icons, the battery, the speaker
  and the microphone, and what's typed in the menu. 20,000 made-up taskbars and 20,000
  made-up menus, 1.4 million strokes, the same as the Rust; eleven of twelve planted
  mistakes found in each; nineteen pictures before and after the same to the pixel. The
  pictures found what the checks couldn't: the mark after what's typed in the menu, one
  dot out, mended before it was pushed.

- **Checks made again only for what changed; the suite on the other Pi** (30 December).
  `bravotest` remembers what each group of a part's checks read and what came of it, and
  says it again when nothing it went by has changed: 27 seconds for the whole suite with
  nothing changed, where it's 22 minutes; a part's own group alone when only that part
  changed. A change to the tool itself still makes everything again. And
  `theos-suite-on-pi4` runs the suite on the Raspberry Pi 4 from the Pi 5's working tree,
  so the two share the work.

- **An empty list made by Rust's maker, called straight** (29 December, last; the first
  of what the counting build says to do). A name set to `[]` where there's no list yet,
  the top of nearly every function that gives a list back, was the interpreter's: 400,004
  askings in the colour functions' timing, six at the top of every input report. Machine
  code calls Rust's maker straight now (`straight`, 13), for lists of whole numbers,
  numbers and truths. Of the two ways, the one asked for ("the direct call first"; the
  other, one empty list for everybody, would change how every value is counted). A
  gamepad's report 5.25 millionths of a second (5.65), a colour function's value 922 to
  2,605 thousand-millionths (998 to 2,790). The whole of `bravotest`; the language's 1,119
  checks and two parts' on a PC's machine code; `selftest`, 49, as a Pi and as a PC.

- **The profiler and the counting build on the second Pi, and two things they found** (29
  December, late night). `perf`, the emulator a PC's machine code is checked with off
  Theos (`qemu-x86_64`) and Rust's PC target are set up on the Pi 5, in the home folder,
  without the administrator's password. Under them: a word of `machine`'s asked of Rust
  spent a quarter of its time on a row of eight places made for the one or two things it
  was given; and the numbers read out of bytes with the count not written out, which the
  PDF's colour functions and the input devices ask for most, took the bytes out into a row
  of their own first. Neither does now: a word asked of Rust takes 78 thousand-millionths
  of a second (107; 128 that morning), a colour function's value from a table of samples
  2,790 (3,255), a five-finger touchpad report 9.1 millionths (9.85). What machine code
  asks of Rust most, part by part, is in docs/development.md, with the order it says to
  go on in.

- **Bravo's machine code quicker: numbers with a sign read out of bytes, and `machine`'s
  words reached by their place** (29 December, night; step (a) of "The machine code Bravo
  writes, made quicker"). `signed` and `signed_big` of 1, 2 or 4 bytes written out are the
  compiler's own code, as `unsigned` has been: eight million read in 0.033 s where they
  took 1.80 (4 thousand-millionths of a second each, from 220). A `machine` word that's
  still asked of Rust is reached by its place among the words, worked out as Theos is
  built, where it was found by its name every time: 107 thousand-millionths each, from
  128. What's left of that isn't the name: it's leaving machine code and the values
  handed over. The whole of `bravotest`, 1,482 checks; the Terminal's `selftest`, 48, as
  a Pi and as a PC.

- **One piece for what a window remembers and what its part was last asked** (29
  December, night; the other half of the windows' "one shared piece"). `strokes.rs` has
  `Asked` (a part asked again only when what it's asked for differs: five copies of that
  were the windows' own) and `Kept` (what a window remembers, kept as its part's record
  and taken back from what the part says). Settings' eleven fields and the PDF window's
  five, and the functions that put them into records and took them out, are gone. 24
  pictures of Settings, Files and the PDF app before and after: the same to the pixel.

- **Settings whole** (29 December, last; stage 2 of the windows' move). The three things
  its window's Rust still decided are its part's: a held screen let go of
  (`held_let_go`), the bar a long page is moved by (`scroll_bar`), and whether the page is
  drawn again by itself (`is_live`). `bravotest settings`: 749,640 answers on 60,000
  made-up pictures and 315,869 on 33,000 windows the same as the Rust; six planted
  mistakes found. In the test machine: the Settings walk, a long page's bar and wheel.

- **What's added to a PDF's page, said by the window's part** (29 December, late): which
  of the words, lines and highlights on a page a press is on, what the press begins with
  each tool, a highlight's colour, what a key types into words, a signature taken from
  its box and put on a page. With it the window's Rust makes no decision about the window
  any more: it draws the pages, keeps the file, and carries out what `pdfui.bravo` says.
  `bravotest pdfui`: 5,000 made-up pages, 250,000 presses, 40,000 keys the same as the
  Rust; eleven of twelve planted mistakes found. One fault mended: a press on other words
  while empty ones were being typed could go into the wrong thing. In the test machine:
  typed, drawn, highlighted, signed, chosen, deleted, undone.

- **The PDF window's strip of small pages moves** (29 December, night). It stood still:
  in a PDF of more pages than it has room for, the rest couldn't be seen or pressed. It
  follows the page the window's at, and the wheel moves it while the pointer's over it.
  The rule is the part's own (`pdfui.bravo`), stated in the check's reference and held to
  it: 5,000 made-up windows, 53,328 moves; five planted mistakes found (one only after
  the check learnt to try the strip's edges). In the test machine: eight pages, the strip
  wheeled, followed, pressed.

- **Where the PDF window's pages are, the wheel and the keys, said by its part** (29
  December, evening; the first piece written on the second Raspberry Pi). `pdfui.bravo`
  now says how big the pages are shown, where each lies and each small one, which page a
  press is on, where the window is among them after the wheel, a page gone to, Fit width,
  "+" and "-", and what each key comes to. The sums are the Rust's own to the bit (it
  worked in 32-bit numbers; the part rounds to them). `bravotest pdfui`: 5,000 made-up
  windows, 38,958 pages, 120,000 places, 38,299 moves and 100,000 keys the same as the
  Rust it replaced; seven planted mistakes found. One fault mended on the way: in a PDF
  with no pages, Page Up stopped the program. In the test machine: the PDF's walk, and
  nine pictures of the keys and a small page pressed (the wheel wasn't sent in that try;
  it was tried with the strip, above). The drags and what's typed moved later that night.

- **A current shim, and Secure Boot kept as simple as it can be** (29 December; asked after
  the laptop's try of build 1351). Decided: Secure Boot stays, for the one reason that a PC
  with it on starts nothing unsigned, and nothing more is built on it. The shim every stick
  begins with is Debian's 16.1 now, where it was Ubuntu's 15.8: it carries both of
  Microsoft's signatures (the older certificate ran out in June 2026), and it goes on with
  a warning where the 15.8 one stopped the ASUS Q524U ("Volume Full"). In the test machine
  with Secure Boot on: the same approval as before, once; no question at the next start;
  straight to Theos with Secure Boot off. What it costs: on firmware that hands shim stray
  words (the E6530's F12 menu may), two lines and two seconds before Theos starts.
  `tools/update-stick.sh` replaces a stick's shim and key manager with the loader, when
  told to. **On the stick since that morning**, as asked. Not tried on the ASUS yet.
- **The hot-plug watcher mended after the laptop's log** (29 December). The log of build
  1351: started by UEFI with the new loader; the HDMI monitor, plugged in from the start,
  lit once; the chip's interrupt proven on the chip itself (`irq: NVIDIA hot-plug
  interrupts by MSI on vector 0x92: proven`). But the watcher had begun listening while the
  chip was already being started for that monitor, and took an interrupt of the start's
  own making for a plug. It no longer listens while a start is under way or when a monitor
  is there from the beginning. A monitor plugged in *after* Theos has started is still
  untried on the laptop: until a log shows the interrupt alone to be enough for it, the
  sockets' pins are also read every five seconds (four registers, nothing written to the
  log), and the log says which of the two noticed.

- **Four more walks** (29 December, morning): Mail (a message brought on a stick made for
  the walk, found and opened), Discover (an article read; in the file of articles read
  afterwards), Pinch (a recipe written and saved; in the cook book's file) and Show me how
  (a guide opened). Nineteen walks in `tools/appwalk.sh`. Still without one: the games,
  the two studios, the Voice Recorder, the Camera, Backup, Printers.

- **What each press in the PDF window comes to, said by its part** (29 December,
  morning). The part that says where a press landed now says what it comes to: what the
  window says of itself afterwards (the tool, the ink, fitted or not, the signature's box
  and whether there's a signature), which button it was, and which of 23 things is left
  for the window to do, with a number and the words that go with it (the notices and
  messages are the part's). Whether there's anything to do at all is the part's too (the
  only page isn't deleted, the first not moved up). The window's Rust carries it out and
  loses its own names for the buttons; Ctrl+Z, Ctrl+= and Ctrl+- ask the part as the
  buttons do. `bravotest pdfui`: what 2,400,000 presses come to is the same as by the
  Rust before; 36 planted mistakes found; sixteen pictures of the screen the same before
  and after but for the clock.

- **The PDF window's frame drawn and pressed by a part the docs program carries** (29
  December, early morning). The first window's part that an app carries
  (`apps/docs/src/pdfui.bravo`): where the 26 buttons are, how tall their part of the
  window is, every stroke of the frame (buttons, the strip of small pages, the line of
  words, the signature's box) and what a press lands on. The pages, their small pictures
  and a signature being written stay the window's own drawing, each a stroke handed back
  to it. **The buttons go on to another line where the window is too narrow** (they ran
  off the edge: "Add PDF" and "Add photos" couldn't be reached at 1,024 wide). Where both
  rows fit, nothing has moved: six pictures of the screen the same before and after but
  for the clock. `bravotest pdfui`: 60,000 made-up windows, 5,933,689 strokes, 2,400,000
  presses the same as the Rust it replaced; 22 planted mistakes found. The Rust written
  by hand is no shorter yet (the frame's reasoning went out, the asking came in); the
  Settings and Files windows' two copies of the word-measurer and of the stroke's glue
  became one in `strokes.rs`, and the kernel and the docs program ask a window's part
  through the same `partrun.rs`. Not moved: what each button does, the pages' places, the
  wheel, the keys. Found on the way, and mended: in a whole walk through the apps the
  stick's step tried whatever PC kernel was last built, not the one about to be pushed
  (so twice that night it tried a Theos one push old).

- **A blank page of its own kind in the PDF app** (29 December, small hours; stage 5). A
  new PDF's blank page was a photo of one white dot, saved as that. It's a page of its own
  now in the part that writes PDFs (`save.bravo`: a Letter sheet with no picture, only
  what's added on top), in the thin Rust that hands the part its pages, and in the app.
  The saving check saves each of its 795 made-up PDFs once more with a blank sheet among
  the pages and opens it again; four planted mistakes caught. In the test machine: a new
  PDF, a page added, words written, saved, read by another program (two Letter pages, the
  first wholly white) and opened again by Theos at its next start. The rest of the PDF
  app's window hasn't moved: the next piece.

- **A walk through the apps** (29 December, small hours; stage 4). `tools/appwalk.sh` does one
  thing in each of fifteen apps on a library with something in every folder, and looks for
  what it left: in the log, in the library's image (the saved file read out of it), and for
  some at a second start (Photos' small pictures remembered, a setting kept, the Calculator
  as it was). A photo opened, a film and a song played, a book opened, a page, a sheet, a
  picture and a PDF each saved under a name, a folder made, an event and a note added, a
  setting changed, the Terminal's tests; and on the emulated PC the log saved to a stick
  that already holds one. All fifteen went as they should; with the save broken again the
  way it was before the 28th, the stick's walk fails with the laptop's own words. It found
  nothing wrong in Theos.

- **The Settings window drawn by its part, and one piece of Rust that draws for every such
  window** (29 December, small hours). **Stages 2 and 3 of the windows' move.** Every stroke
  of the Settings window is `drawn` in its part now (cards, buttons, switches, sliders, the
  screens of Display's picture, the sidebar, an open list, the background chooser), given
  as a list of strokes as the Files window's part gives its own; the chooser's presses and
  Esc are the part's too. The kernel's Rust has no idea of its own left of what's on a
  page: the window's Rust was 1,636 lines that afternoon and is 951, a third of it the
  gathering of what the computer knows. `src/strokes.rs` (50 lines) makes any part's strokes
  on the screen, and the Settings and Files windows both draw through it. The Rust that
  drew is the check's reference, on a canvas that only notes what's drawn: 3,986,746
  strokes on 33,000 made-up windows, each the same; eleven planted mistakes, ten caught
  (two only after the check was given window heights it had never tried), one that no
  made-up window can show. In the test machine nine pictures of Settings taken before and
  after are the same to the pixel but for the clock.

- **A press in Settings is the part's; a monitor plugged in later told by the chip's
  interrupt** (28 December, last thing). **Stage 1 of the windows' move**: what a press, a
  choice from a list and the wheel do in the Settings window is `pressed`, `chosen` and
  `wheeled` in the part, which is given what the window remembers and the settings and
  gives both back as they are afterwards, with what only Theos can do named for Theos to
  do (sixteen things: the clock, a test sound, Bluetooth, and so on). The Rust taken out
  (200 lines of `on_press` and `choose`) is the check's reference: 175,531 presses and
  turns of the wheel on 33,000 made-up windows, each leaving what the Rust left; ten
  planted mistakes caught, the last only at the full size. The window's Rust is 151 lines
  shorter. **From the laptop**: the HDMI monitor was missed as Theos started and stayed dark
  when plugged in again, until the diagnostics were asked for. Asked to look up hot-plug
  detection and use it in place of checking all the time: the chip's hot-plug interrupt
  (from nouveau and envytools), proven by a software interrupt before it's relied on, with
  a look every two seconds only where it can't be proven. Untried: nothing here has such a
  chip. **The key-signed boot loader is on the stick**, as asked. **The ASUS Q524U** had
  Secure Boot off, so shim stops there either way.

- **The windows into Bravo, a first piece: the dragging of Display's screens** (28
  December, late). The drag written in Rust that afternoon is the Settings part's now: a
  record of what's held, and functions that take it and give back the next one (where the
  screens are drawn, the side and lining-up one is left on, where it would rest). The Rust
  that was taken out is the check's reference: 60,000 made-up pictures, 598,576 answers the
  same; five planted mistakes caught, one of them only after the check was given the case
  it lacked. The window's Rust is 48 lines shorter. Seen in the two-screen test machine as
  that afternoon.

- **Secure Boot approved once for each PC** (28 December, night). The blue box came back on
  the laptop that morning because what a PC accepted was each boot loader's own
  fingerprint. Now the loader is signed with a key of Theos's own and the PC accepts that
  key's certificate, once ("Enroll key from disk", `THEOS-SECURE-BOOT.cer`): in the test
  machine with Secure Boot on, a changed loader signed with the same key starts with no
  question, one signed with another key is refused, and the fingerprint way still works.
  Shim requires a loader approved by key to take part in its checking, so the loader hands
  shim its own file before it takes the computer, and checks the kernel itself as before
  (71 lines of Rust more, in the loader). One fault on the way: shim's functions are called
  the way Unix programs call theirs, and called the firmware's way the PC stopped inside
  shim. **Not on any stick**: that is asked first. Not tried on a real PC.

- **The second screen's five copies and the chip's two orders of memory; the Terminal's
  tests listed and found** (28 December, evening). The laptop's fourth log of the day came
  with a film of the HDMI monitor, and the film settled it: the monitor shows a picture
  right only when it's written through the chip's second window mapped by the chip's big
  pages. The display engine reads the picture's memory in another order than the first
  window does (inside each 64 KiB the kibibytes change places, by a rule worked out from
  one line of the log and borne out by where the film has the picture's edge five times).
  My check had read every picture back through the first window, called the right way
  wrong and picked the other, three tries running; and what I'd reported as a clean test
  picture was the one the check itself had written back the right way. Theos now maps the
  picture by the big pages and writes the test picture the way the desktop writes; the
  trial with its seconds of noise, the comparison that never ran on the laptop and the
  two-megabyte sample saved with every log are gone (188 lines of the kernel's Rust
  fewer). Untried on the laptop. The same log has the save to the stick from a Theos
  started off the disk, and Display's screens dragged, as they should be. **The Terminal**:
  `tests` lists Theos's tests of itself in groups, `tests find words` looks for some, `test`
  runs all, a group, numbers or those with words in their names, and ends with a count;
  Bravo programs of one's own in a folder called Tests are listed and run too; `help` says
  so (asked for with the stick: `selftest` was never in `help`). The listing and finding is
  a Bravo program the Terminal carries, with a check beside it; the Terminal's Rust that
  hands it the names and runs what it picks is about 95 lines more.

- **The save to the stick that couldn't, the screens dragged into place, the recommended
  resolution, and the monitor's picture looked at from inside** (28 December, later
  afternoon). A Theos started from the
  computer's own disk couldn't save its log to a Theos stick that already held one ("This
  drive is read-only"): it took the old file away the exFAT way on a FAT partition. Wrong
  since the day it was written and never seen until it was tried on the laptop; mended, and
  a start from the stick now brings the disk's saved registers and picture over with its
  logs. **Settings > Display**: the two screens in the picture are dragged to where they
  stand (a pale shape shows where one will rest; let go, it takes the side it was left on
  and the nearest lining-up), and the rows of buttons for the side and the lining-up are
  gone: what's left is how the screens are used and which is the main one, as asked. **The
  recommended resolution is the one Theos starts in** when none is chosen: at once where
  Theos switches the card itself, from the next start where the boot loader has to (asked
  the same afternoon; untried on a real PC, and the E6530's firmware starts at it anyway).
  **The HDMI monitor**: its test picture was clean and the desktop on it wrong again, another
  way (five of everything across), and the log that would have said why was the one that
  couldn't be saved. Nothing is changed in how the picture is made; Theos now reads the
  monitor's memory back, both ways, and holds it against what the desktop sent, and the
  log says how they differ.

- **The second screen lit on the laptop, with rows of older pictures left in it; blank
  pages in the PDF app** (28 December, afternoon). The HDMI monitor on the Latitude E6530's
  NVIDIA chip was lit by Theos for the first time, 25 days after the work on it began: the
  head kept its whole timing at the first asking, the one difference being that the
  raster's four values now go to it in one command (a guess at why that matters is in the
  notes). The desktop was on it, right in the large and wrong in the small: rows that had
  changed since they were first written still showed older pictures. Either what's written
  through the chip's second window doesn't all arrive (Theos mapped the picture by 2,025
  small pages; nouveau would use a few dozen big ones), or the record of what changed
  missed rows where the first screen goes by the graphics chip's blitter. Theos now maps
  it by the big pages, tries both ways with a whole picture each time the monitor is lit
  and says what each loses, leaves its test picture up four seconds, saves what the
  picture's memory holds with the diagnostics (`NVFB.BIN`), and compares a mirrored screen
  whole eight times as often. The same log has Secure Boot on, the Terminal's `selftest`
  and Writer's "Save as PDF" as they should be on the laptop. And **the PDF app**: a new
  PDF begins with a blank page, and "Add page" adds more (asked for with the photo).

- **A try on the laptop: started by UEFI; Photos stopped, the menu's box to type in, and
  what the second screen's engine drops** (28 December, midday). The Latitude E6530 started
  Theos by UEFI for the first time and Theos was installed onto its disk from the stick.
  Two faults a person met there are mended. **Photos was stopped wherever it had thumbnails
  to make**, since 21 December: it decodes photos several at once, a photo to a core, and
  the decoder asks which way up a photo is, which since that day is one of Theos's parts in
  Bravo; an app's shared work wasn't allowed to ask one. Now it may ask the same functions
  the app's own turn may, and a PC's other cores have stacks as big as the first's for it.
  It went a week unnoticed because a library seen before has its thumbnails remembered:
  `tools/appcheck.sh` is new, which opens each of the first fifteen apps once on a fresh
  library in the test machine and reads the log for one that stopped. **A click on the
  menu's box to type in closed the menu**; it leaves it open now, and the box shows where
  typing goes from the first. **The second screen** (HDMI, on the laptop's NVIDIA chip) is
  still dark, but the log has for the first time what the head held when the mode change
  was refused: its pixel clock and its raster's size kept, where the sync and the blanking
  lie dropped, which Theos hadn't looked at before calling a head ready. It looks at them
  now, and goes on through the things it tries first (among them setting the head's pixel
  clock beforehand, which the dump says had never been set). What that does only the laptop
  can say. **The log is saved by itself when an app stops** (asked the same day: a crash
  log for testing): as `STOPPED.TXT`, at that moment, on the drive Theos started from and
  on a Theos stick too if that was the computer's own disk; the notice says so. Theos
  itself failing (the red screen) still leaves only what a photo of it shows. And **the
  blue box with Secure Boot on** is the PC asking once to accept the stick's boot loader
  ("Waiting for a try", above).

- **Scanned pages at the old speed again, and `abs` and a minus sign as sums** (28
  December, morning; in the test machines only): two things the night's counting and
  profiles had pointed at. A scanned page in a PDF (the fax packings scanners write) took
  three times as long to unpack as in the Rust it replaced, a quarter of it in one search
  that began at the row's beginning every time, as the Rust's does; `fax.bravo` now goes
  on from where it had got to (and from the beginning again only if a damaged page takes
  the row back): a page of 1728 by 2200 dots in 127 thousandths of a second where it took
  356 (the Rust: 117), and the two-dimension kind in 160 where it took 331 (the Rust:
  157). Every dot as the Rust unpacks it, on 81,000 unpackings of whole and damaged
  pictures. And `abs` of a number and a number with a minus sign before it are an
  instruction of the processor's each, where each was an expression handed to the
  interpreter: the spreadsheet's going over asks Rust a sixth less often for it, and is a
  hundredth or two quicker (64 thousandths of a second the first time, 31 after an edit).

- **Texts in Bravo's machine code: written out, compared, emptied and joined without the
  interpreter** (28 December, towards morning; in the test machines only): the lesson the
  night's counting chose. A text written out is one of the program's constants, read where
  it lies; something compared with one is an instruction of its own, and so are two texts
  compared and two lists or records compared for being the same; machine code asks Rust's
  own comparison straight for them, as it has `maths`'s words since the 27th; a working
  place that may hold anything is emptied by machine code; and `a & b` is an instruction
  too, which adds what's joined on where the first lies when it's onto a name's own value
  that nothing else holds (`out = out & more`: until now every join copied all that had
  been joined so far, and 40,000 of them took a second and a half; now two hundredths of
  one). Measured on the Pi 4: the spreadsheet's workbook worked out in 65 thousandths of a
  second where it took 94, and in 32 after an edit where it took 39; its machine code asks
  Rust 4 million times in the tool's run where it asked 19; the firmware's interpreter 2
  to 3% quicker, the songs' tags 5%; the rest as they were. The same lines from three new
  test programs with machine code as without, on ARM and as a PC's code, and as the tool
  built before the change gives. **Found on the way**: the ARM code maker moved an
  address on by no more than 4,095 bytes, so a program's 257th constant was read where
  its first lies; no program had so many until now, and the spreadsheet's own check
  caught it at once (`DEC2BIN(10)` said "N#N#"). Mended, with a test of 300 texts.

- **What a PDF's fonts say, in Bravo, with letters with accents put right; and a font cut
  down for a new PDF** (28 December, the small hours; in the test machine only): the rest
  of the PDF reader's fonts, as planned the night before. `fonts.bravo`, in the PDF
  program: the usual tables of letters, letters' names and the letter a name means, which
  of Theos's own fonts stands in, a font's widths, a two-byte font's own table of codes,
  where its program is, a drawn font's drawings (453 lines of Rust left where there were
  696: they read the font's program with Theos's own font reader and answer the page's
  drawing). And `ttf.bravo`, one of Theos's own parts, which the documents program asks as
  Theos does: a TrueType font cut down to the shapes a new PDF uses (150 lines of Rust
  became 20 that ask). **Letters with accents**, as decided on the 27th ("do it with the
  move"): a font given Windows' table and no names of its own drew its first shape for
  them ("CafA dAjA vu"); 58 letters now go by the names Adobe's list gives them, checked
  by itself against the names written out and against this computer's 33 PostScript fonts.
  Held to the Rust: 52,360 answers of the functions one at a time, 241 fonts of this
  computer's PDFs and 1,522 made up loaded both ways and asked what a page asks, the same
  to the bit; 5,576 cuttings of 4,056 fonts byte for byte, and 6,204 shapes drawn from what
  was cut as from the font itself. Of 185 mistakes planted, 179 are caught; the six others
  change nothing a font is asked for. Pages: 96 of 98 the same to the byte before and
  after, the other two the ones with accents; they take 0.8% longer. In the test machine:
  the accents read as they should in every font, and Writer's "Save as PDF" asks the new
  part and the PDF reader opens what it saved. Found in the Rust on the way: a name in a
  PDF's font that stopped the documents program ("uni" and half a letter), three sums that
  went round unseen, a font's head too short stopping the cutting; and in Bravo: a row
  gathered with `&` was copied whole every time (mended before morning: the entry above).

- **Every part against its Rust again, and what machine code asks Rust for** (28 December,
  after midnight): the first piece of the night's plan. Every timing line the tools have,
  taken with the tools as built the morning of the 27th and as they are after that day's
  three lessons to the makers of machine code: the PDF's colour functions take two fifths
  of the time (what the lessons were for), folders are listed a fifth quicker on FAT32 and
  a seventh on exFAT (memory taken half as often), 6% on NTFS, and nothing else moved. The
  table of every part against the Rust it replaced is in docs/development.md, with the
  parts moved since the 22nd. What a person would feel, in order: a big spreadsheet (39
  thousandths of a second after each edit for 599 formulas), scanned pages in a PDF (a
  quarter of a second more each), a big music library's first reading, a locked Windows
  drive read at half its speed. Then counted, with a build of the tools made for it
  (`--features counted`): the spreadsheet's machine code asks Rust 19 million times in the
  tool's run, nearly all of them to compare a letter with one written out, join two texts,
  make an empty text or empty a place, and 71% of its time goes there; the firmware's
  interpreter asks 650,000 times on the test laptop's tables, half of them to make a small
  record or an empty list; a scanned page's time is one loop of three instructions over a
  list of whole numbers. So the next lesson is texts (What I'd do next, 2).

- **Bravo's machine code made quicker, the second step: lists emptied where they are,
  `maths`'s words called straight, a pile's top taken off** (27 December, evening; in the
  test machine only): asked for that afternoon ("please continue work on the machine code as
  well"). First a figure put right: a Type 1 font's reading takes 10.5 thousandths of a
  second, not the 39 said that afternoon (the yardstick's first font had the program's own
  compiling in it). Then counted, not only timed: a letter's outline took memory 189 times
  where the Rust took it 40, most of it a pile made anew after every word. Three things
  taught to the compiler: a list set to `[]` is emptied where it is when nothing else holds
  it (and keeps its room); `maths`'s 24 words of numbers (`sin32`, `power32`,
  `rounded_down`, `divided` ...) are sums for which machine code calls Rust's own function
  straight, with the numbers as they are; `remove(change pile, n)` is machine code where `n`
  is the last item. Where things aren't as usual (a list held twice, an item from the
  middle) Rust is asked from where machine code is, not the interpreter gone back to.
  Measured on the Pi 4: a calculated colour function's value in 5.4 millionths of a second
  where it took 11.0, a letter's outline in 45 where it took 73.5 (memory taken 75 times,
  not 189), a table of samples 8.9 for 10.6, an exponential function 2.4 for 2.8, a font
  read 9.4 thousandths for 10.5. The same bits throughout: 35,591 colour answers and 59,160
  letters as the Rust gave them, three test programs the same with machine code and without,
  on ARM and as a PC's code, and `maths`'s answers as Python has them. Found by the way, and
  said: finding a part's function by halves among its names gained nothing that could be
  measured.

- **Bravo's machine code made quicker: where the time goes, and rounding to 32 bits as a
  sum** (27 December, towards evening): the first step of the work asked for that day.
  Measured first: of a colour function's time and a Type 1 font's, 9% is in Bravo's own
  machine code, over 80% in the Rust it calls (words asked by name, values counted and
  let go, functions called, memory). Then `single`, the word the PDF's sums round with,
  made an operation that machine code does in two of the processor's instructions: a
  colour function's value takes half the time or three quarters (2.9, 10.4 and 10.7
  millionths of a second where it took 5.5, 20.9 and 13.6), a letter's outline under half
  (68 where it took 152); the same bits throughout, with machine code and without, on ARM
  and as a PC's code.

- **PDF Type 1 fonts in Bravo** (27 December, late afternoon; drawn in the test machine
  only): the fonts of PostScript, which papers made with LaTeX carry. `type1.bravo`, in the
  PDF program (727 lines, where there were 433 of Rust; 112 lines of Rust are left, which
  keep a font as the program made it): the font unscrambled, its letters' names and programs
  found, a letter's program run for its outline and its width. Held to the Rust bit for bit:
  whether a file is a font, each letter by name and by code, every letter's width and
  outline, on this computer's 72 Type 1 fonts (some 58,000 letters), 600 made-up fonts a
  run, 41 at the words' edges and seven by hand; of 74 mistakes planted, all are caught.
  Pages come out the same pictures, byte for byte. One place the Rust stopped: a letter
  built of itself ran it out of stack (a PDF could have stopped the PDF app so); the Bravo
  follows such letters four deep. The price: a whole font is read in 10.5 thousandths of a
  second where the Rust took 1.9 (given as 39 until that evening, when the yardstick was
  found to have the program's own compiling in it; a paper's first pages 38, 25 and 26 where
  they took 18, 14 and 16; later pages a tenth more), a letter's outline in 152 millionths
  where it took 9, kept after the first time. Found on the way, in the Rust that's next to
  move (`fonts.rs`): where a PDF gives a Type 1 font Windows' table of codes and no names,
  letters with accents are drawn as the font's first letter (before this change as after);
  put right when that file moves (it was, the night after: above).

- **Listening with a network that has heard more kinds of speech: Moonshine, in Bravo** (27
  December, afternoon; not tried with a real microphone): asked for that morning ("a
  different network that has heard more kinds of speech, but stick with the open-source
  options to not mess up the licence"). Moonshine, by Useful Sensors, under the MIT licence,
  taught on some two hundred thousand hours of speech of many kinds: it takes a saying in
  whole and writes it, capitals and marks and all. In Bravo (`listen_writer.bravo`, 534
  lines) on twelve new sums of the maths core, attention among them; it writes letter for
  letter what the same network writes worked out plainly in numpy (40 of 40 recordings).
  Two sizes: tiny (54 MB) and base (123 MB). Words wrong in a hundred (the first network,
  tiny, base): books read aloud 4.2, 5.0, 4.0; five speakers reading a hundred sentences
  each, four of them with accents, 7.1, 6.0, 4.1 (an Indian man 15.3, 10.7, 7.3); thirty
  kitchen phrases in a computer's voice 27, 16, 10. On a Pi 4 a second of speech takes the
  first network 0.06 s, tiny 0.20 s, base 0.41 s. Where Theos has both sizes it tries the
  computer once (three tenths of a second's sums on the Pi) and listens with the bigger
  where that's quick enough and there's the memory; the images carry both sizes since that
  evening. Given a knock or a tune this kind of network writes words all the same ("You",
  "Thank you for watching."), so the first network is kept and asked first whether anything
  was said: nothing typed for nine made-up sounds, no sentence dropped of 540. What's typed
  is what it wrote; a mark said by name still works. New Rust: the maths core's sums
  (`nn.rs`, 419 lines more) and the kernel's side (`listen.rs`, 174 more: several files, the
  trial).

- **AVI films read in Bravo** (27 December, last; played in the test machine only): the
  third kind of film file in the films' program (`avi.bravo`, with what `film.bravo` gained
  620 lines, where there were 331 of Rust): its streams from the file's head, its chunks by
  OpenDML's index, by the old idx1 counted either way, or by walking them where there's no
  index, each picture's and sound's time, and going to a time. What a film's pictures are by
  their Windows header moved with it, for AVI and for an MKV made from one, so nothing of
  the AVI reader is Rust now. Held to the Rust on 487 files (36 as FFmpeg packs them, 451
  written chunk by chunk: every index, every header, sizes that lie, files cut short):
  88,639 packets, every one's time and bytes, and every read of the file; the first 466 were
  the same on the first run. Of a hundred mistakes planted, 95 are caught and the other five
  can't matter or fall where the Rust itself stopped. The Rust stopped on 9 of the files (a
  Windows header of 20 to 39 bytes; sums past 64 bits); the Bravo reads those.
- **PDF colour functions in Bravo** (27 December, later; drawn in the test machine only):
  the functions a PDF works a tint's colour and a gradient's colours out with (a table of
  samples, an exponential, several stitched, a small program in PostScript's words) were 333
  lines of Rust and are 809 of Bravo in the PDF reader's program; the Rust left keeps a
  function as the program made it (28 lines). They give the very bits the Rust gave, in
  numbers of 32 bits: 48,004 made-up functions of every kind and the 5 in the PDFs here,
  half a million answers, and the ten pages those PDFs have draw the same byte for byte. Of
  30 mistakes planted one at a time the check catches all 30 (27 before forty programs were
  written to go at the edges it had missed). The Rust stopped the program on 11 in a hundred
  of the made-up functions (limits the wrong way round; the smallest whole number divided by
  minus one) and misread samples of 12, 24 and 32 bits: the Bravo stops on none and reads
  those as the standard says. It's 30 to 45 times slower a value (6 to 22 millionths of a
  second), nearly all of it the half a millionth each of Bravo's own words costs to reach
  from machine code (Speed, 8). New Rust: seven small words (six 32-bit maths functions and
  `single`), some twenty lines.
- **Dictation: what's said is typed; a small network that listens, in Bravo on the maths
  core's sums** (27 December; not tried with a real microphone): asked for on 26 and 27
  December ("speech to text in the most efficient but accurate method, possibly using a
  small model or net"). A microphone on the taskbar: click it, and what's said is typed
  where the keys go, in any app; Pinch's search line has one of its own, and finds a recipe
  from a name heard only roughly. The listening is a network of 9.8 million numbers
  (NVIDIA's Citrinet-256, taught on books read aloud; CC BY 4.0) in a 19.5 MB file that
  Theos runs itself, offline, on the processor's cores. On 200 recordings it was never
  taught on (25 minutes), 160 of 3,993 words came out wrong, 4 in a hundred, word for word
  what the same network gives rendered plainly in numpy; 8 in a hundred for sayings under
  three seconds; and 8 for a computer's voice reading 40 test sentences. On a Pi 4 it takes
  0.09 s for a second of speech; in Theos's ARM kernel in the test machine, 4.2 s of sound
  is heard in 0.37 s. Which sums run on which numbers is Bravo (two parts, 656 lines: the
  network, and the ear that makes sayings of the microphone's sound and marks of "full stop"
  and "new line"); the sums themselves are the maths core's, Rust, because Bravo works a
  number at a time (259 lines, and fourteen words to reach them by, `use nets`); the
  kernel's own side is 520 lines of Rust (the file, the microphone, another core, the keys).
  Found on the way: Theos's ARM kernel read every four numbers a byte at a time in such
  loops, five times slower than need be; put right for these sums, and noted for the rest
  (Speed, 7). What it's poor at, plainly: names and food words, short sayings, and marks
  said by name ("comma" most of all); and everything here was measured on recordings.
- **Pinch, a cook book ("A pinch of me"), written in Bravo; and the words on a PDF's pages**
  (26 December, night; not tried on a real computer): asked for that day. The book from A to
  Z with pictures, a search that forgives a slip of the fingers, the food types, and what
  goes well with what; a recipe's page (ingredients to tick, steps, its films, sounds and
  documents, which open in their apps, Read aloud); a wizard of six pages for a new recipe;
  and Import, which takes a recipe from a web page kept as a PDF, shows every line with what
  it took it for, and lets a press or a drag put that right. 5,499 lines of Bravo and about
  250 of Rust (four words a Bravo app lacked: the files of a kind, a file opened in its app,
  a PDF's words, a photo filling a box). The PDF reader's program can now say what's written
  on a page: of the 33,759 words `pdftotext` reads off the 27 PDFs here it has 33,718, the
  rest being 4 in one document and 37 that `pdftotext` runs together on a page whose letters
  are placed one by one. On 8 real recipe pages, held to what each says of its own recipe:
  the name right on all 8, 85 of 88 ingredients and 51 of 58 steps found. Its icon is a
  mixing bowl with a whisk and a cup, by its handle, pouring in, and the app wears the same
  bowl, the icon's colour, a colour for each food type and wavy lines (asked for that
  night). Not there: finding a recipe by saying it (Theos doesn't listen yet), a photo taken
  out of the PDF, PDFs straight from a stick, printing.
- **MKV and WebM films read in Bravo** (26 December, evening; not tried on a real
  computer): the second kind of file in the films' program (595 lines of Rust gone,
  1,125 of Bravo), with nothing changed in the Rust that asks. Held to the Rust on 495
  films (the first 138, from FFmpeg and mkvmerge, were the same on the first run), with
  every film of both kinds damaged once (1,483), and 150 mistakes planted, 135 caught
  and 15 that change nothing. Two differences were found by files written to look for
  them (a film that says it lasts exactly 2 to the 63rd thousandths of a second; a place
  past the top of a whole number that the Rust asked the file for) and put right. A
  packet costs 26 to 83 millionths of a second where it cost 1 to 3: not felt at a
  film's hundred a second. Found on the way, the same before: a film that doesn't say
  how long it lasts shows black in Videos (the player's; on the list).
- **Films' and songs' files read in Bravo: MP4 and MOV first** (26 December; not tried
  on a real computer): what's inside a film's file, as far as its packets, is to be one
  program in Bravo with one piece of Rust that asks it; that's built, with MP4, MOV, M4A
  and 3GP in it (584 lines of Rust's readers gone, 1,361 of Bravo). The kernel and the
  Videos and Music program each carry it. Held to the Rust on 986 films, 9.4 million
  packets, read for read; 987 damaged ones; 300 mistakes planted, 265 caught and 34 that
  change nothing. A packet costs 6 millionths of a second where it cost 0.3 (not felt
  for a film; a quarter of a Pi's core for a camera's unpacked sound, which is a sample
  a packet: said in the notes). A camera's film opens at once where it took hundreds of
  megabytes, and a damaged index is called damaged where it stopped the app. Left: MKV,
  the sound files, AVI, the MPEG streams.
- **A list of bytes kept in a register round a loop; numbers read out of bytes in one
  instruction** (26 December; not tried on a real computer): the compiler's item drawing
  a PDF's pages waited for. Machine code found a list again for every byte it read
  (eleven instructions); where the list is held is kept in a register now (six), adding
  to it and changing it use that too, and `unsigned` of 1, 2, 4 or 8 bytes is the
  processor's own load (four bytes: 29 instructions with the call around it, where going
  through Rust took 1,408). On a Pi 4 a byte summed takes 20 instructions where it took
  25, a picture's row put back 48 a byte where it took 65. Every page of the test PDFs
  drawn takes 1.27 times what the Rust took where it was 1.40, the slowest page 3.9
  seconds where it was 4.6. Not all I'd said it would win back: what's left is in "What
  I'd do next", 4. Found on the way: a counting loop's step had a register it never
  read, and a PC's code maker couldn't read memory through one of its registers (nothing
  had asked it to).
- **The Files window drawn by a part** (25 December, late; not tried on a real computer):
  what the window draws and what a press on it lands on are a part's: 650 of the window's
  2,147 lines of Rust. The part lists strokes and the Rust makes them on the screen. Held
  to the old drawing stroke for stroke (it's kept, drawing onto a canvas that writes each
  call down): 4,000 made-up windows, 270,000 strokes and 249,000 presses, the same on
  the first run; 600 mistakes planted, 589 caught, one turned down by the checker and ten
  that change nothing; and both kernels' pictures the same through a run of presses.
- **A page's streams unpacked in Bravo** (25 December, night; not tried on a real computer):
  drawing a page no longer has unpackers of its own in Rust (241 lines gone); it asks the
  PDF reader's program, which had them already. 587 pages drawn before and after, every
  picture the same byte for byte. Measured: pages take 1.40 times as long to draw, 1.11
  times leaving out one 150 MB picture. Two things the measuring found are put right (a
  picture written as letters took twice as long as it should; the predictor's loop read
  what it didn't need); what's left is the compiler's first item.
- **Fax pictures in Bravo, the first of PDF drawing** (25 December, evening; not tried on a
  real computer): the black-and-white pictures scanned PDFs are made of are unpacked by the
  PDF reader's own program now. Held to the Rust on 81,000 unpackings of pictures packed
  all three ways, whole and damaged; 200 mistakes planted, 197 caught and the rest change
  nothing; libtiff's own faxes drawn the same byte for byte. A scanned page's picture takes
  about a third of a second to unpack (0.29 to 0.37 s where the Rust took 0.12 to 0.25).
- **The Settings window's pages in Bravo** (25 December, afternoon; not tried on a real
  computer): what's on each of its eleven pages, where, and what a press on it asks for is
  laid out by a part now: 1,180 of the window's 2,124 lines of Rust. What's left gathers
  what the kernel knows for the part, draws what it lists and carries out a press. It is
  **not an app of its own yet**, which the to-do list had said: that waits for permissions.
  Held to the Rust on 33,000 made-up windows (2.3 million things on their pages); of 720
  mistakes planted at places picked by chance 706 are caught, and the other 14 change
  nothing; both kernels' pictures of every page are the same dot for dot. A picture of the
  window takes 12 ms where it took 10 (in the test machine), after two things that made it
  slower were found and put right.
- **BitLocker's unlocking and audio CDs in Bravo** (25 December; not tried on a real
  computer): the last two readers of drives that were Rust, 884 lines of it gone and 283 there
  now. **Every file system Theos knows is Bravo's.** BitLocker held to the Rust on 900 made-up
  volumes and the 21 that Windows 7 to 11 made for cryptsetup's tests, opened every way each
  can be and read whole (the Rust's bytes, and the sums Windows' own reading gives); audio
  CDs on 2,500 CD-Texts and 20,118 readings. 98 mistakes planted: 93 caught once the made-up
  volumes and discs were widened, the other five change nothing. Slower, and said plainly:
  opening a volume takes 2.5 s where it took 1.7, and reading one is half as quick (a fifth
  with Windows 7's diffuser).
- **What needn't be asked of Rust** (24 December, last): the input devices' part spent 85% of
  its time asking Rust small things, three quarters of them for a list or a number written at
  the top of its own file. Machine code reads those where they lie now, and works sums out
  wherever they stand. A mouse's report takes 7.3 millionths of a second, not 13.6; a
  keyboard's with a bit for each key 21, not 79; PDFs open a quarter to a third quicker, and
  folders on FAT and Windows' drives list a tenth quicker.
- **The parts' machine code, in less than half the space** (24 December, late): 19.0 MB of
  what a PC starts from down to 8.6, and nothing slower: what every function does at every
  turn is written once, not 27,000 times. And a PC's machine code goes through the same
  checks here now, played by an emulator, which it never could before.
- **PDF files in Bravo: the way round one, its locks, and saving** (24 December, night; not
  tried on a real computer): 1,310 lines of Rust gone, 373 there now, and the first program
  in Bravo that an app carries ready made, not the kernel. Held to the Rust on 422 files,
  5,430 damaged ones and 795 saved ones, every byte, and by 146 planted mistakes. **PDFs made
  with LaTeX had most of their letters missing**, in Theos's drawing of their fonts; found by
  looking at one, and put right. Drawing a page is Rust still.
- **Keyboards, mice, touchpads and controllers in Bravo** (24 December, evening; not tried on
  real ones): what every input device says, made into what Theos does, by one part: 1,248
  lines of Rust gone, 185 there now. Held to the Rust on 1,500 kinds of device and 240,000
  reports, smoothing and gestures too, and 118 planted mistakes. On most USB keyboards
  "louder" worked once and then no more until another media key was pressed; put right.
- **FAT and exFAT in Bravo from end to end** (24 December, afternoon; not tried on a real
  computer): sticks, cards, and Theos's own storage, where a person's files are: 1,684
  lines of Rust gone and 222 there now. **Every file system Theos knows is Bravo's now**,
  but for BitLocker's unlocking and audio CDs. Held to the Rust on 240 volumes of every shape
  and on ones up to 3 TB, 1.2 million changes to the drives in the same order, clean by
  Linux's own checkers; 103 mistakes planted, and everything the Rust itself had wrong put
  right (a full drive lost a little space with each file that didn't fit). On the way: an
  update of Theos could have been refused, and any app that keeps time was closed after a
  hibernation; both put right.
- **Linux's drives in Bravo from end to end** (24 December, morning; not tried on a real
  drive): ext2, ext3 and ext4 read and added to by a part, `linux.bravo`, 1,262 lines of
  Rust gone and 179 there now, which the next file systems use too: the first time a part
  writes to a drive itself. Held to the Rust on 39 volumes, every byte the same after every
  step and 2.6 million sectors written in the same order, in little more than half as many
  commands to the drive.
- **Reading aloud's words in Bravo** (24 December, night): what a text's sentences are and
  how each word, number, sum of money, time and abbreviation is said, 1,790 lines of Rust,
  99 there now; the rules and the irregular words are lists in files of their own. Over
  30,000 sentences and the whole pronouncing dictionary said as before, sound for sound.
- **Whole file systems in Bravo** (24 December; not tried on a real disc or Mac's drive):
  CDs, DVDs and Blu-ray data discs, the Mac's and Windows' drives, and partition tables
  with every change Theos makes to one: 2,458 lines of Rust gone, 550 there now, and one word
  (`read_drive`) that lets the next file system go the same way. Held to the Rust on 36
  volumes, thousands of made-up things and planted mistakes; 4,273 files read alike by the
  kernel. It also reads write-once discs that had been changed, which the Rust never did.
  And about 500 lines nobody used are gone.
- **The E6530 won't start by UEFI** (23 December, night, last; not tried on it again yet):
  a black screen, with nothing to say why. Its logs add up to show it never has started
  that way. Five things the boot loader did that old firmware is known or likely to choke
  on are put right, each shown to stop the old loader and not the new one in the test
  machine, by a pretend old firmware (`tools/oldfirmware`). Which of them that laptop has
  isn't known, so the loader now also says where it is: a line on the screen, then squares
  in its corner, and on a stick that's being tried a record in `boot/loader.txt`. (With
  Secure Boot on, the blue box "Verification failed" is meant to come once after a new
  loader.) And the pointer's pause every four seconds, which the first fix had only cut to
  30 ms, is now at most 3 or 4.

- **The Clock's timer and stopwatch go on without it** (23 December, night; not tried on
  a real computer): with the Clock closed, and with Theos off. Opened again, both are
  where they'd be had it never been closed, with the laps and the tab; and Theos rings
  the timer itself, after a restart or a power cut as well (one that ended over a minute
  ago with Theos off is said, not rung). Both are kept in `Clock.txt` beside the alarms,
  by the clock on the wall and by how long Theos has been running, read there by the
  same Bravo for the Clock and the kernel.
- **The E6530's log of 23 December** (that night): the first try on a real computer since
  the 19th. The new version reached the desktop and said it was good; the Calculator came
  back as it was; the firmware's own code runs in Bravo there as it did in Rust; a PC's
  own code for a shader is right on a real PC and takes 1 to 1.5 times the Rust shader's
  time. It also showed two things to put right, and they are, neither tried there yet:
  **the pointer stood still for 90 ms every four seconds** (Theos asking sockets that
  lead nowhere for a monitor: one at a time now; its next try showed 30 ms of it left, see
  above), and **the beach drew
  7 pictures a second** in a full window (it, the pool, the pond and the ink are drawn at
  half the size and enlarged where even plain pictures take long: 3 times as quick on a
  Raspberry Pi 4). And one that isn't: the laptop starts its stick by BIOS, where going
  back to the version before doesn't work yet. HDMI on its NVIDIA chip was refused again.
- **A PC's processor's own code for a shader** (23 December, evening; tried on the emulated PC, not
  on a real one): the second code maker written in Bravo, `src/g3d/makers/x64.bravo`,
  for the processors Theos mostly runs on. In the Terminal's `selftest` on the emulated
  PC its code gives the lit shader's pictures and ninety made-up shaders the same bits
  as the instructions worked out. A real PC
  tried it that night (above). The check found a fault that was there before: a spot on a
  picture that's infinitely far off, or isn't a number, could stop the app that looked
  there (any shader could come to hand one over); such a spot now has nothing at it.
- **The processor's own code for a shader, made by a code maker written in Bravo** (23
  December, late afternoon; ARM processors; not tried on a real computer): a Bravo program,
  `src/g3d/makers/arm64.bravo`, is handed a shader's instructions and gives back machine
  code that works out four dots at a time. The 3D core runs it in place of working the
  instructions out, with the same bits: 36 pictures of the lit shader, and 3,000 made-up
  shaders on numbers of every sort. With it the lit shader written in Bravo is quicker
  than the one written in Rust where triangles are big (0.79 and 0.90 times its time)
  and a third slower on a finely made ball (1.35 and 1.28 times; it was 3.3 and 2.4).
  Inside Theos an app can have such code put where it runs, and the Terminal's
  `selftest` draws with it. The PC's processor has no code maker yet, and nothing of
  Theos draws with a Bravo shader yet.
- **Shaders written in Bravo, drawn by the processor** (23 December, afternoon): the first
  stage of the part every maker's graphics driver needs. A shader is an ordinary Bravo
  program with two functions, `corner` and `colour`, made into a short row of plain sums
  on numbers: the one form any chip can be made code for, and the form the processor now
  works out. The 3D core's lit shader, written in Bravo, gives the picture the Rust one
  gives bit for bit (36 pictures, 662,684 dots), in the tool and inside Theos on both
  kinds of computer (the Terminal's `selftest`). It isn't quick enough yet to take the Rust
  shaders' place: 1.4 to 1.6 times their time where triangles are big, 2.4 to 3.2 times
  on a finely made ball, where most of the time goes on telling instructions apart.
  Nothing of Theos draws with one yet, and no chip's driver takes the form yet.
- **A Bravo app is as it was when it's opened again** (23 December, early afternoon; not tried on a
  real computer): an app says what its state is, so Theos keeps it, two seconds after
  each thing done in it and when its window is closed, and puts it back when the app is
  opened: after closing, after the app going wrong, after a power cut. Nothing has to be
  saved for that; Save is for giving something a name and a place. `fresh` before a
  thing of the state says it starts as written every time. What's kept is words in the
  program's folder (`As it was.txt`), read back by the names and kinds the program has
  now, so a program can change and its app still opens; and it can't leave an app unable
  to open: one that stops, or never finishes, before anything is done in it has what it
  remembered set aside (into the Recycle bin, saying why) and starts as written the next
  time. Any app a person writes has this without a line added. Of Theos's own six in
  Bravo the Calculator has it (and since, its own way, the Clock); the others hold what
  they read from files in the same state and wait to have that parted (Bravo, 3). Tried in the test machine: closed
  and opened, power cuts, a file mended by hand, and states an app can't open with.
- **What a long turn went on** (23 December, later): the measure of how it feels names what
  Theos was doing whenever it didn't look at the keys or the pointer for more than a
  tenth of a second ("301 ms of it on sending the picture"), in the log as it happens.
  Looked for with it on a Pi 4's processor: nothing long at start, opening sixteen apps,
  or in the Applications menu. Three apparent stalls of 6 to 18 seconds were all the test
  machine (QEMU writing pictures and the log to a busy SD card while Theos waited): both
  go to memory now, and yesterday's "241 ms" for the menu is put right to 65 to 77. An
  app's opening is timed at its true first picture (0.10 to 0.17 s).
- **An update that can't break the computer** (23 December; not tried on a real computer):
  until now a new kernel that couldn't start left a stick or a disk that couldn't either.
  Now the kernel an update replaces is kept beside the new one (`boot/lastgood`), the boot
  loader counts the new one's starts, and Theos says when it has reached the desktop. A
  new one that doesn't get there is followed, at the next start and by itself, by the one
  before, with a notice; it gets one more try, then the one before stays. A missing,
  cut-short or damaged file is passed over the same way, and Down or Space held as Theos
  starts gives the choice by hand. Tried in the test machine on both kinds of processor:
  a good update, one that stops before the desktop over five starts, a damaged file, the
  key, the loader as it was, and Theos's own update on four disks. A stick or disk with
  none of this starts exactly as before.
- **A screen that stands on its side: the Steam Deck's first stage** (23 December; not tried
  on a Deck): a computer that says it's a Steam Deck gets its desktop the right way up,
  1280 by 800, from the start-up bar to the screen Theos shows if it has to stop; drawn
  as on any screen and turned only as it's sent. Its firmware's way of naming the size
  the wrong way round is taken as it is. Touches are turned back to the pixel, a pointer
  that says where it is and fingers alike. Checked by pictures: the same things done on a
  plain desktop and on a turned panel, turned all three ways, the same pixel for pixel
  but for the clock's minute. Sending a turned picture costs about a quarter more per
  pixel on a Pi 4's processor. Boot option `turn=` for any other such computer. **Found
  on the way**: the first tap on the taskbar after each start did nothing on any touch
  screen (the taskbar made room for its keyboard button under that very tap), put right;
  and the test machine could stand still for seconds while QEMU wrote a screenshot to the
  SD card, which the new measure of how it feels caught as "6.6 s without looking": the
  pictures go to memory now, and the script says when one took long.
- **How it feels, measured** (23 December): Theos times itself as it's used, since nobody
  had: what a picture takes to draw and send, how long the keys and the pointer wait for
  the screen, the longest it didn't look, an app's opening, a search. Said in the log
  each minute, in Settings > This PC ("How it feels"), and as the fifteenth step of "Check
  this computer". On this Pi 4's own processor: a picture usually 7 ms, with the
  Applications menu's frosted glass open 27 ms and 241 at worst; a game's first picture
  212 ms after it's opened. And the kernel was tried without its overflow checks (22
  December, late): a tenth quicker in the voice and a blur, slower in what runs Bravo, so
  they stay.
- **The processor's own instructions as words of `machine`** (22 December, night; asked
  for after a question about 16-, 32- and 64-bit instructions): `count_ones`, `first_one`
  and `last_one` are one to four of the processor's instructions each on both kinds of
  processor (a PC from before about 2008 has none for counting bits, and there the
  interpreter's code counts); `crc32c_over`, `crc32_over` and `crc16_over` sum a stretch
  of bytes, CRC-32C by the processor's own instruction where it has one and has agreed
  with the tables (0.20 ns a byte on a Pi 4, where the tables take 2.64 and the ext
  part's loop in Bravo took 16.5); a PC divides by its 32-bit instruction when both
  numbers fit. The ext writer's checksums and bitmap searches use them: 4 to 7% quicker
  onto a volume with checksums, no more, because checksums were a twentieth of its time
  (I'd said more before measuring) and because asking any word that Rust works out
  costs about 390 ns, which is what to shorten next. Held by programs that work each
  out the plain way too (6,264 numbers, 486 checksums of 162 stretches, 80,935 searches of made-up
  bitmaps, 121 divisions also worked out apart from Bravo), by the mathematics tool, by
  the ext writer's check of every byte, and on the PC test machine with a processor
  that has the instructions and one that hasn't.
- **Simpler for a home computer** (22 December; asked, and chosen from what the code
  showed): Theos never ran virtual machines, so there was none of that to take out. Three
  things a family's computer doesn't need went: keeping devices to Theos's memory (Intel
  VT-d: its file, its trial at every start, its line in the settings and in Settings, its
  step of the checkup, which has fourteen now), writing to Mac drives (they're read as
  before, and say "Theos only reads Mac (HFS+) drives"), and starting on 32-bit UEFI (one
  loader build fewer at every test and push; its code stays, being the old BIOS's loader's
  too). The kernel's Rust is 2,008 lines shorter. Kept, each asked about: page table
  isolation, the apps as separate programs, old PCs, RAID volumes, BitLocker. None of it
  makes Theos quicker to use, and that was said: what's gained is less to keep right and
  to rewrite in Bravo. Checked on both kernels: a Mac drive read end to end (1,515 files),
  a Mac drive attached to be written left byte for byte as it was while a Linux drive
  beside it took the copies, a PC that lists VT-d started and checked, settings with the
  old line read and written back without it.
- **Machine code: which places are read again, said exactly** (22 December, evening): an
  instruction that changes a list in place, or shows or asks something, was taken to read
  every place of its function's frame, so loops in the same function wrote working values
  to memory each round that nothing read (382 such instructions in the ACPI part, 216 in
  the formulas). They now say what they read. A loop in a program written the ordinary
  way, in the function that shows what it found, is 1.2 to 1.9 times as quick (a
  checksum over bytes: 65 of the processor's instructions a byte, now 41); the kernel's
  parts are no quicker for it, their time being elsewhere. The watching build of the
  tests now spoils every place said not to be read again, and found one that was: how a
  `for each change` loop stands, read when a failure cuts the loop short (older than
  today, and harmless as machine code stood; now said).
- **ext2/3/4's writing in Bravo** (22 December, last; the hardest file-system piece that
  was still Rust): what Theos writes to a Linux volume when it adds a file or a folder is
  worked out by a kernel part, `extwrite.bravo` (87 functions: the superblock's counts,
  marks and checksum; the groups' descriptors; the bitmaps searched and marked, and a
  never-used group's made as Linux makes it; a new inode with its extents or block maps; a
  folder's blocks with a name put in; a block of an indexed folder split by hash as Linux
  splits it, and the index given a block or a level; the index's three hashes; both
  checksums, in `ext_sums.bravo`). The Rust keeps the reading and writing of blocks, in
  the order it did them: 833 lines where there were 1,535. Held to the Rust that did it
  before two ways: its functions asked one at a time (checksums, hashes, superblocks,
  block maps three levels deep, splits where hashes meet, every group's bitmap), and 37
  volumes written both ways step by step from the same dice, 22 of them made for it:
  every answer and every byte of the disk the same after each of 1,184 steps (82,069
  files and folders added, 2,148 blocks of indexed folders split, an index grown 24
  times), every disk clean by Linux's checker after, and the same bytes on the drive both
  ways when the power goes after a few writes. Of 60 mistakes made on purpose, 59 are
  caught (the last can't show on a volume under 16 TB); the first pass caught 39, and
  each of the others showed a kind of volume or a direct asking the check lacked. It
  found a mistake of mine (two numbers of the oldest hash mistyped) and one more place the
  old Rust could have stopped Theos (a folder's entry that says it's shorter than its own
  name). It costs: adding 1,514 files to an empty volume takes 0.7 s of working out where
  the Rust writer took 0.25 after its name check was put right (and 1.3 before that): the
  checksums and the search for a name go a byte at a time in Bravo. On a real drive the
  writing itself is far longer; the loops over bytes are the compiler's to make quicker.
- **A part's answer handed to Rust as it is, and the kernel's small blocks cheaper** (22
  December, late night; the second piece of going over what's been moved for speed): a
  folder's listing through a part took memory two to five times as often as the old
  Rust's did, and the largest single piece of that was the part's answer being made again
  as Rust's own values on its way out. `parts::ask_values` hands Bravo's own values in and
  takes the answer as it is (held to the function's types where they lie, and made its
  holder's alone before the part's lock is let go), and the ext, NTFS, FAT and exFAT
  readers ask their listings that way: ext 8.9 ms where it took 11.8 for 2,500
  names, NTFS 29.7 where it took 33.0 for 5,932, FAT32 9.2 and exFAT
  7.3 where they took 10.7 and 9.1 for a thousand (the old Rust: 3.4, 8.2, 1.4
  and 1.4). How many times a listing takes memory is counted now and said beside its time
  (a count doesn't wobble as a timing does), and `takers.py` says who takes it, from a
  profiler's record of who called whom. In the kernel itself, taking a small block and
  giving it back went from 132 billionths of a second to 101 on this computer's
  processor: a count of the bytes in use was kept with a sum made safe for every core on
  each, and is now kept plainly under each size's own lock. That's every small block in
  Theos. What's left of a listing's time is the part's own making of texts and records
  and its calls back into Rust for them: the compiler's next piece.
- **ext2/3/4's reading in Bravo** (22 December, night; the second file system taken
  hardest first): what a Linux volume's bytes say (the superblock and the volume's sizes,
  which groups keep a copy of it, where each group's descriptor and table of inodes lie,
  what an inode says of its file, block numbers joined into runs, extent trees' nodes, data
  inside an inode, folders' names, times) is a kernel part, `ext.bravo`; the Rust keeps the
  reading of blocks, the going from list to list and node to node, a file's pieces put
  together, and what's remembered. Held to the Rust in the order NTFS taught: its functions
  asked one at a time first (166,000 made-up cases), then 400 volumes made by hand and the
  fifteen ext volumes among this computer's disk images (six made for it: ext2 with block
  maps three lists deep, ext3, ext4 with 1 KB and 64 KB blocks, descriptors kept apart,
  files inside inodes), each damaged. 67 mistakes made on purpose are each caught, every
  one by the one-at-a-time askings alone. The Rust that was replaced would have
  stopped Theos on three things a drive can say: that it's longer than 64 bits count, or
  that a group's descriptor is bigger than a block (both as the drive was plugged in), or
  that a table of inodes lies past what can be reached. The first two aren't mounted now;
  the third is read as damaged there. Files are read at the Rust's speed; a folder of 2,500
  names is listed in 12 ms where the Rust took 3.4 (values made and made again, as with
  NTFS: the compiler's next piece), and a 4 GB ext3 file's block maps are followed in 38 ms
  where the Rust took 15. The kernel in the test machine reads every file of four of the
  volumes as the old Rust did (three as a PC, one as an ARM computer; 2,521 files each),
  and the writer, still Rust, leaves volumes byte for byte as it did through the old
  reader, clean by `e2fsck`. **Found in the writer on the way:** to see whether a name was
  taken it listed the whole folder for every file added, and so missed the names Theos
  doesn't show: a file of a link's name was added beside the link, which Linux's checker
  calls damage. It looks through every name in the folder's own blocks now, and adding
  is far quicker for it (300 files into a folder of 3,000: 69 ms where it took 1,252;
  1,514 files onto an empty volume: 240 ms where it took 1,300). Along with it, the songs'
  tags part was profiled (machine code is a tenth of its time; what's left is how it's
  asked, written down under the kernel in Bravo) and three of its loops copy bytes at
  once.
- **Frames that cost what they use** (22 December, later; the first piece of going over
  what's been moved for speed): a call made by machine code writes only what it hands
  over, and a function giving back looks only at the places some way through it may have
  put something in, where a call emptied every place of the new frame and a give-back
  looked at every place that might hold something counted (the firmware interpreter's
  biggest functions have 230 places). The room past the last frame is kept holding
  nothing, by the interpreter's stack (a type of its own now) and by every function that
  gives back. The firmware interpreter, which is all calls, is a fifth to a half quicker
  (its methods on the middle machine 116 ms to 92; on the test laptop 724 ms to 543; a
  hardware loop gets through 52,000 rounds where it got through 34,500); the other parts
  are as they were, their time being in what Rust makes for machine code, which is next
  (the table of every part against the Rust is in the notes). A mistake in it got past
  every test there was (a loop writing
  back a name it never gave a value, left where the next frame would take it for its own)
  and was found by a new way of running a program, made sure of: each time machine code
  comes back, the room past its frames is looked at. The Terminal's `selftest` always runs
  so now, and the tools with `BRAVO_SURE=1`.
- **NTFS's reading in Bravo, and a map for the profiler** (22 December; the first piece
  taken hardest first): what an NTFS volume's bytes say (the boot sector and the volume's
  sizes, the file table's records checked and put right, attributes, run lists, attribute
  lists, folders' index nodes, names, times) is a kernel part, `ntfs.bravo`; the Rust keeps
  the reading of sectors and runs, the records read lately, a file's pieces put together
  and compressed pieces unpacked. Held to the Rust three ways: its functions asked one at
  a time (210,000 askings), thirteen volumes read whole both ways (five made for it: a
  file in 5,341 pieces with its runs in twenty records, clusters from 512 bytes to 128 KB,
  4,096-byte sectors), and each of them damaged 120 times, half of those with one mistake
  aimed at one thing a record or a folder's entry says. 47 mistakes made on purpose are
  each caught, which the volumes alone didn't manage. The Rust that was replaced would
  have stopped Theos on a damaged boot sector, run list or compressed file's record (its
  sums and lists' ends are checked); the part's reader takes such a volume or file as
  damaged. Theos in both test machines read every file of two of the volumes as the old
  Rust does. Timed: files are read at the Rust's speed; a folder is listed in four times
  the Rust's time (33 ms for 5,932 names; it was six times before the part stopped copying
  each entry out and asking Rust for its eight-byte numbers). To see where time goes, the
  test tools now write a map of where each instruction's machine code lies, and
  `perfmap.py` counts a profiler's samples by Bravo function and kind of instruction: on
  the firmware's loop, 42% of machine code's time is giving back from functions and 20%
  making calls (the frames, measured: the compiler's next piece).
- **Machine code that needn't be left** (21 December, late; the compiler's piece the
  devices' protocols waited on): a program's machine code calls the interpreter's own code
  for a tree (a table's entry, texts, every sub-language's word that doesn't wait, whoever
  answers it: the kernel's `firmware` words, an app's drawing), a `try`'s two ends, and a
  plain instruction it has no code for, and goes on; a list held twice or full is made its
  own by Rust. On the test laptop's firmware machine code is left 27,020 times where it
  was 606,751, and in a hardware loop 1,439 where it was 190,670; the time is 5 to 12%
  less, so being left wasn't where the time went (where it is: "What I'd do next", 2). A
  mistake in what machine code took a place to hold, there since before, was found (a
  number's bytes left in a place said to hold nothing, let go of as if something counted)
  and put right; and there's now a build of the test tool in which the interpreter looks at
  every instruction at what the places really hold against what machine code would go by.
  Everything as before on every check (1,036 in `bravotest`, the same under that build;
  the 94 machines' firmware; the formulas).
- **The FAT family's writing in Bravo** (21 December, night; the first of the next five
  pieces): what writing FAT12, FAT16, FAT32 and exFAT puts on the disk (whether a new name
  is there, short names, records and their checksums, exFAT's entry sets and hashes, the
  FAT's entries packed, a fresh exFAT volume) is a kernel part, `fatwrite.bravo`; every file
  saved to Theos storage or copied to a USB drive goes through it. The disks the same as the
  Rust left them, byte for byte, after every writing step (14,000 of them, on volumes
  made and damaged), and 18 mistakes made on purpose each caught. Timing it found a
  thousand files in one FAT32 folder taking 17.5 s where the Rust took 1.4: the short
  name's number and whether the name is there are now each found in one walk of the folder,
  1.06 s, quicker than the Rust was. Also looked at: UnhobbleX (To do, "Physics and the
  mathematics core: what UnhobbleX shows").
- **The rest of what kept the parts in the interpreter** (21 December, night): `machine`'s
  64-bit words as instructions of their own on both processors, adding to a list that's a
  record's field, the last item taken off, texts joined and `count` in machine code. The
  ACPI interpreter about 11 times the Rust now (its 94 machines' methods 25% quicker
  than the step before, its loading 20%); everything as before on every check, the PC's
  machine code held to the interpreter in the test machine (the Terminal's `selftest`).
  Also looked at: what PhysX 5 and Newton do that Theos's physics doesn't (To do,
  "Physics and the mathematics core").
- **Machine code for what the kernel's parts do most** (21 December, later): `when` on a
  choice that holds values, calls that hand something over to be changed (made by machine
  code itself), items of items, and functions too big for machine code's reach (names
  never in sight together sharing places, fewer copies written in) are machine code now;
  and Rust hands a part something to change rather than a copy. The ACPI interpreter's
  methods are 8 times quicker (about 14 times the Rust, from 55) and its loading 13 times
  the Rust (from 20); folders on FAT32 and the spreadsheet a little quicker; everything the
  same as before on every check (94 machines' firmware, 586 formulas, 258 volumes, 989 of
  `bravotest`'s).
- **The ACPI interpreter in Bravo** (21 December; the last of six bigger pieces): the
  firmware's own code, which Theos runs for the battery, the lid, the brightness, the
  processor, the temperatures and the PCI routes, is run by a kernel part, `acpi.bravo`
  with `acpi_values.bravo` and `acpi_fields.bravo` (3,281 lines where 2,431 of Rust were).
  The same as the Rust on 94 machines' tables, in everything given back and everything
  asked of the hardware, in order (57,580 steps), and on a table written for what no
  laptop's firmware does (`tests/corners`). Bravo gained `use firmware` and `machine`'s
  64-bit words. It's 20 to 55 times slower than the Rust (the E6530's tables load in 113 ms
  against 6), on a core of its own where nothing waits on it; machine code helps it little
  until the compiler takes calls handed something to change and choices that hold values
  (next).
- **The FAT family's reading in Bravo** (21 December; the fifth of six bigger pieces,
  reading first): what a FAT12, FAT16, FAT32 or exFAT volume's bytes say (boot sector,
  geometry, label, folders' entries with their long names, cluster chains a FAT sector at a
  time) is a kernel part, `fat.bravo`; Theos storage is exFAT, so every file opened goes
  through it. The same as the Rust on 258 volumes (made by Theos's writers, damaged, and this
  computer's images); reading a file as quick as before, listing a folder about 10 µs an
  entry (Rust 1.4).
- **Songs' tags and photos' EXIF in Bravo** (21 December; the fourth of six bigger pieces):
  a kernel part, `tags.bravo`, reads every kind of song tag Theos knows (ID3, Vorbis comments,
  FLAC, Ogg, WAV, AIFF, CAF, MP4) and a photo's EXIF date and way up, handed the pieces of the
  file it asks for; the menu's search, Music, the Sound Editor, Photos and picture reading
  everywhere ask it. Every answer the same as the Rust's on 10,834 song readings and 8,512
  JPEGs, but for 226 damaged Ogg files that made the Rust crash (in the kernel, the menu's
  search indexing a cut-short song), which the part reads as untagged. Bytes now cross
  `call::PART` as bytes; Bravo gained `bytes_at`. Half a millisecond a song (Rust 0.02).
- **The spreadsheet's formulas in Bravo** (21 December; the third of six bigger pieces):
  the formula engine (some 270 functions), Goal Seek's search, the fill handle's patterns
  and the functions' help are 7,700 lines of Bravo where 3,700 of Rust were, every value
  the same to the bit (586 formulas, 592 fills, 3,103 help checks against the Rust, kept in
  `tools/doctest`). Bravo gained `use maths` and `alphabetic`. A workbook of 599 formula
  cells takes 47 ms after an edit (Rust 3.8): the engine keeps the formulas it read and
  the list of function names is made once, which made it four times quicker than at first.
- **Notes, Contacts and the Calendar in Bravo** (20 December, night; the second of six
  bigger pieces): the three apps are Bravo programs, 2,645 lines with the box they write in,
  where 1,700 lines of Rust were; Bravo gained reading aloud, a day's holiday, moon and sun,
  the wheel on a canvas, an app opened at one of its things (the menu's search), and what's
  done as a window closes. Notes' colours no longer run under its buttons; Undo is each
  app's own, as the Clock's is.
- **Values, measured as the kernel runs them** (20 December, night; the first of six bigger
  pieces): counted and profiled without `bravotest`'s own count of memory, making values is
  a quarter of the fuzzy matching's time at most, and machine code the biggest share. Lists
  made empty start with room for eight, and a call's places are made and let go of in one
  sweep: the fuzzy matching 122 ms to 110 (5.7 times Rust), the EDID reader 12.2 µs to 10.7,
  a key 5.6 µs to 5.2.
- **Five more parts in Bravo, and what slows Bravo measured** (20 December, last of all): the
  firmware's devices (IDs, resources, PCI interrupt routes) and ACPI tables (read at start:
  the interrupt controllers and timers on a PC, the serial port and cores on ARM), the
  network cards' names and WiFi.txt, what an email says about itself, and Settings.txt are
  parts in Bravo, each the same as the Rust (and acpitest and mailtest on real tables and
  mail). The compiler's guessed lesson, fewer trips back to the interpreter, was tried: 65%
  fewer trips, no faster. The time is in making and letting go of values; that's next.
- **Seven more parts in Bravo** (20 December, later still): what was meant despite a slip of
  the fingers, the Applications menu's search, Notes' file and search, the Calendar's file,
  repeats, reminders and lines under the clock, and what the firmware says of the processor,
  the temperatures (with what Theos does about them every ten seconds) and the screen's
  brightness: each the same as the Rust on thousands of made and damaged cases, and on 91
  laptops' tables. A file that couldn't be read or made is never written over now (Contacts,
  People, Later.txt, Notes, Calendar). The fuzzy matching is 5 times slower than the Rust
  (5,000 names in 128 ms on a Pi 4), a lesson for the compiler.
- **Six more parts in Bravo** (20 December, last): Later.txt, People.txt, contacts' vCard
  files and birthdays, which sensor chip a board has and what its registers mean, the
  battery's charge, time left and health, and spelling's suggestions are worked out by
  parts in Bravo, each the same as the Rust on thousands of made and damaged cases. The
  kernel asks a part with values checked against what its function takes (`parts::ask`),
  and apps ask the kernel's parts too (`call::PART`: the Contacts app, every app's
  spelling). Holding them against the Rust found a fault of the Rust's (the number for
  someone new) and one of machine code's.
- **Fields held through loops** (20 December, after): a loop with one way out keeps a
  record's whole-number fields in places of its own (in registers), a `for`'s step written
  out is known, and every kind check and field read is an instruction shorter: the
  deflate unpacker 4.1 ms to 3.5 on the language guide (6 times Rust, from 7).
- **The EDID reader twice as quick again** (20 December, last): calls whose answer is a
  record, records added to lists, comparisons and `min`/`max`/`abs` of what functions give
  back, room made in a place, and Rust letting go and growing lists, all without going
  back to the interpreter: a TV's EDID 27.1 µs to 12.6 (19 times Rust, from 39), a key 5.9
  µs to 5.2; a check that every part has machine code (a fault on the way had left the days
  and the sky without any).
- **Shorter machine code and cheaper calls** (20 December, later): ways back to the
  interpreter share their code, a small function is written into another at most three
  times outside its loops, a call from Rust keeps its room (1.74 µs to 0.39), and machine
  code has Rust make records, lists and constants without going back: the kernel's parts
  carry half the machine code (546 KB instead of 1,057 on ARM), the EDID reader is a third
  quicker (41.7 µs to 27.1 on a TV's EDID).
- **The SMBIOS reader in Bravo** (20 December, after the keys): what the firmware says the
  computer is made of is read by a part in Bravo (`smbios.bravo`), the same as the Rust on
  tables made as five kinds of computer's firmware makes them and 5,000 damaged ones; its
  log lines in the test machine are the Rust's, letter for letter.
- **The keys in Bravo** (20 December): what every key types, in all 40 keyboard layouts, is
  the kernel's part in Bravo (`keys.bravo`, the layouts in `layouts.bravo`, which
  `tools/make-keymaps.py` now writes; `keymaps.rs` gone), typing the same as the Rust on all
  8.7 million keys tried (every key of every layout in every state, each accent waiting);
  the editors' checks type through it too, and Writer typed through it in the test machine.
- **The days and the sky in Bravo** (20 December): four more of the kernel's pieces of Rust
  are parts in Bravo: the holidays (`holidays.rs`' rules), daylight saving, the 122 towns
  and the sun and the moon over them (`math/sun.rs` and `places.rs`' table gone), each the
  same as the Rust on every day tried (1.3 million holidays, 423 thousand daylight-saving
  questions, the sun and moon to the last bit over every town); the Calendar asks Theos
  for a month's days; Bravo has `asin` and `acos`.
- **The alarms in Bravo, and what the EDID reader taught the compiler** (19 December, last):
  the kernel's second part in Bravo rings the alarms, from the same Bravo file the Clock reads
  Clock.txt with (`src/clock.rs` deleted), ringing exactly what the Rust rang (109,179 times
  asked); and comparisons, `min`, `max` and `abs`, records' fields and lists written out are
  now instructions or made once, and copies of a small function share their places: the
  EDID reader 38 to 61 times Rust (from 67 to 95), its machine code a fifth smaller and
  carried once (114 KB instead of 246).
- **Bravo inside the kernel** (19 December, after the Clock): the kernel's parts can be
  written in Bravo, made ready when the kernel is built (machine code and all, for either
  processor on either, by `bravoc`) and carried in it, used only where values are laid out
  as they were made for. The first is the EDID reader (`src/parts/edid.bravo`): the same
  answers as the Rust one on every EDID tried (four made, 4,000 damaged, six real monitors'),
  in the test machine as a PC and as a Pi; 67 to 95 times as long as Rust, which doesn't
  matter for EDIDs.
- **The Clock in Bravo** (19 December, last): the third of Theos's own apps written in
  Bravo, the Rust one gone (the alarms, the timer, the stopwatch, the box for an alarm, the
  sun and the moon); Theos still rings the alarms every minute from Clock.txt, which the
  Bravo Clock reads and writes. Bravo's `time` gained eight words for it, each usable by
  any program: the person's 12- or 24-hour clock, today's sunrise, sunset, daylight and
  moon, `sound_alarm` and `busy`.
- **Theos 0.9, the first checkpoint** (19 December): the USB images on GitHub are 0.9
  (build 946), made, started in the test machine as a PC (UEFI and old BIOS) and as a
  Raspberry Pi, and published by `tools/release.sh`; they stay so until 0.10. The first try
  stopped when GitHub timed out an upload, so a release's files now go up one at a time,
  each tried four times, and a stopped release reuses images already made and tested.
- **USB: found on the E6530, and Try again** (19 December, last): the laptop's log shows
  the once-a-second look finding the stick the controller never announced. A device that's
  plugged in but won't be set up (three tries) is now said, and Files offers Try again
  under the drives, only then.
- **Lists of 16- and 32-bit numbers** (19 December, late night): Bravo has `list of int16`
  and `list of int32` (two and four bytes an item), made by having the list of bytes' code
  serve all three, with machine code for their items on both processors; the unpacker's code
  tables in them: 3.8 ms instead of 4.1 (6.6 times Rust).
- **The stick seen after installing** (19 December, night): the E6530's installed Theos
  didn't see the Memorex stick (its USB 3 link came up after Theos's first look, and the
  controller never said so). Now a port's old change bits are cleared at start and, once a
  second, any USB 3 port with a device on it that isn't set up is set up. Checked in the test
  machine with the controller's word ignored (`testdeafusb`). The same log: 3D drawing on
  the chip 5.6 ms a picture at the fastest clock, instead of 17.2.
- **Made ready once** (19 December, night): a Bravo program made ready (checked, as
  instructions, machine code and all) is kept as bytes and read back with its machine code
  put anywhere (`src/bravo/image.rs`), and Theos keeps things for an app until it restarts
  (`call::KEEP`): the Calculator opened again starts in 2.7 ms instead of 41 (at a Pi 4's
  speed). The first piece of ahead-of-time compilation and caching; the rest is under
  Bravo below.
- **The vault** (19 December, evening): a place in Files where things are kept in less
  room (every stretch that's the same as one already in kept once, what packs packed) and,
  if wanted, under a passphrase (the vault's key a `.locked` file; pieces and names
  sealed; closed when the computer sleeps). **To vault** in Theos storage, **Take out**,
  **Delete**, **Lock vault** in it. The repository's source and docs, 17.5 MB, kept in 9.1
  MB; nothing deleted from where it was until it's been read back the same; 54 checks in
  `tools/vaulttest` and `selftest=vault`.
- **Versions, and a quicker push** (19 December): an ordinary push now builds the kernels
  and updates the stick (a few minutes); the USB images are made, tested and published only
  at a checkpoint, a version (`tools/release.sh`; 0.9 the first), and Theos shows its
  version and build number. The images themselves are quicker to make (the Family Pack
  linked, not copied: 580 s instead of 786); compressing them with `zstd` would take a
  fifth of xz's time, but balenaEtcher may not take `.zst` files.
- **The E6530's log of 19 December**: the graphics chip draws 3D scenes there, interrupts
  by MSI, PTI and the IOMMU all work, Wi-Fi and videos too; HDMI was refused on all six
  ways, so a register dump from Linux on the laptop is next (`tools/nvdump.py`), and the 3D
  drawing (17 ms a picture on the chip) now asks the chip for its fastest clock.
- **Lists of bytes, a byte each** (19 December, later): Bravo has `list of byte`, a list of
  whole numbers from 0 to 255 held a byte each, with every list word, machine code for its
  items, adding and counting, `bytes(...)`, and `machine`'s words and files taking and
  giving them; the unpacker in Bravo 3.9 ms instead of 5.6 on 84 KB of text (7 times
  Rust), long runs 4 times Rust.
- **Instructions on the kept registers themselves** (19 December): Bravo's machine code
  reads values from the registers they're kept in and writes answers straight into
  theirs, and does bits by a count written out and dividing by a power of two as one
  instruction each; the unpacker in Bravo 5.6 ms instead of 6.5 (10 times Rust). Keeping a
  list's count in a register was measured first (3% of the time) and not built: the time
  is now nearly all waiting on list items of sixteen bytes each.
- **A loop's own values kept from round to round** (18 December, then): a loop keeps its
  count, end, step and busiest names in registers through all its rounds, every way into
  it putting them so; the unpacker in Bravo 6.5 ms instead of 6.8 (12 times Rust), long
  runs 2.0 instead of 2.2, `calls` 12% quicker. Making a loop's checks once before it was
  measured first (at most 2%) and not built.
- **Whole numbers kept in registers** (18 December, after that): Bravo's machine code keeps
  what it works out in the processor's registers from one instruction to the next, and a
  record's fields' address, and reads a record's lists in place; the unpacker in Bravo is
  a third quicker again (6.8 ms instead of 10.5 for 80 KB of text: 12 to 13 times slower
  than Rust, from 20), Bravo's other timed programs up to 12%, every check holding.
- **The compiler's first lessons for the kernel** (18 December, last): small functions are
  written into the functions that call them, and machine code now adds to a list, counts
  one, reads a list in a record and sets its items; the unpacker in Bravo is six times
  quicker (11 ms instead of 65 for 77 KB of text: 20 times slower than Rust, from 126),
  with every check holding on the Pi and in the test machine as a PC.
- **The kernel into Bravo: the first part** (18 December, night): the deflate unpacker
  written in Bravo gives back every byte the Rust one does; Bravo's compiler learned
  `machine`'s words for bits, a field's lists and adding to a list as instructions and
  machine code, which made it twice as quick (121 times slower than Rust, from 246).
- **The first sound sooner, begun** (18 December): the sentence a reading waits for is made a
  stretch at a time, each exactly as the whole would have it, and plays while the rest is
  made once the rest is sure to come in time; made whole as before where a computer is too
  slow for that.
- **The voice's tensors fused, on every core, packed once** (18 December): 29% quicker in the
  speech tool on a Pi 4, 14% inside Theos, the same sound bit for bit.
- **Smaller numbers** (17 and 18 December): 16-bit numbers where a computer gains, chosen by
  measuring there (Settings > This PC > Processor): the ray-traced view's grain filter, and
  the voice's big weights (58 MB less on a Pi 4, as quick).
- **Zooming in Photos, the volume on the taskbar, a more real beach in Experiments, and a
  sixth way to light the laptop's HDMI** (17 December).
- **Safety and quiet** (17 December): page table isolation on processors open to Meltdown,
  VT-d keeping devices to Theos's memory (taken out again on 22 December), sound by interrupt, waking by deadline (91
  wake-ups a minute idle, from 2,004), devices that interrupt instead of being asked, the
  firmware's deeper idle state measured, SMEP and UMIP, Secure Boot's state said, and Check
  this computer.
- **Nothing from elsewhere** (16 and 17 December): the boot hand-over, locks, logging, the
  fixed-width letters, the PC processor's structures, packing, PNG and JPEG, the font
  reader, the mathematics library and the ACPI reader, each replaced by Theos's own only
  once it gave the same answers in tests (the picture codecs and the mathematics to the
  last bit; several quicker than the libraries were).
- **Theos's own apps in Bravo** (16 December): the Calculator and the Game Studio; and 28 of
  41 apps sharp at the larger sizes, from 14.
- **Bravo** (14 to 16 December): the language, its editor and the Terminal, programs as
  apps with windows, games flat and in space, tasks on every core, machine code made by
  Theos itself, a program gone through a line at a time
  ([docs/language.md](docs/language.md)).
- **Locking things** (15 December): Lock and Unlock in Files, on XChaCha20-Poly1305,
  BLAKE2b and Argon2id, with keys from random numbers nobody can guess, and
  `tools/theoslock` for the same files on any other computer
  ([docs/encryption.md](docs/encryption.md)).

## Decided

- **Neural networks only where a small one, working offline, beats anything written by
  hand**: the natural voice today; listening (speech to text) and reading a scanned page
  are the only others in view. No assistants, and nothing that writes or draws for you.
- **Locking**: every part optional, the person chooses what's locked and how hard, the
  computer's security chip used where there is one, and by default no key that restores
  everything (a forgotten passphrase means the file stays locked).
- **Theos builds itself, on itself** (30 December 2026, asked for: "Theos should have a
  goal written to be a self sustaining system and Theos building itself. This should allow
  AI full capability of efficiency"): the goal at the top of this page, and its road in
  "To do: Theos building itself". It comes before everything else in "What I'd do next".
  It takes "Bravo all the way" and "Rust replaced entirely" (below) to their end and adds
  what they left out: that the building, the checking and the keeping of sources happen
  on Theos too. Offline still: sources travel by stick.
- **Parts built on the computer itself aren't allowed unless the person allows them**, on
  each computer by itself (31 December 2026).
- **Bravo all the way** (18 December 2026): Bravo is how Theos is added to, and the kernel
  moves into it too, a part at a time, each held against the Rust one in tests and timed,
  and moved only once it's as quick; Rust's core last. Bravo already promises what Rust
  gives the kernel (no memory misused by mistake), with checks where Rust has proofs. The
  translator from Bravo to Rust is dropped (it would have tied Theos to Rust's compiler for
  good); the game studio is written in Bravo.
- **Bravo programs kept apart by the language**, not by the processor (18 December 2026):
  code Theos's compiler has checked needs no switch of page tables to call into Theos, as
  in Microsoft's Singularity (which measured hardware isolation at 25 to 33% of the time,
  the language's checks under 5%). Apps in Rust keep the processor's protection.
- **Learning, where it measures better** (18 December 2026): measured rules as now; a
  learned read-ahead at start; small neural predictors in the system where they beat the
  rules on the computer itself; and learning in Bravo's compiler once it optimises.
- **Quicker ways are chosen on each computer, not for all**: tried both ways where it runs,
  kept only where it gains, and only where nobody can see or hear the difference (held
  against the full way by the tests); Settings shows what was chosen, with On and Off for
  comparing.
- **Ahead-of-time compilation and caching where it measures as helpful** (19 December
  2026): made once and kept, wherever making it again costs time a person would notice or
  that's needed elsewhere; nothing that can run kept on a drive unless it's sealed with a
  key the drive doesn't hold.
- **Versions and checkpoints** (19 December 2026): the images on GitHub are made, tested and
  published only at a checkpoint, a version (0.9 the first; then 0.10, 0.11...); pushes in
  between build the kernels and update the stick. Theos shows its version and build number
  ("0.9, build 925").
- **Rust replaced entirely, and what's been moved gone over for speed** (22 December 2026,
  asked for in those words): all of Theos in Bravo is the aim, the pieces put aside as "not
  yet" among them (the decoders, the 3D core, the desktop, memory and interrupts), the
  hardest first; and what has moved is timed against the Rust it replaced and made
  quicker where it's slower, the compiler first, since that's every part's speed at once.
  (So parts no longer wait for Bravo to be as quick, as "Bravo all the way" above had it;
  that reading is mine.)
- **Only what a home computer needs** (22 December 2026, asked and chosen): Theos never ran
  virtual machines and has no code for it. Taken out: keeping devices to Theos's memory
  (Intel VT-d), writing to Mac drives (they're still read), and starting on 32-bit UEFI.
  Kept, each looked at and chosen: page table isolation on processors open to Meltdown;
  apps as separate programs (the Rust apps need it now, and programs from elsewhere would
  later); old PCs (starting by BIOS, IDE disks, USB 1.1); RAID volumes; BitLocker drives.
  None of the three taken out cost speed anyone would notice while running: what's
  gained is less to keep right, to try on real computers and to rewrite in Bravo.
- **The Steam Deck's hardware supported too** (22 December 2026, asked for): both models,
  the first (LCD) and the OLED one, which is the one at hand; its stages are in the to-do
  list under its name. A try on the real one, started from the Theos stick, may come
  later: until then each piece is built from the open documentation of its parts and
  checked as far as the test machine can show.
- **Graphics chips from every maker, used for all they can do** (23 December 2026, asked
  for): Intel's, AMD's, NVIDIA's and the rest, every generation that can be reached, with
  the new laptops in mind whose processor and graphics are one chip (NVIDIA's RTX Spark
  among them). Where each stands and the order: [docs/graphics.md](docs/graphics.md),
  "Every maker's chips". Decided the same day: **the makers' own firmware is carried**
  with Theos, clearly named (AMD's chips, NVIDIA's since 2014 and Intel's since 2022 do
  nothing more without it); and **the shared part comes first**: shaders written in Bravo
  and compiled for each chip, one way in for every maker's driver, each held pixel for
  pixel to the processor's picture.
- **The next version is 0.10, soon; 1.0 is for the day Theos is entirely Bravo** (23
  December 2026). 0.10 at the next good stopping point after this week's work has been
  tried on a real computer (the going back to the version before, the screen on its
  side, the measure of how it feels). A version brings with it: the README's screenshots
  and the feature list, release notes in plain words (with what hasn't been tried on a
  real computer), the images for a PC and a Raspberry Pi, and the Family Pack. Theos is
  about an eighth Bravo today: 44,000 lines, with 312,000 of Rust still to move.
- **Replacing comes before improving** (23 December 2026): nothing new is written in Rust
  (new work goes straight into Bravo); Rust that's due to be replaced isn't polished; only
  what a person actually hits, or a try on a real computer needs, is fixed in Rust; a
  fault found while a piece moves is put right in both. Of the kernel's 248,000 lines of
  Rust, about 75,000 can move now without anyone feeling it (the desktop, Settings,
  Files, storage tools, documents' logic), as can most of the apps' 60,000; about 100,000
  (decoders, maths, 3D, drawing) wait for the compiler to be quicker, since what has moved
  runs 2.5 to 27 times slower than its Rust; about 45,000 (drivers, the computer's core)
  wait for Bravo to reach registers and interrupts; Bravo's own 23,000 go last.
- **One push for each finished piece, building the PC's kernel only** (23 December 2026):
  the Raspberry Pi's is built when a version is made. And the work stays on this
  Raspberry Pi 4 for now; its owner means to give it a quicker workbench later.
- **A Bravo app comes back as it was** (23 December 2026): Theos keeps an app's whole
  state as it changes, and it's there when the app is opened again, and after a failure
  or a power cut. Save stays, meaning "give this a name and a place". A program can mark
  a value to start afresh each time. (The first of the six "built differently"
  proposals; going back through days waits for storage that can.)
- **The stick's boot loader is replaced** with the push of 23 December (asked first),
  so the stick at hand goes back to the version before by itself too.
- **Pinch's cook book is one for the household** (27 December 2026): whoever is using the
  computer sees the same book; each person has their own only where Settings, People says
  so. And Pinch stays on the Applications menu's first page.
- **Characters and stories from the public domain may be used** (26 December 2026) in the
  games, sounds, voices and clips made for Theos, so that they're about someone people know:
  the original works' own versions (a book's, not a later film's look, music or voices),
  each one's standing checked first and said in the notes.
- **The machine code Bravo writes is made quicker next** (27 December 2026): asked for that
  day, after the question whether machine code could make Theos more efficient or fast: it's
  the work after the pieces in hand (the second listening network, the Type 1 fonts). The
  order, with what was measured, is "What I'd do next", 2.
- **The images carry the bigger network that writes dictation, too** (27 December 2026,
  evening): 123 MB more on a stick (112 MB more in a download), and Theos chooses on each
  computer by trying it. The published images as well, all three (the PC's, the small one
  and the Raspberry Pi's): Theos never reaches the internet, so what isn't in an image is
  what its user never has. What counts as a computer quick enough is still a first guess
  from the Pi, to be set by the laptop's log before the next release
  (`THEOS_LISTEN=tiny` makes an image without it).
- **Letters with accents in a PDF's fonts are put right when the fonts' code moves to
  Bravo**, with a check that holds it, and not before (27 December 2026).
- **Of old images, three of a kind are kept** on the computer Theos is written on (27
  December 2026): the current one, the one before it, and the last one checked that's kept
  long. Copies a test wrote into go when the work's done.
- **The windows themselves move into Bravo next** (28 December 2026, evening; recommended
  that afternoon and taken up: "Please work on the recommended"). Three things asked for on
  the laptop tries of that day (blank pages in the PDF app, the screens dragged in Settings,
  the menu's box to type in) had to be written in Rust, because a part in Bravo can lay a
  page out and can't yet own its presses, its drags or its drawing; and two faults found
  there by hand were in that Rust. Before it, the boot loader's round. The order is under
  "What I'd do next".
- **Secure Boot asks once for each PC** ("once per pc is good for now", 28 December 2026):
  until then it asked once for each boot loader of Theos's a PC hadn't met. Built that
  night; on a stick when its loader is next replaced, which is asked first.
- **Theos's keys are two now, both only on the computer that builds it**
  (`~/.config/theos/`): the one kernels are signed with and, since 28 December 2026, the
  one boot loaders are signed with for Secure Boot. A copy of both kept somewhere safe is
  what lets another computer make a Theos that PCs already trust.
- **Secure Boot is kept, as simple as it can be** (29 December 2026): not for protection (a
  free system for homes needs none of it) but because a PC with it on starts nothing
  unsigned, and turning it off can cost somebody their Windows. Legacy BIOS, UEFI and UEFI
  with Secure Boot on all stay; shim is kept current; nothing more is built on it.
- **Whether Theos ever reaches the internet** is undecided.

## What I'd do next

**First, since 30 December 2026: the road to Theos building itself** ("To do: Theos
building itself", which says where it stands). Step 1, the compiler in Bravo, and a first
version of step 2, `build` in the Terminal, were finished on 31 December. In this order
from here:

1. *Done 1 January 2027:* **the compiler in Bravo builds Theos's parts on Theos**, and the
   Rust one is out of the kernel. Left of it: the Bravo app and the Terminal's `run` and
   `check`, which still carry the Rust one (it's what makes them quick: six times), and the
   formulas in Documents.
2. **Its speed**, which decides how soon that can be: it takes some five times as long as
   the Rust does (36 seconds for every Bravo file there is, 2.6 for itself). *Done 1 January
   2027:* hardly anything of its work is left to the interpreter (616 times in that run, where
   it was 17 million at first). *Done 2 January:* records and lists are made and let go of by
   machine code itself, where Rust was asked 122 million times in that run; 20.6 million
   askings are left (33 seconds for every file now). Step 5b below.
3. *Done 1 January 2027:* **step 3, begun**: a changed part is asked what the one before it
   was asked, before `build` uses it, and `build test` runs the language's tests on Theos. *The
   same day:* better questions for the parts that read long data. Left: the PDF reader's, which
   want small files made for them, and the parts' whole checks.
4. *Done 1 January 2027:* what was left of step 2: the parts the apps carry, a seal for Secure
   Boot's sake, a switch in Settings. *2 January 2027:* the programs Theos ships. Left: the seal tried
   on a real computer.
5. *Done 1 January 2027:* **step 4, the sources kept, compared and carried on Theos**: the
   Terminal's `history`. Left: trying it on a real computer, and the sources that aren't Bravo.
6. *Done 1 January 2027, for the work the compiler does:* **step 5a, every instruction as
   machine code**. Left of it: the kinds the account names, seldom come to.
7. **Step 5b: memory in Bravo**: records, lists, texts and tables made, counted and given back
   by code that's Bravo's own, on an allocator in Bravo. *Done 2 January 2027:* the allocator, and records and lists made
   and let go of by machine code. Left: texts put together, tables, lists of bytes; a list
   copied because something else holds it too; "is this in that list" and adding to a list
   inside a record (ten million askings between them); and the small blocks, up to 4 KiB, which
   both the kernel and a program's stock still get from lists in Rust.

**The next 16 hours, as recommended and begun on 2 January 2027**: (1) the history, step 5a and the
questions checked, pushed and on the stick (*done*); (2) **an allocator in Bravo**, compiled to stand alone,
held to the Rust one on recorded real requests, step 5b's first piece (*done*); (3) **records, then lists and
texts, made and given back by Bravo's own machine code**, which is what makes the compiler
quicker too (*done for records, lists and texts written out*); (4) the programs Theos ships, built on Theos (what's left of step 2) (*done*); (5) more of
the checks run on Theos (step 3) (*done: all the language's tests, and the programs' scripts*); (6) everything checked on both Pis, pushed, and on the stick (*done*).

**Recommended after it** (2 January 2027, morning; to be agreed): (1) **a try on a real computer**,
twenty minutes of its owner's: `build allow`, the Calculator changed and built, started again with Secure
Boot on (the seal), and `history` carried to a second computer by stick: none of it has left the test
machine yet. (2) **A kernel of Bravo alone that starts, says so and stops** (steps 5c and 5d, their
smallest piece): parts that stand alone can be made since this morning, and need only a start with a stack, a
way to write to a device, and a file the boot loader takes; it's what step 5 is done when it has. ARM's first,
then a PC's, then made on Theos by `build`. (3) **The second half of memory in Bravo** (5b): texts put
together, tables, lists of bytes, "is this in that list" and adding to a list inside a record by machine
code itself, which are at least half of the 20 million askings left; then the small blocks. (4) **The questions that are
weak**: the PDF reader's document, words and fonts, MPEG, tables of words, and scripts for the apps in
Bravo that do more of what people do. (5) Version 0.10, if the try goes well: its owner's to say, and
made on raspberrypi.

**In hand since 28 December 2026, evening**, before the numbered list below:

- **The boot loader's round: built, and on the stick since the night of 28 December**
  ("Done lately"). Secure Boot is approved once for each PC: the loader is signed with
  Theos's own key, and a PC accepts that key's certificate ("Enroll key from disk",
  `THEOS-SECURE-BOOT.cer`). In the published images from the next release. The recommended resolution stays with Theos (offered from the second
  start, on trial, with a way back), not with the loader, which would have none.
- **The windows into Bravo**, a push at each step: **(1)** what a window needs given to a
  part in Bravo (presses, drags, letting go, keys, and drawing by its own strokes, as the
  Files window already draws). *Done: the dragging of Display's screens, presses, choices
  from lists and the wheel (28 December); the page, the lists and the background chooser
  drawn from the part's strokes, keys, and the one piece of Rust that draws for every such
  window (29 December); a window's memory kept and what its part was last asked, by code
  that isn't the window's own (that night: "Done lately"). The walk through the apps is
  written (`tools/appwalk.sh`, fifteen walks), and a blank page is a page of its own kind in
  the PDF app. The PDF app's window has begun: its frame (the buttons, on as many lines
  as the window needs, the line of words, the signature's box) and what a press lands on
  are a part the docs program carries, and so is what each press comes to. The pages'
  and the small pages' places, the wheel and the keys are the part's too (29 December,
  evening), the strip of small pages moves (that night), and what a press on a page
  begins, what's typed, highlighted and signed are the part's (late that night): the
  window's Rust is left its pages to draw and its file to change. The PDF window is
  done*; **(2)** Settings whole, so that the drag of Display's screens
  is Bravo (*done, 29 December, last: "Done lately"*); **(3)** the PDF app's window, where a blank page becomes a page of its own kind
  and not a white picture of one dot; **(4)** the Applications menu and the taskbar (*done, 30 December: "Done lately"*). With
  them, a walk through every app in the test machine (opened, its main thing done, saved,
  opened again), which would have caught Photos and the save to the stick before the laptop
  did.

Across everything below, in this order:

1. **Version 0.10** (decided 23 December: soon, once this week's work had been tried on a
   real computer, which it was that night, on the E6530: "Done lately"). Its owner
   chose, that night, one more try first: the stick on the laptop again, to see that the
   pointer no longer stops and the beach moves; then it's made, with its screenshots,
   notes, images and Family Pack. Still wanted from
   real computers, none of it holding the version up: **a register dump from Linux on
   the E6530** (HDMI waits on it), the vault, a Bravo program opened twice, the EDID
   reader in Bravo, and a Steam Deck's first start (docs/hardware.md).
2. **The machine code Bravo writes, made quicker** (asked for on 27 December 2026, as the
   work after the second listening network and the Type 1 fonts; The kernel in Bravo, 1,
   and Speed, 6 to 8). What has moved into Bravo is right, and slow beside the Rust it took
   the place of: on 27 December a Type 1 font was read in 10.5 thousandths of a second where
   the Rust took 1.9 (39 was said at first, wrongly: the program's own compiling was in
   it), a letter's outline made in 152 millionths where it took 9, a colour function's
   value in 6 to 21 where it took 0.2 to 0.5. Where Bravo's machine code keeps
   plain numbers in the processor's registers it's already as quick as Rust (the shaders:
   0.8 to 1.35 times). So, in this order, each step timed on those three and on the table
   of every part against its Rust (docs/development.md, "Frames that cost what they use"):
   **(a)** a sub-language's word reached by its number, not found by its name every time
   (half a millionth of a second a word today; Speed, 8) (*done for `machine`'s words on
   29 December, with `signed` made the compiler's own: "Done lately". The other
   sub-languages' words are still found by name; none of them is in a part's hot loop*); **(b)** a record's fields and a
   list's numbers kept in registers round a loop, as a list of bytes has been since 26
   December; **(c)** records, texts and lists made by machine code where their parts are
   plain, not by a call to Rust (measured 30 December on the compiler in Bravo: a record
   made is 147 thousand-millionths of a second where a call that changes one is 8; and
   two smaller things came first by what's still asked there: `text_at` called straight,
   as `unsigned` with a count not written out is (*done 31 December: 0.14 millionths of
   a second each where 0.26; the file systems' listings pay for it at every name too*);
   and an empty list put where a list of records already is, which is still the
   interpreter's); **(d)** the processor's wide registers, four and eight
   numbers at once, chosen by what the computer has (Speed, 6), and the heavy sums' loops
   in the shape each processor is quickest at (on a Pi 4, measured in a small C program,
   the listening sums are at four fifths of what their loop allows, and two rows of a table
   at once is 1.45 times as quick; a PC's eight at a time hasn't been measured); **(e)** the
   ARM kernel reading four numbers in one go (Speed, 7). Machine code written by hand for
   single loops comes last, if at all: the hottest loop looked at on 27 December was
   already the instructions one would write.
   **Begun that evening**: under the profiler, the two PDF yardsticks spend 9% of their
   time in Bravo's machine code and over 80% in the Rust it calls, so what's slow is
   leaving machine code, not the code. First step: `single` (a number rounded to 32 bits,
   which the PDF's sums are full of) is a sum machine code does in two instructions, where
   it was a word asked of Rust: a colour function's value in 2.9 to 10.7 millionths of a
   second where it took 5.5 to 20.9, a letter's outline in 68 where it took 152. By what
   the profile says after it, the order from here: functions called and their frames
   (15% of a colour function's time), values counted and let go (12%: counts without a
   lock where a value stays on its core), the words still asked of Rust (10%: (a) above,
   and the plain ones done by machine code), memory (8%: (c) above), what's left to the
   interpreter (7%).
   **The second step, that evening**: a list set to `[]` emptied where it is, `maths`'s
   words of numbers called straight from machine code, a pile's top taken off by machine
   code, and Rust asked from where machine code is when things aren't as usual. A calculated
   colour function's value in 5.4 millionths of a second (the Rust: 0.45), a table of
   samples in 8.9 (0.47), an exponential function in 2.4 (0.18), a letter's outline in 45
   (10), a font read in 9.4 thousandths (1.85): from 4 to 19 times the Rust's now. What the
   counting and the trees left over say is next, in the order it weighs: **(1)** a call that
   hands over a record's field to be changed (`taken_off(change s.pile, ...)`) is the
   interpreter's still, with memory taken for it, five times a letter; **(2)** small records
   made for one use (where a word begins and ends: 4,000 a font read, two takings each) kept
   as their parts in places, never made; **(3)** the rest of the trees with numbers in them:
   `floor`, `abs`, the square root and a minus sign as sums machine code does (`finite` is
   one since later that evening: five million of them in 55 thousandths of a second where
   they took 1,051; and dividing by a power of two written out is a shift, which gained
   nothing on the Pi 4);
   **(4)** the asking itself: six takings of memory for an exponential function's value, the
   list handed in, the list handed back and the frames; **(5)** a table of samples takes
   memory sixteen times a value: its numbers read out of bytes by a word asked of Rust
   (`unsigned_big` with the count in a name), and lists made for each corner; then the
   counts without a lock, as before.
   **Measured again and counted, 28 December**: every part's timing lines taken with the
   morning's tools and the night's (docs/development.md, "Every part against its Rust
   again"): the day's lessons moved the PDF's functions and the folders' listings and
   nothing else. A build of the tools that counts what machine code asks of Rust says why
   the rest stands still, and what's next. The spreadsheet, which is what a person feels:
   19 million askings in the tool's run, 71% of its time, nearly all for a letter compared
   with one written out, two texts joined, an empty text made, a place emptied. The
   firmware's interpreter: 650,000 on the test laptop's tables, half of them small records
   and empty lists made. So, in this order: **(1) texts**: a written-out text made, two
   texts compared, a place emptied by machine code itself, two texts joined by a call
   straight to Rust; **(2)** records and lists made by machine code, and a record that
   only carries two results back not made at all; **(3)** a loop over a list of whole
   numbers kept as a loop over bytes is (a scanned page's time is one such loop: 45 of
   the processor's instructions a round where 8 would do); **(4)** a row joined onto with
   `&` grown where it lies when nobody else holds it (`out = out & more` copies the whole
   row each time: found writing the font cutter, which pushes its bytes instead). In the
   parts themselves: a scanned page's search going on from where it was, and the songs'
   tags read without starting again.
   **(1) and (4) are done, 28 December towards morning** ("Done lately": texts): the
   workbook 94 ms to 65 the first time, 39 to 32 after an edit; a row joined onto grows
   where it lies. What its going over still asks Rust for,
   35,000 times each: a table's entry read (a fifth of them), records, lists and cases made
   (a sixth), `abs` and a minus sign of numbers (a seventh), a `try` begun and ended. So
   next of the compiler's, by that count: `abs`, a minus sign and rounding of numbers as
   sums machine code does (small); a table's entry read by a straight call; then (2), the
   records. **`abs` and a minus sign are done** (that morning: a hundredth or two off the
   workbook's going over, which asks 29,000 times a go now); rounding isn't. And the
   scanned page no longer waits on (3): its search goes on from where it was, and a page
   is back at the speed it had in Rust.
   **Where the workbook's going over spends its time after all that** (the profile of
   that morning, and the counting build's new count of what the interpreter carries out
   itself): 39% in what machine code still asks Rust for, 22% in machine code, 18% in the
   interpreter with no machine code above it (its own loop, and failures carried back to
   the `try` that answers them: the engine's three files say "not my function" to each
   other by failing, 291 times a go), 8% in the straight calls. So the order from here, of
   the compiler's: a table's entry read by a straight call (a quarter of the askings);
   records, lists and cases made by machine code (a fifth; (2) above); a `try` begun and
   ended and a failure carried back without the interpreter; the sums whose side isn't
   known to be a whole number looked at as they run, as `abs` is now (they send machine
   code back to the interpreter today); then (3).
   What the profiles said before (22 December, after the frames), and what's done so far:
   what the ACPI interpreter showed (21 December), machine code that isn't left for a
   tree, a `try` or a plain instruction (left a twentieth as often, 5 to 12% quicker), and
   frames that cost what they use (22 December: the firmware interpreter a fifth to a half
   quicker), a part's answer handed to Rust as it is (that night: a folder's listing
   a tenth to a quarter quicker), and which places are read again said exactly (that
   evening: loops in a program written the ordinary way 1.2 to 1.9 times as quick, the
   kernel's parts no different), and the processor's own instructions as words of
   `machine` (that night); then (24 December, late) the machine code less than half as
   long, 19.0 MB down to 8.6 on a PC, by what every function does being written once, and
   constants, and things read out of things, no longer asked of Rust. In the order I'd take
   what's left:
   - **what's still asked of Rust, asked less or made short** (by the count of 24 December;
     constants were three quarters of it, and are gone; `unsigned` and `unsigned_big` of 1,
     2, 4 or 8 bytes are one instruction since 26 December): `signed`, texts compared and
     looked for, a text made of bytes, an empty list's first room;
   - **each read of a list inside a loop**: done for lists of bytes on 26 December (where
     the list is held kept in a register round the loop; a byte read is six instructions
     where it was eleven, a number of four bytes 29 where it was 1,408). Left in those
     loops, in the order I'd take them: the parts that read numbers a byte at a time
     changed to `unsigned` (the file systems), each with its own check; **sixteen bytes
     at a step** (Speed, 6); what a byte added still asks every time (is the list nobody
     else's, has it room: seven instructions), the count each round of a loop keeps of
     how many it may still do (four), and the same for lists of values;
   - **what Rust makes for machine code**: each record, text and list a part makes is
     made by a call to Rust (`native::help` is 7.5% of a firmware loop's time by itself,
     the values it makes and lets go of and their memory another 30%; a folder's names in
     NTFS are 84% Rust called from machine code): the call shorter, records and lists made
     by machine code where their parts are plain, and `machine`'s words that only read
     bytes (`signed`, `bytes_at`, `text_at`) done without the interpreter between (after
     the answers were handed over as they are, an ext folder's listing is 11% machine
     code, 38% memory, of which the part's texts and records are 15, and about 15% the
     Rust it calls for each value and each of `machine`'s words; FAT's and NTFS's have 18
     to 23% in machine code, their names being put together a letter at a time);
   - **a name's last use handed over, not shared** (a block of 4 KB is copied to have two
     bytes of each sector put right; needs which names are read again);
   - **frames smaller**: the names of functions written into a function sharing places
     with each other (the firmware interpreter's `arg` has 231 places; what's left of
     giving back is mostly the one `return` every way through such a function comes to);
   - a table looked in without a text made for the key; then small functions written in
     on the program's tree before loops are looked at, so the unpacker's decoding loop
     holds its record's fields in registers; the round counter and a record's fields'
     address in registers;
   - **a PC's frames reached by short instructions**: a place past a frame's first eight takes
     three bytes more each time to say where it is; the frame's address kept where each
     function's places are used most would take 9% off what a PC's machine code weighs.
   Where things stand against Rust: files read and written at its speed; an input device's
   report in 2.5 to 8 times its time; a folder listed in 4 to 6; a PDF opened in 5 to 9; the
   unpacker and the fuzzy matching 6 times; the firmware 8; the EDID reader 20; the songs'
   tags and a workbook's first working out 27.
3. **The part every maker's graphics driver needs** (decided 23 December; Graphics, 1):
   shaders written in Bravo and compiled for each chip, the processor the first of them,
   and one way in under the 3D core for any maker's driver. Two stages are done (23
   December: a shader in Bravo, its instructions, the processor working them out, held
   to the Rust bit for bit; then an ARM processor's own code made from the instructions
   by a code maker written in Bravo; then a PC's, that evening). Next, in order: Theos's
   own shaders made into instructions and code when Theos is built;
   the 3D core's other shaders written in Bravo, each held to its Rust, and drawn with;
   the way in for a chip's driver (memory, pictures, programs, draws), with Ivy Bridge's
   fixed scenes put behind it.
4. **Theos's other four apps in Bravo as they were** (Bravo, 3): the first step of "work
   never lost" is done (23 December: any Bravo app's state kept and put back, the
   Calculator's, and the Clock's); Notes, Contacts, the Calendar and the Game Studio need
   what the person was doing parted from what they read from files.
5. **The first sound of a reading sooner, finished** (The voice, 1).
6. **Sound in deep buffers** (Power, 1): the simplest power saving, measurable in the test
   machine.
7. **The graphics chip doing the drawing, on Intel's further** (Graphics, 1): the largest
   single gain, for games and for the desktop; first, on the E6530, the 3D picture kept in
   the chip's memory instead of copied back (10.4 ms of every picture there now).
8. **Storage that checks itself and can go back in time** (Storage, 1).
9. **Permissions for each app** (Safety, 1).

## To do

### Theos building itself

The goal at the top of this page, as steps. Each has **done when** (what can be shown) and
**held by** (the check that shows it), so whoever picks it up, on any day, knows where it
stands and what's next. The order is the order to do them in: each makes the next
possible or much cheaper. Sizes are the Rust that's replaced, in lines, on 30 December
2026. The account of each finished step goes in [docs/development.md](docs/development.md)
under "Theos building itself".

**Where it stands: steps 1, 2 and 4 done (31 December 2026 and 1 January 2027) and step 3 begun.
The compiler in Bravo takes a program from its text to its machine code, for ARM's
processors and for a PC's, and what it makes is the same bytes as the Rust's, for every
program in the repository (itself among them: it compiles itself) and for some 64,000 made
up. Any of 49 parts of Theos, the compiler among them, and its seven apps in Bravo can be changed on the computer Theos
runs on, built there by that compiler, tried, and used; and what was changed is kept state by
state, and carried to other computers and to the repository. Step 5 is begun: the kernel's
memory is handed out by Bravo that has nothing under it.**

1. **Bravo's compiler written in Bravo** (`src/bravo`, 27,500 lines of Rust; the new one
   is `src/parts/compiler*.bravo`). Everything else waits on this: a language whose compiler is
   in another language can't build itself. Three stages, each held to the Rust byte for
   byte on every Bravo file in the repository (86 of Theos's own, 86,000 lines, and the
   language's 1,126 tests, the ones that must be turned down among them) and on the same
   files damaged:
   - **A. Reading and checking** (5,200 lines: `lex.rs` 418, `parse.rs` 1,295, `fmt.rs`
     533, `check.rs` 2,943). *Done when:* the Bravo compiler gives the same words, the
     same tree, the same standard form and the same sentence about the same line for what's
     wrong, as the Rust one. *Held by:* `bravotest compiler`.
     - A1, the words (lexer): **done 30 December 2026** (`compiler_words.bravo`; every
       word of all 292 Bravo files and 26,528 damaged and made-up texts the Rust's, 145 of
       150 planted mistakes found and the other five no mistakes; 7.8 times the Rust's
       time then; 2.5 since it was made quicker, the same day).
     - A2, the tree (parser): **done 30 December 2026** (`compiler_tree.bravo`; the tree
       of all 293 Bravo files, of 4,000 of them damaged and of 61,260 made-up programs the
       Rust's, node for node, and the same sentence where one can't be read; the same on
       the first run; 194 of 200 planted mistakes found, the other six no mistakes; 7.7
       times the Rust's time then, 3.8 since).
     - The standard form (formatter): **done 30 December 2026** (`compiler_form.bravo`;
       all 294 Bravo files, 67,000 made-up programs, lines at the edge of a line's width
       and 4,000 damaged files written out the same, letter for letter; the same on the
       first run; 150 mistakes planted, 144 found, the other nine plantings no mistakes
       for a program read from text; 5.5 times the Rust's time then, 4.2 since).
     - A3, the checker (`check.rs`, 2,943 lines, and the sub-languages' words in
       `kit.rs`): every type worked out the same, every mistake said the same, and the
       program made into what stage B starts from (`code.rs`). In four pieces:
       (a) what a program declares: records, choices, what functions take and give, the
       sub-languages used: **done 30 December 2026** (`compiler_check.bravo`, with the
       sub-languages' words in `compiler_kits.bravo`, made from the Rust's list; 56,967
       made-up programs of declarations the same, sentence for sentence, and the
       declarations of 217 Bravo files; the same on the first run; 109 of 120 planted
       mistakes found, the other eleven not able to show yet). A program in several files
       (`use "shapes"`, `compiler_files.bravo`): **done 30 December 2026**, so 263 files
       are compared, with the files beside them.
       (b) values: names, sums, calls, Theos's own words and the sub-languages':
       **done 31 December 2026** (`compiler_values.bravo`; 56,634 made-up programs of
       `let`s and first values, and those of every file with nothing wrong; the same on
       the first run; 250 mistakes planted, 172 found by a fifth of the values' check
       alone, and of the 98 places the other 78 could have stood all but twelve found
       by the three checks whole, once six things they showed were tried; the twelve
       no mistakes. One of the six was a slip: minus nought).
       (c) statements, the places names are kept in, every way through a function giving
       back what it says: **done 31 December 2026** (`compiler_lines.bravo`; 111,116
       made-up functions and every function of 268 files; the same on the first run; 180
       of 200 planted mistakes found at first, five more once what they showed was
       tried, three by the app's check, the other twelve no mistakes).
       (d) an app's state and window: **done 31 December 2026** (`compiler_apps.bravo`;
       46,998 made-up apps, and **all 420 programs in the repository's Bravo files, right
       and wrong, the same from both compilers**; the same on the first run;
       146 of 160 planted mistakes found at first, three more once what they showed was
       tried, the other eleven no mistakes).
       *Held by:* for a program with something wrong, every sentence said (up to 25) the
       same; for one with nothing wrong, what the checker made of it listed and compared.
       Seven times the Rust's time for the whole checker when first measured; 5.8 since it
       was looked into on the 31st (2.7 seconds of 6.1 are reading each file with its
       other files; the checking itself is some eight times the Rust's).
   - **B. Instructions** (5,200 lines: `lower.rs` 3,195, `code.rs` 920, `image.rs` 849,
     `pure.rs` 208). *Done when:* a program's made-ready image is the same bytes from both
     compilers. Laid out on 30 December 2026 from a reading of the four files, in seven
     pieces, each held before the next is begun:
     - B1, the image's bytes without instructions (`image.rs`'s writer, 450 lines): what
       the checker made, written as the image writes it: records, choices, functions,
       `let`s, the app, the files. *Held by:* the bytes of `image::to_bytes` of what
       `bravo::check_with` gives, the same from both, on every program. It settles every
       table of numbers the image has (sorts, sums, Theos's own words, values, places,
       instructions), which the later pieces all write with. **Done 31 December 2026**
       (`compiler_image.bravo`, 387 lines; the same bytes on the first run; 24,830
       programs: every made-up program of values, lines and apps with nothing wrong
       and all 270 right programs in the repository; 120 mistakes planted, 97 found by the three
       checks, 21 in what writes places to change, questions and tries, which nothing
       in this piece's image can hold yet, two no mistakes).
     - B2, what's asked of a function before its instructions are made (750 lines:
       `pure.rs`; in `lower.rs`, what a function changes, whether it's small enough to be
       put where it's called and how much room that needs, the kind of what a value
       gives, whether working a value out does anything). *Held by:* a listing, a line a
       function and a line a value. **Done 31 December 2026**
       (`compiler_asked.bravo`, 1,553 lines; the sub-languages' file says which words
       wait, and the Rust's twenty-eight questions can be reached from outside; the
       same on the first run, for every right program the three checks try, 35,778 now,
       and for the 67 sums; 160 mistakes planted, 135 found at first, eleven more once
       four things they showed were tried, ten no mistakes, four turned down).
     - B3, values into instructions, for a program made to be stepped through (850
       lines). *Held by:* a new listing of a function's instructions with their lines,
       trees and places, on functions with no loops or branches. (Made for stepping, a
       program has no function put where it's called, no text or list kept among the
       constants, no record's fields kept in places through a loop: the plainest
       instructions there are, and the Rust makes them already.) **Done 31 December
       2026** (`compiler_steps.bravo`, 1,343 lines: a function's instructions as rows of
       numbers, one table saying what each of the 78 kinds holds; every case of the
       Rust's `value` in its order, and the plainest statements, since a value has to
       stand somewhere; the same on the first run; held on every function made of
       those statements in every right program the checks try, 719,273 functions in 51,706 programs;
       200 mistakes planted: 136 found at first, fourteen more once what they
       showed was tried, 23 a number nothing reads, 22 guards that can't be otherwise,
       five for the pieces to come).
     - B4, statements, the same way (450 lines), and B5, questions, `together`, an app's
       state, window and what its things do (350 lines). **Done 31 December 2026**
       (`compiler_body.bravo`, 982 lines: which way to go as jumps, the five loops,
       `when`, `try` with lines under it, what a `leave`, a `skip` and a `return` close on
       their way out, the questions' own instructions, the window's things).
     - B6, the tables beside the instructions (the kind each leaves, what each reads) and
       the instructions' bytes (200 lines). **Done 31 December 2026** (in
       `compiler_image.bravo`, 733 lines now: a program's whole image).
     - B7, what stepping turns off (650 lines): texts and lists kept among the constants, a
       record's fields kept in places through a loop, small functions put where they're
       called. **Done 31 December 2026** (`compiler_inline.bravo`, 631 lines).
       *All four held by:* whole images, made to be stepped through and as Theos is built
       with, the same bytes: 63,797 programs with nothing wrong (every one in the
       repository; 12,000 made for what only this stage does), each both ways; the same
       the first time each was run, but for one byte. **So this stage is done.** From a
       program's text to its image, 5.4 times the Rust's time. 430 mistakes planted.
     What to watch, found in the reading: the image's thirteenth byte says which
     processor made it (handed in, not found out); nothing is sorted or hashed, but four
     lists are in the order things were first met and must stay so; a function is lowered
     twice where it has others put into it, and the second time has less room, so the
     answer can differ; the image's numbers for sums aren't in the order `code.rs` says
     them after the forty-fifth; the checker in Bravo numbers its sorts one above the
     image's and its values differently, and has no "taken" value, which only this stage
     makes. The image's reader (150 lines) isn't needed until a program made on Theos is
     started there (step 2).
   - **C. Machine code** (7,800 lines: `native.rs` 5,647, `x64.rs` 1,193, `arm64.rs` 939).
     **Done 31 December 2026**, all seven pieces: 8,038 lines in Bravo (`compiler_code`,
     `compiler_arm`, `compiler_pc`, `compiler_asm`, `compiler_flow`, `compiler_keep`,
     `compiler_make`, `compiler_native`); every program's image with its machine code, for
     both kinds of processor, the Rust's to the byte, each piece the first time it was
     compared; 1,538 mistakes planted in its eight files, 1,350 found. Laid out before it was begun as
     seven pieces, by what each needs of those before it, each to be held as stage B's were
     (the Rust's own answers listed beside the part's, for every program there is to try):
     - C1, ARM's instructions (900 lines): the 90 things `native.rs` asks of a processor
       (`Asm`: a sum that says if it ran over, a load, a jump to a place not yet known, a
       call for Rust), each written as ARM's 32-bit words, and jumps pointed once their
       ends are known. *Held by:* every one asked with every register and numbers at every
       edge, and long runs of them picked by chance with jumps among them: the same bytes.
       It needs nothing else, and what it's asked is a list of numbers, so it's the first.
     - C2, a PC's instructions (1,200 lines), the same way: their lengths differ and short
       and long jumps with them.
     - C3, what an instruction reads and writes, and what's still wanted at each
       (`native.rs`, 1,254 to 2,100: `uses`, `reads`, `puts`, `liveness`, `assigned`,
       `loops`; some 850 lines). *Held by:* the rows it works out for every function.
     - C4, what each place is sure to hold at each instruction (`follow`, 280 lines), the
       same way. A slip here is a wrong answer from a program and not a slow one.
     - C5, values kept in registers, and sums and comparisons (`Maker`, 2,453 to 3,610: some
       1,150 lines). *Held by:* from here on, the machine code itself: a function made of
       nothing not yet written is the same bytes, as stage B's third piece was held.
     - C6, lists, records, texts, calls and giving back (`one` and what it uses, 1,400
       lines).
     - C7, the pieces every function shares, the ways out, a whole program (`shared`,
       `chunk_code`, `make`; 700 lines), and then a program's text to its kept machine code
       in one go.
     *Done when* (and it is): the same bytes for a PC and for ARM; and **the compiler compiles itself**:
     the Bravo compiler, compiled by the Rust one, compiles its own source into the same
     bytes that the Rust one made of it. From then on the Rust compiler is the reference
     kept in `tools/bravotest`, as every moved part's Rust is, and no longer what builds
     Theos.
   - Not part of this step: what a running program rests on (`run.rs` 4,664, `kit.rs`
     1,421, `keep.rs`, `cores.rs`, the sub-languages' words). That's step 5.
2. **Theos rebuilds its own Bravo parts, on itself.** Today the parts are compiled on
   Linux (`build.rs`, `bravoc`) and their machine code is inside the kernel's file. Theos
   carries their sources on its stick (`boot/source/`), the Terminal has `build`, which
   compiles what changed with the compiler of step 1 and keeps the result beside the
   kernel, and Theos starts with the newest parts that pass their checks (and with the
   ones in the kernel's file if those are newer or the others don't pass: no change made
   on Theos can stop it starting). *Done when:* a part's source is changed on a laptop
   running Theos, `build` is typed, and after a restart Theos runs the changed part, with
   no other computer involved. *Held by:* a walk in the test machine that does exactly
   that, and a second that breaks a part and sees Theos start anyway. **This is the first
   point at which Theos sustains itself, for the 86,000 lines that are Bravo, and it
   doesn't wait for the Rust to be gone.** **First version done 31 December 2026**
   (`src/own.rs`; "a part changed, built and used on the computer it runs on" in
   docs/development.md): all of that, for the 45 parts the kernel asks by name,
   off until the person allows it; **since 1 January 2027 compiled by the compiler of step 1**,
   itself one of the parts that can be changed, and the Rust one gone from the kernel. **The
   same day**: the parts the apps carry (the PDF reader's two and the films'), so 48; what's
   kept sealed with a key of the computer's own, for Secure Boot's sake; a switch in Settings; a
   part asked before it's used (step 3). **The programs Theos ships since 2 January 2027**
   ("The programs Theos ships, built on Theos", there). Left: the seal tried on a real computer.
3. **The checks run on Theos.** `tools/bravotest` is 28,000 lines of Rust on Linux. The
   language's tests and each part's own checks become programs in Bravo that the
   Terminal runs (`selftest` today), with the files they read (made-up volumes, songs, films,
   fonts) on the stick or made by a Bravo program there. *Done when:* that command on Theos
   runs every check `bravotest` runs, and says the same. First: the language's 1,126 and
   the compiler's own (step 1's), so that step 2's `build` can refuse what doesn't pass. **Begun 1 January 2027** ("a part tried
   on Theos before it's used" in docs/development.md): some 7,800 questions picked from the
   parts' checks, all 147 of the language's programs and those to be turned down, and what people do in
   the programs Theos ships, asked by `build` and `build test`.
   They find 66 of 100 planted mistakes that they weren't picked by ("asked deeper", there). Left:
   the PDF reader's questions, and the checks' own made-up files and references.
4. **Sources kept, compared and carried on Theos.** Writing Theos on Theos needs what git
   gives: what changed, since when, and the way back. A part of Theos in Bravo that keeps
   every saved state of the source tree, shows what differs between two, goes back to one,
   and writes a bundle to a stick that another Theos (or `git` on another system, until
   there's none) takes in. No network is needed for it ("Offline, on purpose" stands).
   *Done when:* a change made on one Theos computer arrives on another by stick with its
   history, and the laptop's stick can be brought up to date from the repository the same
   way. *Held by:* `bravotest history`. **Done 1 January 2027** in the test machine, for the
   sources Theos carries, its parts in Bravo (`src/parts/history*.bravo`, the Terminal's
   `history`; "the history of its sources" in docs/development.md): what's kept is a bundle
   of git's, so `git` on another system reads it, and one made there is taken in on Theos. The
   rest of the sources come as they can be built on Theos.
5. **Bravo with no Rust under it.** A Bravo program today rests on Rust: memory handed out
   and counted, lists, texts and tables made and grown, the words of every sub-language,
   and an interpreter for what machine code doesn't cover. For the kernel to be Bravo,
   Bravo's machine code has to stand by itself:
   - **a.** Every instruction as machine code, on both kinds of processor, so nothing
     falls back to the interpreter. **Begun 1 January 2027**: 616 times left in the largest
     program there is, where it was a million ("what machine code still left to the
     interpreter" in docs/development.md says which kinds).
   - **b.** Memory in Bravo: records, lists, texts and tables made, counted and given back
     by code that is itself Bravo, on an allocator in Bravo. **Begun 2 January 2027**: the
     kernel's allocator for blocks over 4 KiB is Bravo with nothing under it ("the kernel's
     memory handed out by Bravo" in docs/development.md), and records, lists and texts written
     out are made and let go of by machine code itself. Next: texts put together, tables and
     lists of bytes the same way. After that the lists for small blocks (`memory.rs`),
     and the apps' own memory (`tlsf.rs`, in `apps/sdk`).
   - **c.** Words for what only a kernel does, for parts the compiler knows are the
     kernel's: a processor's ports and registers, a device's memory, an interrupt answered,
     a page table written. Checked as everything is; no `unsafe`, but a short list of words
     that only such parts may use.
   - **d.** A start in Bravo: from the boot loader's last instruction to `main`, with a
     stack, with no Rust beneath.
   *Done when:* a kernel that does nothing but start, say so on the serial port and stop is
   built from Bravo alone, on Theos, for a PC and for ARM, and starts in the test machine.
6. **The rest of the Rust, moved** (decided 22 December 2026: "Rust replaced entirely").
   In the order that keeps Theos working at every push, each held to its Rust as the
   parts so far have been (45 of the kernel's, the PDF reader's and the films'): what's inside files and devices' protocols (left: Bluetooth,
   printers, Wi-Fi's handshake, fonts' own tables, PDF pages' instructions); the apps
   (`apps/`, seven programs) and the desktop; the decoders (40,000 lines: pictures, sound,
   films), which need step 5a and the wide instructions of "Speed"; the 3D core; the
   drivers (USB, disks, sound, graphics, network), which need 5c; memory, tasks and
   interrupts last, which need 5b and 5d. *Measure:* lines of Rust left, said in "Where it
   stands" at each checkpoint.
7. **The tools that make a stick, and the boot loader** (8,400 lines: `tools/mkimg` 2,246,
   `loader/` 6,129, with the signing). In Bravo, run on Theos: Theos makes a Theos stick,
   signs its kernel with its owner's key (kept on that computer, as now), and installs.
   *Done when:* a stick made on Theos by Theos starts another computer, Secure Boot on.
8. **The whole build on Theos, and the same bytes.** `build` makes all of Theos from its
   sources: every part, the kernel, the apps, the boot loader, the stick. *Done when:*
   Theos built on Theos from the sources of the Theos that's running is the same bytes as
   the one that's running, twice over (built by the result, the same again), on a PC and
   on a Raspberry Pi; and Rust's tools are needed for nothing.
9. **Quick, and whole to whoever works on it.** With the build Theos's own, the goal's
   measures 3 to 5 are worked on directly: only what changed rebuilt (as `bravotest`
   remembers checks, since 30 December); a part's change running without a restart where
   the part can be swapped; every check and every try on a real computer leaving a result
   in words, read by a tool (`tools/testlog.py` is the first); and one page that says how
   to change, build, check and try any part of Theos, which is all anyone, a person or an
   AI, needs to read before starting.

Smaller things that belong to this road and can be done at any time: the harness that
holds any part to its Rust by a function's name ("The kernel in Bravo", 3), since steps 1
and 6 are made of such checks; `selftest` on Theos saying how long each check took; the
stick's log read on Theos itself.

### The kernel in Bravo

Decided 18 December 2026 ("Decided" above); the first part is done ("Done lately").
([docs/development.md](docs/development.md), "The kernel into Bravo";
[docs/language.md](docs/language.md), "How fast".)

1. **The compiler's next lessons**, in the order the unpacker's profile gives them. Done
   (18 and 19 December): small functions written into their callers; adding to a list,
   `count`, a record's lists read and their items set, in machine code; whole numbers kept
   in registers between instructions and a loop's own through its rounds, which
   instructions read and write where they are; a record's fields' address kept; a record's
   list read for an item or its count where it is; bits by a count written out and
   dividing by a power of two as one instruction; lists of numbers let go of at once.
   Measured and not built: a loop's checks made once before it (2%), a list's count kept
   in a register through a loop (3%); and (19 December) an outer loop's values left in
   their registers through an inner loop (no change: the inner loop then runs short of
   registers and reloads its own each round), and the "whole number" byte written only
   where memory may not say so already (unsound as tried: a value kept in a register hasn't
   reached memory; it needs every frame to start its whole-number names as 0, about 4%).
   The unpacker's profile now (machine code only, Pi 4): 21% of samples on loads from the
   frame (a record's and a list's address read again for each use, values reloaded at loop
   edges), 4.6% stores, 4.3% "whole number" bytes, 3.4% the round counter, 3.6% kind checks.
   What would help, in order: a record's fields and a list's address kept in registers
   through a loop; on ARM, the ten registers kept for the caller (x19 to x28) used as well
   (the PC has no more to give); the round counter in a register. Next for the compiler, with lists of bytes and of
   16- and 32-bit numbers done (2): registers for a whole function, and numbers (not only
   whole numbers) kept. Done (20 December, from the parts): ways back to the interpreter
   sharing their code, small functions written in at most three times outside loops, a
   call from Rust keeping its room, and records, lists, cases and constants made by Rust
   for machine code (`native::help`): half the machine code, the EDID reader a third
   quicker. Then (20 December, last) calls whose answer is a record, records added to
   lists, comparisons and `min`/`max`/`abs` of functions' answers, room made in working
   places, places nothing writes known to hold nothing, Rust letting go and growing lists
   for machine code, identical give-backs shared, and a way in only for three or more: the
   EDID reader twice as quick again. Left: a value handed to a function written in is still
   copied (needs which names are read again). Then (20 December, after) a record's fields
   held by a loop with one way out, steps written out known, kind checks and field reads an
   instruction shorter: the unpacker 7 times Rust to 6. Then (20 December, last of all)
   measured, on the fuzzy matching: Bravo's words that only work a value out and the words
   on texts done for machine code by `help`, their parts worked out first and their answers'
   kinds known, took trips back to the interpreter from 900,000 to 320,000 and the time not
   at all; typing a key got 5% slower, so they were taken out, but for the kinds of `data`'s
   and `machine`'s answers and a minus sign's numbers as constants. Then (20 December,
   night) values measured as the kernel runs them: lists made empty start with room for
   eight, and a call's places are made and let go of in one sweep (the fuzzy matching 10%
   quicker, the EDID reader 12%). Measured and not built: a list's count and items in one
   piece of memory (at most half of the fuzzy matching's quarter in memory, and all of
   machine code's list reading changed). (A record's are in one piece since 31 December, and
   a case's: they're never more or fewer, so nothing of a list's had to change.) Next: the machine code itself, and texts compared
   in it.
   Measured each time on the unpacker against Rust (`bravotest engine`: 6.6 times slower
   now); parts move once it's within a little of Rust.
2. **What a kernel needs of the language**: numbers of an exact size as types of their own
   (`byte`, `int32`, `array 16 of byte`) and a list of bytes a byte each. Done (19
   December): `list of byte`, a byte each (`byte` only as a list's items; read, a whole
   number; put in, checked), which took the unpacker from 10 times Rust to 7; and lists of
   16- and 32-bit numbers (`list of int16`, `list of int32`), the unpacker's code tables in
   them 7% quicker. Next: `array N of T` (a fixed size, no count kept), `uint32`. Then, under the language's checks, a device's memory and its interrupts
   handed to the code that drives it.
3. **The parts, easiest first**, each exact against the Rust: first those where speed
   doesn't matter, then the engines that only work bytes and numbers out (deflate, PNG,
   zstd, JPEG, the check sums) once Bravo is as quick, then the file systems, then the
   drivers, and the core (memory, interrupts, the cores' work) last. Done (19 December): the
   way in (parts made ready when the kernel is built, `src/parts.rs`), the EDID reader, and
   the alarms (with the Clock sharing their file; the machine code carried once). Looked at
   and left for later: the Settings.txt reader, which is mostly glue round a Rust structure's 75
   fields, each checked against a Rust table, until the settings themselves are Bravo's.
   Then (20 December) the holidays, daylight saving, the towns and the sun and the moon
   (`dates.bravo`, `sky.bravo`), and the keys with the 40 keyboard layouts (`keys.bravo`,
   `layouts.bravo`), and the SMBIOS reader (`smbios.bravo`). Then (20 December, last)
   Later.txt, People.txt, contacts, the sensor chips, the battery's figures and spelling's
   suggestions (`later.bravo`, `people.bravo`, `contacts.bravo`, `hwmon.bravo`,
   `battery.bravo`, `spell.bravo`), with `parts::ask` for the kernel and `call::PART` for
   apps. Then (20 December, later still) the fuzzy matching, the search's ranking, Notes,
   the Calendar, the processor's and thermal packages with the cooling decisions, and the
   brightness levels (`fuzzy.bravo`, `search.bravo`, `notes.bravo`, `calendar.bravo`,
   `processor.bravo`, `thermal.bravo`, `brightness.bravo`). Then (20 December, last of all)
   the firmware's devices and ACPI tables, the network's words, email's headers and the
   settings (`devices.bravo`, `tables.bravo`, `network.bravo`, `mail.bravo`,
   `settings.bravo`). Next, the bigger pieces, in this order (taken on 20 December, night):
   values (done), the Notes, Contacts and Calendar windows as Bravo apps (done), the
   spreadsheet's formulas (done, 21 December), songs', videos' and photos' tags (done, 21
   December), the FAT and exFAT readers (reading done, 21 December; the writing too, that
   night; left: exFAT's health check), and the ACPI interpreter
   (done, 21 December). The ACPI part, left: its speed (about 10 times the Rust on the
   middle machine since the compiler's work of 21 December; 20 to 55 before; a hardware
   loop gets through 3.8% of the Rust's rounds, which was written here as 2%, the
   interpreter alone's figure, measured by mistake without machine code): the compiler's
   work ("What I'd do next", 2).
   The FAT part, left: listing is 5 to 6.6 times the Rust (7 to 9 µs an entry), mostly in
   making each entry's record and name; a value handed to a function written in is still
   copied. The tags part, left: its machine code (763 KB on ARM, the most of any part: the
   compiler's work) and its speed (27 times the Rust, 0.44 ms a song; profiled on 22
   December: machine code is a tenth of it. A song is asked for a piece at a time, 3 to 9
   askings for most and 67 for a WAV file of many chunks, each asking read again from the
   file's start with every piece so far looked through for each one wanted, and each
   ending in a failure whose words are then split to find the place and length wanted. The
   place wanted kept in the reading's own state, and the reading taken up where it left
   off, would take most of it away; it's a change to every reader in the part. Three
   loops that copied bytes one at a time copy them at once now.) In the kernel and the
   apps the asking also copies every piece so far each time (Rust's own values made into
   Bravo's): a part's values kept as they are between askings is the compiler's list's
   second item. The formula engine, left: its speed (12 times Rust after
   an edit, 30 the first time): a number for each function name
   given as the formula is read, to dispatch on (it goes through up to 270 names now), and
   formulas read by their bytes rather than a text a letter; machine code covers 75% of it
   but gains little, the time being in texts, tables and records. Left in Rust for now:
   the EDID reader's Rust, which answers if the part can't, until a real PC's log shows the
   part reading its monitors.
   Then the next five, by size (taken on 21 December, night), each held to the Rust it
   replaces: (a) the file systems (9,400 lines of Rust): FAT's and exFAT's writing (done
   that night), NTFS's reading (22 December, taken first as the hardest), ext2/3/4's
   reading and then its writing (both that day), then partition tables, HFS+'s reading
   (its writing was taken out on 22 December), CDs and UDF (all done, 24 December, each from
   end to end: a part reads the drive itself now, `fs/told.rs`). NTFS's own reading of
   blocks moved the same way that night, Linux's drives, written too, the next morning, and
   FAT's and exFAT's that afternoon, its health check with them, BitLocker's unlocking and
   audio CDs on 25 December: (a) is done, but for BitLocker's speed (a whole run of sectors
   opened by one word, the diffuser's sums by machine code: reading is half as quick as the
   Rust's, a fifth with the diffuser); (b) the PDF reader's file structure, its locks and saving (done,
   24 December, night; left: drawing a page, with its fonts and pictures, about 4,100 lines,
   of which fax pictures are done (25 December, evening: 266 lines) and the other
   packings a stream comes in (that night: 241 lines; pages took 1.4 times as long to
   draw for it, nearly all of that one very big picture; 1.27 times since the compiler
   kept lists of bytes in registers, 26 December); and a page's colour functions (27
   December: 333 lines; the same bits in numbers of 32 bits, with a word of `machine` that
   rounds to them and the mathematics core's 32-bit power, sine, cosine and logarithms as
   words of `maths`; a calculated function's text is read by the program's own reader of
   things, so the page's lexer in Rust wasn't needed); and Type 1 fonts (27 December, late
   afternoon: 433 lines; a font unscrambled, its letters' programs run, every width and
   outline the same bits on 72 real fonts and 600 made up; a font is read in 10.5
   thousandths of a second where the Rust took 1.9 (not 39, as was said until that evening),
   which the next work on the machine code is measured by); and what every font's
   dictionary says (28 December: which letter a code means and what it's called, with
   the names of letters with accents the Rust lacked, widths, a two-byte font's codes,
   a drawn font's drawings: 696 lines became 453, and the 150 that cut a TrueType font
   down for a new PDF became a part of Theos's own). Left of the fonts: reading a
   TrueType, OpenType or compact font's own tables and outlines, which is Theos's font
   reader for everything it draws (`src/fontfile`, about 2,300 lines), not the PDF
   reader's alone; then the page's instructions themselves last, and writing new PDFs,
   480); (c) Settings,
   then Files, as Bravo apps (about 2,100 lines each): what's on Settings' pages is a
   part's since 25 December (1,180 lines of the window's 2,124; left there: what a press
   changes, the drawing, and its becoming an app of its own, which waits for permissions;
   then Files, the same way that night: what its window draws and what a press lands
   on, 650 of its 2,147 lines; what Files does with folders, copies, ZIPs, locks and the
   vault is still Rust, 1,400 lines of it, and moves with the storage it works on); (d)
   the devices' protocols (keyboards', mice's, touchpads' and controllers' reports done,
   24 December; left:
   Bluetooth, printers found and their jobs, Wi-Fi's handshake); (e) what's inside
   films' and songs' files (about 3,700 lines): unpacking, not decoding. Begun 26
   December: the program, the one piece of Rust that asks it and the check, with MP4 and
   MOV (584 lines), then MKV and WebM that evening (595), then AVI on 27 December
   (331), then on 30 December the sound files (Ogg and Ogg films, FLAC, MP3, AAC, WAV
   and AIFF, CAF, AMR: 1,509) and the MPEG streams (832): all of it. Left: a camera's
   unpacked sound handed over a chunk at a time, and a word that joins part of one row
   onto another (a transport stream's pictures are put together 184 bytes at a time). After those (22 December: Rust replaced entirely, "Decided"):
   the decoders (40,000 lines), the 3D core, the desktop, memory and interrupts. The NTFS
   part, left: listing a folder takes 3.6 times the Rust's time (5 millionths of a
   second a name: a list of bytes, a text and a record made by Rust for each), a block of the index is copied once to have its
   fix-ups undone (a name's last use handed over, not shared, would save it), and its
   unpacker (LZNT1) is still Rust. The Linux part, left: listing a folder takes four
   times the Rust's time (14 ms for 2,500 names), for the same reason as NTFS's, and a very long ext3 file's
   block maps two and a half times (38 ms for a file of 4 GB); a volume's journal still
   isn't read, as before. The ext writing part, left: its speed (three times the Rust
   writer's working out: checksums at 60 MB a second, a folder's blocks searched a byte at
   a time; a table written outside the functions is fetched through the interpreter
   unless a function takes it into a name first), and its machine code (650 KB on ARM). The
   FAT family's, left: a folder's listing takes 5 to 6.5 times the Rust's time (10 ms for a
   thousand names), and a thousand files made in one exFAT folder twice its time.
   **Two things that would shorten every move** (found on 23 December, going over where
   the time of moving a piece goes; the first built on 30 December, "Done lately"): the checks rerun only for what
   changed (each check's result remembered against a fingerprint of the files it reads:
   the whole of `bravotest` is 25 minutes on this Raspberry Pi 4, most of it the file
   systems' volumes, and a change to one part reruns all of it); and one harness for holding any part to its
   Rust (a function's name, values made for it, both asked, the answers compared and the
   first difference shown), where each part so far has had its own written.
4. **Bravo's compiler written in Bravo**, so Theos builds itself on itself. (The first
   step of "Theos building itself", above, where it's laid out and tracked.)
5. **Bravo programs kept apart by the language**: a call into Theos is a plain call, with no
   switch of page tables, for programs the compiler has checked; Rust apps keep the
   processor's protection.

### Graphics and the screen

1. **The graphics chip doing the drawing.** The 3D core and the desktop are drawn by the
   processor today; running Steam's games natively rests on this
   ([docs/graphics.md](docs/graphics.md), [docs/3d-graphics.md](docs/3d-graphics.md)).
   **Begun** (15 December): on Intel's Ivy Bridge the chip fills in the 3D stage's scenes
   (solid and see-through things, labels, shadows on a table), checked against a player of
   the chip's commands; **works on the E6530** (19 December): at the fastest clock, which
   it now asks for while 3D jobs come, the chip draws a picture in 5.6 ms (17.2 before),
   and copying it back, 10.4 ms, is the largest part left: the colours (6.3 MB at that
   size) and, with shadows or contact shading, the depths, which are un-tiled into a buffer
   of Theos's own and then copied again into the app (the app's memory isn't in one piece).
   The processor finishes each picture (the lamp's shadows, the samples made pixels, contact
   shading), so it needs them back until those are the chip's own programs too. A first
   step: the depths un-tiled straight into the app's memory, a piece at a time (one 6.3 MB
   copy fewer; only the E6530 can say what that's worth). Next, in order: the picture and its depths kept in the chip's
   memory instead of copied, with the chip's own four samples a pixel and smaller copies of
   pictures; the stage's shaders as the chip's own programs (an assembler checked by the
   same player), so chrome and water go to the chip too; the desktop's windows as layers
   the chip puts together; other chips (Sandy Bridge, and Haswell onwards, need their own
   states; NVIDIA and AMD 3D is much further off, their newer cards needing the makers'
   signed firmware).
   **Every maker's chips** (asked for on 23 December; where each stands and the order are
   in [docs/graphics.md](docs/graphics.md)): first the part they all need, shaders written
   in Bravo and compiled for each chip, and one way in under the 3D core for any maker's
   driver, each held to the processor's picture. **Its first stage is done** (23 December,
   afternoon; "Done lately"): a shader written in Bravo, the instructions it's made into, and
   the processor working them out, the lit shader's picture the same as the Rust one's
   bit for bit. **Its second is done for ARM processors** (later that afternoon): a code
   maker written in Bravo makes the processor's own code from the instructions, four
   dots at a time, the same bits (0.79 to 1.35 times the Rust shader's time, from 1.4 to
   3.3), **and for a PC's** (that evening; right on a real PC, 1 to 1.5 times the Rust
   shader's time there). Left of the part, in order: Theos's own shaders made ahead, when
   Theos is built; the other nineteen shaders written in Bravo; what's carried chosen by the
   shader's own corners (a mesh's corner is all a shader can be handed now); how fast a
   carried number changes from dot to dot (what a picture's smaller copies are chosen
   by); a shader made over for what it's given for a drawing (a branch on something
   given decided once, not for every dot); and the way in for a chip's driver. Then Intel further, AMD from the Steam
   Deck, NVIDIA through its firmware (the RTX 3080, and the road to the Spark laptops),
   the Raspberry Pi's, and virtio-gpu in the test machine. Theos now says of each chip it
   finds what it does with it and what's in the way of more (the log's `gpu:` lines,
   Settings > Display).
2. **Smooth frames**: variable refresh rates and frames paced to the screen, for games.
3. **Dithering where Theos rounds down**: on the display chip for 6-bit laptop panels, and
   sound's last step to 16 bits (for quality, not speed).

The drivers, stage by stage (NVIDIA, Intel, two screens, sound to monitors):
[docs/graphics.md](docs/graphics.md).

### Speed: every core, wide instructions, smaller numbers

1. **Wide instructions in the hot loops**: AVX2 and NEON in the 3D core and the video
   decoders. Begun with the cipher: four blocks at a time on every core took locking from
   121 MB/s to 420 MB/s on a Pi 4.
2. **Four at once, correctly rounded**: `sinf`, `cosf`, `expf` and `logf` for four numbers
   at a time in the vector registers, giving the very bits the one-at-a-time functions give
   (checked on every input), for the 3D core's, the pictures' and the sound's loops.
3. **The ray tracer's tree of boxes in fewer bits**: each box kept as small steps within its
   parent's (8 or 16 bits instead of six 32-bit floats), as fast ray tracers do. Worth it
   only where the tree is bigger than the caches, so measured first on a model of hundreds
   of thousands of triangles.
4. **8-bit sums with dot-product instructions** (a Pi 5's Cortex-A76, Intel and AMD with
   VNNI), for the 3D core and the voice: none of the computers at hand has them, so it
   waits for one that can be measured.

5. **Dividing by a number written out, as a multiplication** (seen in a Linux folder's
   listing on 22 December 2026: six divisions a file, for its date, each twenty to ninety
   of the processor's cycles where a multiplication and a shift take five).

6. **The processor's wide registers in Bravo's machine code** (asked for on 26 December
   2026, to be planned; after the three pieces in hand). Every PC and ARM processor Theos
   runs on has registers of 128 bits that hold sixteen bytes, or four numbers, and work on
   all of them in one instruction; Theos's Rust uses them (the mathematics core, the
   pictures, the sound), Bravo's machine code doesn't. A whole number of 128 bits
   wouldn't be quicker: it's many small things at once that is. The plan, a step at a
   time, each kept only if it measures better on both processors:
   (a) words of `machine` for a stretch of bytes at once, where a loop does the same to
   every byte: one list's bytes added to another, bytes added again from further back
   (what unpacking does), two stretches summed or XORed byte by byte (a picture's rows put
   back, a cipher's blocks), a byte looked for; each a few instructions of the processor's
   for sixteen bytes, with the byte-at-a-time loop for what's left over, and held to that
   loop byte for byte;
   (b) the same for four numbers at once (`f4`, as the mathematics core has it), for the
   shaders written in Bravo first, where the code makers are written in Bravo already;
   (c) only then, loops the compiler widens by itself, which is the hard way and wins
   least where (a) and (b) have been used;
   (d) the 256-bit registers newer PCs have (AVX2), where a computer says it has them
   (`Ctx::can`), measured on the E6530 and a Steam Deck before anything relies on it.

7. **The ARM kernel reading four numbers in one go** (found on 27 December 2026, in the
   listening network's sums). Theos's kernel for 64-bit ARM is built for Rust's bare-metal
   target, whose rule is that nothing is read across a boundary; so a vector register loaded
   from a place the compiler can't show to be a boundary of sixteen bytes is put together a
   byte at a time, some forty instructions for one. The network's sums were five times
   slower for it (4.0 s where 0.73 s does) until what they read was kept on boundaries. The
   same holds for everything else in the ARM kernel and its apps that reads that way: the 3D
   core's filters, the photo and sound tools, the video decoders, most likely the voice. To
   put right at once: build the ARM kernel and apps allowed to read across boundaries (Theos
   runs with the alignment check off), after looking at every place that reads devices'
   memory other than a register at a time, since that memory does fault; tried in the test
   machine and then on a real Pi. Not the PC's kernel, which never had the rule.

8. **A sub-language's word reached quickly from machine code** (27 December 2026). A word
   that isn't the compiler's own code is found by its name, as text, every time it's used:
   about half a millionth of a second. `signed(bytes, place, 2)` takes 640 thousand-
   millionths of a second that way where `unsigned`, which the compiler makes code for,
   takes 20 (the dictation's ear reads its samples with `unsigned` for it and brings them
   down itself). The PDF colour functions are 30 to 45 times slower than they were in Rust,
   nearly all of it this: every sum rounded to 32 bits is such a word (`single`), and so are
   the 32-bit sine and power. To do: words reached by a number worked out when the program
   is made ready, not by name; and the commonest made the compiler's own (`signed`,
   `single`, rounding down). The input devices' part and the file systems use `signed` too.
   **Done of it on 27 December**: `single` is a sum (the afternoon), and `maths`'s 24 words
   of numbers are sums for which machine code calls Rust's function straight, by the word's
   number (the evening): a calculated colour function is 12 times the Rust's now, not 30 to
   45. Left: `signed` and the other words of `machine` that read bytes with the count in a
   name, `finite`, and the words of the other sub-languages, which are still found by name.
   **Done of it on 29 December**: `signed` and `signed_big` are sums too, and every
   `machine` word is reached by its place. Left: the other sub-languages' words by name;
   and what a word asked of Rust costs beyond its name (107 thousand-millionths of a second
   on a Pi 5), which wants the profiler. **Under the profiler, that night**: 78 now (a row
   just as long as what the word is given). The other sub-languages' words are left as
   they are: the counting build finds none of them among what the parts ask most. The
   order from here is what it does find (docs/development.md, "the profiler and the
   counting build"): a list set to `[]` in a place that holds nothing (*done, last thing
   on the 29th*); the end of a
   function whose `when` gives the answer; a number read out of bytes with the count not
   written out, called straight; `contains` of whole numbers; small records and short
   lists made.

Measured and left alone, as they'd gain too little to see: the rest of the ray-traced view's
post-processing, the lamp's shadow map, and the desktop's glass (already 16-bit and
remembered).

### Physics and the mathematics core: what PhysX 5 and Newton do

Looked at 21 December 2026: NVIDIA's PhysX 5 (open source, its GPU code too since 5.6) and
Newton (NVIDIA, Google DeepMind and Disney Research's open engine, 2025, on Warp and
MuJoCo Warp). What Theos has already matches theirs in places: `rigid3` states touching
as one problem (nearest free motion within Coulomb's cone, which is Gauss's principle,
MuJoCo's way too), works in small steps from the last answer (as PhysX's TGS solver and
Box2D's soft step do), keeps tumbling exact (gyroscopic motion, which PhysX lists as a
feature), looks a little ahead for quick things (speculative contacts), and sleeps.
What they have that Theos doesn't, in the order I'd build it, each held to `math::laws`
and to `tools/mathtest` as the rest is:

1. **Joints for doors, wheels and limbs**: a hinge, a slider, a fixed joint and a general
   one (PhysX's D6), each with limits and a motor (a speed to reach with a most force),
   and springs. `rigid3` has a ball joint, a rod and a rope. Each new one is rows in the
   same problem `contact` solves: a limit a row that only pushes one way (as a touching
   point is), a motor a row with a target speed and a bound. The 3D Editor and the games
   want these first.
2. **Ground that isn't a box: triangle meshes and height fields**, and asking the world
   questions (a ray, a swept ball or capsule, what overlaps a shape) for games, the
   Editor and a walking character. Static meshes under the 3D core's four-wide tree of
   boxes (`selftest=rays` already has it); a height field as a grid, its triangles
   made only where something is. Then a character that walks (a capsule swept, steps
   climbed, slopes too steep slid down), which PhysX gives games.
3. **Every core**: groups of bodies that touch each other solved on cores of their own
   (`math::par`; `contact` already sorts bodies into such groups), and the pairs found by
   sweeping and pruning kept from step to step rather than sorted afresh. Then a few
   thousand bodies at 60 a second on a PC.
4. **Chains of bodies in reduced coordinates** (Featherstone's way, PhysX's
   articulations): a ragdoll, a robot arm or a car's suspension as joint angles, so no
   joint ever comes apart, in time linear in the bodies. A loop closed by one ordinary
   joint row, as PhysX does.
5. **Vertex block descent** (Chen and others, 2024; Newton's VBD, and AVBD for rigid
   bodies, 2025): each particle's own small problem solved in turn, colour by colour so
   the cores share it; stiffer cloth and soft things than position-based dynamics at the
   same cost, and stacks of very heavy and very light things that stay put. Tried first on
   `pbd`'s cloth beside the way it is, then on rigid bodies against `rigid3`.
6. **Soft solids from tetrahedra** (PhysX's FEM bodies): a jelly, a tyre, a ball that
   squashes, by finite elements that turn with the material (co-rotational), solved by
   vertex block descent above; the 3D Editor's meshes cut into tetrahedra for it.
7. **Sand, snow and mud by the material point method** (Newton's implicit MPM; MLS-MPM
   for speed): particles carrying the material, a grid to solve on each step. The
   Experiments' sand first; then three dimensions.
8. **Quick small things that mustn't pass through**: the time two shapes would first meet
   found by stepping them together carefully (conservative advancement), for a few bodies
   marked as bullets, beyond the looking ahead every body has now.
9. **Things that break** (PhysX's Blast): a body cut ahead of time into convex pieces
   (Voronoi cells inside its hull), held together by bonds that give under a stress the
   solver already knows, the pieces becoming bodies of their own.
10. **Liquids and smoke in three dimensions**: `pbf` in 3D (the grid of neighbours is
    there) with rigid bodies floating in it both ways, and smoke and fire on a sparse grid
    (PhysX's Flow), `fluid` taken to 3D, for the 3D stage.
11. **Cars**: wheels as rays or swept cylinders with a tyre model (slip to grip), springs
    and an engine, as PhysX's vehicles are, for the games.
12. **Asking backwards** (Newton's differentiable simulation): how much a result changes
    with each setting, worked out through the steps, so a throw can be aimed, a bounce
    tuned to match a film, or a part shaped to land where it should: the 3D Editor's
    "make it land here", as Goal Seek is the spreadsheet's. Forward-mode first (exact and
    cheap for a few settings); then backward for many.
13. **Many worlds at once** (Newton's batched simulation): the same scene with a thousand
    different settings stepped side by side on all cores, to show what each would do
    (the Game Studio testing a level, or the Editor's "what if").

Both engines do their best on a graphics chip (PhysX's 500 kernels, Newton's Warp). Theos's
first step there is the graphics chip doing the drawing (Graphics, 1); physics on it waits
for that, and every item above is worth doing on the processor's cores first.

### Physics and the mathematics core: what UnhobbleX shows

Looked at 21 December 2026 (github.com/villevu/UnhobbleX, MIT licence): not an engine but a
tool that makes the one-core PhysX of games from 2008 to 2012 (Metro, Borderlands 2, Mafia
II, Batman: Arkham, Cryostasis, Mirror's Edge) run on every core, by changing the game's own
PhysX in memory. Its README gives one scene of Metro: Last Light going from 16 frames a
second to 245, and Cryostasis from 11 to 125 (the computer isn't named). Its plain mode keeps
the physics' results what one core gives; its "+" modes do less where nothing shows. It has
no bodies' engine of its own (its small game uses Jolt), no joints, nothing on a graphics
chip. What it shows is *how* to do item 3 above (every core) and what to leave undone, taken
here from its README and the notes in its source, not its code, in the order I'd build them:

1. **Every core, and the answer one core gives, bit for bit.** Its rules: a piece of work
   writes only to its own things (a particle's own place, a chunk's own buffer, the buffers
   put together in the chunks' order); a pass reads the pass before, never what a neighbour
   has just written (Jacobi); and a sum is gathered in the order one core would add it,
   never scattered (for each particle, a list of the pairs it's second in, so its pairs are
   added first to last with nothing atomic and no order changed). For Theos: `math::par`
   under `pbf`, `pbd`, the sand and `contact`'s groups by those three rules, and
   `tools/mathtest` stepping each scene on one core and on two, three and four, the states
   the same byte for byte, with a mistake made on purpose to show the check sees one (it
   has such a switch). Theos's games being the same on a PC and a Pi already rests on the
   real maths' same bits; this keeps it so with cores.
2. **When the cores aren't worth waking.** Its measures: waking its workers costs 50 to 100
   millionths of a second, so work it expects to take under 150 stays on one core, as do
   fewer than 256 particles; the work is handed out by a counter each thread takes the next
   piece from (about 256 particles a piece), heaviest first; a worker spins a third of a
   millisecond, then sleeps, and doesn't spin where there are more threads than cores. For
   Theos: `math::par` measuring its own waking cost when Theos starts (cores in deep idle
   wake more slowly: to be measured on the E6530 and the Pi) and keeping a job smaller than
   that on the core that asked.
3. **Small things at rest cost nothing.** Bodies sleep in Theos; particles, sand and bits
   don't. Its rule for debris and shards: asleep once touching, held up and still for a
   quarter of a second (a step's move under 0.08 of its radius), awake again past a
   slightly larger move (0.10), a knock or a changed pull, and what holds it up looked at
   again every half second to two seconds, each piece at its own moment so they don't all
   ask at once. Its lesson: compare with what was expected before the contact, or gravity
   looks like a knock. And liquid that has lain still (two seconds old, half a second
   still) kept as a surface and stepped no more. For Theos: a sleeping mark per particle in
   `pbf`, the sand and `pbd`, the two bounds apart, a waker waking its neighbours; the pool
   and the beach at rest drawn and not stepped.
4. **Effort that follows the time a frame takes**, where exactness isn't promised (the
   Experiments, a game's dust and cloth; never a game's own bodies, which must be the same
   on every computer). Its cloth does between 0.4 and 0.85 of the passes it was given (never
   under 4): fewer after half a second of late frames, more only after two seconds of early
   ones, and more slowly, so it doesn't flutter. Its own liquid steps 30 times a second, or
   15, within 6 ms, and never steps further than a thirtieth of a second: "below 30 fps the
   fluid runs slower instead of costing more". For Theos: the 3D stage's automatic quality
   (14 December) choosing the passes of cloth and liquid as it chooses the drawing's, by
   the same down-quickly, up-slowly rule, and a longest step.
5. **Tests left out that can't change the answer, and shown so.** A triangle isn't tried if
   its box is more than three radii from the box of the particle's whole move; a shape's
   reach has to count how far the shape itself moves in the step (left out, contacts came
   up 5 to 20 radii away). It ran 929 million tests both ways to the same state. For Theos,
   with item 2 above (meshes and height fields): the same early way out, both movers'
   motion in the bound, and a mode of `mathtest` that does every left-out test anyway and
   compares.
6. **Answers kept from step to step.** In one game nine tenths of the time asking the
   world went on the same box against the same mesh, asked again two or three steps later.
   It keeps exact answers for 64 to 128 steps and works every 64th out again to compare (one
   that differs turns the keeping off). For Theos: what a cell of particles finds in a
   still mesh's tree, kept while the mesh is as it was, with the same now-and-then check.
7. **A liquid's neighbours, the same every run.** Its position-based liquid sorts particles
   into the grid by counting, which keeps each cell in order, so a limit on neighbours (32)
   picks the same ones each time; a particle whose neighbourhood didn't move in the last
   pass isn't worked out again, and one with nothing to put right adds nothing; pushes on a
   floating body are added up body by body after the cores have finished. For `pbf`: the
   limit taken in order, the two ways out, and the ordered sums for item 10 above (bodies
   floating both ways).
8. **A meter.** It shows the frame's time and the physics' share as the game runs. For
   Theos: the Experiments and the Game Studio showing the physics' share of a frame, and
   how much is asleep.

### The voice and the neural engine

1. **The first sound of a reading sooner** (begun 18 December). Next: each layer's edge kept
   from one stretch to the next instead of the margins made again (then a stretch costs
   nothing extra, and slower computers can play early too); the flow a stretch at a time as
   well; and why the same layer took 69 ms in Theos under KVM and 32 ms in the speech tool
   on the same Pi (the overflow checks Theos keeps are a tenth of it, measured on 22
   December; the rest wasn't explained until 27 December, when the listening network's sums
   turned out five times slower in the ARM kernel for the way it reads four numbers: Speed,
   7, which very likely is this too and hasn't been looked at here yet).
2. **The voice quicker still**: the duration predictor's and the flow's remaining steps on
   every core (the spline flow, the grouped convolutions); and Winograd's fewer
   multiplications for the decoder's small kernels (2 to 3 times quicker a layer on ARM in
   the papers, but not the same numbers), only if the speech checks
   (`tools/speechtest/check.py`) hear no difference.
3. **A neural engine in Theos itself** (`src/nn`), beside the maths core, instead of each
   network carrying its own: tensors of any shape kept in 32 or 16 bits; the few operations
   networks are made of (the matrix product, convolution, attention, activations) written
   once, fused and on every core, on the vector layer and 16-bit conversions the 3D core
   uses; each model read once and kept packed in storage (the voice then read in one go,
   about a second sooner on a Pi 4), and shared read-only by every app that uses it, its
   big buffers in 2 MiB pages (apps have 4 KiB ones; Theos's own memory already has the
   biggest); one queue for the cores, with the processor's speed raised while a burst
   runs. The voice would be its first user, then listening and reading a scanned page. The
   matrix product at its centre is also what the 3D core's bulk work (many vertices through
   one matrix) and the photo tools' colour changes are, so they'd share it.

4. **Listening, better** (after 27 December's two versions; a network that has heard more
   than books read aloud was done that afternoon: Moonshine). (a) Tried by a person at a
   real microphone, in a quiet room and a loud one; then the numbers that say what's loud
   set by what that shows, and the rule that says a computer is quick enough for the
   bigger network set by what real PCs take. (b) The writing layers' tables kept two bytes
   to a number and made four as they're read: writing a piece of a word is memory fetched,
   73 MB a piece for the smaller network, and this halves it (and keeps 37 MB less, 77 MB
   for the bigger). (c) Settings saying what Theos listens with, and a switch between the
   quicker network and the more exact. (d) Whether something was said, by a network made
   for that question (a few hundred thousand numbers) in place of the first network (9.8
   million), which is kept for it today. (e) The newer Moonshine that writes while it's
   still being spoken to (MIT; another shape of network). (f) The first word of a saying,
   which is the likeliest to be wrong: more of the room's sound before it. (g) Other
   languages: Moonshine's other languages aren't under an open licence; Whisper's are.

### Power: doing less where nobody would notice

1. **Sound in deep buffers**: when no one is waiting on the sound (a song with the screen
   asleep or its app minimised, a reading aloud), pieces of a second or more instead of a
   tenth, so the processor wakes a tenth as often (Android plays media in buffers of 100 ms
   or more to save power); and the sound chip powered down after a few seconds of silence.
   Measurable in the test machine (wake-ups a minute) before any hardware.
2. **Waking by deadline with windows open**: each app saying when it next needs to change,
   and slow animations (a clock's second hand, a glow) drawn at the rate they need, not the
   screen's.
3. **Colour cycling** for screensavers and still scenes: one picture of palette numbers and
   a palette that changes over time, so water runs and the sky goes from day to dusk
   without a pixel redrawn (as Mark Ferrari's scenes did in the 1990s). In software, a
   picture costs one table look-up a pixel instead of a simulation; on Intel graphics the
   main plane can show 8-bit palette pixels itself, and Theos already writes that palette
   (Night light), so an animated screensaver would cost the processor 256 colours a frame
   and let it sleep.
4. **A backlight that follows the picture** (as Intel's DPST does): on a laptop, the
   backlight dimmed a little and the picture's values raised to match wherever nothing
   would clip, changing too slowly to be seen. The backlight is a laptop's largest single
   draw (Intel claims up to 70% of its power saved on films); Ivy Bridge has the histogram
   hardware.
5. **Panel Self Refresh** on laptop screens that have it (eDP 1.3 and later; Intel since Ivy
   Bridge): with the picture still, the panel shows its own copy and the graphics link and
   the memory reads behind it rest.

### Learning, where it measures better

1. **A learned read-ahead at start**: Theos notes which parts of the disk each start reads,
   in order, and reads them in one sweep the next time (as Windows' prefetch does):
   statistics, not a network; a quicker start on slow disks and sticks.
2. **Small neural predictors in the system** (as LinnOS predicts slow disk reads with a
   three-layer network): first, how long a core will be idle, to choose how deeply it
   sleeps; each kept only where, on the computer itself, it measures better than the rule
   it would replace, and run on the neural engine ("The voice and the neural engine", 3).
3. **Learning in Bravo's compiler** (as Google's MLGO does for LLVM's inlining: 3 to 7%
   smaller code): once the compiler optimises at all.

### Safety and privacy

1. **Permissions for each app**: an app reaches only what it was given (its own folder, a
   file the person picked, the camera when asked). This also finishes the per-person side
   of locking, and lets an app open a locked file itself.
2. **Locking**, in order ([docs/encryption.md](docs/encryption.md)): locked folders that stay
   folders and open in place; a person's own things under the passphrase they sign in
   with; Theos's storage partition; the whole drive, asked for by the loader; the security
   chip (TPM 2.0) as a way in, which is what makes a short PIN safe; a recovery code for
   whoever asks for one; a file locked for someone else, with an established scheme and a
   post-quantum one together.
3. **PCID** where the processor has it (the E6530's has), so isolation's switches don't empty
   the address cache; then **SMAP** (Broadwell, 2014, and newer).
4. **A Secure Boot try** with the signed image.
5. **The check of this computer's safety steps on the Raspberry Pi** (its own registers).

### Devices and storage

1. **Storage that checks itself and can go back in time**: a check sum on everything
   written, so a failing drive is caught and not believed, and snapshots, so any file can
   be had back as it was on another day, beside the locking
   ([docs/storage-plans.md](docs/storage-plans.md), which also has writing to Windows
   drives, a mirror for Theos storage and more).
2. **The vault, next**: a file opened without being taken out (read from the vault as it's
   shown, which is also what locked folders that open in place need); several things put
   in or taken out at once; a vault on a USB drive; a check of the whole vault against its
   hashes, now and then; quicker packing than deflate.
3. **More devices with their own interrupts**: the Realtek network card, Intel Wi-Fi, SATA
   and NVMe; devices without MSI (USB 2's EHCI, older sound chips) through the firmware's
   interrupt routes; the Raspberry Pi's PCI Express interrupts.

Hardware, stage by stage: [docs/hardware.md](docs/hardware.md).

### How it feels: what's slow to a person

Asked on 22 December 2026: what feels bad or slow to a person, and how to put it right. What
the measurements and the code say (nobody has sat down and timed Theos with a stopwatch
on a real computer yet, which is the first thing on the list):

1. **A measure of how it feels, on the real computer** (done, 23 December): how long each
   picture takes (the usual and the worst), from a key or a click to the screen, the
   longest Theos didn't look and what that went on, an app's opening, each search; in the
   log each minute and as each long turn happens, in Settings > This PC and as a step of
   "Check this computer". On a Pi 4's processor: 7 ms a picture, 12 to 15 with the
   Applications menu open (65 to 77 at worst). I first wrote 27 and 241 for the menu and
   called its glass the first thing a person would feel: that was the test machine
   waiting on its SD card, not Theos. What it says on the E6530 and the Ryzen PC is the
   next thing to read.
2. **The kernel built without overflow checks, tried and timed** (done that night, on the
   Pi's own processor with the kernel as shipped): the voice and a blur were about a tenth
   quicker, and what runs Bravo a third to a half slower, so the checks stay, and it was
   not the cheap, broad gain I'd thought it might be.
3. **Nothing long on the core that reads the mouse** (looked for, 23 December, and not
   found): what held the desktop up at start early in December has been moved since. On a
   Pi 4's processor nothing takes that core longer than a tenth of a second: not the
   start, with photos and a full library, not opening any of sixteen apps, not the
   Applications menu or a search. Apps that run separately show their first picture in
   0.10 to 0.17 s with four cores (Discover half a second, the one to look at). Left: the
   pointer is still moved by that core's loop, so a long turn, if one comes, holds it;
   and a copy in the background does half a megabyte a turn whatever the drive's speed,
   which may be long on a slow stick (not measured).
4. **Films on a PC**: a 1,080-line film got 19 to 24 of its 24 pictures a second on the
   E6530 and stuttered (9 December; its tile columns go to several cores since, and no
   log from there has shown the film again). The PC's decoders still do their filters and
   transforms a number at a time: wide instructions there.
5. **The voice's first word**: about two seconds of quiet before a reading starts on a slow
   processor (The voice, 1).
6. **What moved to Bravo and is felt**: a search of 5,000 names takes 106 ms a key (20 in
   Rust), a workbook's 599 formulas 103 ms the first time (4 in Rust). The compiler
   before more of what runs often moves (What I'd do next, 2). Measured again on 28
   December, every part: the workbook 94 ms the first time and 39 after each edit, a
   scanned page of a PDF 356 ms (123 in Rust), 10,000 songs' tags three seconds the first
   time (a tenth of one), a locked Windows drive read at half its speed; the search as it
   was. The workbook's time is texts compared a letter at a time, each one asked of Rust:
   the compiler's next lesson. **Done before that morning was out**: the workbook 64 ms
   the first time and 31 after each edit; a scanned page 127 ms.
7. **Drawing by the processor on every PC**: dragging and scrolling on a 4K screen, and
   tearing; 3D in a small window at 24 ms a picture on a Pi. A graphics chip doing it
   (Graphics, 1; the Steam Deck's is the one to begin with).
8. **The first tap on a touch screen's taskbar did nothing** (found and put right, 23
   December, while the Steam Deck's touches were being turned): the taskbar made room for
   its keyboard button the moment the screen was first touched, and so moved out from
   under that tap. The button comes when the touch is over now.
9. **A film that doesn't say how long it lasts shows black in Videos** (found 26 December
   2026, trying MKV films: a recording as it was made, with no length and no Cues; the same
   in the kernel as it was): the reader gives its packets, so it's the player that stands
   at 0:00 of 0:00. To look into.

### Built differently: what other systems still carry

Asked on 22 December 2026: what's old in other operating systems and software that hasn't
been dealt with here. Six proposals; the second is built, the first begun on 23
December (below, and under "Decided"), the others not yet:

1. **Work never lost** (decided, 23 December; its first step done the same day, not
   tried on a real computer). A Bravo app says what its state is, so Theos keeps that
   state as it changes: back exactly where it was when it's opened again, and after a
   failure or a power cut. Save stays, meaning "give this a name and a place"; a thing
   marked `fresh` starts as written each time; and what was kept can't leave an app
   unable to open. Done for any app written in Bravo, and the Calculator and the Clock
   of Theos's own. Left, in the order I'd take them: Theos's other four apps in Bravo
   (Bravo, 3);
   what a state can't say (a game's world, a canvas's picture, where a list is scrolled
   to); only what changed written, for an app with a long list; the last two seconds
   before a power cut; the apps still in Rust, as each moves to Bravo. Undo back
   through days stands on storage that checks itself and can go back in time (Devices
   and storage, 1), and comes after it.
2. **An update that can't break the computer** (done, 23 December; taken first because it
   stands alone; not tried on a real computer): the kernel an update replaces is kept, the
   loader counts a new one's starts, and goes back by itself when the new one doesn't
   reach the desktop (once, then one more try, then it stays); a missing or damaged file
   the same; Down or Space held at the start to choose by hand. Left: the same for a
   start by BIOS, first (the E6530 starts that way, by UEFI not at all yet, and the stick's BIOS stages, before
   its first partition, are replaced by nothing yet); proof kept for each computer rather
   than each stick; the loader on disks made before.
3. **Tests in the language**: a function carries its examples and a slower, plain way of
   doing the same that it's held to, and Theos goes on trying both on new values while the
   computer has nothing to do.
4. **Every failure can be gone through again**: Bravo does the same every time but for
   what comes in from outside; with that kept, a failure is played back step by step.
5. **Every driver held to a pretend device** written from the chip's documentation, with
   the chip's ways of going wrong, as the pretend drive and the pretend graphics engines
   are now: the rule from the Steam Deck's parts on.
6. **Code made for the computer it's on**, once Bravo makes Bravo's own compiler: its
   processor's instructions, its devices and nothing else.

And for Bravo's compiler: the machine looking for quicker code itself, a way of doing
something taken only when it's shown to give what the interpreter gives.

### The Steam Deck

Asked for on 22 December 2026, for both models (the OLED one is at hand). Nothing of it
can be tried on a Deck from here: that needs one started from the Theos stick, and its
log, which may come later. In the order I'd take it:

1. **The desktop the right way up** (done, 23 December; not tried on a Deck). The Deck
   starts by UEFI and has an NVMe drive, which Theos has. Its screen is a tall panel on
   its side, so the picture is turned a quarter turn on its way to the screen, on a
   computer that says it's a Deck, and touches are turned back. What its log should say:
   [docs/hardware.md](docs/hardware.md), "The Steam Deck's first stage".
2. **Its own controls**: the built-in controller as it is out of the box (a USB mouse and
   keyboard: the right pad the pointer, the triggers its buttons), which needs Theos to
   take a mouse that isn't the simple kind; then read directly (sticks, pads, back
   buttons), so games have them. The touchscreen needs less than I first wrote: Theos
   already has touch on I2C on the Deck's kind of controller, the gestures and a keyboard
   on the screen, from its laptop work, and the turning is done; whether the Deck's touch
   controller answers is for its log to say.
3. **Battery, the power and volume buttons, brightness, the microSD slot** (and the 64 GB
   model's built-in storage).
4. **Sound**: over USB and the dock's HDMI first; then the speakers, the headphone socket
   and the microphones, which are on a kind of sound chip Theos has no driver for.
5. **Its graphics chip** (AMD): drawn by the processor until then, as on any card Theos
   doesn't know. The largest piece, and the one the end goal (Steam's games running on
   Theos) rests on: AMD's graphics are openly documented.

### Pinch, the cook book

([docs/features.md](docs/features.md), "Pinch"; how it was built: docs/development.md.)

1. **Finding a recipe by saying it**: there since 27 December (the search line's microphone;
   a name heard roughly still finds its recipe), tried with recordings only. To do: tried
   with a person's voice; the names in the book offered to the listening as the words to
   expect ("The voice and the neural engine", 4a), which is where it's weakest.
2. **The recipe's photo from the web page**: the biggest picture on the PDF's first pages,
   kept with the recipe (a JPEG in the PDF as it is; others packed as one).
3. **From a stick**: PDFs and photos chosen where they are, and copied in.
4. **Cooking from it**: a page in big letters, a step at a time, read aloud as it's turned,
   with a timer where a step says how long (the Clock's); the amounts for more people or
   fewer; a shopping list into Notes.
5. **Printing a recipe**, and the Applications menu's search finding recipes (the book's
   reader as one of the kernel's parts, as Notes' is).
6. **The import**: a person's own PDFs from Chrome, Edge, Firefox and Safari tried (only
   Chromium's were, from pages fetched without their scripts); columns shown out of their
   order; headings in more languages; the 76 millionths of a second the reader takes for
   each run of letters.
7. **Food types of one's own**, and a recipe under more than one.

### Bravo

([docs/language.md](docs/language.md), [docs/games.md](docs/games.md).)

1. **More of a program as machine code**, beyond what the kernel's parts need ("The kernel in
   Bravo", 1): counted values written into lists and records; texts compared; tables (the
   spreadsheet's formula engine gains 4% from machine code over 75% of its instructions:
   `COVER=1 doctest formulas native` shows what's left);
   loops that change each item of a list on every core, and a way to see what was shared
   out.
2. **Ahead of time, the next steps** (each when it measures as worth it; [docs/language.md](docs/language.md),
   "Order of work", 12): the kernel's parts in Bravo made into machine code when the
   kernel is built (needed by the first part that moves into Bravo); Theos's own programs
   made ready when Theos is built, so their first opening is quick too (when that's over
   about 50 ms on a Pi 4: the Calculator is 41; the spreadsheet's formula engine is 189, the
   first time a docs window works a formula out); programs kept on the drive between
   restarts, sealed with a key the drive doesn't hold (after the security chip, Locking
   7); machine code made for the very processor it's on, while it's idle, and kept.
3. **More of Theos's own apps in Bravo**: the Clock (19 December), Notes, Contacts and the
   Calendar (20 December) done, with a box to type in on a canvas (`writing.bravo`) and
   Undo of their own; left, an app closing itself, and the box shared by apps beyond the
   docs program's. **And each as it was when it's opened again** (Built differently, 1):
   the Calculator and the Clock are (23 December); Notes, Contacts and the Calendar each
   hold one record with what they read from their files in it, and the Game Studio's
   things follow its level and its canvas, so all are marked `fresh` for now. For each:
   what the person was doing (which note is open and where in it, which month is shown)
   parted from what's read, and only that kept.
4. **The Game Studio**, left: more shapes, joints, what a thing does by itself (behaviour by
   kind), sizing by the corners, Undo; a game reaching a level the studio kept without
   copying it first; the panel as a column beside the level (things side by side with a
   canvas that fills the window); and a way to say part of the state follows a thing.
5. **A record's field that starts as a record with only some of its fields said**
   (`title: Made = Made(what: 0)`) is turned down ("a `Made` needs its `n`"), though the
   same in a function's line is taken with the rest as they start. Both compilers say
   the same of it; found writing the compiler's app piece on 31 December. Either let it
   be, or say why not in the sentence.
6. **Later**: charts in `data`; a place for files many programs share; searching the guide;
   a written definition of the language, with a version 1 programs can rely on; the visual
   builder (screens laid out by dragging, then blocks for code).

### Simpler and sharper

1. **The thirteen apps whose middle is a picture they make** (PDF, Paint, the six games, the
   3D apps, Experiments, the Camera, the Recording Studio) made for the screen's own pixels
   at Large and Extra large, and the pictures still enlarged inside the sharp apps
   (thumbnails, covers, the photo editor's and the Video Editor's previews)
   ([apps/README.md](apps/README.md) has the table).
2. **The six apps still in the kernel** moved out to run separately.

Apps still to come, why, and what each needs: [docs/app-plans.md](docs/app-plans.md).

## Further off

- Theos fully native, and able to run Steam games natively: what that would take is in
  [docs/3d-graphics.md](docs/3d-graphics.md); it comes after the drivers and the graphics
  chip drawing.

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
