//! Six of the kernel's parts in Bravo held against the Rust they replaced on 20 December 2026
//! (kept in `src/reference`): "Later.txt", "People.txt" and the names of each person's files,
//! the contacts' vCard file and birthdays, the sensor chips, the battery's figures, and
//! spelling's suggestions (all but the dictionary). Inputs made as real files and devices
//! have them, and the same damaged at random.

use std::path::Path;

use bravotest::bravo;
use bravotest::bravo::run::{Items, Kept, Value};
use bravotest::bravo::share::Counted;

use crate::reference::{battery as rb, contacts as rc, hwmon as rh, later as rl, people as rp, spell as rs};
use crate::{differ, part_call, text_of, Score};

/// A little random-number maker, the same every run.
pub(crate) struct Dice(pub(crate) u64);

impl Dice {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub(crate) fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    pub(crate) fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len() as u64) as usize]
    }
}

/// A text damaged at random: characters changed, put in, taken out (whole characters, so it
/// stays a text).
pub(crate) fn damaged(t: &str, d: &mut Dice) -> String {
    let odd = ['\t', '\n', '\r', ' ', '|', ';', ':', ',', '\\', '-', '+', '0', '7', '9', 'a', 'Z', '.', 'é', '\u{2019}', '\u{a0}', 'ß'];
    let mut cs: Vec<char> = t.chars().collect();
    for _ in 0..1 + d.below(6) {
        let at = d.below(cs.len() as u64 + 1) as usize;
        match d.below(3) {
            0 if at < cs.len() => cs[at] = *d.pick(&odd),
            1 if at < cs.len() => {
                cs.remove(at);
            }
            _ => cs.insert(at, *d.pick(&odd)),
        }
    }
    cs.into_iter().collect()
}

pub(crate) fn txt(s: &str) -> Value {
    Value::Text(Counted::new(String::from(s)))
}

pub(crate) fn whole(n: i64) -> Value {
    Value::Whole(n)
}

pub(crate) fn maybe(n: Option<i64>) -> Value {
    n.map_or(Value::Nothing, Value::Whole)
}

pub(crate) fn list(v: Vec<Value>) -> Value {
    Value::List(Counted::new(Items(v)))
}

pub(crate) fn record(code: &bravo::code::Code, name: &str, fields: Vec<Value>) -> Value {
    let k = code.records.iter().position(|r| r.name == name).unwrap_or(0) as u32;
    Value::Record(k, Counted::new(Items(fields)))
}

pub(crate) fn items(v: &Value) -> Vec<Value> {
    match v {
        Value::List(l) => l.0.clone(),
        Value::Record(_, f) => f.0.clone(),
        _ => Vec::new(),
    }
}

pub(crate) fn int(v: &Value) -> Option<i64> {
    if let Value::Whole(w) = v { Some(*w) } else { None }
}

pub(crate) fn truth(v: &Value) -> bool {
    matches!(v, Value::Truth(true))
}

/// A part's source checked and in the standard form, made ready.
pub(crate) fn part(score: &mut Score, folder: &Path, name: &str) -> Option<bravo::code::Code> {
    let source = std::fs::read_to_string(folder.join(format!("{}.bravo", name))).unwrap_or_default();
    match bravo::format(&source) {
        Err(p) => score.check(&format!("parts/{} is in the standard form", name), false, || format!("{}", p)),
        Ok(f) => score.check(&format!("parts/{} is in the standard form", name), f == source, || differ(&source, &f)),
    }
    let code = crate::compiled_as(&source, name, folder, false);
    score.check(&format!("parts: {} in Bravo passes the checker", name), code.is_ok(), || format!("{:?}", code.as_ref().err()));
    code.ok()
}

/// Asked of a part, everything that differs noted (the first few).
pub(crate) fn same(wrong: &mut Vec<String>, what: &str, rust: String, bravo: String) {
    if rust != bravo && wrong.len() < 3 {
        wrong.push(format!("{}\nRust:  {}\nBravo: {}", what, rust, bravo));
    }
}

pub fn exact(score: &mut Score, folder: &Path) {
    later(score, folder);
    people(score, folder);
    contacts(score, folder);
    hwmon(score, folder);
    battery(score, folder);
    spell(score, folder);
}

fn later(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "later") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0x1234_5678);
    let paths = ["Encyclopedia/wikipedia_en_all.zim", "Encyclopedia/Wikipedia (children).zim", "Music/Les Misérables.flac", "Videos/a\u{2019}b.mkv", "x"];
    let mut made: Vec<String> = Vec::new();
    for k in 0..200 {
        let mut list = Vec::new();
        for _ in 0..d.below(5) {
            let from = String::from(*d.pick(&paths));
            let to = if d.below(3) == 0 { String::from(*d.pick(&paths)) } else { from.clone() };
            let replaces = if d.below(4) == 0 { String::from(*d.pick(&paths)) } else { String::new() };
            list.push(rl::Item { from, size: d.below(1 << 40), to, replaces });
        }
        made.push(if k % 2 == 0 { rl::items_text(&list) } else { rl::list_text(&list.iter().map(|i| (i.from.clone(), i.size)).collect::<Vec<_>>()) });
    }
    let mut texts = made.clone();
    for t in &made {
        for _ in 0..10 {
            texts.push(damaged(t, &mut d));
        }
    }
    texts.extend(["", "\n", "a\t-0\n", "a\t+5\r\r\n", "a\t5\t\tb\n", " a \t 5 \n", "a\t18446744073709551615\n"].map(String::from));
    let mut wrong = Vec::new();
    for t in &texts {
        let want = rl::parse(t);
        let got = part_call(&code, "read_list", vec![txt(t)], &mut kept);
        let got_items: Vec<String> = items(got.as_ref().unwrap_or(&Value::Nothing)).iter().map(|i| {
            let f = items(i);
            format!("{:?}|{:?}|{:?}|{:?}", text_of(&f[0]), int(&f[1]), text_of(&f[2]), text_of(&f[3]))
        }).collect();
        // (A size past the greatest whole number isn't a size in Bravo: not a real file's.)
        let want_items: Vec<String> = want.iter().filter(|i| i.size <= i64::MAX as u64).map(|i| format!("{:?}|{:?}|{:?}|{:?}", i.from, Some(i.size as i64), i.to, i.replaces)).collect();
        same(&mut wrong, &format!("read {:?}", t), want_items.join("; "), got_items.join("; "));
        let want_text = rl::items_text(&want.iter().filter(|i| i.size <= i64::MAX as u64).cloned().collect::<Vec<_>>());
        let got_text = got.as_ref().ok().and_then(|g| part_call(&code, "list_text", vec![g.clone()], &mut kept).ok()).map_or(String::from("?"), |v| text_of(&v));
        same(&mut wrong, &format!("written {:?}", t), want_text, got_text);
        let kept_items: Vec<rl::Item> = want.iter().filter(|i| i.size <= i64::MAX as u64).cloned().collect();
        if let Some(i) = kept_items.first() {
            for to in [i.to.clone(), i.to.to_uppercase(), i.to.to_ascii_uppercase(), format!("{}x", i.to)] {
                let w = rl::listed(&kept_items, &to);
                let g = got.as_ref().ok().and_then(|g| part_call(&code, "listed", vec![g.clone(), txt(&to)], &mut kept).ok()).map(|v| truth(&v));
                same(&mut wrong, &format!("listed {:?} in {:?}", to, t), format!("{:?}", Some(w)), format!("{:?}", g));
            }
        }
    }
    score.check(&format!("parts: Later.txt in Bravo is read, written and looked in as Rust did ({} lists, made and damaged)", texts.len()), wrong.is_empty(), || wrong.join("\n"));
}

fn people(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "people") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0x9abc_def1);
    let names = ["Ann", "Grandad Joe", "Zoë", "  Sam  ", "a|b", "Ünal", "Christopher Alexander Montgomery", "", "李"];
    let mut texts: Vec<String> = Vec::new();
    for _ in 0..150 {
        let mut t = String::new();
        for _ in 0..d.below(6) {
            t += &format!("{}|{}|{}|{}\n", d.below(6), d.below(14), if d.below(2) == 0 { d.below(10000) } else { 10000 }, d.pick(&names));
        }
        texts.push(t);
    }
    let made = texts.clone();
    for t in &made {
        for _ in 0..10 {
            texts.push(damaged(t, &mut d));
        }
    }
    texts.extend(["1|2|3|Ann", "1|300|3|Ann\n", "-0|2|3|Ann\n", "4294967295|9|9999|Max\n", "4294967296|9|9|Over\n", "+2|+3|+4|Plus\n", "2|3|4|   \n"].map(String::from));
    let mut wrong = Vec::new();
    let show = |p: &[rp::Person]| p.iter().map(|p| format!("{}|{:?}|{}|{}", p.id, p.name, p.colour, p.pin)).collect::<Vec<_>>().join("; ");
    for t in &texts {
        let want = rp::People::from_text(t);
        let got = part_call(&code, "read_people", vec![txt(t)], &mut kept);
        let got_list: Vec<String> = items(got.as_ref().unwrap_or(&Value::Nothing)).iter().map(|p| {
            let f = items(p);
            format!("{}|{:?}|{}|{}", int(&f[0]).unwrap_or(-1), text_of(&f[1]), int(&f[2]).unwrap_or(-1), int(&f[3]).unwrap_or(-1))
        }).collect();
        same(&mut wrong, &format!("read {:?}", t), show(&want.list), got_list.join("; "));
        let back = got.as_ref().ok().and_then(|g| part_call(&code, "people_text", vec![g.clone()], &mut kept).ok()).map_or(String::from("?"), |v| text_of(&v));
        same(&mut wrong, &format!("written {:?}", t), want.to_text(), back);
        for highest in [0u32, 1, 5, 40] {
            let g = got.as_ref().ok().and_then(|g| part_call(&code, "next_id", vec![g.clone(), whole(highest as i64)], &mut kept).ok()).and_then(|v| int(&v));
            same(&mut wrong, &format!("next after {} in {:?}", highest, t), format!("{:?}", Some(want.next_id(highest) as i64)), format!("{:?}", g));
        }
    }
    let files = [
        "Notes.txt", "notes.TXT", "Contacts.vcf", "Calendar.txt", "Desktop picture.jpg", "Settings.txt", "Settings-3.txt", "Calendar-3.txt", "calendar-12.TXT",
        "Calendar-12345.txt", "Calendar-.txt", "Calendar-3a.txt", "Notes", "Notes-3", "Photo-3.jpg", "a.b-3.c", "People.txt", "people.TXT", "People-12.png",
        "PEOPLE-7.PNG", "people-.png", "People-1a.png", "People-12.jpg", "Playlists-2.txt", "Programs.txt", "Discoveries-9999.txt", "x-1", "", ".", "-3", "Zoë-3.txt",
    ];
    for f in files {
        for id in [0u32, 1, 2, 17] {
            let g = part_call(&code, "own_file", vec![txt(f), whole(id as i64)], &mut kept).map(|v| text_of(&v));
            same(&mut wrong, &format!("own_file {:?} {}", f, id), rp::own_file(f, id), g.unwrap_or_default());
        }
        let g = part_call(&code, "base_name", vec![txt(f)], &mut kept).map(|v| text_of(&v));
        same(&mut wrong, &format!("base_name {:?}", f), rp::base_name(f), g.unwrap_or_default());
        let g = part_call(&code, "is_people_file", vec![txt(f)], &mut kept).map(|v| truth(&v));
        same(&mut wrong, &format!("is_people_file {:?}", f), format!("{:?}", Ok::<bool, String>(rp::is_people_file(f))), format!("{:?}", g));
    }
    for id in [0u32, 1, 2, 99] {
        let g = part_call(&code, "settings_file", vec![whole(id as i64)], &mut kept).map(|v| text_of(&v));
        same(&mut wrong, &format!("settings_file {}", id), rp::settings_file(id), g.unwrap_or_default());
        let g = part_call(&code, "picture_file", vec![whole(id as i64)], &mut kept).map(|v| text_of(&v));
        same(&mut wrong, &format!("picture_file {}", id), rp::picture_file(id), g.unwrap_or_default());
    }
    score.check(&format!("parts: People.txt in Bravo is read and written as Rust did, and each person's files named so ({} lists, {} names)", texts.len(), files.len()), wrong.is_empty(), || wrong.join("\n"));
}

fn contact_of(c: &rc::Contact) -> String {
    format!("{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}", c.name, c.mobile, c.home, c.email, c.address, c.birthday, c.notes)
}

fn contact_val(v: &Value) -> String {
    let f = items(v);
    let born = truth(&f[5]);
    let b = born.then(|| (int(&f[6]).unwrap_or(-1) as u8, int(&f[7]).unwrap_or(-1) as u8, int(&f[8]).unwrap_or(-1) as u16));
    format!("{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}", text_of(&f[0]), text_of(&f[1]), text_of(&f[2]), text_of(&f[3]), text_of(&f[4]), b, text_of(&f[9]))
}

fn contacts(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "contacts") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0x5151_0042);
    let names = ["Ann Smith", "Dr. Zoë von Berg", "Joe", "", "  ", "李 小龍", "O'Brien, Pat; jr"];
    let phones = ["+1 555 0100", "07700 900123", "tel:+44 20 7946 0000", "", "555;0100"];
    let mut made = Vec::new();
    for _ in 0..80 {
        let mut list = Vec::new();
        for _ in 0..1 + d.below(4) {
            list.push(rc::Contact {
                name: String::from(*d.pick(&names)),
                mobile: String::from(*d.pick(&phones)),
                home: String::from(*d.pick(&phones)),
                email: String::from(*d.pick(&["ann@example.com", "", "j,o;e@x"])),
                address: String::from(*d.pick(&["1 High St, Bath", "", "a;b\\c"])),
                birthday: match d.below(3) {
                    0 => None,
                    1 => Some((1 + d.below(12) as u8, 1 + d.below(31) as u8, 0)),
                    _ => Some((1 + d.below(12) as u8, 1 + d.below(31) as u8, 1900 + d.below(120) as u16)),
                },
                notes: String::from(*d.pick(&["", "Line one\nline two", "back\\slash, comma; semi"])),
            });
        }
        made.push(rc::to_vcard(&list));
    }
    // As phones and other programs write them.
    made.extend(
        [
            "BEGIN:VCARD\nVERSION:2.1\nN:Smith;Ann;Marie;Dr.;\nTEL;CELL:555 1234\nTEL;HOME;VOICE:555 9876\nEMAIL;INTERNET:ann@x.org\nEND:VCARD\n",
            "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Joe\r\nitem1.TEL;type=pref:tel:+1-555-0100\r\nitem2.TEL:555 2\r\nitem3.TEL;TYPE=HOME:555 3\r\nBDAY:1990-02-28\r\nNOTE:first\\nsecond\r\n line folded\r\nEND:VCARD\r\n",
            "begin:vcard\nversion:4.0\nfn:Lower Case\nbday:--0604\nadr;type=work:;;10 Downing St;London;;SW1A 2AA;UK\nEND:vCard\n",
            "BEGIN:VCARD\nN:;;;;\nEND:VCARD\nBEGIN:VCARD\nTEL:1\nEND:VCARD\n",
            "BEGIN:VCARD\nFN:No end\n",
            "BEGIN:VCARD\nFN:A\nBEGIN:VCARD\nFN:B\nEND:VCARD\nEND:VCARD\n",
            "BEGIN:VCARD\nFN:Bday\nBDAY:19450604T000000\nBDAY:--13\nEND:VCARD\n",
            "BEGIN:VCARD\nFN:Odd\nBDAY:--0005\nEND:VCARD\n",
        ]
        .map(String::from),
    );
    let mut texts = made.clone();
    for t in &made {
        for _ in 0..6 {
            texts.push(damaged(t, &mut d));
        }
    }
    let mut wrong = Vec::new();
    for t in &texts {
        let want = rc::parse(t);
        let got = part_call(&code, "read_vcard", vec![txt(t)], &mut kept);
        let got_list: Vec<String> = items(got.as_ref().unwrap_or(&Value::Nothing)).iter().map(contact_val).collect();
        same(&mut wrong, &format!("read {:?}", t), want.iter().map(contact_of).collect::<Vec<_>>().join("\n"), got_list.join("\n"));
        let back = got.as_ref().ok().and_then(|g| part_call(&code, "vcard", vec![g.clone()], &mut kept).ok()).map_or(String::from("?"), |v| text_of(&v));
        same(&mut wrong, &format!("written {:?}", t), rc::to_vcard(&want), back);
    }
    let mut births = 0;
    for m in [1u8, 6, 12, 0, 13] {
        for dd in [1u8, 4, 31] {
            for y in [0u16, 1945, 2026, 2030] {
                for today in [(2026u16, 6u8, 4u8), (2026, 1, 1), (2026, 12, 31)] {
                    births += 1;
                    let g = part_call(&code, "birthday_text", [m as i64, dd as i64, y as i64, today.0 as i64, today.1 as i64, today.2 as i64].into_iter().map(whole).collect(), &mut kept).map(|v| text_of(&v));
                    same(&mut wrong, &format!("birthday {:?} on {:?}", (m, dd, y), today), rc::birthday_text((m, dd, y), today), g.unwrap_or_default());
                }
            }
        }
    }
    let typed = [
        "June 4", "4 June 1945", "6/4/1945", "1945-06-04", "jun 4 45", "Mayday 3", "December", "31/12", "13/1/2000", "2/30/99", "1/1/1849", "1/1/2201", "  ",
        "1-2-3", "99999999999/1", "sept 9", "4 Juni 1945", "12-25", "07/04/26",
    ];
    for t in typed {
        for this_year in [2026u16, 2050] {
            let g = part_call(&code, "read_birthday", vec![txt(t), whole(this_year as i64)], &mut kept).map(|v| match v {
                Value::Nothing => None,
                v => {
                    let f = items(&v);
                    Some((int(&f[0]).unwrap_or(-1) as u8, int(&f[1]).unwrap_or(-1) as u8, int(&f[2]).unwrap_or(-1) as u16))
                }
            });
            same(&mut wrong, &format!("typed {:?} in {}", t, this_year), format!("{:?}", rc::parse_birthday(t, this_year)), format!("{:?}", g.ok().flatten()));
        }
    }
    score.check(&format!("parts: contacts in Bravo are read from vCard files and written as Rust did ({} files, made, as phones write them, and damaged), and birthdays said ({}) and read as typed ({})", texts.len(), births, typed.len() * 2), wrong.is_empty(), || wrong.join("\n"));
}

thread_local! {
    static RANDOM: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn random_regs(reg: u16) -> u8 {
    RANDOM.with(|r| r.borrow().get(reg as usize & 0xFFF).copied().unwrap_or(0))
}

fn chip_val(code: &bravo::code::Code, kind: rh::Kind, name: &str) -> Value {
    let (family, nct6798, extra, step, nct6776, sources) = match kind {
        rh::Kind::Nuvoton { nct6798, extra } => (1, nct6798, extra, 0, false, false),
        rh::Kind::Ite { step } => (2, false, false, step as i64, false, false),
        rh::Kind::Fintek => (3, false, false, 0, false, false),
        rh::Kind::NuvotonEc => (4, false, false, 0, false, false),
        rh::Kind::NuvotonOld { nct6776 } => (5, false, false, 0, nct6776, false),
        rh::Kind::Winbond { sources } => (6, false, false, 0, false, sources),
    };
    record(code, "Chip", vec![whole(family), txt(name), Value::Truth(nct6798), Value::Truth(extra), whole(step), Value::Truth(nct6776), Value::Truth(sources), whole(0)])
}

fn hwmon(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "hwmon") else { return };
    let mut kept = Kept::default();
    let mut wrong = Vec::new();
    // Which chip each ID is, as `init` asks: every ID with the 0x87 key (and Fintek's maker),
    // and with ITE's.
    let mut ids = 0;
    for id in (0u32..0x10000).step_by(1) {
        for (maker, ite) in [(0u32, false), (0x1934, false), (0, true)] {
            let want = if ite {
                rh::ite(id as u16).map(|(n, k)| (n, k))
            } else if let Some(c) = rh::nuvoton(id as u16) {
                Some(c)
            } else if maker == 0x1934 {
                rh::fintek(id as u16).map(|n| (n, rh::Kind::Fintek))
            } else {
                rh::nuvoton_other(id as u16)
            };
            if want.is_none() && id % 97 != 0 {
                continue;
            }
            ids += 1;
            let got = part_call(&code, "chip_of", vec![whole(id as i64), whole(maker as i64), Value::Truth(ite)], &mut kept).map(|v| {
                let f = items(&v);
                (int(&f[0]).unwrap_or(-1), text_of(&f[1]))
            });
            let want = want.map(|(n, k)| (items(&chip_val(&code, k, n)).first().and_then(int).unwrap_or(-1), String::from(n))).unwrap_or((0, String::new()));
            same(&mut wrong, &format!("chip {:#06x} maker {:#x} ite {}", id, maker, ite), format!("{:?}", want), format!("{:?}", got.unwrap_or((-2, String::new()))));
        }
    }
    let show = |r: &rh::Readings| format!("{:?} {:?} {:?}", r.temps, r.fans, r.volts);
    let mut d = Dice(0x0bad_cafe);
    let chips: [(rh::Kind, &str, fn(u16) -> u8); 9] = [
        (rh::Kind::Nuvoton { nct6798: false, extra: true }, "Nuvoton NCT6796D", rh::test_nuvoton),
        (rh::Kind::Nuvoton { nct6798: true, extra: true }, "Nuvoton NCT6798D", rh::test_nuvoton),
        (rh::Kind::Nuvoton { nct6798: false, extra: false }, "Nuvoton NCT6779D", rh::test_nuvoton),
        (rh::Kind::Ite { step: 1200 }, "ITE IT8686E", rh::test_ite),
        (rh::Kind::Fintek, "Fintek F71882FG", rh::test_fintek),
        (rh::Kind::NuvotonEc, "Nuvoton NCT6687D", rh::test_ec),
        (rh::Kind::NuvotonOld { nct6776: false }, "Nuvoton NCT6775F", rh::test_old75),
        (rh::Kind::NuvotonOld { nct6776: true }, "Nuvoton NCT6776F", rh::test_old),
        (rh::Kind::Winbond { sources: true }, "Winbond W83667HG-B", rh::test_winbond),
    ];
    let mut runs = 0;
    for round in 0..400 {
        for &(kind, name, test) in &chips {
            let kinds: Vec<rh::Kind> = match kind {
                rh::Kind::Ite { .. } => vec![rh::Kind::Ite { step: 1200 }, rh::Kind::Ite { step: 1600 }, rh::Kind::Ite { step: 1090 }],
                rh::Kind::Winbond { .. } => vec![rh::Kind::Winbond { sources: true }, rh::Kind::Winbond { sources: false }],
                k => vec![k],
            };
            for kind in kinds {
                // (The pretend chip first, then registers made at random.)
                let regs: fn(u16) -> u8 = if round == 0 { test } else { random_regs };
                if round > 0 {
                    RANDOM.with(|r| *r.borrow_mut() = (0..4096).map(|_| if d.below(5) == 0 { *d.pick(&[0u8, 0xff, 0x80, 1, 2, 16, 0x20, 0x0b, 0x60, 0x1f, 7]) } else { d.next() as u8 }).collect());
                }
                for (asus, b550f, msi) in [(false, false, false), (true, false, false), (true, true, false), (false, false, true)] {
                    runs += 1;
                    let want = rh::read_with(kind, name, regs, asus, b550f, msi);
                    let chip = chip_val(&code, kind, name);
                    let order = part_call(&code, "registers", vec![chip.clone(), Value::Truth(b550f)], &mut kept).map(|v| items(&v));
                    let Ok(order) = order else { continue };
                    let values: Vec<Value> = order.iter().map(|r| whole(regs(int(r).unwrap_or(0) as u16) as i64)).collect();
                    let got = part_call(&code, "readings", vec![chip, Value::Truth(asus), Value::Truth(b550f), Value::Truth(msi), list(order), list(values)], &mut kept);
                    let got = got.map(|v| {
                        let f = items(&v);
                        let each = |k: usize| items(&f[k]).iter().map(|r| {
                            let g = items(r);
                            (text_of(&g[0]), int(&g[1]).unwrap_or(-1))
                        }).collect::<Vec<_>>();
                        format!("{:?} {:?} {:?}", each(0), each(1), each(2))
                    });
                    let want_s = show(&want).replace("\", ", "\", ");
                    // (The Rust's numbers have their own types: compared as the same words.)
                    let want_s = want_s;
                    let got_s = got.unwrap_or_else(|e| e);
                    let norm = |s: &str| s.replace(' ', "");
                    if norm(&want_s) != norm(&got_s) {
                        same(&mut wrong, &format!("{} {:?} asus {} b550f {} msi {} round {}", name, kind, asus, b550f, msi, round), want_s, got_s);
                    }
                }
            }
        }
    }
    score.check(&format!("parts: the sensor chips in Bravo are known by their IDs ({} asked) and read as Rust read them ({} readings: the pretend chips and registers made at random, on four kinds of board)", ids, runs), wrong.is_empty(), || wrong.join("\n"));
}

fn element(d: &mut Dice) -> rb::Element {
    let number = match d.below(6) {
        0 => None,
        1 => Some(0xFFFF_FFFF),
        2 => Some(d.next()),
        3 => Some(*d.pick(&[0u64, 1, 2, 3, 4, 5, 7, 0x8000_0000, 0xFFFF_FFFE, 0x1_0000_0005])),
        _ => Some(d.below(100_000)),
    };
    rb::Element { number, words: String::from(*d.pick(&["", "DELL 1234", "LION", "SMP", "Ünicode"])) }
}

fn element_val(code: &bravo::code::Code, e: &rb::Element) -> Value {
    record(code, "Element", vec![maybe(e.number.map(|n| n as u32 as i64)), txt(&e.words)])
}

fn battery_val(code: &bravo::code::Code, b: &rb::Battery) -> Value {
    let i = b.info.as_ref();
    let m = |v: Option<u32>| maybe(v.map(|v| v as i64));
    record(
        code,
        "Battery",
        vec![Value::Truth(b.present), Value::Truth(b.charging), Value::Truth(b.discharging), m(b.remaining), m(b.rate), m(b.avg_rate), m(i.and_then(|i| i.full)), m(i.and_then(|i| i.design))],
    )
}

fn battery(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "battery") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0x7777_1111);
    let mut wrong = Vec::new();
    let opt = |v: &Value| int(v);
    let mut asked = 0;
    for _ in 0..3000 {
        let bix = d.below(2) == 0;
        let p: Vec<rb::Element> = (0..if bix { 20 } else { 13 } + d.below(3)).map(|_| element(&mut d)).collect();
        let pv = list(p.iter().map(|e| element_val(&code, e)).collect());
        let want = rb::info(bix, &p);
        let got = part_call(&code, "info", vec![Value::Truth(bix), pv.clone()], &mut kept).map(|v| {
            let f = items(&v);
            format!("{} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}", truth(&f[0]), opt(&f[1]), opt(&f[2]), opt(&f[3]), opt(&f[4]), text_of(&f[5]), text_of(&f[6]), text_of(&f[7]), text_of(&f[8]))
        });
        let m = |v: Option<u32>| v.map(|v| v as i64);
        same(&mut wrong, &format!("info {:?}", p), format!("{} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}", want.mwh, m(want.design), m(want.full), m(want.voltage), m(want.cycles), want.model, want.serial, want.chemistry, want.maker), got.unwrap_or_default());
        let mut b = rb::Battery::default();
        let q: Vec<rb::Element> = (0..4 + d.below(2)).map(|_| element(&mut d)).collect();
        rb::state(&mut b, &q);
        let got = part_call(&code, "state", vec![list(q.iter().map(|e| element_val(&code, e)).collect())], &mut kept).map(|v| {
            let f = items(&v);
            format!("{} {} {} {:?} {:?} {:?}", truth(&f[0]), truth(&f[1]), truth(&f[2]), opt(&f[3]), opt(&f[4]), opt(&f[5]))
        });
        same(&mut wrong, &format!("state {:?}", q), format!("{} {} {} {:?} {:?} {:?}", b.charging, b.discharging, b.critical, m(b.remaining), m(b.rate), m(b.voltage)), got.unwrap_or_default());
        asked += 2;
    }
    // The figures, over batteries made at random (one to three of them).
    let num = |d: &mut Dice| -> Option<u32> {
        match d.below(5) {
            0 => None,
            1 => Some(0),
            _ => Some(d.below(90_000) as u32),
        }
    };
    for _ in 0..5000 {
        let mut p = rb::Power { batteries: Vec::new(), on_ac: *d.pick(&[None, Some(true), Some(false)]) };
        for _ in 0..1 + d.below(3) {
            let info = (d.below(4) != 0).then(|| rb::Info { design: num(&mut d), full: num(&mut d), ..rb::Info::default() });
            p.batteries.push(rb::Battery { present: d.below(5) != 0, charging: d.below(2) == 0, discharging: d.below(2) == 0, remaining: num(&mut d), rate: num(&mut d), avg_rate: num(&mut d), info, ..rb::Battery::default() });
        }
        let all = list(p.batteries.iter().map(|b| battery_val(&code, b)).collect());
        let ac = match p.on_ac {
            Some(true) => 1,
            Some(false) => 0,
            None => -1,
        };
        for b in &p.batteries {
            let bv = battery_val(&code, b);
            for (f, want) in [("percent", b.percent().map(|v| v as i64)), ("minutes", b.minutes().map(|v| v as i64)), ("health", b.health().map(|v| v as i64))] {
                let g = part_call(&code, f, vec![bv.clone()], &mut kept).map(|v| int(&v));
                same(&mut wrong, &format!("{} of {:?}", f, b), format!("{:?}", want), format!("{:?}", g.unwrap_or(Some(-1))));
                asked += 1;
            }
        }
        let g = part_call(&code, "all_percent", vec![all.clone()], &mut kept).map(|v| int(&v));
        same(&mut wrong, &format!("all_percent of {:?}", p), format!("{:?}", p.percent().map(|v| v as i64)), format!("{:?}", g.unwrap_or(Some(-1))));
        let g = part_call(&code, "all_minutes", vec![all.clone()], &mut kept).map(|v| int(&v));
        same(&mut wrong, &format!("all_minutes of {:?}", p), format!("{:?}", p.minutes().map(|v| v as i64)), format!("{:?}", g.unwrap_or(Some(-1))));
        let g = part_call(&code, "on_battery", vec![all, whole(ac)], &mut kept).map(|v| truth(&v));
        same(&mut wrong, &format!("on_battery of {:?}", p), format!("{:?}", Ok::<bool, String>(p.on_battery())), format!("{:?}", g));
        asked += 3;
    }
    score.check(&format!("parts: the battery in Bravo is read from its packages and its charge, time left and health worked out as Rust did ({} asked)", asked), wrong.is_empty(), || wrong.join("\n"));
}

fn spell(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "spell") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0x5e11_5e11);
    let mut wrong = Vec::new();
    let mut words: Vec<String> = [
        "teh", "the", "recieve", "receive", "definately", "seperate", "phone", "fone", "nite", "night", "knock", "nok", "xylophone", "psalm", "gnome", "knee",
        "write", "laugh", "enough", "night", "sign", "nation", "vision", "thomas", "watch", "dumb", "edge", "judge", "cheese", "school", "phonetic", "fonetik",
        "partee", "party", "colour", "color", "alot", "a", "", "it's", "o'clock", "café", "naïve", "über", "straße", "mississippi", "aaaaaaaa", "qwerty", "zz",
        "accommodate", "acommodate", "rhythm", "rythm", "wednesday", "wensday", "february", "febuary", "y", "why", "eye", "ghost", "shoe", "ocean", "science",
    ]
    .map(String::from)
    .to_vec();
    let letters = b"abcdefghijklmnopqrstuvwxyz'";
    for _ in 0..300 {
        let n = 1 + d.below(12) as usize;
        words.push((0..n).map(|_| letters[d.below(27) as usize] as char).collect());
    }
    let mut asked = 0;
    let lossy = |b: &[u8]| String::from(String::from_utf8_lossy(b));
    for (k, w) in words.iter().enumerate() {
        let key = part_call(&code, "sound_key", vec![txt(w)], &mut kept).map(|v| text_of(&v));
        same(&mut wrong, &format!("sound of {:?}", w), lossy(&rs::sounds(w.as_bytes())), key.unwrap_or_default());
        let mut want = Vec::new();
        rs::edits(w.as_bytes(), &mut |c| want.push(lossy(c)));
        let got = part_call(&code, "edits", vec![txt(w)], &mut kept).map(|v| items(&v).iter().map(text_of).collect::<Vec<_>>());
        same(&mut wrong, &format!("edits of {:?}", w), format!("{:?}", want), format!("{:?}", got.unwrap_or_default()));
        for _ in 0..6 {
            let other = &words[d.below(words.len() as u64) as usize];
            let g = part_call(&code, "distance", vec![txt(w), txt(other)], &mut kept).map(|v| int(&v));
            same(&mut wrong, &format!("distance {:?} {:?}", w, other), format!("{:?}", Some(rs::distance(w.as_bytes(), other.as_bytes()) as i64)), format!("{:?}", g.unwrap_or(Some(-1))));
            asked += 1;
        }
        // The ranking, of found words made of its edits (each a level from 0 to 6).
        if k % 3 == 0 && w.len() <= 40 {
            let mut found: Vec<(String, u8)> = Vec::new();
            for c in &want {
                if found.len() < 12 && d.below(40) == 0 {
                    found.push((c.clone(), d.below(7) as u8));
                }
            }
            found.push((w.to_uppercase(), 1));
            let want_rank = rs::ranked(w.as_bytes(), found.clone());
            let fv = list(found.iter().map(|(s, l)| record(&code, "Found", vec![txt(s), whole(*l as i64)])).collect());
            let got = part_call(&code, "ranked", vec![txt(w), fv], &mut kept).map(|v| items(&v).iter().map(text_of).collect::<Vec<_>>());
            same(&mut wrong, &format!("ranked for {:?} of {:?}", w, found), format!("{:?}", want_rank), format!("{:?}", got.unwrap_or_default()));
        }
        asked += 2;
    }
    let all: Vec<Value> = words.iter().map(|w| txt(w)).collect();
    let got = part_call(&code, "sound_keys", vec![list(all)], &mut kept).map(|v| items(&v).iter().map(text_of).collect::<Vec<_>>());
    same(&mut wrong, "sound_keys of them all", format!("{:?}", words.iter().map(|w| lossy(&rs::sounds(w.as_bytes()))).collect::<Vec<_>>()), format!("{:?}", got.unwrap_or_default()));
    score.check(&format!("parts: spelling's suggestions in Bravo are worked out as Rust did: sounds, spellings one edit away, typo distances and the ranking ({} words, {} asked)", words.len(), asked), wrong.is_empty(), || wrong.join("\n"));
}
