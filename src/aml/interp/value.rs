//! What the firmware's code gives back, as the rest of Theos reads it: numbers, strings,
//! buffers, packages and names (and, for anything else, what kind of thing it is).

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use super::name::Name;

/// A package's element.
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
    /// A name in a package: where a device, method or power resource is, or one that wasn't
    /// there when the package was made.
    Name(Name),
    /// Something else (a device, a method, an operation region...): what kind, in words.
    Other(#[allow(dead_code)] String),
}

/// Text from AML bytes, for the rest of Theos.
pub fn text(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}
