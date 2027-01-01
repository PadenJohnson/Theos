//! Theos's boot loader: a UEFI program that loads the Theos kernel and starts it, in place
//! of Limine. It speaks the boot protocol the kernel already knows (Limine's, base revision
//! 3), so the kernel starts the same whichever loader brought it.
//!
//! What it does, in order: read the settings (`boot/theos.conf`, or `boot/limine.conf` on an
//! older stick), the kernel and the files to load with it from the volume it was started
//! from; choose the screen mode; place the kernel's parts where its addresses say, in memory
//! of their own; answer the kernel's requests (framebuffer, memory map, ACPI and SMBIOS
//! tables, the command line, its own file and the disk it came from, the date); build page
//! tables; leave the firmware's boot services; and jump.
//!
//! Licensed under the MIT licence (`LICENSE` beside this folder), unlike the rest of Theos,
//! so that a signed copy of it could be offered to Microsoft one day.

#![no_std]
#![no_main]

extern crate alloc;

mod bootentry;
mod conf;
mod ed25519;
mod elf;
mod ownkey;
mod proto;
mod sha512;
mod signed;
mod starts;
mod trail;
#[allow(dead_code)]
mod uefi;
#[cfg(target_arch = "x86_64")]
mod x86;
#[cfg(target_arch = "x86_64")]
use x86 as arch;
#[cfg(target_arch = "aarch64")]
mod arm;
#[cfg(target_arch = "aarch64")]
use arm as arch;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;

use arch::Kind;
use proto::*;
use uefi::*;

static mut EFI: Option<Efi> = None;

fn efi() -> &'static Efi {
    unsafe { (*core::ptr::addr_of!(EFI)).as_ref().unwrap() }
}

// ---- memory from the firmware (until the loader leaves it) ----------------------------------

struct Pool;

unsafe impl core::alloc::GlobalAlloc for Pool {
    unsafe fn alloc(&self, l: core::alloc::Layout) -> *mut u8 {
        // (UEFI's pool is 8-aligned; more is asked for rarely, and then a little extra.)
        let extra = if l.align() > 8 { l.align() } else { 0 };
        let mut p: *mut u8 = core::ptr::null_mut();
        if (efi().bs().allocate_pool)(LOADER_DATA, l.size() + extra, &mut p) != SUCCESS {
            return core::ptr::null_mut();
        }
        if extra > 0 {
            p = ((p as usize + l.align() - 1) & !(l.align() - 1)) as *mut u8;
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: core::alloc::Layout) {
        if l.align() <= 8 {
            (efi().bs().free_pool)(p);
        }
    }
}

#[global_allocator]
static POOL: Pool = Pool;

/// The firmware has been left: nothing of it may be called any more.
static LEFT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    // (Before the firmware is left, say why; after, there are only the squares.)
    if LEFT.load(core::sync::atomic::Ordering::Relaxed) {
        trail::squares(trail::LEFT_FIRMWARE, true);
        loop {
            core::hint::spin_loop();
        }
    }
    unsafe {
        if let Some(e) = (*core::ptr::addr_of!(EFI)).as_ref() {
            e.print(&format!("\nTheos couldn't start: {}\n", info.message()));
        }
    }
    loop {
        core::hint::spin_loop();
    }
}

/// Say why Theos can't start, clearly (white on red, on a cleared screen), for half a minute,
/// then hand the computer back to the firmware, which goes on to its next way of starting
/// (rather than leaving a screen that looks dead).
fn fail(what: &str) -> ! {
    let e = efi();
    let out = unsafe { (*e.st).con_out };
    if !out.is_null() {
        unsafe {
            ((*out).set_attribute)(out, 0x4f);
            ((*out).clear_screen)(out);
        }
    }
    e.print(&format!("\n  Theos couldn't start: {}\n\n  The computer goes on in 30 seconds.\n", what));
    (e.bs().stall)(30_000_000);
    if !out.is_null() {
        unsafe {
            ((*out).set_attribute)(out, 0x07);
            ((*out).clear_screen)(out);
        }
    }
    // EFI_LOAD_ERROR: the top bit (an error) and 1, at the width of the firmware's words.
    (e.bs().exit)(e.image, (1 << (usize::BITS - 1)) | 1, 0, core::ptr::null());
    loop {
        (e.bs().stall)(1_000_000);
    }
}

// ---- the kernel's signature -------------------------------------------------------------

/// The public key this loader trusts: after the mark, written in by `mkimg sign-loader`
/// (zeros until then).
#[used]
static TRUSTED: [u8; 64] = {
    let mut k = [0u8; 64];
    let mut i = 0;
    while i < 32 {
        k[i] = signed::KEY_MARK[i];
        i += 1;
    }
    k
};

/// The key this loader carries (zeros: none).
fn trusted_key() -> [u8; 32] {
    // (Read as memory: the compiler would otherwise take the zeros above as the key.)
    let mut key = [0u8; 32];
    for (i, k) in key.iter_mut().enumerate() {
        *k = unsafe { core::ptr::read_volatile(&TRUSTED[32 + i]) };
    }
    key
}

/// With Secure Boot on: why this kernel may not be started (None: it may).
fn signature_fault(kernel: &[u8]) -> Option<&'static str> {
    let key = trusted_key();
    Some(match signed::split(kernel) {
        _ if key == [0; 32] => "this boot loader has no key to check Theos with",
        (_, None) => "this Theos kernel isn't signed",
        (_, Some(s)) if s.key != key => "this Theos kernel was signed by someone else than the maker of this boot loader",
        (data, Some(s)) if !ed25519::verify(&key, &[data], &s.sig) => "this Theos kernel's signature doesn't match it (the file was changed or damaged)",
        _ => return None,
    })
}

/// Whether a kernel's bytes are other than the ones this loader's key signed: what a copy
/// gone wrong looks like. (Asked of a new kernel nobody has seen start yet, Secure Boot or
/// not; a kernel that isn't signed, or is signed by someone else, isn't damaged by that.)
fn damaged(kernel: &[u8]) -> bool {
    let key = trusted_key();
    matches!(signed::split(kernel), (data, Some(s)) if key != [0; 32] && s.key == key && !ed25519::verify(&key, &[data], &s.sig))
}

fn fail_secure(why: &str) -> ! {
    fail(&format!(
        "Secure Boot is on, and {}.\n\nPut the stick's boot folder back as it came (or use a new Theos stick), or turn\nSecure Boot off in the computer's setup.",
        why
    ))
}

/// The file this loader was started from, as the firmware (or shim) named it: the file
/// names in its device path, put together. Empty if it names none.
fn own_path(li: *mut LoadedImage) -> String {
    let mut out = String::new();
    let mut p = unsafe { (*li).file_path } as *const u8;
    while !p.is_null() {
        // (A node: its type, its kind, its length; 0x7f ends the path. Type 4, kind 4: a
        // file's name, in UTF-16.)
        let (ty, kind, len) = unsafe { (*p, *p.add(1), u16::from_le_bytes([*p.add(2), *p.add(3)]) as usize) };
        if ty == 0x7f || len < 4 {
            break;
        }
        if ty == 4 && kind == 4 {
            let name: String = (0..(len - 4) / 2).map(|i| unsafe { u16::from_le_bytes([*p.add(4 + 2 * i), *p.add(5 + 2 * i)]) }).take_while(|&c| c != 0).map(|c| char::from_u32(c as u32).unwrap_or('?')).map(|c| if c == '\\' { '/' } else { c }).collect();
            if !out.ends_with('/') && !name.starts_with('/') {
                out.push('/');
            }
            out.push_str(&name);
        }
        p = unsafe { p.add(len) };
    }
    out
}

/// With Secure Boot on and shim before this loader: shim is shown this loader's own file,
/// which it checks as it checked it to start it. That is all shim asks of a loader it
/// approved by a key (Theos's own, enrolled once on a PC, whatever loader of Theos's comes
/// after): that it takes part in the checking; a loader that doesn't is stopped as it takes
/// the computer. The kernel is checked by this loader itself (`signature_fault`), since shim
/// can only check Windows-style programs. A loader approved by its fingerprint needn't ask,
/// and loses nothing by it.
fn tell_shim(root: *mut uefi::File, li: *mut LoadedImage) {
    let Some(shim) = efi().locate::<uefi::ShimLock>(&uefi::SHIM_LOCK) else {
        trail::note("no shim before this boot loader");
        return;
    };
    let named = own_path(li);
    let Some((at, len)) = [named.as_str(), "/EFI/BOOT/grubx64.efi"].iter().filter(|p| !p.is_empty()).find_map(|p| read_file(root, p)) else {
        trail::note("shim: this boot loader's own file couldn't be read to show it");
        return;
    };
    let status = unsafe { ((*shim).verify)(at as *const c_void, len as u32) };
    (efi().bs().free_pages)(at, ((len + 4095) / 4096).max(1) as usize);
    trail::note(&format!("shim was shown this boot loader's own file ({}, {} bytes): {}", if named.is_empty() { "EFI/BOOT/grubx64.efi" } else { named.as_str() }, len, if status == SUCCESS { String::from("accepted") } else { format!("not accepted ({:#x})", status) }));
}

// ---- files ------------------------------------------------------------------------------

fn utf16(path: &str) -> Vec<u16> {
    path.chars().map(|c| if c == '/' { '\\' as u16 } else { c as u16 }).chain(core::iter::once(0)).collect()
}

/// A file is read this much at a time: some firmwares never come back from reading a long one
/// in one go (Linux's own start by UEFI reads 1 MB at a time for that reason).
const PIECE: u64 = 1 << 20;

/// A file from the boot volume: (address, size). A long one says how far it's got.
fn read_file(root: *mut uefi::File, path: &str) -> Option<(u64, u64)> {
    let name = utf16(path.trim_start_matches('/'));
    let mut f: *mut uefi::File = core::ptr::null_mut();
    unsafe {
        if ((*root).open)(root, &mut f, name.as_ptr(), 1, 0) != SUCCESS {
            return None;
        }
        let mut info = [0u64; 64];
        let mut size = core::mem::size_of_val(&info);
        if ((*f).get_info)(f, &FILE_INFO, &mut size, info.as_mut_ptr() as *mut c_void) != SUCCESS {
            ((*f).close)(f);
            return None;
        }
        let len = info[1];
        let Some(at) = efi().pages(((len + 4095) / 4096).max(1) as usize, LOADER_DATA) else {
            ((*f).close)(f);
            return None;
        };
        let mut done = 0;
        while done < len {
            if len > 8 * PIECE && done % (4 * PIECE) == 0 {
                trail::say(&format!("reading it, {} of {} MB", done >> 20, len >> 20));
            }
            let mut got = (len - done).min(PIECE) as usize;
            if ((*f).read)(f, &mut got, (at + done) as *mut c_void) != SUCCESS || got == 0 {
                break;
            }
            done += got as u64;
        }
        ((*f).close)(f);
        if done != len {
            (efi().bs().free_pages)(at, ((len + 4095) / 4096).max(1) as usize);
            return None;
        }
        Some((at, len))
    }
}

/// A file beside `path` (in its folder).
fn beside(path: &str, name: &str) -> String {
    match path.rfind('/') {
        Some(i) => format!("{}/{}", &path[..i], name),
        None => String::from(name),
    }
}

fn exists(root: *mut uefi::File, path: &str) -> bool {
    let name = utf16(path.trim_start_matches('/'));
    let mut f: *mut uefi::File = core::ptr::null_mut();
    unsafe {
        if ((*root).open)(root, &mut f, name.as_ptr(), 1, 0) != SUCCESS {
            return false;
        }
        ((*f).close)(f);
    }
    true
}

/// The first bytes of a small file (what `starts.txt` says is in its first six).
fn first_bytes(root: *mut uefi::File, path: &str) -> Option<[u8; 16]> {
    let name = utf16(path.trim_start_matches('/'));
    let mut f: *mut uefi::File = core::ptr::null_mut();
    let mut b = [0u8; 16];
    unsafe {
        if ((*root).open)(root, &mut f, name.as_ptr(), 1, 0) != SUCCESS {
            return None;
        }
        let mut got = b.len();
        let ok = ((*f).read)(f, &mut got, b.as_mut_ptr() as *mut c_void) == SUCCESS;
        ((*f).close)(f);
        ok.then_some(b)
    }
}

/// The count in `starts.txt`: one digit written over the one that's there, the file no
/// longer or shorter for it. If the volume can't be written to, nothing is counted, and the
/// kernel is started as it would have been without all this.
fn write_count(root: *mut uefi::File, path: &str, n: u8) -> bool {
    let name = utf16(path.trim_start_matches('/'));
    let mut f: *mut uefi::File = core::ptr::null_mut();
    unsafe {
        // (Opened to read and to write: 1 | 2.)
        if ((*root).open)(root, &mut f, name.as_ptr(), 3, 0) != SUCCESS {
            return false;
        }
        let digit = [b'0' + n.min(9)];
        let mut len = 1usize;
        let ok = ((*f).set_position)(f, starts::COUNT_AT) == SUCCESS && ((*f).write)(f, &mut len, digit.as_ptr() as *const c_void) == SUCCESS && len == 1;
        let ok = ((*f).flush)(f) == SUCCESS && ok;
        ((*f).close)(f);
        ok
    }
}

/// A key that's waiting, if any (never waits). One that says nothing isn't a key: some
/// firmwares answer with those for as long as they're asked.
fn key() -> Option<Key> {
    let inp = unsafe { (*efi().st).con_in };
    if inp.is_null() {
        return None;
    }
    let mut k = Key::default();
    (unsafe { ((*inp).read_key_stroke)(inp, &mut k) } == SUCCESS && (k.scan, k.unicode) != (0, 0)).then_some(k)
}

/// Whether the person asked to choose what's started: the Down arrow, Space or B pressed
/// while Theos starts (the keys that are waiting are taken, up to more than anyone's pressed:
/// a firmware may never run out of them). Enter isn't one of them: it's
/// what the firmware's own list of drives was left with.
fn asked_to_choose() -> bool {
    let mut asked = false;
    for k in (0..64).map_while(|_| key()) {
        asked |= k.scan == 2 || matches!(k.unicode, 0x20 | 0x42 | 0x62);
    }
    asked
}

/// The newest version or the one before, chosen by the person: true for the one before.
/// Up and Down (or 1 and 2) move, Enter (or Space) starts; after 20 seconds, the newest.
fn choose_by_hand() -> bool {
    let e = efi();
    let out = unsafe { (*e.st).con_out };
    let mut last = false;
    let mut left = 400;
    loop {
        if !out.is_null() {
            unsafe {
                ((*out).set_attribute)(out, 0x07);
                ((*out).clear_screen)(out);
            }
        }
        e.print(&format!(
            "\n  Theos\n\n  {} 1  Start Theos (the newest version here)\n  {} 2  Start the version before\n\n  Up and Down choose, Enter starts.{}\n",
            if last { " " } else { ">" },
            if last { ">" } else { " " },
            if left == i32::MAX { "" } else { " The newest starts by itself in 20 seconds." }
        ));
        loop {
            match key() {
                Some(k) if k.scan == 1 || k.unicode == 0x31 => {
                    last = false;
                    break;
                }
                Some(k) if k.scan == 2 || k.unicode == 0x32 => {
                    last = true;
                    break;
                }
                Some(k) if k.unicode == 0x0d || k.unicode == 0x20 => return last,
                Some(_) => {}
                None => {
                    (e.bs().stall)(50_000);
                    left -= 1;
                    if left == 0 {
                        return false;
                    }
                }
            }
        }
        // (A choice made: no hurry any more.)
        left = i32::MAX;
    }
}

/// The boot disk's GPT ID and the partition the loader came from (its number, its GPT ID or
/// the MBR disk signature), found from the volume's device path.
fn boot_disk(device: Handle) -> (Uuid, Uuid, u32, u32) {
    let (mut disk, mut part, mut idx, mut mbr) = (Uuid::default(), Uuid::default(), 0u32, 0u32);
    let Some(dp) = efi().protocol::<DevicePath>(device, &DEVICE_PATH) else { return (disk, part, idx, mbr) };
    // Our path's nodes up to the partition (HardDrive node: type 4, subtype 1).
    let mut nodes = Vec::new();
    let mut p = dp as *const u8;
    unsafe {
        loop {
            let (ty, sub, len) = (*p, *p.add(1), u16::from_le_bytes([*p.add(2), *p.add(3)]) as usize);
            if ty == 0x7f || len < 4 {
                break;
            }
            if ty == 4 && sub == 1 && len >= 42 {
                idx = u32::from_le_bytes(core::slice::from_raw_parts(p.add(4), 4).try_into().unwrap());
                let sig = core::slice::from_raw_parts(p.add(24), 16);
                match (*p.add(40), *p.add(41)) {
                    (2, 2) => part.0.copy_from_slice(sig),
                    (1, 1) => mbr = u32::from_le_bytes(sig[0..4].try_into().unwrap()),
                    _ => {}
                }
                break;
            }
            nodes.extend_from_slice(core::slice::from_raw_parts(p, len));
            p = p.add(len);
        }
    }
    // The whole disk: the BlockIO device whose path is ours up to the partition. Its GPT
    // header (block 1) has the disk's ID at byte 56.
    let mut count = 0usize;
    let mut handles: *mut Handle = core::ptr::null_mut();
    if (efi().bs().locate_handle_buffer)(2, &BLOCK_IO, core::ptr::null_mut(), &mut count, &mut handles) != SUCCESS {
        return (disk, part, idx, mbr);
    }
    for i in 0..count {
        let h = unsafe { *handles.add(i) };
        let (Some(bio), Some(hp)) = (efi().protocol::<BlockIo>(h, &BLOCK_IO), efi().protocol::<DevicePath>(h, &DEVICE_PATH)) else { continue };
        let media = unsafe { &*(*bio).media };
        if media.logical_partition != 0 || media.media_present == 0 {
            continue;
        }
        // Its path (without the end node) must be exactly our path up to the partition.
        let mut q = hp as *const u8;
        let mut mine = Vec::new();
        unsafe {
            loop {
                let (ty, len) = (*q, u16::from_le_bytes([*q.add(2), *q.add(3)]) as usize);
                if ty == 0x7f || len < 4 {
                    break;
                }
                mine.extend_from_slice(core::slice::from_raw_parts(q, len));
                q = q.add(len);
            }
        }
        if mine != nodes {
            continue;
        }
        let bs = media.block_size.max(512) as usize;
        let mut buf = alloc::vec![0u8; bs];
        if unsafe { ((*bio).read_blocks)(bio, media.media_id, 1, bs, buf.as_mut_ptr() as *mut c_void) } == SUCCESS && &buf[0..8] == b"EFI PART" {
            disk.0.copy_from_slice(&buf[56..72]);
        }
        break;
    }
    (disk, part, idx, mbr)
}

/// UEFI's time as seconds since 1970 (taken as UTC, as the protocol's date at boot is).
fn unix_time(t: &Time) -> i64 {
    let (y, m, d) = (t.year as i64, t.month as i64, t.day as i64);
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    days * 86400 + t.hour as i64 * 3600 + t.minute as i64 * 60 + t.second as i64
}

// ---- the screen -------------------------------------------------------------------------

fn mask_bits(m: u32) -> (u8, u8) {
    if m == 0 {
        return (0, 0);
    }
    (m.count_ones() as u8, m.trailing_zeros() as u8)
}

/// A mode's colours as the protocol describes them (only 32-bit ones are offered).
fn colours(info: &ModeInfo) -> Option<[(u8, u8); 3]> {
    match info.pixel_format {
        0 => Some([(8, 0), (8, 8), (8, 16)]),
        1 => Some([(8, 16), (8, 8), (8, 0)]),
        2 => {
            let all = info.red_mask | info.green_mask | info.blue_mask | info.reserved_mask;
            (all.count_ones() <= 32 && (32 - all.leading_zeros()) > 24).then(|| [mask_bits(info.red_mask), mask_bits(info.green_mask), mask_bits(info.blue_mask)])
        }
        _ => None,
    }
}

struct Screen {
    gop: *mut GraphicsOutput,
    handle: Handle,
}

impl Screen {
    /// Its picture in memory, if the kernel can draw into it: (address, bytes).
    fn picture(&self) -> Option<(u64, u64)> {
        let m = unsafe { &*(*self.gop).mode };
        let info = unsafe { m.info.as_ref()? };
        (colours(info).is_some() && m.frame_buffer_base != 0 && info.horizontal_resolution > 0).then(|| {
            let len = info.pixels_per_scan_line as u64 * 4 * info.vertical_resolution as u64;
            (m.frame_buffer_base, len.max(m.frame_buffer_size as u64))
        })
    }

    /// Its modes the kernel can draw in (32-bit pixels).
    fn modes(&self) -> Vec<(u32, ModeInfo)> {
        let gop = self.gop;
        let mut modes = Vec::new();
        unsafe {
            for n in 0..(*(*gop).mode).max_mode {
                let mut size = 0usize;
                let mut info: *mut ModeInfo = core::ptr::null_mut();
                if ((*gop).query_mode)(gop, n, &mut size, &mut info) == SUCCESS && !info.is_null() && colours(&*info).is_some() {
                    modes.push((n, *info));
                }
            }
        }
        modes
    }
}

/// At most this many screens are passed on.
const MAX_SCREENS: usize = 4;

/// The screens the firmware lit that the kernel can draw into (each a graphics output with
/// 32-bit pixels at an address), the console's first. With several monitors lit, many
/// firmwares give the console a combined output that only copies pictures to the others and
/// has no picture memory of its own (EDK2's ConSplitter, so OVMF with two graphics cards):
/// that one is left out, and the real ones are used instead, as Limine does. One whose
/// picture is another's (the same address) is left out too.
fn screens() -> Vec<Screen> {
    let mut count = 0usize;
    let mut handles: *mut Handle = core::ptr::null_mut();
    if (efi().bs().locate_handle_buffer)(2, &GRAPHICS_OUTPUT, core::ptr::null_mut(), &mut count, &mut handles) != SUCCESS || count == 0 {
        return Vec::new();
    }
    let con = unsafe { (*efi().st).console_out_handle };
    let mut all: Vec<Screen> = (0..count)
        .filter_map(|i| {
            let h = unsafe { *handles.add(i) };
            efi().protocol::<GraphicsOutput>(h, &GRAPHICS_OUTPUT).map(|gop| Screen { gop, handle: h })
        })
        .collect();
    all.sort_by_key(|s| s.handle != con);
    // None can be drawn into as they are: the first that has a mode with 32-bit pixels at an
    // address, switched to it (the same size if it has one, else the largest).
    if !all.iter().any(|s| s.picture().is_some()) {
        for s in &all {
            let cur = unsafe { (*(*s.gop).mode).info.as_ref().map(|i| (i.horizontal_resolution, i.vertical_resolution)) };
            let modes = s.modes();
            let pick = modes.iter().find(|(_, i)| Some((i.horizontal_resolution, i.vertical_resolution)) == cur).or_else(|| modes.iter().max_by_key(|(_, i)| i.horizontal_resolution * i.vertical_resolution));
            if let Some(&(n, _)) = pick {
                unsafe { ((*s.gop).set_mode)(s.gop, n) };
                if s.picture().is_some() {
                    break;
                }
            }
        }
    }
    let mut out: Vec<Screen> = Vec::new();
    for s in all {
        if let Some((at, _)) = s.picture() {
            if out.len() < MAX_SCREENS && !out.iter().any(|o| o.picture().map(|p| p.0) == Some(at)) {
                out.push(s);
            }
        }
    }
    out
}

// ---- start ------------------------------------------------------------------------------

#[no_mangle]
pub extern "efiapi" fn efi_main(image: Handle, st: *mut SystemTable) -> Status {
    unsafe { EFI = Some(Efi { image, st }) };
    let e = efi();
    // (No five-minute watchdog: Theos takes the computer.)
    (e.bs().set_watchdog_timer)(0, 0, 0, core::ptr::null());

    let Some(li) = e.protocol::<LoadedImage>(image, &LOADED_IMAGE) else { fail("no loaded-image protocol") };
    let device = unsafe { (*li).device_handle };
    let Some(fs) = e.protocol::<SimpleFileSystem>(device, &SIMPLE_FILE_SYSTEM) else { fail("the boot volume can't be read") };
    let mut root: *mut uefi::File = core::ptr::null_mut();
    if unsafe { ((*fs).open_volume)(fs, &mut root) } != SUCCESS {
        fail("the boot volume can't be opened");
    }

    trail::begin(root);

    // An installed Theos on this computer's own disk that the firmware has no entry for: given
    // one (`bootentry`).
    trail::step("looking at this computer's disks");
    bootentry::ensure(device);

    // The settings.
    trail::step("reading its settings");
    let text = ["/boot/theos.conf", "/boot/limine.conf"]
        .iter()
        .find_map(|p| read_file(root, p))
        .map(|(at, len)| String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(at as *const u8, len as usize) }).into_owned())
        .unwrap_or_default();
    let conf = conf::parse(&text);

    // Which kernel: the newest, or the one before (`starts.rs`). A new kernel's starts are
    // counted in `starts.txt` beside it until it says it has reached the desktop; one that
    // didn't get there is followed by the one an update kept beside it, `lastgood`. The
    // person can ask for either with a key while Theos starts.
    let (last_path, starts_path) = (beside(&conf.kernel, "lastgood"), beside(&conf.kernel, "starts.txt"));
    let state = first_bytes(root, &starts_path).map_or(starts::State::Unknown, |b| starts::parse(&b));
    let have_last = exists(root, &last_path);
    let unproven = matches!(state, starts::State::New(_));
    let mut choice = starts::choose(state, have_last);
    // (By hand, nothing is counted. The newest, while it's still unproven, is started as on
    // trial all the same: if it gets to the desktop this time it says so.)
    let by_hand = || match (choose_by_hand(), state) {
        (true, _) => starts::Choice { last: true, why: starts::Why::Asked, n: 0, write: None },
        (false, starts::State::New(k)) => starts::Choice { last: false, why: starts::Why::Try, n: (k + 1).min(9), write: None },
        (false, _) => starts::Choice { last: false, why: starts::Why::Plain, n: 0, write: None },
    };
    let mut asked = have_last && asked_to_choose();
    if asked {
        choice = by_hand();
    }
    // With Secure Boot on, only a kernel signed with the key this loader carries.
    let secure = e.secure_boot();
    if secure {
        tell_shim(root, li);
    }
    // A kernel's file read and looked over (kept: the kernel is told where it is).
    let look = |path: &str, new: bool| -> Result<(u64, u64, elf::Elf), String> {
        trail::step(if path.ends_with("lastgood") { "reading the version before" } else { "reading it" });
        let Some((at, len)) = read_file(root, path) else { return Err(format!("{} is missing or can't be read", path)) };
        trail::step("checking it");
        let bytes = unsafe { core::slice::from_raw_parts(at as *const u8, len as usize) };
        let r = if secure && signature_fault(bytes).is_some() {
            Err(format!("Secure Boot is on, and {}", signature_fault(bytes).unwrap_or("")))
        } else if !secure && new && damaged(bytes) {
            Err(format!("{} isn't as it was made (the file was changed or damaged)", path))
        } else {
            elf::parse(bytes).map(|elf| (at, len, elf)).map_err(String::from)
        };
        if r.is_err() {
            // (Not to be started: its memory back, so the kernel that is doesn't find a
            // stretch as long as a kernel taken for nothing.)
            (e.bs().free_pages)(at, ((len + 4095) / 4096).max(1) as usize);
        }
        r
    };
    let (first, second) = if choice.last { (last_path.as_str(), conf.kernel.as_str()) } else { (conf.kernel.as_str(), last_path.as_str()) };
    let (mut kpath, (mut kfile, mut klen, mut elf)) = match look(first, !choice.last && unproven) {
        Ok(k) => (first, k),
        // (The one that was to be started can't be: the other, if there is one and it can.)
        Err(why) => match if have_last { look(second, false).ok() } else { None } {
            Some(k) => {
                choice = starts::Choice { last: !choice.last, why: starts::Why::Damaged, n: 0, write: None };
                asked = true;
                (second, k)
            }
            None if why.starts_with("Secure Boot is on, and ") => fail_secure(&why["Secure Boot is on, and ".len()..]),
            None => fail(&why),
        },
    };
    // A key held while Theos starts is likeliest to be seen now: reading the kernel took the
    // time a person needs (a second or two from a stick), and a held key repeats. If the
    // other kernel is chosen and can be read, it's that one; else what's read is started.
    if have_last && !asked && asked_to_choose() {
        let c = by_hand();
        if c.last == choice.last {
            choice = c;
        } else if let Ok(k) = look(second, false) {
            (e.bs().free_pages)(kfile, ((klen + 4095) / 4096).max(1) as usize);
            (kpath, (kfile, klen, elf)) = (second, k);
            choice = c;
        }
    }
    let kbytes = unsafe { core::slice::from_raw_parts(kfile as *const u8, klen as usize) };
    // (The count, now that there's a kernel to start: written before it's started, so a
    // start that never comes back is on record.)
    if let Some(n) = choice.write {
        write_count(root, &starts_path, n);
    }

    // Its parts where its addresses say: one run of memory for all of them.
    trail::step("putting it in memory");
    let (lo, hi) = elf.span();
    let kphys = e.pages(((hi - lo) / 4096) as usize, LOADER_DATA).unwrap_or_else(|| fail("no memory for the kernel"));
    for s in &elf.segments {
        let dst = kphys + (s.vaddr - lo);
        unsafe { core::ptr::copy_nonoverlapping(kbytes.as_ptr().add(s.offset as usize), dst as *mut u8, s.filesz as usize) };
    }
    arch::after_copy(kphys, hi - lo);

    // Its requests.
    let kimage = unsafe { core::slice::from_raw_parts_mut(kphys as *mut u64, ((hi - lo) / 8) as usize) };
    let mut requests = Vec::new();
    if !proto::scan(kimage, &mut requests) {
        fail("the kernel needs a newer boot protocol than this loader speaks");
    }
    let wants = |id: [u64; 2]| requests.iter().copied().find(|r| r.id == id);

    // Room for the answers, and the files to load with the kernel.
    let mut arena = Arena { base: e.pages(256, LOADER_DATA).unwrap_or_else(|| fail("no memory")), used: 0, size: 256 * 4096, hhdm: arch::HHDM };
    let mut modules: Vec<(String, u64, u64)> = Vec::new();
    for m in &conf.modules {
        match read_file(root, m) {
            Some((at, len)) => modules.push((m.clone(), at, len)),
            None => e.print(&format!("Theos: {} is missing\n", m)),
        }
    }

    // The screens the firmware lit; the first is the main one, in the mode the settings ask
    // for, else the one it's in.
    trail::step("getting the screen");
    let scrs = screens();
    if scrs.is_empty() {
        fail("the firmware gave no screen with a picture in memory (UEFI graphics output)");
    }
    // (Each mode is set even when it's the one the screen is said to be in: a firmware may
    // name a picture while the screen shows its text, and only shows the picture then.)
    for (k, s) in scrs.iter().enumerate() {
        let now = unsafe { (*(*s.gop).mode).mode };
        let asked = conf.resolution.filter(|_| k == 0).and_then(|(w, h)| s.modes().iter().find(|(_, i)| i.horizontal_resolution == w && i.vertical_resolution == h).map(|m| m.0));
        unsafe { ((*s.gop).set_mode)(s.gop, asked.unwrap_or(now)) };
    }
    // Each screen's picture (address, bytes), as the page tables and memory map need them.
    let mut fbs = [(0u64, 0u64); MAX_SCREENS];
    let mut nfb = 0;
    for s in &scrs {
        if let Some(p) = s.picture() {
            fbs[nfb] = p;
            nfb += 1;
        }
    }
    let fbs = &mut fbs[..nfb];
    if fbs.is_empty() {
        fail("the screen has no 32-bit framebuffer");
    }
    if let Some((s, (at, _))) = scrs.iter().find_map(|s| s.picture().map(|p| (s, p))) {
        let info = unsafe { *(*(*s.gop).mode).info };
        trail::note(&format!("the screen is {}x{}, {} pixels a row, at {:#x}; {} screen(s)", info.horizontal_resolution, info.vertical_resolution, info.pixels_per_scan_line, at, fbs.len()));
        trail::picture(at, info.pixels_per_scan_line, info.vertical_resolution);
    }
    trail::squares(trail::SCREEN, false);

    if let Some(r) = wants(FRAMEBUFFER) {
        let fl = arena.take(8 * scrs.len() as u64);
        let mut given = 0u64;
        for scr in &scrs {
            let Some((fb_base, _)) = scr.picture() else { continue };
            let info = unsafe { *(*(*scr.gop).mode).info };
            let col = colours(&info).unwrap();
            let modes = scr.modes();
            let edid = e.protocol::<Edid>(scr.handle, &EDID_ACTIVE).or_else(|| e.protocol::<Edid>(scr.handle, &EDID_DISCOVERED));
            let (edid_size, edid_ptr) = match edid {
                Some(ed) if unsafe { (*ed).size > 0 && !(*ed).edid.is_null() } => {
                    let n = unsafe { (*ed).size } as u64;
                    let p = arena.take(n);
                    unsafe { core::ptr::copy_nonoverlapping((*ed).edid, p as *mut u8, n as usize) };
                    (n, arena.virt(p))
                }
                _ => (0, 0),
            };
            let list = arena.take(8 * modes.len().max(1) as u64);
            for (k, (_, m)) in modes.iter().enumerate() {
                let c = colours(m).unwrap();
                let (_, v) = arena.put(VideoMode {
                    pitch: m.pixels_per_scan_line as u64 * 4,
                    width: m.horizontal_resolution as u64,
                    height: m.vertical_resolution as u64,
                    bpp: 32,
                    memory_model: 1,
                    red_size: c[0].0,
                    red_shift: c[0].1,
                    green_size: c[1].0,
                    green_shift: c[1].1,
                    blue_size: c[2].0,
                    blue_shift: c[2].1,
                });
                unsafe { *((list + 8 * k as u64) as *mut u64) = v };
            }
            let (_, fbv) = arena.put(Framebuffer {
                addr: fb_base + arch::HHDM,
                width: info.horizontal_resolution as u64,
                height: info.vertical_resolution as u64,
                pitch: info.pixels_per_scan_line as u64 * 4,
                bpp: 32,
                memory_model: 1,
                red_size: col[0].0,
                red_shift: col[0].1,
                green_size: col[1].0,
                green_shift: col[1].1,
                blue_size: col[2].0,
                blue_shift: col[2].1,
                unused: [0; 7],
                edid_size,
                edid: edid_ptr,
                mode_ct: modes.len() as u64,
                modes: arena.virt(list),
            });
            unsafe { *((fl + 8 * given) as *mut u64) = fbv };
            given += 1;
        }
        let (_, resp) = arena.put(ListResponse { revision: 1, count: given, list: arena.virt(fl) });
        r.set_response(resp);
    }

    if let Some(r) = wants(HHDM) {
        let (_, v) = arena.put(Value { revision: 0, value: arch::HHDM });
        r.set_response(v);
    }
    // The kernel's stack (as big as it asks, at least 64 KiB).
    let stack_size = wants(STACK_SIZE).map(|r| r.extra(0)).unwrap_or(0).max(64 * 1024);
    let stack = e.pages(((stack_size + 4095) / 4096) as usize, LOADER_DATA).unwrap_or_else(|| fail("no memory for the stack"));
    if let Some(r) = wants(STACK_SIZE) {
        let (_, v) = arena.put(0u64);
        r.set_response(v);
    }
    // (The kernel is told whether Secure Boot is on, so its signature was checked: for
    // Settings and the check of this computer.)
    let mut cmdline = conf::told(&conf.cmdline, if secure { "theos.secureboot=1" } else { "theos.secureboot=0" });
    // (What was started and why, when a kernel is on trial or isn't the newest; and never
    // from the settings file, which nothing signs.)
    let mut word = [0u8; 40];
    let n = starts::word(choice.last, choice.why, choice.n, &mut word);
    cmdline = conf::told(&cmdline, core::str::from_utf8(&word[..n]).ok().filter(|w| !w.is_empty()).unwrap_or("theos.started="));
    let cmdline_v = arena.string(&cmdline);
    if let Some(r) = wants(CMDLINE) {
        let (_, v) = arena.put(Value { revision: 0, value: cmdline_v });
        r.set_response(v);
    }
    // (A key of this computer's own, for a kernel that seals what's built on it.)
    if let Some(r) = wants(proto::OWN_KEY).filter(|_| secure) {
        if let Some(key) = ownkey::key() {
            let (_, v) = arena.put(proto::KeyResponse { revision: 0, key });
            r.set_response(v);
        }
    }
    if let Some(r) = wants(RSDP) {
        if let Some(a) = e.config_table(&ACPI_20).or_else(|| e.config_table(&ACPI_10)) {
            let (_, v) = arena.put(Value { revision: 0, value: a });
            r.set_response(v);
        }
    }
    if let Some(r) = wants(proto::SMBIOS) {
        let (s32, s64) = (e.config_table(&uefi::SMBIOS).unwrap_or(0), e.config_table(&SMBIOS3).unwrap_or(0));
        if s32 != 0 || s64 != 0 {
            let (_, v) = arena.put(SmbiosResponse { revision: 0, entry_32: s32, entry_64: s64 });
            r.set_response(v);
        }
    }
    if let Some(r) = wants(DATE_AT_BOOT) {
        let mut t = Time::default();
        if (e.rt().get_time)(&mut t, core::ptr::null_mut()) == SUCCESS {
            let (_, v) = arena.put(Value { revision: 0, value: unix_time(&t) as u64 });
            r.set_response(v);
        }
    }
    let (disk, part, idx, mbr) = boot_disk(device);
    let file = |arena: &mut Arena, path: &str, at: u64, len: u64, string: u64| -> u64 {
        let pv = arena.string(path);
        let (_, v) = arena.put(proto::File {
            revision: 0,
            addr: at + arch::HHDM,
            size: len,
            path: pv,
            string,
            media_type: 0,
            unused: 0,
            tftp_ip: 0,
            tftp_port: 0,
            partition_idx: idx,
            mbr_disk_id: mbr,
            gpt_disk_id: disk,
            gpt_partition_id: part,
            partition_uuid: Uuid::default(),
        });
        v
    };
    if let Some(r) = wants(EXECUTABLE_FILE) {
        let f = file(&mut arena, kpath, kfile, klen, cmdline_v);
        let (_, v) = arena.put(FileResponse { revision: 0, file: f });
        r.set_response(v);
    }
    if let Some(r) = wants(MODULE) {
        let list = arena.take(8 * modules.len().max(1) as u64);
        let empty = arena.string("");
        for (k, (path, at, len)) in modules.iter().enumerate() {
            let f = file(&mut arena, path, *at, *len, empty);
            unsafe { *((list + 8 * k as u64) as *mut u64) = f };
        }
        let (_, v) = arena.put(ListResponse { revision: 0, count: modules.len() as u64, list: arena.virt(list) });
        r.set_response(v);
    }
    // The other cores (on ARM: each with a stack as big as the first one's).
    let rsdp = e.config_table(&ACPI_20);
    arch::other_cores(&mut arena, wants(MP), stack_size, rsdp, &mut |n| e.pages(n, LOADER_DATA));

    // The memory map, as far as it's known now: for the page tables (all of memory at the
    // HHDM). The final one is read again after leaving the firmware.
    let mut map = MemoryMap::new();
    map.read();
    let tables_pages = 512;
    let pool = e.pages(tables_pages, LOADER_DATA).unwrap_or_else(|| fail("no memory for page tables"));
    let mut t = arch::Tables::new(pool, tables_pages as u64);
    // (The screens' pictures are mapped with their own memory type below.)
    fbs.sort_unstable();
    for (base, len, ty) in map.ranges() {
        if mapped_at_hhdm(ty) {
            let mut parts = Vec::from([(base, len)]);
            for &(fb, fb_len) in fbs.iter() {
                parts = parts.into_iter().flat_map(|(b, l)| minus(b, l, fb, fb_len)).collect();
            }
            for (b, l) in parts {
                t.map(arch::HHDM + b, b, l, Kind::Data);
            }
        }
    }
    for &(fb_base, fb_len) in fbs.iter() {
        let fb_start = fb_base & !0xfff;
        t.map(arch::HHDM + fb_start, fb_start, (fb_base + fb_len - fb_start + 0xfff) & !0xfff, Kind::Framebuffer);
    }
    for s in &elf.segments {
        let kind = if s.flags & 1 != 0 { Kind::Code } else if s.flags & 2 != 0 { Kind::Data } else { Kind::ReadOnly };
        let start = s.vaddr & !0xfff;
        let end = (s.vaddr + s.memsz + 0xfff) & !0xfff;
        t.map(start, kphys + (start - lo), end - start, kind);
    }
    // The jump into the kernel, one to one, so it goes on after the switch.
    let (c0, c1) = arch::enter_code();
    let c0 = c0 & !0xfff;
    t.map(c0, c0, (c1 - c0 + 0xfff) & !0xfff, Kind::Code);

    let memmap_resp = wants(MEMORY_MAP).map(|r| {
        let entries = arena.take(core::mem::size_of::<MemoryMapEntry>() as u64 * MAX_ENTRIES as u64);
        let ptrs = arena.take(8 * MAX_ENTRIES as u64);
        let (resp, v) = arena.put(MemoryMapResponse { revision: 0, entry_ct: 0, entries: arena.virt(ptrs) });
        r.set_response(v);
        (resp, entries, ptrs)
    });
    let gdtr = arch::prepare(&mut arena);
    let entry = elf.entry;
    // What the kernel's memory map names as the kernel's own: the kernel, its file, and the
    // files loaded with it. (To the firmware it's a loader's memory like any other: types of
    // the loader's own, which UEFI allows, are said to stop some firmwares for good when
    // they're left.) And the screens' pictures. In the order of their addresses.
    let mut own: Vec<(u64, u64, u64)> = Vec::from([(kphys, hi - lo, EXECUTABLE_AND_MODULES), (kfile, klen, EXECUTABLE_AND_MODULES)]);
    own.extend(modules.iter().map(|m| (m.1, m.2.max(1), EXECUTABLE_AND_MODULES)));
    own.extend(fbs.iter().map(|f| (f.0, f.1, FRAMEBUFFER_MEMORY)));
    for o in own.iter_mut() {
        let end = (o.0 + o.1 + 0xfff) & !0xfff;
        o.0 &= !0xfff;
        o.1 = end - o.0;
    }
    own.sort_unstable();
    let stack_top = arch::HHDM + stack + ((stack_size + 4095) & !4095);

    // Leave the firmware (the map's key must be the latest: read it again if it changed).
    trail::note("leaving the firmware (from here the screen's lower left corner says: 3 squares, it's left; 4, the kernel has begun; 5, its memory is ready; 6, it knows the computer)");
    trail::end();
    trail::squares(trail::LEAVING, false);
    let mut left = false;
    for _ in 0..4 {
        let key = map.read();
        if (e.bs().exit_boot_services)(image, key) == SUCCESS {
            left = true;
            break;
        }
    }
    if !left {
        fail("the firmware wouldn't let go");
    }
    // From here: no firmware, no allocations. The final memory map for the kernel.
    LEFT.store(true, core::sync::atomic::Ordering::Relaxed);
    trail::squares(trail::LEFT_FIRMWARE, false);
    if let Some((resp, entries, ptrs)) = memmap_resp {
        let n = map.convert(entries as *mut MemoryMapEntry, &own, arch::HHDM, ptrs as *mut u64);
        unsafe { (*resp).entry_ct = n as u64 };
    }
    arch::enter(&t, stack_top, entry, gdtr)
}

/// Memory UEFI describes that the kernel can reach through the HHDM: everything but device
/// registers and the firmware's reserved holes.
fn mapped_at_hhdm(ty: u32) -> bool {
    matches!(ty, LOADER_CODE | LOADER_DATA | BOOT_SERVICES_CODE | BOOT_SERVICES_DATA | 5 | 6 | CONVENTIONAL | ACPI_RECLAIM | uefi::ACPI_NVS | 14)
}

/// [base, base+len) without [cut, cut+cut_len): up to two pieces (page-aligned).
fn minus(base: u64, len: u64, cut: u64, cut_len: u64) -> impl Iterator<Item = (u64, u64)> {
    let (end, cut_end) = (base + len, (cut + cut_len + 0xfff) & !0xfff);
    let cut = cut & !0xfff;
    let a = (base, cut.min(end).saturating_sub(base));
    let b = (cut_end.max(base), end.saturating_sub(cut_end.max(base)));
    let whole = cut_end <= base || cut >= end;
    [if whole { (base, len) } else { a }, if whole { (0, 0) } else { b }].into_iter().filter(|&(_, l)| l > 0)
}

const MAX_ENTRIES: usize = 512;

/// UEFI's memory map, read into memory set aside for it (so it can be read again after
/// leaving the firmware without allocating).
struct MemoryMap {
    buf: u64,
    cap: usize,
    size: usize,
    desc: usize,
}

impl MemoryMap {
    fn new() -> MemoryMap {
        let cap = 64 * 4096;
        MemoryMap { buf: efi().pages(cap / 4096, LOADER_DATA).unwrap_or_else(|| fail("no memory")), cap, size: 0, desc: 48 }
    }

    /// Read it; returns the map's key.
    fn read(&mut self) -> usize {
        let (mut size, mut key, mut desc, mut ver) = (self.cap, 0usize, 0usize, 0u32);
        let s = (efi().bs().get_memory_map)(&mut size, self.buf as *mut MemoryDescriptor, &mut key, &mut desc, &mut ver);
        assert!(s == SUCCESS, "the memory map is too big to read");
        self.size = size;
        self.desc = desc;
        key
    }

    fn ranges(&self) -> impl Iterator<Item = (u64, u64, u32)> + '_ {
        (0..self.size / self.desc).map(move |i| {
            let d = unsafe { &*((self.buf + (i * self.desc) as u64) as *const MemoryDescriptor) };
            (d.physical_start, d.number_of_pages * 4096, d.ty)
        })
    }

    /// The protocol's memory map from UEFI's: types translated, sorted and joined, with the
    /// stretches in `own` (address, bytes, type: the kernel, its files, each screen's picture;
    /// whole pages, sorted, not overlapping) as what they are. Returns how many entries.
    /// (After leaving the firmware: nothing allocated.)
    fn convert(&self, out: *mut MemoryMapEntry, own: &[(u64, u64, u64)], hhdm: u64, ptrs: *mut u64) -> usize {
        let out = unsafe { core::slice::from_raw_parts_mut(out, MAX_ENTRIES) };
        let mut n = 0;
        let mut push = |base: u64, len: u64, ty: u64, out: &mut [MemoryMapEntry]| {
            if len > 0 && n < MAX_ENTRIES {
                out[n] = MemoryMapEntry { base, length: len, ty };
                n += 1;
            }
        };
        for (base, len, ty) in self.ranges() {
            let t = match ty {
                CONVENTIONAL | BOOT_SERVICES_CODE | BOOT_SERVICES_DATA => USABLE,
                LOADER_CODE | LOADER_DATA => BOOTLOADER_RECLAIMABLE,
                ACPI_RECLAIM => ACPI_RECLAIMABLE,
                uefi::ACPI_NVS => proto::ACPI_NVS,
                UNUSABLE => BAD_MEMORY,
                _ => RESERVED,
            };
            // The parts of it that are something of their own.
            let end = base + len;
            let mut at = base;
            for &(o, o_len, o_ty) in own {
                let o_end = o + o_len;
                if o_end <= at || o >= end {
                    continue;
                }
                push(at, o.saturating_sub(at), t, out);
                push(o.max(at), o_end.min(end) - o.max(at), o_ty, out);
                at = o_end.min(end);
            }
            push(at, end - at, t, out);
        }
        // A picture itself, when the map doesn't list its memory (a graphics card's).
        for &(o, o_len, o_ty) in own.iter().filter(|o| o.2 == FRAMEBUFFER_MEMORY) {
            if !self.ranges().any(|(b, l, _)| o < b + l && o + o_len > b) {
                push(o, o_len, o_ty, out);
            }
        }
        // Sorted (insertion: no allocating now), then neighbours of one type joined.
        let list = &mut out[..n];
        for i in 1..list.len() {
            let mut j = i;
            while j > 0 && list[j - 1].base > list[j].base {
                list.swap(j - 1, j);
                j -= 1;
            }
        }
        let mut m = 0;
        for i in 0..n {
            if m > 0 && out[m - 1].ty == out[i].ty && out[m - 1].base + out[m - 1].length == out[i].base {
                out[m - 1].length += out[i].length;
            } else {
                out[m] = out[i];
                m += 1;
            }
        }
        for (i, e) in out[..m].iter().enumerate() {
            unsafe { *ptrs.add(i) = e as *const MemoryMapEntry as u64 + hhdm };
        }
        m
    }
}
