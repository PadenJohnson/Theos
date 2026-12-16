//! basetest: the pieces under everything else in Theos, tried on the computer they're
//! written on.
//!
//! - Theos's own locks (`src/sync.rs`: `Mutex`, `Once`, `Lazy`), which took the place of the
//!   `spin` library: many threads at one number and one list, nothing lost; a value made
//!   once however many ask at the same moment.
//! - What the boot loader hands the kernel (`src/handover.rs`), which took the place of the
//!   `limine` library: every request and answer as big as the protocol says and with its
//!   numbers, and an answer read back as a loader would leave it.
//! - The PC processor's tables (`src/x86.rs`), which took the place of the `x86_64`
//!   library: a core's segments, its task state, an interrupt table's entries and the
//!   frame an interrupt leaves, each against the processor manual's own layout; and the
//!   page tables, on pretend memory: pages put in and found again, tables made on the way
//!   only where there were none.
//!
//! Usage: cargo run --release --target <this computer>   (e.g. aarch64-unknown-linux-gnu)

#[path = "../../../src/sync.rs"]
#[allow(dead_code)]
mod sync;
#[path = "../../../src/handover.rs"]
#[allow(dead_code)]
mod handover;
#[path = "../../../src/x86.rs"]
#[allow(dead_code)]
mod x86;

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
    println!("The PC processor's tables:");
    // A core's segments, as the processor manual lays a segment's entry out (and as every
    // 64-bit system writes these four).
    let seg = x86::segments(0xFFFF_8000_1234_5670);
    ok("no segment, then Theos's code (64-bit, ring 0) and data", seg[0] == 0 && seg[1] == 0x00AF_9B00_0000_FFFF && seg[2] == 0x00CF_9300_0000_FFFF);
    ok("an app's data and code (ring 3)", seg[5] == 0x00CF_F300_0000_FFFF && seg[6] == 0x00AF_FB00_0000_FFFF);
    ok("each where its number says (code 0x08, data 0x10, task state 0x18, an app's 0x28 and 0x30)", (x86::KERNEL_CODE, x86::KERNEL_DATA, x86::TASK_STATE, x86::USER_DATA & !3, x86::USER_CODE & !3) == (0x08, 0x10, 0x18, 0x28, 0x30));
    // The task state's entry: its address in three pieces, 104 bytes long, there, "not in use".
    let (low, high) = (seg[3], seg[4]);
    let base = (low >> 16 & 0xFF_FFFF) | (low >> 56 & 0xFF) << 24 | high << 32;
    ok("the task state's entry: where it is, 104 bytes, there, a 64-bit task state not in use", base == 0xFFFF_8000_1234_5670 && low & 0xFFFF == 103 && low >> 40 & 0xFF == 0x89 && high >> 32 == 0);
    // The task state itself.
    let mut ts = x86::TaskState::new(0x1111_2222_3333_4444, 0x5555_6666_7777_8888);
    let bytes = |t: &x86::TaskState| -> Vec<u8> { t.0.iter().flat_map(|w| w.to_le_bytes()).collect() };
    let at = |b: &[u8], i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
    let b = bytes(&ts);
    ok("a task state: 104 bytes, the stack out of an app at byte 4, a double fault's at 36", b.len() == 104 && at(&b, 4) == 0x1111_2222_3333_4444 && at(&b, 36) == 0x5555_6666_7777_8888);
    ok("and no table of ports (it starts where the task state ends)", u16::from_le_bytes([b[102], b[103]]) == 104 && b[..4] == [0; 4] && b[12..36] == [0; 24] && b[44..102] == [0; 58]);
    ts.set_rsp0(0xAAAA_BBBB_CCCC_DDDD);
    let b = bytes(&ts);
    ok("a new stack out of an app changes that and nothing else", at(&b, 4) == 0xAAAA_BBBB_CCCC_DDDD && at(&b, 36) == 0x5555_6666_7777_8888);
    // An interrupt table's entry.
    let gate = |g: x86::Gate| -> [u8; 16] { unsafe { std::mem::transmute(g) } };
    let g = gate(x86::Gate::new(0xFFFF_FFFF_8012_3456, 0, false));
    ok("an interrupt's entry: 16 bytes, the handler's address in three pieces, Theos's code segment", size_of::<x86::Gate>() == 16 && g == [0x56, 0x34, 0x08, 0x00, 0x00, 0x8E, 0x12, 0x80, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0]);
    ok("on a stack of its own (the double fault's), and one an app may ask for", gate(x86::Gate::new(0, 1, false))[4..6] == [1, 0x8E] && gate(x86::Gate::new(0, 0, true))[5] == 0xEE);
    // The exceptions the processor gives a code for (the manual's list).
    let with_code: Vec<u8> = (0..=255u8).filter(|v| x86::has_error_code(*v)).collect();
    ok("the exceptions that come with a code: 8, 10 to 14, 17, 21, 29, 30", with_code == [8, 10, 11, 12, 13, 14, 17, 21, 29, 30]);
    // What an interrupt leaves: fifteen registers, the vector, the code, the processor's five.
    let f: x86::Frame = unsafe { std::mem::zeroed() };
    let off = |p: *const u64| p as usize - &f as *const x86::Frame as usize;
    ok("an interrupt's frame: 22 numbers, the vector at 120, where it was at 136, its stack at 160", size_of::<x86::Frame>() == 176 && (off(&f.rax), off(&f.r15), off(&f.vector), off(&f.error), off(&f.rip), off(&f.cs), off(&f.rflags), off(&f.rsp), off(&f.ss)) == (0, 112, 120, 128, 136, 144, 152, 160, 168));
    let mut app = unsafe { std::mem::zeroed::<x86::Frame>() };
    app.cs = x86::USER_CODE as u64;
    ok("an interrupt out of an app is known by its code segment", app.in_app() && !f.in_app());
    let mut float = x86::FloatState([0; 512]);
    float.set_settings(0x1F80);
    ok("the floating-point settings are bytes 24 to 27 of the saved state", size_of::<x86::FloatState>() == 512 && float.0[24..28] == [0x80, 0x1F, 0, 0] && float.settings() == x86::FLOAT_SETTINGS);
    // Page tables, on pretend memory: 64 pages, a page's "physical address" its place in them.
    {
        use x86::page;
        #[repr(C, align(4096))]
        struct Pages([[u64; 512]; 64]);
        let mut memory = Box::new(Pages([[0; 512]; 64]));
        let direct = memory.0.as_mut_ptr() as u64;
        // (Page 0 is the top table; `next` is the next page nobody has taken, so the
        // tables made so far are `next - 1`.)
        let next = std::cell::Cell::new(1u64);
        let mut new_table = || {
            (next.get() < 60).then(|| {
                next.set(next.get() + 1);
                (next.get() - 1) * 4096
            })
        };
        let flags = page::PRESENT | page::WRITABLE | page::NO_CACHE;
        let first = unsafe { page::map(0, direct, 0xFFFF_C000_0000_0000, 0xFEC0_0000, flags, &mut new_table) };
        let second = unsafe { page::map(0, direct, 0xFFFF_C000_0000_1000, 0xFEE0_0000, flags, &mut new_table) };
        let far = unsafe { page::map(0, direct, 0xFFFF_C080_0000_0000, 0x1_2345_6000, flags | page::PAT, &mut new_table) };
        ok("three pages put in: three tables made for the first, none for its neighbour, three for one far off", first.is_ok() && second.is_ok() && far.is_ok() && next.get() - 1 == 6);
        let found = unsafe { page::lookup(0, direct, 0xFFFF_C000_0000_1ABC) };
        ok("an address is found again, at the last level, with what was asked for it", found.map(|(e, level)| (e & page::ADDRESS, e & 0xFFF, level)) == Some((0xFEE0_0000, flags, 1)) && found.map(|f| page::address(f, 0xFFFF_C000_0000_1ABC)) == Some(0xFEE0_0ABC));
        ok("the far one keeps its extra flag", unsafe { page::lookup(0, direct, 0xFFFF_C080_0000_0000) }.map(|(e, _)| e) == Some(0x1_2345_6000 | flags | page::PAT));
        ok("nothing is found where nothing was put", unsafe { page::lookup(0, direct, 0xFFFF_C000_0000_2000) }.is_none() && unsafe { page::lookup(0, direct, 0x1000) }.is_none());
        ok("a page already there isn't put over", unsafe { page::map(0, direct, 0xFFFF_C000_0000_0000, 0x5000, flags, &mut new_table) } == Err("something is already there"));
        // A big page (2 MiB) left by a loader: found at its level, and not mapped through.
        let table3 = unsafe { page::lookup(0, direct, 0xFFFF_C000_0000_0000) }.is_some();
        let top = memory.0[0][(0xFFFF_C000_0000_0000u64 >> 39 & 511) as usize] & page::ADDRESS;
        let third = memory.0[(top / 4096) as usize][0] & page::ADDRESS;
        memory.0[(third / 4096) as usize][5] = 0x4000_0000 | page::PRESENT | page::WRITABLE | page::BIG;
        let big = unsafe { page::lookup(0, direct, 0xFFFF_C000_00A1_2345) };
        ok("a big page is found whole, and an address inside it worked out", table3 && big.map(|(_, level)| level) == Some(2) && big.map(|f| page::address(f, 0xFFFF_C000_00A1_2345)) == Some(0x4001_2345));
        ok("and nothing is put inside it", unsafe { page::map(0, direct, 0xFFFF_C000_00A0_0000, 0x7000, flags, &mut new_table) } == Err("a big page is already there"));
        let mut none = || None;
        ok("with no memory for a table, it says so", unsafe { page::map(0, direct, 0xFFFF_D000_0000_0000, 0x7000, flags, &mut none) } == Err("no memory for a page table"));
    }
    println!("{} checks, {} failed", checks, failed);
    if failed > 0 {
        std::process::exit(1);
    }
}
