//! Partition tables: what's on a drive, and the few changes Theos makes to a table. The
//! tables are read, and each change worked out whole before anything is written, by the
//! kernel's part `parts/partitions.bravo`; here the drive is first looked at for being one
//! volume with no table, and a change's writes are carried out in the order the part gives.

use alloc::vec;
use alloc::vec::Vec;

use super::{exfat, ext4, fat, told, BlockDev, FsError};
use crate::parts::{ask_values, Value};

fn ask(dev: &mut dyn BlockDev, total: u64, function: &str, more: Vec<Value>) -> Result<Value, FsError> {
    let mut args = vec![Value::Whole(total as i64), Value::Whole(dev.block_size() as i64)];
    args.extend(more);
    told::of_drive("partitions", function, args, dev)
}

/// Pairs of a first block and how many, as the part gives them.
fn pairs(v: &Value) -> Vec<(u64, u64)> {
    v.items().chunks_exact(2).map(|p| (p[0].whole() as u64, p[1].whole() as u64)).collect()
}

fn asked_of(function: &str, args: Vec<Value>) -> Vec<(u64, u64)> {
    ask_values("partitions", function, args).map_or(Vec::new(), |v| pairs(&v))
}

/// (first block, block count) of each partition worth trying to mount.
pub fn partitions(dev: &mut dyn BlockDev, total: u64) -> Vec<(u64, u64)> {
    let mut b0 = vec![0u8; dev.block_size()];
    if dev.read_blocks(0, &mut b0).is_err() {
        return Vec::new();
    }
    // One volume from block 0 on, with no table: many USB sticks and cards (BitLocker's
    // too), a CD or DVD or an .iso image written to a stick (its table, if any, is there
    // only so PCs boot from it), and a drive formatted whole on Linux or a Mac.
    let one = exfat::is_exfat(&b0)
        || fat::is_fat(&b0)
        || told::is_its("ntfs", false, dev, 0)
        || b0.get(3..11) == Some(b"-FVE-FS-")
        || told::is_its("iso", true, dev, 0)
        || told::is_its("udf", true, dev, 0)
        || b0.get(510..512) != Some(&[0x55, 0xAA]) && (super::head_2k(dev, 0).is_some_and(|h| ext4::is_ext(&h[1024..2048])) || told::is_its("mac", false, dev, 0));
    if one {
        return vec![(0, total)];
    }
    ask(dev, total, "partitions", Vec::new()).map_or(Vec::new(), |v| pairs(&v))
}

/// A GPT table, as the part keeps it.
pub struct Gpt(Value);

pub fn read_gpt(dev: &mut dyn BlockDev, total: u64) -> Option<Gpt> {
    ask(dev, total, "read_gpt", Vec::new()).ok().filter(|g| !matches!(g, Value::Nothing)).map(Gpt)
}

impl Gpt {
    /// Its sums are right (a table whose aren't is never changed).
    pub fn is_valid(&self) -> bool {
        self.0.field(7).is_some_and(Value::truth)
    }

    /// The partitions that hold someone's files (Windows', Linux's and the Mac's).
    pub fn files_partitions(&self) -> Vec<(u64, u64)> {
        asked_of("files_partitions", vec![self.0.clone()])
    }
}

/// What's on a disk, for deciding whether Theos can make room for its library. (Nothing, when
/// that can't be told: then it's no blank disk, and none of its room is free.)
pub struct Layout(Value);

pub fn layout(dev: &mut dyn BlockDev, total: u64) -> Layout {
    Layout(ask(dev, total, "layout", Vec::new()).unwrap_or(Value::Nothing))
}

impl Layout {
    /// No partition table and nothing recognisable at the start: safe to set up.
    pub fn is_blank(&self) -> bool {
        self.0.field(0).map(Value::whole) == Some(0)
    }

    pub fn gpt(&self) -> Option<Gpt> {
        self.0.field(1).filter(|g| !matches!(g, Value::Nothing)).map(|g| Gpt(g.clone()))
    }
}

/// Largest free region, aligned to 1 MiB: (first block, block count).
/// `min_start`: nothing before this block is used (see `boot_stick_min_start`).
pub fn largest_free(layout: &Layout, total: u64, bs: usize, min_start: u64) -> Option<(u64, u64)> {
    asked_of("largest_free", vec![layout.0.clone(), Value::Whole(total as i64), Value::Whole(bs as i64), Value::Whole(min_start as i64)]).first().copied()
}

/// A change carried out: each of its writes in turn (or why there's none), then the drive
/// told to keep them. Gives back the partition it made.
fn carry_out(dev: &mut dyn BlockDev, plan: Result<Value, FsError>) -> Result<(u64, u64), FsError> {
    let plan = plan?;
    match plan.field(0).map_or("damaged", Value::text) {
        "" => {}
        "full" => return Err(FsError::Full),
        "unread" => return Err(FsError::Io),
        _ => return Err(FsError::Corrupt),
    }
    for w in plan.field(1).map_or(&[][..], Value::items) {
        let (Some(block), Some(bytes)) = (w.field(0), w.field(1)) else { return Err(FsError::Corrupt) };
        dev.write_blocks(block.whole() as u64, bytes.bytes())?;
    }
    dev.flush()?;
    let n = |k| plan.field(k).map_or(0, |v: &Value| v.whole() as u64);
    Ok((n(2), n(3)))
}

fn bytes(b: &[u8]) -> Value {
    Value::of_bytes(b.to_vec())
}

/// Create the Theos library partition in the largest free region. Existing partitions are
/// never moved, resized or rewritten. Returns (first block, block count).
pub fn create_theos_partition(dev: &mut dyn BlockDev, total: u64, unique: [u8; 16], min_start: u64) -> Result<(u64, u64), FsError> {
    let plan = ask(dev, total, "made_for_theos", vec![bytes(&unique), Value::Whole(min_start as i64)]);
    let (first, len) = carry_out(dev, plan)?;
    kprintln!("part: created Theos partition at block {} ({} blocks)", first, len);
    Ok((first, len))
}

/// A disk image written to a bigger stick has its backup GPT in the middle of the stick.
/// Move the backup to the real end and widen the usable area (partitions are untouched).
/// Returns true if the table was changed.
pub fn grow_gpt(dev: &mut dyn BlockDev, total: u64) -> Result<bool, FsError> {
    let plan = ask(dev, total, "grown", Vec::new())?;
    if plan.field(0).map(Value::text) == Some("nothing") {
        return Ok(false);
    }
    carry_out(dev, Ok(plan))?;
    kprintln!("part: partition table grown to the full disk ({} blocks)", total);
    Ok(true)
}

/// Theos library partitions on a disk: (first block, block count).
pub fn theos_partitions(dev: &mut dyn BlockDev, total: u64) -> Vec<(u64, u64)> {
    ask(dev, total, "theos_partitions", Vec::new()).map_or(Vec::new(), |v| pairs(&v))
}

/// The first block Theos may use on its own boot stick (the boot loader for old PCs keeps
/// part of itself just past the boot partition).
pub fn boot_stick_min_start(lay: &Layout, bs: usize) -> u64 {
    ask_values("partitions", "past_boot", vec![lay.0.clone(), Value::Whole(bs as i64)]).map_or(0, |v| v.whole() as u64)
}

/// Erase a (USB) drive's partition table and create one MBR partition covering it,
/// starting at 1 MiB. Returns (first block, block count). Everything on the drive is lost.
pub fn write_single_mbr(dev: &mut dyn BlockDev, total: u64, part_type: u8) -> Result<(u64, u64), FsError> {
    let plan = ask(dev, total, "one_partition", vec![Value::Whole(part_type as i64)]);
    carry_out(dev, plan)
}

/// The boot (EFI system) partition: (slot, first block, last block).
pub fn esp(g: &Gpt) -> Option<(usize, u64, u64)> {
    let v = ask_values("partitions", "boot_partition", vec![g.0.clone()])?;
    let [slot, first, last] = v.items() else { return None };
    Some((slot.whole() as usize, first.whole() as u64, last.whole() as u64))
}

/// Installer: after the boot area of Theos's stick has been copied onto an internal disk,
/// give the disk its own partition table, of the stick's shape and with only the boot
/// partition, spanning the whole disk, with new IDs.
pub fn install_table(dev: &mut dyn BlockDev, total: u64, stick: &Gpt, esp_slot: usize, disk_guid: [u8; 16], esp_guid: [u8; 16]) -> Result<(), FsError> {
    let plan = ask(dev, total, "installed", vec![stick.0.clone(), Value::Whole(esp_slot as i64), bytes(&disk_guid), bytes(&esp_guid)]);
    carry_out(dev, plan)?;
    kprintln!("part: install partition table written ({} blocks)", total);
    Ok(())
}

/// A GPT disk's own ID (to tell which disk Theos started from).
pub fn disk_guid(dev: &mut dyn BlockDev, total: u64) -> Option<[u8; 16]> {
    ask_values("partitions", "disk_number", vec![read_gpt(dev, total)?.0]).and_then(|v| v.bytes().try_into().ok())
}
