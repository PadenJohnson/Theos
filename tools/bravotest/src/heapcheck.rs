//! The heap's big blocks (`src/parts/heap.bravo`, what the kernel's memory rests on) held to
//! the allocator in Rust it took the place of (`src/tlsf.rs`): the same requests made of both,
//! each in memory of its own, the same address given for every one, and every block, link and
//! list the same when the two are walked. First its machine code, gone into as the kernel goes
//! into it (`src/bigheap.rs`), on runs of requests made up and on runs noted down from Theos
//! itself (`heap/*.txt`); then the same program as instructions, over a memory that's only
//! pretended, at addresses like the kernel's own (which have their top bit set).

use std::alloc::{alloc, Layout};
use std::path::PathBuf;
use std::time::Instant;

use bravotest::alone::Way;
use bravotest::bigheap::{Big, Functions, WORDS};
use bravotest::bravo::{self, run::Host};

use crate::host_parts::{given, run_with, Value};
use crate::six::Dice;
use crate::Score;

#[allow(dead_code)]
#[path = "../../../src/tlsf.rs"]
mod tlsf;
use tlsf::Tlsf;

/// (More than it takes: the kernel's is as much as it takes, as `bravoc` counts it.)
type Ours = Big<512, 16>;

fn folder() -> PathBuf {
    std::env::var_os("BRAVO_PARTS").map_or_else(|| crate::host_parts::home().join("../../src/parts"), PathBuf::from)
}

fn source() -> String {
    std::fs::read_to_string(folder().join("heap.bravo")).unwrap_or_default()
}

fn find(used: &str) -> Result<String, String> {
    std::fs::read_to_string(folder().join(format!("{}.bravo", used))).map_err(|e| e.to_string())
}

/// The part made for this computer and put where it can be run.
fn ready() -> Result<&'static Functions, String> {
    let lay = bravo::native::layout().ok_or("values here aren't laid out as machine code takes them")?;
    let mut code = bravo::compile_alone(&source(), "heap", &mut find).map_err(|p| p.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n"))?;
    let part = bravo::alone::made(std::env::consts::ARCH, lay, &mut code).map_err(|(line, why)| format!("line {}: {}", bravo::line_of(line), why))?;
    if part.places > 512 || part.calls > 16 {
        return Err(format!("it takes {} places and {} calls, and there's room here for 512 and 16", part.places, part.calls));
    }
    let at = crate::runnable(&part.machine).ok_or("there's nowhere here to run it")?;
    let way = |name: &str| -> Result<Way, String> {
        let f = part.functions.iter().find(|f| f.name == name).ok_or_else(|| format!("it has no `{}`", name))?;
        let gives: Vec<(u32, u32)> = f.gives.iter().map(|(pc, place)| (*pc, place.unwrap_or(u32::MAX))).collect();
        Ok(Way { name: Box::leak(name.to_string().into_boxed_str()), at: f.at, params: f.params, truth: f.truth, gives: Box::leak(gives.into_boxed_slice()) })
    };
    Ok(Box::leak(Box::new(Functions {
        code: at as *const u8,
        whole: lay.whole as u64,
        words_long: way("words_long")?,
        region: way("region")?,
        take: way("take")?,
        give: way("give")?,
        stretch: way("stretch")?,
        next_free: way("next_free")?,
    })))
}

/// Memory for a heap: so many bytes, at a multiple of 2 MB (so two of them lie alike, whatever
/// is asked to be lined up).
fn memory(size: usize) -> *mut u8 {
    unsafe { alloc(Layout::from_size_align(size, 2 << 20).unwrap()) }
}

/// A request: so many bytes lined up to so many, the one handed out at this place among those
/// not given back yet given back, or that one made so many bytes.
#[derive(Clone, Copy, Debug)]
enum Ask {
    Take(usize, usize),
    Give(usize),
    Resize(usize, usize),
}

/// Requests made up: `many` of them, of sizes up to `most` (most small, some middling, a few
/// large), as a program of any kind might ask.
fn made_up(d: &mut Dice, many: usize, most: usize) -> Vec<Ask> {
    let (mut all, mut live) = (Vec::new(), 0usize);
    for _ in 0..many {
        let op = d.below(100);
        if op < 52 || live == 0 {
            let size = match d.below(100) {
                0..=4 => d.below(40),
                5..=64 => 1 + d.below(4096.min(most as u64)),
                65..=94 => 1 + d.below((256 << 10).min(most as u64)),
                _ => 1 + d.below(most as u64),
            };
            let line_up = match d.below(100) {
                0..=79 => 16,
                80..=84 => 1 << d.below(4),
                85..=91 => 32 << d.below(2),
                92..=97 => 4096,
                _ => 65536,
            };
            all.push(Ask::Take(size as usize, line_up as usize));
            live += 1;
        } else if op < 88 {
            all.push(Ask::Give(d.below(live as u64) as usize));
            live -= 1;
        } else {
            let size = if d.below(2) == 0 { 1 + d.below(64 << 10) } else { 1 + d.below(most as u64) };
            all.push(Ask::Resize(d.below(live as u64) as usize, size as usize));
        }
    }
    all
}

/// Regions of every small size, where there's only just room for a block or not, each asked for
/// what it has; two of them in one heap, used up and given back; and more asked for than any
/// computer has, up to the most that can be: none of it, and the rest as it was.
fn at_the_edges(with: &'static Functions) -> Result<String, String> {
    const SIZE: usize = 1 << 20;
    let (a, b) = (memory(SIZE), memory(SIZE));
    let place = |p: *mut u8, base: *mut u8| if p.is_null() { usize::MAX } else { p as usize - base as usize };
    let mut tried = 0;
    let said = (|| {
        for at in [0usize, 1, 8, 15, 16] {
            for size in 0..200 {
                let mut theirs = Tlsf::new();
                let mut ours: Box<Ours> = Box::new(Big::new(with));
                unsafe {
                    theirs.add_region(a.add(at), size);
                    ours.add_region(b.add(at), size);
                }
                let first = ours.words()[2];
                for _ in 0..4 {
                    let (p, q) = (place(theirs.alloc(16, 16), a), place(ours.alloc(16, 16), b));
                    if p != q {
                        return Err(format!("a region of {} bytes from {}: 16 bytes at {:#x}, and the Rust gives {:#x}", size, at, q, p));
                    }
                }
                let room = (at + size) as i64 / 16 * 16 - at.next_multiple_of(16) as i64;
                if first != if room <= 48 { 0 } else { room as u64 } {
                    return Err(format!("a region of {} bytes from {}: it says there are {} in all", size, at, first));
                }
                tried += 1;
            }
        }
        let mut theirs = Tlsf::new();
        let mut ours: Box<Ours> = Box::new(Big::new(with));
        unsafe {
            for (at, size) in [(0, 300_000), (400_000, 200_000)] {
                theirs.add_region(a.add(at), size);
                ours.add_region(b.add(at), size);
            }
        }
        let mut live = Vec::new();
        let huge = [1usize << 44, (1 << 45) - 1, 1 << 45, (1 << 45) + 1, 1 << 46, 1 << 47, 1 << 48, 1 << 62, isize::MAX as usize - 64, isize::MAX as usize - 15, isize::MAX as usize];
        for k in 0..60 {
            let size = 9_000 - k * 37;
            let (p, q) = (theirs.alloc(size, 16), ours.alloc(size, 16));
            if place(p, a) != place(q, b) {
                return Err(format!("two regions in one heap: {} bytes at {:#x}, and the Rust gives {:#x}", size, place(q, b), place(p, a)));
            }
            if !p.is_null() {
                live.push((p, q));
            }
            let much = huge[k % huge.len()];
            let (p, q) = live[k % live.len()];
            let none = ours.alloc(much, 16).is_null() && ours.alloc(8192, 1 << (12 + k % 51)).is_null() == theirs.alloc(8192, 1 << (12 + k % 51)).is_null() && unsafe { ours.realloc(q, 1, much, 16) }.is_null();
            let _ = p;
            if !none {
                return Err(format!("{:#x} bytes: there's no such room, and it was given", much));
            }
            tried += 3;
        }
        for (p, q) in live {
            unsafe {
                theirs.dealloc(p);
                ours.dealloc(q);
            }
        }
        let (mut free, mut free_too) = (Vec::new(), Vec::new());
        theirs.for_each_free(|at, n| free.push((at - a as usize, n)));
        ours.for_each_free(|at, n| free_too.push((at - b as usize, n)));
        match apart(&free_too, &free) {
            Some(why) => Err(format!("two regions in one heap, with what was taken given back: {}", why)),
            None => Ok(format!("{} tried", tried)),
        }
    })();
    unsafe {
        std::alloc::dealloc(a, Layout::from_size_align(SIZE, 2 << 20).unwrap());
        std::alloc::dealloc(b, Layout::from_size_align(SIZE, 2 << 20).unwrap());
    }
    said
}

/// Requests noted down from Theos (`heap/NAME.txt`): a line each, `t SIZE LINED_UP`,
/// `g WHICH` or `r WHICH SIZE`, where WHICH counts the `t` lines from 0.
fn noted(text: &str) -> Vec<Ask> {
    let (mut all, mut live): (Vec<Ask>, Vec<usize>) = (Vec::new(), Vec::new());
    let mut taken = 0;
    for l in text.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        let n = |k: usize| w.get(k).and_then(|w| w.parse::<usize>().ok()).unwrap_or(0);
        match w.first() {
            Some(&"t") => {
                all.push(Ask::Take(n(1), n(2)));
                live.push(taken);
                taken += 1;
            }
            Some(&"g") => {
                let Some(at) = live.iter().position(|t| *t == n(1)) else { continue };
                // (As `both` takes one out of those it has: the last put in its place.)
                live.swap_remove(at);
                all.push(Ask::Give(at));
            }
            Some(&"r") => {
                let Some(at) = live.iter().position(|t| *t == n(1)) else { continue };
                all.push(Ask::Resize(at, n(2)));
            }
            _ => {}
        }
    }
    all
}

/// Every block of a heap from the beginning of its region, as the words each begins with say,
/// with addresses told from where the region begins.
fn blocks(base: usize, size: usize, word: &mut dyn FnMut(usize) -> u64) -> Vec<[u64; 5]> {
    let from = |w: u64| if w == 0 { u64::MAX } else { w.wrapping_sub(base as u64) };
    let (mut at, mut all) = (0usize, Vec::new());
    while at + 16 <= size {
        let (before, says) = (word(base + at), word(base + at + 8));
        let free = says & 1 != 0;
        all.push([at as u64, from(before), says, if free { from(word(base + at + 16)) } else { 0 }, if free { from(word(base + at + 24)) } else { 0 }]);
        if says & !15 == 0 {
            break;
        }
        at += 16 + (says & !15) as usize;
        if all.len() > 2_000_000 {
            break;
        }
    }
    all
}

/// What the heap's own words should be, by its blocks: which rows and lists have anything,
/// how much is free and how much there is, and the first of each list.
fn words_by(base: usize, size: usize, blocks: &[[u64; 5]]) -> Vec<u64> {
    let mut w = vec![0u64; WORDS];
    for b in blocks.iter().filter(|b| b[2] & 1 != 0) {
        let room = (b[2] & !15) as usize;
        let (row, place) = if room < 512 {
            (0, room / 16)
        } else {
            let top = usize::BITS as usize - 1 - room.leading_zeros() as usize;
            (top - 8, (room >> (top - 5)) ^ 32)
        };
        w[0] |= 1 << row;
        w[1] += room as u64;
        w[3 + row] |= 1 << place;
        if b[4] == u64::MAX {
            w[42 + row * 32 + place] = base as u64 + b[0];
        }
    }
    w[2] = (size & !15) as u64;
    w
}

/// The first thing that isn't the same in two lists of anything.
fn apart<T: PartialEq + std::fmt::Debug>(a: &[T], b: &[T]) -> Option<String> {
    if a == b {
        return None;
    }
    let k = a.iter().zip(b).position(|(a, b)| a != b).unwrap_or(a.len().min(b.len()));
    Some(format!("number {}: {:?} and not {:?} ({} and {} of them)", k, a.get(k), b.get(k), a.len(), b.len()))
}

/// The same requests made of both, each step's answer the same: how many of each there were,
/// and the first thing that went otherwise. `look`: how often the two are walked.
fn both(asks: &[Ask], size: usize, look: usize, with: &'static Functions) -> Result<String, String> {
    let (a, b) = (memory(size), memory(size));
    if a.is_null() || b.is_null() {
        return Err(String::from("there's no memory here to try it in"));
    }
    let mut theirs = Tlsf::new();
    let mut ours: Box<Ours> = Box::new(Big::new(with));
    unsafe {
        theirs.add_region(a, size);
        ours.add_region(b, size);
    }
    let said = (|| {
        let mut live: Vec<(usize, usize, usize, u8)> = Vec::new();
        let (mut taken, mut given, mut resized, mut moved, mut none) = (0, 0, 0, 0, 0);
        let place = |p: *mut u8, base: *mut u8| if p.is_null() { usize::MAX } else { p as usize - base as usize };
        // (Ours filled with a pattern of its own each: what's handed out is nobody else's.)
        let mark = |at: usize, size: usize, seed: u8| unsafe {
            for k in (0..size.min(64)).chain(size.saturating_sub(64)..size) {
                *b.add(at + k) = (k as u8).wrapping_mul(31).wrapping_add(seed);
            }
        };
        let intact = |at: usize, size: usize, seed: u8, upto: usize| unsafe { (0..size.min(64)).chain(size.saturating_sub(64)..size).filter(|k| *k < upto).all(|k| *b.add(at + k) == (k as u8).wrapping_mul(31).wrapping_add(seed)) };
        for (step, ask) in asks.iter().enumerate() {
            match *ask {
                Ask::Take(size, line_up) => {
                    let (p, q) = (place(theirs.alloc(size, line_up), a), place(ours.alloc(size, line_up), b));
                    if p != q {
                        return Err(format!("step {}: {} bytes lined up to {}: {:#x}, and the Rust gives {:#x}", step, size, line_up, q, p));
                    }
                    if p == usize::MAX {
                        // (Kept in its turn, as nothing: the requests count on it.)
                        none += 1;
                    } else {
                        mark(q, size, step as u8);
                        taken += 1;
                    }
                    live.push((p, size, line_up, step as u8));
                }
                Ask::Give(k) => {
                    let (p, size, _, seed) = live.swap_remove(k);
                    if p != usize::MAX {
                        if !intact(p, size, seed, size) {
                            return Err(format!("step {}: what was kept in the {} bytes at {:#x} had been written over", step, size, p));
                        }
                        unsafe {
                            theirs.dealloc(a.add(p));
                            ours.dealloc(b.add(p));
                        }
                        given += 1;
                    }
                }
                Ask::Resize(k, size) => {
                    let (p, was, line_up, seed) = live[k];
                    if p != usize::MAX {
                        let (q, r) = unsafe { (place(theirs.realloc(a.add(p), was, size, line_up), a), place(ours.realloc(b.add(p), was, size, line_up), b)) };
                        if q != r {
                            return Err(format!("step {}: {} bytes at {:#x} made {}: {:#x}, and the Rust gives {:#x}", step, was, p, size, r, q));
                        }
                        if q == usize::MAX {
                            none += 1;
                        } else {
                            if !intact(r, was, seed, was.min(size)) {
                                return Err(format!("step {}: what was kept in the {} bytes at {:#x} wasn't all there when they were made {}", step, was, p, size));
                            }
                            mark(r, size, step as u8);
                            live[k] = (q, size, line_up, step as u8);
                            resized += 1;
                            moved += (p != q) as u32;
                        }
                    }
                }
            }
            if step % look == look - 1 || step + 1 == asks.len() {
                let mut read = |at: usize| unsafe { *(at as *const u64) };
                let (x, y) = (blocks(a as usize, size, &mut read), blocks(b as usize, size, &mut read));
                if let Some(why) = apart(&y, &x) {
                    return Err(format!("after step {}, walking both (where it is, the one before, its room and bits, the next and the one before in its list): {}", step, why));
                }
                if let Some(why) = apart(&ours.words()[..], &words_by(b as usize, size, &y)) {
                    return Err(format!("after step {}, its own words against its blocks: {}", step, why));
                }
                let (mut free, mut free_too) = (Vec::new(), Vec::new());
                theirs.for_each_free(|at, n| free.push((at - a as usize, n)));
                ours.for_each_free(|at, n| free_too.push((at - b as usize, n)));
                if let Some(why) = apart(&free_too, &free) {
                    return Err(format!("after step {}, where nothing is kept, one after another: {}", step, why));
                }
            }
        }
        // Everything given back is one free block again.
        for (p, ..) in live {
            if p != usize::MAX {
                unsafe {
                    theirs.dealloc(a.add(p));
                    ours.dealloc(b.add(p));
                }
            }
        }
        let mut read = |at: usize| unsafe { *(at as *const u64) };
        let end = blocks(b as usize, size, &mut read);
        if end.len() != 2 || end[0][2] != (size - 32) as u64 | 1 {
            return Err(format!("with everything given back there are {} blocks, and the first says {:#x}", end.len(), end[0][2]));
        }
        Ok(format!("{} taken, {} given back, {} made another size ({} moved), {} refused for want of room", taken, given, resized, moved, none))
    })();
    unsafe {
        std::alloc::dealloc(a, Layout::from_size_align(size, 2 << 20).unwrap());
        std::alloc::dealloc(b, Layout::from_size_align(size, 2 << 20).unwrap());
    }
    said
}

/// A memory that's only pretended: the heap's own words, then its region.
struct Pretend {
    base: i64,
    words: Vec<i64>,
}

impl Host for Pretend {
    fn show(&mut self, _line: &str) {}
    fn carry_on(&mut self) -> bool {
        true
    }
    fn kit(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        let (Some(Value::Whole(at)), "memory") = (args.first(), kit) else { return Err(format!("`{}` isn't here", kit)) };
        let far = at.wrapping_sub(self.base);
        if far < 0 || far & 7 != 0 || far as usize / 8 >= self.words.len() {
            return Err(format!("there's no memory at {:#x}", at));
        }
        match (function, args.get(1)) {
            ("word_at", None) => Ok(Value::Whole(self.words[far as usize / 8])),
            ("put_word", Some(Value::Whole(v))) => {
                self.words[far as usize / 8] = *v;
                Ok(Value::Nothing)
            }
            _ => Err(format!("`{}` isn't here", function)),
        }
    }
}

/// The program as instructions, over a pretended memory, held to the Rust likewise.
fn as_instructions(asks: &[Ask], size: usize) -> Result<String, String> {
    given("heap_instructions", &source(), &folder());
    let a = memory(size);
    let mut theirs = Tlsf::new();
    unsafe { theirs.add_region(a, size) };
    // (Where the kernel's heap is, or near enough: the top bit of an address is its sign.)
    let heap = 0xFFFF_8000_0000_0000u64 as i64;
    let region = heap + (2 << 20);
    let mut memory = Pretend { base: heap, words: vec![0; ((2 << 20) + size) / 8] };
    let mut ask = |function: &str, given: &[i64]| -> Result<i64, String> {
        match run_with("heap_instructions", function, given.iter().map(|v| Value::Whole(*v)).collect(), &mut memory)? {
            Value::Whole(v) => Ok(v),
            Value::Truth(t) => Ok(t as i64),
            _ => Ok(0),
        }
    };
    let said = (|| {
        if ask("words_long", &[])? as usize != WORDS * 8 {
            return Err(format!("its own words are {} bytes, and the kernel has room for {}", ask("words_long", &[])?, WORDS * 8));
        }
        ask("region", &[heap, region, size as i64])?;
        let mut live: Vec<(usize, usize, usize)> = Vec::new();
        for (step, asked) in asks.iter().enumerate() {
            let (p, q) = match *asked {
                Ask::Take(size, line_up) => {
                    let p = theirs.alloc(size, line_up);
                    let q = ask("take", &[heap, size as i64, line_up as i64])?;
                    live.push((if p.is_null() { usize::MAX } else { p as usize - a as usize }, size, line_up));
                    (p, q)
                }
                Ask::Give(k) => {
                    let (p, ..) = live.swap_remove(k);
                    if p != usize::MAX {
                        unsafe { theirs.dealloc(a.add(p)) };
                        ask("give", &[heap, region + p as i64])?;
                    }
                    continue;
                }
                Ask::Resize(k, size) => {
                    let (p, was, line_up) = live[k];
                    if p == usize::MAX {
                        continue;
                    }
                    let q = unsafe { theirs.realloc(a.add(p), was, size, line_up) };
                    let at = region + p as i64;
                    let mut r = at;
                    if ask("stretch", &[heap, at, size as i64])? == 0 {
                        r = ask("take", &[heap, size as i64, line_up as i64])?;
                        if r != 0 {
                            ask("give", &[heap, at])?;
                        }
                    }
                    if !q.is_null() {
                        live[k] = (q as usize - a as usize, size, line_up);
                    }
                    (q, r)
                }
            };
            let (p, q) = (if p.is_null() { -1 } else { p as i64 - a as i64 }, if q == 0 { -1 } else { q - region });
            if p != q {
                return Err(format!("step {} ({:?}): {:#x}, and the Rust gives {:#x}", step, asked, q, p));
            }
        }
        let mut free = Vec::new();
        theirs.for_each_free(|at, n| free.push((at - a as usize, n)));
        let (mut free_too, mut block) = (Vec::new(), 0);
        loop {
            block = ask("next_free", &[heap, block])?;
            if block == 0 {
                break;
            }
            free_too.push(block);
        }
        // (The Rust leaves out the smallest, which has no room past its links.)
        let mut all = Vec::new();
        for b in free_too {
            all.push(((b - region) as usize + 32, ask("room_of", &[b])? as usize));
        }
        let free_too: Vec<(usize, usize)> = all.into_iter().filter(|(_, room)| *room > 16).map(|(at, room)| (at, room - 16)).collect();
        match apart(&free_too, &free) {
            Some(why) => Err(format!("where nothing is kept at the end: {}", why)),
            None => Ok(format!("{} requests", asks.len())),
        }
    })();
    unsafe { std::alloc::dealloc(a, Layout::from_size_align(size, 2 << 20).unwrap()) };
    said
}

/// The same work on one and the other, for how long each takes: microseconds a request.
fn timed(asks: &[Ask], size: usize, with: &'static Functions) -> (f64, f64) {
    let run = |take: &mut dyn FnMut(usize, usize) -> *mut u8, give: &mut dyn FnMut(*mut u8), resize: &mut dyn FnMut(*mut u8, usize, usize, usize) -> *mut u8| {
        let mut live: Vec<(*mut u8, usize, usize)> = Vec::with_capacity(asks.len());
        let t = Instant::now();
        for ask in asks {
            match *ask {
                Ask::Take(size, line_up) => live.push((take(size, line_up), size, line_up)),
                Ask::Give(k) => {
                    let (p, ..) = live.swap_remove(k);
                    if !p.is_null() {
                        give(p);
                    }
                }
                Ask::Resize(k, size) => {
                    let (p, was, line_up) = live[k];
                    // (Not what it holds: moving that is the same work for both.)
                    if !p.is_null() && size / 2 < was {
                        let q = resize(p, was.min(64), size, line_up);
                        if !q.is_null() {
                            live[k] = (q, size, line_up);
                        }
                    }
                }
            }
        }
        t.elapsed().as_secs_f64() * 1e6 / asks.len() as f64
    };
    let at = memory(size);
    let mut best = (f64::MAX, f64::MAX);
    for _ in 0..3 {
        let theirs = std::cell::RefCell::new(Tlsf::new());
        unsafe { theirs.borrow_mut().add_region(at, size) };
        best.0 = best.0.min(run(&mut |s, l| theirs.borrow_mut().alloc(s, l), &mut |p| unsafe { theirs.borrow_mut().dealloc(p) }, &mut |p, c, s, l| unsafe { theirs.borrow_mut().realloc(p, c, s, l) }));
        let ours: std::cell::RefCell<Box<Ours>> = std::cell::RefCell::new(Box::new(Big::new(with)));
        unsafe { ours.borrow_mut().add_region(at, size) };
        best.1 = best.1.min(run(&mut |s, l| ours.borrow_mut().alloc(s, l), &mut |p| unsafe { ours.borrow_mut().dealloc(p) }, &mut |p, c, s, l| unsafe { ours.borrow_mut().realloc(p, c, s, l) }));
    }
    unsafe { std::alloc::dealloc(at, Layout::from_size_align(size, 2 << 20).unwrap()) };
    best
}

/// Programs made as parts that stand alone: what they're called here, and whether they can be.
const STANDING: &[(&str, &str, bool)] = &[
    (
        "every_way",
        "use memory\n\n-- Written out, worked out, from places in registers and not, with the answer used and not.\nfunction four(at: whole) returns whole\n    put_word(at, 7)\n    put_word(at + 8, word_at(at) * 2)\n    put_word(at + 16, 0 - 1)\n    put_word(4096, at)\n    word_at(at)\n    return word_at(at + 8) + word_at(4096)\nend\n\nfunction many(a: whole, b: whole, c: whole, d: whole) returns whole\n    var e = a + b\n    var f = b + c\n    var g = c + d\n    var h = d + a\n    var i = a * 3\n    var j = b * 5\n    var k = c * 7\n    var l = d * 9\n    var m = word_at(e)\n    var n = word_at(f)\n    put_word(g, h)\n    put_word(i, j)\n    put_word(k, m)\n    put_word(l, 12)\n    put_word(word_at(m), word_at(n))\n    return e + f + g + h + i + j + k + l + m + n\nend\n",
        true,
    ),
    (
        "rounds",
        "use memory\n\nfunction filled(at: whole, many: whole, with: whole)\n    for i from 0 to many - 1\n        put_word(at + i * 8, with)\n    end\nend\n\nfunction longest(at: whole) returns whole\n    var n = 0\n    var here = at\n    while word_at(here) is not 0\n        n = n + 1\n        here = word_at(here)\n        if n > 1000 then\n            return 0 - 1\n        end\n    end\n    return n\nend\n\nfunction both(at: whole) returns truth\n    filled(at, 4, 0)\n    return longest(at) is 0 and word_at(at + 24) is 0\nend\n\nfunction swapped(a: whole, b: whole)\n    let was = word_at(a)\n    put_word(a, word_at(b))\n    put_word(b, was)\nend\n",
        true,
    ),
    ("a_list", "use memory\n\nfunction f(at: whole) returns whole\n    let all = [at, word_at(at)]\n    return all[2]\nend\n", false),
    ("words", "use memory\n\nfunction f(at: whole) returns whole\n    put_word(at, 1)\n\n    return count(\"{word_at(at)}\")\nend\n", false),
    ("another_kit", "use memory\nuse time\n\nfunction f(at: whole)\n    put_word(at, 1)\n    put_word(at, count(time_text(now())))\nend\n", false),
    ("asks", "use memory\n\nfunction f(at: whole) returns whole\n    put_word(at, random(1, 6))\n    return 1\nend\n\nfunction g(at: whole) returns whole\n    return random(at, 6)\nend\n", false),
    ("asks_first", "use memory\n\nfunction f(at: whole) returns whole\n    return random(1, at)\nend\n", false),
    ("small", "use memory\n\nfunction one() returns whole\n    return 1\nend\n\nfunction next(at: whole) returns whole\n    return at + 1\nend\n\nfunction there(at: whole) returns whole\n    return word_at(at)\nend\n\nfunction cleared(at: whole)\n    put_word(at, 0)\nend\n", true),
    ("gives_back", "use memory\n\nfunction same(at: whole) returns whole\n    return at\nend\n", false),
    ("counts_bits", "use memory\nuse machine\n\nfunction f(at: whole) returns whole\n    return count_ones(word_at(at))\nend\n", false),
    ("wrongly", "use memory\n\nfunction f(at: whole)\n    put_word(at, \"a\")\n    put_word(at)\n    put_word()\n    word_at(at, 2)\n    let n: text = word_at(at)\nend\n", false),
];

pub fn exact(score: &mut Score) {
    let written = source();
    match bravo::format(&written) {
        Err(p) => score.check("parts/heap is in the standard form", false, || p.to_string()),
        Ok(formatted) => score.check("parts/heap is in the standard form", formatted == written, || crate::differ(&written, &formatted)),
    }
    let said = |score: &mut Score, name: &str, said: Result<String, String>| {
        if let Ok(how) = &said {
            println!("      {}", how);
        }
        score.check(name, said.is_ok(), || said.err().unwrap_or_default());
    };
    // For each processor: all of it is machine code's own, and none of it asks anybody.
    for processor in ["aarch64", "x86_64"] {
        let made = bravo::compile_alone(&source(), "heap", &mut find).map_err(|p| p.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n")).and_then(|mut code| {
            let lay = bravo::native::layout().ok_or("no layout")?;
            let part = bravo::alone::made(processor, lay, &mut code).map_err(|(line, why)| format!("line {}: {}", bravo::line_of(line), why))?;
            Ok(format!("{} bytes, {} places and {} calls deep at the most", part.machine.len(), part.places, part.calls))
        });
        said(score, &format!("heap: every line of it is machine code that asks nobody, for {}", processor), made);
    }
    // By the compiler in Bravo, which builds it on Theos: the same bytes, and the same refused.
    for (name, text, right) in [("heap", source(), true)].into_iter().chain(STANDING.iter().map(|(name, text, right)| (*name, String::from(*text), *right))) {
        let how = crate::compilercheck::same_alone(&text, name, &[]).and_then(|made| match made {
            Ok(n) if right => Ok(format!("{} bytes", n)),
            Err(why) if !right => Ok(why),
            Ok(n) => Err(format!("made, in {} bytes, and it was to be refused", n)),
            Err(why) => Err(format!("refused, and it was to be made: {}", why)),
        });
        said(score, &format!("heap: made by the compiler in Bravo, {}: {}", if right { "the same bytes" } else { "refused for the same reason" }, name), how);
    }
    let with = match ready() {
        Ok(with) => with,
        Err(why) => return score.check("heap: made for this computer", false, || why),
    };
    let mut d = Dice(0x9E37_79B9_7F4A_7C15);
    for (name, rounds, many, size, most, look) in [
        ("plenty of room", 2, 200_000, 64 << 20, 1 << 20, 20_000),
        ("hardly any room", 12, 20_000, 1 << 20, 64 << 10, 500),
        ("small pieces, looked at after every one", 20, 1_500, 256 << 10, 16 << 10, 1),
    ] {
        let mut how = Ok(String::new());
        for _ in 0..rounds {
            let asks = made_up(&mut d, many, most);
            how = both(&asks, size, look, with);
            if how.is_err() {
                break;
            }
        }
        said(score, &format!("heap: the same address for every request, every block and list the same: {}", name), how);
    }
    said(score, "heap: the smallest regions there can be, two in one heap, and more asked for than there is", at_the_edges(with));
    // Requests noted down from Theos itself.
    let mut files: Vec<PathBuf> = std::fs::read_dir(crate::host_parts::home().join("heap")).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect()).unwrap_or_default();
    files.sort();
    let mut real = Vec::new();
    for file in files {
        let text = crate::seen::text(&file).unwrap_or_default();
        let asks = noted(&text);
        said(score, &format!("heap: and for what Theos asked: {} ({} requests)", file.file_stem().unwrap_or_default().to_string_lossy(), asks.len()), both(&asks, 512 << 20, 2_000, with));
        real.push((file, asks));
    }
    let asks = made_up(&mut d, 4_000, 64 << 10);
    said(score, "heap: the same as instructions, at the kernel's own addresses", as_instructions(&asks, 2 << 20));
    let asks = made_up(&mut d, 300_000, 64 << 10);
    let (rust, ours) = timed(&asks, 256 << 20, with);
    println!("      a request: {:.3} us in Bravo's machine code, {:.3} in Rust", ours, rust);
    for (file, asks) in &real {
        let (rust, ours) = timed(asks, 512 << 20, with);
        println!("      {}: {:.3} us in Bravo's machine code, {:.3} in Rust", file.file_stem().unwrap_or_default().to_string_lossy(), ours, rust);
    }
    score.check("heap: no more than six times as long as the Rust's", ours < rust * 6.0, || format!("{:.3} us and {:.3}", ours, rust));
}
