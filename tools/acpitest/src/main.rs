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
//!
//! After the battery and the laptop, what the firmware says of the processor once told what
//! the system handles (src/processor.rs), the temperatures and fans (src/thermal.rs) and the
//! interrupt routes (src/pciroutes.rs). A machine's folder may have a `dynamic/` folder: the
//! tables its firmware loads itself (`Load`), only then, found by the names its own list of
//! them gives (Intel's processor tables); without one, every table is loaded at start and
//! also handed over when asked for.
extern crate alloc;

/// Bravo itself, as `crate::bravo` (the firmware's interpreter is the kernel's part in Bravo,
/// `src/parts/acpi.bravo`).
pub use bravotest::bravo;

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
/// The interpreter in Rust as it was until 21 December 2026, to hold the Bravo against
/// (`acpitest ab`).
#[path = "reference/interp/mod.rs"]
#[allow(dead_code)]
pub mod old_interp;
mod ab;
/// (What battery.rs and laptop.rs reach as `crate::aml::interp`.)
mod aml {
    pub use super::interp;
}
/// The kernel's parts in Bravo, which battery.rs asks for its figures (`parts::ask`), run
/// here as the kernel runs them.
#[allow(dead_code)]
#[path = "../../bravotest/src/host_parts.rs"]
mod parts;
/// Memory that may be run, for the ACPI part's machine code in `acpitest ab`.
#[path = "../../bravotest/src/runnable.rs"]
mod runnable;
#[path = "../../../src/battery.rs"]
#[allow(dead_code)]
mod battery;
#[path = "../../../src/laptop.rs"]
#[allow(dead_code)]
mod laptop;
#[path = "../../../src/processor.rs"]
#[allow(dead_code)]
mod processor;
#[path = "../../../src/thermal.rs"]
#[allow(dead_code)]
mod thermal;
#[path = "../../../src/pciroutes.rs"]
#[allow(dead_code)]
mod pciroutes;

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
    /// Tables the firmware loads at run time (a machine's `dynamic/` folder, else every
    /// table: their names and where the firmware's code keeps them, from its packages of
    /// (name, address, length)).
    later: Vec<Vec<u8>>,
    kept_at: HashMap<u64, [u8; 8]>,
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
    fn table(&self, addr: u64, _len: usize) -> Option<Vec<u8>> {
        // The table the firmware's own list puts at this address, found by its name.
        let name = self.kept_at.get(&addr)?;
        let bare = |n: &[u8]| -> Vec<u8> { n.iter().copied().take_while(|&c| c != 0).collect::<Vec<u8>>().trim_ascii_end().to_ascii_uppercase() };
        self.later.iter().find(|t| t.len() >= 24 && bare(&t[16..24]) == bare(name)).cloned()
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

/// Where the firmware's code keeps tables to load later: Intel's processor tables list them
/// as a package of (name of 8 characters, address, length).
fn kept_at(tables: &[&Vec<u8>]) -> HashMap<u64, [u8; 8]> {
    let mut out = HashMap::new();
    for t in tables {
        for k in 0..t.len().saturating_sub(20) {
            // String "XXXXXXXX", then DWord address.
            if t[k] == 0x0D && t[k + 9] == 0 && t[k + 10] == 0x0C && t[k + 1..k + 9].iter().all(|c| c.is_ascii_graphic() || *c == b' ') {
                let addr = u32::from_le_bytes([t[k + 11], t[k + 12], t[k + 13], t[k + 14]]) as u64;
                let mut name = [0u8; 8];
                name.copy_from_slice(&t[k + 1..k + 9]);
                out.insert(addr, name);
            }
        }
    }
    out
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
    // A machine's dynamic/ folder: the tables its firmware loads itself (only then); without
    // one, every table is loaded at start and also handed over when asked for.
    let dynamic: Vec<Vec<u8>> = std::fs::read_dir(dir.join("dynamic"))
        .map(|d| d.filter_map(|e| e.ok()).filter_map(|e| std::fs::read(e.path()).ok()).collect())
        .unwrap_or_default();
    let later = if dynamic.is_empty() { ssdts.clone() } else { dynamic };
    let kept = kept_at(&ssdts.iter().chain(later.iter()).collect::<Vec<_>>());
    let host = Host { later, kept_at: kept, mem: RefCell::new(HashMap::new()), io_reads: io.clone(), ec: ec.clone(), trace: std::env::var_os("ACPITEST_TRACE").is_some() };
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
    // What the firmware says about the processor, the temperatures and fans, and the
    // interrupts (src/processor.rs, thermal.rs, pciroutes.rs).
    let cpu = processor::start(&interp, processor::intel_typical());
    println!("    processor: {}", processor::describe(&cpu));
    let zones = thermal::find(&interp);
    let fans = thermal::fans(&interp);
    println!("    thermal: {}", thermal::describe(&zones, &fans));
    for z in &zones {
        match thermal::temperature(&interp, z) {
            Ok(t) => println!("    {}: {}", z.path, t.map_or(String::from("no temperature"), thermal::celsius_text)),
            Err(e) => println!("    {}._TMP FAILED: {:?}", z.path, e),
        }
    }
    for f in &fans {
        println!("    fan {}: {:?} turns a minute", f, thermal::fan_speed(&interp, f));
    }
    let _ = battery::eval(&interp, &Name::root(), "_PIC", vec![interp::Value::Integer(1)]);
    println!("    pci: {}", pciroutes::describe(&pciroutes::find(&interp)));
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

/// (A build that counts, `--features counted`: what machine code asked of Rust the most.)
#[cfg(feature = "counted")]
fn asked_said() {
    let (all, let_go) = bravotest::bravo::native::asked::taken();
    let most = std::env::var("ASKED").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    let times: u64 = all.iter().map(|a| a.0).sum();
    println!("asked of Rust by machine code {} times, by {} instructions; values let go of by Rust {} times", times, all.len(), let_go);
    let mut kinds = std::collections::BTreeMap::new();
    for (n, what) in &all {
        *kinds.entry(what.split(' ').next().unwrap_or("")).or_insert(0u64) += n;
    }
    println!("by kind: {:?}", kinds);
    for (n, what) in all.iter().take(most) {
        println!("{:>9}  {}", n, what.chars().take(260).collect::<String>());
    }
}

fn main() {
    let dirs: Vec<String> = std::env::args().skip(1).collect();
    if dirs.first().is_some_and(|d| d == "ab") {
        ab::main(&dirs[1..]);
        #[cfg(feature = "counted")]
        asked_said();
        return;
    }
    if dirs.is_empty() {
        eprintln!("usage: acpitest <folder>...");
        std::process::exit(2);
    }
    // (The kernel's parts in Bravo with machine code, as the kernel runs them;
    // `AB_INSTRUCTIONS=1`: as instructions, by the interpreter alone.)
    if std::env::var_os("AB_INSTRUCTIONS").is_none() {
        parts::with_machine_code(|code| {
            bravotest::bravo::native::make(code, &mut |b| runnable::runnable(b));
        });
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
