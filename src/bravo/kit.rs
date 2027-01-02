//! Bravo's sub-languages: the words for one kind of work each, which a program brings in
//! with a line at its top (`use graphics`, `use data`).
//!
//! They aren't languages apart. A program that draws and one that works out an average are
//! written in the same Bravo, checked by the same checker and laid out by the same formatter;
//! what `use` adds is a vocabulary: functions, and with `graphics` the colours' names and the
//! type `Colour`. Without the line those words are the program's own to use as it likes, so
//! a new sub-language can't break a program written before it.
//!
//! Each function says here what it takes and gives, which is all the checker needs. What
//! does the work is either here too (`data`: sums anyone can do, the same wherever Bravo
//! runs), or whoever runs the program (`graphics`: `Host::kit`, since only the host has a
//! picture to draw on).

use alloc::collections::BTreeMap;
use alloc::format;
use super::share::Counted;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use super::run::{Entries, Items, Key, Value};

/// What a sub-language's function takes and gives.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum T {
    Whole,
    Number,
    Truth,
    Text,
    Colour,
    /// A list of numbers (a list of whole numbers will do where one is taken).
    Numbers,
    /// A list of texts.
    Texts,
    /// How many of each text: a table of text to whole.
    Tally,
    /// A text, or nothing.
    MaybeText,
    /// A list of whole numbers; one, or nothing; and a whole number, or nothing.
    Wholes,
    MaybeWholes,
    /// A list of bytes, a byte each (a list of whole numbers will do where one is taken:
    /// each has to be from 0 to 255); one, or nothing.
    Bytes,
    MaybeBytes,
    MaybeWhole,
    /// A thing in a game's world; a list of them; one, or nothing.
    Thing,
    Things,
    MaybeThing,
    /// Taken: a value of any type. (`keep` keeps whatever it's given.)
    Anything,
    /// Given: a maybe of whatever type is wanted where the call stands (`kept`: the
    /// checker reads the type off the `let` it's for).
    FromContext,
    Nothing,
}

pub struct KitFn {
    pub name: &'static str,
    pub takes: &'static [(&'static str, T)],
    pub gives: T,
    /// It only works a value out from what it's given (so a `let` outside the functions
    /// may call it: `let sky = colour(120, 180, 240)`).
    pub pure: bool,
    /// Whether it waits for something (where a task gives the others their turn).
    pub waits: Waits,
}

/// Does a word wait?
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Waits {
    Never,
    /// Always: `wait`, `next_frame`.
    Always,
    /// Only when it has to (a note, when the line of notes is full).
    Maybe,
}

pub struct Kit {
    pub name: &'static str,
    /// What it's for, in a few words (the checker says it when the `use` line is missing).
    pub about: &'static str,
    pub functions: &'static [KitFn],
    /// Names that stand for a value (the colours).
    pub values: &'static [(&'static str, u32)],
    /// The work is done here (`native`), not by whoever runs the program.
    pub native: bool,
}

/// A function that does something, or asks whoever runs the program something.
const fn f(name: &'static str, takes: &'static [(&'static str, T)], gives: T) -> KitFn {
    KitFn { name, takes, gives, pure: false, waits: Waits::Never }
}

/// A function that waits for something.
const fn w(name: &'static str, takes: &'static [(&'static str, T)], gives: T, waits: Waits) -> KitFn {
    KitFn { name, takes, gives, pure: false, waits }
}

/// A function that only works a value out.
const fn v(name: &'static str, takes: &'static [(&'static str, T)], gives: T) -> KitFn {
    KitFn { name, takes, gives, pure: true, waits: Waits::Never }
}

use T::*;

/// Pictures: a paper to draw on, shapes, words, colours; frames for things that move; the
/// keys and the pointer for things that are steered. Where (0, 0) is the paper's top left
/// corner, x goes right and y goes down, in the paper's own dots.
pub const GRAPHICS: Kit = Kit {
    name: "graphics",
    about: "drawing",
    native: false,
    functions: &[
        f("paper", &[("wide", Whole), ("tall", Whole)], Nothing),
        f("paper_wide", &[], Whole),
        f("paper_tall", &[], Whole),
        // (An app's: the room a canvas that fills its window has now.)
        f("room_wide", &[], Whole),
        f("room_tall", &[], Whole),
        f("background", &[("colour", Colour)], Nothing),
        f("ink", &[("colour", Colour)], Nothing),
        f("pen", &[("wide", Number)], Nothing),
        f("letters", &[("tall", Whole)], Nothing),
        f("bold", &[("on", Truth)], Nothing),
        v("colour", &[("red", Whole), ("green", Whole), ("blue", Whole)], Colour),
        f("dot", &[("x", Number), ("y", Number)], Nothing),
        f("line", &[("x1", Number), ("y1", Number), ("x2", Number), ("y2", Number)], Nothing),
        f("box", &[("x", Number), ("y", Number), ("wide", Number), ("tall", Number)], Nothing),
        f("outline", &[("x", Number), ("y", Number), ("wide", Number), ("tall", Number)], Nothing),
        f("round_box", &[("x", Number), ("y", Number), ("wide", Number), ("tall", Number), ("corner", Number)], Nothing),
        f("circle", &[("x", Number), ("y", Number), ("radius", Number)], Nothing),
        f("ring", &[("x", Number), ("y", Number), ("radius", Number)], Nothing),
        f("triangle", &[("x1", Number), ("y1", Number), ("x2", Number), ("y2", Number), ("x3", Number), ("y3", Number)], Nothing),
        f("write", &[("words", Text), ("x", Number), ("y", Number)], Nothing),
        f("written_wide", &[("words", Text)], Number),
        // (Pictures from files: in the program's own folder, or beside the program.)
        f("picture", &[("file", Text), ("x", Number), ("y", Number)], Nothing),
        f("picture_sized", &[("file", Text), ("x", Number), ("y", Number), ("wide", Number), ("tall", Number)], Nothing),
        f("picture_wide", &[("file", Text)], Whole),
        f("picture_tall", &[("file", Text)], Whole),
        w("next_frame", &[], Nothing, Waits::Always),
        f("seconds", &[], Number),
        f("key", &[("name", Text)], Truth),
        f("pointer_x", &[], Number),
        f("pointer_y", &[], Number),
        f("pointer_down", &[], Truth),
        // (A picture from a file made to fill a box, its middle kept and what sticks out of
        // the box left off: a photo in a list or along the top of a page, whatever shape it
        // is. Whether there was such a picture. It's kept small, so a program may show as
        // many as it likes.)
        f("picture_filling", &[("file", Text), ("x", Number), ("y", Number), ("wide", Number), ("tall", Number)], Truth),
    ],
    values: &[
        ("black", 0x000000),
        ("white", 0xFFFFFF),
        ("grey", 0x8A8F98),
        ("red", 0xE0352B),
        ("orange", 0xF08A24),
        ("yellow", 0xF5D327),
        ("green", 0x2FA84F),
        ("blue", 0x2B6FE0),
        ("purple", 0x8A45C6),
        ("pink", 0xF078B4),
        ("brown", 0x8A5A2B),
    ],
};

/// Figures: what a list of numbers adds up to, its middle, its spread; a list put in order;
/// how many there are of each thing.
pub const DATA: Kit = Kit {
    name: "data",
    about: "figures",
    native: true,
    functions: &[
        v("sum", &[("numbers", Numbers)], Number),
        v("mean", &[("numbers", Numbers)], Number),
        v("median", &[("numbers", Numbers)], Number),
        v("smallest", &[("numbers", Numbers)], Number),
        v("largest", &[("numbers", Numbers)], Number),
        v("spread", &[("numbers", Numbers)], Number),
        v("sorted", &[("numbers", Numbers)], Numbers),
        v("running", &[("numbers", Numbers)], Numbers),
        v("tally", &[("things", Texts)], Tally),
        v("words_in", &[("words", Text)], Texts),
        // (Whether every letter of it is a letter of some alphabet: what a spreadsheet's
        // PROPER makes capitals after.)
        v("alphabetic", &[("words", Text)], Truth),
    ],
    values: &[],
};

/// Things kept from one run of a program to the next, in a folder of the program's own:
/// values of any type under a name (`keep`, `kept`), and files of words for other apps and
/// people to read (`write_file`, `read_file`).
pub const STORE: Kit = Kit {
    name: "store",
    about: "keeping things",
    native: false,
    functions: &[
        f("keep", &[("name", Text), ("value", Anything)], Nothing),
        f("kept", &[("name", Text)], FromContext),
        f("forget", &[("name", Text)], Nothing),
        f("write_file", &[("name", Text), ("words", Text)], Nothing),
        f("read_file", &[("name", Text)], MaybeText),
        f("file_names", &[], Texts),
        // (Beyond the program's own folder: the names of the files of a kind anywhere in
        // Theos storage, the newest first; a file opened in the app that opens such files;
        // and the words on a PDF's pages, line by line.)
        f("files_of", &[("kind", Text)], Texts),
        f("open_file", &[("name", Text)], Truth),
        f("pdf_words", &[("file", Text)], MaybeText),
    ],
    values: &[],
};

/// The clock and the calendar, and waiting.
pub const TIME: Kit = Kit {
    name: "time",
    about: "the clock",
    native: false,
    functions: &[
        f("year", &[], Whole),
        f("month", &[], Whole),
        f("day", &[], Whole),
        f("weekday", &[], Text),
        f("hour", &[], Whole),
        f("minute", &[], Whole),
        f("second", &[], Whole),
        w("wait", &[("seconds", Number)], Nothing, Waits::Always),
        // (How the person's clock shows times, and the sun and the moon today where the
        // computer is: Settings, Date & time. Minutes after midnight; daylight's nothing
        // when no town is chosen there.)
        f("hours24", &[], Truth),
        f("sunrise", &[], MaybeWhole),
        f("sunset", &[], MaybeWhole),
        f("daylight", &[], MaybeWhole),
        f("moon", &[], Text),
        f("moon_lit", &[], Whole),
        // (An alarm rung by Theos, heard with the app's window hidden; and an app at work,
        // which closing its window only hides.)
        f("sound_alarm", &[("words", Text)], Nothing),
        f("busy", &[("on", Truth)], Nothing),
        // (A day as Theos's calendar has it, where the computer is: the holiday or special
        // day in the chosen town's country ("" for none), the moon's new, first quarter,
        // full and last quarter on their days (0 to 3, -1 on other days), and the sun and
        // the moon that day in words ("" when no town is chosen).)
        f("holiday_on", &[("year", Whole), ("month", Whole), ("day", Whole)], Text),
        f("moon_change_on", &[("year", Whole), ("month", Whole), ("day", Whole)], Whole),
        f("sun_on", &[("year", Whole), ("month", Whole), ("day", Whole)], Text),
        f("moon_on", &[("year", Whole), ("month", Whole), ("day", Whole)], Text),
        // (How long Theos has been running, exactly: what a stopwatch goes by from one
        // opening of its app to the next.)
        f("uptime", &[], Number),
    ],
    values: &[],
};

/// Notes and tones: a tune played a note after another, and sounds on top of it.
pub const SOUND: Kit = Kit {
    name: "sound",
    about: "sounds",
    native: false,
    functions: &[
        w("note", &[("name", Text), ("seconds", Number)], Nothing, Waits::Maybe),
        f("tone", &[("hertz", Number), ("seconds", Number)], Nothing),
        f("beep", &[("hertz", Number), ("seconds", Number)], Nothing),
        f("quiet", &[], Nothing),
        f("sounding", &[], Truth),
        // (Words read aloud in Theos's voice, as Read aloud reads a document: what's being
        // read is stopped by the next, or by `stop_saying`.)
        f("say", &[("words", Text)], Nothing),
        f("stop_saying", &[], Nothing),
        f("saying", &[], Truth),
        // (Dictation: what's said into the microphone typed where the keys go, as a
        // keyboard would type it, until `stop_dictating` or nothing's been said for a while.
        // `can_dictate`: this computer has what it takes, a listening file and a core to
        // listen on.)
        f("can_dictate", &[], Truth),
        f("dictate", &[], Nothing),
        f("stop_dictating", &[], Nothing),
        f("dictating", &[], Truth),
    ],
    values: &[],
};

/// Games in a flat world: things (blocks and balls) that fall, slide, roll, stack and
/// bounce as they would, which the program makes, moves and asks about. Where (0, 0) is
/// the paper's top left corner, x goes right and y down, in dots; speeds are dots a second,
/// angles degrees. (The doing of it is `crate::game`, on the mathematics core's solid
/// bodies; `play.rs` is these words handed to it.)
pub const GAME: Kit = Kit {
    name: "game",
    about: "games",
    native: false,
    functions: &[
        f("block", &[("kind", Text), ("x", Number), ("y", Number), ("wide", Number), ("tall", Number)], Thing),
        f("ball", &[("kind", Text), ("x", Number), ("y", Number), ("radius", Number)], Thing),
        f("fixed", &[("thing", Thing)], Nothing),
        f("upright", &[("thing", Thing)], Nothing),
        f("ghost", &[("thing", Thing)], Nothing),
        f("driven", &[("thing", Thing)], Nothing),
        f("paint", &[("thing", Thing), ("colour", Colour)], Nothing),
        f("caption", &[("thing", Thing), ("words", Text)], Nothing),
        f("layer", &[("thing", Thing), ("layer", Whole)], Nothing),
        f("hidden", &[("thing", Thing), ("hidden", Truth)], Nothing),
        f("x_of", &[("thing", Thing)], Number),
        f("y_of", &[("thing", Thing)], Number),
        f("angle_of", &[("thing", Thing)], Number),
        f("speed_x", &[("thing", Thing)], Number),
        f("speed_y", &[("thing", Thing)], Number),
        f("put", &[("thing", Thing), ("x", Number), ("y", Number)], Nothing),
        f("turn", &[("thing", Thing), ("degrees", Number)], Nothing),
        f("go", &[("thing", Thing), ("x", Number), ("y", Number)], Nothing),
        f("push", &[("thing", Thing), ("x", Number), ("y", Number)], Nothing),
        f("spin", &[("thing", Thing), ("degrees", Number)], Nothing),
        f("bouncy", &[("thing", Thing), ("amount", Number)], Nothing),
        f("grip", &[("thing", Thing), ("amount", Number)], Nothing),
        f("heavy", &[("thing", Thing), ("times", Number)], Nothing),
        f("gravity", &[("x", Number), ("y", Number)], Nothing),
        f("advance", &[], Nothing),
        f("draw", &[], Nothing),
        f("look_at", &[("x", Number), ("y", Number)], Nothing),
        f("follow", &[("thing", Thing)], Nothing),
        f("touching", &[("thing", Thing), ("kind", Text)], Things),
        f("touches", &[("thing", Thing), ("other", Thing)], Truth),
        f("on_ground", &[("thing", Thing)], Truth),
        f("bump", &[("thing", Thing)], Number),
        f("things", &[("kind", Text)], Things),
        f("thing_at", &[("x", Number), ("y", Number)], MaybeThing),
        f("kind_of", &[("thing", Thing)], Text),
        f("there", &[("thing", Thing)], Truth),
        f("hinge", &[("thing", Thing), ("other", Thing), ("x", Number), ("y", Number)], Nothing),
        f("pin", &[("thing", Thing), ("x", Number), ("y", Number)], Nothing),
        f("rod", &[("thing", Thing), ("other", Thing)], Nothing),
        f("rope", &[("thing", Thing), ("other", Thing), ("length", Number)], Nothing),
        f("hang", &[("thing", Thing), ("x", Number), ("y", Number)], Nothing),
        f("let_go", &[("thing", Thing)], Nothing),
        f("colour_of", &[("thing", Thing)], Colour),
        f("caption_of", &[("thing", Thing)], Text),
        f("wide_of", &[("thing", Thing)], Number),
        f("tall_of", &[("thing", Thing)], Number),
        f("take_away", &[("thing", Thing)], Nothing),
        f("scene", &[], Text),
        f("load_scene", &[("words", Text)], Nothing),
        // (What a studio needs besides.)
        f("resize", &[("thing", Thing), ("wide", Number), ("tall", Number)], Nothing),
        f("rename", &[("thing", Thing), ("kind", Text)], Nothing),
        f("freed", &[("thing", Thing)], Nothing),
        f("keep_upright", &[("thing", Thing), ("on", Truth)], Nothing),
        f("pass_through", &[("thing", Thing), ("on", Truth)], Nothing),
        f("moves_of", &[("thing", Thing)], Text),
        f("shape_of", &[("thing", Thing)], Text),
        f("is_upright", &[("thing", Thing)], Truth),
        f("is_ghost", &[("thing", Thing)], Truth),
        f("is_hidden", &[("thing", Thing)], Truth),
        f("bouncy_of", &[("thing", Thing)], Number),
        f("grip_of", &[("thing", Thing)], Number),
        f("heavy_of", &[("thing", Thing)], Number),
        f("layer_of", &[("thing", Thing)], Whole),
        f("picture_for", &[("thing", Thing), ("file", Text)], Nothing),
        f("picture_of", &[("thing", Thing)], Text),
        f("everything", &[], Things),
    ],
    values: &[],
};

/// Games in space: the same words with depth. x goes across, y away from the eye, z up; a
/// block is as wide, deep and tall as it's told; `turn` and `spin` are about the upward
/// direction.
pub const GAME3D: Kit = Kit {
    name: "game3d",
    about: "games in space",
    native: false,
    functions: &[
        f("block", &[("kind", Text), ("x", Number), ("y", Number), ("z", Number), ("wide", Number), ("deep", Number), ("tall", Number)], Thing),
        f("ball", &[("kind", Text), ("x", Number), ("y", Number), ("z", Number), ("radius", Number)], Thing),
        f("fixed", &[("thing", Thing)], Nothing),
        f("upright", &[("thing", Thing)], Nothing),
        f("ghost", &[("thing", Thing)], Nothing),
        f("driven", &[("thing", Thing)], Nothing),
        f("paint", &[("thing", Thing), ("colour", Colour)], Nothing),
        f("hidden", &[("thing", Thing), ("hidden", Truth)], Nothing),
        f("x_of", &[("thing", Thing)], Number),
        f("y_of", &[("thing", Thing)], Number),
        f("z_of", &[("thing", Thing)], Number),
        f("angle_of", &[("thing", Thing)], Number),
        f("speed_x", &[("thing", Thing)], Number),
        f("speed_y", &[("thing", Thing)], Number),
        f("speed_z", &[("thing", Thing)], Number),
        f("put", &[("thing", Thing), ("x", Number), ("y", Number), ("z", Number)], Nothing),
        f("turn", &[("thing", Thing), ("degrees", Number)], Nothing),
        f("go", &[("thing", Thing), ("x", Number), ("y", Number), ("z", Number)], Nothing),
        f("push", &[("thing", Thing), ("x", Number), ("y", Number), ("z", Number)], Nothing),
        f("spin", &[("thing", Thing), ("degrees", Number)], Nothing),
        f("bouncy", &[("thing", Thing), ("amount", Number)], Nothing),
        f("grip", &[("thing", Thing), ("amount", Number)], Nothing),
        f("heavy", &[("thing", Thing), ("times", Number)], Nothing),
        f("gravity", &[("x", Number), ("y", Number), ("z", Number)], Nothing),
        f("advance", &[], Nothing),
        f("draw", &[], Nothing),
        f("eye", &[("x", Number), ("y", Number), ("z", Number)], Nothing),
        f("look_at", &[("x", Number), ("y", Number), ("z", Number)], Nothing),
        f("follow", &[("thing", Thing)], Nothing),
        f("touching", &[("thing", Thing), ("kind", Text)], Things),
        f("touches", &[("thing", Thing), ("other", Thing)], Truth),
        f("on_ground", &[("thing", Thing)], Truth),
        f("bump", &[("thing", Thing)], Number),
        f("things", &[("kind", Text)], Things),
        f("kind_of", &[("thing", Thing)], Text),
        f("there", &[("thing", Thing)], Truth),
        f("take_away", &[("thing", Thing)], Nothing),
        f("scene", &[], Text),
        f("load_scene", &[("words", Text)], Nothing),
    ],
    values: &[],
};

/// The computer itself: a whole number's bits; bytes taken apart and put together, for
/// files of other makes (a row of bytes is a list of whole numbers, each from 0 to 255;
/// places in it are counted from 1, as in any list); a file read and written as bytes;
/// and what the computer has to say for itself. Everything but the last two is worked out
/// here (`machine`), the same wherever Bravo runs.
pub const MACHINE: Kit = Kit {
    name: "machine",
    about: "the computer itself",
    native: false,
    functions: &[
        v("bits_and", &[("a", Whole), ("b", Whole)], Whole),
        v("bits_or", &[("a", Whole), ("b", Whole)], Whole),
        v("bits_xor", &[("a", Whole), ("b", Whole)], Whole),
        v("bits_not", &[("a", Whole)], Whole),
        v("shift_left", &[("a", Whole), ("places", Whole)], Whole),
        v("shift_right", &[("a", Whole), ("places", Whole)], Whole),
        v("low_bits", &[("a", Whole), ("count", Whole)], Whole),
        // (What a processor has an instruction of its own for: how many bits are 1, and
        // where the lowest and the highest of them are, counted from 0.)
        v("count_ones", &[("a", Whole)], Whole),
        v("first_one", &[("a", Whole)], Whole),
        v("last_one", &[("a", Whole)], Whole),
        // (A whole number as 64 bits without a sign, as hardware and firmware count: sums
        // that go round, comparing and dividing as unsigned, moving down with noughts.)
        v("add64", &[("a", Whole), ("b", Whole)], Whole),
        v("sub64", &[("a", Whole), ("b", Whole)], Whole),
        v("mul64", &[("a", Whole), ("b", Whole)], Whole),
        v("div64", &[("a", Whole), ("b", Whole)], Whole),
        v("mod64", &[("a", Whole), ("b", Whole)], Whole),
        v("below64", &[("a", Whole), ("b", Whole)], Truth),
        v("shift_down", &[("a", Whole), ("places", Whole)], Whole),
        v("unsigned_text", &[("a", Whole)], Text),
        v("hex_text", &[("a", Whole), ("digits", Whole)], Text),
        v("unsigned", &[("bytes", Bytes), ("place", Whole), ("count", Whole)], Whole),
        v("unsigned_big", &[("bytes", Bytes), ("place", Whole), ("count", Whole)], Whole),
        v("signed", &[("bytes", Bytes), ("place", Whole), ("count", Whole)], Whole),
        v("signed_big", &[("bytes", Bytes), ("place", Whole), ("count", Whole)], Whole),
        v("float_at", &[("bytes", Bytes), ("place", Whole)], Number),
        v("double_at", &[("bytes", Bytes), ("place", Whole)], Number),
        v("text_at", &[("bytes", Bytes), ("place", Whole), ("count", Whole)], Text),
        v("bytes_at", &[("bytes", Bytes), ("place", Whole), ("count", Whole)], Bytes),
        v("bytes_of", &[("n", Whole), ("count", Whole)], Bytes),
        v("bytes_of_big", &[("n", Whole), ("count", Whole)], Bytes),
        v("bytes_of_text", &[("words", Text)], Bytes),
        v("float_bytes", &[("n", Number)], Bytes),
        v("double_bytes", &[("n", Number)], Bytes),
        // (A number as four bytes can keep it: the nearest there is of those. What
        // `float_at(float_bytes(n), 1)` gives, without the bytes between.)
        v("single", &[("n", Number)], Number),
        // (Checksums over a stretch of bytes, carried on from a running value: CRC-32C by
        // the processor's own instruction where it has one.)
        v("crc32c_over", &[("bytes", Bytes), ("place", Whole), ("count", Whole), ("sum", Whole)], Whole),
        v("crc32_over", &[("bytes", Bytes), ("place", Whole), ("count", Whole), ("sum", Whole)], Whole),
        v("crc16_over", &[("bytes", Bytes), ("place", Whole), ("count", Whole), ("sum", Whole)], Whole),
        // (What locks are made of, each by the processor's own instructions where it has them:
        // the SHA-256 of some bytes; every sixteen bytes locked, or opened, by AES with a key
        // of 16, 24 or 32 bytes; and two rows of bytes joined byte by byte, either but not both.)
        v("sha256_of", &[("bytes", Bytes)], Bytes),
        v("aes_locked", &[("key", Bytes), ("bytes", Bytes)], Bytes),
        v("aes_opened", &[("key", Bytes), ("bytes", Bytes)], Bytes),
        v("bytes_xor", &[("a", Bytes), ("b", Bytes)], Bytes),
        f("read_bytes", &[("file", Text)], MaybeBytes),
        f("write_bytes", &[("file", Text), ("bytes", Bytes)], Nothing),
        f("cores", &[], Whole),
        f("memory", &[], Whole),
        f("memory_free", &[], Whole),
        f("battery", &[], MaybeWhole),
    ],
    values: &[],
};

/// More of numbers than every program has: the exponential and logarithms, the hyperbolic
/// functions, the error function, rounding that keeps a number a number (however big),
/// whether a number is one at all, and a number written with so many decimals. What a
/// spreadsheet's formulas want (`src/doc/formulas.bravo`). Worked out by Theos's own maths
/// (`real`), so the same bits on every computer.
pub const MATHS: Kit = Kit {
    name: "maths",
    about: "more of numbers",
    native: true,
    functions: &[
        v("exp", &[("n", Number)], Number),
        v("ln", &[("n", Number)], Number),
        v("log10", &[("n", Number)], Number),
        v("atan", &[("n", Number)], Number),
        v("sinh", &[("n", Number)], Number),
        v("cosh", &[("n", Number)], Number),
        v("tanh", &[("n", Number)], Number),
        v("asinh", &[("n", Number)], Number),
        v("acosh", &[("n", Number)], Number),
        v("atanh", &[("n", Number)], Number),
        v("erf", &[("n", Number)], Number),
        v("erfc", &[("n", Number)], Number),
        v("log_gamma", &[("n", Number)], Number),
        v("rounded", &[("n", Number)], Number),
        v("rounded_down", &[("n", Number)], Number),
        v("rounded_up", &[("n", Number)], Number),
        v("truncated", &[("n", Number)], Number),
        v("finite", &[("n", Number)], Truth),
        v("decimals", &[("n", Number), ("places", Whole)], Text),
        v("divided", &[("a", Number), ("b", Number)], Number),
        // (The same worked out in numbers of 32 bits, for work that has to give the very bits
        // a 32-bit sum gives: a PDF's colour functions. What's handed over is rounded to 32
        // bits first, and so is the answer.)
        v("sin32", &[("n", Number)], Number),
        v("cos32", &[("n", Number)], Number),
        v("ln32", &[("n", Number)], Number),
        v("log10_32", &[("n", Number)], Number),
        v("power32", &[("a", Number), ("b", Number)], Number),
        v("atan2_32", &[("a", Number), ("b", Number)], Number),
    ],
    values: &[],
};

/// The firmware's own code (ACPI's AML) reaching into the machine: memory, I/O ports, PCI
/// configuration space and the other address spaces (the embedded controller's), the clock,
/// waiting, a device's news, and the firmware's tables. Answered only by what runs the
/// kernel's part that runs that code (`parts/acpi.bravo`): anything else that asks is told
/// what's running it has no firmware to reach.
pub const FIRMWARE: Kit = Kit {
    name: "firmware",
    about: "the firmware's reach into the machine",
    native: false,
    functions: &[
        f("read_memory", &[("address", Whole), ("bytes", Whole)], Whole),
        f("write_memory", &[("address", Whole), ("bytes", Whole), ("value", Whole)], Nothing),
        f("read_port", &[("port", Whole), ("bytes", Whole)], Whole),
        f("write_port", &[("port", Whole), ("bytes", Whole), ("value", Whole)], Nothing),
        f("read_pci", &[("segment", Whole), ("bus", Whole), ("device", Whole), ("function", Whole), ("offset", Whole), ("bytes", Whole)], Whole),
        f("write_pci", &[("segment", Whole), ("bus", Whole), ("device", Whole), ("function", Whole), ("offset", Whole), ("bytes", Whole), ("value", Whole)], Nothing),
        f("read_region", &[("space", Whole), ("address", Whole), ("bytes", Whole)], MaybeWhole),
        f("write_region", &[("space", Whole), ("address", Whole), ("bytes", Whole), ("value", Whole)], Truth),
        f("region_problem", &[], Text),
        f("nanoseconds", &[], Whole),
        f("stall", &[("microseconds", Whole)], Nothing),
        f("sleep", &[("milliseconds", Whole)], Nothing),
        f("notify", &[("device", Text), ("value", Whole)], Nothing),
        f("tell", &[("words", Text)], Nothing),
        f("table_at", &[("address", Whole), ("length", Whole)], MaybeBytes),
        f("find_table", &[("signature", Bytes), ("oem", Bytes), ("oem_table", Bytes)], MaybeBytes),
    ],
    values: &[],
};

/// A drive's volume read and written by the kernel's parts that are whole file systems
/// (`parts/iso.bravo`, `mac.bravo`, `linux.bravo`...). Answered only by what mounts a volume
/// for such a part (`fs/told.rs`), only for that volume, and written to only while something
/// is being added or changed there; anything else that asks is told there's no drive to do
/// it with. `write_data`: the bytes of the file that's being added, from one of them on, put
/// at a place (noughts past its end), which no part is handed.
pub const DRIVE: Kit = Kit {
    name: "drive",
    about: "the drive a part of the kernel reads",
    native: false,
    functions: &[
        f("read_drive", &[("place", Whole), ("bytes", Whole)], MaybeBytes),
        f("read_stretches", &[("places", Wholes)], MaybeBytes),
        f("write_drive", &[("place", Whole), ("bytes", Bytes)], Truth),
        f("write_data", &[("place", Whole), ("from", Whole), ("bytes", Whole)], Truth),
        f("flush_drive", &[], Truth),
    ],
    values: &[],
};

/// What a shader looks up in the pictures it's handed: the red, green, blue and solidness
/// at a spot (across and down, each from 0 to 1) of its `picture`-th (from 1). A shader's
/// other words are every program's (the sums, `sqrt`, `sin`, `min`, ...) and Bravo's own
/// library of space (`space.bravo`): `shade.rs` makes a shader of a program, and says what
/// one can't have. (Asked of whoever runs the program, where one is run as a program.)
pub const SHADE: Kit = Kit {
    name: "shade",
    about: "pictures looked up by a shader",
    native: false,
    functions: &[
        v("red_at", &[("picture", Whole), ("across", Number), ("down", Number)], Number),
        v("green_at", &[("picture", Whole), ("across", Number), ("down", Number)], Number),
        v("blue_at", &[("picture", Whole), ("across", Number), ("down", Number)], Number),
        v("solid_at", &[("picture", Whole), ("across", Number), ("down", Number)], Number),
    ],
    values: &[],
};

/// The sums small networks are made of (`crate::math::nn`), for a program that is one: the
/// listening part (`parts/listen.bravo`). A sheet is rows of numbers, all as long as each
/// other, a row after a row, kept as a list of bytes four to a number (as `float_bytes`
/// writes one): the numbers stay where they are from one word to the next, and the words
/// work on four at a time, on every core. Rows and their places are counted from 0 here,
/// as a network's own tables count them.
pub const NETS: Kit = Kit {
    name: "nets",
    about: "the sums of small networks",
    native: true,
    functions: &[
        // (Numbers as a sheet of one row, and a sheet's numbers.)
        v("sheet_of", &[("numbers", Numbers)], Bytes),
        v("numbers_of", &[("sheet", Bytes)], Numbers),
        // (Numbers kept two bytes each, as models are stored, made four bytes each.)
        v("wider", &[("halves", Bytes)], Bytes),
        // (A sound's power spectra: `sound` is its samples, two bytes each, lowest first.)
        v("spectra", &[("sound", Bytes), ("window", Bytes), ("hop", Whole), ("lean", Number)], Bytes),
        v("across", &[("sheet", Bytes), ("rows", Whole), ("weights", Bytes), ("rows_out", Whole), ("bias", Bytes), ("stride", Whole)], Bytes),
        v("along", &[("sheet", Bytes), ("rows", Whole), ("taps", Bytes), ("each", Whole), ("stride", Whole)], Bytes),
        v("ramped", &[("sheet", Bytes)], Bytes),
        v("summed", &[("sheet", Bytes), ("other", Bytes)], Bytes),
        v("logged", &[("sheet", Bytes), ("guard", Number)], Bytes),
        v("levelled", &[("sheet", Bytes), ("rows", Whole)], Bytes),
        v("row_means", &[("sheet", Bytes), ("rows", Whole)], Bytes),
        v("squashed", &[("sheet", Bytes)], Bytes),
        v("row_scaled", &[("sheet", Bytes), ("rows", Whole), ("by", Bytes)], Bytes),
        v("highest_rows", &[("sheet", Bytes), ("rows", Whole)], Wholes),
        // (For networks that attend: they read a sound whole and write its words. A sound
        // as a sheet of one row; stretches of every row side by side, for a table across them
        // to be a convolution of any shape; things done to every number; a sheet or its
        // columns brought level; where a column stands turned into its numbers; attention;
        // and a column put at a sheet's end.)
        v("sound_row", &[("sound", Bytes)], Bytes),
        v("unfolded", &[("sheet", Bytes), ("rows", Whole), ("taps", Whole), ("stride", Whole)], Bytes),
        v("bent", &[("sheet", Bytes)], Bytes),
        v("eased", &[("sheet", Bytes)], Bytes),
        v("swished", &[("sheet", Bytes)], Bytes),
        v("evened", &[("sheet", Bytes)], Bytes),
        v("column_levelled", &[("sheet", Bytes), ("rows", Whole)], Bytes),
        v("row_shifted", &[("sheet", Bytes), ("rows", Whole), ("by", Bytes)], Bytes),
        v("multiplied", &[("sheet", Bytes), ("other", Bytes)], Bytes),
        v("turned", &[("sheet", Bytes), ("rows", Whole), ("per_head", Whole), ("rotary", Whole), ("theta", Number), ("first", Whole)], Bytes),
        v("attended", &[("asking", Bytes), ("keys", Bytes), ("answers", Bytes), ("rows", Whole), ("heads", Whole)], Bytes),
        v("with_column", &[("sheet", Bytes), ("rows", Whole), ("column", Bytes)], Bytes),
    ],
    values: &[],
};

/// The computer's own memory, for Theos's own parts that stand alone (`src/parts/heap.bravo`,
/// what the kernel's memory rests on): eight bytes at an address, read and written as a whole
/// number. In such a part each is one instruction of the processor's (`Op::WordAt`,
/// `Op::WordTo`); in any other program they're asked of whoever runs it, and nobody but
/// `tools/bravotest` has an answer.
pub const MEMORY: Kit = Kit {
    name: "memory",
    about: "the computer's own memory",
    native: false,
    functions: &[
        f("word_at", &[("address", Whole)], Whole),
        f("put_word", &[("address", Whole), ("value", Whole)], Nothing),
    ],
    values: &[],
};

pub const KITS: [&Kit; 14] = [&GRAPHICS, &DATA, &STORE, &TIME, &SOUND, &GAME, &GAME3D, &MACHINE, &MATHS, &FIRMWARE, &DRIVE, &SHADE, &NETS, &MEMORY];

/// Sub-languages that are planned and not made: named here so that asking for one says so.
pub const PLANNED: [&str; 0] = [];

/// The day of the week a date falls on (Zeller's way of working it out).
pub fn weekday(year: i64, month: i64, day: i64) -> &'static str {
    let (y, m) = if month < 3 { (year - 1, month + 12) } else { (year, month) };
    let (k, j) = (y.rem_euclid(100), y.div_euclid(100));
    let h = (day + 13 * (m + 1) / 5 + k + k / 4 + j / 4 + 5 * j).rem_euclid(7);
    ["Saturday", "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday"][h as usize]
}

/// How many times a second a note sounds, by its name: a letter from A to G, a sharp (`#`)
/// or a flat (`b`) if it has one, and which octave (4 is the one with the A of 440).
/// `"C4"` is middle C, `"F#3"`, `"Bb5"`. None if it isn't a note's name.
pub fn pitch(name: &str) -> Option<f64> {
    // (A rest: nothing sounds for as long as the note would have.)
    if matches!(name.trim(), "rest" | "-") {
        return Some(0.0);
    }
    let mut chars = name.trim().chars();
    let letter = chars.next()?.to_ascii_uppercase();
    let mut steps: i32 = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest: String = chars.collect();
    let rest = match rest.strip_prefix('#') {
        Some(r) => {
            steps += 1;
            r
        }
        None => match rest.strip_prefix('b') {
            Some(r) => {
                steps -= 1;
                r
            }
            None => rest.as_str(),
        },
    };
    let octave: i32 = if rest.is_empty() { 4 } else { rest.parse().ok()? };
    if !(0..=8).contains(&octave) {
        return None;
    }
    // (Steps from the A of 440, twelve to a doubling.)
    Some(440.0 * real::pow(2.0, ((octave - 4) * 12 + steps - 9) as f64 / 12.0))
}

/// The file a name given to `store` means, in the program's own folder: the name itself, with
/// `.txt` after it if it has no ending of its own (so `keep("scores", ...)` is `scores.txt`,
/// which `read_file("scores.txt")` reads too). None if it can't be a file's name: a program
/// can't name its way out of its folder.
pub fn file_name(name: &str) -> Option<String> {
    let bad = |c: char| c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|');
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(bad) || name.starts_with(['.', ' ']) || name.ends_with(['.', ' ']) {
        return None;
    }
    let ending = name.rsplit_once('.').is_some_and(|(_, e)| (1..=8).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric()));
    let file = if ending { String::from(name) } else { format!("{}.txt", name) };
    // (Theos's own file in every app's folder, what the app was like when it was last used:
    // no program keeps anything under its name, or forgets it.)
    (!file.eq_ignore_ascii_case(super::keep::STATE_FILE)).then_some(file)
}

/// The sub-language of this name, and its place in `KITS`.
pub fn named(name: &str) -> Option<usize> {
    KITS.iter().position(|k| k.name == name)
}

/// The sub-language one of whose words this is (the first that has it).
pub fn owner(word: &str) -> Option<&'static Kit> {
    KITS.iter().copied().find(|k| k.functions.iter().any(|f| f.name == word) || k.values.iter().any(|v| v.0 == word))
}

/// One of the functions that are done here, wherever Bravo runs.
pub fn native(kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
    match kit {
        "data" => data(function, args),
        "maths" => maths(function, args),
        "nets" => nets(function, args),
        "machine" => machine(function, args).unwrap_or_else(|| Err(format!("Bravo itself went wrong here (`{}` isn't done here)", function))),
        _ => Err(format!("Bravo itself went wrong here (`{}` isn't done here)", kit)),
    }
}

/// Is this word of a sub-language's worked out here, though the rest of its sub-language
/// is whoever runs the program's? (`machine`: all but the files and what the computer
/// says of itself.)
pub fn here(kit: &str, function: &str) -> bool {
    kit == "machine" && !matches!(function, "read_bytes" | "write_bytes" | "cores" | "memory" | "memory_free" | "battery")
}

/// A sheet's numbers: its bytes as they are where they lie on a number's boundary (as a
/// list's do), a copy where they don't. (Theos's computers all keep a number's lowest byte
/// first, as the bytes have it.)
fn floats(b: &[u8]) -> alloc::borrow::Cow<'_, [f32]> {
    let n = b.len() / 4;
    if b.as_ptr() as usize % 4 == 0 {
        // SAFETY: `n` numbers of four bytes lie in `b`, which starts on a boundary of four.
        alloc::borrow::Cow::Borrowed(unsafe { core::slice::from_raw_parts(b.as_ptr() as *const f32, n) })
    } else {
        alloc::borrow::Cow::Owned(b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
    }
}

/// Numbers as a sheet: a list of bytes, four to a number.
fn sheet(v: &[f32]) -> Value {
    let mut bytes = alloc::vec![0u8; v.len() * 4];
    // SAFETY: `v`'s numbers are exactly that many bytes, and the two don't overlap.
    unsafe { core::ptr::copy_nonoverlapping(v.as_ptr() as *const u8, bytes.as_mut_ptr(), bytes.len()) };
    Value::Bytes(Counted::new(super::run::Packed(bytes)))
}

/// The `nets` sub-language: the sums of small networks, on sheets (`crate::math::nn`).
/// Whatever doesn't fit (rows that don't divide a sheet, weights of another size) gives an
/// empty sheet: the program that asked sees it has none and says so in its own words.
pub fn nets(function: &str, args: &[Value]) -> Result<Value, String> {
    let clock = NETS_CLOCK.load(Relaxed);
    if clock == 0 {
        return nets_word(function, args);
    }
    // SAFETY: only `set_nets_clock` stores into NETS_CLOCK, always a function of this type.
    let clock: fn() -> u64 = unsafe { core::mem::transmute(clock) };
    let began = clock();
    let answer = nets_word(function, args);
    let which = match function {
        "across" => 0,
        "along" => 1,
        "spectra" => 2,
        "attended" => 3,
        "unfolded" => 4,
        "bent" | "eased" | "swished" => 5,
        _ => 6,
    };
    NETS_SPENT[which].fetch_add(clock().saturating_sub(began), Relaxed);
    answer
}

/// A clock for the `nets` words (millionths of a second), and how long they've taken by it:
/// tables across, taps along, a sound's spectra, attention, stretches laid side by side,
/// the curves every number is put through, and all the rest. Where the kernel listens it
/// says them in its log after each saying, so that a computer that's slow at listening shows
/// what it's slow at.
static NETS_CLOCK: AtomicUsize = AtomicUsize::new(0);
static NETS_SPENT: [AtomicU64; 7] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

pub fn set_nets_clock(clock: fn() -> u64) {
    NETS_CLOCK.store(clock as usize, Relaxed);
}

/// What the `nets` words have taken since this was last asked, in millionths of a second:
/// `across`, `along`, `spectra`, `attended`, `unfolded`, the curves (`bent`, `eased`,
/// `swished`), the rest.
pub fn nets_spent() -> [u64; 7] {
    core::array::from_fn(|k| NETS_SPENT[k].swap(0, Relaxed))
}

fn nets_word(function: &str, args: &[Value]) -> Result<Value, String> {
    use crate::math::nn;
    let whole = |k: usize| match args.get(k) {
        Some(Value::Whole(w)) if *w >= 0 && *w <= 1 << 30 => *w as usize,
        _ => 0,
    };
    let number = |k: usize| match args.get(k) {
        Some(Value::Number(n)) => *n as f32,
        Some(Value::Whole(w)) => *w as f32,
        _ => 0.0,
    };
    if function == "sheet_of" {
        let Some(Value::List(items)) = args.first() else { return Err(String::from("Bravo itself went wrong here (a list was expected)")) };
        let numbers: Vec<f32> = items
            .iter()
            .map(|v| match v {
                Value::Number(n) => *n as f32,
                Value::Whole(w) => *w as f32,
                _ => 0.0,
            })
            .collect();
        return Ok(sheet(&numbers));
    }
    let first = bytes_seen(args.first())?;
    let x = floats(&first);
    Ok(match function {
        "numbers_of" => Value::List(Counted::new(Items(x.iter().map(|v| Value::Number(*v as f64)).collect()))),
        "wider" => {
            let wide: Vec<f32> = first.chunks_exact(2).map(|h| crate::math::half::from_f16(u16::from_le_bytes([h[0], h[1]]))).collect();
            sheet(&wide)
        }
        "spectra" => {
            let sound: Vec<i16> = first.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
            let window = bytes_seen(args.get(1))?;
            sheet(&nn::spectra(&sound, &floats(&window), whole(2), number(3)).0)
        }
        "across" => {
            let (weights, bias) = (bytes_seen(args.get(2))?, bytes_seen(args.get(4))?);
            sheet(&nn::across(&x, whole(1), &floats(&weights), whole(3), &floats(&bias), whole(5)))
        }
        "along" => {
            let taps = bytes_seen(args.get(2))?;
            sheet(&nn::along(&x, whole(1), &floats(&taps), whole(3), whole(4)))
        }
        "row_means" => sheet(&nn::means(&x, whole(1))),
        "sound_row" => {
            let sound: Vec<i16> = first.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
            sheet(&nn::sound_row(&sound))
        }
        "unfolded" => sheet(&nn::unfolded(&x, whole(1), whole(2), whole(3))),
        "attended" => {
            let (keys, answers) = (bytes_seen(args.get(1))?, bytes_seen(args.get(2))?);
            sheet(&nn::attended(&x, &floats(&keys), &floats(&answers), whole(3), whole(4)))
        }
        "with_column" => {
            let column = bytes_seen(args.get(2))?;
            sheet(&nn::with_column(&x, whole(1), &floats(&column)))
        }
        "highest_rows" => Value::List(Counted::new(Items(nn::highest(&x, whole(1)).into_iter().map(|r| Value::Whole(r as i64)).collect()))),
        _ => {
            let mut y = x.into_owned();
            match function {
                "ramped" => nn::ramped(&mut y),
                "summed" => nn::added(&mut y, &floats(&bytes_seen(args.get(1))?)),
                "logged" => nn::logged(&mut y, number(1)),
                "levelled" => nn::levelled(&mut y, whole(1)),
                "squashed" => nn::squashed(&mut y),
                "row_scaled" => nn::scaled(&mut y, whole(1), &floats(&bytes_seen(args.get(2))?)),
                "bent" => nn::bent(&mut y),
                "eased" => nn::eased(&mut y),
                "swished" => nn::swished(&mut y),
                "evened" => nn::evened(&mut y),
                "column_levelled" => nn::column_levelled(&mut y, whole(1)),
                "row_shifted" => nn::shifted(&mut y, whole(1), &floats(&bytes_seen(args.get(2))?)),
                "multiplied" => nn::multiplied(&mut y, &floats(&bytes_seen(args.get(1))?)),
                "turned" => nn::turned(&mut y, whole(1), whole(2), whole(3), number(4), whole(5)),
                _ => return Err(format!("Bravo itself went wrong here (`{}` isn't done here)", function)),
            }
            sheet(&y)
        }
    })
}

/// A row of bytes as a program has it: a list of bytes, as it is, or a list of whole
/// numbers, made sure of (each from 0 to 255).
pub fn bytes_in(v: Option<&Value>) -> Result<Vec<u8>, String> {
    bytes_seen(v).map(|b| b.into_owned())
}

/// The same, without a copy where it's a list of bytes already.
pub fn bytes_seen(v: Option<&Value>) -> Result<alloc::borrow::Cow<'_, [u8]>, String> {
    if let Some(Value::Bytes(b)) = v {
        return Ok(alloc::borrow::Cow::Borrowed(&b.0[..]));
    }
    let Some(Value::List(items)) = v else { return Err(String::from("Bravo itself went wrong here (a list was expected)")) };
    let mut out = alloc::vec![0u8; items.len()];
    for (k, (byte, item)) in out.iter_mut().zip(items.iter()).enumerate() {
        match item {
            Value::Whole(b) if (0..=255).contains(b) => *byte = *b as u8,
            Value::Whole(b) => return Err(format!("a byte is a whole number from 0 to 255, and item {} of these is {}", k + 1, b)),
            _ => return Err(String::from("Bravo itself went wrong here (a list of whole numbers was expected)")),
        }
    }
    Ok(alloc::borrow::Cow::Owned(out))
}

/// Bytes as a program has them: a list of bytes.
pub fn bytes_out(bytes: &[u8]) -> Value {
    Value::Bytes(Counted::new(super::run::Packed(bytes.to_vec())))
}

/// The `machine` sub-language's words that are worked out here, each by its place among
/// the sub-language's words (`None`: not one of them). By its place and not by its name:
/// a name is found by comparing it with one word's after another's, every time the word is
/// used; a place is gone to. (Since 29 December 2026; `machine` below is for whoever has
/// only the name.)
pub fn machine_at(which: usize, args: &[Value]) -> Option<Result<Value, String>> {
    let function = MACHINE.functions.get(which)?.name;
    let whole = |k: usize| match args.get(k) {
        Some(Value::Whole(w)) => *w,
        _ => 0,
    };
    // So many bytes of a row from a place (counted from 1): they have to be there.
    let part = |count: i64, most: i64| -> Result<Vec<u8>, String> {
        let bytes = bytes_seen(args.first())?;
        let place = whole(1);
        if !(1..=most).contains(&count) {
            return Err(format!("`{}` takes from 1 to {} bytes at a time, and {} were asked for", function, most, count));
        }
        if place < 1 || place as u64 + count as u64 - 1 > bytes.len() as u64 {
            return Err(format!("bytes {} to {} were asked for, but there are {}", place, place as i128 + count as i128 - 1, bytes.len()));
        }
        Ok(bytes[place as usize - 1..(place + count) as usize - 1].to_vec())
    };
    // A whole number as so many bytes, the lowest first.
    let split = |count: i64| -> Result<Vec<u8>, String> {
        if !(1..=8).contains(&count) {
            return Err(format!("a whole number makes from 1 to 8 bytes, and {} were asked for", count));
        }
        let n = whole(0);
        // (It has to fit: as a number with a sign, or as one without.)
        if count < 8 {
            let bits = count as u32 * 8;
            if n < -(1i64 << (bits - 1)) || n >= 1i64 << bits {
                return Err(format!("{} doesn't fit in {} byte{}", n, count, if count == 1 { "" } else { "s" }));
            }
        }
        Ok(n.to_le_bytes()[..count as usize].to_vec())
    };
    let places = |k: usize| -> Result<u32, String> {
        let p = whole(k);
        if (0..=63).contains(&p) { Ok(p as u32) } else { Err(format!("bits are moved from 0 to 63 places, and {} was asked for", p)) }
    };
    Some(match which {
        word::BITS_AND => Ok(Value::Whole(whole(0) & whole(1))),
        word::BITS_OR => Ok(Value::Whole(whole(0) | whole(1))),
        word::BITS_XOR => Ok(Value::Whole(whole(0) ^ whole(1))),
        word::BITS_NOT => Ok(Value::Whole(!whole(0))),
        // (Bits pushed off the top are gone; moving down keeps the sign, as halving does.)
        word::SHIFT_LEFT => places(1).map(|p| Value::Whole(((whole(0) as u64) << p) as i64)),
        word::SHIFT_RIGHT => places(1).map(|p| Value::Whole(whole(0) >> p)),
        word::ADD64 => Ok(Value::Whole(whole(0).wrapping_add(whole(1)))),
        word::SUB64 => Ok(Value::Whole(whole(0).wrapping_sub(whole(1)))),
        word::MUL64 => Ok(Value::Whole(whole(0).wrapping_mul(whole(1)))),
        word::DIV64 | word::MOD64 => match whole(1) as u64 {
            0 => Err(String::from("dividing by nought")),
            b => {
                let a = whole(0) as u64;
                Ok(Value::Whole(if function == "div64" { a / b } else { a % b } as i64))
            }
        },
        word::BELOW64 => Ok(Value::Truth((whole(0) as u64) < (whole(1) as u64))),
        word::COUNT_ONES => Ok(Value::Whole(whole(0).count_ones() as i64)),
        word::FIRST_ONE => Ok(Value::Whole(whole(0).trailing_zeros() as i64)),
        word::LAST_ONE => Ok(Value::Whole(63 - whole(0).leading_zeros() as i64)),
        // (The running value in and out, nothing turned over: Linux's `crc32c()`, and the
        // same for the other two. The usual CRC-32 of some bytes is this from 4294967295,
        // with every bit of the answer turned over.)
        word::CRC32C_OVER | word::CRC32_OVER | word::CRC16_OVER => (|| {
            let bytes = bytes_seen(args.first())?;
            let (place, count, sum) = (whole(1), whole(2), whole(3));
            if place < 1 || count < 0 || (place - 1) as u64 + count as u64 > bytes.len() as u64 {
                return Err(format!("bytes {} to {} were asked for, but there are {}", place, place as i128 + count as i128 - 1, bytes.len()));
            }
            let most: i64 = if function == "crc16_over" { 0xFFFF } else { 0xFFFF_FFFF };
            if !(0..=most).contains(&sum) {
                return Err(format!("a checksum carried on is a whole number from 0 to {}, and {} was given", most, sum));
            }
            let part = &bytes[place as usize - 1..(place - 1 + count) as usize];
            Ok(Value::Whole(match function {
                "crc32c_over" => crate::math::check::crc32c_raw(sum as u32, part) as i64,
                "crc32_over" => crate::math::check::crc32_raw(sum as u32, part) as i64,
                _ => crate::math::check::crc16(sum as u16, part) as i64,
            }))
        })(),
        word::SHA256_OF => bytes_seen(args.first()).map(|b| bytes_out(&crate::math::check::sha256(&b))),
        word::AES_LOCKED | word::AES_OPENED => (|| {
            let key = bytes_seen(args.first())?;
            let mut bytes = bytes_seen(args.get(1))?.into_owned();
            if !matches!(key.len(), 16 | 24 | 32) {
                return Err(format!("an AES key is 16, 24 or 32 bytes, and {} were given", key.len()));
            }
            if bytes.len() % 16 != 0 {
                return Err(format!("AES takes sixteen bytes at a time, and {} bytes aren't so many sixteens", bytes.len()));
            }
            let aes = crate::math::aes::Aes::new(&key);
            if function == "aes_locked" {
                aes.encrypt_blocks(&mut bytes);
            } else {
                aes.decrypt_blocks(&mut bytes);
            }
            Ok(Value::Bytes(Counted::new(super::run::Packed(bytes))))
        })(),
        word::BYTES_XOR => (|| {
            let mut a = bytes_seen(args.first())?.into_owned();
            let b = bytes_seen(args.get(1))?;
            if a.len() != b.len() {
                return Err(format!("`bytes_xor` joins two rows of as many bytes, and these have {} and {}", a.len(), b.len()));
            }
            for (x, y) in a.iter_mut().zip(b.iter()) {
                *x ^= y;
            }
            Ok(Value::Bytes(Counted::new(super::run::Packed(a))))
        })(),
        word::SHIFT_DOWN => places(1).map(|p| Value::Whole(((whole(0) as u64) >> p) as i64)),
        word::UNSIGNED_TEXT => Ok(Value::Text(Counted::new(format!("{}", whole(0) as u64)))),
        word::HEX_TEXT => Ok(Value::Text(Counted::new(format!("{:0w$X}", whole(0) as u64, w = whole(1).clamp(1, 16) as usize)))),
        word::LOW_BITS => match whole(1) {
            64 => Ok(Value::Whole(whole(0))),
            count @ 0..=63 => Ok(Value::Whole((whole(0) as u64 & ((1u64 << count) - 1)) as i64)),
            count => Err(format!("a whole number has 64 bits, and its lowest {} were asked for", count)),
        },
        // (Read where the bytes lie: no row of their own for them between. What's said
        // when they aren't there is what `part` says.)
        word::UNSIGNED | word::UNSIGNED_BIG | word::SIGNED | word::SIGNED_BIG => (|| {
            let bytes = bytes_seen(args.first())?;
            let (place, count) = (whole(1), whole(2));
            if !(1..=8).contains(&count) {
                return Err(format!("`{}` takes from 1 to {} bytes at a time, and {} were asked for", function, 8, count));
            }
            if place < 1 || place as u64 + count as u64 - 1 > bytes.len() as u64 {
                return Err(format!("bytes {} to {} were asked for, but there are {}", place, place as i128 + count as i128 - 1, bytes.len()));
            }
            let b = &bytes[place as usize - 1..(place + count) as usize - 1];
            Ok(Value::Whole(number_of(b, which == word::UNSIGNED_BIG || which == word::SIGNED_BIG, which == word::SIGNED || which == word::SIGNED_BIG)))
        })(),
        word::FLOAT_AT => part(4, 4).map(|b| Value::Number(f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64)),
        word::DOUBLE_AT => part(8, 8).map(|b| {
            let mut all = [0u8; 8];
            all.copy_from_slice(&b);
            Value::Number(f64::from_le_bytes(all))
        }),
        // (Made straight from where the bytes lie: no row of its own for them between.)
        word::TEXT_AT => (|| {
            let bytes = bytes_seen(args.first())?;
            let (place, count) = (whole(1), whole(2));
            if !(1..=1 << 24).contains(&count) {
                return Err(format!("`{}` takes from 1 to {} bytes at a time, and {} were asked for", function, 1 << 24, count));
            }
            if place < 1 || place as u64 + count as u64 - 1 > bytes.len() as u64 {
                return Err(format!("bytes {} to {} were asked for, but there are {}", place, place as i128 + count as i128 - 1, bytes.len()));
            }
            Ok(Value::Text(Counted::new(String::from_utf8_lossy(&bytes[place as usize - 1..(place + count) as usize - 1]).into_owned())))
        })(),
        // (So many bytes from a place, none to all of them: a row of its own.)
        word::BYTES_AT => (|| {
            let bytes = bytes_seen(args.first())?;
            let (place, count) = (whole(1), whole(2));
            if place < 1 || count < 0 || (place - 1) as u64 + count as u64 > bytes.len() as u64 {
                return Err(format!("bytes {} to {} were asked for, but there are {}", place, place as i128 + count as i128 - 1, bytes.len()));
            }
            Ok(bytes_out(&bytes[place as usize - 1..(place - 1 + count) as usize]))
        })(),
        word::BYTES_OF => split(whole(1)).map(|b| bytes_out(&b)),
        word::BYTES_OF_BIG => split(whole(1)).map(|mut b| {
            b.reverse();
            bytes_out(&b)
        }),
        word::BYTES_OF_TEXT => match args.first() {
            Some(Value::Text(words)) => Ok(bytes_out(words.as_bytes())),
            _ => Err(String::from("Bravo itself went wrong here (a text was expected)")),
        },
        word::FLOAT_BYTES => match args.first() {
            Some(Value::Number(n)) => Ok(bytes_out(&(*n as f32).to_le_bytes())),
            _ => Err(String::from("Bravo itself went wrong here (a number was expected)")),
        },
        word::DOUBLE_BYTES => match args.first() {
            Some(Value::Number(n)) => Ok(bytes_out(&n.to_le_bytes())),
            _ => Err(String::from("Bravo itself went wrong here (a number was expected)")),
        },
        word::SINGLE => match args.first() {
            Some(Value::Number(n)) => Ok(Value::Number(*n as f32 as f64)),
            _ => Err(String::from("Bravo itself went wrong here (a number was expected)")),
        },
        _ => return None,
    })
}

/// Where a word is among `machine`'s words (worked out as Theos is built: a word that
/// isn't there stops the build).
const fn machine_word(name: &str) -> usize {
    let (words, name) = (MACHINE.functions, name.as_bytes());
    let mut k = 0;
    while k < words.len() {
        let word = words[k].name.as_bytes();
        if word.len() == name.len() {
            let mut i = 0;
            while i < name.len() && word[i] == name[i] {
                i += 1;
            }
            if i == name.len() {
                return k;
            }
        }
        k += 1;
    }
    panic!("`machine` has no such word")
}

/// The places of the words `machine_at` works out.
mod word {
    pub const BITS_AND: usize = super::machine_word("bits_and");
    pub const BITS_OR: usize = super::machine_word("bits_or");
    pub const BITS_XOR: usize = super::machine_word("bits_xor");
    pub const BITS_NOT: usize = super::machine_word("bits_not");
    pub const SHIFT_LEFT: usize = super::machine_word("shift_left");
    pub const SHIFT_RIGHT: usize = super::machine_word("shift_right");
    pub const ADD64: usize = super::machine_word("add64");
    pub const SUB64: usize = super::machine_word("sub64");
    pub const MUL64: usize = super::machine_word("mul64");
    pub const DIV64: usize = super::machine_word("div64");
    pub const MOD64: usize = super::machine_word("mod64");
    pub const BELOW64: usize = super::machine_word("below64");
    pub const COUNT_ONES: usize = super::machine_word("count_ones");
    pub const FIRST_ONE: usize = super::machine_word("first_one");
    pub const LAST_ONE: usize = super::machine_word("last_one");
    pub const CRC32C_OVER: usize = super::machine_word("crc32c_over");
    pub const CRC32_OVER: usize = super::machine_word("crc32_over");
    pub const CRC16_OVER: usize = super::machine_word("crc16_over");
    pub const SHA256_OF: usize = super::machine_word("sha256_of");
    pub const AES_LOCKED: usize = super::machine_word("aes_locked");
    pub const AES_OPENED: usize = super::machine_word("aes_opened");
    pub const BYTES_XOR: usize = super::machine_word("bytes_xor");
    pub const SHIFT_DOWN: usize = super::machine_word("shift_down");
    pub const UNSIGNED_TEXT: usize = super::machine_word("unsigned_text");
    pub const HEX_TEXT: usize = super::machine_word("hex_text");
    pub const LOW_BITS: usize = super::machine_word("low_bits");
    pub const UNSIGNED: usize = super::machine_word("unsigned");
    pub const UNSIGNED_BIG: usize = super::machine_word("unsigned_big");
    pub const SIGNED: usize = super::machine_word("signed");
    pub const SIGNED_BIG: usize = super::machine_word("signed_big");
    pub const FLOAT_AT: usize = super::machine_word("float_at");
    pub const DOUBLE_AT: usize = super::machine_word("double_at");
    pub const TEXT_AT: usize = super::machine_word("text_at");
    pub const BYTES_AT: usize = super::machine_word("bytes_at");
    pub const BYTES_OF: usize = super::machine_word("bytes_of");
    pub const BYTES_OF_BIG: usize = super::machine_word("bytes_of_big");
    pub const BYTES_OF_TEXT: usize = super::machine_word("bytes_of_text");
    pub const FLOAT_BYTES: usize = super::machine_word("float_bytes");
    pub const DOUBLE_BYTES: usize = super::machine_word("double_bytes");
    pub const SINGLE: usize = super::machine_word("single");
}

/// From one to eight bytes as a whole number: the lowest first, or (`big`) the highest;
/// with `sign`, the top bit of what's read is the sign of the whole. (What `unsigned`,
/// `unsigned_big`, `signed` and `signed_big` come to, for the words and for machine code,
/// which asks for it straight.)
pub fn number_of(b: &[u8], big: bool, sign: bool) -> i64 {
    let mut all = [0u8; 8];
    if big {
        for (to, from) in all.iter_mut().zip(b.iter().rev()) {
            *to = *from;
        }
    } else {
        all[..b.len().min(8)].copy_from_slice(&b[..b.len().min(8)]);
    }
    let n = u64::from_le_bytes(all);
    let bits = b.len().min(8) as u32 * 8;
    if sign && bits < 64 && bits > 0 {
        ((n << (64 - bits)) as i64) >> (64 - bits)
    } else {
        n as i64
    }
}

/// Where `text_at` is among `machine`'s words (the interpreter's `Op::TextN` asks for it by this).
pub const TEXT_AT: usize = word::TEXT_AT;

/// `machine`'s place among the sub-languages, and which of its words are worked out here
/// (`here`), by their places.
pub const MACHINE_AT: usize = {
    let mut k = 0;
    while KITS[k].name.len() != 7 || KITS[k].name.as_bytes()[0] != b'm' || KITS[k].name.as_bytes()[2] != b'c' {
        k += 1;
    }
    k
};
pub const MACHINE_HERE: [bool; MACHINE.functions.len()] = {
    let mut here = [true; MACHINE.functions.len()];
    let elsewhere = ["read_bytes", "write_bytes", "cores", "memory", "memory_free", "battery"];
    let mut k = 0;
    while k < elsewhere.len() {
        here[machine_word(elsewhere[k])] = false;
        k += 1;
    }
    here
};

/// One of `machine`'s words by its name (`None`: not one that's worked out here).
pub fn machine(function: &str, args: &[Value]) -> Option<Result<Value, String>> {
    machine_at(MACHINE.functions.iter().position(|w| w.name == function)?, args)
}

/// A list of numbers, whole or not, as numbers.
fn numbers(v: &Value) -> Result<Vec<f64>, String> {
    let Value::List(items) = v else { return Err(String::from("Bravo itself went wrong here (a list was expected)")) };
    Ok(items
        .iter()
        .map(|i| match i {
            Value::Number(n) => *n,
            Value::Whole(w) => *w as f64,
            _ => f64::NAN,
        })
        .collect())
}

fn list(of: Vec<f64>) -> Value {
    Value::List(Counted::new(Items(of.into_iter().map(Value::Number).collect())))
}

/// One of `data`'s functions, done.
/// The `maths` sub-language's words.
/// How many numbers one of `maths`'s words makes its number of (one or two), by its place
/// among them; none for a word that takes or gives anything else (`finite`, `decimals`),
/// and for a place where there's no word. These are the words `maths_number` does.
pub fn maths_takes(which: usize) -> Option<usize> {
    let word = MATHS.functions.get(which)?;
    (word.gives == T::Number && (1..=2).contains(&word.takes.len()) && word.takes.iter().all(|t| t.1 == T::Number)).then_some(word.takes.len())
}

/// One of `maths`'s words that makes a number of one number or two (`maths_takes`), by its
/// place among the sub-language's words: what `maths` gives for the word by its name, and
/// what machine code calls straight (`Op::Maths`), the numbers handed over as they are.
/// Every one of them gives a number whatever it's given, so nothing here can stop a
/// program. (A place with no such word: not a number. Nothing asks.)
pub extern "C" fn maths_number(which: u64, a: f64, b: f64) -> f64 {
    match which {
        0 => real::exp(a),
        1 => real::log(a),
        2 => real::log10(a),
        3 => real::atan(a),
        4 => real::sinh(a),
        5 => real::cosh(a),
        6 => real::tanh(a),
        7 => real::asinh(a),
        8 => real::acosh(a),
        9 => real::atanh(a),
        10 => real::erf(a),
        11 => real::erfc(a),
        12 => real::lgamma(a),
        13 => real::round(a),
        14 => real::floor(a),
        15 => real::ceil(a),
        16 => real::trunc(a),
        // (By nought too: infinity, or "not a number", where `/` would stop the program.)
        19 => a / b,
        // (The same worked out in numbers of 32 bits: what's handed over rounded to them
        // first, and so the answer.)
        20 => real::sinf(a as f32) as f64,
        21 => real::cosf(a as f32) as f64,
        22 => real::logf(a as f32) as f64,
        23 => real::log10f(a as f32) as f64,
        24 => real::powf(a as f32, b as f32) as f64,
        25 => real::atan2f(a as f32, b as f32) as f64,
        _ => f64::NAN,
    }
}

/// The words of `maths` in the order `maths_number` counts them by: a name out of place
/// here would have machine code do one word for another, so it's looked at whenever a
/// word is asked for by name.
const MATHS_NUMBERS: [(u64, &str); 24] = [
    (0, "exp"),
    (1, "ln"),
    (2, "log10"),
    (3, "atan"),
    (4, "sinh"),
    (5, "cosh"),
    (6, "tanh"),
    (7, "asinh"),
    (8, "acosh"),
    (9, "atanh"),
    (10, "erf"),
    (11, "erfc"),
    (12, "log_gamma"),
    (13, "rounded"),
    (14, "rounded_down"),
    (15, "rounded_up"),
    (16, "truncated"),
    (19, "divided"),
    (20, "sin32"),
    (21, "cos32"),
    (22, "ln32"),
    (23, "log10_32"),
    (24, "power32"),
    (25, "atan2_32"),
];

pub fn maths(function: &str, args: &[Value]) -> Result<Value, String> {
    let n = match args.first() {
        Some(Value::Number(n)) => *n,
        Some(Value::Whole(w)) => *w as f64,
        _ => return Err(String::from("Bravo itself went wrong here (a number was expected)")),
    };
    match function {
        "finite" => return Ok(Value::Truth(n.is_finite())),
        // (As Rust writes it with `{:.N}`: the number's exact value rounded half to even,
        // so "0.125" to two places is "0.12"; at most 40 places.)
        "decimals" => {
            let places = match args.get(1) {
                Some(Value::Whole(p)) => (*p).clamp(0, 40) as usize,
                _ => 0,
            };
            return Ok(Value::Text(Counted::new(alloc::format!("{:.*}", places, n))));
        }
        _ => {}
    }
    // The rest make a number of one number or two: the word's place among `maths`'s words
    // says which (`maths_number`), and the list above says it's the word that's meant.
    let Some(which) = MATHS.functions.iter().position(|w| w.name == function) else { return Err(format!("Bravo itself went wrong here (`maths` has no `{}`)", function)) };
    if !MATHS_NUMBERS.contains(&(which as u64, function)) || maths_takes(which).is_none() {
        return Err(format!("Bravo itself went wrong here (`maths` has no `{}`)", function));
    }
    // (The second number, where the word takes two: a whole number given for it is made a
    // number as the word itself would have made it, of 32 bits for the 32-bit words.)
    let b = match (args.get(1), which >= 20) {
        (Some(Value::Number(b)), _) => *b,
        (Some(Value::Whole(w)), true) => *w as f32 as f64,
        (Some(Value::Whole(w)), false) => *w as f64,
        (None, _) => 0.0,
        _ => 0.0,
    };
    Ok(Value::Number(maths_number(which as u64, n, b)))
}

pub fn data(function: &str, args: &[Value]) -> Result<Value, String> {
    let empty = |what: &str| Err(format!("the {} of an empty list was asked for", what));
    // The words of a text: each run of letters and figures, in any alphabet.
    if function == "words_in" {
        let Some(Value::Text(t)) = args.first() else { return Err(String::from("Bravo itself went wrong here (a text was expected)")) };
        let words = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| Value::Text(Counted::new(String::from(w)))).collect();
        return Ok(Value::List(Counted::new(Items(words))));
    }
    if function == "alphabetic" {
        let Some(Value::Text(t)) = args.first() else { return Err(String::from("Bravo itself went wrong here (a text was expected)")) };
        return Ok(Value::Truth(t.chars().all(char::is_alphabetic)));
    }
    if function == "tally" {
        let Some(Value::List(items)) = args.first() else { return Err(String::from("Bravo itself went wrong here (a list was expected)")) };
        let mut count: BTreeMap<Key, Value> = BTreeMap::new();
        for i in items.iter() {
            if let Value::Text(t) = i {
                match count.entry(Key::Text(t.clone())).or_insert(Value::Whole(0)) {
                    Value::Whole(n) => *n += 1,
                    _ => {}
                }
            }
        }
        return Ok(Value::Table(Counted::new(Entries(count))));
    }
    let mut n = numbers(args.first().unwrap_or(&Value::Nothing))?;
    Ok(match function {
        "sum" => Value::Number(n.iter().sum()),
        "mean" if n.is_empty() => return empty("mean"),
        "mean" => Value::Number(n.iter().sum::<f64>() / n.len() as f64),
        "smallest" if n.is_empty() => return empty("smallest"),
        "smallest" => Value::Number(n.iter().copied().fold(f64::INFINITY, f64::min)),
        "largest" if n.is_empty() => return empty("largest"),
        "largest" => Value::Number(n.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
        "median" if n.is_empty() => return empty("median"),
        "median" => {
            n.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
            let mid = n.len() / 2;
            Value::Number(if n.len() % 2 == 1 { n[mid] } else { (n[mid - 1] + n[mid]) / 2.0 })
        }
        // How far the numbers are from their mean, as a rule: the standard deviation (of a
        // sample: divided by one less than how many there are).
        "spread" if n.len() < 2 => return Err(String::from("the spread of fewer than two numbers was asked for")),
        "spread" => {
            let mean = n.iter().sum::<f64>() / n.len() as f64;
            let squares: f64 = n.iter().map(|x| (x - mean) * (x - mean)).sum();
            Value::Number(real::sqrt(squares / (n.len() - 1) as f64))
        }
        "sorted" => {
            n.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
            list(n)
        }
        // Each number added to all those before it.
        "running" => {
            let mut total = 0.0;
            list(n.iter().map(|x| {
                total += x;
                total
            })
            .collect())
        }
        _ => return Err(format!("Bravo itself went wrong here (`data` has no `{}`)", function)),
    })
}
