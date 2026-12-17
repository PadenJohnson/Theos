//! Theos's own reader of the firmware's ACPI code (AML): the small programs a PC's firmware
//! supplies for its devices (how to ask the battery for its charge, whether the lid is shut,
//! how to set the screen's brightness). It loads the firmware's tables into a namespace and
//! runs their methods when asked (`Aml::eval`), reaching the machine through a `Host`.
//!
//! Until December 2026 this was the acpi crate. This was written anew from the ACPI
//! specification (6.5, chapters 5, 19 and 20), following ACPICA where the specification
//! leaves a choice, and checked against the crate's readings on the tables of 90 laptops
//! (`tools/acpitest`). Kernel-free (only `alloc`), so that tool runs it on the computer Theos
//! is made on.

pub mod field;
pub mod name;
pub mod run;
pub mod value;

use alloc::string::String;

pub use name::Name;
pub use run::Aml;
pub use value::{text, Value};

/// What went wrong (shown in the log, so its details are only ever printed).
#[derive(Clone, Debug)]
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
