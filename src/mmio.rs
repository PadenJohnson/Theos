//! Mapping device registers (MMIO) and video memory on a PC: 4 KiB pages added to the page
//! tables Limine set up, uncached (or write-combined, through the PAT).

use core::alloc::Layout;

use alloc::alloc::alloc_zeroed;
use crate::sync::Mutex;

use crate::memory::{hhdm, phys_of};
use crate::x86::{self, page};

/// Device registers are mapped into their own virtual window, uncached.
const MMIO_BASE: u64 = 0xFFFF_C000_0000_0000;
static MMIO_NEXT: Mutex<u64> = Mutex::new(MMIO_BASE);

/// An empty page for a page table: from the heap, and never given back.
fn new_table() -> Option<u64> {
    let p = unsafe { alloc_zeroed(Layout::from_size_align(4096, 4096).ok()?) };
    (!p.is_null()).then(|| phys_of(p))
}

/// How memory at a virtual address is cached, by its page-table entry and the processor's
/// PAT: "WB", "WC", "UC"... (None if it isn't mapped).
pub fn caching_of(virt: u64) -> Option<&'static str> {
    let (e, level) = unsafe { page::lookup(x86::page_tables(), hhdm(), virt) }?;
    // PAT index from PWT (bit 3), PCD (bit 4) and PAT (bit 7 in 4 KiB entries, 12 in big ones).
    let pat_bit = if level > 1 { e >> 12 & 1 } else { e >> 7 & 1 };
    let i = (pat_bit << 2 | (e >> 4 & 1) << 1 | (e >> 3 & 1)) as u32;
    let pat = unsafe { x86::rdmsr(0x277) };
    Some(match (pat >> (i * 8)) & 7 {
        0 => "UC",
        1 => "WC",
        4 => "WT",
        5 => "WP",
        6 => "WB",
        7 => "UC-",
        _ => "?",
    })
}

/// Map a graphics card's video memory (cached, for fast drawing; used for virtual machines'
/// cards, which don't need write-combining). Returns the virtual address.
pub fn map_framebuffer(phys: u64, size: u64) -> u64 {
    map_with(phys, size, page::PRESENT | page::WRITABLE)
}

/// Map video memory write-combined (writes go out in bursts), using the PAT entry the boot
/// loader set up for write-combining (index 5: PWT and the PAT bit); uncached if there isn't
/// one. Returns the virtual address.
pub fn map_wc(phys: u64, size: u64) -> u64 {
    let pat = unsafe { x86::rdmsr(0x277) };
    if (pat >> 40) & 7 != 1 {
        return map_mmio(phys, size);
    }
    map_with(phys, size, page::PRESENT | page::WRITABLE | page::WRITE_THROUGH | page::PAT)
}

/// Map `size` bytes of device registers at physical address `phys`. Returns the virtual address.
pub fn map_mmio(phys: u64, size: u64) -> u64 {
    map_with(phys, size, page::PRESENT | page::WRITABLE | page::NO_CACHE | page::WRITE_THROUGH)
}

/// Map memory of Theos's own a second time, where it can be run and not written (the machine
/// code of a part built on this computer: `own.rs`). Returns the virtual address.
pub fn map_code(phys: u64, size: u64) -> u64 {
    map_with(phys, size, page::PRESENT)
}

fn map_with(phys: u64, size: u64, flags: u64) -> u64 {
    let first = phys & !0xFFF;
    let pages = ((phys + size + 0xFFF) & !0xFFF) / 4096 - first / 4096;
    let mut next = MMIO_NEXT.lock();
    let virt_base = *next;
    *next += (pages + 1) * 4096; // leave a guard page

    let (root, direct) = (x86::page_tables(), hhdm());
    for i in 0..pages {
        let virt = virt_base + i * 4096;
        // (A window of Theos's own, never used before: nothing is there to be in the way.)
        unsafe { page::map(root, direct, virt, first + i * 4096, flags, &mut new_table) }.expect("map_mmio failed");
        x86::forget_page(virt);
    }
    virt_base + (phys - first)
}
