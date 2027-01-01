//! What Theos and an app that runs separately agree on: the calls the app makes, what it's
//! told, and where its memory is. This one file is part of both sides (the kernel's
//! `user.rs` and the apps' `apps/sdk`), so they can't drift apart.
//!
//! A call: its number in one register and up to four values after it; the answer comes back
//! in the first two.
//!
//! | | number | values | answers |
//! |---|---|---|---|
//! | PCs (`int 0x80`) | rax | rdi, rsi, rdx, r10 | rax, rdx |
//! | 64-bit ARM (`svc 0`) | x8 | x0, x1, x2, x3 | x0, x1 |
//!
//! An app starts with three values in the first three of those registers: what it was
//! started for (`Start::arg`: which game, say), the processor's counter ticks a microsecond
//! (its clock can then be read without a call), and how many cores Theos will share work
//! over (`call::PARALLEL`).

#![allow(dead_code)]

pub mod call {
    /// (code, text, bytes): the app is done; `code` 0 if all went well, else the text says
    /// what went wrong. Doesn't come back.
    pub const EXIT: u64 = 0;
    /// (text, bytes): a line for Theos's log.
    pub const LOG: u64 = 1;
    /// (bytes) -> where the new memory starts, 0 if the app has had its share. (0) -> how
    /// many more bytes it may have.
    pub const GROW: u64 = 2;
    /// (where to put an `Event`): waits until there is one -> its kind, and what's added to the
    /// processor's counter now (`TICKS`).
    pub const EVENT: u64 = 3;
    /// (pixels, width, height): the app's picture (0x00RRGGBB, a row after another) goes
    /// into its window. Theos copies it, so the app may draw the next straight away.
    pub const PIXELS: u64 = 4;
    /// (ticks): a `FRAME` event that many of Theos's ticks from now (100 a second), and then
    /// none until asked again; 0: none. An app that's animating asks for 1 after each frame.
    pub const FRAMES: u64 = 5;
    /// -> the accent colour chosen in Settings, and 1 if all text is to be bold.
    pub const LOOK: u64 = 6;
    /// (scancode, the keyboard's state) -> the key it makes (`key`), the state after: what
    /// a key types goes by the keyboard layout chosen in Settings, which Theos knows.
    pub const KEY: u64 = 7;
    /// (text, bytes): onto the clipboard.
    pub const COPY: u64 = 8;
    /// (buffer, room) -> the clipboard's length in bytes; as much of it as fits is copied
    /// (whole characters).
    pub const PASTE: u64 = 9;
    /// -> Theos's ticks since it started (100 a second; the ticks events speak in), and what's
    /// to be added to the processor's counter for its time: a PC's starts from nought again
    /// after a deep sleep or a hibernation, and time mustn't go back.
    pub const TICKS: u64 = 10;
    /// (scancode): a key the app has no use for; the desktop does what it does with it
    /// (Esc closes the window).
    pub const PASS: u64 = 11;
    /// (start, player) -> how many sound frames the app may queue now (stereo, 48,000 a
    /// second), as the player it says it is (`hda`'s numbers: 1 videos, 2 music, 3 the video
    /// editor, 4 the sound editor, 5 a game, 7 a recorder; 0 is a game); `start` 1: it starts
    /// playing (taking the sound from whoever had it). `NONE`: not now. A game's sound only
    /// while its window is in front and nothing else is playing.
    pub const SOUND_ROOM: u64 = 12;
    /// (frames, how many, player): queued to play after what's queued (16-bit, left and right).
    pub const SOUND: u64 = 13;
    /// (player): its sound stops.
    pub const SOUND_OFF: u64 = 14;
    /// (name, bytes, buffer, room) -> the file's length (`NONE` if there's no such file or
    /// the app may not read it); as much as fits is copied. Only the files its program may
    /// use, in Theos storage.
    pub const READ: u64 = 15;
    /// (name, bytes, data, length) -> 0, or `NONE` if it couldn't be saved. The whole file.
    pub const WRITE: u64 = 16;
    /// (function, value, parts): `function(value, part)` for every part from 0 to parts - 1,
    /// spread over the processor's cores; comes back when all are done. Each part runs on a
    /// stack of its own; the only calls a part may make are `LOG`, `TICKS`, `GROW` and
    /// `PART_DONE`.
    pub const PARALLEL: u64 = 17;
    /// A part of a `PARALLEL` is done (the last thing a part does).
    pub const PART_DONE: u64 = 18;
    /// -> the date (`year << 16 | month << 8 | day`) and the time (`hour << 16 | minute << 8 |
    /// second`), as the clock on the screen shows them.
    pub const TIME: u64 = 19;
    /// (flags): what the app is doing that the desktop should know: `status::BUSY` (closing
    /// its window only hides it), `status::RECORDING` (a red dot on its icon).
    pub const STATUS: u64 = 20;

    // What only a program with the right may ask for (`Program::rights` in the kernel).

    /// (on): `event::SCREEN` after each picture of the desktop's that changed (the screen
    /// right).
    pub const SCREEN_ON: u64 = 21;
    /// (picture, room, rects, room for rects) -> how many rectangles changed, and the main
    /// screen's size (`width << 32 | height`): the picture (a whole screen, a row after
    /// another) brought up to date where it changed since the last call, and each such
    /// rectangle as four 32-bit numbers (x, y, width, height). Too many: one, the whole
    /// screen.
    pub const SCREEN: u64 = 22;
    /// (buffer, room) -> bytes: the windows on the screen, back to front, the app's own left
    /// out, a line each: "id x y width height name", tabs between.
    pub const WINDOWS: u64 = 23;
    /// (size 1-3, buffer, room in pixels) -> `width << 32 | height`, and `hot x << 40 | hot
    /// y << 20 | box`: the pointer's picture as the screen shows it at that size.
    pub const POINTER_PICTURE: u64 = 24;
    /// (on): the computer's own sound kept for `TAKE_DESK` (the sound-in right).
    pub const DESK_ON: u64 = 25;
    /// (buffer, room) -> bytes: what the computer played since the last call, in pieces:
    /// when it's heard (`cpu::now_us`, 64 bits), how many 16-bit numbers follow (32 bits),
    /// then the left-and-right sound. A piece that doesn't fit waits for the next call.
    pub const TAKE_DESK: u64 = 26;
    /// (which input, buffer, room) -> its name's length (the name in the buffer), or
    /// `NONE` and why in the buffer: the microphone (`hda::AUTO`: the best one) listened to.
    pub const MIC_ON: u64 = 27;
    /// The microphone isn't listened to any more.
    pub const MIC_OFF: u64 = 28;
    /// (buffer, room in samples) -> samples: what the microphone heard since the last call
    /// (one 16-bit number a sample, 48,000 a second).
    pub const TAKE_MIC: u64 = 29;
    /// (buffer, room) -> bytes: the inputs there are, a line each: "key plugged name place"
    /// (plugged: 1, 0, or 2 for not known), tabs between.
    pub const INPUTS: u64 = 30;
    /// (on): the camera's pictures wanted (the camera right).
    pub const CAMERA_ON: u64 = 31;
    /// (picture, room in pixels) -> `width << 32 | height` of the camera's newest picture if
    /// it's new and fits (0xAARRGGBB), 0 if there's no new one, `NONE` if it doesn't fit
    /// (and how many pixels it needs).
    pub const TAKE_CAMERA: u64 = 32;
    /// (name, bytes, total size, room for the name) -> a handle, and the name's length: a
    /// file of that size begun in Videos > Recordings in Theos storage (the videos right);
    /// the name it was given (another if that one's taken) written back. `NONE`: it couldn't.
    pub const SAVE_BEGIN: u64 = 33;
    /// (handle, where, data, bytes) -> 0, or `NONE`: part of the file written.
    pub const SAVE_PART: u64 = 34;
    /// (handle, keep) -> 0, or `NONE`: the file finished (`keep` 1) or given up.
    pub const SAVE_END: u64 = 35;

    // Files and the other services every app with the files right may use.

    /// (request, bytes, reply buffer, room) -> the reply's length, or `NONE` and the length
    /// it needs (asking again with as much room gets the same reply, not done twice): a file
    /// operation in Theos storage, on a USB drive or on the boot stick (`wire::op`), done on
    /// the first core. Entries come with handles (`wire`); only what Theos has shown the app
    /// can be read or written (the files right).
    pub const FS: u64 = 36;
    /// (text, bytes, seconds): a notice along the bottom of the desktop.
    pub const NOTICE: u64 = 37;
    /// (name, bytes): the app with that name opened (as the Applications menu names it).
    pub const OPEN_APP: u64 = 38;
    /// (what, value, text, bytes) -> answers: reading aloud with Theos's voice (`speak`).
    pub const SPEAK: u64 = 39;
    /// (buffer, room) -> bytes: the settings, as Settings.txt holds them.
    pub const SETTINGS: u64 = 40;
    /// (name, bytes, buffer, room) -> length, or `NONE`: one of the app's own files in Theos
    /// storage (each person has their own; only those its program lists).
    pub const OWN_READ: u64 = 41;
    /// (name, bytes, data, length) -> 0, or `NONE`.
    pub const OWN_WRITE: u64 = 42;
    /// (what, which) : point at something on the desktop for the Guide (`what` 1: an app's
    /// icon, 2: the Applications button, 3: the power button...).
    pub const HINT: u64 = 43;
    /// (folder, bytes, name, bytes) packed as `wire` text in a buffer: (request, bytes) -> 0
    /// or `NONE`: a photo (JPEG) kept in Photos > folder, where Photos sees it at once.
    pub const SAVE_PHOTO: u64 = 44;
    /// (player) -> `busy_for(player) | sounding << 1 | available << 2` and who has the sound
    /// now; `SOUND_CLOCK` -> frames played since it started, and where the next queued one
    /// will play.
    pub const SOUND_INFO: u64 = 45;
    pub const SOUND_CLOCK: u64 = 46;
    /// (buffer, room) -> how many cameras there are, and why the camera didn't start (its
    /// length; the words in the buffer; 0: it did, or hasn't been asked to).
    pub const CAMERA_STATE: u64 = 47;
    /// (buffer, room) -> bytes (`wire`), or `NONE` and the room needed: the printers there
    /// are, each its kind (1 USB, 2 the network, 3 the test printer) and number, name,
    /// colour or not, the papers it takes (a bit for each of `print::Paper::ALL`) and its
    /// dots per inch. The print right.
    pub const PRINTERS: u64 = 48;
    /// (pixels, width, height): one page to print, drawn at 100 pixels per inch, kept by
    /// Theos until `PRINT`. The print right.
    pub const PRINT_PAGE: u64 = 49;
    /// (request, bytes): print the pages handed over with `PRINT_PAGE` (`wire`: the
    /// printer's kind and number, then paper, pages per sheet, fill, colour and copies) ->
    /// 0, or `NONE` (no such printer, or nothing to print). The print right.
    pub const PRINT: u64 = 50;
    /// (text, bytes): what the window's title says now (a document's name).
    pub const TITLE: u64 = 51;
    /// (request, bytes): something being read or worked on, for the desktop's "carry on"
    /// cards (`wire`: file name, size, title).
    pub const RECENT: u64 = 52;
    /// (buffer, room) -> bytes, or `NONE`: what the desktop asked the app to open
    /// (`event::OPEN`), as `wire`: 1 a file in Theos storage (its folder's entry, then its
    /// own), 2 a file on a USB drive (drive, volume, entry), 3 a file by its name (name,
    /// size), 4 words to look up, 5 the app's own item by its place in its list (a note or
    /// a person the search found), 6 a file on the drive Theos started from (its entry), 7
    /// photos to show (where they're from, which to open or `u32::MAX`, how many, and each:
    /// 0 in Theos storage (folder, file), 1 on a USB drive (drive, volume, file), 2 on the
    /// drive Theos started from or loaded with it (file)).
    pub const TAKE_OPEN: u64 = 53;
    /// (text, bytes): ring, as an alarm does (the reminder notice and its chime, until it's
    /// dismissed): the Clock's timer when it's done.
    pub const RING: u64 = 54;
    /// (text, bytes): something was just deleted: the notice says so, with Undo beside it for
    /// ten seconds (`event::UNDO` if it's pressed).
    pub const OFFER_UNDO: u64 = 55;
    /// (app's name, bytes, file's handle, its folder's handle or 0): open that file in that
    /// app (Music's "Edit" in the Sound Editor). "?" for the name: in whichever app opens such
    /// files, as Files would (the Terminal's `open`).
    pub const OPEN_IN: u64 = 56;
    /// (file's handle): use this photo as the desktop's background (`SET_PICTURE`: as the
    /// person's picture, for People). The files right.
    pub const SET_WALLPAPER: u64 = 57;
    pub const SET_PICTURE: u64 = 58;
    /// (request, bytes): print these photos as Photos always has (`wire`: the printer's kind
    /// and number, paper, photos per sheet, fill, colour, copies, then how many and each
    /// photo's handle and its folder's or 0) -> 0, or `NONE`. The print right.
    pub const PRINT_PHOTOS: u64 = 59;
    /// (text, bytes): change these settings ("key=value" lines), only the keys its program
    /// lists (Photo Frame's, Photos' slideshow choices) -> 0, or `NONE`.
    pub const CHANGE_SETTINGS: u64 = 60;
    /// (list, bytes): the photos full screen now, one after another (Photo Frame's Start,
    /// Photos' Slideshow): the photos in the list (`wire`: how many, then each one's file and
    /// folder handles, as for `PRINT_PHOTOS`), or with none (0, 0) every photo in Theos storage.
    pub const SLIDESHOW: u64 = 61;
    /// (request, bytes): show this video picture in the window (`wire`: the Y, U and V planes
    /// as an address and a length each, the Y stride, where the picture starts in them, its
    /// width and height, 1 BT.709 + 2 full range, then where in the window: x, y, w, h).
    /// Theos puts it on the display engine's overlay plane where it can, else converts it on
    /// every core, and draws just that part of the screen again when only it changed.
    /// The app paints the picture's place in this colour (`VIDEO_KEY`) where the picture
    /// shows, and draws whatever goes over it (titles, buttons) in other colours.
    pub const VIDEO_FRAME: u64 = 62;
    /// No video picture in the window any more.
    pub const VIDEO_OFF: u64 = 63;
    /// (on): the window fills the main screen (a video full screen), or not.
    pub const FULLSCREEN: u64 = 64;
    /// (what, ...): H.264 decoded by Theos with the graphics chip's video engine, for a
    /// computer that has one (`h264` below).
    pub const H264: u64 = 65;
    /// (what, ...): a model's triangles drawn by the graphics chip's render engine, for a
    /// computer whose engine Theos uses (`render3d` below).
    pub const RENDER3D: u64 = 66;
    /// (request, bytes): keep a file from a USB drive in Theos storage, copied in the
    /// background (`later.rs`; programs with the files right): `wire` strings: its path on the
    /// drive, then (u64) its size, where it goes in Theos storage, and the file there it
    /// replaces once it's whole ("" for none) -> 0, or `NONE` (no storage).
    pub const KEEP_FROM_USB: u64 = 67;
    /// (wide, tall): how big the program would like its window's inside to be, in dots (a
    /// small app needn't have a window the size of the screen). Theos fits that to the
    /// screen and to the smallest the app's window may be made; a window that fills the
    /// screen stays as it is.
    pub const WINDOW_SIZE: u64 = 68;
    /// Machine code the app has made (a = where its bytes are, b = how many: 4 MiB at the
    /// most), put by Theos in memory of the app's that may be run and may not be written,
    /// which is the only way an app comes by any. Answers where it is (0: it couldn't be,
    /// or the app has had 32 MiB of it). It stays until the app ends.
    pub const CODE: u64 = 69;
    /// Another window of the app's own, beside its first (`leaf`): a = what to do, with
    /// which window (1 to 7) in the next byte up. Theos shows it in one of the windows
    /// kept for people's own programs, if one is free. What happens in it comes as the
    /// usual events with the window's number in the next byte up of `kind`
    /// (`event::SIZE | 2 << 8`: the second window's inside is now that size).
    pub const LEAF: u64 = 70;
    /// What the computer has to say for itself: a = which (`about`). Answers the figure,
    /// or `NONE` where there's none to give (a battery's, on a computer without one).
    pub const ABOUT: u64 = 71;
    /// Something the app has made, kept by Theos for the next time the app is opened,
    /// until Theos restarts (in memory, never on a drive: a = where its 32-byte key is,
    /// b = where its bytes are, c = how many: 16 MiB at the most). Kept for this program
    /// alone; what's been kept longest without being asked for is let go of first when
    /// there's too much. Answers 1 (kept) or 0. (A Bravo program made ready, machine code
    /// and all, is the first such thing: `bravo::image`.)
    pub const KEEP: u64 = 72;
    /// What was kept under a key (a = where the key is, b = where to put it, c = room for
    /// how many bytes): answers how many bytes there are (put there if they fit), or
    /// `NONE` if nothing is kept under it.
    pub const KEPT: u64 = 73;
    /// A month's days, as the Calendar shows them, worked out by Theos's part in Bravo for
    /// the town chosen in Settings (a = the year << 8 | the month, b = where to put them, c
    /// = room for how many bytes): a line a day, the 1st first, with its holiday ("" for
    /// none), the moon's phase that falls on it (0 new, 1 first quarter, 2 full, 3 last
    /// quarter, -1 none), and the sun's and the moon's lines in words ("" with no town), a
    /// tab between each. Answers how many bytes (put there if they fit), or `NONE`.
    pub const DAYS: u64 = 74;
    /// One of the functions of Theos's parts in Bravo, asked for by an app (`bravo_values`): the
    /// request's address and length, and where the answer goes and how much room there is.
    /// Answers the answer's length (put there if it fit: an app with too little room asks
    /// again with that much), or `NONE` (no such function an app may ask for, or what it was
    /// handed isn't what it takes).
    pub const PART: u64 = 75;
    /// Parts of Theos built on this computer (`own`; the Terminal alone may): the request's
    /// address and length (a byte for what's asked, then what goes with it, as `wire` has it),
    /// and where the answer goes and how much room there is: a byte (1: done; 0: not; 2: it's
    /// going on, `own::GO`), then text. Answers the answer's length, cut short where the room ends, or `NONE`.
    pub const OWN: u64 = 76;
    /// A part the app carries, built anew on this computer (`own.rs`): a and b = its name, c and
    /// d = where its bytes made ready go and how much room there is. Answers how many they are
    /// (put there if they fit; 0 or `NONE`: there's no such part built here). Or b = its name, a new
    /// line and why it stopped: nobody is given it any more.
    pub const BUILT: u64 = 77;

    /// What `READ` and `WRITE` answer when they can't.
    pub const NONE: u64 = u64::MAX;
}

/// What `call::OWN` can be asked (`own.rs`), and what goes with it. `LIST`: the sources
/// Theos carries, a line each: its name and a sum of its bytes, in hexadecimal. `SOURCE`
/// (a name): its text. `BUILD` (how many, 32 bits, then a name and a text for each): these
/// in place of the ones carried, none putting every part back. `CHECK`: every part made again
/// from the sources Theos carries, and held to the one it carries, byte for byte. `ANYWAY`: as
/// `BUILD`, and used whatever comes of trying them. `TEST`: every part in use asked what it
/// was held to, and the language's tests made and run. These go on by themselves for as long as somebody asks after them: what's answered is how far it is
/// in hundredths and what was made last, and `GO` asks again; then what was done or what's
/// wrong, a line each. `STOP`: it isn't wanted any more. `STATE`: how things stand, a line
/// each. `ASK`: Theos asks the person whether parts built here may be used on this computer. `OFF`: they may not any more.
/// `BASE`: which state of Theos's sources this Theos was built from, for their history to go on
/// from (`history.bravo`; as tools/bravotest/src/historybase.rs writes it, after a line `now`,
/// the seconds since 1970 in UTC and how far the town's clock is from that, as git has it).
pub mod own {
    pub const LIST: u8 = 1;
    pub const SOURCE: u8 = 2;
    pub const BUILD: u8 = 3;
    pub const STATE: u8 = 4;
    pub const ASK: u8 = 5;
    pub const OFF: u8 = 6;
    pub const CHECK: u8 = 7;
    pub const GO: u8 = 8;
    pub const STOP: u8 = 9;
    pub const ANYWAY: u8 = 10;
    pub const TEST: u8 = 11;
    pub const BASE: u8 = 12;

    /// A sum of a text's bytes (FNV-1a, 64 bits): to tell one from another.
    pub fn sum(b: &[u8]) -> u64 {
        b.iter().fold(0xCBF2_9CE4_8422_2325, |h, x| (h ^ *x as u64).wrapping_mul(0x0000_0100_0000_01B3))
    }
}

/// What `call::ABOUT` can be asked: how many bytes of memory Theos has to give out, how
/// many of them aren't in use, and how full the battery is (0 to 100).
pub mod about {
    pub const MEMORY: u64 = 1;
    pub const MEMORY_FREE: u64 = 2;
    pub const BATTERY: u64 = 3;
    /// Today where the computer is (Settings, Date & time: the town; `NONE` when none is
    /// chosen): when the sun rises and sets, in minutes after midnight on the town's clock
    /// (`NONE`: it doesn't today), and how many minutes it's up (1440: all day).
    pub const SUNRISE: u64 = 4;
    pub const SUNSET: u64 = 5;
    pub const DAYLIGHT: u64 = 6;
    /// The moon at the day's middle: the angle from the sun to it along the sky in tenths
    /// of a degree (0 new, 1800 full), how much of it is lit, in hundredths, << 16, and its
    /// phase << 32 (0 new moon, 1 waxing crescent ... 7 waning crescent).
    pub const MOON: u64 = 7;
}

/// What `call::LEAF` does (in a's lowest byte). `OPEN` (b, c = words; `wire`: the window's
/// title, how wide and how tall its inside is asked to be): the window is asked for, or,
/// if the app has it already, its title and size are changed -> 0, or `NONE` (no such
/// window number). `CLOSE`: it goes. `PIXELS` (b = pixels, c = width, d = height): its
/// picture, as `call::PIXELS` is the first window's. `TITLE` (b, c = text). The person
/// closing it is `event::CLOSE` with its number; it's gone then, and `OPEN` asks for it
/// again. Theos has no window free for it: `event::CLOSE` likewise.
pub mod leaf {
    pub const OPEN: u64 = 1;
    pub const CLOSE: u64 = 2;
    pub const PIXELS: u64 = 3;
    pub const TITLE: u64 = 4;
}

/// What an app is told.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Event {
    pub kind: u32,
    pub a: i32,
    pub b: i32,
    pub c: i32,
    /// Theos's ticks when it happened (the low 32 bits), not when the app got to it: for a
    /// double-click, say.
    pub t: u32,
}

pub mod event {
    /// The window's inside is `a` by `b` pixels (first thing, and whenever it changes):
    /// draw the picture at that size. For an app that draws at the screen's own pixels when
    /// asked (`status::NATIVE`), `c` is the scale in halves (3: 1.5 times, 4: twice; 0 or 2:
    /// one to one): its picture is then that many times `a` by `b` (`(a·c + 1) / 2`), drawn
    /// in `a` by `b` layout pixels (`Canvas::with_scale`).
    pub const SIZE: u32 = 1;
    /// A button went down at (`a`, `b`); `c`: 1 the left button, 2 the right.
    pub const PRESS: u32 = 2;
    /// The button came up at (`a`, `b`).
    pub const RELEASE: u32 = 3;
    /// A key went down or came up: scancode `a` (set 1, as keyboards send them, 0x80 added
    /// when it comes up; `call::KEY` says what it types).
    pub const KEY: u32 = 4;
    /// The pointer moved to (`a`, `b`) with the button held (a drag; `c` 1), or over the
    /// window with no button held (`c` 0; only some apps are told: Photos' editor).
    pub const MOVE: u32 = 5;
    /// The wheel turned over the window: `a` steps, down positive, the pointer at (`b`, `c`).
    pub const WHEEL: u32 = 6;
    /// The frame asked for with `call::FRAMES`: `a` is Theos's ticks now.
    pub const FRAME: u32 = 7;
    /// The window came to the front (`a` 1) or another did (`a` 0). Only the app in front
    /// has the keyboard and the sound.
    pub const FOCUS: u32 = 8;
    /// The desktop's picture changed (`call::SCREEN_ON`): the pointer at (`a`, `b`) on the
    /// main screen (-1 if it's elsewhere), `c` 1 if the app's own window is showing.
    pub const SCREEN: u32 = 9;
    /// A click on the desktop at (`a`, `b`) on the main screen (the screen right).
    pub const CLICK: u32 = 10;
    /// A key pressed for the app from anywhere (the hotkeys right): `a` 1 Ctrl+Alt+R, 2
    /// Ctrl+Alt+P.
    pub const HOTKEY: u32 = 11;
    /// Theos storage or a USB drive came or went, or files changed: lists made before may
    /// be out of date.
    pub const CHANGED: u32 = 12;
    /// Something to open, from elsewhere on the desktop (Files, the search, a "carry on"
    /// card): `call::TAKE_OPEN` brings it.
    pub const OPEN: u32 = 13;
    /// The window was closed: keep what needs keeping, then end (in two seconds Theos ends
    /// the app whatever it's doing).
    pub const CLOSE: u32 = 14;
    /// Undo was pressed on the notice `call::OFFER_UNDO` showed: put back what was deleted.
    pub const UNDO: u32 = 15;
    /// For the app that plays music: a media key (`a`: 1 play or pause, 2 next, 3 previous,
    /// 4 stop), or 5: pause, the computer is going to sleep.
    pub const MEDIA: u32 = 16;
    /// For an app that wants every move and every button (the 3D Editor: the middle button
    /// turns the view, a move with none held carries what's being moved): `a`, `b` where,
    /// `c` the buttons held now (1 left, 2 right, 4 middle) and before, times 256. Sent
    /// instead of PRESS, MOVE and RELEASE once the app has asked (`call::STATUS`'s
    /// `status::MOUSE`).
    pub const MOUSE: u32 = 17;
    /// For trying the layer itself (boot option "failtest"): go wrong on purpose, the way
    /// `a` says. 0: a panic; 1: read where nothing is; 2: a loop that never ends; 3: write
    /// into Theos's own memory; 4: ask for memory without end; 5: an instruction only
    /// Theos may use; 6: run out of stack; 7: a call with values that make no sense; 8: a
    /// loop that never ends in a part of shared work; 9: a fault in one.
    pub const TEST: u32 = 99;
}

/// What `call::SPEAK` does.
pub mod speak {
    /// (from, text): read it aloud for `from` (the kernel's `speak` numbers apps by).
    pub const SAY: u64 = 1;
    pub const STOP: u64 = 2;
    /// (from) -> `active | reading_for(from) << 1 | finished(from) << 2 | paused << 3`, and
    /// where in the sentence it is (`start << 32 | index`).
    pub const STATE: u64 = 3;
    pub const PAUSE: u64 = 4;
    /// (from, buffer, room) -> its length: the sentence being read (`wire`: where it starts
    /// in the text, which sentence of how many, paused or not, the sentence); `NONE` if
    /// nothing is being read.
    pub const NOW: u64 = 5;
    /// (from) -> 1 if reading for `from` has come to its end since this was last asked.
    pub const FINISHED: u64 = 6;
    /// (what) -> how dictation stands after it (`listen::state`: bit 0, it's offered; bit
    /// 1, it's on; bit 2, something is being said; bit 3, what was said is still being
    /// worked out or typed; bit 4, the listening file is still being read). What's said
    /// into the microphone is typed where the keys go, as a keyboard would type it. `what`
    /// 0: switch it off; 1: switch it on; anything else: only ask.
    pub const DICTATE: u64 = 7;
}

/// Where an app's video picture shows through its own (`call::VIDEO_FRAME`): the colour the
/// display engine's overlay plane shows through too.
pub const VIDEO_KEY: u32 = 0x0B_02_14;

/// What `call::H264` does: `OPEN` (avcC, bytes, Annex B or not) -> 0, or `NONE` (no engine:
/// decode it yourself); `DECODE` (packet, bytes); `POP` (buffer, room) -> the next picture in
/// display order (`wire`: width, height, stride, crop x, crop y, 1 BT.709 + 2 full range,
/// then the Y, U and V planes as data), `NONE` and the room needed, or `NONE` and 0 if there
/// is none; `FLUSH`, `RESET`, `CLOSE`.
pub mod h264 {
    pub const OPEN: u64 = 1;
    pub const DECODE: u64 = 2;
    pub const POP: u64 = 3;
    pub const FLUSH: u64 = 4;
    pub const RESET: u64 = 5;
    pub const CLOSE: u64 = 6;
}

/// What `call::RENDER3D` does. `CAN` -> 0 if the render engine draws triangles here, else
/// `NONE` (the app draws them itself). `DRAW` (request, bytes; `wire`: width, height, then
/// as (address, count) pairs the picture (32-bit pixels: drawn over, and the result left in
/// it), the corners (nine floats each: x, y in pixels, z 0 near to 1 far, the texture's u, v
/// and 1 over the distance, the light's three), the highlights' corners (the same, the
/// light being the shine; 0 for none) and the triangles (three corner numbers each); then
/// the texture's width and height (up to 256 each), its address and count, and 1 if it
/// repeats) -> 0, or `NONE` if it couldn't this time. `FREE`: the engine's memory for it let
/// go (a 3D stage's too).
///
/// A 3D stage's whole scenes (what `g3d::chip` describes; an app's stage is given these
/// calls as its chip): `SCENES` -> what the chip draws of them here (`g3d::chip::can`'s
/// bits; 0: nothing). `PICTURE` (request, bytes; `wire`: the picture's number, width,
/// height, and the address of its 32-bit pixels) -> 0: the chip has it under that number
/// from now on. `FORGET` (the number). `SCENE` (request, bytes; `wire`: width, height,
/// flags (`g3d::chip::flag`), the addresses of the picture, its depths (floats) and the
/// light picture, then as (address, count) pairs the corners (floats, twelve a corner), the
/// corner numbers and the parts (words, eight a part)) -> 0 once it's drawn and whatever was
/// asked back is in the app's memory; `NONE`: it couldn't (the app's stage then draws by
/// itself). Every corner number and picture is checked before the chip sees it.
pub mod render3d {
    pub const CAN: u64 = 1;
    pub const DRAW: u64 = 2;
    pub const FREE: u64 = 3;
    pub const SCENES: u64 = 4;
    pub const PICTURE: u64 = 5;
    pub const FORGET: u64 = 6;
    pub const SCENE: u64 = 7;
}

/// How file requests and replies are put (`call::FS`): little-endian numbers, text as a
/// 16-bit length and its bytes, data as a 32-bit length and its bytes. An entry: its
/// handle (32 bits, never 0), folder or not (8), size (64), last change (32), name.
pub mod wire {
    use alloc::string::String;
    use alloc::vec::Vec;

    pub mod op {
        pub const ROOT: u8 = 1;
        pub const LIST: u8 = 2;
        pub const READ: u8 = 3;
        pub const READ_PART: u8 = 4;
        pub const SAVE: u8 = 5;
        pub const CREATE: u8 = 6;
        pub const MKDIR: u8 = 7;
        pub const NAMES: u8 = 8;
        pub const VIDEOS_DIR: u8 = 9;
        pub const DOCUMENTS_DIR: u8 = 10;
        pub const IMPORT_FOLDER: u8 = 11;
        pub const ALL: u8 = 12;
        pub const BEGIN: u8 = 13;
        pub const PART: u8 = 14;
        pub const FINISH: u8 = 15;
        pub const ABORT: u8 = 16;
        pub const HAS: u8 = 17;
        pub const SOURCES: u8 = 30;
        pub const USB_ROOT: u8 = 31;
        pub const USB_LIST: u8 = 32;
        pub const USB_READ: u8 = 33;
        pub const USB_READ_PART: u8 = 34;
        pub const DRIVE_READ_PART: u8 = 35;
        pub const USB_KIND: u8 = 36;
        pub const IS_PHONE: u8 = 37;
        /// The files in a folder of the drive Theos started from (the books and songs that
        /// come on the stick): its name -> entries.
        pub const BOOT_LIST: u8 = 40;
        /// The photos the boot loader loaded with Theos (shown when there's no Theos
        /// storage): entries, read like any.
        pub const LOADED_PHOTOS: u8 = 41;
        /// Photos' editing in Theos storage: (folder, file) -> whether a copy of the original
        /// is kept (`BACKUP_OF`); the original put back (`REVERT`, -> its entry); the file
        /// replaced by an edited one, the original kept (`REPLACE`: folder, file, ext, bytes
        /// -> the entry); an edited copy beside it (`SAVE_COPY`: folder or 0, name, ext, bytes
        /// -> folder's and file's entries); into the Recycle bin (`RECYCLE`: folder, file ->
        /// its name there); and back (`UNRECYCLE`: that name).
        pub const BACKUP_OF: u8 = 18;
        pub const REVERT: u8 = 19;
        pub const REPLACE: u8 = 20;
        pub const SAVE_COPY: u8 = 21;
        pub const RECYCLE: u8 = 22;
        pub const UNRECYCLE: u8 = 23;
        /// Moving things about in Theos storage (the Terminal): another name where it is
        /// (`RENAME`: folder, file or folder, name -> its entry); into another folder (`MOVE`:
        /// file or folder, folder -> its entry); how much room there is (`SPACE` -> u64 free,
        /// u64 in all).
        pub const RENAME: u8 = 24;
        pub const MOVE: u8 = 25;
        pub const SPACE: u8 = 26;
        /// (name) -> whether something of this name at the top of Theos storage is Theos's
        /// own (its settings, the Recycle bin...), which Files doesn't show.
        pub const OWN: u8 = 27;
    }

    /// A reply's first byte: 0 all went well; 1-8 the file system's error (`FsError`, in its
    /// order, plus one); `BAD` a handle Theos never gave, or a request it can't read.
    pub const OK: u8 = 0;
    pub const BAD: u8 = 100;

    #[derive(Default)]
    pub struct W(pub Vec<u8>);

    impl W {
        pub fn new() -> W {
            W(Vec::new())
        }
        pub fn u8(&mut self, v: u8) -> &mut W {
            self.0.push(v);
            self
        }
        pub fn u32(&mut self, v: u32) -> &mut W {
            self.0.extend_from_slice(&v.to_le_bytes());
            self
        }
        pub fn u64(&mut self, v: u64) -> &mut W {
            self.0.extend_from_slice(&v.to_le_bytes());
            self
        }
        pub fn str(&mut self, s: &str) -> &mut W {
            let n = s.len().min(u16::MAX as usize);
            let mut n = n;
            while !s.is_char_boundary(n) {
                n -= 1;
            }
            self.0.extend_from_slice(&(n as u16).to_le_bytes());
            self.0.extend_from_slice(&s.as_bytes()[..n]);
            self
        }
        pub fn bytes(&mut self, b: &[u8]) -> &mut W {
            self.0.extend_from_slice(&(b.len() as u32).to_le_bytes());
            self.0.extend_from_slice(b);
            self
        }
        pub fn entry(&mut self, handle: u32, is_dir: bool, size: u64, mtime: u32, name: &str) -> &mut W {
            self.u32(handle).u8(is_dir as u8).u64(size).u32(mtime).str(name)
        }
    }

    pub struct R<'a> {
        b: &'a [u8],
        at: usize,
    }

    impl<'a> R<'a> {
        pub fn new(b: &'a [u8]) -> R<'a> {
            R { b, at: 0 }
        }
        fn take(&mut self, n: usize) -> Option<&'a [u8]> {
            let s = self.b.get(self.at..self.at.checked_add(n)?)?;
            self.at += n;
            Some(s)
        }
        pub fn u8(&mut self) -> Option<u8> {
            self.take(1).map(|b| b[0])
        }
        pub fn u32(&mut self) -> Option<u32> {
            self.take(4).map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        }
        pub fn u64(&mut self) -> Option<u64> {
            self.take(8).map(|b| u64::from_le_bytes(b.try_into().unwrap()))
        }
        pub fn str(&mut self) -> Option<String> {
            let n = u16::from_le_bytes(self.take(2)?.try_into().unwrap()) as usize;
            String::from_utf8(self.take(n)?.to_vec()).ok()
        }
        pub fn bytes(&mut self) -> Option<&'a [u8]> {
            let n = self.u32()? as usize;
            self.take(n)
        }
        /// An entry: (handle, folder, size, last change, name).
        pub fn entry(&mut self) -> Option<(u32, bool, u64, u32, String)> {
            Some((self.u32()?, self.u8()? != 0, self.u64()?, self.u32()?, self.str()?))
        }
    }
}

/// `call::STATUS`'s flags.
pub mod status {
    pub const BUSY: u64 = 1;
    pub const RECORDING: u64 = 2;
    /// Something is playing: no screensaver, no sleeping when idle.
    pub const AWAKE: u64 = 4;
    /// Every move and button as `event::MOUSE`.
    pub const MOUSE: u64 = 8;
    /// It holds the pointer (something follows it about): every move comes to it, wherever
    /// the pointer is, as while a button is held.
    pub const CAPTURED: u64 = 16;
    /// It can draw at the screen's own pixels (`event::SIZE`'s scale): at a larger text size
    /// its picture is placed as it is, sharp, rather than enlarged.
    pub const NATIVE: u64 = 32;
}

/// A key as `call::KEY` answers it: `kind << 32 | value` (a character, or F's number).
pub mod key {
    pub const NONE: u64 = 0;
    pub const CHAR: u64 = 1;
    pub const ENTER: u64 = 2;
    pub const BACKSPACE: u64 = 3;
    pub const DELETE: u64 = 4;
    pub const TAB: u64 = 5;
    pub const ESC: u64 = 6;
    pub const LEFT: u64 = 7;
    pub const RIGHT: u64 = 8;
    pub const UP: u64 = 9;
    pub const DOWN: u64 = 10;
    pub const HOME: u64 = 11;
    pub const END: u64 = 12;
    pub const PAGE_UP: u64 = 13;
    pub const PAGE_DOWN: u64 = 14;
    pub const CTRL: u64 = 15;
    pub const F: u64 = 16;
    pub const MENU: u64 = 17;

    /// The keyboard's state between keys, as `call::KEY` takes and gives it: these bits,
    /// and an accent waiting for its letter from bit 8 up.
    pub const SHIFT: u64 = 1;
    pub const CTRL_HELD: u64 = 2;
    pub const ALT: u64 = 4;
    pub const CAPS: u64 = 8;
    pub const ALTGR: u64 = 16;
    pub const E0: u64 = 32;
    pub const AS_LABELLED: u64 = 64;
}

/// Where an app's memory is (the same on every computer): its program, the memory it asks
/// for as it goes, its stack (which ends where nothing is, so running out of it is caught),
/// the stacks its parts of shared work run on, and Theos's fonts, which every app reads
/// where they are instead of carrying its own copy.
pub mod layout {
    pub const IMAGE: u64 = 0x0040_0000;
    pub const IMAGE_END: u64 = 0x1000_0000;
    pub const HEAP: u64 = 0x1000_0000;
    pub const HEAP_END: u64 = 0x40_0000_0000;
    pub const STACK_TOP: u64 = 0x40_8000_0000;
    pub const STACK: u64 = 1024 * 1024;
    /// One page of Theos's own, for stopping an app that has had its turn (PCs).
    pub const TURN: u64 = 0x40_8001_0000;
    /// Stacks for parts of shared work: one for each core, `PART_STACK` long, a gap of
    /// nothing below each.
    /// Machine code an app has made (`call::CODE`), one piece after another with a page of
    /// nothing between.
    pub const CODE: u64 = 0x40_A000_0000;
    pub const CODE_END: u64 = 0x40_A200_0000;
    pub const PARTS: u64 = 0x40_8100_0000;
    pub const PART_STACK: u64 = 512 * 1024;
    pub const PART_GAP: u64 = 1024 * 1024;
    pub const MAX_CORES: u64 = 64;
    /// Theos's fonts, read-only: a page saying where each is (`FONT_COUNT` pairs of
    /// address and length, as 64-bit numbers), then the fonts.
    pub const FONTS: u64 = 0x41_0000_0000;
    pub const FONT_COUNT: usize = 10;
    /// The end of what an app may use.
    pub const END: u64 = 0x42_0000_0000;
}

/// Values handed to one of Theos's parts in Bravo by an app, and given back (`call::PART`),
/// as bytes: a kind's byte and then what it holds. A request is the part's name, the
/// function's (a byte of length each) and its values as a list.
pub mod bravo_values {
    use alloc::string::String;
    use alloc::vec::Vec;

    #[derive(Clone, Debug, PartialEq)]
    pub enum Val {
        Nothing,
        Whole(i64),
        Number(f64),
        Truth(bool),
        Text(String),
        List(Vec<Val>),
        /// A record: its name (as the part calls it) and its fields in order.
        Record(String, Vec<Val>),
        /// A list of bytes, a byte each (a part's `list of byte`; handed over as a list of
        /// whole numbers from 0 to 255 too).
        Bytes(Vec<u8>),
    }

    impl Val {
        /// A whole number's value (0 for anything else).
        pub fn whole(&self) -> i64 {
            if let Val::Whole(w) = self { *w } else { 0 }
        }
        /// A whole number's, or nothing.
        pub fn maybe(&self) -> Option<i64> {
            if let Val::Whole(w) = self { Some(*w) } else { None }
        }
        pub fn truth(&self) -> bool {
            matches!(self, Val::Truth(true))
        }
        /// A number's value (0 for anything else).
        pub fn number(&self) -> f64 {
            if let Val::Number(n) = self { *n } else { 0.0 }
        }
        /// A text's words ("" for anything else).
        pub fn text(&self) -> String {
            if let Val::Text(t) = self { t.clone() } else { String::new() }
        }
        /// A list's items, or a record's fields (none for anything else).
        pub fn items(&self) -> &[Val] {
            match self {
                Val::List(v) | Val::Record(_, v) => v,
                _ => &[],
            }
        }
        /// A list's texts.
        pub fn texts(&self) -> Vec<String> {
            self.items().iter().map(|v| v.text()).collect()
        }
        /// The `n`th field of a record (counted from 0; nothing if there's none).
        pub fn field(&self, n: usize) -> &Val {
            self.items().get(n).unwrap_or(&Val::Nothing)
        }
        /// A list's whole numbers (0 for anything else).
        pub fn wholes(&self) -> Vec<i64> {
            self.items().iter().map(|v| v.whole()).collect()
        }
        /// A list of bytes' bytes, written either way (as bytes, or whole numbers; none for
        /// anything else).
        pub fn byte_list(&self) -> Vec<u8> {
            match self {
                Val::Bytes(b) => b.clone(),
                Val::List(v) => v.iter().map(|x| x.whole() as u8).collect(),
                _ => Vec::new(),
            }
        }
        /// Texts as a list.
        pub fn of_texts<T: AsRef<str>>(texts: &[T]) -> Val {
            Val::List(texts.iter().map(|t| Val::Text(String::from(t.as_ref()))).collect())
        }
    }

    /// How deep values may be inside each other, and how many items a list may have.
    const DEEPEST: u32 = 16;
    const MOST: usize = 1 << 20;

    pub fn put(v: &Val, out: &mut Vec<u8>) {
        match v {
            Val::Nothing => out.push(0),
            Val::Whole(w) => {
                out.push(1);
                out.extend(w.to_le_bytes());
            }
            Val::Number(n) => {
                out.push(2);
                out.extend(n.to_bits().to_le_bytes());
            }
            Val::Truth(t) => out.extend([3, *t as u8]),
            Val::Text(t) => {
                out.push(4);
                out.extend((t.len() as u32).to_le_bytes());
                out.extend(t.as_bytes());
            }
            Val::List(items) => {
                out.push(5);
                out.extend((items.len() as u32).to_le_bytes());
                items.iter().for_each(|i| put(i, out));
            }
            Val::Bytes(b) => {
                out.push(7);
                out.extend((b.len() as u32).to_le_bytes());
                out.extend(b);
            }
            Val::Record(name, fields) => {
                out.push(6);
                out.push(name.len().min(255) as u8);
                out.extend(&name.as_bytes()[..name.len().min(255)]);
                out.extend((fields.len() as u32).to_le_bytes());
                fields.iter().for_each(|f| put(f, out));
            }
        }
    }

    fn take<'a>(b: &'a [u8], at: &mut usize, n: usize) -> Option<&'a [u8]> {
        let s = b.get(*at..at.checked_add(n)?)?;
        *at += n;
        Some(s)
    }

    fn word(b: &[u8], at: &mut usize) -> Option<usize> {
        Some(u32::from_le_bytes(take(b, at, 4)?.try_into().ok()?) as usize)
    }

    /// A value from bytes (None: they aren't one, or it's too deep or too long).
    pub fn get(b: &[u8], at: &mut usize) -> Option<Val> {
        get_deep(b, at, 0)
    }

    fn get_deep(b: &[u8], at: &mut usize, deep: u32) -> Option<Val> {
        if deep > DEEPEST {
            return None;
        }
        Some(match take(b, at, 1)?[0] {
            0 => Val::Nothing,
            1 => Val::Whole(i64::from_le_bytes(take(b, at, 8)?.try_into().ok()?)),
            2 => Val::Number(f64::from_bits(u64::from_le_bytes(take(b, at, 8)?.try_into().ok()?))),
            3 => Val::Truth(take(b, at, 1)?[0] != 0),
            4 => {
                let n = word(b, at)?;
                Val::Text(String::from(core::str::from_utf8(take(b, at, n)?).ok()?))
            }
            5 => {
                let n = word(b, at)?;
                if n > MOST {
                    return None;
                }
                let mut items = Vec::new();
                for _ in 0..n {
                    items.push(get_deep(b, at, deep + 1)?);
                }
                Val::List(items)
            }
            6 => {
                let len = take(b, at, 1)?[0] as usize;
                let name = String::from(core::str::from_utf8(take(b, at, len)?).ok()?);
                let n = word(b, at)?;
                if n > 4096 {
                    return None;
                }
                let mut fields = Vec::new();
                for _ in 0..n {
                    fields.push(get_deep(b, at, deep + 1)?);
                }
                Val::Record(name, fields)
            }
            7 => {
                let n = word(b, at)?;
                Val::Bytes(take(b, at, n)?.to_vec())
            }
            _ => return None,
        })
    }

    /// A request: the part, the function, and what it's handed.
    pub fn request(part: &str, function: &str, args: Vec<Val>) -> Vec<u8> {
        let mut out = Vec::new();
        for name in [part, function] {
            out.push(name.len().min(255) as u8);
            out.extend(&name.as_bytes()[..name.len().min(255)]);
        }
        put(&Val::List(args), &mut out);
        out
    }

    /// A request read back: the part, the function, and what it's handed.
    pub fn read_request(b: &[u8]) -> Option<(String, String, Vec<Val>)> {
        let mut at = 0;
        let mut name = || -> Option<String> {
            let len = take(b, &mut at, 1)?[0] as usize;
            Some(String::from(core::str::from_utf8(take(b, &mut at, len)?).ok()?))
        };
        let (part, function) = (name()?, name()?);
        let Val::List(args) = get(b, &mut at)? else { return None };
        (at == b.len()).then_some((part, function, args))
    }
}
