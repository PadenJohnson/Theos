//! The Files window (25 December 2026): drawn by the kernel's part `filesui.bravo` and by the
//! Rust that drew it before (`reference/filesui.rs`, onto a canvas that writes each call
//! down), from the same made-up folder, drives, dialog and window, and compared stroke for
//! stroke; then what a press lands on, at spots all over the window; its tools; and where its
//! rows go. The words' widths are made up, the same for both.

use crate::filesacts::in_sight;
use crate::filesfacts as told;
use crate::host_parts::{Val, Value};
use crate::reference::filesui::{self as old, kernel};
use crate::six::Dice;
use crate::Score;

thread_local! {
    /// How many times as wide the made-up letters are, for the window being made.
    static WIDER: std::cell::Cell<i32> = const { std::cell::Cell::new(1) };
}

/// How wide words are (made up: each letter by what it is, thick letters and the bigger ones a
/// little wider; in some windows two or three times as wide, so that names are cut short).
pub fn wide(s: &str, big: bool, bold: bool) -> i32 {
    WIDER.with(|w| w.get()) * s.chars().map(|c| 3 + (c as u32 % 4) as i32 + bold as i32 + 2 * big as i32).sum::<i32>()
}

/// Whoever answers the part's drawing words: only how wide words are.
struct Measures {
    big: bool,
    bold: bool,
}

impl bravotest::bravo::run::Host for Measures {
    fn show(&mut self, _line: &str) {}

    fn kit(&mut self, _kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        match function {
            "letters" => {
                self.big = args.first().is_some_and(|v| v.whole() >= 18);
                Ok(Value::Nothing)
            }
            "bold" => {
                self.bold = args.first().is_some_and(Value::truth);
                Ok(Value::Nothing)
            }
            "written_wide" => Ok(Value::Number(wide(args.first().map_or("", Value::text), self.big, self.bold) as f64)),
            _ => Err(format!("the Files window's part asked for `{}`", function)),
        }
    }
}

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::host_parts::ask_hosted("filesui", function, args, &mut Measures { big: false, bold: false })
}

fn name(d: &mut Dice) -> String {
    let all = [
        "Photos", "Trip to the sea", "holiday.jpg", "IMG_0001.JPG", "song.mp3", "film.mp4", "Letters.zip", "PACKED.ZIP", "diary.txt.locked", "Report.docx", "budget.XLSX", "plan.pdf", "pdf", "notes", "x",
        "program.bravo", "novel.epub", "wiki.zim", "a file with a very long name that goes on and on past any room there is for it.txt", "Caf\u{e9} \u{263a}.csv", "two  spaces.rtf", ".hidden", "ends.",
    ];
    // (Now and then letters of any number, so that every place words are cut short is come to
    // from both sides; and each kind of document.)
    match d.below(5) {
        0 => (0..d.below(90)).map(|_| *d.pick(&['a', 'i', 'm', 'W', ' ', '.', 'e'])).collect(),
        1 => format!("{}.{}", (0..d.below(30)).map(|_| *d.pick(&['a', 'l', 'w'])).collect::<String>(), d.pick(&["doc", "docx", "odt", "rtf", "xls", "xlsx", "xlsm", "ods", "csv", "pdf", "bravo", "epub", "zim", "xl", "od", "DOC", "zip", "jpg", "mp3", "mp4", "locked"])),
        _ => String::from(*d.pick(&all)),
    }
}

fn words(d: &mut Dice) -> String {
    if d.below(4) == 0 {
        return (0..d.below(120)).map(|_| *d.pick(&['a', 'i', 'm', 'W', ' ', ' ', 'e'])).collect();
    }
    let all = ["", "Kingston", "SD card", "Pixel 9", "A message that is long enough to run onto a second line and then a third, and perhaps past that, to see where it's cut", "Short.", "No  spaces\ninside", "USB drive"];
    String::from(*d.pick(&all))
}

/// What a kernel might know.
fn known(d: &mut Dice) -> old::Known {
    let b = |d: &mut Dice| d.below(2) == 0;
    old::Known {
        drives: (0..d.below(5)).map(|_| (words(d), d.below(4) as i64)).collect(),
        stuck: d.below(3) == 0,
        writable: b(d),
        vault_sizes: b(d).then(|| words(d)),
        vault_locked: b(d),
        kids: b(d),
        one_click: b(d),
        accent: *d.pick(&[0x3478F6u32, 0xC83C28, 0]),
        colours: (0..11).map(|k| 0x101010 * k + d.below(16) as u32).collect(),
        locked: b(d).then(|| (words(d), words(d), [vec![], vec![String::from("password")], vec![String::from("TPM"), String::from("recovery key")], vec![String::from("TPM and PIN"), String::from("password")]][d.below(4) as usize].clone())),
    }
}

fn entry(d: &mut Dice) -> kernel::fs::DirEntry {
    kernel::fs::DirEntry { name: name(d), is_dir: d.below(4) == 0, size: *d.pick(&[0u64, 1, 999, 1000, 123_456, 7_000_000_000]), mtime: *d.pick(&[0u32, 1, 20_000]) }
}

fn pass(d: &mut Dice, which: i32) -> kernel::textfield::PassField {
    kernel::textfield::PassField { text: "x".repeat(d.below(14) as usize), shown: d.below(2) == 0, caps: d.below(3) == 0, which }
}

/// A Files window in some state: a place, a folder of rows, and now and then a dialog.
fn window(d: &mut Dice, k: &old::Known) -> old::Files {
    let b = |d: &mut Dice| d.below(2) == 0;
    let place = match d.below(6) {
        0 | 1 => old::Place::Library,
        2 => old::Place::Vault,
        3 => old::Place::Bin,
        // (A drive that's there, or one that's gone.)
        _ => old::Place::Usb { drive: if k.drives.is_empty() || d.below(6) == 0 { 9 } else { d.below(k.drives.len() as u64) as u32 }, vol: 0 },
    };
    let folder = |d: &mut Dice| kernel::fs::DirEntry { name: name(d), is_dir: true, size: 0, mtime: 0 };
    let total = [0u64, 1, 5, 30, 400][d.below(5) as usize];
    let entries: Vec<_> = (0..d.below(total + 1)).map(|_| entry(d)).collect();
    let picker = |d: &mut Dice| old::Picker {
        purpose: [old::PickFor::Move, old::PickFor::Copy, old::PickFor::Unpack][d.below(3) as usize],
        place: if d.below(2) == 0 || k.drives.is_empty() { old::Place::Library } else { old::Place::Usb { drive: d.below(k.drives.len() as u64 + 1) as u32, vol: 0 } },
        path: (0..1 + d.below(3)).map(|_| folder(d)).collect(),
        folders: (0..d.below(11)).map(|_| folder(d)).collect(),
        selected: (d.below(2) == 0).then(|| d.below(11) as usize),
    };
    let dialog = match d.below(20) {
        0 => old::Dialog::Name(old::NameFor::NewFolder, kernel::textfield::TextField),
        1 => old::Dialog::Name(old::NameFor::Rename, kernel::textfield::TextField),
        2 | 3 => old::Dialog::Name(old::NameFor::Unlock, kernel::textfield::TextField),
        4 | 5 => old::Dialog::Pick(picker(d)),
        6 | 7 => old::Dialog::Confirm([old::Confirm::Recycle, old::Confirm::DeleteForever, old::Confirm::EmptyBin, old::Confirm::Unpack, old::Confirm::VaultDelete, old::Confirm::TakeOut, old::Confirm::VaultUnlock][d.below(7) as usize]),
        8 => old::Dialog::Message(words(d)),
        9 | 10 => old::Dialog::Lock(old::LockAsk {
            fields: [pass(d, 0), pass(d, 1)],
            at: d.below(2) as usize,
            hard: d.below(3) as usize,
            problem: [None, Some("The two aren't the same."), Some("A problem whose words are long enough that they have to be cut short in a narrow window, as some are")][d.below(3) as usize],
        }),
        11 => old::Dialog::Unlock(pass(d, 0), b(d)),
        12 => old::Dialog::VaultOpen(pass(d, 0), b(d), None),
        _ => old::Dialog::None,
    };
    old::Files {
        place,
        path: (0..1 + d.below(3) * (d.below(2))).map(|_| folder(d)).collect(),
        origins: (0..d.below(entries.len() as u64 + 2)).map(|_| words(d)).collect(),
        selected: (d.below(2) == 0).then(|| d.below(entries.len() as u64 + 2) as usize),
        scroll: if d.below(2) == 0 { 0 } else { d.below(entries.len() as u64 * 44 + 100) as i32 },
        entries,
        last_click: None,
        dialog,
        unlock_asked: None,
        unlock_failed: b(d),
        vault_closed: d.below(3) == 0,
    }
}

/// What's to be shown, gathered as the kernel's `files.rs` gathers it: only the rows that may
/// be in sight, in the list the part says the window has.
fn facts(files: &old::Files, storage: &kernel::library::Storage, usb: &kernel::usb::Usb, area_tall: i32) -> told::Facts {
    let k = old::known_now();
    let mut places = vec![old::Place::Library, old::Place::Vault, old::Place::Bin];
    places.extend(old::usb_places(usb).into_iter().map(|(p, _)| p));
    let picked = files.selected_entry();
    let (first, many) = in_sight(files.entries.len(), area_tall, files.scroll);
    let none = told::Picking { picked: -1, ..told::Picking::default() };
    let mut dialog = told::Dialog { picking: none, ..told::Dialog::default() };
    match &files.dialog {
        old::Dialog::None => {}
        old::Dialog::Name(what, _) => {
            dialog.kind = match what {
                old::NameFor::NewFolder => 1,
                old::NameFor::Rename => 2,
                old::NameFor::Unlock => 3,
            }
        }
        old::Dialog::Pick(p) => {
            dialog.kind = 4;
            dialog.picking = told::Picking {
                purpose: p.purpose as i64,
                inside: p.path.len() > 1,
                names: p.path.iter().skip(1).map(|e| e.name.clone()).collect(),
                place: match p.place {
                    old::Place::Usb { .. } => old::usb_places(usb).into_iter().find(|(q, _)| *q == p.place).map(|(_, n)| n).unwrap_or_else(|| String::from("USB drive")),
                    _ => String::from("Theos storage"),
                },
                can_switch: old::Files::can_switch(p, usb),
                folders: p.folders.iter().take(12).map(|e| e.name.clone()).collect(),
                many: p.folders.len() as i64,
                picked: p.selected.map_or(-1, |i| i as i64),
            };
        }
        old::Dialog::Confirm(c) => (dialog.kind, dialog.sure) = (5, *c as i64),
        old::Dialog::Message(m) => (dialog.kind, dialog.said) = (6, m.clone()),
        old::Dialog::Lock(a) => {
            dialog.kind = 7;
            (dialog.shown, dialog.caps, dialog.typing_on, dialog.hard) = (a.fields[0].shown, a.fields[a.at].caps(), a.at as i64, a.hard as i64);
            (dialog.problem, dialog.typed) = (a.problem.map(String::from), a.fields[0].text.chars().count() as i64);
        }
        old::Dialog::Unlock(f, failed) => (dialog.kind, dialog.shown, dialog.wrong, dialog.caps) = (8, f.shown, *failed, f.caps()),
        old::Dialog::VaultOpen(f, failed, _) => (dialog.kind, dialog.shown, dialog.wrong, dialog.caps) = (9, f.shown, *failed, f.caps()),
    }
    if let (3, old::Place::Usb { drive, vol }) = (dialog.kind, files.place) {
        let (number, said, needs) = usb.locked_info(drive, vol).unwrap_or_default();
        (dialog.key_number, dialog.key_words, dialog.needs) = (number, said, needs);
    }
    dialog.try_failed = files.unlock_failed;
    told::Facts {
        place: match files.place {
            old::Place::Library => 0,
            old::Place::Vault => 1,
            old::Place::Bin => 2,
            old::Place::Usb { .. } => 3,
        },
        at: places.iter().position(|p| *p == files.place).map_or(-1, |i| i as i64),
        has_storage: storage.library.is_some(),
        drives: k.drives.iter().map(|(name, kind)| told::Drive { name: name.clone(), kind: *kind }).collect(),
        stuck: usb.stuck() != 0,
        top: files.top(),
        place_name: files.place_name(usb),
        path: files.path_text(),
        vault_closed: files.vault_closed,
        vault_sizes: if files.place == old::Place::Vault && !files.vault_closed { kernel::vaultjob::sizes() } else { None },
        vault_locked: kernel::vaultjob::locked(),
        kids: kernel::library::kids_lock(),
        disc: matches!(files.place, old::Place::Usb { drive, .. } if usb.is_disc(drive)),
        can_copy_out: !old::copy_targets(usb).is_empty(),
        one_click: kernel::clicks::one_click(),
        accent: kernel::gfx::accent() as i64,
        colours: k.colours.iter().take(10).map(|c| *c as i64).collect(),
        total: files.entries.len() as i64,
        first: first as i64,
        entries: files.entries[first..first + many]
            .iter()
            .enumerate()
            .map(|(n, e)| told::Entry {
                name: e.name.clone(),
                folder: e.is_dir,
                locked: kernel::lockjob::is_locked_name(&e.name),
                photo: kernel::import::is_photo(&e.name),
                song: kernel::movie::is_music(&e.name),
                video: kernel::movie::is_video(&e.name),
                size: kernel::disk::human(e.size),
                changed: kernel::settings::when_text(e.mtime),
                from: files.origins.get(first + n).cloned().unwrap_or_default(),
            })
            .collect(),
        picked: files.selected.map_or(-1, |i| i as i64),
        picked_name: picked.as_ref().map_or(String::new(), |e| e.name.clone()),
        picked_zip: picked.as_ref().is_some_and(old::is_zip),
        picked_locked: picked.as_ref().is_some_and(|e| !e.is_dir && kernel::lockjob::is_locked_name(&e.name)),
        scrolled: files.scroll as i64,
        dialog,
    }
}

fn rect(r: kernel::gfx::Rect) -> told::Rect {
    told::Rect { x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64 }
}

/// Rounds of made-up windows: how many strokes, presses and tools were the same, or the first
/// that weren't.
fn same(rounds: usize) -> Result<(usize, usize, usize), String> {
    let mut d = Dice(0xf11e_5);
    let (mut strokes, mut presses, mut tools) = (0, 0, 0);
    for round in 0..rounds {
        WIDER.with(|w| w.set(*d.pick(&[1, 1, 2, 3])));
        let k = known(&mut d);
        old::told_that(&k);
        let files = window(&mut d, &k);
        let (storage, usb) = (kernel::library::Storage { library: (d.below(5) != 0).then_some(()) }, kernel::usb::Usb);
        let r = kernel::gfx::Rect::new(
            d.below(300) as i32,
            d.below(200) as i32,
            match d.below(4) {
                0 => 60 + d.below(1700) as i32,
                1 => 300 + d.below(400) as i32,
                _ => *d.pick(&[640i32, 900, 1100, 1600]) + d.below(50) as i32,
            },
            // (Among the heights, those at which "Try again" just fits above Drives, and just doesn't.)
            match d.below(6) {
                0 => 30 + d.below(1000) as i32,
                1 => *d.pick(&[349i32, 350, 351, 363, 364, 365, 407, 408, 409, 452]),
                _ => *d.pick(&[300i32, 480, 640, 900]) + d.below(50) as i32,
            },
        );
        let place = match files.place {
            old::Place::Library => 0,
            old::Place::Vault => 1,
            old::Place::Bin => 2,
            old::Place::Usb { .. } => 3,
        };
        let said = |f: &told::Facts| format!("round {}, a window {:?}\n        the kernel knows {:?}\n        shown {:?}", round, r, k, f);
        // Where the rows go.
        let area = files.list_area(r);
        let Some(got) = ask("list_area", vec![Val::Whole(place), rect(r).val()]) else { return Err(format!("round {}: the part gave no list", round)) };
        if told::Rect::of(&got) != rect(area) {
            return Err(format!("round {}, a window {:?}, place {}: the list is at {:?} by the Rust, {:?} by Bravo", round, r, place, area, told::Rect::of(&got)));
        }
        let f = facts(&files, &storage, &usb, area.h);
        // What's drawn.
        let mut canvas = kernel::gfx::Canvas::default();
        files.draw(&mut canvas, r, &storage, &usb);
        let Some(got) = ask("drawn", vec![f.val(), rect(r).val()]) else { return Err(format!("the part drew nothing\n        {}", said(&f))) };
        let is: Vec<told::Stroke> = got.items().iter().map(told::Stroke::of).collect();
        if canvas.strokes != is {
            let n = canvas.strokes.iter().zip(&is).position(|(a, b)| a != b).unwrap_or(canvas.strokes.len().min(is.len()));
            return Err(format!("stroke {} of {} (the part has {}): {:?} by the Rust, {:?} by Bravo\n        {}", n + 1, canvas.strokes.len(), is.len(), canvas.strokes.get(n), is.get(n), said(&f)));
        }
        strokes += is.len();
        // The tools.
        let was: Vec<told::Tool> = files.tools(&usb).iter().map(|(name, ready)| told::Tool { name: String::from(*name), ready: *ready }).collect();
        let is: Option<Vec<told::Tool>> = ask("tools", vec![f.val()]).map(|v| v.items().iter().map(told::Tool::of).collect());
        if is.as_ref() != Some(&was) {
            return Err(format!("the tools: {:?} by the Rust, {:?} by Bravo\n        {}", was, is, said(&f)));
        }
        tools += was.len();
        // What a press lands on: at spots all over the window, and in the middle of everything
        // that's drawn.
        let mut spots: Vec<(i32, i32)> = (0..30).map(|_| (r.x - 20 + d.below(r.w.max(1) as u64 + 40) as i32, r.y - 20 + d.below(r.h.max(1) as u64 + 40) as i32)).collect();
        spots.extend(canvas.strokes.iter().filter(|s| s.kind <= 2 && s.c > 0 && s.d > 0).map(|s| ((s.a + d.below(s.c as u64) as i64) as i32, (s.b + d.below(s.d as u64) as i64) as i32)));
        for (x, y) in spots {
            let was = old::hit(&files, x, y, r, &storage, &usb);
            let is = ask("pressed", vec![f.val(), rect(r).val(), Val::Whole(x as i64), Val::Whole(y as i64)]).map(|v| told::Hit::of(&v)).map(|h| (h.what, h.which));
            if is != Some(was) {
                return Err(format!("a press at {}, {}: {:?} by the Rust, {:?} by Bravo\n        {}", x, y, was, is, said(&f)));
            }
            presses += 1;
        }
    }
    Ok((strokes, presses, tools))
}

/// How long the window takes to draw, the Rust's way and the part's (with what the kernel's
/// Rust does around the part: what's shown made what the part takes, and its strokes read
/// back): `bravotest files speed`.
pub fn speed() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    WIDER.with(|w| w.set(2));
    let mut d = Dice(0xf11e_5);
    let k = old::Known { drives: vec![(String::from("Kingston"), 0), (String::from("Pixel 9"), 1)], one_click: false, accent: 0x3478F6, colours: (0..11).map(|n| 0x101010 * n).collect(), ..old::Known::default() };
    old::told_that(&k);
    let (storage, usb) = (kernel::library::Storage { library: Some(()) }, kernel::usb::Usb);
    let r = kernel::gfx::Rect::new(115, 90, 1050, 595);
    let timed = |work: &mut dyn FnMut() -> usize| {
        let mut best = f64::MAX;
        let mut n = 0;
        for _ in 0..7 {
            let t = std::time::Instant::now();
            for _ in 0..20 {
                n = std::hint::black_box(work());
            }
            best = best.min(t.elapsed().as_secs_f64() / 20.0);
        }
        (best * 1e6, n)
    };
    for (what, rows, dialog) in [("a folder of 6", 6usize, false), ("a folder of 3,000, 12 in sight", 3000, false), ("the same with a dialog open", 3000, true)] {
        let files = old::Files {
            place: old::Place::Library,
            path: vec![kernel::fs::DirEntry { name: String::from("top"), is_dir: true, size: 0, mtime: 0 }],
            entries: (0..rows).map(|_| entry(&mut d)).collect(),
            origins: Vec::new(),
            selected: Some(2),
            scroll: 0,
            last_click: None,
            dialog: if dialog { old::Dialog::Confirm(old::Confirm::Recycle) } else { old::Dialog::None },
            unlock_asked: None,
            unlock_failed: false,
            vault_closed: false,
        };
        let area = files.list_area(r);
        let (was, strokes) = timed(&mut || {
            let mut canvas = kernel::gfx::Canvas::default();
            files.draw(&mut canvas, r, &storage, &usb);
            canvas.strokes.len()
        });
        let (gathered, _) = timed(&mut || facts(&files, &storage, &usb, area.h).entries.len());
        let (is, _) = timed(&mut || {
            let f = facts(&files, &storage, &usb, area.h);
            ask("drawn", vec![f.val(), rect(r).val()]).map_or(0, |v| v.items().iter().map(told::Stroke::of).count())
        });
        println!("      {}: {} strokes; the Rust {:.0} millionths of a second, with the part {:.0} ({:.0} of them gathering what's shown)", what, strokes, was, is, gathered);
    }
}

pub fn exact(score: &mut Score) {
    // (As the kernel runs it: with machine code. `FILES_PLAIN=1`: as instructions.)
    if std::env::var_os("FILES_PLAIN").is_none() {
        crate::host_parts::with_machine_code(|code| {
            bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
        });
    }
    let rounds = std::env::var("FILES_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(4000);
    let quiet = std::panic::take_hook();
    if std::env::var("FILES_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(|| same(rounds)).unwrap_or_else(|e| Err(format!("something stopped the program: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (strokes, presses, tools) = *done.as_ref().unwrap_or(&(0, 0, 0));
    score.check(&format!("files window: {} windows drawn in {} strokes, {} presses and {} tools are the Rust's", rounds, strokes, presses, tools), done.is_ok(), || done.clone().err().unwrap_or_default());
}
