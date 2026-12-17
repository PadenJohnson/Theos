//! "Check this computer" (Settings > This PC, or the boot option `checkup`): every part of
//! Theos that matters for a computer's safety, speed and power use, looked at in one go, and
//! written in plain words to CHECKUP.TXT on the Theos stick (the boot partition), to read on
//! any other computer.
//!
//! Three things make it more than a list:
//!
//! - **It survives what it finds.** Each step is noted on the stick ("Under way: ...") before
//!   it runs. If the computer hangs in one, the next start finds the note, records that step
//!   as the one that stopped Theos, and carries on with the next: a check always finishes,
//!   and says exactly where a computer has trouble.
//! - **It compares.** The figures from the last check are kept (as CHECKPREV.TXT) and each new
//!   one says what it was before, so a change in Theos, or in the computer, shows.
//! - **It names nothing personal.** No serial numbers, no network addresses, no names, no
//!   file names: what's in it can be shared to get help.
//!
//! Steps are short (a second or two each, the disks a few) and run one per turn of the main
//! loop, so the screen shows how far it has got. Everything is read-only: no disk is written
//! but the stick's boot partition, where the report goes.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::sync::Mutex;

/// The report's name on the stick, and the last one's.
pub const FILE: &str = "CHECKUP.TXT";
pub const PREVIOUS: &str = "CHECKPREV.TXT";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Good,
    Note,
    Problem,
    /// Theos stopped (hung, or was switched off hard) during this step.
    Stopped,
}

impl Verdict {
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Good => "good",
            Verdict::Note => "worth knowing",
            Verdict::Problem => "problem",
            Verdict::Stopped => "stopped Theos",
        }
    }
    fn parse(w: &str) -> Option<Verdict> {
        [Verdict::Good, Verdict::Note, Verdict::Problem, Verdict::Stopped].into_iter().find(|v| v.word() == w)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Safe,
    Quick,
    Frugal,
    Devices,
}

impl Group {
    fn heading(self) -> &'static str {
        match self {
            Group::Safe => "SAFE: what keeps this computer and what's on it safe",
            Group::Quick => "QUICK: how fast it is",
            Group::Frugal => "FRUGAL: how little power it uses",
            Group::Devices => "DEVICES: what's in it",
        }
    }
}

struct Step {
    key: &'static str,
    title: &'static str,
    group: Group,
}

const STEPS: [Step; 15] = [
    Step { key: "boot", title: "Started safely (Secure Boot)", group: Group::Safe },
    Step { key: "guards", title: "The processor's guards", group: Group::Safe },
    Step { key: "flaws", title: "Known processor flaws", group: Group::Safe },
    Step { key: "firmware", title: "The firmware's own protection", group: Group::Safe },
    Step { key: "tpm", title: "Security chip (TPM)", group: Group::Safe },
    Step { key: "iommu", title: "Devices kept to their own memory", group: Group::Safe },
    Step { key: "random", title: "Random numbers", group: Group::Safe },
    Step { key: "cores", title: "The processor's speed", group: Group::Quick },
    Step { key: "memory", title: "The memory's speed", group: Group::Quick },
    Step { key: "encrypt", title: "Encrypting", group: Group::Quick },
    Step { key: "disks", title: "The disks' speed", group: Group::Quick },
    Step { key: "wakes", title: "Waking up", group: Group::Frugal },
    Step { key: "idle", title: "Sleeping when idle", group: Group::Frugal },
    Step { key: "power", title: "Power", group: Group::Frugal },
    Step { key: "devices", title: "Devices", group: Group::Devices },
];

/// One step's result.
#[derive(Clone)]
pub struct Finding {
    pub verdict: Verdict,
    /// One line, for the screen and the report.
    pub text: String,
    /// More, for the report only: what it means, what could be done.
    pub more: String,
    /// Figures for the next check to compare with (name, value).
    pub figures: Vec<(&'static str, u64)>,
}

fn found(verdict: Verdict, text: String, more: &str) -> Finding {
    Finding { verdict, text, more: String::from(more), figures: Vec::new() }
}

/// What the steps need from the desktop.
pub struct Ctx<'a> {
    pub storage: &'a mut crate::library::Storage,
    pub usb: &'a mut crate::usb::Usb,
    /// Keyboards, mice and the like that still have to be asked (no proven interrupt).
    pub usb_asked: bool,
    /// The local network: on, and its card's interrupt proven.
    pub net: Option<bool>,
    /// The settings' marks for deep idle (`Settings::deep_idle`, `deeper_idle`; a PC's).
    #[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
    pub deep_marks: (u8, u8),
}

/// The check under way.
pub struct Checkup {
    next: usize,
    found: Vec<(usize, Finding)>,
    /// The last check's figures.
    before: Vec<(String, u64)>,
    /// The step about to run has been noted on the stick (and shown).
    noted: bool,
    /// Figures from steps done before Theos stopped (a check carried on).
    carry: Vec<(String, u64)>,
    resumed: bool,
    pub started: u64,
}

/// What Settings shows: the check under way (the step, of how many), or the last one's
/// results (title, verdict, line).
#[derive(Clone)]
pub enum Status {
    Running(usize, usize, &'static str),
    Done(Vec<(&'static str, Verdict, String)>),
}

static STATUS: Mutex<Option<Status>> = Mutex::new(None);

pub fn status() -> Option<Status> {
    STATUS.lock().clone()
}

impl Checkup {
    /// A new check; `last` is the last report on the stick (its figures are compared with).
    pub fn new(last: Option<&str>) -> Checkup {
        let before = last.map(figures_in).unwrap_or_default();
        Checkup { next: 0, found: Vec::new(), before, noted: false, carry: Vec::new(), resumed: false, started: crate::cpu::now_us() }
    }

    /// The check carried on from a report that says a step was under way when Theos stopped:
    /// that step recorded as the one that stopped it. None if the report isn't one under way.
    pub fn resume(report: &str, previous: Option<&str>) -> Option<(Checkup, &'static str)> {
        let under = report.lines().find_map(|l| l.strip_prefix("Under way: "))?.trim();
        let k = STEPS.iter().position(|s| s.key == under)?;
        let mut c = Checkup::new(previous);
        c.resumed = true;
        let mut lines = report.lines().peekable();
        while let Some(line) = lines.next() {
            let Some(rest) = line.strip_prefix('[') else { continue };
            let Some((key, rest)) = rest.split_once("] ") else { continue };
            let Some((word, text)) = rest.split_once(": ") else { continue };
            let (Some(i), Some(v)) = (STEPS.iter().position(|s| s.key == key), Verdict::parse(word)) else { continue };
            // (Its explanation: the indented lines under it.)
            let mut more = Vec::new();
            while let Some(m) = lines.peek().and_then(|l| l.strip_prefix("    ")) {
                more.push(m.trim());
                lines.next();
            }
            if i < k {
                c.found.push((i, found(v, String::from(text), &more.join(" "))));
            }
        }
        // (The figures found before Theos stopped.)
        let figs = figures_in(report);
        c.found.push((k, found(Verdict::Stopped, String::from("Theos stopped during this step, and the check carried on after it at the next start"), "The computer hung, or was switched off, while this was being looked at. What it does is in the list of steps in docs/development.md, \"Check this computer\"; the log of that start (LASTLOG.TXT) may say more.")));
        c.next = k + 1;
        c.carry = figs;
        Some((c, STEPS[k].title))
    }

    /// How far it has got, for the screen.
    pub fn progress(&self) -> (usize, usize, &'static str) {
        (self.next.min(STEPS.len()), STEPS.len(), STEPS.get(self.next).map_or("", |s| s.title))
    }

    pub fn finished(&self) -> bool {
        self.next >= STEPS.len()
    }

    /// One turn: note the next step on the stick (returns the report to write, with the
    /// note), or run it. None when there's nothing to write this turn.
    pub fn turn(&mut self, ctx: &mut Ctx) -> Option<String> {
        if self.finished() {
            return None;
        }
        if !self.noted {
            self.noted = true;
            *STATUS.lock() = Some(Status::Running(self.next + 1, STEPS.len(), STEPS[self.next].title));
            return Some(self.report(Some(STEPS[self.next].key)));
        }
        let s = &STEPS[self.next];
        // (Boot option "checkuphang=<step>": that step hangs, to try carrying on after it.)
        if crate::boot_words().split_whitespace().any(|w| w.strip_prefix("checkuphang=") == Some(s.key)) {
            kprintln!("checkup: hanging in \"{}\" on purpose (boot option checkuphang)", s.title);
            loop {
                core::hint::spin_loop();
            }
        }
        let t0 = crate::cpu::now_us();
        let f = run(s.key, ctx);
        kprintln!("checkup: {}: {}: {} ({} ms)", s.title, f.verdict.word(), f.text, (crate::cpu::now_us() - t0) / 1000);
        self.found.push((self.next, f));
        self.next += 1;
        self.noted = false;
        None
    }

    /// The finished report (also published for Settings).
    pub fn finish(&self) -> String {
        let list = self.found.iter().map(|(i, f)| (STEPS[*i].title, f.verdict, f.text.clone())).collect();
        *STATUS.lock() = Some(Status::Done(list));
        self.report(None)
    }

    /// Counts of each verdict.
    pub fn counts(&self) -> [usize; 4] {
        let mut n = [0; 4];
        for (_, f) in &self.found {
            n[match f.verdict {
                Verdict::Good => 0,
                Verdict::Note => 1,
                Verdict::Problem => 2,
                Verdict::Stopped => 3,
            }] += 1;
        }
        n
    }

    /// The report so far: `under_way` names the step about to run.
    fn report(&self, under_way: Option<&str>) -> String {
        let mut t = String::new();
        let nl = "\r\n";
        t += "Theos: a check of this computer";
        t += nl;
        t += &format!("Theos {}, {}. Nothing in this report names you, the people who use this computer, its serial numbers or its network addresses.{}", crate::stamp::build(), when(), nl);
        let n = self.counts();
        t += &format!("{}{}: {} good, {} worth knowing, {} problem{}{}.{}{}", nl, if under_way.is_some() { "So far" } else { "Found" }, n[0], n[1], n[2], if n[2] == 1 { "" } else { "s" }, if n[3] > 0 { format!(", {} that stopped Theos", n[3]) } else { String::new() }, nl, nl);
        let mut group = None;
        for (i, f) in &self.found {
            let s = &STEPS[*i];
            if group != Some(s.group) {
                group = Some(s.group);
                t += &format!("{}{}", s.group.heading(), nl);
            }
            t += &format!("{}{}", s.title, nl);
            t += &format!("[{}] {}: {}{}", s.key, f.verdict.word(), self.compared(f), nl);
            for line in wrap(&f.more, 88) {
                t += &format!("    {}{}", line, nl);
            }
            t += nl;
        }
        let figs: Vec<(String, u64)> = self.found.iter().flat_map(|(_, f)| f.figures.iter().map(|(k, v)| (k.to_string(), *v))).chain(self.carry.iter().cloned()).collect();
        if !figs.is_empty() {
            t += &format!("Figures, for the next check to compare with:{}", nl);
            for (k, v) in figs {
                t += &format!("  {}={}{}", k, v, nl);
            }
            t += nl;
        }
        match under_way {
            Some(k) => t += &format!("Under way: {}{}", k, nl),
            None => t += &format!("The check took {} seconds{}.{}", (crate::cpu::now_us() - self.started) / 1_000_000, if self.resumed { " after it carried on" } else { "" }, nl),
        }
        t
    }

    /// A finding's line, with what its figures were at the last check where they changed.
    fn compared(&self, f: &Finding) -> String {
        let mut was = Vec::new();
        for (k, v) in &f.figures {
            if let Some((_, old)) = self.before.iter().find(|(n, _)| n == k) {
                let (a, b) = (*old as f64, *v as f64);
                if a > 0.0 && ((b - a) / a).abs() > 0.05 {
                    was.push(figure_text(k, *old));
                }
            }
        }
        if was.is_empty() {
            f.text.clone()
        } else {
            format!("{} (at the last check, {})", f.text, was.join("; "))
        }
    }
}

/// A figure in words: "encrypting was 20 MB a second".
fn figure_text(key: &str, v: u64) -> String {
    let tenths = |v: u64| format!("{}.{}", v / 10, v % 10);
    let disk = |k: &str| match k.strip_prefix("disk").and_then(|r| r.chars().next()) {
        Some(n) => format!("disk {}", n),
        None => String::from("the stick"),
    };
    match key {
        "one_core_mrounds" => format!("one core was {} million rounds a second", v),
        "all_cores_tenths" => format!("all together were {} times one", tenths(v)),
        "memory_copy_mbs" => format!("copying was {} MB a second", thousands(v)),
        "memory_read_tenths_ns" => format!("a random read was {} ns", tenths(v)),
        "aes_mbs" => format!("encrypting was {} MB a second", thousands(v)),
        "wakes_a_minute" => format!("{} wake-ups a minute", thousands(v)),
        "package_mw" => format!("the processor drew {}.{} W", v / 1000, v % 1000 / 100),
        "battery_health" => format!("the battery held {}%", v),
        k if k.ends_with("_mbs") => format!("{} read {} MB a second", disk(k), thousands(v)),
        k if k.ends_with("_reads") => format!("{} managed {} small reads a second", disk(k), thousands(v)),
        k => format!("{} was {}", k, v),
    }
}

/// The date and time, "2026-12-17 15:20".
fn when() -> String {
    let (y, mo, d) = crate::rtc::date();
    let (h, mi, _) = crate::rtc::time();
    format!("{}-{:02}-{:02} {:02}:{:02}", y, mo, d, h, mi)
}

/// The figures in a report.
fn figures_in(report: &str) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut on = false;
    for l in report.lines() {
        if l.starts_with("Figures,") {
            on = true;
            continue;
        }
        if on {
            let Some((k, v)) = l.trim().split_once('=') else { break };
            if let Ok(v) = v.parse() {
                out.push((String::from(k), v));
            }
        }
    }
    out
}

/// Words wrapped to lines of at most `w` characters.
fn wrap(s: &str, w: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > w {
            out.push(core::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

/// "1,234".
fn thousands(v: u64) -> String {
    let s = v.to_string();
    let mut out = String::new();
    for (k, c) in s.chars().enumerate() {
        if k > 0 && (s.len() - k) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Megabytes a second from bytes and microseconds.
fn mb_s(bytes: u64, us: u64) -> u64 {
    bytes / us.max(1)
}

fn run(key: &str, ctx: &mut Ctx) -> Finding {
    match key {
        "cores" => cores(),
        "memory" => memory(),
        "encrypt" => encrypt(),
        "disks" => disks(ctx),
        "wakes" => wakes(ctx),
        "random" => random(),
        "boot" => boot(),
        "devices" => devices(ctx),
        #[cfg(target_arch = "x86_64")]
        _ => pc::run(key, ctx),
        #[cfg(not(target_arch = "x86_64"))]
        _ => found(Verdict::Note, String::from("Not checked on this kind of processor yet"), "Theos's check of this looks at a PC's registers; the Raspberry Pi's have their own, still to be read."),
    }
}

// ---- quick --------------------------------------------------------------------------------

/// Arithmetic with no memory traffic: `n` rounds of a multiply-and-shift mix.
#[inline(never)]
fn churn(n: u64, seed: u64) -> u64 {
    let mut x = seed | 1;
    for k in 0..n {
        x ^= x >> 29;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9).wrapping_add(k);
        x ^= x >> 32;
    }
    x
}

fn cores() -> Finding {
    const N: u64 = 20_000_000;
    let t0 = crate::cpu::now_us();
    let one = core::hint::black_box(churn(N, 7));
    let t1 = (crate::cpu::now_us() - t0).max(1);
    let threads = crate::math::par::threads();
    let sums: Vec<core::sync::atomic::AtomicU64> = (0..threads).map(|_| core::sync::atomic::AtomicU64::new(0)).collect();
    let t0 = crate::cpu::now_us();
    crate::math::par::run(threads, &|k| sums[k].store(churn(N, k as u64 + 7), core::sync::atomic::Ordering::Relaxed));
    let tn = (crate::cpu::now_us() - t0).max(1);
    let _ = core::hint::black_box((one, &sums));
    let per_core = N / t1; // million rounds a second
    let times = threads as u64 * t1 * 10 / tn; // tenths
    let together = if threads > 1 { format!("; all {} together: {}.{} times one", threads, times / 10, times % 10) } else { String::from(" (Theos uses one)") };
    let mut f = found(
        Verdict::Good,
        format!("One core: {} million rounds of arithmetic a second{}", per_core, together),
        "A round is a multiply, two shifts and an add: the processor's own speed, without the memory. All together should be close to the number of cores (less with two threads to a core).",
    );
    if threads > 1 && times * 10 < threads as u64 * 50 {
        f.verdict = Verdict::Note;
        f.more += " Here the cores together are less than half as quick as they should be: the processor may be held down (heat, or the firmware's limit; Settings > This PC).";
    }
    f.figures = vec![("one_core_mrounds", per_core), ("all_cores_tenths", times)];
    f
}

fn memory() -> Finding {
    // (Bigger than any processor's caches but the very largest, so it's the memory itself.)
    const SIZE: usize = 32 << 20;
    let mut a = vec![1u8; SIZE];
    let mut b = vec![0u8; SIZE];
    let t0 = crate::cpu::now_us();
    let mut copied = 0u64;
    while copied < 4 * SIZE as u64 && (copied == 0 || crate::cpu::now_us() - t0 < 300_000) {
        b.copy_from_slice(core::hint::black_box(&a));
        core::mem::swap(&mut a, &mut b);
        copied += SIZE as u64;
    }
    let copy = mb_s(copied, crate::cpu::now_us() - t0);
    drop(b);
    // A random walk through 16 MiB (each step needs the last): how long memory takes to answer.
    let n = SIZE / 4;
    let mut next: Vec<u32> = (0..n as u32).collect();
    let mut r = 0x2545_F491_4F6C_DD1Du64;
    for i in (1..n).rev() {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        let j = (r % i as u64) as usize;
        next.swap(i, j);
    }
    drop(a);
    const WALK: u64 = 2_000_000;
    let t0 = crate::cpu::now_us();
    let mut at = 0u32;
    for _ in 0..WALK {
        at = next[at as usize];
    }
    let us = crate::cpu::now_us() - t0;
    core::hint::black_box(at);
    let ns_tenths = us * 10_000 / WALK;
    let mut f = found(
        Verdict::Good,
        format!("Copying: {}.{:02} GB a second; answering a random read: {}.{} ns", copy / 1000, copy % 1000 / 10, ns_tenths / 10, ns_tenths % 10),
        "Copying is how quickly pictures and files move about in memory; a random read is how long the processor waits when what it needs isn't in its caches.",
    );
    f.figures = vec![("memory_copy_mbs", copy), ("memory_read_tenths_ns", ns_tenths)];
    f
}

fn encrypt() -> Finding {
    let aes = crate::math::aes::Aes::new(&[7u8; 16]);
    let mut buf = vec![0u8; 1 << 20];
    let t0 = crate::cpu::now_us();
    for _ in 0..8 {
        aes.encrypt_blocks(&mut buf);
    }
    let rate = mb_s(8 << 20, crate::cpu::now_us() - t0);
    let hw = crate::math::aes::hardware();
    let mut f = found(
        Verdict::Good,
        format!("{} MB a second (AES{})", thousands(rate), if hw { ", the processor's own instructions" } else { ", by tables: this processor has no AES instructions" }),
        "How quickly locked files (.locked) are read and written, and the speed any encrypted storage would have.",
    );
    if !hw {
        f.verdict = Verdict::Note;
    }
    f.figures = vec![("aes_mbs", rate)];
    f
}

/// Sequential reads (up to 32 MiB or two seconds) and random 4 KiB reads (for a second) of a
/// disk, read-only: (MB/s, reads a second).
fn disk_speed(dev: &mut dyn crate::fs::BlockDev, blocks: u64) -> Option<(u64, u64)> {
    let bs = dev.block_size() as u64;
    if bs == 0 || blocks * bs < 64 << 20 {
        return None;
    }
    let chunk = 256 << 10;
    let mut buf = vec![0u8; chunk];
    let t0 = crate::cpu::now_us();
    let mut read = 0u64;
    while read < 32 << 20 && crate::cpu::now_us() - t0 < 2_000_000 {
        dev.read_blocks(read / bs, &mut buf).ok()?;
        read += chunk as u64;
    }
    let seq = mb_s(read, crate::cpu::now_us() - t0);
    let small = (4096 / bs).max(1);
    let mut one = vec![0u8; (small * bs) as usize];
    let span = blocks / small - 1;
    let mut r = 0x9E37_79B9_7F4A_7C15u64;
    let t0 = crate::cpu::now_us();
    let mut n = 0u64;
    while crate::cpu::now_us() - t0 < 1_000_000 {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        dev.read_blocks((r % span) * small, &mut one).ok()?;
        n += 1;
    }
    Some((seq, n * 1_000_000 / (crate::cpu::now_us() - t0).max(1)))
}

fn disks(ctx: &mut Ctx) -> Finding {
    let mut parts = Vec::new();
    let mut figures = Vec::new();
    const FIG: [(&str, &str); 4] = [("disk1_mbs", "disk1_reads"), ("disk2_mbs", "disk2_reads"), ("disk3_mbs", "disk3_reads"), ("disk4_mbs", "disk4_reads")];
    for i in 0..ctx.storage.disk_count().min(4) {
        let Some((name, blocks, _)) = ctx.storage.disk_info(i) else { continue };
        match ctx.storage.with_disk(i, |dev| disk_speed(dev, blocks)).flatten() {
            Some((seq, reads)) => {
                parts.push(format!("{}: {} MB/s, {} reads a second", name, thousands(seq), thousands(reads)));
                figures.push((FIG[i].0, seq));
                figures.push((FIG[i].1, reads));
            }
            None => parts.push(format!("{}: couldn't be read", name)),
        }
    }
    if let Some(drive) = ctx.usb.boot_drive() {
        if let Some((mut dev, blocks)) = ctx.usb.boot_disk(drive) {
            if let Some((seq, reads)) = disk_speed(&mut dev, blocks) {
                parts.push(format!("the Theos stick: {} MB/s, {} reads a second", thousands(seq), thousands(reads)));
                figures.push(("stick_mbs", seq));
                figures.push(("stick_reads", reads));
            }
        }
    }
    let mut f = if parts.is_empty() {
        found(Verdict::Note, String::from("No disk to read"), "")
    } else {
        found(Verdict::Good, parts.join("; "), "Read only: a stretch from the start of each disk, then small pieces from all over it for a second. A spinning disk manages around a hundred small reads a second, a solid-state one thousands.")
    };
    f.figures = figures;
    f
}

// ---- frugal and devices -----------------------------------------------------------------------

fn wakes(ctx: &mut Ctx) -> Finding {
    let heard = crate::irq::proven();
    let mut f = found(Verdict::Good, String::new(), "A device with its own interrupt wakes Theos when it has something; one that has to be asked keeps Theos waking every thirty milliseconds to ask it. Fewer wake-ups let the processor sleep longer and more deeply.");
    let mut parts = Vec::new();
    if heard.is_empty() {
        parts.push(String::from("no device wakes Theos by its own interrupt"));
    } else {
        let names: Vec<String> = heard.iter().map(|(n, how)| format!("{} ({})", n, how)).collect();
        parts.push(format!("these wake Theos themselves: {}", names.join(", ")));
    }
    let mut asked = Vec::new();
    if ctx.usb_asked {
        asked.push("USB keyboards or mice");
    }
    if ctx.net == Some(false) {
        asked.push("the network card");
    }
    if !asked.is_empty() {
        parts.push(format!("asked every 30 ms: {}", asked.join(", ")));
        f.verdict = Verdict::Note;
    }
    #[cfg(target_arch = "x86_64")]
    if let Some(w) = crate::interrupts::last_minute_wakes() {
        parts.push(format!("{} wake-ups in the last minute", thousands(w)));
        f.figures.push(("wakes_a_minute", w));
    }
    f.text = capital(&parts.join("; "));
    f
}

fn boot() -> Finding {
    match crate::secure_boot() {
        Some("1") => found(Verdict::Good, String::from("On: the firmware checked Theos's boot loader, and the loader checked Theos's own signature on the kernel"), "With Secure Boot on, a start-up file that someone has changed (on the stick or the disk) isn't run: the computer starts nothing it can't check."),
        Some("0") => found(Verdict::Note, String::from("Off: the computer would start start-up files that someone has changed"), "Secure Boot is in the computer's setup (often under Security or Boot). With it on, Theos's loader is enrolled once (secureboot/README.md) and from then on checks the kernel's signature at every start."),
        Some("bios") => found(Verdict::Note, String::from("Started the old way, by the BIOS: there's no Secure Boot"), "Computers since about 2012 can start by UEFI instead (in their setup, often called UEFI, or legacy boot off), which brings Secure Boot."),
        _ => found(Verdict::Note, String::from("Not told: the boot loader on this stick is older than the one that says"), "Theos's boot loader tells Theos whether Secure Boot is on since December 2026; a new Theos stick has it."),
    }
}

fn random() -> Finding {
    let mut own = [0u8; 4096];
    let mut v = Verdict::Good;
    let mut parts = Vec::new();
    #[cfg(target_arch = "x86_64")]
    if let Some((t, bad)) = pc::processor_generator() {
        parts.push(t);
        if bad {
            v = Verdict::Problem;
        }
    }
    if crate::random::fill(&mut own) {
        parts.push(format!("Theos draws {}", crate::random::describe()));
    } else {
        parts.push(String::from("Theos's own store of randomness had nothing to draw from"));
        v = Verdict::Problem;
    }
    found(v, capital(&parts.join("; ")), "Keys for locked files and anything secret start from random numbers. Theos mixes several sources (the processor's generator where it has one, the timing jitter of its own instructions) and checks each as it goes; some processors' generators have been known to fail after sleep.")
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn devices(ctx: &mut Ctx) -> Finding {
    let mut f = found(Verdict::Good, String::new(), "");
    let mut parts = Vec::new();
    if let Some((name, (w, h))) = crate::display::second() {
        parts.push(format!("a second monitor ({}, {}x{})", name, w, h));
    }
    parts.push(String::from(if crate::hda::available() { "sound works" } else { "no sound device Theos can use" }));
    let worrying = ctx.storage.worrying_disks();
    for (name, what) in &worrying {
        parts.push(format!("{} says: {}", name, what));
        f.verdict = Verdict::Problem;
    }
    if worrying.is_empty() && ctx.storage.disk_count() > 0 {
        parts.push(String::from("the disks say they're healthy"));
    }
    if let Some(p) = crate::aml::latest().filter(|p| p.has_battery()) {
        for b in p.batteries.iter().filter(|b| b.present) {
            if let Some(h) = b.health() {
                parts.push(format!("the battery holds {}% of what it held new", h));
                if h < 50 {
                    f.verdict = f.verdict.max_with(Verdict::Note);
                    f.more = String::from("A battery that holds less than half of what it did new is worth replacing; Theos's power use figures are the same either way.");
                }
                f.figures.push(("battery_health", h as u64));
            }
        }
    }
    f.text = capital(&parts.join("; "));
    f
}

impl Verdict {
    fn max_with(self, other: Verdict) -> Verdict {
        let rank = |v: Verdict| match v {
            Verdict::Good => 0,
            Verdict::Note => 1,
            Verdict::Problem => 2,
            Verdict::Stopped => 3,
        };
        if rank(other) > rank(self) { other } else { self }
    }
}

// ---- a PC's own --------------------------------------------------------------------------------

#[cfg(target_arch = "x86_64")]
mod pc {
    use super::*;
    use core::arch::x86_64::__cpuid_count;

    pub fn run(key: &str, ctx: &mut Ctx) -> Finding {
        match key {
            "guards" => guards(),
            "flaws" => flaws(),
            "firmware" => firmware(),
            "tpm" => tpm(),
            "iommu" => iommu(),
            "idle" => idle(ctx),
            "power" => power(),
            _ => found(Verdict::Note, String::from("Not checked"), ""),
        }
    }

    fn guards() -> Finding {
        let (on, smap, wp, nx) = crate::cpu::guard_state();
        let mut have = Vec::new();
        let mut lack = Vec::new();
        for (ok, name) in [(nx, "no-execute"), (wp, "write protection"), (on & crate::cpu::GUARD_SMEP != 0, "SMEP"), (on & crate::cpu::GUARD_UMIP != 0, "UMIP")] {
            if ok { have.push(name) } else { lack.push(name) }
        }
        let mut f = found(
            if nx && wp { Verdict::Good } else { Verdict::Problem },
            format!("On: {}{}", have.join(", "), if lack.is_empty() { String::new() } else { format!("; not on this processor: {}", lack.join(", ")) }),
            "No-execute: memory that holds data can't be run as code. Write protection: the kernel's own code can't be changed, even by the kernel. SMEP: the kernel never runs code from an app's memory, so an app can't plant code for it. UMIP: an app can't read where the kernel keeps its tables.",
        );
        if smap {
            f.more += " This processor also has SMAP (the kernel touching an app's memory only on purpose), which Theos doesn't use yet.";
        }
        f
    }

    fn flaws() -> Finding {
        let i = crate::cpu::info();
        let max = __cpuid_count(0, 0).eax;
        let edx7 = if max >= 7 { __cpuid_count(7, 0).edx } else { 0 };
        let caps = if edx7 & (1 << 29) != 0 { crate::interrupts::rdmsr_safe(0x10A) } else { None };
        let micro = crate::interrupts::rdmsr_safe(0x8B).map(|v| v >> 32).filter(|v| *v != 0);
        let free = |bit: u64| !i.intel || caps.is_some_and(|c| c & (1 << bit) != 0);
        let micro_text = micro.map_or(String::new(), |m| format!("; microcode revision {:#x}", m));
        if !free(0) && crate::pti::on() {
            let (_, pages) = crate::pti::state();
            return found(
                Verdict::Good,
                format!("Open to Meltdown, and kept from it: an app's address space holds only {} pages of Theos's{}", pages, micro_text),
                "Intel processors from before 2019 can be made to read memory an app isn't allowed to, a little at a time. Here Theos keeps its memory out of an app's address space while the app runs (page table isolation): all the app has of Theos's is the code that brings the processor back into Theos, the tables the processor needs for that, and the stacks it lands on. Each call an app makes costs two switches of the page tables.",
            );
        }
        if !free(0) {
            let mut f = found(
                Verdict::Problem,
                format!("An app could read the kernel's memory through this processor's Meltdown flaw{}", micro_text),
                "Intel processors from before 2019 can be made to read memory an app isn't allowed to, a little at a time. Theos keeps its memory out of an app's address space on such processors (page table isolation), but it's off here: the boot option nopti.",
            );
            if edx7 & (1 << 10) == 0 && i.intel {
                f.more += " The processor's microcode also lacks the instruction for clearing its buffers (MD_CLEAR): the computer's maker may have a firmware update with newer microcode.";
            }
            return f;
        }
        let mut f = found(Verdict::Good, format!("This processor says it's free of Meltdown{}", micro_text), "Meltdown: reading the kernel's memory from an app. Newer flaws (MDS, TAA) are listed in the processor's own register where it has one.");
        if i.intel && !free(5) {
            f.verdict = Verdict::Note;
            f.text += "; open to the MDS flaws (data from other programs glimpsed in the processor's buffers)";
        }
        f
    }

    fn firmware() -> Finding {
        let devs = crate::pci::scan();
        let at = |d: u8, func: u8| devs.iter().find(|x| x.domain == 0 && x.bus == 0 && x.dev == d && x.func == func && x.vendor == 0x8086).copied();
        let Some(host) = at(0, 0) else {
            return found(Verdict::Note, String::from("Not checked on this chipset (Theos reads Intel's)"), "");
        };
        // The flash chip's lock: the SPI controller's register on newer Intel chipsets, the
        // LPC bridge's on older ones (BIOS_CNTL).
        let spi = at(31, 5).filter(|d| d.class == 0x0C && d.subclass == 0x80);
        let lpc = at(31, 0).filter(|d| d.class == 0x06 && d.subclass == 0x01);
        let mut f = found(Verdict::Good, String::new(), "");
        let mut parts = Vec::new();
        match spi.or(lpc) {
            Some(d) => {
                let v = d.read8(0xDC);
                let (we, ble, smm) = (v & 1 != 0, v & 2 != 0, v & 0x20 != 0);
                if we || !ble {
                    f.verdict = Verdict::Problem;
                    parts.push(String::from("the firmware's flash chip isn't locked: a program could rewrite the firmware"));
                    f.more = String::from("The chipset can let only the firmware's own private code write the chip that holds the firmware; here it doesn't. A firmware update from the computer's maker often turns the lock on.");
                } else {
                    parts.push(String::from(if smm { "the firmware's flash chip is locked (only its own private code may write it)" } else { "the firmware's flash chip is locked" }));
                }
            }
            None => parts.push(String::from("the flash lock isn't where Theos looks on this chipset")),
        }
        // The firmware's private memory (SMRAM): locked shut (D_LCK), in the host bridge of
        // Intel's processors from the second Core generation on (Sandy Bridge, 2011).
        let i = crate::cpu::info();
        if i.intel && i.family == 6 && i.model >= 0x2A {
            if host.read8(0x88) & 0x10 != 0 {
                parts.push(String::from("its private memory is locked shut"));
            } else {
                f.verdict = f.verdict.max_with(Verdict::Note);
                parts.push(String::from("its private memory (SMRAM) isn't locked"));
            }
        }
        f.text = capital(&parts.join("; "));
        f
    }

    fn tpm() -> Finding {
        let vendor = |at: u64| -> Option<&'static str> {
            let regs = crate::memory::map_mmio(at, 0x1000);
            let v = unsafe { core::ptr::read_volatile((regs + 0xF00) as *const u32) };
            Some(match v & 0xFFFF {
                0x15D1 => "Infineon",
                0x104A => "STMicroelectronics",
                0x1050 => "Nuvoton (Winbond)",
                0x14E4 => "Broadcom",
                0x8086 => "Intel",
                0x1022 => "AMD",
                0x1011 => "Atmel",
                0x19FA => "Nationz",
                _ => return None,
            })
        };
        if let Some(t) = crate::firmware::table(b"TPM2") {
            let start = t.get(48..52).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            let by = match start {
                // (A FIFO interface at the usual address: its maker is in it.)
                6 => vendor(0xFED4_0000).map(|v| format!(", by {}", v)).unwrap_or_default(),
                7 | 8 => String::from(" in the processor's firmware (a firmware TPM)"),
                _ => String::new(),
            };
            return found(Verdict::Good, format!("A TPM 2.0{}", by), "A TPM keeps keys that only this computer, started in the expected way, can use. Theos plans to keep the key for its storage there (see docs/encryption.md), so a stick or disk taken away can't be read.");
        }
        if crate::firmware::table(b"TCPA").is_some() {
            let by = vendor(0xFED4_0000).map(|v| format!(", by {}", v)).unwrap_or_default();
            return found(Verdict::Note, format!("An older TPM 1.2{}", by), "Theos plans to keep its storage key in a TPM 2.0; this one speaks the older language, which Theos doesn't yet. Some computers can switch theirs to 2.0 with a firmware update from their maker.");
        }
        found(Verdict::Note, String::from("No TPM listed by the firmware"), "It may be switched off in the computer's setup (often under Security). Without one, locked files are only as safe as their password.")
    }

    fn iommu() -> Finding {
        if let Some(s) = crate::iommu::summary() {
            if s.on {
                let refused = if s.refused > 0 { format!("; {} request(s) refused so far", s.refused) } else { String::new() };
                return found(
                    Verdict::Good,
                    format!("On (VT-d): {} device(s) reach only Theos's heap{}; anything plugged in from now on is kept out{}", s.devices, if s.regions > 0 { format!(" and the {} stretch(es) the firmware reserves for them", s.regions) } else { String::new() }, refused),
                    "Each device that was there when Theos started may read and write only the memory Theos gives devices (its heap and a small pool below 4 GiB), and what the firmware says it needs. Not Theos's code or data, not the firmware's memory. A device plugged in later (an ExpressCard, Thunderbolt) gets no memory at all.",
                );
            }
            if !s.note.is_empty() && s.units > 0 {
                return found(Verdict::Note, format!("VT-d is listed; Theos left it off: {}", s.note), "Theos tries it carefully, as it does the deeper idle states: a try that hung, or a device that needed memory it wasn't given, leaves it off from then on (boot option iommu tries again).");
            }
        }
        let which = if crate::firmware::table(b"DMAR").is_some() {
            Some("VT-d")
        } else if crate::firmware::table(b"IVRS").is_some() {
            Some("AMD-Vi")
        } else {
            None
        };
        match which {
            Some(w) => found(Verdict::Note, format!("This computer can keep each device to its own memory ({}); Theos doesn't use it yet", w), "Devices read and write memory by themselves. Kept to their own, a device plugged into an ExpressCard, Thunderbolt or FireWire port can't read the rest; Theos leaves them free for now (on its to-do list)."),
            None => found(Verdict::Note, String::from("This computer doesn't list a way to keep devices to their own memory"), "No VT-d or AMD-Vi table: it may be switched off in the computer's setup (often under Virtualization)."),
        }
    }

    #[target_feature(enable = "rdrand")]
    unsafe fn rdrand() -> Option<u64> {
        let mut v = 0u64;
        for _ in 0..10 {
            if core::arch::x86_64::_rdrand64_step(&mut v) == 1 {
                return Some(v);
            }
        }
        None
    }

    #[target_feature(enable = "rdseed")]
    unsafe fn rdseed() -> Option<u64> {
        let mut v = 0u64;
        for _ in 0..100 {
            if core::arch::x86_64::_rdseed64_step(&mut v) == 1 {
                return Some(v);
            }
        }
        None
    }

    /// 64 words from a generator: whether they look like a generator's (no repeats, no all
    /// ones or zeros, about as many ones as noughts: 4,096 bits, within four of their spread).
    fn healthy(draw: impl Fn() -> Option<u64>) -> Option<bool> {
        let mut w = Vec::new();
        for _ in 0..64 {
            w.push(draw()?);
        }
        let ones: u32 = w.iter().map(|x| x.count_ones()).sum();
        Some(crate::math::strongrand::plausible(&w) && (ones as i64 - 2048).abs() < 128)
    }

    /// The processor's own generator, if it has one: what's said of it, and whether that's
    /// bad.
    pub fn processor_generator() -> Option<(String, bool)> {
        let c1 = __cpuid_count(1, 0).ecx;
        let has_rdrand = c1 & (1 << 30) != 0;
        let has_rdseed = __cpuid_count(0, 0).eax >= 7 && __cpuid_count(7, 0).ebx & (1 << 18) != 0;
        if !has_rdrand {
            return Some((String::from("the processor has no generator of its own"), false));
        }
        if healthy(|| unsafe { rdrand() }) != Some(true) {
            return Some((String::from("the processor's generator gives numbers that don't look random: Theos doesn't count on it"), true));
        }
        if has_rdseed && healthy(|| unsafe { rdseed() }) != Some(true) {
            return Some((String::from("the processor's generator looks healthy, its seed source (RDSEED) doesn't"), true));
        }
        Some((String::from("the processor's generator looks healthy"), false))
    }

    fn idle(ctx: &mut Ctx) -> Finding {
        let hint = crate::cpu::idle_hint();
        let mut parts = Vec::new();
        let mut v = Verdict::Good;
        match (hint, ctx.deep_marks.0) {
            (0, 3) => {
                parts.push(String::from("idle cores only halt: deep idle hung here before, so it's left off"));
                v = Verdict::Note;
            }
            (0, _) => {
                parts.push(String::from("idle cores only halt (no deeper idle states Theos uses on this processor)"));
                v = Verdict::Note;
            }
            (h, _) => parts.push(format!("idle cores sleep in C{} (MWAIT hint {:#x})", match h >> 4 {
                1 => 3,
                2 => 6,
                3 => 7,
                n => n + 1,
            }, h)),
        }
        if let Some(t) = crate::cpu::deeper_note() {
            parts.push(t);
        }
        let mut f = found(v, capital(&parts.join("; ")), "The deeper a core sleeps, the less it draws, and the longer it takes to wake (a tenth of a millisecond for C6). Theos tries each depth on each computer before trusting it, and measures a deeper one before keeping it.");
        if let Some(r) = crate::cpu::last_idle_report() {
            f.more += &format!(" Over the last minute: {}.", r);
        }
        f
    }

    fn power() -> Finding {
        let s = crate::cpu::latest();
        let mut parts = Vec::new();
        let mut f = found(Verdict::Good, String::new(), "The package's own energy counter, while the check was running (so busier than idle). On battery, the battery's own figure.");
        if let Some(mw) = s.mw {
            parts.push(format!("the processor drew {}.{} W", mw / 1000, mw % 1000 / 100));
            f.figures.push(("package_mw", mw as u64));
        } else {
            parts.push(String::from("this processor doesn't count its energy"));
        }
        if let Some(p) = crate::aml::latest().filter(|p| p.has_battery()) {
            parts.push(format!("battery: {}", crate::battery::status_text(&p)));
        }
        if let Some(how) = crate::cpuspeed::summary() {
            parts.push(format!("speed: {}", how));
        }
        f.text = capital(&parts.join("; "));
        f
    }
}
