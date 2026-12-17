//! acpitest: runs Theos's battery and laptop code (src/battery.rs, src/laptop.rs) and its
//! own AML interpreter (src/aml/interp) on the host against a laptop's ACPI tables, so it can
//! be checked on machines nobody here owns.
//!
//! Usage: acpitest <folder>...   (or run.sh, which gives each folder its own process and a
//! time limit)
//!
//! Each folder holds one machine's tables as binary files: dsdt and ssdt* (.aml or .dat). If
//! it also has expected.txt, the reading must be exactly that (tests/basics is such a machine,
//! written for this). `fetch.sh` makes such folders from the dumps people have shared at
//! github.com/linuxhw/ACPI. The tables are loaded as Theos loads them (the DSDT, then each
//! SSDT in the order the firmware lists them). The embedded controller is pretend: 256
//! registers holding made-up but plausible numbers, so the firmware's battery code runs its
//! real path (its answers are nonsense, but any error, panic or endless loop shows up). With
//! ACPITEST_EC=done, the registers start at 0 and one the firmware writes reads 0 again
//! afterwards, as when the EC has finished a request (SMBus transfers). Memory the firmware
//! writes keeps what was written; I/O ports read 0; PCI configuration space reads all ones.
//! ACPITEST_TRACE=1 shows the firmware's notifications too.
extern crate alloc;

#[path = "../../../src/math/smooth.rs"]
#[allow(dead_code)]
pub mod math_smooth;
/// (What battery.rs reaches as `crate::math::smooth`.)
mod math {
    pub use super::math_smooth as smooth;
}
#[path = "../../../src/aml/interp/mod.rs"]
#[allow(dead_code)]
pub mod interp;
/// (What battery.rs and laptop.rs reach as `crate::aml::interp`.)
mod aml {
    pub use super::interp;
}
#[path = "../../../src/battery.rs"]
#[allow(dead_code)]
mod battery;
#[path = "../../../src/laptop.rs"]
#[allow(dead_code)]
mod laptop;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use interp::{Aml, Error, Name};

struct Ec {
    regs: RefCell<[u8; 256]>,
    reads: Cell<u32>,
    done: bool,
}

impl Ec {
    fn new() -> Ec {
        let done = std::env::var_os("ACPITEST_EC").is_some_and(|v| v == "done");
        let mut regs = [0u8; 256];
        if !done {
            for (i, r) in regs.iter_mut().enumerate() {
                *r = (0x20 + i * 7) as u8;
            }
        }
        Ec { regs: RefCell::new(regs), reads: Cell::new(0), done }
    }
}

struct Host {
    mem: RefCell<HashMap<u64, u8>>,
    io_reads: Rc<Cell<u32>>,
    ec: Rc<Ec>,
    trace: bool,
}

impl interp::Host for Host {
    fn read_mem(&self, a: u64, n: usize) -> u64 {
        let m = self.mem.borrow();
        (0..n).rev().fold(0, |v, k| v << 8 | *m.get(&(a + k as u64)).unwrap_or(&0) as u64)
    }
    fn write_mem(&self, a: u64, n: usize, v: u64) {
        let mut m = self.mem.borrow_mut();
        for k in 0..n {
            m.insert(a + k as u64, (v >> (8 * k)) as u8);
        }
    }
    fn read_io(&self, _p: u16, _n: usize) -> u64 {
        self.io_reads.set(self.io_reads.get() + 1);
        0
    }
    fn write_io(&self, _p: u16, _n: usize, _v: u64) {}
    fn read_pci(&self, _s: u16, _b: u8, _d: u8, _f: u8, _o: u16, n: usize) -> u64 {
        if n >= 8 { u64::MAX } else { (1u64 << (8 * n)) - 1 }
    }
    fn write_pci(&self, _s: u16, _b: u8, _d: u8, _f: u8, _o: u16, _n: usize, _v: u64) {}
    fn region(&self, space: u8, at: u64, n: usize, write: Option<u64>) -> Result<u64, Error> {
        if space != 3 {
            return Err(Error::NoHandler(space));
        }
        match write {
            None => {
                self.ec.reads.set(self.ec.reads.get() + 1);
                let r = self.ec.regs.borrow();
                Ok((0..n).rev().fold(0u64, |v, k| v << 8 | r[(at as usize + k) & 0xFF] as u64))
            }
            Some(v) => {
                let mut r = self.ec.regs.borrow_mut();
                for k in 0..n {
                    r[(at as usize + k) & 0xFF] = if self.ec.done { 0 } else { (v >> (8 * k)) as u8 };
                }
                Ok(0)
            }
        }
    }
    fn nanos(&self) -> u64 {
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_nanos() as u64
    }
    fn stall(&self, _us: u64) {}
    fn sleep(&self, _ms: u64) {}
    fn notify(&self, dev: &Name, v: u64) {
        if self.trace {
            println!("    notify {} {:#x}", dev, v);
        }
    }
    fn say(&self, words: core::fmt::Arguments) {
        println!("    acpi: {}", words);
    }
}

fn tables(dir: &Path) -> Result<(Vec<u8>, Vec<Vec<u8>>), String> {
    let dsdt = std::fs::read(dir.join("dsdt.aml")).or_else(|_| std::fs::read(dir.join("dsdt.dat"))).map_err(|e| format!("dsdt.aml: {e}"))?;
    let mut ssdts: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("ssdt") && (n.ends_with(".aml") || n.ends_with(".dat"))))
        .collect();
    ssdts.sort_by_key(|p| {
        let n = p.file_stem().and_then(|n| n.to_str()).unwrap_or("");
        n.trim_start_matches("ssdt").parse::<u32>().unwrap_or(0)
    });
    let s = ssdts.iter().map(|p| std::fs::read(p).map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
    Ok((dsdt, s))
}

fn body(t: &[u8]) -> &[u8] {
    let len = u32::from_le_bytes([t[4], t[5], t[6], t[7]]) as usize;
    &t[36.min(t.len())..len.clamp(36, t.len())]
}

fn run(dir: &Path) -> Result<String, String> {
    let mentions = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x == "aml") || e.file_name().to_str().is_some_and(|n| (n.starts_with("dsdt") || n.starts_with("ssdt")) && n.ends_with(".dat")))
        .any(|e| battery::mentions_battery(&std::fs::read(e.path()).unwrap_or_default()));
    if !mentions {
        return Ok(String::from("no battery in the tables (Theos leaves it alone)"));
    }
    let (dsdt, ssdts) = tables(dir)?;
    let ec = Rc::new(Ec::new());
    let io = Rc::new(Cell::new(0));
    let host = Host { mem: RefCell::new(HashMap::new()), io_reads: io.clone(), ec: ec.clone(), trace: std::env::var_os("ACPITEST_TRACE").is_some() };
    let t0 = Instant::now();
    let interp = Aml::new(host, dsdt[8]);
    interp.load_table(body(&dsdt)).map_err(|e| format!("loading the DSDT: {e:?}"))?;
    for s in &ssdts {
        if let Err(e) = interp.load_table(body(s)) {
            println!("    loading an SSDT: {e:?} (skipped)");
        }
    }
    interp.connect(3);
    let load = t0.elapsed();
    interp.initialize();
    let init = t0.elapsed();
    let devices = battery::find(&interp);
    println!(
        "    {} batteries, {} adapters, EC {:?}",
        devices.batteries.len(),
        devices.adapters.len(),
        devices.ec.as_ref().map(|(p, d, c)| format!("{} ports {:#x}/{:#x}", p.as_string(), d, c))
    );
    if let Err(e) = battery::connect_ec(&interp, &devices) {
        println!("    _REG: {e:?}");
    }
    let p = match battery::read(&interp, &devices, None, true) {
        Ok(p) => p,
        Err(e) => {
            for dev in devices.batteries.iter().chain(devices.adapters.iter()) {
                for m in ["_STA", "_BIX", "_BIF", "_BST", "_PSR"] {
                    if let Err(e) = battery::eval(&interp, dev, m, vec![]) {
                        println!("    {}.{}: {:?}", dev.as_string(), m, e);
                    }
                }
            }
            return Err(format!("reading: {e:?}"));
        }
    };
    let p2 = battery::read(&interp, &devices, Some(&p), false).map_err(|e| format!("reading again: {e:?}"))?;
    let l = laptop::find(&interp);
    println!("    {}", laptop::describe(&l));
    for lid in &l.lids {
        match laptop::lid_open(&interp, lid) {
            Ok(v) => println!("    {}._LID: {:?}", lid.as_string(), v),
            Err(e) => println!("    {}._LID FAILED: {:?}", lid.as_string(), e),
        }
    }
    if let Some(b) = l.backlights.first() {
        match laptop::levels(&interp, b) {
            Ok(v) => {
                let set = v.last().map(|&top| laptop::set_level(&interp, b, top));
                let now = laptop::current_level(&interp, b);
                println!("    {}: levels {:?}, _BCM {:?}, _BQC {:?}", b.as_string(), v, set, now);
            }
            Err(e) => println!("    {}._BCL FAILED: {:?}", b.as_string(), e),
        }
    }
    let all = t0.elapsed();
    if let Ok(want) = std::fs::read_to_string(dir.join("expected.txt")) {
        let got = battery::describe(&p2);
        if got != want.trim() {
            return Err(format!("expected\n    {}\n  got\n    {}", want.trim(), got));
        }
    }
    Ok(format!(
        "{} | load {} ms, init {} ms, all {} ms, EC reads {}, port reads {}, same twice {}",
        battery::describe(&p2),
        load.as_millis(),
        init.as_millis(),
        all.as_millis(),
        ec.reads.get(),
        io.get(),
        p == p2
    ))
}

fn main() {
    let dirs: Vec<String> = std::env::args().skip(1).collect();
    if dirs.is_empty() {
        eprintln!("usage: acpitest <folder>...");
        std::process::exit(2);
    }
    let (mut ok, mut bad) = (0, 0);
    for d in &dirs {
        println!("{d}:");
        let dir = Path::new(d).to_path_buf();
        // A watchdog, should firmware code loop on the pretend hardware past the
        // interpreter's own limit.
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        let name = d.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(50));
            if !flag.load(std::sync::atomic::Ordering::SeqCst) {
                println!("  HANG: {name} still running after 50 s");
                std::process::exit(3);
            }
        });
        let r = std::panic::catch_unwind(|| run(&dir));
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        match r {
            Ok(Ok(s)) => {
                ok += 1;
                println!("  ok: {s}");
            }
            Ok(Err(e)) => {
                bad += 1;
                println!("  ERROR: {e}");
            }
            Err(_) => {
                bad += 1;
                println!("  PANIC (see above)");
            }
        }
    }
    println!("{ok} ok, {bad} failed");
}
