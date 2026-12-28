//! The chip, pretended: registers that read back what's written, video memory through the
//! BAR0 window, and a model of the display engine's core channel (see main.rs).

use std::cell::RefCell;
use std::collections::HashMap;

/// The chip's registers: they read back what was written, except where the pretend
/// display engine (`chip`, if there's one) answers.
pub struct Bar0 {
    pub regs: RefCell<HashMap<u32, u32>>,
    pub writes: RefCell<u32>,
    pub chip: RefCell<Option<Chip>>,
}
impl Bar0 {
    pub fn plain() -> Bar0 {
        Bar0 { regs: Default::default(), writes: Default::default(), chip: RefCell::new(None) }
    }
    /// (As Theos's own: where the registers are, and the registers at such a place again;
    /// here there's no such place, and what's reached later is nothing.)
    pub fn place(&self) -> u64 {
        1
    }
    pub fn at(_base: u64) -> Bar0 {
        Bar0::plain()
    }
    pub fn rd(&self, off: u32) -> u32 {
        let off = off & !3;
        if let Some(c) = self.chip.borrow().as_ref() {
            if let Some(v) = c.rd(&self.regs.borrow(), off) {
                return v;
            }
        }
        *self.regs.borrow().get(&off).unwrap_or(&0)
    }
    pub fn wr(&self, off: u32, v: u32) {
        let off = off & !3;
        *self.writes.borrow_mut() += 1;
        if let Some(c) = self.chip.borrow_mut().as_mut() {
            if c.wr(&mut self.regs.borrow_mut(), off, v) {
                return;
            }
        }
        self.regs.borrow_mut().insert(off, v);
    }
    pub fn mask(&self, off: u32, mask: u32, val: u32) -> u32 {
        let t = self.rd(off);
        self.wr(off, (t & !mask) | val);
        t
    }
    pub fn rd8(&self, off: u32) -> u8 {
        (self.rd(off) >> ((off & 3) * 8)) as u8
    }
    pub fn wr8(&self, off: u32, v: u8) {
        let s = (off & 3) * 8;
        let t = self.rd(off);
        self.wr(off, (t & !(0xff << s)) | (v as u32) << s);
    }
}
pub fn udelay(_: u64) {}
pub fn mdelay(_: u64) {}
pub fn dpcd(_: &Bar0, _: u8, _: u32, _: usize) -> Result<Vec<u8>, &'static str> {
    Err("none")
}
pub fn dpcd_write(_: &Bar0, _: u8, _: u32, _: &[u8]) -> Result<(), &'static str> {
    Err("none")
}
pub fn poll_ms(r: &Bar0, _tries: u32, _ms: u64, mut f: impl FnMut(&Bar0) -> bool) -> bool {
    (0..1000).any(|_| f(r))
}
pub fn parse_edid(_: &[u8]) -> (Option<String>, Option<(u32, u32, u32)>) {
    (None, None)
}
/// Video memory through the BAR0 window, as src/nvidia/mod.rs has them.
pub fn vram_read(r: &Bar0, addr: u64, len: usize) -> Vec<u8> {
    let saved = r.rd(0x001700);
    let mut out = Vec::with_capacity(len);
    let mut at = addr;
    while out.len() < len {
        let base = at & !0xffff;
        r.wr(0x001700, (base >> 16) as u32);
        let mut off = (at - base) as u32;
        while off < 0x10_0000 && out.len() < len {
            out.extend_from_slice(&r.rd(0x700000 + off).to_le_bytes());
            off += 4;
        }
        at = base + 0x10_0000;
    }
    r.wr(0x001700, saved);
    out.truncate(len);
    out
}
pub fn vram_write(r: &Bar0, addr: u64, words: &[u32]) {
    let saved = r.rd(0x001700);
    let mut at = addr;
    let mut k = 0;
    while k < words.len() {
        let base = at & !0xffff;
        r.wr(0x001700, (base >> 16) as u32);
        let mut off = (at - base) as u32;
        while off < 0x10_0000 && k < words.len() {
            r.wr(0x700000 + off, words[k]);
            off += 4;
            k += 1;
        }
        at = base + 0x10_0000;
    }
    let _ = r.rd(0x700000);
    r.wr(0x001700, saved);
}

/// The core channel's methods on these chips (class 827D, which takes over 507D's):
/// (first, how far apart for each output or head, how many, words). From nouveau's
/// include/nvhw/class/cl507d.h and cl827d.h.
const METHODS: [(u32, u32, u32, u32); 37] = [
    (0x0080, 0, 1, 1),     // UPDATE
    (0x0084, 0, 1, 1),     // SET_NOTIFIER_CONTROL
    (0x0088, 0, 1, 1),     // SET_CONTEXT_DMA_NOTIFIER
    (0x008c, 0, 1, 1),     // GET_CAPABILITIES
    (0x0400, 0x80, 3, 1),  // DAC_SET_CONTROL
    (0x0404, 0x80, 3, 1),  // DAC_SET_POLARITY
    (0x0600, 0x40, 4, 1),  // SOR_SET_CONTROL
    (0x0700, 0x40, 3, 1),  // PIOR_SET_CONTROL
    (0x0804, 0x400, 2, 1), // HEAD_SET_PIXEL_CLOCK
    (0x0808, 0x400, 2, 1), // HEAD_SET_CONTROL
    (0x0810, 0x400, 2, 1), // HEAD_SET_OVERSCAN_COLOR
    (0x0814, 0x400, 2, 1), // HEAD_SET_RASTER_SIZE
    (0x0818, 0x400, 2, 1), // HEAD_SET_RASTER_SYNC_END
    (0x081c, 0x400, 2, 1), // HEAD_SET_RASTER_BLANK_END
    (0x0820, 0x400, 2, 1), // HEAD_SET_RASTER_BLANK_START
    (0x0824, 0x400, 2, 1), // HEAD_SET_RASTER_VERT_BLANK2
    (0x0828, 0x400, 2, 1), // HEAD_SET_RASTER_VERT_BLANK_DMI
    (0x082c, 0x400, 2, 1), // HEAD_SET_DEFAULT_BASE_COLOR
    (0x0840, 0x400, 2, 1), // HEAD_SET_BASE_LUT_LO
    (0x0844, 0x400, 2, 1), // HEAD_SET_BASE_LUT_HI
    (0x085c, 0x400, 2, 1), // HEAD_SET_CONTEXT_DMA_LUT (827D)
    (0x0860, 0x400, 2, 2), // HEAD_SET_OFFSET (two of them)
    (0x0868, 0x400, 2, 1), // HEAD_SET_SIZE
    (0x086c, 0x400, 2, 1), // HEAD_SET_STORAGE
    (0x0870, 0x400, 2, 1), // HEAD_SET_PARAMS
    (0x0874, 0x400, 2, 2), // HEAD_SET_CONTEXT_DMAS_ISO (two of them)
    (0x0880, 0x400, 2, 1), // HEAD_SET_CONTROL_CURSOR
    (0x0884, 0x400, 2, 1), // HEAD_SET_OFFSET_CURSOR
    (0x089c, 0x400, 2, 1), // HEAD_SET_CONTEXT_DMA_CURSOR (827D)
    (0x08a0, 0x400, 2, 1), // HEAD_SET_DITHER_CONTROL
    (0x08a4, 0x400, 2, 1), // HEAD_SET_CONTROL_OUTPUT_SCALER
    (0x08a8, 0x400, 2, 1), // HEAD_SET_PROCAMP
    (0x08c0, 0x400, 2, 2), // HEAD_SET_VIEWPORT_POINT_IN (two of them)
    (0x08c8, 0x400, 2, 1), // HEAD_SET_VIEWPORT_SIZE_IN
    (0x08d8, 0x400, 2, 1), // HEAD_SET_VIEWPORT_SIZE_OUT
    (0x08dc, 0x400, 2, 1), // HEAD_SET_VIEWPORT_SIZE_OUT_MIN
    (0x0900, 0x400, 2, 2), // HEAD_SET_BASE_CHANNEL_USAGE_BOUNDS, _OVERLAY_USAGE_BOUNDS
];

fn known(m: u32) -> bool {
    METHODS.iter().any(|&(first, apart, many, words)| (0..many).any(|k| (0..words).any(|w| m == first + k * apart + w * 4)))
}

/// What the test asks the pretend chip to get wrong.
#[derive(Clone, Copy, Default)]
pub struct Faults {
    /// The engine reads another page when its buffer is above 4 GiB in the computer's
    /// memory (as the Latitude E6530's did).
    pub host_high: bool,
    /// ...or anywhere in the computer's memory.
    pub host: bool,
    /// ...or in video memory.
    pub vram: bool,
    /// A method the engine refuses though the class has it.
    pub refuse: Option<u32>,
    /// What the engine wants done before it takes an update; until then it refuses each as
    /// "invalid state", code 0x0e (as the Latitude E6530's did on 6 and 7 December, for a
    /// reason still unknown).
    pub needs: Option<Need>,
    /// What a head wants before it keeps a timing it's sent (its pixel clock, raster and
    /// cursor control): until then it keeps everything else and drops those, as the
    /// Latitude E6530's did on 13 and 15 December.
    pub timing: Option<Wants>,
    /// What a head wants before it also keeps where its raster's sync and blanking lie:
    /// until then it keeps its clock and its raster's size and drops those three, and an
    /// update with such a raster is refused as "invalid state", code 0x0e, as the Latitude
    /// E6530's did on 28 December (what it wants there isn't known: these are the things
    /// Theos tries).
    pub sync: Option<Wants>,
    /// Only head 1 keeps a timing at all.
    pub head1: bool,
    /// BAR1 can't be mapped by the chip's big pages at all.
    pub no_big_pages: bool,
}

/// Something a head may want before it keeps its timing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wants {
    /// Every output's power set for normal use (nouveau's last step at start-up).
    Power,
    Cursors,
    /// The display taken from the VGA side.
    VgaGone,
    /// Its pixel clock's PLL set.
    Clock,
    /// Both base channels running.
    Bases,
    /// Something Theos never does.
    Never,
}

/// Something the engine may want before its first update.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Need {
    /// GET_CAPABILITIES, with a notifier to write to.
    Caps,
    /// Both heads' cursor channels running.
    Cursors,
    /// Head 0's base channel allowed (usage bounds "usable").
    Bounds,
    /// ...and the base channel running.
    Base,
    /// Something Theos never does.
    Never,
}

/// Where in video memory, as the BAR0 window and BAR1's 4 KiB pages read it, the engine and
/// BAR1's big pages find the byte they number `off`: inside each 64 KiB the kibibytes change
/// places, the one they number n (0 to 62) being the one numbered 4n mod 63 the other way.
/// As the Latitude E6530's NVS 5200M was found to do on 28 December 2026 (a picture written
/// through the BAR0 window was shown as five copies side by side, their rows mixed).
pub fn engine_order(off: u64) -> u64 {
    let n = off >> 10 & 63;
    let other = if n == 63 { 63 } else { n * 4 % 63 };
    off & !0xfc00 | other << 10
}

/// What the engine ended up showing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lit {
    pub head: u32,
    pub w: u32,
    pub h: u32,
    pub khz: u32,
    pub sor: u32,
    pub protocol: u32,
    pub picture_at: u64,
    pub pitch: u32,
}

/// The pretend chip: video memory, and the display engine's core channel.
#[derive(Default)]
pub struct Chip {
    pub faults: Faults,
    vram: HashMap<u64, Box<[u32; 1024]>>,
    get: u32,
    put: u32,
    /// The method being worked through (its next address, words left).
    mthd: u32,
    left: u32,
    /// Stopped on a refused command until it's acknowledged.
    stopped: bool,
    /// The supervisor request waiting (1 to 3; 0: none).
    stage: u8,
    asked: HashMap<u32, u32>,
    /// Methods a head dropped (it wasn't ready to keep them), until it's sent them again
    /// and keeps them.
    dropped: std::collections::HashSet<u32>,
    pub refused: Vec<(u32, u32, u32)>,
    /// Where the engine read its commands from (1: video memory, 3: the computer's).
    pub read_from: u32,
    pub lit: Option<Lit>,
    /// BAR1 shows video memory from here (its page tables were right).
    pub bar1: Option<u64>,
    /// BAR1 as it was at the last flush.
    bar1_was: Vec<u32>,
    /// BAR1 is mapped by 4 KiB pages (not the chip's big ones).
    pub bar1_small: bool,
    pub pll_set: bool,
    /// GET_CAPABILITIES answered through the notifier.
    pub caps_read: bool,
}

impl Chip {
    pub fn with(faults: Faults) -> Chip {
        Chip { faults, ..Default::default() }
    }
    fn vram_rd(&self, addr: u64) -> u32 {
        self.vram.get(&(addr >> 12)).map_or(0, |p| p[(addr as usize & 0xfff) / 4])
    }
    fn vram_wr(&mut self, addr: u64, v: u32) {
        self.vram.entry(addr >> 12).or_insert_with(|| Box::new([0; 1024]))[(addr as usize & 0xfff) / 4] = v;
    }
    pub fn vram(&self, addr: u64) -> u32 {
        self.vram_rd(addr)
    }
    /// What the monitor shows at a pixel: the engine reads the picture's memory in its own
    /// order (`engine_order`).
    pub fn shown(&self, l: &Lit, x: u32, y: u32) -> u32 {
        self.vram_rd(l.picture_at + engine_order(y as u64 * l.pitch as u64 + x as u64 * 4))
    }

    fn rd(&self, regs: &HashMap<u32, u32>, off: u32) -> Option<u32> {
        Some(match off {
            0x700000..=0x7ffffc => self.vram_rd(((*regs.get(&0x1700).unwrap_or(&0) as u64) << 16) + (off - 0x700000) as u64),
            0x640004 => self.get,
            // (The outputs the E6530's chip says it has; the VGA side holding the display
            // until it's told to let go.)
            0x614004 => 0x7f61_296d,
            0x6194e8 => *regs.get(&off).unwrap_or(&1),
            0x000000 => 0x0c1e_00a1,
            0x022438 => 1,
            0x10f20c => 1024,
            0x100c80 => 0x0020_8001,
            _ => return None,
        })
    }

    fn wr(&mut self, regs: &mut HashMap<u32, u32>, off: u32, v: u32) -> bool {
        match off {
            0x700000..=0x7ffffc => self.vram_wr(((*regs.get(&0x1700).unwrap_or(&0) as u64) << 16) + (off - 0x700000) as u64, v),
            0x640000 => {
                self.put = v;
                regs.insert(off, v);
                self.run(regs);
            }
            0x610200 => {
                // (Started: reading from the buffer's beginning.)
                if v & 3 != 0 && regs.get(&off).unwrap_or(&0) & 3 == 0 {
                    self.get = 0;
                    self.left = 0;
                    self.stopped = false;
                }
                regs.insert(off, v & 0x7fff_ffff);
            }
            0x610270 | 0x610280 => {
                // A cursor channel (nouveau nv50_disp_pioc_init): reset, then running.
                regs.insert(off, if v & 1 != 0 { 0x0001_0001 } else { 0 });
            }
            0x61a004 | 0x61a804 | 0x61b004 | 0x61c004 | 0x61c804 | 0x61d004 | 0x61d804 => {
                // An output's power (nouveau nv50_dac_power, nv50_sor_power): taken at once.
                regs.insert(off, v & 0x7fff_ffff);
            }
            0x610300 => {
                // (The register for single commands: this pretend engine doesn't take any.)
                regs.insert(off, v);
            }
            0x610020 | 0x610024 => {
                let old = *regs.get(&off).unwrap_or(&0);
                regs.insert(off, old & !v);
            }
            0x610080 => {
                regs.insert(off, 0);
                if v & 0x8000_0000 != 0 && self.stopped {
                    self.stopped = false;
                    self.run(regs);
                }
            }
            0x610030 => {
                if v & 0x8000_0000 != 0 {
                    self.supervised(regs);
                }
            }
            0x001704 => {
                regs.insert(off, v);
                // (The chip's big pages are 64 KiB where 0x100c80's lowest bit is set, as it
                // is in what this chip answers there; else 128.)
                let big = if self.rd(regs, 0x100c80).or(regs.get(&0x100c80).copied()).unwrap_or(0) & 1 != 0 { 16 } else { 17 };
                let shown = self.bar1_shows(v, big);
                self.bar1 = shown.map(|s| s.0);
                self.bar1_small = shown.is_some_and(|s| s.1);
            }
            0x070000 => {
                // Flushed: what the processor wrote through BAR1 since the last time reaches
                // video memory; the rest of BAR1 is video memory as it is.
                if let Some(from) = self.bar1 {
                    let mut b = crate::mmio::BAR1.lock().unwrap();
                    self.bar1_was.resize(b.len(), 0);
                    // (By the big pages, video memory in the order the engine shows it in;
                    // by the small ones, in the order the BAR0 window reads it in.)
                    let small = self.bar1_small;
                    for k in 0..b.len() {
                        let at = from + if small { k as u64 * 4 } else { engine_order(k as u64 * 4) };
                        if b[k] != self.bar1_was[k] {
                            self.vram_wr(at, b[k]);
                        } else {
                            b[k] = self.vram_rd(at);
                        }
                        self.bar1_was[k] = b[k];
                    }
                }
                regs.insert(off, v & !2);
            }
            _ => return false,
        }
        true
    }

    /// Where BAR1 shows video memory from, if its page tables are right for that (as
    /// nouveau's gf100 tables go: the instance block's directory, then a table of the chip's
    /// big pages named in the entry's low half, or one of 4 KiB pages in its high half;
    /// either in video memory, each page valid), and whether by 4 KiB pages.
    fn bar1_shows(&self, v: u32, big: u32) -> Option<(u64, bool)> {
        if v & 0x8000_0000 == 0 {
            return None;
        }
        let inst = ((v & 0x0fff_ffff) as u64) << 12;
        let pd = self.vram_rd(inst + 0x200) as u64 | (self.vram_rd(inst + 0x204) as u64) << 32;
        let pde = self.vram_rd(pd) as u64 | (self.vram_rd(pd + 4) as u64) << 32;
        let (pt, step, small) = if pde >> 32 & 3 == 1 {
            ((pde >> 32 & !0xf) << 8, 4096, true)
        } else if pde & 3 == 1 && !self.faults.no_big_pages {
            ((pde & 0xffff_fff0) << 8, 1u64 << big, false)
        } else {
            return None;
        };
        let first = self.vram_rd(pt) as u64 | (self.vram_rd(pt + 4) as u64) << 32;
        if first & 1 == 0 {
            return None;
        }
        let from = (first & !0xf) << 8;
        // (The second page follows the first.)
        let second = self.vram_rd(pt + 8) as u64 | (self.vram_rd(pt + 12) as u64) << 32;
        ((second & !0xf) << 8 == from + step).then_some((from, small))
    }

    /// A word of the command buffer, from where the driver said it is.
    fn fetch(&mut self, regs: &HashMap<u32, u32>, at: u32) -> u32 {
        let push = *regs.get(&0x610204).unwrap_or(&0);
        let addr = ((push & !0xf) as u64) << 8;
        // (Another page: a kernel address, as the E6530's log showed.)
        let other = if at % 8 == 0 { 0x01a4_e000 } else { 0xffff_8001 };
        self.read_from = push & 3;
        match push & 3 {
            1 if !self.faults.vram => self.vram_rd(addr + at as u64),
            2 | 3 if !self.faults.host && !(self.faults.host_high && addr >= 1 << 32) => crate::memory::read(addr + at as u64).unwrap_or(other),
            _ => other,
        }
    }

    fn refuse(&mut self, regs: &mut HashMap<u32, u32>, m: u32, v: u32, kind: u32) {
        regs.insert(0x610080, 0x1000_0000 | kind << 12 | m);
        regs.insert(0x610084, v);
        *regs.entry(0x610020).or_insert(0) |= 0x0001_0000;
        self.refused.push((m, v, kind));
        self.stopped = true;
    }

    /// The object a name leads to, through the object table (nouveau's nvkm_ramht).
    fn object(&self, regs: &HashMap<u32, u32>, handle: u32) -> Option<[u32; 6]> {
        let inst = ((*regs.get(&0x610010)? & !0xff) as u64) << 8;
        let (mut hash, mut h) = (0, handle);
        while h != 0 {
            hash ^= h & 0x1ff;
            h >>= 9;
        }
        if self.vram_rd(inst + hash as u64 * 8) != handle {
            return None;
        }
        let at = inst + ((self.vram_rd(inst + hash as u64 * 8 + 4) & 0x0fff_ffff) >> 10) as u64;
        Some(core::array::from_fn(|k| self.vram_rd(at + k as u64 * 4)))
    }

    /// Whether a head keeps a timing sent to it now (see `Faults::timing`).
    fn keeps_timing(&self, regs: &HashMap<u32, u32>, head: u32) -> bool {
        self.has(regs, self.faults.timing) && (!self.faults.head1 || head == 1)
    }

    /// Whether a head keeps where its raster's sync and blanking lie (see `Faults::sync`).
    fn keeps_sync(&self, regs: &HashMap<u32, u32>) -> bool {
        self.has(regs, self.faults.sync)
    }

    /// Whether what a head may want first has been done.
    fn has(&self, regs: &HashMap<u32, u32>, wants: Option<Wants>) -> bool {
        let on = |a: u32, bits: u32| regs.get(&a).unwrap_or(&0) & bits == bits;
        match wants {
            None => true,
            Some(Wants::Power) => (0..4).all(|s| on(0x61c004 + s * 0x800, 1)),
            Some(Wants::Cursors) => [0x610270u32, 0x610280].iter().all(|a| regs.get(a).unwrap_or(&0) & 0x0003_0000 == 0x0001_0000),
            Some(Wants::VgaGone) => regs.get(&0x6194e8).is_some_and(|v| v & 1 == 0),
            Some(Wants::Clock) => regs.iter().any(|(&a, &v)| (0x614100..0x614a00).contains(&a) && a & 0xff == 0x44 && v & 0xffff != 0),
            Some(Wants::Bases) => on(0x610210, 3) && on(0x610220, 3),
            Some(Wants::Never) => false,
        }
    }

    fn run(&mut self, regs: &mut HashMap<u32, u32>) {
        if regs.get(&0x610200).unwrap_or(&0) & 3 == 0 {
            return;
        }
        while !self.stopped && self.stage == 0 && self.get != self.put {
            let w = self.fetch(regs, self.get);
            self.get += 4;
            if self.left == 0 {
                self.left = (w >> 18) & 0x7ff;
                self.mthd = w & 0x1ffc;
                continue;
            }
            let m = self.mthd;
            self.mthd += 4;
            self.left -= 1;
            if !known(m) || self.faults.refuse == Some(m) {
                self.refuse(regs, m, w, 3);
                continue;
            }
            // A head's timing and its cursor's control: kept only if the head is ready to
            // (and kept where the driver can read them back, as the real engine's are).
            if (0x800..0x1000).contains(&m) {
                let (head, hm) = ((m - 0x800) / 0x400, 0x800 + (m - 0x800) % 0x400);
                let timing = matches!(hm, 0x804 | 0x814 | 0x818 | 0x81c | 0x820 | 0x828 | 0x880);
                let sync = matches!(hm, 0x818 | 0x81c | 0x820);
                if timing && !self.keeps_timing(regs, head) || sync && !self.keeps_sync(regs) {
                    self.dropped.insert(m);
                    continue;
                }
                self.dropped.remove(&m);
                let at = match hm {
                    0x804 => Some(0x610ad0),
                    0x814 => Some(0x610af8),
                    0x818 => Some(0x610b00),
                    0x81c => Some(0x610ae8),
                    0x820 => Some(0x610af0),
                    0x880 => Some(0x610a58),
                    0x8c8 => Some(0x610b40),
                    _ => None,
                };
                if let Some(a) = at {
                    regs.insert(a + head * 0x540, if hm == 0x804 { w & 0x003f_ffff } else { w });
                }
            }
            self.asked.insert(m, w);
            match m {
                0x0600 | 0x0640 | 0x0680 | 0x06c0 => {
                    regs.insert(0x610794 + (m - 0x600) / 0x40 * 8, w);
                }
                0x0874 | 0x0c74 | 0x0088 if w != 0 && self.object(regs, w).is_none() => self.refuse(regs, m, w, 7),
                0x008c => {
                    // The capabilities, written into the notifier if asked to notify.
                    let ctl = self.asked.get(&0x0084).copied().unwrap_or(0);
                    if let Some(o) = self.asked.get(&0x0088).and_then(|&hd| self.object(regs, hd)) {
                        if ctl & 0x8000_0000 != 0 {
                            let at = o[2] as u64 | ((o[3] & 0xff) as u64) << 32;
                            let at = at + (ctl & 0xffc) as u64;
                            self.vram_wr(at + 4, 0x0000_0007);
                            self.vram_wr(at + 8, 0x0000_0003);
                            self.caps_read = true;
                        }
                    }
                }
                0x0080 => {
                    // What the engine may want first (unknown for the E6530; see Faults).
                    let met = match self.faults.needs {
                        None => true,
                        Some(Need::Caps) => self.caps_read,
                        Some(Need::Cursors) => [0x610270u32, 0x610280].iter().all(|a| regs.get(a).unwrap_or(&0) & 0x0003_0000 == 0x0001_0000),
                        Some(Need::Bounds) => self.asked.get(&0x0900).is_some_and(|&b| b & 1 != 0),
                        Some(Need::Base) => self.asked.get(&0x0900).is_some_and(|&b| b & 1 != 0) && regs.get(&0x610210).unwrap_or(&0) & 3 == 3,
                        Some(Need::Never) => false,
                    };
                    // (A head with a clock whose raster doesn't agree with itself, its size
                    // kept and where its sync and blanking lie dropped: refused the same way.)
                    let torn = (0..2u32).any(|h| self.asked.get(&(0x804 + h * 0x400)).is_some_and(|&c| c & 0x003f_ffff != 0) && [0x818u32, 0x81c, 0x820].iter().any(|hm| self.dropped.contains(&(hm + h * 0x400))));
                    if !met || torn {
                        self.refuse(regs, m, w, 5);
                        *regs.entry(0x610080).or_insert(0) |= 0x0e << 16;
                        continue;
                    }
                    // The first supervisor request: every head with a clock asked for
                    // changes its mode and its clock. (An update that changes no head's
                    // mode asks all the same, with nothing marked, as the E6530's did.)
                    let mut sup = 0;
                    for h in 0..2 {
                        if self.asked.get(&(0x804 + h * 0x400)).is_some_and(|&c| c & 0x003f_ffff != 0) {
                            sup |= (0x80 | 0x200) << h;
                        }
                    }
                    if sup != 0 || self.asked.keys().any(|&k| (0x600..0x700).contains(&k)) {
                        regs.insert(0x610030, sup);
                        *regs.entry(0x610024).or_insert(0) |= 0x10;
                        self.stage = 1;
                    }
                }
                _ => {}
            }
        }
    }

    /// The driver has answered a supervisor request.
    fn supervised(&mut self, regs: &mut HashMap<u32, u32>) {
        match self.stage {
            1 => {
                self.stage = 2;
                *regs.entry(0x610024).or_insert(0) |= 0x20;
            }
            2 => {
                // (The head's pixel clock must be set by now: its PLL's coefficients.)
                self.pll_set = regs.iter().any(|(&a, &v)| (0x614100..0x614a00).contains(&a) && a & 0xff == 0x44 && v != 0) || regs.iter().any(|(&a, &v)| (0x614100..0x614a00).contains(&a) && a & 0x1f == 0x04 && v != 0);
                self.stage = 3;
                *regs.entry(0x610024).or_insert(0) |= 0x40;
            }
            3 => {
                self.stage = 0;
                // What was asked is what's shown now.
                for s in 0..4u32 {
                    let a = *regs.get(&(0x610794 + s * 8)).unwrap_or(&0);
                    regs.insert(0x610794 + s * 8 + 4, a);
                }
                for h in 0..2u32 {
                    let c = *regs.get(&(0x610ad0 + h * 0x540)).unwrap_or(&0);
                    regs.insert(0x610ad0 + h * 0x540 + 4, c);
                }
                self.lit = self.showing(regs);
                self.run(regs);
            }
            _ => {}
        }
    }

    /// What a head shows, if all it needs was asked for and holds together.
    fn showing(&self, regs: &HashMap<u32, u32>) -> Option<Lit> {
        let (sor, ctrl) = (0..4).find_map(|s| self.asked.get(&(0x600 + s * 0x40)).copied().filter(|c| c & 3 != 0).map(|c| (s, c)))?;
        let head = if ctrl & 1 != 0 { 0 } else { 1 };
        let a = |m: u32| self.asked.get(&(m + head * 0x400)).copied();
        let khz = a(0x804)? & 0x003f_ffff;
        let size = a(0x868)?;
        let (w, h) = (size & 0x7fff, size >> 16 & 0x7fff);
        let storage = a(0x86c)?;
        let pitch = (storage >> 8 & 0x3ff) << 8;
        let picture_at = (a(0x860)? as u64) << 8;
        // Laid out in rows, A8R8G8B8, through an object that covers it; the raster the
        // size of the picture, the viewport too.
        let obj = self.object(regs, a(0x874)?)?;
        let covers = obj[0] & 0xffff == 0x003d && obj[0] & 0x0001_0000 != 0 && (obj[1] as u64) >= picture_at + pitch as u64 * h as u64 - 1;
        let raster = a(0x814)?;
        let blank = (a(0x820)?, a(0x81c)?);
        let shown_w = (blank.0 & 0xffff) - (blank.1 & 0xffff);
        let shown_h = (blank.0 >> 16) - (blank.1 >> 16);
        let ok = khz != 0 && storage >> 20 & 1 == 1 && a(0x870)? >> 8 & 0xff == 0xcf && covers && pitch >= w * 4 && shown_w == w && shown_h == h && raster & 0xffff > w && raster >> 16 > h && a(0x8c8)? == size && a(0x8d8)? == size;
        ok.then_some(Lit { head, w, h, khz, sor, protocol: ctrl >> 8 & 0xf, picture_at, pitch })
    }
}

#[path = "../../../src/nvidia/bios.rs"]
pub mod bios;
#[path = "../../../src/nvidia/evo.rs"]
pub mod evo;
#[path = "../../../src/nvidia/hdmi.rs"]
pub mod hdmi;
