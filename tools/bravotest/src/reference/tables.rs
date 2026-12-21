//! What the firmware's ACPI tables say, as Theos's kernel read them in Rust (`src/firmware.rs`,
//! until 20 December 2026), kept here to hold the Bravo part (`src/parts/tables.bravo`)
//! against. Memory isn't read here: each function takes the table's bytes (and `find`'s walk
//! is split into the RSDP, the length check and the root table's pointers).

fn rd16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn rd32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn rd64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// `find`: where the root table is, from the RSDP's 36 bytes, and whether it's the XSDT.
pub fn root(r: &[u8]) -> Option<(u64, bool)> {
    if &r[0..8] != b"RSD PTR " {
        return None;
    }
    Some(if r[15] >= 2 && rd64(r, 24) != 0 { (rd64(r, 24), true) } else { (rd32(r, 16) as u64, false) })
}

/// `table_at`: a table's length from its header, if it's worth reading.
pub fn length(head: &[u8]) -> Option<usize> {
    let len = rd32(head, 4) as usize;
    (36..16 << 20).contains(&len).then_some(len)
}

/// `find`: the root table's pointers.
pub fn pointers(t: &[u8], wide: bool) -> Vec<u64> {
    let step = if wide { 8 } else { 4 };
    let mut out = Vec::new();
    let mut o = 36;
    while o + step <= t.len() {
        out.push(if wide { rd64(t, o) } else { rd32(t, o) as u64 });
        o += step;
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub struct IoApic {
    pub id: u8,
    pub addr: u64,
    pub gsi_base: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Override {
    pub irq: u8,
    pub gsi: u32,
    pub flags: u16,
}

pub fn ioapics(m: &[u8]) -> (Vec<IoApic>, Vec<Override>, bool) {
    let (mut apics, mut overrides) = (Vec::new(), Vec::new());
    let pcat = m.len() >= 44 && rd32(m, 40) & 1 != 0;
    let mut o = 44;
    while o + 2 <= m.len() {
        let (kind, len) = (m[o], m[o + 1] as usize);
        if len < 2 || o + len > m.len() {
            break;
        }
        match kind {
            1 if len >= 12 => apics.push(IoApic { id: m[o + 2], addr: rd32(m, o + 4) as u64, gsi_base: rd32(m, o + 8) }),
            2 if len >= 10 && m[o + 2] == 0 => overrides.push(Override { irq: m[o + 3], gsi: rd32(m, o + 4), flags: rd16(m, o + 8) }),
            _ => {}
        }
        o += len;
    }
    (apics, overrides, pcat)
}

pub fn local_apics(m: &[u8]) -> Vec<u32> {
    let mut ids = Vec::new();
    let mut o = 44;
    while o + 2 <= m.len() {
        let (kind, len) = (m[o], m[o + 1] as usize);
        if len < 2 || o + len > m.len() {
            break;
        }
        let id = match kind {
            0 if len >= 8 && rd32(m, o + 4) & 1 != 0 => Some(m[o + 3] as u32),
            9 if len >= 16 && rd32(m, o + 8) & 1 != 0 => Some(rd32(m, o + 4)),
            _ => None,
        };
        if let Some(id) = id.filter(|i| !ids.contains(i)) {
            ids.push(id);
        }
        o += len;
    }
    ids
}

pub fn isa_route(overrides: &[Override], irq: u8) -> (u32, u16) {
    overrides.iter().find(|o| o.irq == irq).map_or((irq as u32, 0), |o| (o.gsi, o.flags))
}

pub fn hpet(t: &[u8]) -> Option<u64> {
    (t.len() >= 56 && t[40] == 0).then(|| rd64(t, 44)).filter(|&a| a != 0)
}

pub fn pm_timer(f: &[u8]) -> Option<(u64, bool, bool)> {
    let wide = f.len() > 116 && rd32(f, 112) & (1 << 8) != 0;
    if f.len() >= 220 && rd64(f, 212) != 0 {
        match f[208] {
            0 => return Some((rd64(f, 212), true, wide)),
            1 => return Some((rd64(f, 212), false, wide)),
            _ => {}
        }
    }
    (f.len() >= 80 && rd32(f, 76) != 0).then(|| (rd32(f, 76) as u64, false, wide))
}

pub fn gic(m: &[u8]) -> Option<(u64, u64, u8)> {
    let (mut gicd, mut gicc, mut ver) = (0u64, 0u64, 2u8);
    let mut o = 44;
    while o + 2 <= m.len() {
        let (kind, len) = (m[o], m[o + 1] as usize);
        if len < 2 || o + len > m.len() {
            break;
        }
        match kind {
            0x0B if len >= 76 && gicc == 0 => gicc = rd64(m, o + 32),
            0x0C if len >= 24 => {
                gicd = rd64(m, o + 8);
                if m[o + 20] != 0 {
                    ver = m[o + 20];
                }
            }
            _ => {}
        }
        o += len;
    }
    (gicd != 0).then_some((gicd, gicc, ver))
}

pub fn cpu_count(m: &[u8]) -> usize {
    let mut n = 0;
    let mut o = 44;
    while o + 2 <= m.len() {
        let (kind, len) = (m[o], m[o + 1] as usize);
        if len < 2 || o + len > m.len() {
            break;
        }
        if kind == 0x0B && len >= 16 && rd32(m, o + 12) & 1 != 0 {
            n += 1;
        }
        o += len;
    }
    n.max(1)
}

pub fn ecam(m: &[u8]) -> Vec<(u64, u16, u8, u8)> {
    let mut v = Vec::new();
    let mut o = 44;
    while o + 16 <= m.len() {
        v.push((rd64(m, o), rd16(m, o + 8), m[o + 10], m[o + 11]));
        o += 16;
    }
    v
}

pub fn uart(s: &[u8]) -> Option<(u64, u8)> {
    if s.len() < 52 {
        return None;
    }
    let base = rd64(s, 44);
    (base != 0).then_some((base, s[36]))
}

pub fn psci_hvc(f: &[u8]) -> bool {
    f.len() > 130 && rd16(f, 129) & 2 != 0
}

/// `dsdt`: the DSDT's place from the FADT (0: none).
pub fn dsdt_place(f: &[u8]) -> u64 {
    let x = if f.len() >= 148 { u64::from_le_bytes(f[140..148].try_into().unwrap()) } else { 0 };
    if x != 0 {
        x
    } else {
        rd32(f, 40) as u64
    }
}

pub fn raspberry_pi4(t: &[u8]) -> bool {
    t.len() >= 24 && &t[10..16] == b"RPIFDN" && (&t[16..24] == b"RPI4XHCI" || &t[16..24] == b"RPI4PCIE")
}

pub fn raspberry_pi5(t: &[u8]) -> bool {
    t.len() >= 24 && &t[10..16] == b"RPIFDN" && &t[16..20] == b"RPI5"
}

/// `rp1_base`'s look in the DSDT.
pub fn rp1_place(d: &[u8]) -> Option<u64> {
    d.windows(14).find(|w| w[0] == 0x08 && &w[1..5] == b"PBAR" && w[5] == 0x0E).map(|w| u64::from_le_bytes(w[6..14].try_into().unwrap()))
}
