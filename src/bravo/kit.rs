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
use alloc::rc::Rc;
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
    Nothing,
}

pub struct KitFn {
    pub name: &'static str,
    pub takes: &'static [(&'static str, T)],
    pub gives: T,
    /// It only works a value out from what it's given (so a `let` outside the functions
    /// may call it: `let sky = colour(120, 180, 240)`).
    pub pure: bool,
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
    KitFn { name, takes, gives, pure: false }
}

/// A function that only works a value out.
const fn v(name: &'static str, takes: &'static [(&'static str, T)], gives: T) -> KitFn {
    KitFn { name, takes, gives, pure: true }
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
        f("background", &[("colour", Colour)], Nothing),
        f("ink", &[("colour", Colour)], Nothing),
        f("pen", &[("wide", Number)], Nothing),
        f("letters", &[("tall", Whole)], Nothing),
        v("colour", &[("red", Whole), ("green", Whole), ("blue", Whole)], Colour),
        f("dot", &[("x", Number), ("y", Number)], Nothing),
        f("line", &[("x1", Number), ("y1", Number), ("x2", Number), ("y2", Number)], Nothing),
        f("box", &[("x", Number), ("y", Number), ("wide", Number), ("tall", Number)], Nothing),
        f("outline", &[("x", Number), ("y", Number), ("wide", Number), ("tall", Number)], Nothing),
        f("circle", &[("x", Number), ("y", Number), ("radius", Number)], Nothing),
        f("ring", &[("x", Number), ("y", Number), ("radius", Number)], Nothing),
        f("triangle", &[("x1", Number), ("y1", Number), ("x2", Number), ("y2", Number), ("x3", Number), ("y3", Number)], Nothing),
        f("write", &[("words", Text), ("x", Number), ("y", Number)], Nothing),
        f("next_frame", &[], Nothing),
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

pub const KITS: [&Kit; 2] = [&GRAPHICS, &DATA];

/// Sub-languages that are planned and not made: named here so that asking for one says so.
pub const PLANNED: [&str; 2] = ["store", "machine"];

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
    Value::List(Rc::new(Items(of.into_iter().map(Value::Number).collect())))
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
        return Ok(Value::Table(Rc::new(Entries(count))));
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
