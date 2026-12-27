# Apps that run separately

Nearly all of Theos's apps are here: programs of their own (35 of the 41; the six still
part of the kernel are Files, Drives, Printers, Backup, Import and Settings). The
kernel's app engine ([`src/user.rs`](../src/user.rs)) runs each in its own address space, at
the processor's lowest privilege (ring 3 on a PC, EL0 on ARM), alongside the desktop on
whichever core is free, and lets it spread work over every core. Such an app can reach
nothing but its own memory and Theos's fonts, which it reads where they are. What it wants
from Theos (the next click, key or frame, its picture shown, sound, a file, more memory) it
asks for by a call, and Theos checks every one; what only some programs may do (the screen,
the microphone, the camera, the person's files, the printers) is refused to any program
without the right. If it goes wrong, whatever way, only it is closed, and all its memory is back at once.

| Path | What it is |
|---|---|
| [`sdk/`](sdk) | `theos-app`, the library an app is built with: the calls into Theos, where a program starts, what a panic does, a heap, work on every core, Theos's own drawing, fonts and maths (the kernel's `gfx.rs`, `font.rs`, `raster.rs` and `math/`, built here), its image decoders and codecs (`image.rs`, `imgfmt/`, `media/`, `video/`) and packing (`flate.rs`), and stand-ins with the kernel's names for its clock, ticks, shared work, sound, keyboard layouts, clipboard and the kernel's parts in Bravo (`parts::ask`, which asks the kernel's own through `call::PART`: spelling's suggestions, what was meant despite a slip of the fingers, for Photos' and Music's search boxes, and what an email says about itself, for Mail) (so a built-in app's source builds here as it is); and `side.rs`: a stack of its own for long work done a little at a time (a program being run), which the app steps onto and off; and, since 26 December 2026, Bravo's runtime (`src/bravo`, with the game layer its words stand on) and the films' and songs' program made ready (`src/mediapart.rs`), which the film readers in `media` ask |
| [`bravo/`](bravo) | The apps of Theos's own that are written in Bravo, Theos's own language, and not in Rust: `calculator.bravo` is the Calculator (the first; it was `calculator/`, a Rust program, until 16 December 2026), `studio.bravo` the Game Studio (never anything else), `clock.bravo` the Clock (Rust in `tools/` until 19 December 2026; it keeps the alarms in Clock.txt where Theos keeps its own files, which the desktop reads to ring them: `BUILT` names that file for it, and carries `../src/parts/alarms.bravo`, which the Clock uses and the kernel rings the alarms with: one file reads Clock.txt for both), and `notes_app.bravo`, `contacts_app.bravo` and `calendar_app.bravo` Notes, Contacts and the Calendar (Rust in `tools/` until 20 December 2026: each person's own Notes.txt, Contacts.vcf and Calendar.txt, `~` before the name in `BUILT`, read and written with the kernel's parts `notes.bravo`, `contacts.bravo` and `calendar.bravo`, which the desktop reads them with too; their files are named `_app` so as not to be taken for those). `writing.bravo` isn't an app: it's the box all three write in (word wrap, the caret, checklists). `pinch.bravo` is Pinch ("A pinch of me", a cook book of one's own recipes: new on 26 December 2026, and never Rust), the household's Pinch.txt (each person's own where Settings, People says so) read and written with `recipes.bravo` beside it, which isn't an app either (the book's file, the search, what goes well with what, and a web page's lines sorted into a recipe); it writes in `writing.bravo`'s boxes too, is the first of these that may read the person's files (a recipe's photos, a web page's PDF), and the first with a microphone (its search line's, since 27 December: Bravo's `dictate()`, what's said typed where the keys go). They aren't built: their text is in the `docs` program (`docs/src/player.rs`, `BUILT`), which checks and runs one when its app is opened, with machine code made for it there and then. An app opened to be used is as it was when it was last used (since 23 December 2026; `docs/src/bravorun.rs`, `keep_as_it_was`): what its `state` remembers is kept in the person's own `<Name> as it was.txt` two seconds after each thing done and at closing (a program of a person's keeps it in its own folder, `As it was.txt`). The Calculator's is all kept; the Clock keeps its timer, stopwatch, laps and tab in Clock.txt beside the alarms, from which Theos rings the timer with the Clock closed or after a restart; the other four hold what they read from their files in the same state, so their things are marked `fresh` (start as written) until that's parted. `tools/bravotest` checks each (that it's right, in the standard form, and does what its script in `tools/bravotest/tests/apps` says) |
| [`games/`](games) | The games (Mines, Solitaire, FreeCell, Sudoku, Neon Grill, Starbase Breach): `games/` as they were written for inside the kernel, the kernel's 3D core (`src/g3d`), and `main.rs`, which runs the one game each window is started for and keeps the best scores in `Games.txt` |
| [`studio/`](studio) | The Recording Studio: `studio.rs` and `studiorec.rs` as they were written for inside the kernel, with the screen, the sound, the camera and saving reached through Theos's calls (it's the only program with the rights to them); the kernel's video encoders (`src/video`) and text box (`src/textfield.rs`) built in |
| [`tools/`](tools) | The everyday tools, one program started for one of them in each window: Experiments and Show me how (the kernel's `lab.rs`, `sim/`, `g3d/` and `guide.rs`, built in), Mail, the Camera, the Voice Recorder (moved here) and the Photo Frame, with Theos's calls doing what the desktop used to do for them (files, a photo kept in Photos, pointing at something, reading aloud). (The Calendar, Notes and Contacts were here until 20 December 2026: they're written in Bravo now, in `bravo/`) |
| [`docs/`](docs) | The document and reading apps, one program started for one of them in each window: Writer, PDF, the Text Editor, Paint, Spreadsheets, Books and Discover (learning for children, from an encyclopedia) (moved here), with the kernel's shared document shell, document formats (`src/doc`), PDF (`src/pdf`; the way round a file, its locks and saving are a program in Bravo, made ready when Theos is built and carried in this one: `pdfpart.rs`), spelling and printing's papers built in; printing, opening files sent from Files and the search, the window's title and where each book was left through Theos's calls. Also here, because they're built on the Text Editor and on each other: Bravo's editor (`bravoedit.rs`: the Text Editor's editing with a program's colours, marks, Run, Check and Tidy round it) and the Terminal (`terminal.rs`), both running Bravo programs (`src/bravo`, built in) through `bravorun.rs`, the interpreter on a side stack, a turn each frame |
| [`models/`](models) | The 3D Viewer and the 3D Editor, one program started for one of them in each window (moved here as they were; the kernel's `g3d/` built in): the Viewer's models drawn by the graphics chip's render engine through Theos where it can, every move and button passed to the Editor as they are (Blender's three buttons, G, R and S following the pointer), Edit handing the Viewer's solid or model to the Editor, the Editor's saves seen by the Viewer |
| [`media/`](media) | Music, the Sound Editor, the Video Editor, Photos and Videos, one program started for one of them in each window (moved here, Photos with its editor and print dialog; `src/movie.rs`'s media files' helpers, `src/photos.rs`, `src/videoplane.rs`, `edit.rs` and `retouch.rs` built in), Photos' edits saved with the original kept, the Recycle bin, the desktop picture, playing as Music's, Videos' and the editors' own players, keeping the computer awake while playing, the media keys, a song opened in the Sound Editor, videos saved a piece at a time; Videos' pictures handed to Theos (the overlay plane, or converted on every core), full screen, and H.264 through the graphics chip's video engine where Theos has it |
| `app.ld` | Where a program sits in its own address space (from 4 MiB: code, then what it only reads, then what it writes) |
| `x86_64-theos-app.json` | The build target for PC apps: bare-metal x86-64 like the kernel's, but for an app's place in memory (ARM apps use Rust's own `aarch64-unknown-none`) |

The agreement between an app and the kernel (seventy calls, seventeen events, the little
format file requests are written in, and where an app's memory is) is one file,
[`src/appabi.rs`](../src/appabi.rs), which both sides compile.

Nothing here is built by hand: the kernel's `build.rs` builds this directory for the same
kind of computer and the kernel keeps the programs inside its own file, so there is still
one file to start. To build an app alone, from this directory: `cargo build --release`.

How the layer works, what was tried and what isn't done yet:
[docs/hardware.md](../docs/hardware.md), "The app engine". Writing an app or
adding a call: [docs/development.md](../docs/development.md).

## Every app against the shared pieces (16 December 2026)

Theos grew piece by piece, and a piece made later isn't in every app made before it. This
is where each app stands, looked up in the code and, for the third column, looked at on a
1920 x 1200 screen at Settings > Size's Large. A gap here is work to do, not a decision.

- **Runs as**: the program it's part of (one of the six above), or the kernel.
- **Sharp at the larger sizes**: drawn at the screen's own pixels at Large and Extra large
  (`App::native`), not drawn small and enlarged.
- **Each person's own**: what it keeps apart for each person of the computer
  (`Program::own_files`); "shared" is what everyone has in common, on purpose.
- **Reaches files**: whether it may read and write the person's files through Theos
  (`right::FILES`), and what else it may do that most apps may not.

| App | Runs as | Sharp at the larger sizes | Each person's own | Reaches files |
|---|---|---|---|---|
| Photos | `media` | **yes, new**: the open photo is fitted to the screen's pixels, and zoomed in them; thumbnails and the editor's picture are enlarged | favourites, thumbnails; albums and dates shared | yes; prints |
| Videos | `media` | **yes, new** (the film is Theos's to place, at the screen's pixels; thumbnails enlarged) | where each film was stopped, thumbnails | yes |
| Music | `media` | **yes, new** (covers enlarged) | playlists | yes |
| Sound Editor | `media` | **yes, new** | | yes |
| Video Editor | `media` | **yes, new** (the preview and the strip's pictures enlarged) | | yes |
| Writer | `docs` | **yes, new** (pictures in a document enlarged) | recent documents (kept by the desktop); the dictionary shared | yes; prints |
| Spreadsheets | `docs` | **yes, new** | the same | yes; prints |
| Text Editor | `docs` | **yes, new**, its fixed-width letters too (they were a bitmap font until the same day) | the same | yes; prints |
| PDF | `docs` | no: a page is made a pixel a dot | the same | yes; prints |
| Paint | `docs` | no: the picture and its tools work on pixels | the same | yes; prints |
| Books | `docs` | **yes, new** (covers and pictures enlarged) | where each book was left | yes |
| Discover (the Encyclopedia) | `docs` | **yes, new** (pictures enlarged) | | yes |
| Bravo | `docs` | **yes, new** | the programs put in the menu | yes |
| Terminal | `docs` | **yes, new** | | yes |
| A person's programs (six windows) | `docs` | **yes, new**: a program's papers are made for the screen's pixels; a world in space is drawn a pixel a dot and enlarged smoothly | the programs in the menu | yes |
| Calculator | `docs`, written in Bravo | **yes, new** | | (as `docs`) |
| Game Studio | `docs`, written in Bravo | **yes, new** | | yes |
| Clock | `docs`, written in Bravo | **yes, new** | alarms shared (they ring for the computer) | no: Clock.txt only |
| Mines, Solitaire, FreeCell, Sudoku | `games` | no: cards, tiles and figures are drawn once into pictures a pixel a dot | best scores shared (the family's) | no |
| Neon Grill, Starbase Breach | `games` | no: drawn in 3D a pixel a dot | best scores shared | no |
| Calendar | `docs`, written in Bravo | **yes, new** | its dates, and birthdays from the person's contacts | no |
| Notes | `docs`, written in Bravo | **yes, new** | the notes | no |
| Contacts | `docs`, written in Bravo | **yes, new** | the contacts | no |
| Mail | `tools` | yes | | yes |
| Voice Recorder | `tools` | yes | | yes; the microphones |
| Photo Frame | `tools` | yes | its choices (they're settings) | yes |
| Show me how | `tools` | yes | | no |
| Camera | `tools` | no: the camera's picture | | yes; the camera |
| Experiments | `tools` | no: drawn in 3D a pixel a dot | | no |
| 3D Viewer, 3D Editor | `models` | no: drawn in 3D a pixel a dot | | yes |
| Recording Studio | `studio` | no: the screen's picture in the middle | | saves videos; the screen, the sound, the microphones, the camera |
| Files, Drives, Printers, Backup, Import, Settings | the kernel | yes (they're drawn with the desktop) | settings | the kernel's own |

What the table says, in short:

- **Outside the kernel**: 35 of 41 apps. The six left are the ones that work on drives and
  settings directly; moving them needs calls for what they do (formatting, restoring,
  installing), which there aren't yet.
- **Sharp at the larger sizes**: 28 of 41 (and a person's own programs), up from 14 this
  morning. What's left is every app whose middle is a picture it makes itself: PDF pages,
  a painting, cards, a camera's picture, and 3D; and inside the sharp ones, the pictures
  marked "enlarged" above. Each needs that picture made for the screen's pixels
  (`theos_app::scale()` says how many, `Canvas::put_pixels_sharp` places it), which is
  what a Bravo program's paper does now. The fixed-width letters (the Text Editor, Bravo,
  the Terminal, a program's words) were the other soft spot, a bitmap font that was
  enlarged; they're drawn from the font itself now.
- **Each person's own**: what an app keeps of its own is apart for each person wherever
  that makes sense. Documents, photos, music and films themselves are everyone's: Theos
  has no folders of one person's yet (it comes with locking a person's things, in
  [docs/encryption.md](../docs/encryption.md)).
- **Locked files**: no app opens one. Files unlocks a file to a plain one first, which the
  app then opens; an app asking for the passphrase itself isn't built.
- **The look** (glass, light, motion) is the desktop's: windows' frames, menus and the dock
  have it whatever the app. Inside their windows the apps draw with the same buttons and
  bars; no app was found out of step when each was looked at for the third column, but
  that was a look, not a measurement.
