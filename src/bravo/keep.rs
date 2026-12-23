//! Values as words, and back: what `keep` writes and `kept` reads (the `store` sub-language).
//!
//! A kept value is written the way a program would write it: `42`, `"milk"`,
//! `[Item(name: "Milk", price: 1.25), Item(name: "Eggs", price: 0.35)]`. So a person can open
//! what a program kept in the Text Editor, read it and mend it, and nothing but Bravo's own
//! reader is needed to bring it back.
//!
//! Reading goes by the type the program says the value is, and trusts nothing: words that
//! don't make a value of that type make nothing at all (`kept` then gives `nothing`), never
//! a wrong value and never a stopped program. A record kept before one of its fields was
//! thought of gets what that field starts as; a field the record no longer has is passed
//! over.

use alloc::collections::BTreeMap;
use super::share::Counted;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use super::code::{Code, Expr, Type};
use super::lex::{self, Kw, Sym, TextPart, Tok, Token};
use super::run::{Entries, Items, Key, Value};

/// How deep things may be inside each other in what's kept, and how long it may be.
const DEEPEST: u32 = 100;
const LONGEST: usize = 32 * 1024 * 1024;

// ---- writing --------------------------------------------------------------------------------

/// A list of numbers of a size, sixteen to a line.
fn rows<T: core::fmt::Display>(b: &[T], out: &mut String) {
    out.push_str("[\n");
    for row in b.chunks(16) {
        out.push_str("    ");
        for x in row {
            let _ = write!(out, "{}, ", x);
        }
        out.push('\n');
    }
    out.push_str("]\n");
}

/// The same in a row (inside something else).
fn in_row<T: core::fmt::Display>(b: &[T], out: &mut String) {
    out.push('[');
    for (k, x) in b.iter().enumerate() {
        if k > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{}", x);
    }
    out.push(']');
}

/// A value as words. `Err`: why it can't be kept.
pub fn write(code: &Code, v: &Value) -> Result<String, String> {
    let mut out = String::new();
    // (A list's or a table's things a line each, so the file reads well: one member a line.)
    match v {
        Value::Bytes(b) if !b.is_empty() => rows(&b, &mut out),
        Value::Int16s(b) if !b.is_empty() => rows(&b, &mut out),
        Value::Int32s(b) if !b.is_empty() => rows(&b, &mut out),
        Value::List(items) if !items.is_empty() => {
            out.push_str("[\n");
            for i in items.iter() {
                out.push_str("    ");
                value(code, i, 1, &mut out)?;
                out.push_str(",\n");
            }
            out.push_str("]\n");
        }
        Value::Table(t) if !t.is_empty() => {
            out.push_str("[\n");
            for (k, v) in t.iter() {
                out.push_str("    ");
                key(k, &mut out);
                out.push_str(": ");
                value(code, v, 1, &mut out)?;
                out.push_str(",\n");
            }
            out.push_str("]\n");
        }
        v => {
            value(code, v, 0, &mut out)?;
            out.push('\n');
        }
    }
    Ok(out)
}

fn key(k: &Key, out: &mut String) {
    match k {
        Key::Whole(w) => {
            let _ = write!(out, "{}", w);
        }
        Key::Text(t) => text(t, out),
    }
}

fn text(t: &str, out: &mut String) {
    out.push('"');
    super::fmt::quoted(t, out);
    out.push('"');
}

fn value(code: &Code, v: &Value, depth: u32, out: &mut String) -> Result<(), String> {
    if depth > DEEPEST {
        return Err(String::from("it has things inside things more than a hundred deep, which is too deep to keep"));
    }
    if out.len() > LONGEST {
        return Err(String::from("it's too big to keep (more than 32 MB of words)"));
    }
    let row = |items: &[Value], out: &mut String| -> Result<(), String> {
        for (k, i) in items.iter().enumerate() {
            if k > 0 {
                out.push_str(", ");
            }
            value(code, i, depth + 1, out)?;
        }
        Ok(())
    };
    match v {
        Value::Whole(w) => {
            let _ = write!(out, "{}", w);
        }
        Value::Number(n) if n.is_finite() => {
            // (All of it, so it comes back the same; with a point, so it reads as a number.)
            let size = real::fabs(*n);
            let mut written = String::new();
            if size != 0.0 && (size >= 1e16 || size < 1e-6) {
                let _ = write!(written, "{:e}", n);
            } else {
                let _ = write!(written, "{}", n);
                if !written.contains('.') {
                    written.push_str(".0");
                }
            }
            out.push_str(&written);
        }
        Value::Number(_) => return Err(String::from("a number that isn't a number at all (or is past all numbers) can't be kept")),
        Value::Truth(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Text(t) => text(t, out),
        Value::Nothing => out.push_str("nothing"),
        Value::Colour(c) => {
            let _ = write!(out, "colour({}, {}, {})", (c >> 16) & 255, (c >> 8) & 255, c & 255);
        }
        Value::List(items) => {
            out.push('[');
            row(items, out)?;
            out.push(']');
        }
        // (A list of bytes is written as a list of whole numbers, and read back as bytes;
        // likewise 16- and 32-bit numbers.)
        Value::Bytes(b) => in_row(&b, out),
        Value::Int16s(b) => in_row(&b, out),
        Value::Int32s(b) => in_row(&b, out),
        Value::Table(t) => {
            out.push('[');
            if t.is_empty() {
                out.push(':');
            }
            for (k, (name, v)) in t.iter().enumerate() {
                if k > 0 {
                    out.push_str(", ");
                }
                key(name, out);
                out.push_str(": ");
                value(code, v, depth + 1, out)?;
            }
            out.push(']');
        }
        Value::Record(r, fields) => {
            let info = &code.records[*r as usize];
            out.push_str(&info.name);
            out.push('(');
            for (k, f) in fields.iter().enumerate() {
                if k > 0 {
                    out.push_str(", ");
                }
                out.push_str(&info.fields[k].0);
                out.push_str(": ");
                value(code, f, depth + 1, out)?;
            }
            out.push(')');
        }
        Value::Case(c, k, held) => {
            out.push_str(&code.choices[*c as usize].cases[*k as usize].name);
            if let Some(held) = held {
                out.push('(');
                row(held, out)?;
                out.push(')');
            }
        }
    }
    Ok(())
}

// ---- an app's state -------------------------------------------------------------------------

/// The file an app's state is kept in, in the program's own folder: Theos's own name, which
/// no program can keep anything under (`kit::file_name`).
pub const STATE_FILE: &str = "As it was.txt";

/// An app's state as words: each thing on a line of its own, `name: value`, the value as
/// `keep` writes it. So an app that's opened again is as it was (`run.rs`, "an app"), and a
/// person who opens the file sees what the app remembers, in the program's own names.
pub fn write_state(code: &Code, app: &str, things: &[(&str, &Value)]) -> Result<String, String> {
    let mut out = String::new();
    let _ = writeln!(out, "-- What \"{}\" was like when it was last used: Theos keeps it here, and the app is the", app.replace('"', "'"));
    let _ = writeln!(out, "-- same when it's opened again. Each line is something the program's `state` remembers.");
    for (name, v) in things {
        out.push_str(name);
        out.push_str(": ");
        out.push_str(&write(code, v)?);
        if out.len() > LONGEST {
            return Err(String::from("it's too big to keep (more than 32 MB of words)"));
        }
    }
    Ok(out)
}

/// A kept state set aside (`run.rs`, `state_aside`: the app stopped on it as soon as it was
/// opened): the same words with each line made a note, under lines that say why, so nothing
/// in them is read as a thing of the state and a person can still see what was there.
/// `None`: the words couldn't be written back, and only the lines that say so are.
pub fn state_aside(app: &str, words: Option<&str>) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "-- \"{}\" stopped as soon as it was opened as it was last used, before anything was done", app.replace('"', "'"));
    let _ = writeln!(out, "-- in it. So that it can be opened, it starts as it's written the next time.");
    match words {
        Some(words) => {
            let _ = writeln!(out, "-- What it remembered is below, set aside (Theos doesn't read lines that begin like these):");
            for line in words.lines() {
                out.push_str("--     ");
                out.push_str(line);
                out.push('\n');
            }
        }
        None => out.push_str("-- What it remembered was too much to set aside here, and is gone.\n"),
    }
    out
}

/// A kept state's words, read by the names and types the program has now. For each thing
/// asked for: its value, or nothing where the words have no such name or what's kept under
/// it isn't a value of the type the thing has now (the program has changed since, or the
/// file was damaged or mended by hand). Never a wrong value: such a thing starts as the
/// program says, and the others are still as they were.
///
/// A thing begins on a line that starts with its name and a colon, and goes on to the next
/// such line: the words are cut there before anything is read, so whatever is wrong with
/// one thing (a bracket never closed) is wrong with that thing alone. (No line inside a
/// value starts so, as values are written: what's inside a list is set in from the margin,
/// and a text is on one line.)
pub fn read_state(code: &Code, words: &str, things: &[(&str, &Type)], default: &mut dyn FnMut(&Expr) -> Option<Value>) -> Vec<Option<Value>> {
    let mut found: Vec<Option<Value>> = things.iter().map(|_| None).collect();
    if words.len() > LONGEST {
        return found;
    }
    // Where each thing begins: (the line's start, the name's end).
    let name_end = |line: &str| -> Option<usize> {
        let end = line.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
        (end > 0 && line[end..].starts_with(':') && !line.starts_with(|c: char| c.is_ascii_digit())).then_some(end)
    };
    let mut begins: Vec<(usize, usize)> = Vec::new();
    let mut at = 0;
    for line in words.split_inclusive('\n') {
        if let Some(end) = name_end(line) {
            begins.push((at, end));
        }
        at += line.len();
    }
    for (k, &(start, end)) in begins.iter().enumerate() {
        let name = &words[start..start + end];
        let until = begins.get(k + 1).map_or(words.len(), |b| b.0);
        let Some(which) = things.iter().position(|t| t.0 == name) else { continue };
        // (The first of a name is the one that counts.)
        if found[which].is_none() {
            found[which] = read(code, &words[start + end + 1..until], things[which].1, default);
        }
    }
    found
}

// ---- reading --------------------------------------------------------------------------------

struct Reader<'a> {
    code: &'a Code,
    toks: Vec<Token>,
    at: usize,
    /// What a record's field starts as, worked out (the program's own doing).
    default: &'a mut dyn FnMut(&Expr) -> Option<Value>,
}

/// Words as a value of this type, or nothing if they aren't one.
pub fn read(code: &Code, words: &str, ty: &Type, default: &mut dyn FnMut(&Expr) -> Option<Value>) -> Option<Value> {
    if words.len() > LONGEST {
        return None;
    }
    let toks = lex::lex(words, 1, 1).ok()?;
    let mut r = Reader { code, toks, at: 0, default };
    let v = r.value(ty, 0)?;
    // (Nothing more after it but the end.)
    r.newlines();
    matches!(r.peek(), Tok::Eof).then_some(v)
}

impl Reader<'_> {
    fn peek(&self) -> &Tok {
        self.toks.get(self.at).map_or(&Tok::Eof, |t| &t.tok)
    }
    fn next(&mut self) -> Tok {
        let t = self.peek().clone();
        self.at += 1;
        t
    }
    fn newlines(&mut self) {
        while matches!(self.peek(), Tok::Newline | Tok::Comment(_)) {
            self.at += 1;
        }
    }
    fn sym(&mut self, s: Sym) -> Option<()> {
        (self.next() == Tok::Sym(s)).then_some(())
    }
    fn is(&self, s: Sym) -> bool {
        *self.peek() == Tok::Sym(s)
    }
    /// A comma between things; or (true) the bracket that ends them, after a comma or not.
    fn after_one(&mut self, close: Sym) -> Option<bool> {
        if self.is(Sym::Comma) {
            self.at += 1;
        }
        if self.is(close) {
            self.at += 1;
            return Some(true);
        }
        Some(false)
    }

    /// A written text: only its letters (nothing to be worked out inside it).
    fn text(&mut self) -> Option<String> {
        let Tok::Text(parts) = self.next() else { return None };
        let mut out = String::new();
        for p in parts {
            match p {
                TextPart::Lit(s) => out.push_str(&s),
                TextPart::Code(..) => return None,
            }
        }
        Some(out)
    }

    fn whole(&mut self) -> Option<i64> {
        let minus = self.is(Sym::Minus);
        if minus {
            self.at += 1;
        }
        match self.next() {
            Tok::Whole(w, _) => Some(if minus { w.checked_neg()? } else { w }),
            _ => None,
        }
    }

    /// Whatever value comes next, passed over (a field the record no longer has): everything
    /// up to the comma or the bracket that ends it, brackets inside it counted.
    fn pass_over(&mut self) -> Option<()> {
        let mut open = 0usize;
        loop {
            match self.peek() {
                Tok::Eof => return None,
                Tok::Sym(Sym::LParen | Sym::LBracket) => open += 1,
                Tok::Sym(Sym::RParen | Sym::RBracket | Sym::Comma) if open == 0 => return Some(()),
                Tok::Sym(Sym::RParen | Sym::RBracket) => open -= 1,
                _ => {}
            }
            self.at += 1;
        }
    }

    fn value(&mut self, ty: &Type, depth: u32) -> Option<Value> {
        if depth > DEEPEST {
            return None;
        }
        Some(match ty {
            Type::Whole => Value::Whole(self.whole()?),
            Type::Number => {
                let minus = self.is(Sym::Minus);
                if minus {
                    self.at += 1;
                }
                let n = match self.next() {
                    Tok::Number(n, _) => n,
                    Tok::Whole(w, _) => w as f64,
                    _ => return None,
                };
                Value::Number(if minus { -n } else { n })
            }
            Type::Truth => match self.next() {
                Tok::Key(Kw::True) => Value::Truth(true),
                Tok::Key(Kw::False) => Value::Truth(false),
                _ => return None,
            },
            Type::Text => Value::Text(Counted::new(self.text()?)),
            Type::Maybe(inner) => {
                if *self.peek() == Tok::Key(Kw::Nothing) {
                    self.at += 1;
                    Value::Nothing
                } else {
                    self.value(inner, depth)?
                }
            }
            // (The checker lets nothing be kept or read back as "whatever type this is".)
            Type::Var(_) => return None,
            // (A thing is in the world of one run: its number means nothing in the next.)
            Type::Thing => return None,
            Type::Colour => {
                if self.next() != Tok::Name(String::from("colour")) {
                    return None;
                }
                self.sym(Sym::LParen)?;
                let mut c = 0u32;
                for k in 0..3 {
                    if k > 0 {
                        self.sym(Sym::Comma)?;
                    }
                    c = c << 8 | self.whole()?.clamp(0, 255) as u32;
                }
                self.sym(Sym::RParen)?;
                Value::Colour(c)
            }
            Type::List(item) if matches!(**item, Type::Byte | Type::Int16 | Type::Int32) => {
                self.sym(Sym::LBracket)?;
                let mut out: Vec<i64> = Vec::new();
                loop {
                    if self.is(Sym::RBracket) {
                        self.at += 1;
                        break;
                    }
                    out.push(self.whole()?);
                    if self.after_one(Sym::RBracket)? {
                        break;
                    }
                }
                // (Each has to fit, or what was kept isn't what's asked for.)
                match **item {
                    Type::Byte => Value::Bytes(Counted::new(super::run::Packed(out.iter().map(|&w| u8::try_from(w).ok()).collect::<Option<_>>()?))),
                    Type::Int16 => Value::Int16s(Counted::new(super::run::Packed(out.iter().map(|&w| i16::try_from(w).ok()).collect::<Option<_>>()?))),
                    _ => Value::Int32s(Counted::new(super::run::Packed(out.iter().map(|&w| i32::try_from(w).ok()).collect::<Option<_>>()?))),
                }
            }
            Type::List(item) => {
                self.sym(Sym::LBracket)?;
                let mut out = Vec::new();
                loop {
                    if self.is(Sym::RBracket) {
                        self.at += 1;
                        break;
                    }
                    out.push(self.value(item, depth + 1)?);
                    if self.after_one(Sym::RBracket)? {
                        break;
                    }
                }
                Value::List(Counted::new(Items(out)))
            }
            // (A byte by itself is never wanted: only a list of them.)
            Type::Byte | Type::Int16 | Type::Int32 => return None,
            Type::Table(k, v) => {
                self.sym(Sym::LBracket)?;
                let mut out = BTreeMap::new();
                if self.is(Sym::Colon) {
                    self.at += 1;
                    self.sym(Sym::RBracket)?;
                    return Some(Value::Table(Counted::new(Entries(out))));
                }
                loop {
                    if self.is(Sym::RBracket) {
                        self.at += 1;
                        break;
                    }
                    let key = match &**k {
                        Type::Whole => Key::Whole(self.whole()?),
                        Type::Text => Key::Text(Counted::new(self.text()?)),
                        _ => return None,
                    };
                    self.sym(Sym::Colon)?;
                    out.insert(key, self.value(v, depth + 1)?);
                    if self.after_one(Sym::RBracket)? {
                        break;
                    }
                }
                Value::Table(Counted::new(Entries(out)))
            }
            Type::Record(r) => {
                let info = &self.code.records[*r];
                if self.next() != Tok::TypeName(info.name.clone()) {
                    return None;
                }
                self.sym(Sym::LParen)?;
                let mut fields: Vec<Option<Value>> = alloc::vec![None; info.fields.len()];
                loop {
                    if self.is(Sym::RParen) {
                        self.at += 1;
                        break;
                    }
                    let Tok::Name(name) = self.next() else { return None };
                    self.sym(Sym::Colon)?;
                    match info.fields.iter().position(|f| f.0 == name) {
                        Some(k) => fields[k] = Some(self.value(&info.fields[k].1, depth + 1)?),
                        None => self.pass_over()?,
                    }
                    if self.after_one(Sym::RParen)? {
                        break;
                    }
                }
                // A field that wasn't there: what it starts as, if the record says.
                let mut out = Vec::with_capacity(fields.len());
                for (k, f) in fields.into_iter().enumerate() {
                    out.push(match f {
                        Some(v) => v,
                        None => (self.default)(info.defaults.get(k)?.as_ref()?)?,
                    });
                }
                Value::Record(*r as u32, Counted::new(Items(out)))
            }
            Type::Choice(c) => {
                let info = &self.code.choices[*c];
                let Tok::Name(name) = self.next() else { return None };
                let k = info.cases.iter().position(|case| case.name == name)?;
                let holds = &info.cases[k].fields;
                if holds.is_empty() {
                    return Some(Value::Case(*c as u16, k as u16, None));
                }
                self.sym(Sym::LParen)?;
                let mut out = Vec::with_capacity(holds.len());
                for (i, (_, t)) in holds.iter().enumerate() {
                    if i > 0 {
                        self.sym(Sym::Comma)?;
                    }
                    out.push(self.value(t, depth + 1)?);
                }
                self.after_one(Sym::RParen)?.then_some(())?;
                Value::Case(*c as u16, k as u16, Some(Counted::new(Items(out))))
            }
            Type::Unit | Type::NothingYet | Type::EmptyList | Type::EmptyTable | Type::Wrong => return None,
        })
    }
}
