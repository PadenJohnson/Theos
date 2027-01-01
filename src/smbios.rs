//! SMBIOS: what the firmware says the computer is made of (DMTF DSP0134). Read once at
//! start: the BIOS (type 0), the system and motherboard (types 1 and 2), the processor
//! socket (type 4) and each memory slot (type 17). Serial numbers are left alone. Finding
//! the tables in memory is done here; where the entry point says they are, and what they
//! say, is read by the kernel's part in Bravo `parts/smbios.bravo`.

use alloc::string::String;
use alloc::vec::Vec;
use crate::sync::Once;

/// One memory slot. (Its bank, the board's version and the processor's top speed are read
/// too, for the log, but nothing else uses them.)
#[derive(Clone, Debug, Default)]
pub struct Dimm {
    /// Where it is ("DIMM_A2").
    pub slot: String,
    /// Size in MiB (0: empty slot).
    pub mib: u64,
    /// "DDR4" and so on ("": another kind, or not said).
    pub kind: String,
    /// Rated and running speeds (MT/s; 0: not given).
    pub speed: u32,
    pub configured: u32,
    pub maker: String,
    pub part: String,
}

#[derive(Clone, Debug, Default)]
pub struct Board {
    pub bios_vendor: String,
    pub bios_version: String,
    pub bios_date: String,
    pub system_maker: String,
    pub system_product: String,
    pub board_maker: String,
    pub board_product: String,
    pub socket: String,
    pub dimms: Vec<Dimm>,
}

static BOARD: Once<Board> = Once::new();

/// What the firmware said (None if it had no SMBIOS tables).
pub fn get() -> Option<&'static Board> {
    BOARD.get()
}

fn phys(addr: u64, len: usize) -> Vec<u8> {
    let v = crate::memory::map_mmio(addr, len as u64);
    (0..len).map(|i| unsafe { core::ptr::read_volatile((v + i as u64) as *const u8) }).collect()
}

/// Which computer this is, as far as the firmware says: a number made of its own number
/// (the UUID of SMBIOS's first table about the system) and its names. The same at every
/// start; 1 where there are no such tables.
pub fn id() -> u64 {
    match ID.load(core::sync::atomic::Ordering::SeqCst) {
        0 => 1,
        n => n,
    }
}

static ID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// The system's own number in the tables: 16 bytes from the 9th of the structure of type 1.
fn uuid(tables: &[u8]) -> Option<&[u8]> {
    let mut at = 0;
    while at + 4 <= tables.len() {
        let (kind, len) = (tables[at], tables[at + 1] as usize);
        if kind == 1 && len >= 24 {
            return tables.get(at + 8..at + 24);
        }
        if kind == 127 || len < 4 {
            return None;
        }
        // (Its texts follow, each ended by a nought, and another nought after the last.)
        let texts = tables.get(at + len..)?;
        at += len + texts.windows(2).position(|w| w == [0, 0])? + 2;
    }
    None
}

/// Read the tables from the entry point at physical address `entry`.
pub fn init(entry: u64) {
    let head = phys(entry, 32);
    let Some((kind, table, len, usable)) = crate::parts::smbios_tables(&head) else { return };
    if kind == 0 {
        kprintln!("smbios: no entry point at {:#x}", entry);
        return;
    }
    if !usable {
        kprintln!("smbios: table at {:#x}, {} bytes: not used", table, len);
        return;
    }
    let tables = phys(table, len);
    let Some((b, said)) = crate::parts::smbios_board(&tables) else { return };
    let mut who = alloc::format!("{}|{}|{}|{}", b.system_maker, b.system_product, b.board_maker, b.board_product).into_bytes();
    who.extend_from_slice(uuid(&tables).unwrap_or(&[]));
    ID.store(crate::own::sum(&who), core::sync::atomic::Ordering::SeqCst);
    for line in said {
        kprintln!("smbios: {}", line);
    }
    BOARD.call_once(|| b);
}
