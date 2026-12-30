//! The Applications menu (30 December 2026): laid out and drawn by the kernel's part
//! `src/parts/menuui.bravo` and by the Rust that did it before (`reference/menuui.rs`), for
//! the same made-up menus, and compared: the menu's box, how many tiles across and how tall
//! a row, where each tile is, the box to type in, the things found that there's room for,
//! whether there's the line at the bottom, and every stroke of the drawing. The words'
//! widths are made up, the same for both (`dockcheck::wide`).

use crate::host_parts::{Val, Value};
use crate::menufacts as mf;
use crate::reference::dockui::Rect;
use crate::reference::menuui::{Desktop, Hit, Rec};
use crate::six::Dice;
use crate::Score;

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
            "written_wide" => Ok(Value::Number(crate::dockcheck::wide(args.first().map_or("", Value::text), self.big, self.bold) as f64)),
            _ => Err(format!("the menu's part asked for `{}`", function)),
        }
    }
}

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::host_parts::ask_hosted("menuui", function, args, &mut Measures { big: false, bold: false })
}

fn as_rect(r: Rect) -> mf::Rect {
    mf::Rect { x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64 }
}

fn facts_of(d: &Desktop) -> mf::Facts {
    mf::Facts {
        screen: as_rect(d.screen),
        bar_top: d.dock_y as i64,
        title: d.folder.clone().unwrap_or_else(|| String::from("Applications")),
        finding: d.folder.is_none(),
        typed: d.menu_find.clone(),
        names: d.entries.iter().map(|e| e.0.clone()).collect(),
        abouts: d.entries.iter().map(|e| e.1.clone()).collect(),
        places: d.count as i64,
        chosen: d.sel as i64 + 1,
        found: d.find_hits.iter().map(|h| h.title.clone()).collect(),
        details: d.find_hits.iter().map(|h| h.detail.clone()).collect(),
        openers: d.find_hits.iter().map(|h| h.app.clone()).collect(),
        accent: d.accent as i64,
        accent_pale: d.accent_pale as i64,
    }
}

/// How many menus, how many of them on screens too short for rows of the usual height,
/// tiles, things found, and strokes.
type Counts = (usize, usize, usize, usize, usize);

fn same(rounds: usize) -> Result<Counts, String> {
    let mut d = Dice(0x3e9a_41c7);
    let (mut short, mut tiles, mut things, mut strokes) = (0, 0, 0, 0);
    let names = ["Photos", "Videos", "Music", "Books", "Writer", "Spreadsheets", "Paint", "PDF", "Files", "Calendar", "Notes", "Mail", "Discover", "Voice Recorder", "Sound Editor", "Show me how", "Calculator", "Text Editor", "Experiments", "Back", "\u{c9}coute la musique", "A program of somebody's own with a very long name", "Games", "Settings"];
    let abouts = ["Look at your photos", "Write letters and anything else with words, pictures and tables in it, and print it", "Sums", "", "Everything the computer keeps, in folders: copy, move, rename, and put things on a USB drive"];
    let typed = ["", "", "pho", "  calc ", "a thing nobody has", "\u{e9}t\u{e9}", "  "];
    let found = ["Holiday 2026.jpg", "Ann Smith", "A note about the garden and what to plant where along the long wall next spring, if it ever stops raining", "Look up \"pho\""];
    let details = ["Photo  \u{b7}  Theos storage / Photos / Summer", "Person", "Note  \u{b7}  the line that has the words in it, which may be as long as a line of a note is, and longer than the menu is wide", "In Discover"];
    let openers = ["Photos", "Contacts", "Notes", "Discover"];
    for round in 0..rounds {
        let screen = Rect::new(
            *d.pick(&[0i32, 0, 1920, -1280]),
            *d.pick(&[0i32, 0, 1080, -200]),
            match d.below(4) {
                0 => 500 + d.below(400) as i32,
                _ => *d.pick(&[800i32, 1024, 1280, 1366, 1600, 1920, 2560]),
            },
            match d.below(4) {
                0 => 400 + d.below(300) as i32,
                _ => *d.pick(&[600i32, 768, 800, 900, 1080, 1440]),
            },
        );
        let folder = (d.below(4) == 0).then(|| String::from(*d.pick(&["Games", "Sound", "My programs"])));
        let menu_find = if folder.is_some() { String::new() } else { String::from(*d.pick(&typed)) };
        let n = match d.below(5) {
            0 => 0,
            1 => 1 + d.below(4) as usize,
            _ => d.below(26) as usize,
        };
        let entries: Vec<(String, String)> = (0..n).map(|_| (String::from(*d.pick(&names)), String::from(*d.pick(&abouts)))).collect();
        // (While something's typed there's room for as many as all the apps.)
        let count = if menu_find.trim().is_empty() { n } else { n.max(16 + d.below(8) as usize) };
        let hits = if menu_find.trim().is_empty() { 0 } else { d.below(12) as usize };
        let find_hits: Vec<Hit> = (0..hits)
            .map(|_| {
                let k = d.below(4) as usize;
                Hit { title: String::from(found[k]), detail: String::from(details[k]), app: String::from(openers[k]) }
            })
            .collect();
        let desk = Desktop {
            screen,
            dock_y: screen.y + screen.h - 61,
            folder,
            menu_find,
            entries,
            count,
            sel: d.below((n + hits + 2) as u64) as usize,
            find_hits,
            accent: *d.pick(&[0x2f6fe0u32, 0xb0306a]),
            accent_pale: *d.pick(&[0xdbe7fbu32, 0xf6dce8]),
        };
        let f = facts_of(&desk);
        let said = || format!("round {}\n        {:?}", round, desk);
        // Where everything is.
        let (_, fy, _, shown) = desk.find_area();
        let b = desk.menu_box();
        let was = mf::Laid {
            frame: as_rect(b),
            across: desk.menu_cols() as i64,
            row: desk.menu_row() as i64,
            tiles: (0..n).map(|i| as_rect(desk.menu_item(i))).collect(),
            field: desk.find_field().map_or(mf::Rect { x: b.x as i64, y: b.y as i64, wide: 0, tall: 0 }, as_rect),
            things: (0..shown).map(|k| as_rect(desk.find_item(k))).collect(),
            things_top: fy as i64,
            foot: desk.menu_has_foot(),
        };
        let is = ask("laid", vec![f.val()]).map(|v| mf::Laid::of(&v));
        if is.as_ref() != Some(&was) {
            return Err(format!("the menu is laid out {:?} by the Rust, {:?} by Bravo\n        {}", was, is, said()));
        }
        tiles += n;
        things += shown;
        if desk.menu_row() < 110 {
            short += 1;
        }
        // Every stroke.
        let mut c = Rec::default();
        desk.draw_apps_menu(&mut c);
        let Some(got) = ask("drawn", vec![f.val()]) else { return Err(format!("the part drew nothing\n        {}", said())) };
        let is: Vec<mf::Stroke> = got.items().iter().map(mf::Stroke::of).collect();
        if c.strokes != is {
            let k = c.strokes.iter().zip(&is).position(|(a, b)| a != b).unwrap_or(c.strokes.len().min(is.len()));
            return Err(format!("stroke {} of {} (the part has {}): {:?} by the Rust, {:?} by Bravo\n        {}", k + 1, c.strokes.len(), is.len(), c.strokes.get(k), is.get(k), said()));
        }
        strokes += is.len();
    }
    Ok((rounds, short, tiles, things, strokes))
}

pub fn exact(score: &mut Score) {
    // (As the kernel runs it: with machine code. `MENU_PLAIN=1`: as instructions.)
    if std::env::var_os("MENU_PLAIN").is_none() {
        crate::host_parts::with_machine_code(|code| {
            bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
        });
    }
    let rounds = std::env::var("MENU_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(20000);
    let quiet = std::panic::take_hook();
    if std::env::var("MENU_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(|| same(rounds)).unwrap_or_else(|e| Err(format!("something stopped the program: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (menus, short, tiles, things, strokes) = *done.as_ref().unwrap_or(&(0, 0, 0, 0, 0));
    score.check(
        &format!("Applications menu: {} made-up menus, {} of them on screens too short for rows of the usual height: where {} tiles and {} things found are, and {} strokes, are the Rust's", menus, short, tiles, things, strokes),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}
