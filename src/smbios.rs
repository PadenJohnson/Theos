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
    let Some((b, said)) = crate::parts::smbios_board(&phys(table, len)) else { return };
    for line in said {
        kprintln!("smbios: {}", line);
    }
    BOARD.call_once(|| b);
}
