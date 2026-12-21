//! Theos's own reader of the firmware's ACPI code (AML): the small programs a PC's firmware
//! supplies for its devices (how to ask the battery for its charge, whether the lid is shut,
//! how to set the screen's brightness). It loads the firmware's tables into a namespace and
//! runs their methods when asked (`Aml::eval`), reaching the machine through a `Host`.
//!
//! The reading and running are the kernel's part in Bravo, `parts/acpi.bravo` (with
//! `acpi_values` and `acpi_fields`), written from the ACPI specification (6.5, chapters 5, 19
//! and 20) following ACPICA where it leaves a choice. Until 21 December 2026 they were this
//! module's Rust (and before that the acpi crate); `tools/acpitest` holds the Bravo against
//! that Rust on the tables of 90 laptops. Here: the interpreter's state, kept between calls,
//! the calls handed over, and the part's `firmware` words answered through the `Host`.
//! Kernel-free (only `alloc`), so that tool runs it on the computer Theos is made on.

pub mod name;
pub mod value;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

pub use name::Name;
pub use value::{obj, text, Value};

use crate::bravo::run::{Items, Packed, Value as B};
use crate::bravo::share::Counted;

/// What went wrong (shown in the log, so its details are only ever printed).
#[derive(Clone)]
#[allow(dead_code)]
pub enum Error {
    /// The bytes ended inside something.
    Truncated,
    BadName,
    /// An opcode this doesn't know, and where.
    BadOpcode(u16, usize),
    NotFound(String),
    /// Wanted, got.
    Type(&'static str, &'static str),
    Index,
    DivideByZero,
    /// An address space nothing handles (yet): its number.
    NoHandler(u8),
    /// What the host said went wrong (an embedded controller that didn't answer).
    Host(String),
    TooDeep,
    /// A loop that didn't end.
    TooLong,
    NotSupported(&'static str),
    /// The firmware's code asked to stop: its type, code and argument.
    Fatal(u8, u32, u64),
    /// What went wrong as the interpreter in Bravo said it (one of the above, in the same
    /// words).
    Firmware(String),
}

impl core::fmt::Debug for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self {
            Error::Truncated => f.write_str("Truncated"),
            Error::BadName => f.write_str("BadName"),
            Error::BadOpcode(o, at) => write!(f, "BadOpcode({}, {})", o, at),
            Error::NotFound(n) => write!(f, "NotFound({:?})", n),
            Error::Type(want, got) => write!(f, "Type({:?}, {:?})", want, got),
            Error::Index => f.write_str("Index"),
            Error::DivideByZero => f.write_str("DivideByZero"),
            Error::NoHandler(s) => write!(f, "NoHandler({})", s),
            Error::Host(w) => write!(f, "Host({:?})", w),
            Error::TooDeep => f.write_str("TooDeep"),
            Error::TooLong => f.write_str("TooLong"),
            Error::NotSupported(w) => write!(f, "NotSupported({:?})", w),
            Error::Fatal(t, c, a) => write!(f, "Fatal({}, {}, {})", t, c, a),
            Error::Firmware(words) => f.write_str(words),
        }
    }
}

/// What the interpreter reaches the machine through.
pub trait Host {
    fn read_mem(&self, addr: u64, bytes: usize) -> u64;
    fn write_mem(&self, addr: u64, bytes: usize, v: u64);
    fn read_io(&self, port: u16, bytes: usize) -> u64;
    fn write_io(&self, port: u16, bytes: usize, v: u64);
    fn read_pci(&self, seg: u16, bus: u8, dev: u8, func: u8, off: u16, bytes: usize) -> u64;
    #[allow(clippy::too_many_arguments)]
    fn write_pci(&self, seg: u16, bus: u8, dev: u8, func: u8, off: u16, bytes: usize, v: u64);
    /// Another address space (the embedded controller's is 3), once `Aml::connect`ed: read
    /// (`write` None) or write `bytes` at `addr`.
    fn region(&self, space: u8, addr: u64, bytes: usize, write: Option<u64>) -> Result<u64, Error>;
    /// Nanoseconds from any fixed time.
    fn nanos(&self) -> u64;
    fn stall(&self, us: u64);
    fn sleep(&self, ms: u64);
    /// The firmware's code says something happened to a device (the lid, a button, a key).
    fn notify(&self, device: &Name, value: u64);
    /// Warnings and the debug object.
    fn say(&self, words: core::fmt::Arguments);
    /// A table the firmware keeps in memory at `addr` (Load), `len` bytes.
    fn table(&self, addr: u64, len: usize) -> Option<alloc::vec::Vec<u8>> {
        if !(36..=1 << 20).contains(&len) {
            return None;
        }
        Some((0..len).map(|k| self.read_mem(addr + k as u64, 1) as u8).collect())
    }
    /// One of the firmware's tables by its signature, OEM ID and OEM table ID (LoadTable;
    /// empty names match any).
    fn find_table(&self, _sig: &[u8], _oem: &[u8], _oem_table: &[u8]) -> Option<alloc::vec::Vec<u8>> {
        None
    }
}

/// The interpreter: the part's state (the namespace, its objects, the tables' bytes), kept
/// between calls, and the machine it reaches.
pub struct Aml<H: Host> {
    pub host: H,
    state: RefCell<Option<B>>,
}

/// The part's `firmware` words answered through the `Host`.
struct Through<'a, H: Host> {
    host: &'a H,
    /// What the last region access that went wrong said.
    problem: String,
}

fn whole(args: &[B], k: usize) -> u64 {
    match args.get(k) {
        Some(B::Whole(w)) => *w as u64,
        _ => 0,
    }
}

fn bytes(args: &[B], k: usize) -> Vec<u8> {
    match args.get(k) {
        Some(B::Bytes(b)) => b.0.clone(),
        _ => Vec::new(),
    }
}

fn b_text(s: &str) -> B {
    B::Text(Counted::new(String::from(s)))
}

fn b_bytes(b: Vec<u8>) -> B {
    B::Bytes(Counted::new(Packed(b)))
}

impl<H: Host> crate::bravo::run::Host for Through<'_, H> {
    fn show(&mut self, _line: &str) {}

    fn kit(&mut self, kit: &str, function: &str, args: &[B]) -> Result<B, String> {
        if kit != "firmware" {
            return Err(format!("`{}` is one of the `{}` sub-language's words, which the firmware's interpreter doesn't answer", function, kit));
        }
        let w = |k: usize| whole(args, k);
        let h = self.host;
        Ok(match function {
            "read_memory" => B::Whole(h.read_mem(w(0), w(1) as usize) as i64),
            "write_memory" => {
                h.write_mem(w(0), w(1) as usize, w(2));
                B::Nothing
            }
            "read_port" => B::Whole(h.read_io(w(0) as u16, w(1) as usize) as i64),
            "write_port" => {
                h.write_io(w(0) as u16, w(1) as usize, w(2));
                B::Nothing
            }
            "read_pci" => B::Whole(h.read_pci(w(0) as u16, w(1) as u8, w(2) as u8, w(3) as u8, w(4) as u16, w(5) as usize) as i64),
            "write_pci" => {
                h.write_pci(w(0) as u16, w(1) as u8, w(2) as u8, w(3) as u8, w(4) as u16, w(5) as usize, w(6));
                B::Nothing
            }
            "read_region" => match h.region(w(0) as u8, w(1), w(2) as usize, None) {
                Ok(v) => B::Whole(v as i64),
                Err(e) => {
                    self.problem = format!("{:?}", e);
                    B::Nothing
                }
            },
            "write_region" => match h.region(w(0) as u8, w(1), w(2) as usize, Some(w(3))) {
                Ok(_) => B::Truth(true),
                Err(e) => {
                    self.problem = format!("{:?}", e);
                    B::Truth(false)
                }
            },
            "region_problem" => b_text(&self.problem),
            "nanoseconds" => B::Whole(h.nanos() as i64),
            "stall" => {
                h.stall(w(0));
                B::Nothing
            }
            "sleep" => {
                h.sleep(w(0));
                B::Nothing
            }
            "notify" => {
                let at = match args.first() {
                    Some(B::Text(t)) => Name::from_str(t.as_str()).unwrap_or_default(),
                    _ => Name::default(),
                };
                h.notify(&at, w(1));
                B::Nothing
            }
            "tell" => {
                if let Some(B::Text(t)) = args.first() {
                    h.say(format_args!("{}", t.as_str()));
                }
                B::Nothing
            }
            "table_at" => h.table(w(0), w(1) as usize).map_or(B::Nothing, b_bytes),
            "find_table" => h.find_table(&bytes(args, 0), &bytes(args, 1), &bytes(args, 2)).map_or(B::Nothing, b_bytes),
            _ => return Err(format!("`{}` isn't one of the firmware's words", function)),
        })
    }
}

/// A field of a record the part gave back.
fn field(v: &B, k: usize) -> B {
    match v {
        B::Record(_, f) => f.0.get(k).cloned().unwrap_or(B::Nothing),
        _ => B::Nothing,
    }
}

fn as_whole(v: &B) -> i64 {
    if let B::Whole(w) = v { *w } else { 0 }
}

fn as_text(v: &B) -> String {
    if let B::Text(t) = v { String::from(t.as_str()) } else { String::new() }
}

/// A value the part gave back, flattened (`Out` records: a package's items are their places
/// in the list), as the rest of Theos reads it.
fn value_from(outs: &[B], k: usize, deep: u32) -> Value {
    let Some(o) = outs.get(k) else { return Value::Uninit };
    if deep > 64 {
        return Value::Uninit;
    }
    let b = || match field(o, 2) {
        B::Bytes(b) => b.0.clone(),
        _ => Vec::new(),
    };
    match as_whole(&field(o, 0)) {
        1 => Value::Integer(as_whole(&field(o, 1)) as u64),
        2 => Value::String(b()),
        3 => Value::Buffer(b()),
        4 => {
            let items = match field(o, 3) {
                B::List(l) => l.0.iter().map(|i| obj(value_from(outs, as_whole(i) as usize, deep + 1))).collect(),
                _ => Vec::new(),
            };
            Value::Package(items)
        }
        5 => Value::Name(Name::from_str(&as_text(&field(o, 4))).unwrap_or_default()),
        6 => Value::Other(as_text(&field(o, 4))),
        _ => Value::Uninit,
    }
}

impl<H: Host> Aml<H> {
    /// A namespace with what the interpreter itself provides: the root scopes, `\_GL`,
    /// `\_OS`, `\_OSI` and `\_REV` (as Windows answers, as Linux and ACPICA do).
    pub fn new(host: H, dsdt_revision: u8) -> Aml<H> {
        let a = Aml { host, state: RefCell::new(None) };
        let st = a.call("interp_new", vec![B::Whole(dsdt_revision as i64)]).ok();
        *a.state.borrow_mut() = st;
        a
    }

    fn call(&self, function: &str, args: Vec<B>) -> Result<B, String> {
        let mut through = Through { host: &self.host, problem: String::new() };
        crate::parts::run_with("acpi", function, args, &mut through)
    }

    /// A call that's handed the state to change (not a copy: it's moved in and back) and
    /// answers with an `Answer` record: whether it went well, why not, whether anything was
    /// there, the values. (If the part stops, the state is taken back as far as it got.)
    fn answered(&self, function: &str, mut args: Vec<B>) -> Result<B, Error> {
        let taken = self.state.borrow_mut().take();
        let Some(st) = taken else { return Err(Error::Firmware(String::from("NotSupported(\"the interpreter couldn't be made\")"))) };
        args.insert(0, st);
        let (said, changed) = self.changing(function, args);
        *self.state.borrow_mut() = changed.into_iter().next().filter(|st| !matches!(st, B::Nothing));
        said.map_err(|why| {
            self.host.say(format_args!("the firmware's interpreter stopped in `{}`: {}", function, why));
            Error::Firmware(format!("NotSupported({:?})", why))
        })
    }

    /// One of the part's functions that's handed the state to change.
    fn changing(&self, function: &str, args: Vec<B>) -> (Result<B, String>, Vec<B>) {
        let mut through = Through { host: &self.host, problem: String::new() };
        crate::parts::run_changing("acpi", function, args, &mut through)
    }

    /// The state, lent to a call that only looks.
    fn looked(&self, function: &str, mut args: Vec<B>) -> Option<B> {
        let lent = self.state.borrow().clone();
        let st = lent?;
        args.insert(0, st);
        self.call(function, args).ok()
    }

    /// Tell the interpreter an address space has a handler now (the embedded controller's,
    /// once Theos can reach it).
    pub fn connect(&self, space: u8) {
        let taken = self.state.borrow_mut().take();
        if let Some(st) = taken {
            let (_, changed) = self.changing("connect", vec![st, B::Whole(space as i64)]);
            *self.state.borrow_mut() = changed.into_iter().next().filter(|st| !matches!(st, B::Nothing));
        }
    }

    /// Whether there's an object at a path.
    pub fn get(&self, path: &Name) -> Option<()> {
        let key = path.segs.iter().map(|s| text(s)).collect::<Vec<_>>().join(".");
        matches!(self.looked("exists", vec![b_text(&key)]), Some(B::Truth(true))).then_some(())
    }

    /// Where a name written in `scope` is, by the search rules: its path, if it's there.
    pub fn lookup(&self, name: &Name, scope: &Name) -> Option<Name> {
        let key = scope.segs.iter().map(|s| text(s)).collect::<Vec<_>>().join(".");
        match self.looked("lookup_name", vec![b_text(&name.as_string()), b_text(&key)])? {
            B::Text(t) => Some(path_of(&t)),
            _ => None,
        }
    }

    /// Every device, processor, thermal zone and power resource, in order (a parent before
    /// what's inside it).
    pub fn devices(&self) -> Vec<(Name, &'static str)> {
        let Some(B::List(list)) = self.looked("devices_of", Vec::new()) else { return Vec::new() };
        list.0
            .iter()
            .map(|d| {
                let kind = match as_text(&field(d, 1)).as_str() {
                    "processor" => "processor",
                    "thermal zone" => "thermal zone",
                    "power resource" => "power resource",
                    _ => "device",
                };
                (path_of(&as_text(&field(d, 0))), kind)
            })
            .collect()
    }

    /// Load a table's AML (the bytes after its 36-byte header): its definitions go into the
    /// namespace, and its top-level code runs.
    pub fn load_table(&self, aml: &[u8]) -> Result<(), Error> {
        let a = self.answered("load_table", vec![b_bytes(aml.to_vec())])?;
        match field(&a, 0) {
            B::Truth(true) => Ok(()),
            _ => Err(Error::Firmware(as_text(&field(&a, 1)))),
        }
    }

    /// How many tables the firmware's own code has loaded since start.
    #[allow(dead_code)] // (PCs only, in the kernel)
    pub fn loaded(&self) -> u32 {
        // (The `loaded` field of the part's `Interp`.)
        self.state.borrow().as_ref().map_or(0, |st| as_whole(&field(st, 8)) as u32)
    }

    /// Run a method (or read a value) at a path, with these arguments. None if there's
    /// nothing there.
    pub fn eval(&self, path: &Name, args: Vec<Value>) -> Result<Option<Value>, Error> {
        let out = crate::parts::record_of("acpi", "Out").ok_or_else(|| Error::Firmware(String::from("NotSupported(\"the interpreter has no Out\")")))?;
        let mut vals = Vec::new();
        let mut roots = Vec::new();
        for a in &args {
            roots.push(B::Whole(flatten(a, out, &mut vals) as i64));
        }
        let key = path.segs.iter().map(|s| text(s)).collect::<Vec<_>>().join(".");
        let a = self.answered("eval_path", vec![b_text(&key), B::List(Counted::new(Items(vals))), B::List(Counted::new(Items(roots)))])?;
        if !matches!(field(&a, 0), B::Truth(true)) {
            return Err(Error::Firmware(as_text(&field(&a, 1))));
        }
        if !matches!(field(&a, 2), B::Truth(true)) {
            return Ok(None);
        }
        let outs = match field(&a, 3) {
            B::List(l) => l.0.clone(),
            _ => Vec::new(),
        };
        Ok(Some(value_from(&outs, 0, 0)))
    }

    /// Start the namespace as ACPICA does: `\_INI`, `\_SB._INI`, then each device's `_STA`
    /// and, if it's there and working, its `_INI` (and not those of what's inside one that
    /// isn't).
    pub fn initialize(&self) {
        let _ = self.answered("initialize", Vec::new());
    }
}

/// A path's segments joined by "." as a name from the root.
fn path_of(key: &str) -> Name {
    let segs = if key.is_empty() {
        Vec::new()
    } else {
        key.split('.').map(|s| {
            let mut seg = [b'_'; 4];
            for (k, c) in s.bytes().take(4).enumerate() {
                seg[k] = c;
            }
            seg
        }).collect()
    };
    Name { root: true, up: 0, segs }
}

/// A value handed over, flattened into `Out` records (record number `out`): where it is.
fn flatten(v: &Value, out: u32, vals: &mut Vec<B>) -> usize {
    let me = vals.len();
    vals.push(B::Nothing);
    let (kind, n, b, items, words): (i64, i64, Vec<u8>, Vec<B>, String) = match v {
        Value::Integer(i) => (1, *i as i64, Vec::new(), Vec::new(), String::new()),
        Value::String(s) => (2, 0, s.clone(), Vec::new(), String::new()),
        Value::Buffer(s) => (3, 0, s.clone(), Vec::new(), String::new()),
        Value::Package(p) => {
            let items = p.iter().map(|o| B::Whole(flatten(&o.borrow(), out, vals) as i64)).collect();
            (4, 0, Vec::new(), items, String::new())
        }
        Value::Name(nm) => (5, 0, Vec::new(), Vec::new(), nm.as_string()),
        _ => (0, 0, Vec::new(), Vec::new(), String::new()),
    };
    vals[me] = B::Record(out, Counted::new(Items(vec![B::Whole(kind), B::Whole(n), b_bytes(b), B::List(Counted::new(Items(items))), b_text(&words)])));
    me
}
