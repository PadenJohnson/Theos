//! Seven of the kernel's parts in Bravo held against the Rust they replaced on 20 December
//! 2026 (kept in `src/reference`): the fuzzy matching and the search's ranking, the Notes file
//! and its search box, the Calendar's events, and what the firmware says of the processor,
//! the thermal zones and the screen's brightness (with what Theos did about the
//! temperatures). Inputs made as real files and firmware have them, and the same damaged at
//! random.

use std::path::Path;

use bravotest::bravo;
use bravotest::bravo::run::{Kept, Value};

use crate::reference::processor::V;
use crate::reference::{brightness as rbr, calendar as rc, fuzzy as rf, notes as rn, processor as rp, search as rs, thermal as rt};
use crate::six::{damaged, items, list, part, record, same, txt, whole, Dice};
use crate::{part_call, Score};

/// A Bravo value written out, to hold against the Rust's written out the same way.
fn sv(v: &Value) -> String {
    match v {
        Value::Nothing => String::from("nothing"),
        Value::Whole(w) => w.to_string(),
        Value::Truth(t) => t.to_string(),
        Value::Text(t) => format!("{:?}", t.to_string()),
        Value::List(l) => format!("[{}]", l.0.iter().map(sv).collect::<Vec<_>>().join(", ")),
        Value::Record(_, f) => format!("({})", f.0.iter().map(sv).collect::<Vec<_>>().join(", ")),
        Value::Number(n) => n.to_string(),
        _ => String::from("(something else)"),
    }
}

fn q(s: &str) -> String {
    format!("{:?}", s)
}

fn opt<T: ToString>(o: Option<T>) -> String {
    o.map_or(String::from("nothing"), |v| v.to_string())
}

fn lst(v: Vec<String>) -> String {
    format!("[{}]", v.join(", "))
}

fn rec(v: Vec<String>) -> String {
    format!("({})", v.join(", "))
}

fn truth_v(b: bool) -> Value {
    Value::Truth(b)
}

fn texts(v: &[String]) -> Value {
    list(v.iter().map(|s| txt(s)).collect())
}

/// A function of a part asked, its answer written out (or where it stopped).
fn ask(code: &bravo::code::Code, kept: &mut Kept, f: &str, args: Vec<Value>) -> String {
    match part_call(code, f, args, kept) {
        Ok(v) => sv(&v),
        Err(e) => format!("stopped: {}", e),
    }
}

pub fn exact(score: &mut Score, folder: &Path) {
    fuzzy(score, folder);
    search(score, folder);
    notes(score, folder);
    calendar(score, folder);
    processor(score, folder);
    thermal(score, folder);
    brightness(score, folder);
}

/// A word of random letters, mostly from a few (so words come out near each other), with
/// letters past ASCII now and then.
fn word(d: &mut Dice, longest: u64) -> String {
    let few = ["a", "b", "c", "e", "l", "n", "o", "r", "s", "t", "ph", "f", "é", "ß", "ö", "李", "1"];
    (0..d.below(longest + 1)).map(|_| *d.pick(&few)).collect()
}

/// A word with a slip or two in it: a letter changed, missing, put in, or two swapped.
fn slipped(w: &str, d: &mut Dice) -> String {
    let mut cs: Vec<char> = w.chars().collect();
    for _ in 0..1 + d.below(2) {
        let at = d.below(cs.len() as u64 + 1) as usize;
        match d.below(4) {
            0 if at < cs.len() => cs[at] = *d.pick(&['a', 'e', 'x', 'é']),
            1 if at < cs.len() => {
                cs.remove(at);
            }
            2 if at + 1 < cs.len() => cs.swap(at, at + 1),
            _ => cs.insert(at, *d.pick(&['a', 'h', 'z'])),
        }
    }
    cs.into_iter().collect()
}

/// A name or title: words with marks of any kind between.
fn hay(d: &mut Dice) -> String {
    let between = [" ", " ", "-", ".", "'", "_", "/", "\u{a0}", ", ", "  "];
    let mut s = word(d, 9);
    for _ in 0..d.below(4) {
        s.push_str(d.pick(&between));
        s.push_str(&word(d, 9));
    }
    s
}

fn fuzzy(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "fuzzy") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0xf022_7001);
    let mut wrong = Vec::new();
    // The checks `mathtest` made of the Rust, made of the Bravo.
    let cases = [("calender", "calendar", 1), ("exel", "excel", 1), ("jonh", "john", 1), ("wrighter", "writer", 2), ("kitten", "sitting", 3), ("ca", "abc", 3), ("abcdef", "abcdef", 0)];
    for (a, b, n) in cases {
        same(&mut wrong, &format!("distance {:?} {:?}", a, b), n.to_string(), ask(&code, &mut kept, "distance_of", vec![txt(a), txt(b), whole(5)]));
    }
    let found = [("calender", "calendar"), ("exel", "spreadsheets excel csv"), ("jonh", "john smith"), ("wrighter", "writer word documents"), ("calan", "calendar"), ("beatels", "the beatles abbey road"), ("encyclopeda", "encyclopedia")];
    let missed = [("cat", "car"), ("dog", "dig"), ("music", "photos"), ("calendar", "clock"), ("xyzw", "writer"), ("calender", "a blender like editor")];
    for (t, h) in found {
        let got = ask(&code, &mut kept, "near_word", vec![txt(t), txt(h)]);
        same(&mut wrong, &format!("{:?} found in {:?}", t, h), String::from("found"), if got == "nothing" { got } else { String::from("found") });
    }
    for (t, h) in missed {
        same(&mut wrong, &format!("{:?} not found in {:?}", t, h), String::from("nothing"), ask(&code, &mut kept, "near_word", vec![txt(t), txt(h)]));
    }
    // ("jonh smiht" finds John Smith, "jonh brown" doesn't; "fotos" finds Photos, "foto album"
    // a photo album.)
    for (h, w) in [("john smith", vec!["jonh", "smiht"]), ("john smith", vec!["jonh", "brown"]), ("photos", vec!["fotos"]), ("summer photo album", vec!["foto", "album"])] {
        let w: Vec<String> = w.into_iter().map(String::from).collect();
        same(&mut wrong, &format!("{:?} in {:?}", w, h), opt(rf::near_all(h, &w)), ask(&code, &mut kept, "near_all", vec![txt(h), texts(&w)]));
    }
    // Distances between words made at random, within limits of all sizes.
    let mut asked = 0;
    for _ in 0..3000 {
        let a = word(&mut d, 10);
        let b = if d.below(2) == 0 { slipped(&a, &mut d) } else { word(&mut d, 10) };
        let most = d.below(5) as usize;
        let want = opt(rf::distance(&a, &b, most));
        same(&mut wrong, &format!("distance {:?} {:?} within {}", a, b, most), want, ask(&code, &mut kept, "distance_of", vec![txt(&a), txt(&b), whole(most as i64)]));
        asked += 1;
    }
    // Typed words against names: slips of the names' words and their starts, and others.
    for _ in 0..3000 {
        let h = hay(&mut d);
        let ws = bravotest_words(&h);
        let t = match (d.below(3), ws.is_empty()) {
            (0, false) => {
                let w = d.pick(&ws).clone();
                let cut: String = w.chars().take(1 + d.below(w.chars().count() as u64) as usize).collect();
                slipped(&cut, &mut d)
            }
            (1, false) => slipped(d.pick(&ws), &mut d),
            _ => word(&mut d, 12),
        };
        same(&mut wrong, &format!("{:?} near {:?}", t, h), opt(rf::near_word(&t, &h)), ask(&code, &mut kept, "near_word", vec![txt(&t), txt(&h)]));
        let mut typed = vec![t.clone()];
        for _ in 0..d.below(3) {
            typed.push(if ws.is_empty() || d.below(3) == 0 { word(&mut d, 8) } else { slipped(d.pick(&ws), &mut d) });
        }
        if d.below(8) == 0 {
            typed.clear();
        }
        same(&mut wrong, &format!("{:?} all near {:?}", typed, h), opt(rf::near_all(&h, &typed)), ask(&code, &mut kept, "near_all", vec![txt(&h), texts(&typed)]));
        asked += 2;
    }
    // Many at once, and how long 5,000 names take (as `mathtest` timed the Rust).
    let mut r = 5u64;
    let mut next = || {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        r
    };
    let names: Vec<String> = (0..5000).map(|_| (0..3).map(|_| (0..4 + next() % 6).map(|_| (b'a' + (next() % 26) as u8) as char).collect::<String>()).collect::<Vec<_>>().join(" ")).collect();
    let typed = vec![String::from("holidyas")];
    let t = std::time::Instant::now();
    let want: Vec<String> = names.iter().map(|n| rf::near_all(n, &typed).map_or(String::from("-1"), |v| v.to_string())).collect();
    let rust_ms = t.elapsed().as_secs_f64() * 1000.0;
    let t = std::time::Instant::now();
    let got = ask(&code, &mut kept, "near_alls", vec![texts(&names), texts(&typed)]);
    let bravo_ms = t.elapsed().as_secs_f64() * 1000.0;
    same(&mut wrong, "5,000 names for \"holidyas\"", lst(want), got);
    score.check(
        &format!("parts: the fuzzy matching in Bravo finds what was meant as Rust did ({} asked, the checks mathtest made of the Rust among them; 5,000 names looked through in {:.1} ms, Rust {:.1})", asked, bravo_ms, rust_ms),
        wrong.is_empty(),
        || wrong.join("\n"),
    );
}

/// The words of a text as `words_in` gives them.
fn bravotest_words(t: &str) -> Vec<String> {
    t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

fn search(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "search") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0x5ea2_c400);
    let mut wrong = Vec::new();
    let spaces = [" ", "\t", "\u{a0}", "\u{2003}", "\n", "  "];
    let mut asked = 0;
    let mut all_hays = Vec::new();
    let mut all_words = Vec::new();
    for k in 0..3000 {
        // What's typed: words, capitals and spaces of any kind.
        let mut typed = String::new();
        for _ in 0..d.below(4) {
            typed.push_str(d.pick(&spaces));
            let w = word(&mut d, 7);
            typed.push_str(&if d.below(3) == 0 { w.to_uppercase() } else { w });
        }
        if d.below(10) == 0 {
            typed.push_str("İSTANBUL Éé");
        }
        let want_words = rs::words(&typed);
        same(&mut wrong, &format!("words of {:?}", typed), lst(want_words.iter().map(|w| q(w)).collect()), ask(&code, &mut kept, "words", vec![txt(&typed)]));
        // A name, made to match now and then.
        let mut h = hay(&mut d).to_lowercase();
        if d.below(3) == 0 && !want_words.is_empty() {
            let at = d.below(3);
            let w = slipped(&want_words[0], &mut d);
            h = match at {
                0 => format!("{} {}", want_words[0], h),
                1 => format!("{} {}", h, if d.below(2) == 0 { want_words[0].clone() } else { w }),
                _ => format!("{}{}", h, want_words[0]),
            };
        }
        same(&mut wrong, &format!("rank {:?} for {:?}", h, want_words), opt(rs::rank(&h, &want_words)), ask(&code, &mut kept, "rank", vec![txt(&h), texts(&want_words)]));
        same(&mut wrong, &format!("rank_near {:?} for {:?}", h, want_words), opt(rs::rank_near(&h, &want_words)), ask(&code, &mut kept, "rank_near", vec![txt(&h), texts(&want_words)]));
        asked += 3;
        if k % 30 == 0 {
            all_words = want_words.clone();
        }
        all_hays.push(h);
    }
    // A list at a time, as the search asks.
    for near in [false, true] {
        let want: Vec<String> = all_hays.iter().map(|h| (if near { rs::rank_near(h, &all_words) } else { rs::rank(h, &all_words) }).map_or(String::from("-1"), |v| v.to_string())).collect();
        same(&mut wrong, &format!("ranks of them all ({})", near), lst(want), ask(&code, &mut kept, "ranks", vec![texts(&all_hays), texts(&all_words), truth_v(near)]));
    }
    score.check(&format!("parts: the search's ranking in Bravo is Rust's: the words typed, as typed and near them but for a slip ({} asked)", asked), wrong.is_empty(), || wrong.join("\n"));
}

fn note_val(code: &bravo::code::Code, n: &rn::Note) -> Value {
    let (y, mo, dd, h, mi) = n.changed;
    record(code, "Note", vec![txt(&n.text), whole(n.color as i64), whole(y as i64), whole(mo as i64), whole(dd as i64), whole(h as i64), whole(mi as i64), truth_v(n.pinned)])
}

fn note_text(n: &rn::Note) -> String {
    let (y, mo, dd, h, mi) = n.changed;
    rec(vec![q(&n.text), n.color.to_string(), y.to_string(), mo.to_string(), dd.to_string(), h.to_string(), mi.to_string(), n.pinned.to_string()])
}

fn notes(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "notes") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0x4073_5000);
    let mut wrong = Vec::new();
    let lines = ["Milk", "", "  ", "~~~ not a note line", "\\~~~ x", "- [ ] eggs", "- [x] bread", "Call Ann at 5", "a\rb", "Ünïcödé 李", "~~~ note", "\t", "Shopping list"];
    let mut made = Vec::new();
    for _ in 0..120 {
        let mut list = Vec::new();
        for _ in 0..d.below(5) {
            let text: Vec<&str> = (0..d.below(6)).map(|_| *d.pick(&lines)).collect();
            let y = if d.below(6) == 0 { d.below(65536) as u16 } else { 1990 + d.below(60) as u16 };
            list.push(rn::Note {
                text: text.join(if d.below(4) == 0 { "\r\n" } else { "\n" }),
                color: if d.below(5) == 0 { d.below(256) as u8 } else { d.below(6) as u8 },
                changed: (y, d.below(13) as u8, d.below(32) as u8, d.below(24) as u8, d.below(60) as u8),
                pinned: d.below(4) == 0,
            });
        }
        made.push(rn::to_text(&list));
    }
    made.extend(
        [
            "~~~ note 2 2026-11-21 14:30 pin\nShopping\n\nMilk\n\n\n",
            "~~~ note\nNo date\n~~~ note 9 x-y 25:99\nOdd\n~~~ notebook 3\nNot quite\n",
            "Before any note\n~~~ note 1 +2026-+3-+4 +5:+6 pin extra\n\\~~~ kept\n\\x\n",
            "~~~ note 300 70000-300-1 1:2:3\n\r\n  \r\nText\r\n",
            "~~~ note 1 2026-01-01 00:00\n~~~ note 1 2026-01-01 00:00\n~~~ note 1 2026-01-01 00:00 pin\n",
            "",
            "\n\n\n",
        ]
        .map(String::from),
    );
    let mut files = made.clone();
    for t in &made {
        for _ in 0..4 {
            files.push(damaged(t, &mut d));
        }
    }
    let mut searched = 0;
    for f in &files {
        let want = rn::parse(f);
        let got = part_call(&code, "read_notes", vec![txt(f)], &mut kept);
        same(&mut wrong, &format!("read {:?}", f), lst(want.iter().map(note_text).collect()), got.as_ref().map_or_else(|e| e.clone(), sv));
        let back = got.as_ref().ok().map_or(String::from("?"), |g| ask(&code, &mut kept, "notes_text", vec![g.clone()]));
        same(&mut wrong, &format!("written again {:?}", f), q(&rn::to_text(&want)), back);
        let vals = list(want.iter().map(|n| note_val(&code, n)).collect());
        for n in &want {
            same(&mut wrong, &format!("title of {:?}", n.text), q(n.title()), ask(&code, &mut kept, "title", vec![note_val(&code, n)]));
        }
        // The order: pinned first, then the newest, notes alike as they were.
        let mut order: Vec<usize> = (0..want.len()).collect();
        order.sort_by(|&a, &b| want[b].pinned.cmp(&want[a].pinned).then(want[b].changed.cmp(&want[a].changed)));
        let mut sorted = want.clone();
        rn::sort(&mut sorted);
        let by_order: Vec<String> = order.iter().map(|&k| note_text(&want[k])).collect();
        same(&mut wrong, "the reference's two sorts", lst(sorted.iter().map(note_text).collect()), lst(by_order));
        same(&mut wrong, &format!("order of {:?}", f), lst(order.iter().map(|k| k.to_string()).collect()), ask(&code, &mut kept, "in_order", vec![vals.clone()]));
        // The search box: words of the notes, with slips, capitals, or nothing.
        let words: Vec<String> = want.iter().flat_map(|n| n.text.split_whitespace().map(String::from).collect::<Vec<_>>()).collect();
        for _ in 0..4 {
            let search = match (d.below(5), words.is_empty()) {
                (0, _) => String::from("  "),
                (1, false) => d.pick(&words).to_uppercase(),
                (2, false) => format!("{} {}", slipped(d.pick(&words), &mut d), d.pick(&words)),
                (3, false) => slipped(&d.pick(&words).to_lowercase(), &mut d),
                _ => word(&mut d, 6),
            };
            same(&mut wrong, &format!("search {:?} in {:?}", search, f), lst(rn::shown(&want, &search).iter().map(|k| k.to_string()).collect()), ask(&code, &mut kept, "shown", vec![vals.clone(), txt(&search)]));
            searched += 1;
        }
    }
    score.check(&format!("parts: Notes in Bravo reads and writes the notes file, puts the notes in order and finds them as Rust did ({} files, made and damaged; {} searches)", files.len(), searched), wrong.is_empty(), || wrong.join("\n"));
}

fn event_val(code: &bravo::code::Code, e: &rc::Event) -> Value {
    let (h, m) = e.time.unwrap_or((0, 0));
    let often = [rc::Repeat::Never, rc::Repeat::Weekly, rc::Repeat::Monthly, rc::Repeat::Yearly].iter().position(|r| *r == e.repeat).unwrap_or(0);
    let remind = rc::Remind::ALL.iter().position(|r| *r == e.remind).unwrap_or(0);
    record(code, "Event", vec![whole(e.date.0 as i64), whole(e.date.1 as i64), whole(e.date.2 as i64), truth_v(e.time.is_some()), whole(h as i64), whole(m as i64), whole(often as i64), whole(e.color as i64), txt(&e.title), whole(remind as i64)])
}

fn event_text(e: &rc::Event) -> String {
    let (h, m) = e.time.unwrap_or((0, 0));
    let often = [rc::Repeat::Never, rc::Repeat::Weekly, rc::Repeat::Monthly, rc::Repeat::Yearly].iter().position(|r| *r == e.repeat).unwrap_or(0);
    let remind = rc::Remind::ALL.iter().position(|r| *r == e.remind).unwrap_or(0);
    rec(vec![e.date.0.to_string(), e.date.1.to_string(), e.date.2.to_string(), e.time.is_some().to_string(), h.to_string(), m.to_string(), often.to_string(), e.color.to_string(), q(&e.title), remind.to_string()])
}

fn calendar(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "calendar") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0xca1e_4da2);
    let mut wrong = Vec::new();
    let titles = ["Tom's birthday", "Dentist", "Bins out", "Pay | rent", "Line\nbreak", "", "Ünï 李", "  spaced  "];
    let mut made = Vec::new();
    for _ in 0..100 {
        let mut list = Vec::new();
        for _ in 0..d.below(8) {
            list.push(rc::Event {
                date: (if d.below(8) == 0 { d.below(65536) as u16 } else { 2020 + d.below(10) as u16 }, 1 + d.below(12) as u8, 1 + d.below(31) as u8),
                time: if d.below(2) == 0 { Some((d.below(24) as u8, d.below(60) as u8)) } else { None },
                repeat: *d.pick(&[rc::Repeat::Never, rc::Repeat::Weekly, rc::Repeat::Monthly, rc::Repeat::Yearly]),
                color: d.below(6) as u8,
                title: String::from(*d.pick(&titles)),
                remind: *d.pick(&rc::Remind::ALL),
            });
        }
        made.push(rc::to_text(&list));
    }
    made.extend(
        [
            "2026-11-21|14:30|yearly|1|Tom's birthday\n2026-02-29|-|yearly|2;4|Leap day\n2026-01-31|09:00|monthly|0;2|Rent\n",
            "+2026-+1-+5|+1:+2|weekly|+3;+4|plus\n2026-1-1|-|once|1|\n70000-1-1|-|once|1|big year\n2026-13-1|-|once|1|no\n",
            "x-2026-1-1|9:5|monthly|2;18446744073709551615|max\n2026-1-1|9:5|monthly|2;18446744073709551616|over\n2026-1-1|9:5|monthly|2;|empty\n",
            "2026-1-1|25:61|yearly|7;9|odd\n2026-1-1|256:1|once|1|hour too big\n2026-1-1|1:2:3|once|1|two colons\n2026-1-1|:|once|1|\n",
            "a|b|c|d\n2026-1-1|-|once|1\n0-2-29|-|weekly|1|year nought\n0-1-1|-|yearly|1;1|\r\n2026-1-1|-|once|1|carriage\r\n",
            "2026-06-15|-|sometimes|1;3|unknown repeat\n2026-06-15|-|once|;|semi\n2026-06-15|10:00|once|5;0|no reminder\n",
            "",
        ]
        .map(String::from),
    );
    let mut files = made.clone();
    for t in &made {
        for _ in 0..4 {
            files.push(damaged(t, &mut d));
        }
    }
    let mut sets: Vec<Vec<rc::Event>> = Vec::new();
    for f in &files {
        let want = rc::parse(f);
        let got = part_call(&code, "read_events", vec![txt(f)], &mut kept);
        same(&mut wrong, &format!("read {:?}", f), lst(want.iter().map(event_text).collect()), got.as_ref().map_or_else(|e| e.clone(), sv));
        let back = got.as_ref().ok().map_or(String::from("?"), |g| ask(&code, &mut kept, "events_text", vec![g.clone()]));
        same(&mut wrong, &format!("written again {:?}", f), q(&rc::to_text(&want)), back);
        if !want.is_empty() && want.len() <= 12 && sets.len() < 40 && want.iter().all(|e| e.date.0 >= 1900 && e.date.0 <= 2100) {
            sets.push(want);
        }
    }
    // The days: day numbers and weekdays, of years from nought on.
    let mut days = 0;
    for _ in 0..3000 {
        let (y, m, dd) = (if d.below(10) == 0 { d.below(3) as u16 } else { d.below(65536) as u16 }, 1 + d.below(12) as u8, 1 + d.below(31) as u8);
        same(&mut wrong, &format!("day number of {}-{}-{}", y, m, dd), rc::day_number(y, m, dd).to_string(), ask(&code, &mut kept, "day_number", vec![whole(y as i64), whole(m as i64), whole(dd as i64)]));
        same(&mut wrong, &format!("weekday of {}-{}-{}", y, m, dd), rc::weekday(y, m, dd).to_string(), ask(&code, &mut kept, "weekday_of", vec![whole(y as i64), whole(m as i64), whole(dd as i64)]));
        let (h, mi) = (d.below(24) as u8, d.below(60) as u8);
        same(&mut wrong, "abs_minutes", rc::abs_minutes((y, m, dd), h, mi).to_string(), ask(&code, &mut kept, "abs_minutes", vec![whole(y as i64), whole(m as i64), whole(dd as i64), whole(h as i64), whole(mi as i64)]));
        days += 1;
    }
    // Each set of events on every day of five years (two of them leap years), the lines under
    // the clock on some of them, and the reminders due at moments round the events.
    let birthdays: Vec<(u8, u8, String)> = vec![(2, 29, String::from("Leap")), (6, 4, String::from("Ann")), (6, 4, String::from("Bob")), (12, 31, String::from("Eve")), (1, 1, String::from(""))];
    let bvals = list(birthdays.iter().map(|(m, dd, n)| record(&code, "BornOn", vec![whole(*m as i64), whole(*dd as i64), txt(n)])).collect());
    let mut looked = 0;
    let mut reminders = 0;
    for (s, set) in sets.iter().enumerate() {
        let vals = list(set.iter().map(|e| event_val(&code, e)).collect());
        let mut date = (2024u16, 1u8, 1u8);
        while date.0 < 2029 {
            let (y, m, dd) = date;
            let want = rc::on_day(set, y, m, dd);
            same(&mut wrong, &format!("set {} on {:?}", s, date), lst(want.iter().map(|k| k.to_string()).collect()), ask(&code, &mut kept, "on_day", vec![vals.clone(), whole(y as i64), whole(m as i64), whole(dd as i64)]));
            if s == 0 {
                same(&mut wrong, &format!("birthdays on {:?}", date), lst(rc::birthdays_on(&birthdays, y, m, dd).iter().map(|n| q(n)).collect()), ask(&code, &mut kept, "birthdays_on", vec![bvals.clone(), whole(y as i64), whole(m as i64), whole(dd as i64)]));
            }
            if !want.is_empty() && d.below(4) == 0 {
                let clock24 = d.below(2) == 0;
                same(&mut wrong, &format!("lines for set {} on {:?}", s, date), lst(rc::today_lines(set, y, m, dd, clock24).iter().map(|l| q(l)).collect()), ask(&code, &mut kept, "day_lines", vec![vals.clone(), whole(y as i64), whole(m as i64), whole(dd as i64), truth_v(clock24)]));
            }
            looked += 1;
            date = if dd < rc::days_in_month(y, m) { (y, m, dd + 1) } else if m < 12 { (y, m + 1, 1) } else { (y + 1, 1, 1) };
        }
        for _ in 0..60 {
            let e = d.pick(set);
            let y = 2024 + d.below(5) as u16;
            let (m, dd) = if d.below(2) == 0 { (e.date.1, e.date.2.min(rc::days_in_month(y, e.date.1))) } else { (1 + d.below(12) as u8, 1 + d.below(28) as u8) };
            let (eh, em) = e.time.unwrap_or((9, 0));
            let back = [0u32, 1, 15, 59, 60, 61, 1440, 1441][d.below(8) as usize];
            let at = (eh as u32 * 60 + em as u32 + 2880 - back) % 1440;
            let (h, mi) = ((at / 60) as u8, (at % 60) as u8);
            let first = rc::due(set, (y, m, dd), h, mi, &[]);
            let shown: Vec<String> = first.iter().filter(|_| d.below(2) == 0).map(|x| x.key.clone()).collect();
            let want = rc::due(set, (y, m, dd), h, mi, &shown);
            let want_text: Vec<String> = want.iter().map(|x| rec(vec![q(&x.key), q(&x.title), x.date.0.to_string(), x.date.1.to_string(), x.date.2.to_string(), x.time.is_some().to_string()])).collect();
            let got = part_call(&code, "due", vec![vals.clone(), whole(y as i64), whole(m as i64), whole(dd as i64), whole(h as i64), whole(mi as i64), texts(&shown)], &mut kept);
            let got_text = got.as_ref().map_or_else(|e| e.clone(), |v| lst(items(v).iter().map(|x| {
                let f = items(x);
                rec(f.iter().take(6).map(sv).collect())
            }).collect()));
            same(&mut wrong, &format!("due for set {} at {}-{}-{} {}:{}", s, y, m, dd, h, mi), lst(want_text), got_text);
            reminders += 1;
        }
    }
    score.check(
        &format!("parts: the Calendar in Bravo reads and writes Calendar.txt and says what's on each day, under the clock and due as Rust did ({} files, made and damaged; {} dates; {} sets of events on {} days; {} moments for reminders)", files.len(), days, sets.len(), looked, reminders),
        wrong.is_empty(),
        || wrong.join("\n"),
    );
}

/// A Generic Register descriptor made at random (sometimes not one at all).
fn register_made(d: &mut Dice) -> Vec<u8> {
    let mut b = vec![0x82u8, 0x0c, 0x00];
    b.push(*d.pick(&[0x7Fu8, 0x7F, 0x01, 0x00, 0x7F]));
    b.push(*d.pick(&[1u8, 2, 8, 1]));
    b.push(*d.pick(&[2u8, 1, 0, 2]));
    b.push(*d.pick(&[3u8, 0]));
    let addr: u64 = match d.below(4) {
        0 => d.below(0x100),
        1 => 0x400 + d.below(0x100),
        2 => d.next(),
        _ => 0x60 + d.below(16) * 16,
    };
    b.extend_from_slice(&addr.to_le_bytes());
    b.extend_from_slice(&[0x79, 0x00]);
    match d.below(10) {
        0 => b[0] = 0x86,
        1 => b.truncate(d.below(15) as usize),
        _ => {}
    }
    b
}

fn number_made(d: &mut Dice) -> V {
    match d.below(12) {
        0 => V::Buffer(vec![1, 2]),
        1 => V::String(b"x".to_vec()),
        2 => V::Integer(d.next()),
        _ => V::Integer(d.below(5000)),
    }
}

fn pss_made(d: &mut Dice) -> V {
    if d.below(15) == 0 {
        return V::Integer(1);
    }
    let mut out = Vec::new();
    let mut mhz = 3600 - d.below(8) * 100;
    for _ in 0..d.below(10) {
        if d.below(12) == 0 {
            out.push(number_made(d));
            continue;
        }
        let mut p = vec![V::Integer(mhz), V::Integer(35000 - d.below(30000)), V::Integer(10), V::Integer(10), V::Integer(0x2200 + mhz / 100 * 256), V::Integer(0x2200 + mhz / 100 * 256)];
        if d.below(8) == 0 {
            let k = d.below(6) as usize;
            p[k] = number_made(d);
        }
        if d.below(10) == 0 {
            p.truncate(d.below(6) as usize);
        }
        out.push(V::Package(p));
        mhz = mhz.saturating_sub(100 + d.below(300));
    }
    V::Package(out)
}

fn cst_made(d: &mut Dice) -> V {
    if d.below(15) == 0 {
        return V::Buffer(vec![]);
    }
    let n = d.below(5);
    let mut out = vec![V::Integer(n)];
    for k in 0..n {
        if d.below(12) == 0 {
            out.push(number_made(d));
            continue;
        }
        let mut p = vec![V::Buffer(register_made(d)), V::Integer(1 + k.min(2)), V::Integer([1, 59, 80, 104][k as usize % 4]), V::Integer([1000, 500, 250, 0][k as usize % 4])];
        if d.below(8) == 0 {
            let at = d.below(4) as usize;
            p[at] = number_made(d);
        }
        if d.below(10) == 0 {
            p.truncate(d.below(4) as usize);
        }
        out.push(V::Package(p));
    }
    V::Package(out)
}

/// What the kernel hands the part of a package's elements.
fn entries(code: &bravo::code::Code, o: &V) -> Value {
    match o {
        V::Package(p) => list(p.iter().map(|e| entry(code, e)).collect()),
        _ => list(Vec::new()),
    }
}

fn entry(code: &bravo::code::Code, e: &V) -> Value {
    let items = match e {
        V::Package(p) => p
            .iter()
            .map(|i| {
                let number = match i {
                    V::Integer(v) => whole(*v as i64),
                    _ => Value::Nothing,
                };
                let buffer = match i {
                    V::Buffer(b) => list(b.iter().map(|&x| whole(x as i64)).collect()),
                    _ => Value::Nothing,
                };
                record(code, "Item", vec![number, buffer])
            })
            .collect(),
        _ => Vec::new(),
    };
    record(code, "Entry", vec![truth_v(matches!(e, V::Package(_))), list(items)])
}

fn pstate_text(s: &rp::PState) -> String {
    rec(vec![s.mhz.to_string(), s.mw.to_string(), s.latency_us.to_string(), (s.control as i64).to_string()])
}

fn cstate_text(c: &rp::CState) -> String {
    let (how, hint) = match c.how {
        rp::Entry::Mwait(h) => (1, h as u64),
        rp::Entry::Halt => (2, 0),
        rp::Entry::Port(a) => (3, a as u64),
        rp::Entry::Other => (0, 0),
    };
    rec(vec![c.class.to_string(), c.latency_us.to_string(), c.mw.to_string(), how.to_string(), hint.to_string()])
}

fn processor(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "processor") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0x9c0c_e550);
    let mut wrong = Vec::new();
    // What the system tells the processor it handles, from what the processor says.
    for k in 0..4000u32 {
        let (ecx, edx, eax) = if k < 16 { (if k & 1 != 0 { 1 << 7 } else { 0 } | if k & 2 != 0 { 1 << 3 } else { 0 }, if k & 4 != 0 { 1 << 22 } else { 0 }, if k & 8 != 0 { 1 << 7 } else { 0 }) } else { (d.next() as u32, d.next() as u32, d.next() as u32) };
        same(&mut wrong, &format!("capabilities {:x} {:x} {:x}", ecx, edx, eax), rp::capabilities(ecx, edx, eax).to_string(), ask(&code, &mut kept, "capabilities", vec![whole(ecx as i64), whole(edx as i64), whole(eax as i64)]));
    }
    // The tables made at random as firmware lays them out, and broken.
    let told = ["_OSC", "_PDC", "nothing to tell"];
    for _ in 0..3000 {
        let (pss, cst) = (pss_made(&mut d), cst_made(&mut d));
        let pct = match d.below(6) {
            0 => V::Integer(0),
            1 => V::Package(vec![]),
            2 => V::Package(vec![V::Integer(5), V::Buffer(register_made(&mut d))]),
            _ => V::Package(vec![V::Buffer(register_made(&mut d)), V::Buffer(register_made(&mut d))]),
        };
        let speeds = rp::speeds(&pss);
        let got_speeds = part_call(&code, "speeds", vec![entries(&code, &pss)], &mut kept);
        same(&mut wrong, &format!("speeds of {:?}", pss), lst(speeds.iter().map(pstate_text).collect()), got_speeds.as_ref().map_or_else(|e| e.clone(), sv));
        let own = rp::own_register(&pct);
        let got_own = part_call(&code, "own_register", vec![entry(&code, &pct)], &mut kept);
        same(&mut wrong, &format!("own register of {:?}", pct), own.to_string(), got_own.as_ref().map_or_else(|e| e.clone(), sv));
        let idle = rp::idle(&cst);
        let got_idle = part_call(&code, "idle", vec![entries(&code, &cst)], &mut kept);
        same(&mut wrong, &format!("idle states of {:?}", cst), lst(idle.iter().map(cstate_text).collect()), got_idle.as_ref().map_or_else(|e| e.clone(), sv));
        let (Ok(gs), Ok(go), Ok(gi)) = (got_speeds, got_own, got_idle) else { continue };
        let allowed = match d.below(5) {
            0 => None,
            1 => Some(d.next() as u32),
            _ => Some(d.below(speeds.len() as u64 + 2) as u32),
        };
        let p = rp::Processors { objects: d.below(17) as usize, told: String::from(*d.pick(&told)), tables_loaded: d.below(4) as u32, speeds, own_register: own, allowed, idle };
        let pv = record(&code, "Processors", vec![whole(p.objects as i64), txt(&p.told), whole(p.tables_loaded as i64), gs, go, allowed.map_or(Value::Nothing, |a| whole(a as i64)), gi]);
        same(&mut wrong, "deepest MWAIT", opt(rp::deepest_mwait(&p)), ask(&code, &mut kept, "deepest_mwait", vec![pv.clone()]));
        let cap = match rp::applied(&p) {
            None => rec(vec![String::from("false"), String::from("nothing")]),
            Some(c) => rec(vec![String::from("true"), opt(c.map(|v| v as i64))]),
        };
        same(&mut wrong, "the cap", cap, ask(&code, &mut kept, "cap", vec![pv.clone()]));
        let (speeds_now, idle_now) = rp::published(&p);
        let now = match speeds_now {
            Some((lo, hi, n, a)) => rec(vec![String::from("true"), lo.to_string(), hi.to_string(), n.to_string(), a.to_string(), q(&idle_now)]),
            None => rec(vec![String::from("false"), String::from("0"), String::from("0"), String::from("0"), String::from("0"), q(&idle_now)]),
        };
        same(&mut wrong, "what Settings shows", now, ask(&code, &mut kept, "now", vec![pv.clone()]));
        same(&mut wrong, "the log's line", q(&rp::describe(&p)), ask(&code, &mut kept, "describe", vec![pv]));
    }
    score.check("parts: the processor's packages in Bravo mean what they meant to Rust: speeds, how they're asked for, idle states, what the system handles, the log's line (3,000 sets of tables made and broken at random)", wrong.is_empty(), || wrong.join("\n"));
}

fn zone_val(code: &bravo::code::Code, z: &rt::Zone) -> Value {
    let o = |v: Option<u32>| v.map_or(Value::Nothing, |x| whole(x as i64));
    let active = list(z.active.iter().map(|(at, f)| record(code, "Active", vec![whole(*at as i64), whole(f.len() as i64)])).collect());
    record(code, "Zone", vec![txt(&z.path), o(z.critical), o(z.hot), o(z.passive), active])
}

fn kept_val(code: &bravo::code::Code, k: &rt::Kept) -> Value {
    let fans = list(k.fans_on.iter().map(|z| list(z.iter().map(|&b| truth_v(b)).collect())).collect());
    record(code, "Cooling", vec![fans, whole(k.over_critical as i64), truth_v(k.was_hot), whole(k.passive as i64)])
}

fn kept_text(k: &rt::Kept) -> String {
    let fans = lst(k.fans_on.iter().map(|z| lst(z.iter().map(|b| b.to_string()).collect())).collect());
    rec(vec![fans, k.over_critical.to_string(), k.was_hot.to_string(), k.passive.to_string()])
}

fn thermal(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "thermal") else { return };
    let mut bk = Kept::default();
    let mut d = Dice(0x7e44_a100);
    let mut wrong = Vec::new();
    for v in (1900u64..4600).chain([0, 1, u64::MAX, 1 << 63, 2731, 2732, 2733]) {
        same(&mut wrong, &format!("sane {}", v), opt(rt::sane(v)), ask(&code, &mut bk, "sane", vec![whole(v as i64)]));
        if let Some(s) = rt::sane(v) {
            same(&mut wrong, &format!("celsius {}", v), q(&rt::celsius_text(s)), ask(&code, &mut bk, "celsius_text", vec![whole(s as i64)]));
        }
    }
    let mut looks = 0;
    for run in 0..300 {
        let zones: Vec<rt::Zone> = (0..d.below(4))
            .map(|k| {
                let mut z = rt::Zone { path: format!("\\_TZ.TZ{:02}", k), ..rt::Zone::default() };
                let lim = |d: &mut Dice| if d.below(3) == 0 { None } else { Some(3200 + d.below(600) as u32) };
                z.critical = lim(&mut d);
                z.hot = lim(&mut d);
                z.passive = lim(&mut d);
                let mut at = 3700;
                for _ in 0..d.below(4) {
                    at -= d.below(200) as u32;
                    z.active.push((at, (0..d.below(3)).map(|f| format!("FAN{}", f)).collect()));
                }
                z
            })
            .collect();
        let fans = d.below(3) as usize;
        let zv = list(zones.iter().map(|z| zone_val(&code, z)).collect());
        same(&mut wrong, &format!("describe {:?}", zones), q(&rt::describe(&zones, fans)), ask(&code, &mut bk, "describe", vec![zv.clone(), whole(fans as i64)]));
        // Sixty looks, the temperatures walking about the limits.
        let mut m = rt::Kept { fans_on: zones.iter().map(|z| vec![false; z.active.len()]).collect(), ..rt::Kept::default() };
        let mut temps: Vec<u32> = zones.iter().map(|_| 3000 + d.below(400) as u32).collect();
        let mut too_hot = 0u32;
        for _ in 0..60 {
            for t in temps.iter_mut() {
                *t = (*t as i64 + d.below(161) as i64 - 80).clamp(2000, 4499) as u32;
            }
            let read: Vec<Option<u32>> = temps.iter().map(|&t| if d.below(10) == 0 { None } else { Some(t) }).collect();
            let before = kept_val(&code, &m);
            let did = rt::look(&zones, &read, &mut m, too_hot);
            let want = rec(vec![
                lst(did.switched.iter().map(|(z, l, on)| rec(vec![z.to_string(), l.to_string(), on.to_string()])).collect()),
                kept_text(&m),
                did.too_hot.unwrap_or(0).to_string(),
                did.cap.is_some().to_string(),
                lst(did.lines.iter().map(|l| q(l)).collect()),
            ]);
            let tv = list(read.iter().map(|t| t.map_or(Value::Nothing, |v| whole(v as i64))).collect());
            same(&mut wrong, &format!("look {} of run {}", looks, run), want, ask(&code, &mut bk, "look", vec![zv.clone(), tv, before, whole(too_hot as i64)]));
            // (The desktop takes what's too hot now and then.)
            if let Some(h) = did.too_hot {
                too_hot = h;
            }
            if d.below(4) == 0 {
                too_hot = 0;
            }
            looks += 1;
        }
    }
    score.check(&format!("parts: the thermal zones in Bravo are read and looked after as Rust did: temperatures that make sense, the log's lines, fans, sleep and turning off, the processor held down ({} looks over 300 made sets of zones)", looks), wrong.is_empty(), || wrong.join("\n"));
}

fn brightness(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "brightness") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0xb21_6470);
    let mut wrong = Vec::new();
    let mut asked = 0;
    for _ in 0..2000 {
        let bcl: Vec<Option<u64>> = (0..d.below(20))
            .map(|_| match d.below(10) {
                0 => None,
                1 => Some(d.next()),
                2 => Some(100 + d.below(30)),
                _ => Some(d.below(101)),
            })
            .collect();
        let want = rbr::levels(&bcl);
        let bv = list(bcl.iter().map(|v| v.map_or(Value::Nothing, |x| whole(x as i64))).collect());
        same(&mut wrong, &format!("levels of {:?}", bcl), lst(want.iter().map(|v| v.to_string()).collect()), ask(&code, &mut kept, "levels", vec![bv]));
        let lv = list(want.iter().map(|&v| whole(v as i64)).collect());
        for _ in 0..4 {
            let p = d.below(256) as u8;
            same(&mut wrong, &format!("nearest {} of {:?}", p, want), opt(rbr::nearest(&want, p)), ask(&code, &mut kept, "nearest", vec![lv.clone(), whole(p as i64)]));
        }
        asked += 5;
    }
    score.check(&format!("parts: the screen's brightness levels in Bravo are Rust's, and the nearest to what's asked for ({} asked)", asked), wrong.is_empty(), || wrong.join("\n"));
}
