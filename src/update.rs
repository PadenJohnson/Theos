//! Updating an installed Theos from a USB drive: a newly written Theos stick, or any USB
//! drive with the Theos files (the `boot` folder from `dist\theos-usb`) copied onto it.
//!
//! Only the kernel (`boot/kernel` in the boot partition) is replaced. Photos, documents and
//! settings live in Theos storage and aren't touched. The new kernel is written next to the
//! old one, read back and compared, and then the directory entry is switched over in one
//! sector write, so a power cut leaves either the old or the new kernel, never neither.
//! The kernel it replaces is kept beside it as `boot/lastgood`, and `boot/starts.txt` says
//! a new one is on trial: if the new one doesn't reach the desktop, the boot loader goes
//! back to the one before by itself (`starts.rs`).
//! (The boot loader itself stays: a new boot loader would need reinstalling. With Secure Boot
//! it starts only kernels signed with its key, so a kernel signed with another key is refused.)

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::fs::{self, part};
use crate::library::Storage;
use crate::usb::Usb;

/// A kernel's build (commit) and commit time, and its version and build number (empty and
/// 0 for a kernel from before versions, 19 December 2026).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Build {
    pub id: String,
    pub time: u64,
    pub version: String,
    pub number: u32,
}

impl Build {
    pub fn current() -> Build {
        Build { id: String::from(crate::stamp::build()), time: crate::stamp::build_time(), version: String::from(crate::stamp::version()), number: crate::stamp::build_number() }
    }

    /// "0.9, build 1342 (2026-12-19)"; for an older kernel "a93a5c0 (2026-11-20)".
    pub fn label(&self) -> String {
        let name = if self.version.is_empty() { self.id.clone() } else { format!("{}, build {}", self.version, self.number) };
        if self.time == 0 {
            return name;
        }
        let (y, m, d) = crate::doc::sheet::date_parts(self.time as f64 / 86400.0 + 25569.0);
        format!("{} ({}-{:02}-{:02})", name, y, m, d)
    }
}

/// A Theos kernel found on a USB drive.
#[derive(Clone)]
pub struct Candidate {
    pub label: String,
    pub build: Build,
}

/// The build marker inside a kernel file, if it is a Theos kernel.
pub fn kernel_build(data: &[u8]) -> Option<Build> {
    if data.len() < 64 || &data[..4] != b"\x7FELF" {
        return None;
    }
    // What follows a mark, up to its `;`, as a name and a number. (The first that says so: a
    // kernel may have the mark's letters by themselves too, as this function does.)
    let said = |tag: &[u8]| {
        data.windows(tag.len()).enumerate().filter(|(_, w)| *w == tag).find_map(|(at, _)| {
            let rest = &data[at + tag.len()..];
            let end = rest.iter().take(80).position(|&b| b == b';')?;
            let (name, number) = core::str::from_utf8(&rest[..end]).ok()?.rsplit_once(':')?;
            Some((String::from(name), number.parse::<u64>().ok()?))
        })
    };
    // (Its mark, or the mark kernels had before 16 December 2026, under Theos's old name:
    // see `stamp::KERNEL_MARK_OLD`.)
    let (id, time) = said(b"THEOS-KERNEL:").or_else(|| said(b"SOLON-KERNEL:"))?;
    // (Its version and build number, where it's a kernel from 0.9 on.)
    let (version, number) = said(b"THEOS-VERSION:").unwrap_or((String::new(), 0));
    Some(Build { id, time, version, number: number as u32 })
}

/// Whether a kernel file runs on this kind of processor (its ELF header's machine: a PC's
/// 64-bit x86 or a Raspberry Pi's 64-bit ARM), so a PC stick never updates a Pi or the other way.
fn for_this_processor(data: &[u8]) -> bool {
    const MACHINE: u16 = if cfg!(target_arch = "aarch64") { 0xB7 } else { 0x3E };
    data.len() > 20 && data[..4] == *b"\x7fELF" && u16::from_le_bytes([data[18], data[19]]) == MACHINE
}

/// Look for Theos kernels on the plugged-in USB drives (not phones).
pub fn find(usb: &mut Usb) -> Vec<(Candidate, Vec<u8>)> {
    let mut out = Vec::new();
    for s in usb.sources().into_iter().filter(|s| !s.phone) {
        let Some(root) = usb.source_root(s.drive, s.vol) else { continue };
        let Ok(top) = usb.list(s.drive, s.vol, &root) else { continue };
        let Some(boot) = top.into_iter().find(|e| e.is_dir && e.name.eq_ignore_ascii_case("boot")) else { continue };
        let Ok(files) = usb.list(s.drive, s.vol, &boot) else { continue };
        let Some(k) = files.into_iter().find(|e| !e.is_dir && e.name.eq_ignore_ascii_case("kernel") && e.size <= fs::MAX_FILE) else { continue };
        let Ok(data) = usb.read_file(s.drive, s.vol, &k) else { continue };
        if !for_this_processor(&data) {
            kprintln!("update: the Theos on \"{}\" is for another kind of computer (PC or Raspberry Pi); left alone", s.label);
            continue;
        }
        if let Some(build) = kernel_build(&data) {
            kprintln!("update: Theos {} on \"{}\"", build.label(), s.label);
            out.push((Candidate { label: s.label, build }, data));
        }
    }
    out
}

/// Replace the kernel in the boot partition of internal disk `disk` with `data`.
pub fn apply(storage: &mut Storage, disk: usize, data: &[u8]) -> Result<(), String> {
    crate::display::forget_boot_volume();
    if kernel_build(data).is_none() {
        return Err(String::from("That file isn't a Theos kernel"));
    }
    let total = storage.disk_info(disk).ok_or("disk not found")?.1;
    let r = storage.with_disk(disk, |dev| -> Result<(), String> {
        let g = part::read_gpt(dev, total).ok_or("the disk's partition table can't be read")?;
        let (_, first, last) = part::esp(&g).ok_or("the disk has no boot partition")?;
        let mut vol = fs::mount(dev, first, last - first + 1).ok_or("the boot partition can't be read")?;
        vol.enable_writes(dev).map_err(|e| e.message())?;
        let root = vol.root();
        let boot = vol.find(dev, &root, "boot").map_err(|e| e.message())?.filter(|e| e.is_dir).ok_or("the boot partition has no boot folder")?;
        // With Secure Boot on, this disk's boot loader starts only kernels signed with the key
        // it carries: a kernel signed with another would leave the computer unable to start.
        if let Some(key) = loader_key(&mut vol, dev) {
            if !crate::signed::signed_by(data, &key) {
                return Err(String::from("This version of Theos was signed by someone other than the maker of the Theos on this computer, so it might not start with Secure Boot on. Install it instead of updating."));
            }
        }
        // A leftover from an update that stopped part way.
        let _ = vol.fat_delete(dev, &boot, "kernel.new");
        let staged = vol.create_file(dev, &boot, "kernel.new", data).map_err(|e| format!("writing the new version: {}", e.message()))?;
        if vol.read_file(dev, &staged).map_err(|e| e.message())? != data {
            let _ = vol.fat_delete(dev, &boot, "kernel.new");
            return Err(String::from("the new version didn't read back correctly"));
        }
        // The kernel that's there now, kept as the one to go back to, if it has reached the
        // desktop from this disk (`starts.txt` says good, or there's none: no update put it
        // there). One that was itself still on trial isn't kept: the one before it stays.
        let proven = !crate::starts::read(&mut vol, dev, &boot)?.is_some_and(|t| crate::starts::unproven(&t));
        let kept = if proven {
            let _ = vol.fat_delete(dev, &boot, "lastgood");
            let old = vol.find(dev, &boot, "kernel").map_err(|e| e.message())?.ok_or("the kernel is missing")?;
            let old_data = vol.read_file(dev, &old).map_err(|e| e.message())?;
            match vol.create_file(dev, &boot, "lastgood", &old_data) {
                Ok(f) if vol.read_file(dev, &f).is_ok_and(|d| d == old_data) => true,
                r => {
                    // (No room for two, or it didn't read back: then there's nothing to go
                    // back to, and the new one is started as updates always were.)
                    let _ = vol.fat_delete(dev, &boot, "lastgood");
                    kprintln!(
                        "update: the version before couldn't be kept beside the new one ({})",
                        match r.err() {
                            Some(crate::fs::FsError::Full) => "there's no room for both on the boot partition",
                            Some(e) => e.message(),
                            None => "it didn't read back",
                        }
                    );
                    false
                }
            }
        } else {
            vol.find(dev, &boot, "lastgood").map_err(|e| e.message())?.is_some()
        };
        // (Said before the switch: until then it's the old kernel that's counted as new,
        // which does no harm.)
        if kept {
            if let Err(e) = crate::starts::write(&mut vol, dev, &boot, crate::starts::NEW) {
                kprintln!("update: couldn't note that a new version is on trial ({})", e);
            }
        }
        vol.fat_swap_in(dev, &boot, "kernel", "kernel.new").map_err(|e| format!("switching to the new version: {}", e.message()))?;
        let now = vol.find(dev, &boot, "kernel").map_err(|e| e.message())?.ok_or("the kernel is missing")?;
        if vol.read_file(dev, &now).map_err(|e| e.message())? != data {
            return Err(String::from("the switched kernel doesn't match"));
        }
        Ok(())
    });
    match r {
        Some(Ok(())) => {
            kprintln!("update: kernel replaced on disk {} ({} bytes)", disk, data.len());
            Ok(())
        }
        Some(Err(e)) => Err(e),
        None => Err(String::from("disk not found")),
    }
}

/// Boot option "selftest=update": the Theos on the first of the computer's own disks is
/// updated with its own kernel (the same bytes, which is all an update's keeping and
/// noting need), and what its boot folder holds before and after is said: the kernel, the
/// one before, and what `starts.txt` says.
pub fn self_test(storage: &mut Storage) {
    let look = |storage: &mut Storage, when: &str| -> Option<Vec<u8>> {
        let total = storage.disk_info(0)?.1;
        storage.with_disk(0, |dev| {
            let g = part::read_gpt(dev, total)?;
            let (_, first, last) = part::esp(&g)?;
            let mut vol = fs::mount(dev, first, last - first + 1)?;
            let boot = crate::starts::boot_dir(&mut vol, dev).ok()?;
            let size = |vol: &mut fs::Volume, dev: &mut dyn fs::BlockDev, name: &str| vol.find(dev, &boot, name).ok().flatten().map(|e| e.size);
            let (k, l) = (size(&mut vol, dev, "kernel"), size(&mut vol, dev, "lastgood"));
            let says = crate::starts::read(&mut vol, dev, &boot).ok().flatten().map(|t| String::from_utf8_lossy(&t).lines().next().unwrap_or("").into());
            kprintln!("selftest: update {}: kernel {:?} bytes, lastgood {:?} bytes, starts.txt {:?}", when, k, l, says as Option<String>);
            let f = vol.find(dev, &boot, "kernel").ok().flatten()?;
            vol.read_file(dev, &f).ok()
        })?
    };
    let Some(data) = look(storage, "before") else {
        kprintln!("selftest: update FAILED: no Theos on the first disk");
        return;
    };
    match apply(storage, 0, &data) {
        Ok(()) => {
            let same = look(storage, "after").is_some_and(|d| d == data);
            kprintln!("selftest: update {}", if same { "PASSED" } else { "FAILED: the kernel there isn't the one written" });
        }
        Err(e) => kprintln!("selftest: update FAILED: {}", e),
    }
}

/// The kernel-signing key the boot loader on this boot partition carries (Theos's own loader:
/// EFI/BOOT/grubx64.efi behind shim, or BOOTX64.EFI / BOOTAA64.EFI), if it has one.
fn loader_key(vol: &mut fs::Volume, dev: &mut dyn fs::BlockDev) -> Option<[u8; 32]> {
    let root = vol.root();
    let efi = vol.find(dev, &root, "EFI").ok()??;
    let boot = vol.find(dev, &efi, "BOOT").ok()??;
    for name in ["grubx64.efi", "BOOTX64.EFI", "BOOTAA64.EFI"] {
        let Some(f) = vol.find(dev, &boot, name).ok().flatten() else { continue };
        if f.size > 8 * 1024 * 1024 {
            continue;
        }
        if let Some(k) = vol.read_file(dev, &f).ok().and_then(|d| crate::signed::loader_key(&d)) {
            return Some(k);
        }
    }
    None
}
