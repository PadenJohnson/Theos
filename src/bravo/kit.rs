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

pub const KITS: [&Kit; 7] = [&GRAPHICS, &DATA, &STORE, &TIME, &SOUND, &GAME, &GAME3D];

/// Sub-languages that are planned and not made: named here so that asking for one says so.
pub const PLANNED: [&str; 1] = ["machine"];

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
    Some(440.0 * libm::pow(2.0, ((octave - 4) * 12 + steps - 9) as f64 / 12.0))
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
    Some(if ending { String::from(name) } else { format!("{}.txt", name) })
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
        _ => Err(format!("Bravo itself went wrong here (`{}` isn't done here)", kit)),
    }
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
pub fn data(function: &str, args: &[Value]) -> Result<Value, String> {
    let empty = |what: &str| Err(format!("the {} of an empty list was asked for", what));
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
            Value::Number(libm::sqrt(squares / (n.len() - 1) as f64))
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
