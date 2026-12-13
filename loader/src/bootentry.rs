//! Making sure the computer can start an installed Theos without the stick.
//!
//! Theos's installer copies the stick's boot partition onto the computer's own disk, but it
//! runs after the firmware's services are gone, so it can't add the disk to the firmware's
//! list of what to start (the Boot#### variables and BootOrder). Many firmwares only look for
//! `\EFI\BOOT\BOOTX64.EFI` by themselves on removable drives, and the list may still name a
//! Windows that was erased: such a computer found nothing to start on its disk (a Dell
//! Latitude E6530: a black screen). So the loader, whenever it starts, looks at the other
//! disks the firmware sees: a boot partition on a fixed disk with Theos on it (its settings
//! and the boot file) that no entry points to gets one, "Theos", first in the order. Nothing
//! is changed when there's already one (the person may have moved it).

use alloc::vec::Vec;
use core::ffi::c_void;

use crate::efi;
use crate::uefi::*;

#[cfg(target_arch = "x86_64")]
const BOOT_FILE: &str = "\\EFI\\BOOT\\BOOTX64.EFI";
#[cfg(target_arch = "x86")]
const BOOT_FILE: &str = "\\EFI\\BOOT\\BOOTIA32.EFI";
#[cfg(target_arch = "aarch64")]
const BOOT_FILE: &str = "\\EFI\\BOOT\\BOOTAA64.EFI";

/// Variables kept across restarts, seen by the firmware's boot manager and the OS.
const NV_BS_RT: u32 = 0x7;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

/// A global variable's contents.
fn get(name: &str) -> Option<Vec<u8>> {
    let n = wide(name);
    let mut size = 0usize;
    let mut attrs = 0u32;
    let st = (efi().rt().get_variable)(n.as_ptr(), &GLOBAL_VARIABLE, &mut attrs, &mut size, core::ptr::null_mut());
    if st != BUFFER_TOO_SMALL {
        return (st == SUCCESS).then(Vec::new);
    }
    let mut buf = alloc::vec![0u8; size];
    ((efi().rt().get_variable)(n.as_ptr(), &GLOBAL_VARIABLE, &mut attrs, &mut size, buf.as_mut_ptr() as *mut c_void) == SUCCESS).then(|| {
        buf.truncate(size);
        buf
    })
}

fn set(name: &str, data: &[u8]) -> bool {
    let n = wide(name);
    (efi().rt().set_variable)(n.as_ptr(), &GLOBAL_VARIABLE, NV_BS_RT, data.len(), data.as_ptr() as *const c_void) == SUCCESS
}

/// A device path's nodes, without the end node.
fn nodes(dp: *const DevicePath) -> Vec<u8> {
    let mut out = Vec::new();
    let mut p = dp as *const u8;
    unsafe {
        loop {
            let (ty, len) = (*p, u16::from_le_bytes([*p.add(2), *p.add(3)]) as usize);
            if ty == 0x7f || len < 4 || out.len() > 4096 {
                break;
            }
            out.extend_from_slice(core::slice::from_raw_parts(p, len));
            p = p.add(len);
        }
    }
    out
}

/// The partition's signature (GPT ID or MBR disk signature) in a path: its HardDrive node.
fn partition_sig(path: &[u8]) -> Option<[u8; 16]> {
    let mut i = 0;
    while i + 4 <= path.len() {
        let (ty, sub, len) = (path[i], path[i + 1], u16::from_le_bytes([path[i + 2], path[i + 3]]) as usize);
        if len < 4 || i + len > path.len() {
            return None;
        }
        if ty == 4 && sub == 1 && len >= 42 {
            return path[i + 24..i + 40].try_into().ok();
        }
        i += len;
    }
    None
}

/// Whether a file is on the volume.
fn has(root: *mut File, path: &str) -> bool {
    let n = wide(path);
    let mut f: *mut File = core::ptr::null_mut();
    unsafe {
        if ((*root).open)(root, &mut f, n.as_ptr(), 1, 0) != SUCCESS {
            return false;
        }
        ((*f).close)(f);
    }
    true
}

/// Each boot partition on a fixed disk (not the one the loader came from) that has Theos on
/// it: its device path's nodes.
fn installed(own: Handle) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut count = 0usize;
    let mut handles: *mut Handle = core::ptr::null_mut();
    if (efi().bs().locate_handle_buffer)(2, &SIMPLE_FILE_SYSTEM, core::ptr::null_mut(), &mut count, &mut handles) != SUCCESS {
        return out;
    }
    for i in 0..count {
        let h = unsafe { *handles.add(i) };
        if h == own {
            continue;
        }
        let (Some(bio), Some(dp), Some(fs)) = (efi().protocol::<BlockIo>(h, &BLOCK_IO), efi().protocol::<DevicePath>(h, &DEVICE_PATH), efi().protocol::<SimpleFileSystem>(h, &SIMPLE_FILE_SYSTEM)) else { continue };
        let media = unsafe { &*(*bio).media };
        if media.removable_media != 0 || media.media_present == 0 {
            continue;
        }
        let mut root: *mut File = core::ptr::null_mut();
        if unsafe { ((*fs).open_volume)(fs, &mut root) } != SUCCESS {
            continue;
        }
        let theos = has(root, BOOT_FILE) && has(root, "\\boot\\kernel") && (has(root, "\\boot\\theos.conf") || has(root, "\\boot\\limine.conf"));
        unsafe { ((*root).close)(root) };
        if theos {
            out.push(nodes(dp));
        }
    }
    out
}

/// The device path in a Boot#### variable (an EFI_LOAD_OPTION).
fn option_path(opt: &[u8]) -> Option<&[u8]> {
    let fp_len = u16::from_le_bytes(opt.get(4..6)?.try_into().ok()?) as usize;
    // The description: UCS-2 up to its zero.
    let mut at = 6;
    while u16::from_le_bytes(opt.get(at..at + 2)?.try_into().ok()?) != 0 {
        at += 2;
    }
    at += 2;
    opt.get(at..at + fp_len)
}

/// Give every installed Theos the firmware can't otherwise find a boot entry.
pub fn ensure(own: Handle) {
    let disks = installed(own);
    if disks.is_empty() {
        return;
    }
    let order: Vec<u16> = get("BootOrder").unwrap_or_default().chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    // The partitions the entries point to (the firmware's own entries for a whole disk name
    // none, and don't count: they may not start this partition).
    let mut used = [false; 0x100];
    let mut known: Vec<[u8; 16]> = Vec::new();
    for n in 0..0x100u16 {
        let Some(opt) = get(&alloc::format!("Boot{:04X}", n)) else { continue };
        used[n as usize] = true;
        if let Some(sig) = option_path(&opt).and_then(partition_sig) {
            known.push(sig);
        }
    }
    let mut order = order;
    let mut added = 0;
    for path in disks {
        let Some(sig) = partition_sig(&path) else { continue };
        if known.contains(&sig) {
            continue;
        }
        let Some(n) = (0..0x100u16).find(|&n| !used[n as usize]) else { return };
        // The path: the partition's, then the boot file, then the end.
        let file: Vec<u16> = BOOT_FILE.encode_utf16().chain(core::iter::once(0)).collect();
        let mut dp = path.clone();
        dp.extend_from_slice(&[4, 4]);
        dp.extend_from_slice(&((4 + file.len() * 2) as u16).to_le_bytes());
        for c in &file {
            dp.extend_from_slice(&c.to_le_bytes());
        }
        dp.extend_from_slice(&[0x7f, 0xff, 4, 0]);
        let mut opt = Vec::new();
        opt.extend_from_slice(&1u32.to_le_bytes()); // active
        opt.extend_from_slice(&(dp.len() as u16).to_le_bytes());
        for c in wide("Theos") {
            opt.extend_from_slice(&c.to_le_bytes());
        }
        opt.extend_from_slice(&dp);
        if !set(&alloc::format!("Boot{:04X}", n), &opt) {
            efi().print("Theos: the firmware didn't keep a start-up entry for Theos on this computer's disk\n");
            return;
        }
        used[n as usize] = true;
        order.retain(|&o| o != n);
        order.insert(0, n);
        added += 1;
    }
    if added > 0 {
        let bytes: Vec<u8> = order.iter().flat_map(|o| o.to_le_bytes()).collect();
        if set("BootOrder", &bytes) {
            efi().print("Theos: this computer will now start Theos from its own disk (the stick isn't needed)\n");
        }
    }
}
