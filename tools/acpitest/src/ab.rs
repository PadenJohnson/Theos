//! `acpitest ab <folder>...`: the firmware's interpreter in Bravo (`src/parts/acpi.bravo`,
//! through `src/aml/interp`) held against the Rust one it replaced on 21 December 2026 (kept
//! in `src/reference/interp`), on each machine's tables: each given the same pretend
//! hardware, which writes down everything asked of it; the tables loaded, the embedded
//! controller connected, the devices listed, the namespace started, then some forty of the
//! methods the rest of Theos and the firmware itself use run on every device (and T000 to
//! T03F, which tests/corners and tests/corners32 hold for what firmware seldom runs). After each step
//! what they gave and everything each asked of the hardware, in order, must be the same.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::old_interp;
use crate::{body, interp, tables};

/// Pretend hardware that writes down what it's asked: memory keeps what's written, I/O ports
/// read 0, PCI configuration space reads all ones, the embedded controller has 256 registers
/// of made-up numbers, and the clock moves a tenth of a second each time it's read.
pub struct Rec {
    mem: RefCell<HashMap<u64, u8>>,
    ec: RefCell<[u8; 256]>,
    clock: Cell<u64>,
    later: Vec<Vec<u8>>,
    pub log: RefCell<Vec<String>>,
}

impl Rec {
    fn new(later: Vec<Vec<u8>>) -> Rec {
        let mut regs = [0u8; 256];
        for (i, r) in regs.iter_mut().enumerate() {
            *r = (0x20 + i * 7) as u8;
        }
        Rec { mem: RefCell::new(HashMap::new()), ec: RefCell::new(regs), clock: Cell::new(0), later, log: RefCell::new(Vec::new()) }
    }
    fn note(&self, s: String) {
        self.log.borrow_mut().push(s);
    }
    fn read_mem(&self, a: u64, n: usize) -> u64 {
        let m = self.mem.borrow();
        let v = (0..n).rev().fold(0, |v, k| v << 8 | *m.get(&a.wrapping_add(k as u64)).unwrap_or(&0) as u64);
        self.note(format!("read memory {:#x} {} = {:#x}", a, n, v));
        v
    }
    fn write_mem(&self, a: u64, n: usize, v: u64) {
        self.note(format!("write memory {:#x} {} {:#x}", a, n, v));
        let mut m = self.mem.borrow_mut();
        for k in 0..n.min(8) {
            m.insert(a.wrapping_add(k as u64), (v >> (8 * k)) as u8);
        }
    }
    fn read_io(&self, p: u16, n: usize) -> u64 {
        self.note(format!("read port {:#x} {}", p, n));
        0
    }
    fn write_io(&self, p: u16, n: usize, v: u64) {
        self.note(format!("write port {:#x} {} {:#x}", p, n, v));
    }
    fn read_pci(&self, s: u16, b: u8, d: u8, f: u8, o: u16, n: usize) -> u64 {
        self.note(format!("read pci {}:{}:{}.{} {:#x} {}", s, b, d, f, o, n));
        if n >= 8 { u64::MAX } else { (1u64 << (8 * n)) - 1 }
    }
    fn write_pci(&self, s: u16, b: u8, d: u8, f: u8, o: u16, n: usize, v: u64) {
        self.note(format!("write pci {}:{}:{}.{} {:#x} {} {:#x}", s, b, d, f, o, n, v));
    }
    fn region(&self, space: u8, at: u64, n: usize, write: Option<u64>) -> Option<u64> {
        self.note(format!("region {} {:#x} {} {:?}", space, at, n, write));
        if space != 3 {
            return None;
        }
        match write {
            None => {
                let r = self.ec.borrow();
                Some((0..n).rev().fold(0u64, |v, k| v << 8 | r[(at as usize).wrapping_add(k) & 0xFF] as u64))
            }
            Some(v) => {
                let mut r = self.ec.borrow_mut();
                for k in 0..n {
                    r[(at as usize).wrapping_add(k) & 0xFF] = (v >> (8 * k.min(7))) as u8;
                }
                Some(0)
            }
        }
    }
    fn nanos(&self) -> u64 {
        self.clock.set(self.clock.get() + 100_000_000);
        self.note(String::from("clock"));
        self.clock.get()
    }
    fn table(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
        self.note(format!("table at {:#x} {}", addr, len));
        self.later.iter().find(|t| t.len() == len).cloned()
    }
    fn find_table(&self, sig: &[u8], oem: &[u8], oem_table: &[u8]) -> Option<Vec<u8>> {
        self.note(format!("find table {:?} {:?} {:?}", sig, oem, oem_table));
        None
    }
}

/// The same pretend hardware for each interpreter's `Host`.
macro_rules! host_for {
    ($m:ident) => {
        impl $m::Host for &Rec {
            fn read_mem(&self, a: u64, n: usize) -> u64 {
                Rec::read_mem(self, a, n)
            }
            fn write_mem(&self, a: u64, n: usize, v: u64) {
                Rec::write_mem(self, a, n, v)
            }
            fn read_io(&self, p: u16, n: usize) -> u64 {
                Rec::read_io(self, p, n)
            }
            fn write_io(&self, p: u16, n: usize, v: u64) {
                Rec::write_io(self, p, n, v)
            }
            fn read_pci(&self, s: u16, b: u8, d: u8, f: u8, o: u16, n: usize) -> u64 {
                Rec::read_pci(self, s, b, d, f, o, n)
            }
            fn write_pci(&self, s: u16, b: u8, d: u8, f: u8, o: u16, n: usize, v: u64) {
                Rec::write_pci(self, s, b, d, f, o, n, v)
            }
            fn region(&self, space: u8, at: u64, n: usize, write: Option<u64>) -> Result<u64, $m::Error> {
                Rec::region(self, space, at, n, write).ok_or($m::Error::NoHandler(space))
            }
            fn nanos(&self) -> u64 {
                Rec::nanos(self)
            }
            fn stall(&self, us: u64) {
                self.note(format!("stall {}", us));
            }
            fn sleep(&self, ms: u64) {
                self.note(format!("sleep {}", ms));
            }
            fn notify(&self, device: &$m::Name, value: u64) {
                self.note(format!("notify {} {:#x}", device, value));
            }
            fn say(&self, words: core::fmt::Arguments) {
                self.note(format!("says: {}", words));
            }
            fn table(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
                Rec::table(self, addr, len)
            }
            fn find_table(&self, sig: &[u8], oem: &[u8], oem_table: &[u8]) -> Option<Vec<u8>> {
                Rec::find_table(self, sig, oem, oem_table)
            }
        }
    };
}

host_for!(interp);
host_for!(old_interp);

fn new_said(v: &interp::Value, deep: u32) -> String {
    use interp::Value as V;
    if deep > 8 {
        return String::from("...");
    }
    match v {
        V::Uninit => String::from("nothing"),
        V::Integer(i) => format!("{:#x}", i),
        V::String(s) => format!("{:?}", interp::text(s)),
        V::Buffer(b) => format!("{:02x?}", b),
        V::Package(p) => format!("[{}]", p.iter().map(|o| new_said(&o.borrow(), deep + 1)).collect::<Vec<_>>().join(", ")),
        V::Name(n) => format!("name {}", n),
        V::Other(k) => k.clone(),
    }
}

fn old_said(v: &old_interp::Value, deep: u32) -> String {
    use old_interp::value::kind;
    use old_interp::Value as V;
    if deep > 8 {
        return String::from("...");
    }
    match v {
        V::Uninit => String::from("nothing"),
        V::Integer(i) => format!("{:#x}", i),
        V::String(s) => format!("{:?}", old_interp::text(s)),
        V::Buffer(b) => format!("{:02x?}", b),
        V::Package(p) => format!("[{}]", p.iter().map(|o| old_said(&o.borrow(), deep + 1)).collect::<Vec<_>>().join(", ")),
        V::Name(n) => format!("name {}", n),
        other => String::from(kind(other)),
    }
}

/// The methods run on every device.
const METHODS: [&str; 44] = [
    "_STA", "_HID", "_CID", "_UID", "_ADR", "_BBN", "_SEG", "_CRS", "_PRS", "_PRT", "_BST", "_BIF", "_BIX", "_PSR", "_PCL", "_LID", "_BCL", "_BQC",
    "_DOS", "_DOD", "_TMP", "_CRT", "_HOT", "_PSV", "_AC0", "_AC1", "_AL0", "_PSL", "_TC1", "_TC2", "_TSP", "_TZP", "_PSS", "_PCT", "_PPC", "_CST",
    "_CSD", "_PSD", "_TSS", "_TPC", "_PRW", "_PR0", "_S3D", "_DSM",
];

/// The corner tables' own methods (tests/corners), tried on every device as well.
fn corner_methods() -> impl Iterator<Item = String> {
    (0..64).map(|k| format!("T{:03X}", k))
}

/// How long each took, Rust first: loading the tables and starting the namespace, and the
/// methods.
#[derive(Default, Clone, Copy)]
struct Took {
    loading: (Duration, Duration),
    methods: (Duration, Duration),
}

/// What `f` gives, and the time it took added to `to`.
fn timed<T>(to: &mut Duration, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let v = f();
    *to += t.elapsed();
    v
}

/// One machine both ways: Ok(how many steps were the same, and how long each took), or the
/// first that wasn't.
fn machine(dir: &Path) -> Result<(usize, Took), String> {
    let (dsdt, ssdts) = tables(dir)?;
    let old_rec = Rec::new(ssdts.clone());
    let new_rec = Rec::new(ssdts.clone());
    let mut took = Took::default();
    let old = timed(&mut took.loading.0, || old_interp::Aml::new(&old_rec, dsdt[8]));
    let new = timed(&mut took.loading.1, || interp::Aml::new(&new_rec, dsdt[8]));
    let mut steps = 0;
    let mut same = |step: &str, a: String, b: String| -> Result<(), String> {
        steps += 1;
        let (la, lb) = (old_rec.log.borrow_mut().split_off(0), new_rec.log.borrow_mut().split_off(0));
        if a != b {
            return Err(format!("{}: Rust {} / Bravo {}", step, a, b));
        }
        if la != lb {
            let k = la.iter().zip(lb.iter()).position(|(x, y)| x != y).unwrap_or(la.len().min(lb.len()));
            return Err(format!("{}: what was asked of the hardware differs at {} of {} / {}:\n      Rust:  {}\n      Bravo: {}", step, k, la.len(), lb.len(), la.get(k).map_or("(nothing)", |s| s.as_str()), lb.get(k).map_or("(nothing)", |s| s.as_str())));
        }
        Ok(())
    };
    let r = |e: Result<(), String>| e;
    for (k, t) in std::iter::once(&dsdt).chain(ssdts.iter()).enumerate() {
        let a = timed(&mut took.loading.0, || old.load_table(body(t))).map_err(|e| format!("{:?}", e));
        let b = timed(&mut took.loading.1, || new.load_table(body(t))).map_err(|e| format!("{:?}", e));
        r(same(&format!("loading table {}", k), format!("{:?}", a), format!("{:?}", b)))?;
    }
    timed(&mut took.loading.0, || old.connect(3));
    timed(&mut took.loading.1, || new.connect(3));
    let od = timed(&mut took.loading.0, || old.devices());
    let nd = timed(&mut took.loading.1, || new.devices());
    let said = |d: &[(old_interp::Name, &str)]| d.iter().map(|(n, k)| format!("{} {}", n, k)).collect::<Vec<_>>().join("; ");
    let said_new = |d: &[(interp::Name, &str)]| d.iter().map(|(n, k)| format!("{} {}", n, k)).collect::<Vec<_>>().join("; ");
    r(same("the devices", said(&od), said_new(&nd)))?;
    timed(&mut took.loading.0, || old.initialize());
    timed(&mut took.loading.1, || new.initialize());
    r(same("starting the namespace", String::new(), String::new()))?;
    for (dev, _) in &od {
        for m in METHODS.iter().map(|m| m.to_string()).chain(corner_methods()) {
            let mut segs = dev.segs.clone();
            segs.push(*<&[u8; 4]>::try_from(m.as_bytes()).unwrap());
            let on = old_interp::Name { root: true, up: 0, segs: segs.clone() };
            if old.get(&on).is_none() {
                continue;
            }
            let nn = interp::Name { root: true, up: 0, segs };
            let before = took.methods;
            let a = match timed(&mut took.methods.0, || old.eval(&on, Vec::new())) {
                Ok(Some(v)) => old_said(&v, 0),
                Ok(None) => String::from("not there"),
                Err(e) => format!("{:?}", e),
            };
            let b = match timed(&mut took.methods.1, || new.eval(&nn, Vec::new())) {
                Ok(Some(v)) => new_said(&v, 0),
                Ok(None) => String::from("not there"),
                Err(e) => format!("{:?}", e),
            };
            if std::env::var_os("AB_SHOW").is_some() {
                let ms = |d: Duration| d.as_secs_f64() * 1000.0;
                println!("    {}.{} (Rust {:.2} ms, Bravo {:.2}): {}", dev, m, ms(took.methods.0 - before.0), ms(took.methods.1 - before.1), b);
            }
            r(same(&format!("{}.{}", dev, m), a, b))?;
        }
    }
    Ok((steps, took))
}

pub fn main(dirs: &[String]) {
    // (The part with machine code, as the kernel runs it; `AB_INSTRUCTIONS=1`: as instructions.)
    if std::env::var_os("AB_INSTRUCTIONS").is_none() {
        crate::parts::with_machine_code(|code| {
            bravotest::bravo::native::make(code, &mut |b| crate::runnable::runnable(b));
        });
    }
    let (mut ok, mut bad, mut steps) = (0, 0, 0);
    let mut all: Vec<Took> = Vec::new();
    for d in dirs {
        let quiet = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let t = std::time::Instant::now();
        let r = std::panic::catch_unwind(|| machine(Path::new(d)));
        std::panic::set_hook(quiet);
        let took = t.elapsed().as_millis();
        match r {
            Ok(Ok((n, t))) => {
                ok += 1;
                steps += n;
                all.push(t);
                let ms = |d: Duration| d.as_secs_f64() * 1000.0;
                println!("  same: {} ({} steps, {} ms; loading Rust {:.1} ms, Bravo {:.1}; methods Rust {:.1} ms, Bravo {:.1})", d, n, took, ms(t.loading.0), ms(t.loading.1), ms(t.methods.0), ms(t.methods.1));
            }
            Ok(Err(e)) => {
                bad += 1;
                println!("  DIFFERENT: {}\n    {}", d, e);
            }
            Err(_) => {
                bad += 1;
                println!("  PANIC: {}", d);
            }
        }
    }
    if !all.is_empty() {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let middle = |f: &dyn Fn(&Took) -> Duration| {
            let mut v: Vec<f64> = all.iter().map(|t| ms(f(t))).collect();
            v.sort_by(|a, b| a.total_cmp(b));
            (v[v.len() / 2], v[v.len() - 1], v.iter().sum::<f64>())
        };
        for (what, rust, bravo) in [
            ("loading and starting", middle(&|t| t.loading.0), middle(&|t| t.loading.1)),
            ("the methods", middle(&|t| t.methods.0), middle(&|t| t.methods.1)),
        ] {
            println!("{}: Rust middle {:.1} ms, most {:.1}, all {:.0}; Bravo middle {:.1} ms, most {:.1}, all {:.0}", what, rust.0, rust.1, rust.2, bravo.0, bravo.1, bravo.2);
        }
    }
    println!("{} machines the same ({} steps), {} different", ok, steps, bad);
}
