//! A PDF file. The way round it (its tables of where things are, or the whole of it looked
//! through when they're damaged), its things by their numbers, its lock and its pages are
//! worked out by the program in Bravo `pdf.bravo`. Here: the open file as that keeps it, and
//! what it gives made into what the drawing takes (`Obj`), each thing once; and a stream's
//! bytes with their packing undone, which the program does too (`unpack.bravo`).

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use super::obj::{Dict, Obj};
use crate::pdfpart::{ask, change, choice_of, record_of, Counted, Items, Value};

#[derive(Clone)]
pub struct Page {
    /// Object number of the page (0 if it had none).
    pub id: u32,
    pub dict: Dict,
    pub resources: Dict,
    pub media: [f32; 4],
    pub crop: [f32; 4],
    pub rotate: i32,
}

pub struct PdfFile {
    /// The open file, as the program keeps it (its first field: the file's bytes).
    file: RefCell<Value>,
    pub trailer: Dict,
    encrypted: bool,
    pub pages: Vec<Page>,
    cache: RefCell<BTreeMap<u32, Obj>>,
}

/// A thing as the program gives it (`choice Thing`, whose cases are counted from 0).
pub fn obj(data: &[u8], v: &Value) -> Obj {
    let Value::Case(_, which, _) = v else { return Obj::Null };
    let held = |k: usize| v.items().get(k).unwrap_or(&Value::Nothing);
    match which {
        1 => Obj::Bool(held(0).truth()),
        2 => Obj::Int(held(0).whole()),
        3 => Obj::Real(match held(0) {
            Value::Number(x) => *x as f32,
            _ => 0.0,
        }),
        4 => Obj::Name(letters(held(0))),
        5 => Obj::Str(held(0).bytes().to_vec()),
        6 => Obj::Array(held(0).items().iter().map(|i| obj(data, i)).collect()),
        7 => Obj::Dict(dict(data, held(0))),
        8 => {
            let (place, long) = (held(1).whole() as usize, held(2).whole() as usize);
            Obj::Stream(dict(data, held(0)), data.get(place..place.saturating_add(long)).unwrap_or(&[]).to_vec())
        }
        9 => Obj::Stream(dict(data, held(0)), held(1).bytes().to_vec()),
        10 => Obj::Ref(held(0).whole() as u32, held(1).whole() as u16),
        _ => Obj::Null,
    }
}

/// An open file's bytes.
pub(super) fn bytes_of(file: &Value) -> &[u8] {
    file.field(0).map_or(&[], Value::bytes)
}

/// A name: a letter for each of its bytes.
fn letters(v: &Value) -> Vec<u8> {
    v.text().chars().map(|c| c as u8).collect()
}

fn dict(data: &[u8], v: &Value) -> Dict {
    Dict(v.items().iter().map(|p| (letters(p.field(0).unwrap_or(&Value::Nothing)), p.field(1).map_or(Obj::Null, |t| obj(data, t)))).collect())
}

/// A name's letters as the program keeps them: a letter for each byte.
fn lettered(b: &[u8]) -> Value {
    Value::Text(Counted::new(b.iter().map(|c| *c as char).collect::<String>()))
}

/// A thing of the drawing's as the program takes it: the other way from `obj`. (None: the
/// program has no such kinds of thing, which can't be.)
pub(super) fn thing(o: &Obj) -> Option<Value> {
    let choice = choice_of("Thing")?;
    let case = |which: u16, held: Vec<Value>| Value::Case(choice, which, if held.is_empty() { None } else { Some(Counted::new(Items(held))) });
    Some(match o {
        Obj::Null => case(0, Vec::new()),
        Obj::Bool(b) => case(1, vec![Value::Truth(*b)]),
        Obj::Int(n) => case(2, vec![Value::Whole(*n)]),
        Obj::Real(x) => case(3, vec![Value::Number(*x as f64)]),
        Obj::Name(n) => case(4, vec![lettered(n)]),
        Obj::Str(s) => case(5, vec![Value::of_bytes(s.clone())]),
        Obj::Array(a) => case(6, vec![Value::of_items(a.iter().map(thing).collect::<Option<Vec<_>>>()?)]),
        Obj::Dict(d) => case(7, vec![pairs(d)?]),
        Obj::Stream(d, bytes) => case(9, vec![pairs(d)?, Value::of_bytes(bytes.clone())]),
        Obj::Ref(n, g) => case(10, vec![Value::Whole(*n as i64), Value::Whole(*g as i64)]),
    })
}

/// A dictionary as the program takes one.
fn pairs(d: &Dict) -> Option<Value> {
    let pair = record_of("Pair")?;
    Some(Value::of_items(d.0.iter().map(|(k, v)| Some(Value::Record(pair, Counted::new(Items(vec![lettered(k), thing(v)?]))))).collect::<Option<Vec<_>>>()?))
}

/// The packings of a stream as (name, details), in order.
fn packings(d: &Dict) -> Vec<(Vec<u8>, Option<Dict>)> {
    let f = d.get("Filter").or_else(|| d.get("F"));
    let p = d.get("DecodeParms").or_else(|| d.get("DP"));
    let names: Vec<Vec<u8>> = match f {
        Some(Obj::Name(n)) => vec![n.clone()],
        Some(Obj::Array(a)) => a.iter().filter_map(|o| o.as_name().map(|n| n.to_vec())).collect(),
        _ => Vec::new(),
    };
    let parms: Vec<Option<Dict>> = match p {
        Some(Obj::Dict(d)) => vec![Some(d.clone())],
        Some(Obj::Array(a)) => a.iter().map(|o| o.as_dict().cloned()).collect(),
        _ => Vec::new(),
    };
    names.into_iter().enumerate().map(|(i, n)| (n, parms.get(i).cloned().flatten())).collect()
}

/// The packings the program undoes; any other is a picture's own (JPEG, fax, JBIG2, JPEG 2000).
const UNDONE: [&[u8]; 11] = [b"FlateDecode", b"Fl", b"LZWDecode", b"LZW", b"ASCII85Decode", b"A85", b"ASCIIHexDecode", b"AHx", b"RunLengthDecode", b"RL", b"Crypt"];

/// A stream's bytes with its packing undone as far as the first picture's own packing, which
/// is given with its details if there is one. The unpacking is the program's
/// (`unpack.bravo`: deflate with what a predictor took away put back, LZW, the two ways of
/// bytes as letters, runs); which packing is left is said here, by the same rule.
pub fn unpacked(d: &Dict, data: &[u8]) -> (Vec<u8>, Option<(Vec<u8>, Option<Dict>)>) {
    let left = packings(d).into_iter().find(|(name, _)| !UNDONE.contains(&name.as_slice()));
    // (Nothing packed it, or nothing the program undoes comes first: the bytes as they are.)
    if packings(d).first().is_none_or(|(name, _)| !UNDONE.contains(&name.as_slice())) {
        return (data.to_vec(), left);
    }
    match pairs(d).and_then(|about| ask("unpacked_by", vec![about, Value::of_bytes(data.to_vec())])) {
        Some(said) => (said.field(0).map_or(Vec::new(), |b| b.bytes().to_vec()), left),
        None => (data.to_vec(), left),
    }
}

fn four(v: Option<&Value>) -> [f32; 4] {
    let n = v.map_or(&[][..], Value::items);
    core::array::from_fn(|k| match n.get(k) {
        Some(Value::Number(x)) => *x as f32,
        _ => 0.0,
    })
}

impl PdfFile {
    pub fn open(data: Vec<u8>) -> Result<PdfFile, String> {
        let v = ask("opened", vec![Value::of_bytes(data)]).ok_or("it couldn't be read")?;
        for line in v.field(2).map_or(&[][..], Value::items) {
            kprintln!("pdf: {}", line.text());
        }
        let problem = v.field(3).map_or("", Value::text);
        if !problem.is_empty() {
            return Err(String::from(problem));
        }
        let file = v.field(0).ok_or("it couldn't be read")?;
        let data = bytes_of(file);
        let under = |v: &Value, k: usize| v.field(k).map_or(Dict::default(), |d| dict(data, d));
        let pages = v.field(1).map_or(&[][..], Value::items).iter().map(|p| Page {
            id: p.field(0).map_or(0, Value::whole) as u32,
            dict: under(p, 1),
            resources: under(p, 2),
            media: four(p.field(3)),
            crop: four(p.field(4)),
            rotate: p.field(5).map_or(0, Value::whole) as i32,
        });
        let pages = pages.collect();
        let (trailer, encrypted) = (under(file, 3), file.field(4).is_some_and(Value::truth));
        let file = v.into_items().into_iter().next().unwrap_or(Value::Nothing);
        Ok(PdfFile { file: RefCell::new(file), trailer, encrypted, pages, cache: RefCell::new(BTreeMap::new()) })
    }

    /// One of the program's functions asked of the open file, which may come back changed (it
    /// keeps what it has read).
    pub(super) fn told(&self, function: &str, more: Vec<Value>) -> Value {
        let mut file = self.file.borrow_mut();
        if matches!(*file, Value::Nothing) {
            return Value::Nothing;
        }
        let mut args = vec![core::mem::replace(&mut *file, Value::Nothing)];
        args.extend(more);
        let (said, now) = change(function, args);
        *file = now.unwrap_or(Value::Nothing);
        said.unwrap_or(Value::Nothing)
    }

    /// A thing as the program gave it, as the drawing's (a stream's bytes are the file's);
    /// and a dictionary.
    pub(super) fn obj_of(&self, v: &Value) -> Obj {
        obj(bytes_of(&self.file.borrow()), v)
    }

    pub(super) fn dict_of(&self, v: &Value) -> Dict {
        dict(bytes_of(&self.file.borrow()), v)
    }

    /// An object by number (Null if missing).
    pub fn get(&self, num: u32) -> Obj {
        if let Some(o) = self.cache.borrow().get(&num) {
            return o.clone();
        }
        let thing = self.told("object", vec![Value::Whole(num as i64)]);
        let o = obj(bytes_of(&self.file.borrow()), &thing);
        self.cache.borrow_mut().insert(num, o.clone());
        o
    }

    /// Follow references.
    pub fn resolve(&self, o: &Obj) -> Obj {
        let mut cur = o.clone();
        for _ in 0..16 {
            match cur {
                Obj::Ref(n, _) => cur = self.get(n),
                _ => return cur,
            }
        }
        Obj::Null
    }

    /// A dictionary entry, with references followed.
    pub fn dget(&self, d: &Dict, k: &str) -> Obj {
        match d.get(k) {
            Some(o) => self.resolve(o),
            None => Obj::Null,
        }
    }

    /// A stream's data with the general filters undone (image filters left in place).
    pub fn stream_data(&self, o: &Obj) -> Option<(Dict, Vec<u8>)> {
        match self.resolve(o) {
            Obj::Stream(d, raw) => {
                let mut d2 = d.clone();
                // Resolve indirect filter parameters.
                for k in ["Filter", "DecodeParms"] {
                    if let Some(v) = d.get(k) {
                        let r = self.resolve(v);
                        d2.set(k, r);
                    }
                }
                let (data, _) = unpacked(&d2, &raw);
                Some((d2, data))
            }
            _ => None,
        }
    }

    /// The open file as the program keeps it.
    pub(super) fn held(&self) -> Value {
        self.file.borrow().clone()
    }

    /// Whether it was locked (and opened without a password).
    pub fn encrypted(&self) -> bool {
        self.encrypted
    }

    pub fn title(&self) -> Option<String> {
        Some(self.told("title", Vec::new()).into_text()).filter(|t| !t.is_empty())
    }
}
