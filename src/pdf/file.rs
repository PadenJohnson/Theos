//! A PDF file. The way round it (its tables of where things are, or the whole of it looked
//! through when they're damaged), its things by their numbers, its lock and its pages are
//! worked out by the program in Bravo `pdf.bravo`. Here: the open file as that keeps it, and
//! what it gives made into what the drawing takes (`Obj`), each thing once.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use super::filter;
use super::obj::{Dict, Obj};
use crate::pdfpart::{ask, change, Value};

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
    fn told(&self, function: &str, more: Vec<Value>) -> Value {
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
                let (data, _) = filter::decode(&d2, &raw);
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
