//! The Terminal's `history`: the states of Theos's sources as they've been changed on this
//! computer, and those carried to it.
//!
//! What's kept is `history.bundle` in the folder Theos source, a bundle of git's that goes on
//! from the state of Theos's repository this Theos was built from. All that's worked out about it
//! is worked out by a part in Bravo this program carries (`src/parts/history.bravo`), which is
//! handed everything: what Theos says of that state, the sources it carries, what's kept and the
//! folder's files. Here they're read, and what the part says is to be written is written: the
//! history first, so that nothing it put in the folder's place is ever lost.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::bravo::run::Items;
use crate::build::{ask, folder, message, stem, theos_has, Folder, NOTED};
use crate::pdfpart::{ask_history, Counted, Value};
use crate::terminal::Io;
use theos_app::abi::{own as op, wire};

/// What's kept; and the most a file taken in may be.
pub const KEPT: &str = "history.bundle";
pub const LARGEST: u64 = 64 << 20;

/// Something asked of the history, done once its words have been drawn.
pub struct Asked {
    what: String,
    words: Vec<String>,
    /// What `history take` is given.
    file: Vec<u8>,
}

fn text(t: &str) -> Value {
    Value::Text(Counted::new(String::from(t)))
}

fn texts<'a>(l: impl Iterator<Item = &'a str>) -> Value {
    Value::List(Counted::new(Items(l.map(text).collect())))
}

fn lines(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::List(l)) => l.0.iter().map(|t| String::from(t.text())).collect(),
        _ => Vec::new(),
    }
}

fn bytes(v: Option<&Value>) -> Vec<u8> {
    match v {
        Some(Value::Bytes(b)) => b.0.clone(),
        _ => Vec::new(),
    }
}

impl Asked {
    pub fn new(what: &str, words: Vec<String>, file: Vec<u8>) -> Asked {
        Asked { what: String::from(what), words, file }
    }

    /// All of it: what there is to say, or why it wasn't done (then nothing was written).
    pub fn done(&mut self, io: &mut Io) -> Result<Vec<String>, String> {
        let theos = theos_has()?;
        let base = ask(wire::W::new().u8(op::BASE))?;
        let f = folder(io, false)?;
        // The folder's sources, and Theos's own: where the two are the same, read once.
        let mut here: Vec<(&str, String)> = Vec::new();
        for e in &f.inside {
            if let Some(name) = stem(e) {
                let data = io.storage.read_file(io.usb, e).map_err(message)?;
                here.push((name, String::from_utf8(data).map_err(|_| format!("{}.bravo isn't text", name))?));
            }
        }
        let mut carried: Vec<(&str, String)> = Vec::new();
        for line in &theos {
            let name = line.split(' ').next().unwrap_or("");
            let same = f.here.contains(line).then(|| here.iter().find(|h| h.0 == name)).flatten();
            carried.push((name, match same {
                Some(h) => h.1.clone(),
                None => ask(wire::W::new().u8(op::SOURCE).str(name))?,
            }));
        }
        let kept = match f.inside.iter().find(|e| e.name == KEPT) {
            Some(e) if e.size > LARGEST => return Err(format!("{} is too big to be read", KEPT)),
            Some(e) => io.storage.read_file(io.usb, e).map_err(message)?,
            None => Vec::new(),
        };
        let args = alloc::vec![
            text(&base),
            texts(carried.iter().map(|c| c.0)),
            texts(carried.iter().map(|c| c.1.as_str())),
            Value::of_bytes(kept),
            texts(here.iter().map(|h| h.0)),
            texts(here.iter().map(|h| h.1.as_str())),
            Value::Truth(f.noted == theos),
            text(&self.what),
            texts(self.words.iter().map(String::as_str)),
            Value::of_bytes(core::mem::take(&mut self.file)),
        ];
        // (`Answer` in history.bravo: lines, wrong, store, names, texts, gone, filled.)
        let v = ask_history(args).ok_or("the part of Theos that keeps the history stopped (the log says why): nothing was changed")?;
        let wrong = v.field(1).map_or("", |t| t.text());
        if !wrong.is_empty() {
            return Err(String::from(wrong));
        }
        let store = bytes(v.field(2));
        if !store.is_empty() {
            put(io, &f, KEPT, &store)?;
        }
        for (name, text) in lines(v.field(3)).iter().zip(lines(v.field(4))) {
            put(io, &f, &format!("{}.bravo", name), text.as_bytes())?;
        }
        for name in lines(v.field(5)) {
            if let Some(e) = f.inside.iter().find(|e| stem(e) == Some(&name)) {
                io.storage.recycle_in(io.usb, &f.dir, e).map_err(message)?;
            }
        }
        if matches!(v.field(6), Some(Value::Truth(true))) {
            put(io, &f, NOTED, (theos.join("\n") + "\n").as_bytes())?;
        }
        let said = lines(v.field(0));
        theos_app::log(&format!("history {}: {} lines said, {} bytes kept, {} files written", self.what, said.len(), store.len(), lines(v.field(3)).len()));
        Ok(said)
    }
}

fn put(io: &mut Io, f: &Folder, name: &str, data: &[u8]) -> Result<(), String> {
    let old = f.inside.iter().find(|e| e.name == name);
    io.storage.save_file(io.usb, &f.dir, old, name, data).map_err(|e| format!("{}: {}", name, message(e)))?;
    Ok(())
}
