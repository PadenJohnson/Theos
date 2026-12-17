//! What the firmware's code works with: numbers, strings, buffers, packages, and the
//! namespace's objects (devices, methods, regions, fields, mutexes), and how AML converts one
//! kind into another.

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

use super::name::{Name, Path};
use super::Error;

/// An object: shared, because a name, a package's element, a local and a reference can all
/// be the same one.
pub type Obj = Rc<RefCell<Value>>;

pub fn obj(v: Value) -> Obj {
    Rc::new(RefCell::new(v))
}

#[derive(Clone)]
pub enum Value {
    Uninit,
    Integer(u64),
    /// AML strings are bytes (an embedded controller's empty name is 0xFF ones).
    String(Vec<u8>),
    Buffer(Vec<u8>),
    Package(Vec<Obj>),
    Method(Rc<Method>),
    /// One of the interpreter's own (`\_OSI`).
    Native(u8),
    Device,
    Scope,
    Processor,
    PowerResource,
    ThermalZone,
    Mutex,
    Event(Rc<Cell<u32>>),
    Region(Rc<Region>),
    Field(Rc<Field>),
    BufferField { buf: Obj, bit: usize, bits: usize },
    Ref(Ref),
    Debug,
    /// A name in a package that wasn't there when the package was made.
    Name(Name),
}

/// What RefOf and Index make.
#[derive(Clone)]
pub enum Ref {
    /// A named object or a package's element: stores into it follow its type (a named one)
    /// or replace it (an element).
    Named(Obj),
    Elem(Obj),
    /// A byte of a buffer or a string.
    Byte(Obj, usize),
}

pub struct Method {
    pub args: u8,
    pub code: Rc<[u8]>,
    pub start: usize,
    pub end: usize,
    /// The method's own place: its body's scope.
    pub path: Path,
}

pub struct Region {
    pub space: u8,
    pub base: u64,
    pub len: u64,
    /// Where it was declared: its device, for PCI configuration space.
    pub scope: Path,
    /// (segment, bus, device, function) once worked out.
    pub pci: Cell<Option<(u16, u8, u8, u8)>>,
}

pub enum Holder {
    Region(Obj),
    Index { index: Obj, data: Obj },
    Bank { region: Obj, bank: Obj, value: u64 },
}

pub struct Field {
    pub holder: Holder,
    pub bit: usize,
    pub bits: usize,
    /// Bytes an access takes (1, 2, 4, 8).
    pub width: usize,
    /// 0 preserve, 1 write as ones, 2 write as zeros.
    pub update: u8,
}

/// ObjectType's numbers.
pub fn type_number(v: &Value) -> u64 {
    match v {
        Value::Uninit | Value::Name(_) => 0,
        Value::Integer(_) => 1,
        Value::String(_) => 2,
        Value::Buffer(_) => 3,
        Value::Package(_) => 4,
        Value::Field(_) => 5,
        Value::Device => 6,
        Value::Event(_) => 7,
        Value::Method(_) | Value::Native(_) => 8,
        Value::Mutex => 9,
        Value::Region(_) => 10,
        Value::PowerResource => 11,
        Value::Processor => 12,
        Value::ThermalZone => 13,
        Value::BufferField { .. } => 14,
        Value::Debug => 16,
        Value::Ref(_) => 20,
        Value::Scope => 0,
    }
}

pub fn kind(v: &Value) -> &'static str {
    match v {
        Value::Uninit => "nothing",
        Value::Integer(_) => "an integer",
        Value::String(_) => "a string",
        Value::Buffer(_) => "a buffer",
        Value::Package(_) => "a package",
        Value::Method(_) | Value::Native(_) => "a method",
        Value::Device => "a device",
        Value::Scope => "a scope",
        Value::Processor => "a processor",
        Value::PowerResource => "a power resource",
        Value::ThermalZone => "a thermal zone",
        Value::Mutex => "a mutex",
        Value::Event(_) => "an event",
        Value::Region(_) => "an operation region",
        Value::Field(_) => "a field",
        Value::BufferField { .. } => "a buffer field",
        Value::Ref(_) => "a reference",
        Value::Debug => "the debug object",
        Value::Name(_) => "a name",
    }
}

/// A copy that shares nothing: a package's elements copied too.
pub fn deep(v: &Value) -> Value {
    match v {
        Value::Package(p) => Value::Package(p.iter().map(|e| obj(deep(&e.borrow()))).collect()),
        other => other.clone(),
    }
}

/// An integer cut to the table's size (32 bits for revision 1 tables).
pub fn cut(v: u64, wide: bool) -> u64 {
    if wide {
        v
    } else {
        v & 0xFFFF_FFFF
    }
}

/// Hex digits as an integer, as AML's implicit conversion reads a string (an optional 0x,
/// then hex until the first other character).
fn hex_of(s: &[u8]) -> u64 {
    let t = s.strip_prefix(b"0x").or_else(|| s.strip_prefix(b"0X")).unwrap_or(s);
    let mut v = 0u64;
    for &c in t {
        let d = match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => break,
        };
        v = v.wrapping_shl(4) | d as u64;
    }
    v
}

/// An integer from a value, as AML converts implicitly (ACPI 19.3.5.7).
pub fn to_int(v: &Value, wide: bool) -> Result<u64, Error> {
    Ok(match v {
        Value::Integer(i) => *i,
        Value::Buffer(b) => {
            let n = if wide { 8 } else { 4 };
            b.iter().take(n).rev().fold(0u64, |a, &x| a << 8 | x as u64)
        }
        Value::String(s) => cut(hex_of(s), wide),
        _ => return Err(Error::Type("an integer", kind(v))),
    })
}

/// A buffer from a value.
pub fn to_buf(v: &Value, wide: bool) -> Result<Vec<u8>, Error> {
    Ok(match v {
        Value::Integer(i) => i.to_le_bytes()[..if wide { 8 } else { 4 }].to_vec(),
        Value::Buffer(b) => b.clone(),
        Value::String(s) => {
            let mut b = s.clone();
            if !b.is_empty() {
                b.push(0);
            }
            b
        }
        _ => return Err(Error::Type("a buffer", kind(v))),
    })
}

/// A string from a value: an integer in hex, a buffer's bytes in hex with spaces.
pub fn to_str(v: &Value, wide: bool) -> Result<Vec<u8>, Error> {
    Ok(match v {
        Value::Integer(i) => {
            if wide {
                format!("{:016X}", i).into_bytes()
            } else {
                format!("{:08X}", i).into_bytes()
            }
        }
        Value::String(s) => s.clone(),
        Value::Buffer(b) => {
            let mut s = String::new();
            for (k, x) in b.iter().enumerate() {
                if k > 0 {
                    s.push(' ');
                }
                s.push_str(&format!("{:02X}", x));
            }
            s.into_bytes()
        }
        _ => return Err(Error::Type("a string", kind(v))),
    })
}

/// Text from AML bytes, for the rest of Theos.
pub fn text(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}
