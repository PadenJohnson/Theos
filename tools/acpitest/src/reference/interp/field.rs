//! Fields: the named bits of an operation region (memory, I/O ports, PCI configuration
//! space, the embedded controller), read and written a unit at a time; and bits of buffers.

use alloc::vec;
use alloc::vec::Vec;

use super::run::Aml;
use super::value::*;
use super::{Error, Host};

/// Bytes an access takes. "Any" picks the smallest unit that holds the whole field, as
/// ACPICA does (within the region's length).
pub fn width(access: u8, bit: usize, bits: usize, region_len: u64) -> usize {
    match access {
        1 | 5 => 1,
        2 => 2,
        3 => 4,
        4 => 8,
        _ => {
            let mut best = 1;
            for w in [1usize, 2, 4, 8] {
                if region_len != u64::MAX && w as u64 > region_len.max(1) {
                    break;
                }
                best = w;
                let ub = w * 8;
                if bits > 0 && bit / ub == (bit + bits - 1) / ub {
                    return w;
                }
            }
            best
        }
    }
}

/// `bits` bits of `b` from bit `bit`, as bytes (little-endian).
pub fn get_bits(b: &[u8], bit: usize, bits: usize) -> Vec<u8> {
    let mut out = vec![0u8; bits.div_ceil(8)];
    for k in 0..bits {
        let s = bit + k;
        if s / 8 < b.len() && b[s / 8] >> (s % 8) & 1 != 0 {
            out[k / 8] |= 1 << (k % 8);
        }
    }
    out
}

/// Put `bits` bits of `src` into `b` from bit `bit`.
pub fn put_bits(b: &mut [u8], bit: usize, bits: usize, src: &[u8]) {
    for k in 0..bits {
        let s = bit + k;
        if s / 8 >= b.len() {
            break;
        }
        let on = k / 8 < src.len() && src[k / 8] >> (k % 8) & 1 != 0;
        if on {
            b[s / 8] |= 1 << (s % 8);
        } else {
            b[s / 8] &= !(1 << (s % 8));
        }
    }
}

/// The PCI function a PCI_Config region belongs to: its device's `_ADR`, on the bus its host
/// bridge's `_BBN` gives (and through each bridge between, by its secondary bus number).
fn pci_of<H: Host>(a: &Aml<H>, r: &Region) -> Result<(u16, u8, u8, u8), Error> {
    if let Some(p) = r.pci.get() {
        return Ok(p);
    }
    let get = |path: &[[u8; 4]], what: &[u8; 4]| -> Option<u64> {
        let mut p = path.to_vec();
        p.push(*what);
        match a.value_at(&p, Vec::new()) {
            Ok(Some(Value::Integer(v))) => Some(v),
            _ => None,
        }
    };
    // The host bridge: the outermost device with a _BBN or a PCI root's _HID, else the
    // first device under \_SB.
    let path = &r.scope;
    let mut root = None;
    for k in 1..=path.len() {
        if get(&path[..k], b"_BBN").is_some() || get(&path[..k], b"_HID").is_some_and(|h| h == 0x030A_D041 || h == 0x080A_D041) {
            root = Some(k);
            break;
        }
    }
    let root = root.unwrap_or(2.min(path.len()));
    let mut bus = get(&path[..root], b"_BBN").unwrap_or(0) as u8;
    let seg = get(&path[..root], b"_SEG").unwrap_or(0) as u16;
    // Each bridge on the way: its secondary bus.
    for k in root + 1..path.len() {
        let Some(adr) = get(&path[..k], b"_ADR") else { continue };
        let (d, f) = ((adr >> 16) as u8, adr as u8);
        let sec = a.host.read_pci(seg, bus, d, f, 0x19, 1) as u8;
        if sec != 0 && sec != 0xFF {
            bus = sec;
        }
    }
    let adr = get(path, b"_ADR").unwrap_or(0);
    let p = (seg, bus, (adr >> 16) as u8, adr as u8);
    r.pci.set(Some(p));
    Ok(p)
}

fn region_access<H: Host>(a: &Aml<H>, r: &Region, off: u64, bytes: usize, write: Option<u64>) -> Result<u64, Error> {
    let at = r.base.wrapping_add(off);
    match r.space {
        0 => Ok(match write {
            Some(v) => {
                a.host.write_mem(at, bytes, v);
                0
            }
            None => a.host.read_mem(at, bytes),
        }),
        1 => Ok(match write {
            Some(v) => {
                a.host.write_io(at as u16, bytes, v);
                0
            }
            None => a.host.read_io(at as u16, bytes),
        }),
        2 => {
            let (s, b, d, f) = pci_of(a, r)?;
            Ok(match write {
                Some(v) => {
                    a.host.write_pci(s, b, d, f, at as u16, bytes, v);
                    0
                }
                None => a.host.read_pci(s, b, d, f, at as u16, bytes),
            })
        }
        s if a.connected(s) => a.host.region(s, at, bytes, write),
        s => Err(Error::NoHandler(s)),
    }
}

fn region_of(o: &Obj) -> Result<alloc::rc::Rc<Region>, Error> {
    match &*o.borrow() {
        Value::Region(r) => Ok(r.clone()),
        v => Err(Error::Type("an operation region", kind(v))),
    }
}

/// One unit of a field's holder: at byte `off` (aligned to the unit), `bytes` long.
fn unit<H: Host>(a: &Aml<H>, fl: &Field, off: u64, write: Option<u64>) -> Result<u64, Error> {
    let bytes = fl.width;
    match &fl.holder {
        Holder::Region(r) => region_access(a, &*region_of(r)?, off, bytes, write),
        Holder::Bank { region, bank, value } => {
            a.store_into(bank, Value::Integer(*value))?;
            region_access(a, &*region_of(region)?, off, bytes, write)
        }
        Holder::Index { index, data } => {
            a.store_into(index, Value::Integer(off))?;
            match write {
                Some(v) => {
                    a.store_into(data, Value::Integer(v))?;
                    Ok(0)
                }
                None => to_int(&a.read(data)?, true),
            }
        }
    }
}

pub fn read<H: Host>(a: &Aml<H>, fl: &Field) -> Result<Value, Error> {
    let ub = fl.width * 8;
    let mut out = vec![0u8; fl.bits.div_ceil(8).max(1)];
    if fl.bits > 0 {
        for u in fl.bit / ub..=(fl.bit + fl.bits - 1) / ub {
            let v = unit(a, fl, (u * fl.width) as u64, None)?;
            let (lo, hi) = ((u * ub).max(fl.bit), ((u + 1) * ub).min(fl.bit + fl.bits));
            for b in lo..hi {
                if v >> (b - u * ub) & 1 != 0 {
                    let k = b - fl.bit;
                    out[k / 8] |= 1 << (k % 8);
                }
            }
        }
    }
    Ok(if fl.bits <= if a.wide() { 64 } else { 32 } {
        Value::Integer(out.iter().take(8).rev().fold(0u64, |x, &b| x << 8 | b as u64))
    } else {
        Value::Buffer(out)
    })
}

pub fn write<H: Host>(a: &Aml<H>, fl: &Field, v: &Value) -> Result<(), Error> {
    let src = match v {
        Value::Buffer(_) | Value::String(_) => to_buf(v, a.wide())?,
        _ => to_int(v, a.wide())?.to_le_bytes().to_vec(),
    };
    let ub = fl.width * 8;
    if fl.bits == 0 {
        return Ok(());
    }
    for u in fl.bit / ub..=(fl.bit + fl.bits - 1) / ub {
        let (lo, hi) = ((u * ub).max(fl.bit), ((u + 1) * ub).min(fl.bit + fl.bits));
        let whole = lo == u * ub && hi == (u + 1) * ub;
        let mut w = if whole {
            0
        } else {
            match fl.update {
                1 => u64::MAX,
                2 => 0,
                _ => unit(a, fl, (u * fl.width) as u64, None)?,
            }
        };
        for b in lo..hi {
            let k = b - fl.bit;
            let on = k / 8 < src.len() && src[k / 8] >> (k % 8) & 1 != 0;
            let s = b - u * ub;
            if on {
                w |= 1 << s;
            } else {
                w &= !(1 << s);
            }
        }
        if ub < 64 {
            w &= (1u64 << ub) - 1;
        }
        unit(a, fl, (u * fl.width) as u64, Some(w))?;
    }
    Ok(())
}
