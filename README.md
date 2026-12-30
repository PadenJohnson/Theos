<h1 align="center">Theos</h1>

<p align="center">
  <b>A calm, complete computer for the family.</b><br>
  Photos, documents, videos, music, books and games, with no internet, no accounts and no passwords.<br>
  An operating system written from scratch in Rust for 64-bit PCs and the Raspberry Pi 4.
</p>

<p align="center">
  <a href="https://github.com/PadenJohnson/Theos/releases/tag/latest"><img alt="Download the latest USB image" src="https://img.shields.io/badge/download-latest%20USB%20image-2e86de?logo=github"></a>
  <a href="https://github.com/PadenJohnson/Theos/releases/tag/family-pack"><img alt="Download the Family Pack" src="https://img.shields.io/badge/download-Family%20Pack-6c5ce7?logo=github"></a>
  <a href="https://ko-fi.com/paden140"><img alt="Support Theos on Ko-fi" src="https://img.shields.io/badge/Ko--fi-support%20Theos-ff5e5b?logo=kofi&logoColor=white"></a>
  <a href="LICENSE"><img alt="License: GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-blue"></a>
</p>

<p align="center">
  <img src="docs/screenshots/desktop.jpg" width="900" alt="The Theos desktop: a big clock over an autumn photo, and the Applications menu open above the slim dock, both frosted glass with the trees' colours glowing through, the app icons lit">
</p>

Theos began as an operating system for a family computer: somewhere for Grandma to keep
her photos and enjoy them, with nothing to log in to, nothing to download and nothing to
break. It looks and works the way people already know computers, with real tools for photos,
documents and videos, plain enough for anyone, and careful with your files. It starts from a
USB stick and can be installed on the computer's own disk. (Until December 2026 it was called
SimpleOS; sticks, installed computers and backups made then go on working.)

**Where it's going:** a system that sustains itself. Theos is being rewritten, a part at a
time, in its own language, Bravo, until it's built, checked and changed on a computer
running Theos, with nothing needed from any other system
([STATUS.md](STATUS.md), "The goal").

## For the whole family

- **Your photos, looked after.** Every kind of photo, iPhone's too, in one place; an easy
  editor; old prints' dust, hairs and faded colours mended; duplicates found; a photo frame
  and screensaver; prints at 4x6, 5x7, Letter and A4.
- **Familiar and calm.** Windows, a dock and folders as people already know them, big clear
  text and plain words, and nothing that changes or asks for attention by itself.
- **Few apps, each in one place.** A short menu of everyday apps, each doing everything of its
  kind: Photos brings photos in, takes them and shows a slideshow; Videos makes films and
  records the screen; Music records your voice.
- **Easy at any age.** A bigger pointer, larger text, a magnifier, one click to open things,
  Undo after deleting, and short guides with pictures that point at the real buttons.
- **Kids mode.** A grown-up PIN, only the apps you choose, family files that can't be deleted,
  breaks and a bedtime.
- **Everyone their own desktop.** A name, a picture and their own background, text size,
  notes, calendar and playlists for each person, with a PIN if they want one.
- **Books, read aloud.** Nineteen books on a new stick, most with their pictures (Peter
  Rabbit, Mother Goose, Winnie-the-Pooh, the Wizard of Oz), and a natural voice that reads
  books, articles and documents to you.
- **Say it instead of typing it** (new). A microphone on the taskbar types what you say
  into any app. Theos does the listening itself, with nothing sent anywhere and nothing
  kept. Tried with recordings so far, not yet with a person at a real microphone.
- **Videos, music and CDs.** Videos from phones and cameras, home-made DVDs, music with
  albums and covers, CDs copied in, and a simple video editor for photos and clips.
- **Birthdays, reminders and everyday tools.** A calendar with holidays and birthdays under
  the clock, reminders, alarms, a kitchen timer, contacts and notes.
- **Letters, sums and forms.** Word and Excel files, PDFs filled in and signed, spelling
  wherever you type, and printing to USB and home network printers.
- **Wikipedia and email, offline.** The encyclopedia (children's editions too) and the email
  your email program saved, read without the internet.
- **Private and careful.** No internet, no accounts, no ads and nothing collected. Deleting
  goes to a recycle bin, backups keep older versions, and other systems' files are never touched.
  A file or a folder can be locked with a passphrase that only you have: there is no
  other key. (A small tool that comes with Theos's source opens locked files on other
  computers, so they never depend on Theos.) The vault keeps things in less room, each
  copy of the same thing kept once, and can be locked the same way.
- **Runs on what you have.** 64-bit PCs old and new (UEFI or BIOS, Secure Boot on or off) and
  the Raspberry Pi 4; the whole desktop in 256 MB of memory, working 3.7 seconds after Theos
  starts on a 2012 laptop.
- **Something to play.** Pinball, Solitaire, FreeCell, Mines and Sudoku, and Experiments: ink
  in water, a pond, a beach, planets and more, worked out from real physics as you watch.
- **Programs of your own.** Bravo, a language made for Theos that reads like plain
  instructions, with an editor that checks a program as it's written, says what's wrong
  in a sentence, and runs it a line at a time to show what each name holds on the way.
  Programs draw, ask, remember and play notes with one more line at their
  top; a program can be an app, with buttons and lines to type on, and sits in the
  Applications menu beside the others; or a game, in a world of things that fall, roll
  and bump into each other, flat or in 3D, with several things going on at once (a guard
  on his rounds, a clock, a tune). A Game Studio lays a game's level out by hand and
  plays it; it, the Calculator, the Clock, Notes, Contacts, the Calendar and Pinch (a cook
  book of your own recipes, which can take one from a web page kept as a PDF) are
  themselves written in Bravo. And a Terminal, for those who like to type their commands.

Everything, app by app, is in [docs/features.md](docs/features.md). Where the project
stands and what's next is in [STATUS.md](STATUS.md); writing programs for Theos, on Theos,
is in [docs/bravo-guide.md](docs/bravo-guide.md).

## Built differently, and quick because of it

Most systems are layers: a kernel from one place, libraries from many others, services
running in the background, and the apps on top. Theos is one program, written for this
purpose from the first line, and that's where its speed and its safety come from. Every
figure here was measured.

- **Nothing underneath, nothing from elsewhere.** No Linux, no C library, and no outside
  code at all: the boot loader, the drivers, the file systems, the photo, video and sound
  decoders, PDF, fonts, 3D, physics, mathematics and its own programming language are all
  Theos's own Rust (246,000 lines in the kernel). Nothing runs in the background, nothing
  updates itself, nothing phones home.
- **Small and quick to start.** One 32 MB file holds the kernel, every driver, the desktop
  and all its apps. The whole desktop runs in 256 MB of memory. A 2012 Dell laptop is at a
  working desktop 3.7 seconds after Theos's first instruction; a Raspberry Pi 4's processor
  (in a virtual machine) in 0.8.
- **It wakes only when there's something to do.** On a PC, USB keyboards and mice, the
  network card and the sound chip ring Theos themselves, each made to ring once on purpose
  before it's trusted and silenced if it ever floods. With nothing due, Theos sleeps until
  the next thing is: in the test machine, 91 wake-ups a minute when idle, where a steady
  timer would wake it 6,000 times, and with a song playing in the background 30 timer
  wake-ups a minute instead of 6,051.
- **Every computer tried, not assumed.** Deeper sleep states for idle cores, the graphics
  chip's engines, keeping devices to their memory: each is tried on each computer with a
  note saved first, and if the computer hangs or something misbehaves Theos goes back by
  itself. A deeper sleep state is even measured with the processor's own energy counter
  and kept only if it saves power.
- **Every core and every instruction it has.** Shared work goes to every core (a job in 16
  parts: 80 ms on one core, 10 ms on the laptop's eight threads); the hot loops use the
  processor's vector instructions; a 720p VP9 video decodes at 57 frames a second on a
  Raspberry Pi 4. Theos's own mathematics gives the nearest answer for every one of the
  four billion single-precision inputs, the same to the last bit on a PC and a Pi, and its
  powers are twice as quick as the library it replaced; its reader of the firmware's code
  read the laptop's battery in 657 ms where the library took 1,498.
- **Safe by how it's built, and only as careful as each computer needs.** Each app runs in
  an address space of its own, and one that fails is closed alone. On processors open to
  Meltdown, an app sees only 76 pages of Theos's memory instead of all of it (four cores, in
  the test machine); on processors that aren't, it costs nothing. Theos's own boot loader
  checks the kernel's signature with Secure Boot on.
- **It checks itself, and says so plainly.** "Check this computer" looks at fifteen things
  about safety, speed and power use and writes them in plain words to the USB stick: it
  carries on after anything that hangs the computer, says what changed since the last
  check, and names nothing personal, so it can be shared to get help.

How each of these works, and what's still to come, is in
[docs/under-the-hood.md](docs/under-the-hood.md) and [STATUS.md](STATUS.md).

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/photos.jpg" alt="The photo editor: an autumn photo with a histogram, Auto, and Light sliders for exposure, contrast, highlights, shadows, whites and blacks"><br><b>Photos</b>: an easy editor, with Auto, presets, crop and before/after</td>
    <td width="50%"><img src="docs/screenshots/photos-fix.jpg" alt="An old print after the Fix tab: its colours back, the dust and hairs gone"><br><b>Old prints mended</b>: dust and hairs filled in, faded colours brought back</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/books.jpg" alt="The Books shelf with picture books and illustrated classics: Peter Rabbit, Mother Goose, the Wizard of Oz, Winnie-the-Pooh and more"><br><b>Books</b>: picture books and classics with their pictures, read aloud if you like</td>
    <td><img src="docs/screenshots/videos.jpg" alt="The Videos app playing Steamboat Willie (1928)"><br><b>Videos</b>: from phones, cameras and DVDs (here Steamboat Willie, 1928)</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/calendar.jpg" alt="The Calendar showing November 2026, with Veterans Day and Thanksgiving marked"><br><b>Calendar</b>: holidays, birthdays and events, also shown under the clock</td>
    <td><img src="docs/screenshots/games.jpg" alt="Neon Grill, an original pinball machine in 3D"><br><b>Games</b>: Neon Grill pinball and the classic card and puzzle games</td>
  </tr>
</table>

More: [every screenshot](docs/screenshots.md).

## Get started

1. Download **`theos.img.xz`** (about 1.1 GB, with the Family Pack) from the [latest release](https://github.com/PadenJohnson/Theos/releases/tag/latest).
   It's the newest version (a checkpoint, built and started in the test machine before it's
   published; Settings > About says which, e.g. "0.9, build 925"). For a small stick (1 GB
   or more), take **`theos-small.img.xz`** instead: the same Theos without the Family Pack.
2. Write it to a USB stick with [Rufus](https://rufus.ie) (DD image mode) or
   [balenaEtcher](https://etcher.balena.io). This erases the stick; 4 GB or more, and 8 GB or
   more leaves room for your own photos.
3. Start the PC from the stick (the boot menu key at power-on, often F8, F11 or F12). Secure Boot
   can stay on: the first time, approve Theos once in the blue screen.

On a **Raspberry Pi 4 or 5**, use **`theos-pi.img.xz`** instead: see [docs/raspberry-pi.md](docs/raspberry-pi.md)
(the Pi 5 is new and untried on a real one).
Your photos and documents are kept on the stick itself; to keep Theos on the computer for
good, open **Files**, click **Drives** and choose **Install Theos here**. The full walk-through
is in [docs/real-pc-guide.md](docs/real-pc-guide.md).

**The Family Pack comes with it:** 25 cartoons and short films (Steamboat Willie, Felix the
Cat, Popeye...), 29 songs and pieces of music, 26 photos and 25 picture books, all in the
public domain. At the first start Theos puts them in Photos, Videos, Music and Books, yours to
keep or delete. (For a stick made by hand, it's also [a download of its own](https://github.com/PadenJohnson/Theos/releases/tag/family-pack).)

## Support Theos

Theos is free, with no ads and nothing collected, and it's made in spare time. If it's useful
to your family, you can support its development on Ko-fi:

<a href="https://ko-fi.com/paden140"><img height="36" src="https://storage.ko-fi.com/cdn/kofi2.png?v=6" alt="Support Theos on Ko-fi"></a>

## For developers

Theos is one Rust program on the bare machine: no Linux underneath, no C library and no
outside crates, about 246,000 lines with its own drivers, decoders, 3D graphics and physics.
Its kernel is to move into Bravo, Theos's own language, a part at a time, each only once
it's as quick as the Rust it replaces (the first, the deflate unpacker, runs byte for byte
already: [STATUS.md](STATUS.md), "The kernel in Bravo").
[docs/under-the-hood.md](docs/under-the-hood.md) has the measured figures, every highlight in
full, the hardware it runs on and how the code is laid out;
[docs/development.md](docs/development.md) covers building, testing, versions and releases.

```sh
git clone https://github.com/PadenJohnson/Theos.git && cd Theos
./run.sh            # build and run it in a QEMU window
./test.sh --help    # headless tests that drive the mouse and keyboard and take screenshots
tools/make-usb.sh   # build dist/theos.img for a real PC (--pi for a Raspberry Pi 4)
```

Theos starts with its own boot loader ([`loader/`](loader), for UEFI, old BIOS and the
Raspberry Pi, with Secure Boot through [shim](https://github.com/rhboot/shim)). It's built on
[Noto](https://fonts.google.com/noto) fonts and public-domain photos, music, films and books:
[all the credits](docs/credits.md).

## License

Theos is free software under the [GNU General Public License v3.0](LICENSE).
