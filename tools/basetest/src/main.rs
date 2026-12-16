//! basetest: the pieces under everything else in Theos, tried on the computer they're
//! written on.
//!
//! - Theos's own locks (`src/sync.rs`: `Mutex`, `Once`, `Lazy`), which took the place of the
//!   `spin` library: many threads at one number and one list, nothing lost; a value made
//!   once however many ask at the same moment.
//! - What the boot loader hands the kernel (`src/handover.rs`), which took the place of the
//!   `limine` library: every request and answer as big as the protocol says and with its
//!   numbers, and an answer read back as a loader would leave it.
//!
//! Usage: cargo run --release --target <this computer>   (e.g. aarch64-unknown-linux-gnu)

#[path = "../../../src/sync.rs"]
#[allow(dead_code)]
mod sync;
#[path = "../../../src/handover.rs"]
#[allow(dead_code)]
mod handover;

use std::mem::size_of;
use std::sync::Arc;

use handover::*;
use sync::{Lazy, Mutex, Once};

static COUNT: Mutex<u64> = Mutex::new(0);
static MADE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static ONCE: Once<u64> = Once::new();
static LAZY: Lazy<Vec<u32>> = Lazy::new(|| {
    MADE.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    (0..1000).collect()
});

static FB: FramebufferRequest = FramebufferRequest::new();
static STACK: StackSizeRequest = StackSizeRequest::new().with_size(1 << 20);
static MODS: ModuleRequest = ModuleRequest::new();
static MP: MpRequest = MpRequest::new();
static BASE: BaseRevision = BaseRevision::new();

fn main() {
    let mut checks = 0;
    let mut failed = 0;
    let mut ok = |what: &str, good: bool| {
        checks += 1;
        failed += !good as u32;
        println!("{}  {}", if good { "ok  " } else { "FAIL" }, what);
    };
    println!("Theos's own locks:");
    // Eight threads, 200,000 additions each, to one number behind a lock.
    let threads: Vec<_> = (0..8).map(|_| std::thread::spawn(|| for _ in 0..200_000 { *COUNT.lock() += 1; })).collect();
    threads.into_iter().for_each(|t| t.join().unwrap());
    ok("eight threads adding to one number: none lost", *COUNT.lock() == 1_600_000);
    // A list pushed to from eight threads: every item there once.
    let list = Arc::new(Mutex::new(Vec::new()));
    let threads: Vec<_> = (0..8u32).map(|k| { let list = list.clone(); std::thread::spawn(move || for i in 0..20_000 { list.lock().push(k * 100_000 + i); }) }).collect();
    threads.into_iter().for_each(|t| t.join().unwrap());
    let mut all = list.lock().clone();
    all.sort();
    all.dedup();
    ok("eight threads pushing to one list: all 160,000 there once", all.len() == 160_000);
    // try_lock, is_locked, get_mut, into_inner.
    let m = Mutex::new(5);
    {
        let held = m.lock();
        ok("a held lock isn't given twice", m.try_lock().is_none() && m.is_locked() && *held == 5);
    }
    ok("a lock given back can be taken", m.try_lock().is_some_and(|g| *g == 5) && !m.is_locked());
    let mut m = m;
    *m.get_mut() += 1;
    ok("what's inside, with the lock to oneself", m.into_inner() == 6);
    // try_lock never says no to a free lock (the weak kind could), 10 million times.
    let free = Mutex::new(());
    ok("a free lock is never refused", (0..10_000_000).all(|_| free.try_lock().is_some()));
    // Once: sixteen threads at once, the maker called once, all given the same.
    let made = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let gate = Arc::new(std::sync::Barrier::new(16));
    let threads: Vec<_> = (0..16u64).map(|k| { let (made, gate) = (made.clone(), gate.clone()); std::thread::spawn(move || { gate.wait(); *ONCE.call_once(|| { made.fetch_add(1, std::sync::atomic::Ordering::SeqCst); std::thread::sleep(std::time::Duration::from_millis(20)); 1000 + k }) }) }).collect();
    let got: Vec<u64> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    ok("sixteen threads filling one Once: filled once", made.load(std::sync::atomic::Ordering::SeqCst) == 1);
    ok("and all given the same value", got.iter().all(|v| *v == got[0]) && ONCE.get() == Some(&got[0]) && ONCE.is_completed());
    let empty: Once<String> = Once::new();
    ok("an empty Once says so", empty.get().is_none() && !empty.is_completed());
    // Lazy: made when first read, once, from many threads.
    ok("a Lazy isn't made before it's read", MADE.load(std::sync::atomic::Ordering::SeqCst) == 0);
    let gate = Arc::new(std::sync::Barrier::new(16));
    let threads: Vec<_> = (0..16).map(|_| { let gate = gate.clone(); std::thread::spawn(move || { gate.wait(); LAZY.iter().sum::<u32>() }) }).collect();
    let sums: Vec<u32> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    ok("sixteen threads reading one Lazy: made once, the same for all", MADE.load(std::sync::atomic::Ordering::SeqCst) == 1 && sums.iter().all(|s| *s == 499_500));
    // What a Once holds is dropped with it, once.
    struct Counts(Arc<std::sync::atomic::AtomicU32>);
    impl Drop for Counts { fn drop(&mut self) { self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst); } }
    let drops = Arc::new(std::sync::atomic::AtomicU32::new(0));
    {
        let once = Once::new();
        once.call_once(|| Counts(drops.clone()));
        let never: Once<Counts> = Once::new();
        drop(never);
    }
    ok("what a Once holds is dropped with it, once", drops.load(std::sync::atomic::Ordering::SeqCst) == 1);

    println!("What the boot loader hands over:");
    let words = |r: *const u64, n: usize| unsafe { std::slice::from_raw_parts(r, n).to_vec() };
    // Sizes, as the protocol lays them out (bytes).
    for (what, size, want) in [
        ("a plain request (mark, revision, answer)", size_of::<FramebufferRequest>(), 48),
        ("the stack request (and how many bytes)", size_of::<StackSizeRequest>(), 56),
        ("the files request (and the files it names: none)", size_of::<ModuleRequest>(), 64),
        ("the cores request (and its flags)", size_of::<MpRequest>(), 56),
        ("the base revision", size_of::<BaseRevision>(), 24),
        ("a stretch of memory", size_of::<Entry>(), 24),
        ("a screen mode", size_of::<VideoMode>(), 40),
        ("a file", size_of::<File>(), 112),
        ("a core", size_of::<Cpu>(), 40),
        ("the cores' answer", size_of::<MpResponse>(), 40),
        ("the mark before the requests", size_of::<RequestsStartMarker>(), 32),
        ("the mark after them", size_of::<RequestsEndMarker>(), 16),
    ] {
        ok(&format!("{what}: {want} bytes"), size == want);
    }
    // Numbers, as a loader looks for them.
    ok("the screen request's mark, revision 0, no answer yet", words(&FB as *const _ as *const u64, 6) == [0xc7b1dd30df4c8b88, 0x0a82e883a194f07b, 0x9d5827dcd881dd75, 0xa3148604f6fab11b, 0, 0]);
    ok("the stack request says a megabyte, after its answer's place", words(&STACK as *const _ as *const u64, 7)[4..] == [0, 0, 1 << 20]);
    ok("the files request is revision 1 and names no files", words(&MODS as *const _ as *const u64, 8)[4..] == [1, 0, 0, 0]);
    ok("the cores request's mark, revision 0, no flags", words(&MP as *const _ as *const u64, 7)[2..] == [0x95a67b819a1b857e, 0xa0b61b723b6a73e0, 0, 0, 0]);
    ok("the base revision asks for 3", words(&BASE as *const _ as *const u64, 3) == [0xf9562b2d5c95a6c8, 0x6a7b384944536bdc, 3]);
    ok("with no loader, no answer and no revision agreed", FB.get_response().is_none() && !BASE.is_supported());
    // An answer as a loader leaves it: two screens, the first with what its monitor says
    // and a list of modes.
    #[repr(C)]
    struct Fb {
        addr: u64,
        width: u64,
        height: u64,
        pitch: u64,
        bpp: u16,
        model: u8,
        masks: [u8; 6],
        unused: [u8; 7],
        edid_size: u64,
        edid: u64,
        mode_count: u64,
        modes: u64,
    }
    ok("a screen, as the protocol lays it out: 80 bytes", size_of::<Fb>() == 80);
    let mode = VideoMode { pitch: 4096, width: 1024, height: 768, bpp: 32, memory_model: 1, red_mask_size: 8, red_mask_shift: 16, green_mask_size: 8, green_mask_shift: 8, blue_mask_size: 8, blue_mask_shift: 0 };
    let modes = [&mode as *const VideoMode as u64];
    let edid = [7u8; 128];
    let first = Fb { addr: 0x1000, width: 1920, height: 1080, pitch: 7680, bpp: 32, model: 1, masks: [8, 16, 8, 8, 8, 0], unused: [0; 7], edid_size: 128, edid: edid.as_ptr() as u64, mode_count: 1, modes: modes.as_ptr() as u64 };
    let second = Fb { addr: 0x2000, width: 800, height: 600, pitch: 3200, bpp: 24, model: 1, masks: [8, 0, 8, 8, 8, 16], unused: [0; 7], edid_size: 0, edid: 0, mode_count: 0, modes: 0 };
    let screens = [&first as *const Fb as u64, &second as *const Fb as u64];
    let answer = [1u64, 2, screens.as_ptr() as u64];
    unsafe { ((&FB as *const _ as *mut u64).add(5)).write_volatile(answer.as_ptr() as u64) };
    let got: Vec<Framebuffer> = FB.get_response().map(|r| r.framebuffers().collect()).unwrap_or_default();
    ok("an answer written into the request is found: two screens", got.len() == 2);
    if got.len() == 2 {
        ok("the first screen's place, size, row length and bits", (got[0].addr() as u64, got[0].width(), got[0].height(), got[0].pitch(), got[0].bpp()) == (0x1000, 1920, 1080, 7680, 32));
        ok("where its red, green and blue are in a pixel", (got[0].red_mask_shift(), got[0].green_mask_shift(), got[0].blue_mask_shift()) == (16, 8, 0));
        ok("what its monitor says about itself", got[0].edid().map(|e| (e.len(), e[5])) == Some((128, 7)));
        ok("its list of modes", got[0].modes().map(|m| (m.len(), m[0].width, m[0].height, m[0].bpp)) == Some((1, 1024, 768, 32)));
        ok("the second screen: 24 bits, blue first, no monitor's words, no modes", (got[1].bpp(), got[1].red_mask_shift(), got[1].blue_mask_shift(), got[1].edid().is_none(), got[1].modes().map(|m| m.len())) == (24, 0, 16, true, Some(0)));
    }
    println!("{} checks, {} failed", checks, failed);
    if failed > 0 {
        std::process::exit(1);
    }
}
