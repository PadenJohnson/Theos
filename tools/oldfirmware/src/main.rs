//! A firmware with old computers' faults, for trying Theos's boot loader in a virtual machine.
//!
//! The virtual machine's firmware is a new and careful one, and starts loaders that computers
//! from 2012 don't. This program is started in the loader's place (`EFI/BOOT/BOOTX64.EFI`),
//! puts faults into the firmware's services and then starts the loader, kept beside it as
//! `EFI/BOOT/LOADER.EFI`. Which faults: the words in `faults.txt` on the same volume:
//!
//! - `types`   leaving the firmware never comes back once memory of a type of the loader's own
//!             (0x80000000 and up) has been taken;
//! - `reads`   reading more than 1 MB of a file in one go never comes back;
//! - `high`    memory is given from above 4 GB while there is some there, and what's read from
//!             a file into it doesn't arrive (the drive's controller reaches only 4 GB);
//! - `keys`    the keyboard always has a key waiting, one that says nothing;
//! - `text`    the screen is in the old text mode, though the graphics output names a picture:
//!             it's shown only once a mode has been set;
//! - `slow`    each read of a file takes half a second longer.
//!
//! `tools/oldfirmware/try.sh` runs it.

#![no_std]
#![no_main]

#[path = "../../../loader/src/uefi.rs"]
#[allow(dead_code)]
mod uefi;

use core::ffi::c_void;
use core::ptr::{addr_of, addr_of_mut, null, null_mut};
use uefi::*;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    say("oldfirmware: a mistake of its own\n");
    stuck()
}

fn stuck() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

fn out(port: u16, v: u8) {
    unsafe { core::arch::asm!("out dx, al", in("dx") port, in("al") v) }
}

/// To the virtual machine's serial port, where Theos's own log goes too.
fn say(s: &str) {
    for b in s.bytes() {
        out(0x3f8, b);
    }
}

#[derive(Clone, Copy)]
struct Faults {
    types: bool,
    reads: bool,
    high: bool,
    keys: bool,
    text: bool,
    slow: bool,
}

struct Kept {
    st: *mut SystemTable,
    faults: Faults,
    /// Memory of a loader's own type has been taken.
    own_type: bool,
    allocate_pages: extern "efiapi" fn(u32, u32, usize, *mut u64) -> Status,
    exit_boot_services: extern "efiapi" fn(Handle, usize) -> Status,
    handle_protocol: extern "efiapi" fn(Handle, *const Guid, *mut *mut c_void) -> Status,
    open_volume: Option<extern "efiapi" fn(*mut SimpleFileSystem, *mut *mut File) -> Status>,
    open: Option<extern "efiapi" fn(*mut File, *mut *mut File, *const u16, u64, u64) -> Status>,
    read: Option<extern "efiapi" fn(*mut File, *mut usize, *mut c_void) -> Status>,
}

static mut KEPT: Option<Kept> = None;

fn kept() -> &'static mut Kept {
    unsafe { (*addr_of_mut!(KEPT)).as_mut().unwrap() }
}

const FOUR_GB: u64 = 1 << 32;

/// Room for the memory map while memory above 4 GB is looked for.
static mut MAP: [u64; 8192] = [0; 8192];

extern "efiapi" fn allocate_pages(how: u32, ty: u32, pages: usize, at: *mut u64) -> Status {
    let k = kept();
    if ty >= 0x8000_0000 {
        k.own_type = true;
    }
    if k.faults.high && how == 0 {
        // Anywhere: above 4 GB while there's room there.
        let (mut size, mut key, mut desc, mut ver) = (core::mem::size_of::<[u64; 8192]>(), 0usize, 0usize, 0u32);
        let map = addr_of_mut!(MAP) as *mut MemoryDescriptor;
        let bs = unsafe { &*(*k.st).boot_services };
        if (bs.get_memory_map)(&mut size, map, &mut key, &mut desc, &mut ver) == SUCCESS {
            for i in 0..size / desc {
                let d = unsafe { &*((map as u64 + (i * desc) as u64) as *const MemoryDescriptor) };
                if d.ty == CONVENTIONAL && d.physical_start >= FOUR_GB && d.number_of_pages >= pages as u64 {
                    let mut place = d.physical_start;
                    // (2: at this address.)
                    if (k.allocate_pages)(2, ty, pages, &mut place) == SUCCESS {
                        unsafe { *at = place };
                        return SUCCESS;
                    }
                }
            }
        }
    }
    (k.allocate_pages)(how, ty, pages, at)
}

extern "efiapi" fn exit_boot_services(image: Handle, key: usize) -> Status {
    let k = kept();
    if k.faults.types && k.own_type {
        say("oldfirmware: leaving the firmware with memory of a type of the loader's own: it never comes back\n");
        stuck();
    }
    (k.exit_boot_services)(image, key)
}

extern "efiapi" fn read(f: *mut File, len: *mut usize, to: *mut c_void) -> Status {
    let k = kept();
    let asked = unsafe { *len };
    if k.faults.reads && asked > 1 << 20 {
        say("oldfirmware: more than 1 MB asked of a file in one go: it never comes back\n");
        stuck();
    }
    if k.faults.slow {
        let bs = unsafe { &*(*k.st).boot_services };
        (bs.stall)(500_000);
    }
    if k.faults.high && to as u64 >= FOUR_GB {
        say("oldfirmware: a read into memory above 4 GB: nothing arrives\n");
        return SUCCESS;
    }
    (k.read.unwrap())(f, len, to)
}

extern "efiapi" fn open(dir: *mut File, f: *mut *mut File, name: *const u16, mode: u64, attributes: u64) -> Status {
    let k = kept();
    let st = (k.open.unwrap())(dir, f, name, mode, attributes);
    if st == SUCCESS {
        unsafe {
            let file = &mut **f;
            if file.read as usize != read as *const () as usize {
                k.read = Some(file.read);
                file.read = read;
            }
        }
    }
    st
}

extern "efiapi" fn open_volume(fs: *mut SimpleFileSystem, root: *mut *mut File) -> Status {
    let k = kept();
    let st = (k.open_volume.unwrap())(fs, root);
    if st == SUCCESS {
        unsafe {
            let r = &mut **root;
            if r.open as usize != open as *const () as usize {
                k.open = Some(r.open);
                r.open = open;
            }
        }
    }
    st
}

extern "efiapi" fn handle_protocol(h: Handle, guid: *const Guid, p: *mut *mut c_void) -> Status {
    let k = kept();
    let st = (k.handle_protocol)(h, guid, p);
    if st == SUCCESS && unsafe { *guid } == SIMPLE_FILE_SYSTEM && (k.faults.reads || k.faults.high || k.faults.slow) {
        unsafe {
            let fs = &mut *(*p as *mut SimpleFileSystem);
            if fs.open_volume as usize != open_volume as *const () as usize {
                k.open_volume = Some(fs.open_volume);
                fs.open_volume = open_volume;
            }
        }
    }
    st
}

extern "efiapi" fn read_key_stroke(_: *mut TextInput, key: *mut Key) -> Status {
    unsafe { *key = Key::default() };
    SUCCESS
}

fn has(text: &[u8], word: &[u8]) -> bool {
    text.split(|b| b.is_ascii_whitespace()).any(|w| w == word)
}

const LOADER: &str = "\\EFI\\BOOT\\LOADER.EFI";

#[no_mangle]
pub extern "efiapi" fn efi_main(image: Handle, st: *mut SystemTable) -> Status {
    let e = Efi { image, st };
    let Some(li) = e.protocol::<LoadedImage>(image, &LOADED_IMAGE) else { return 1 };
    let device = unsafe { (*li).device_handle };
    let (Some(fs), Some(dp)) = (e.protocol::<SimpleFileSystem>(device, &SIMPLE_FILE_SYSTEM), e.protocol::<DevicePath>(device, &DEVICE_PATH)) else { return 1 };
    // The faults asked for.
    let mut words = [0u8; 256];
    let mut len = words.len();
    let (mut root, mut f): (*mut File, *mut File) = (null_mut(), null_mut());
    let name: [u16; 11] = ['f', 'a', 'u', 'l', 't', 's', '.', 't', 'x', 't', '\0'].map(|c| c as u16);
    unsafe {
        if ((*fs).open_volume)(fs, &mut root) != SUCCESS || ((*root).open)(root, &mut f, name.as_ptr(), 1, 0) != SUCCESS || ((*f).read)(f, &mut len, words.as_mut_ptr() as *mut c_void) != SUCCESS {
            say("oldfirmware: no faults.txt\n");
            return 1;
        }
        ((*f).close)(f);
        ((*root).close)(root);
    }
    let words = &words[..len];
    let faults = Faults { types: has(words, b"types"), reads: has(words, b"reads"), high: has(words, b"high"), keys: has(words, b"keys"), text: has(words, b"text"), slow: has(words, b"slow") };
    say("oldfirmware: with the faults: ");
    say(core::str::from_utf8(words).unwrap_or("?"));

    // The loader, found by its path on this volume.
    let mut path = [0u8; 1024];
    let mut n = 0;
    unsafe {
        let mut p = dp as *const u8;
        while *p != 0x7f {
            let l = u16::from_le_bytes([*p.add(2), *p.add(3)]) as usize;
            core::ptr::copy_nonoverlapping(p, path.as_mut_ptr().add(n), l);
            n += l;
            p = p.add(l);
        }
    }
    let node = 4 + (LOADER.len() + 1) * 2;
    path[n..n + 4].copy_from_slice(&[4, 4, node as u8, 0]);
    for (i, c) in LOADER.bytes().enumerate() {
        path[n + 4 + i * 2] = c;
    }
    n += node;
    path[n..n + 4].copy_from_slice(&[0x7f, 0xff, 4, 0]);
    let bs = unsafe { &mut *(*st).boot_services };
    let load: extern "efiapi" fn(bool, Handle, *const u8, *const c_void, usize, *mut Handle) -> Status = unsafe { core::mem::transmute(bs.load_image) };
    let start: extern "efiapi" fn(Handle, *mut usize, *mut *mut u16) -> Status = unsafe { core::mem::transmute(bs.start_image) };
    let mut loader: Handle = null_mut();
    if load(false, image, path.as_ptr(), null(), 0, &mut loader) != SUCCESS {
        say("oldfirmware: LOADER.EFI can't be loaded\n");
        return 1;
    }

    // From here on the firmware's services have the faults.
    unsafe {
        *addr_of_mut!(KEPT) = Some(Kept { st, faults, own_type: false, allocate_pages: bs.allocate_pages, exit_boot_services: bs.exit_boot_services, handle_protocol: bs.handle_protocol, open_volume: None, open: None, read: None });
        debug_assert!((*addr_of!(KEPT)).is_some());
        bs.allocate_pages = allocate_pages;
        bs.exit_boot_services = exit_boot_services;
        bs.handle_protocol = handle_protocol;
        if faults.keys {
            (*(*st).con_in).read_key_stroke = read_key_stroke;
        }
        if faults.text {
            // (The virtual machine's card, out of its graphics mode: its register 4 off.)
            core::arch::asm!("out dx, ax", in("dx") 0x1ceu16, in("ax") 4u16);
            core::arch::asm!("out dx, ax", in("dx") 0x1cfu16, in("ax") 0u16);
        }
    }
    let r = start(loader, null_mut(), null_mut());
    say("oldfirmware: the loader came back\n");
    r
}
