//! The PDF window's frame (29 December 2026): drawn, and its presses found, by the docs
//! program's part `apps/docs/src/pdfui.bravo` and by the Rust that did it before
//! (`reference/pdfui.rs`), in the same made-up windows, and compared: where each button is,
//! how tall the buttons' part of the window is and where the pages go, every stroke of the
//! drawing, what presses land on, and what each comes to (what the window says of itself
//! afterwards, and what it goes on to do). The words' widths are made up, the same for both.
//!
//! Where a row of buttons is wider than the window the Rust let it run out; the part goes
//! on to another line. There the part is held to the rule as the reference states it
//! (`wrapped`), and what it answers is looked at by itself too: every button inside the
//! window where there's room for the widest, none over another, in their order.
//!
//! And where the pages are (29 December 2026, evening): for made-up pages in the same kind of
//! windows, the part and the Rust that did it before (`reference/pdfpages.rs`) say how big
//! the pages are shown, where each is and each small one, which a place in the window is on,
//! and where the window is among them after it's held to what there is, brought to a page,
//! fitted, made bigger and smaller, the wheel turned, and each of the keys. The strip of
//! small pages stood still in the Rust; the part moves it (it follows the page the window's
//! at, and the wheel moves it while the pointer's over it). There the part is held to the
//! rule as the reference states it, and what it answers is looked at by itself too: the
//! strip never past its ends, and the small page of the page gone to in sight wherever the
//! strip has room for it.
//!
//! And what's added to a page (29 December 2026, late): for made-up words, lines and
//! highlights on a page, the part and the Rust that did it before (`reference/pdfadded.rs`)
//! say which of them a place is on, the box round each, what a press begins with each tool,
//! what letting go of a highlight's box makes, what each key types, whether words are kept,
//! and a signature taken from its box and put on a page.

use crate::host_parts::{Val, Value};
use crate::pdfuifacts as pf;
use crate::reference::pdfadded::{self as added, Began, Overlay};
use crate::reference::pdfpages::{Key, Keyed, Pages};
use crate::reference::pdfui::{self as old, Btn, Did, Landed, PdfEd, Rec, Rect, Tool};
use crate::six::Dice;
use crate::Score;

thread_local! {
    /// How many times as wide the made-up letters are, for the window being made.
    static WIDER: std::cell::Cell<i32> = const { std::cell::Cell::new(1) };
}

/// How wide words are (made up: each letter by what it is, thick letters a little wider), in
/// letters once, twice or three times as wide.
pub fn wide(s: &str, bold: bool) -> i32 {
    WIDER.with(|w| w.get()) * s.chars().map(|c| 3 + (c as u32 % 4) as i32 + bold as i32).sum::<i32>()
}

/// Whoever answers the part's drawing words: only how wide words are.
struct Measures {
    bold: bool,
}

impl bravotest::bravo::run::Host for Measures {
    fn show(&mut self, _line: &str) {}

    fn kit(&mut self, _kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        match function {
            "bold" => {
                self.bold = args.first().is_some_and(Value::truth);
                Ok(Value::Nothing)
            }
            "written_wide" => Ok(Value::Number(wide(args.first().map_or("", Value::text), self.bold) as f64)),
            _ => Err(format!("the PDF window's part asked for `{}`", function)),
        }
    }
}

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::host_parts::ask_hosted("pdfui", function, args, &mut Measures { bold: false })
}

/// A button's number, as the part numbers them: along the upper row, then the lower.
fn number_of(b: Btn) -> i64 {
    match b {
        Btn::Back => 1,
        Btn::Save => 2,
        Btn::SaveAs => 3,
        Btn::Print => 4,
        Btn::Undo => 5,
        Btn::ZoomOut => 6,
        Btn::ZoomIn => 7,
        Btn::Fit => 8,
        Btn::Tool(t) => 9 + t as i64,
        Btn::Color(k) => 14 + k as i64,
        Btn::TurnLeft => 19,
        Btn::TurnRight => 20,
        Btn::MoveUp => 21,
        Btn::MoveDown => 22,
        Btn::Delete => 23,
        Btn::AddPage => 24,
        Btn::AddPdf => 25,
        Btn::AddPhotos => 26,
    }
}

/// What a press landed on, as the part says it.
fn landed(l: Landed) -> i64 {
    match l {
        Landed::Pages => 0,
        Landed::Button(b) => number_of(b),
        Landed::Side => 50,
        Landed::Beside => 100,
        Landed::Write => 101,
        Landed::Clear => 102,
        Landed::Cancel => 103,
        Landed::Use => 104,
    }
}

/// What the window says of itself, as the part takes it.
fn shown_of(ed: &PdfEd) -> pf::Shown {
    pf::Shown {
        tool: 1 + ed.tool as i64,
        ink: 1 + ed.color as i64,
        fitted: ed.fit,
        changed: ed.dirty,
        percent: (ed.zoom * 100.0 + 0.5) as i32 as i64,
        page: ed.current as i64 + 1,
        pages: ed.pages as i64,
        note: ed.note.clone().unwrap_or_default(),
        signing: ed.pad,
        signed: ed.signature,
        written: ed.written,
    }
}

/// What a press came to by the Rust, as the part says it: the window afterwards, the
/// button pressed, what's left to do, the number that goes with it, the words.
fn outcome_of(after: &PdfEd, button: Option<Btn>, did: &Did) -> pf::Outcome {
    let (ask, value, says) = match did {
        Did::Redraw => (0, 0, String::new()),
        Did::Pages => (1, 0, String::new()),
        Did::Side => (2, 0, String::new()),
        Did::Close => (3, 0, String::new()),
        Did::Save => (4, 0, String::new()),
        Did::SaveAs => (5, 0, String::new()),
        Did::Print => (6, 0, String::new()),
        Did::Undo => (7, 0, String::new()),
        Did::Zoom(false) => (8, 0, String::new()),
        Did::Zoom(true) => (9, 0, String::new()),
        Did::Fit => (10, 0, String::new()),
        Did::Tool => (11, 0, String::new()),
        Did::Ink(k) => (12, *k as i64 + 1, String::new()),
        Did::Turn(by) => (13, *by as i64, String::new()),
        Did::Move(by) => (14, *by as i64, String::new()),
        Did::Delete(s) => (15, 0, s.clone()),
        Did::AddPage(at, s) => (16, *at as i64, s.clone()),
        Did::AddPdf => (17, 0, String::new()),
        Did::AddPhotos => (18, 0, String::new()),
        Did::Message(s) => (19, 0, s.clone()),
        Did::Toast(s) => (20, 0, s.clone()),
        Did::Write => (21, 0, String::new()),
        Did::Clear => (22, 0, String::new()),
        Did::Use => (23, 0, String::new()),
    };
    pf::Outcome { shown: shown_of(after), button: button.map_or(0, number_of), ask, value, says }
}

fn as_button(b: &(Btn, Rect, &'static str)) -> pf::Button {
    pf::Button { which: number_of(b.0), x: b.1.x as i64, y: b.1.y as i64, wide: b.1.w as i64, tall: b.1.h as i64, label: String::from(b.2) }
}

/// The part's own answer looked at by itself, where the buttons took more lines than two:
/// numbered in order, on the buttons' lines, inside the window where there's room for the
/// widest, each after the one before or at the beginning of the next line, and a line begun
/// only where the button (with what stays beside it) had no room left. `plain`: the buttons
/// as the Rust had them, for how far apart two are and how wide.
fn sound(got: &[pf::Button], plain: &[(Btn, Rect, &'static str)], r: Rect) -> Result<(), String> {
    let widest = got.iter().map(|b| b.wide).max().unwrap_or(0).max(156);
    let (left, edge) = (r.x as i64 + 10, (r.x + r.w) as i64 - 10);
    for (k, b) in got.iter().enumerate() {
        if b.which != k as i64 + 1 {
            return Err(format!("button {} is numbered {}", k + 1, b.which));
        }
        if b.x < left || (edge - left >= widest && b.x + b.wide > edge) {
            return Err(format!("button {} is from {} to {}, and the window's room for buttons from {} to {}", k + 1, b.x, b.x + b.wide, left, edge));
        }
        if (b.y - (r.y as i64 + 7)) % 45 != 0 || b.y < r.y as i64 + 7 {
            return Err(format!("button {} is at {} down, which is no line of buttons", k + 1, b.y - r.y as i64));
        }
        let Some(before) = k.checked_sub(1).map(|p| &got[p]) else { continue };
        let along = b.y == before.y && b.x >= before.x + before.wide + 4;
        let below = b.y == before.y + 45 && b.x == left;
        if !along && !below {
            return Err(format!("button {} at ({}, {}) comes neither after button {} at ({}, {}), {} wide, nor at the beginning of the next line", k + 1, b.x, b.y, k, before.x, before.y, before.wide));
        }
        // (The lower row always begins a line.)
        if below && b.which != 9 {
            let gap = (plain[k].1.x - (plain[k - 1].1.x + plain[k - 1].1.w)) as i64;
            let last = match b.which {
                6 => k + 1,
                14 => k + 4,
                _ => k,
            };
            let needs = (plain[last].1.x + plain[last].1.w - plain[k].1.x) as i64;
            if before.x + before.wide + gap + needs <= edge {
                return Err(format!("button {} began a line though there was room for it after button {}", k + 1, k));
            }
        }
    }
    for (k, b) in got.iter().enumerate() {
        if let Some(n) = got[k + 1..].iter().position(|o| o.y == b.y && o.x < b.x + b.wide && b.x < o.x + o.wide) {
            return Err(format!("buttons {} and {} are over one another", k + 1, k + 2 + n));
        }
    }
    Ok(())
}

/// How many windows, how many of them with the buttons on more lines than two, buttons,
/// strokes and presses.
type Counts = (usize, usize, usize, usize, usize);

fn same(rounds: usize) -> Result<Counts, String> {
    let mut d = Dice(0x9df1_2b47);
    let (mut more, mut buttons, mut strokes, mut presses) = (0, 0, 0, 0);
    for round in 0..rounds {
        WIDER.with(|w| w.set(*d.pick(&[1, 1, 2, 3])));
        let r = Rect::new(
            d.below(300) as i32,
            d.below(200) as i32,
            match d.below(4) {
                0 => 100 + d.below(2600) as i32,
                // (Narrow: a line for nearly every button.)
                1 => *d.pick(&[150i32, 180, 200, 300, 420]) + d.below(60) as i32,
                _ => *d.pick(&[640i32, 800, 1024, 1280, 1366, 1600, 1920, 2560]) + d.below(50) as i32,
            },
            *d.pick(&[60i32, 200, 330, 420, 600, 768, 1080]) + d.below(50) as i32,
        );
        let pages = *d.pick(&[0usize, 0, 1, 2, 5, 40]);
        let ed = PdfEd {
            zoom: match d.below(3) {
                0 => *d.pick(&[0.2f32, 0.5, 0.755, 1.0, 1.25, 2.5]),
                _ => 0.2 + d.below(2300) as f32 / 1000.0,
            },
            fit: d.below(2) == 0,
            current: d.below(pages as u64 + 2) as usize,
            pages,
            tool: [Tool::Select, Tool::Text, Tool::Draw, Tool::Highlight, Tool::Sign][d.below(5) as usize],
            color: d.below(5) as usize,
            dirty: d.below(2) == 0,
            pad: d.below(4) == 0,
            note: match d.below(4) {
                0 => Some(String::from("Saved")),
                1 => Some(String::from("That file isn't a PDF this can read: it says it's one, and what follows isn't what a PDF holds")),
                _ => None,
            },
            signature: d.below(2) == 0,
            written: d.below(2) == 0,
        };
        let window = pf::Rect { x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64 };
        let shown = shown_of(&ed);
        let said = || format!("round {}, a window {:?} with letters {} times as wide\n        shown {:?}", round, r, WIDER.with(|w| w.get()), shown);
        // The buttons: as the Rust had them where both rows fit, on more lines where not.
        let plain = ed.buttons(r);
        let fits = plain.iter().all(|(_, b, _)| b.x + b.w <= r.x + r.w - 10);
        let lined = old::wrapped(plain.clone(), r);
        if fits && lined != plain {
            return Err(format!("the check's own rule for more lines moved a button in rows that fit\n        {}", said()));
        }
        let was: Vec<pf::Button> = lined.iter().map(as_button).collect();
        let Some(got) = ask("buttons", vec![window.val()]) else { return Err(format!("the part gave no buttons\n        {}", said())) };
        let is: Vec<pf::Button> = got.items().iter().map(pf::Button::of).collect();
        if was != is {
            let k = was.iter().zip(&is).position(|(a, b)| a != b).unwrap_or(was.len().min(is.len()));
            return Err(format!("button {} of {} (the part has {}): {:?} by the Rust, {:?} by Bravo\n        {}", k + 1, was.len(), is.len(), was.get(k), is.get(k), said()));
        }
        if !fits {
            more += 1;
            if let Err(e) = sound(&is, &plain, r) {
                return Err(format!("{}\n        {}", e, said()));
            }
        }
        buttons += is.len();
        // How tall the buttons' part is, and where the pages go.
        let tool_h = PdfEd::tool_h(&lined, r);
        if fits && tool_h != old::TOOL_H {
            return Err(format!("the buttons' part is {} tall by the check's own rule where both rows fit\n        {}", tool_h, said()));
        }
        let tall = ask("buttons_tall", vec![window.val()]).map(|v| v.whole());
        if tall != Some(tool_h as i64) {
            return Err(format!("the buttons' part is {} tall by the Rust, {:?} by Bravo\n        {}", tool_h, tall, said()));
        }
        let a = PdfEd::main_area(r, tool_h);
        let area = ask("pages_area", vec![window.val()]).map(|v| pf::Rect::of(&v));
        if area != Some(pf::Rect { x: a.x as i64, y: a.y as i64, wide: a.w as i64, tall: a.h as i64 }) {
            return Err(format!("the pages go in {:?} by the Rust, {:?} by Bravo\n        {}", a, area, said()));
        }
        // Every stroke.
        let mut c = Rec::default();
        ed.draw(&mut c, r, &lined);
        let Some(got) = ask("drawn", vec![window.val(), shown.val()]) else { return Err(format!("the part drew nothing\n        {}", said())) };
        let is: Vec<pf::Stroke> = got.items().iter().map(pf::Stroke::of).collect();
        if c.strokes != is {
            let k = c.strokes.iter().zip(&is).position(|(a, b)| a != b).unwrap_or(c.strokes.len().min(is.len()));
            return Err(format!("stroke {} of {} (the part has {}): {:?} by the Rust, {:?} by Bravo\n        {}", k + 1, c.strokes.len(), is.len(), c.strokes.get(k), is.get(k), said()));
        }
        strokes += is.len();
        // Presses: anywhere in the window and a little outside it, and on the corners of
        // everything that can be pressed, a dot inside and a dot out.
        let mut boxes: Vec<Rect> = lined.iter().map(|b| b.1).collect();
        boxes.push(PdfEd::sig_area(r));
        boxes.extend(PdfEd::sig_buttons(r));
        boxes.push(Rect::new(r.x, r.y + tool_h, 150, r.h - tool_h));
        for _ in 0..40 {
            let (x, y) = match d.below(3) {
                0 => (r.x - 20 + d.below(r.w as u64 + 40) as i32, r.y - 20 + d.below(r.h as u64 + 40) as i32),
                _ => {
                    let b = *d.pick(&boxes);
                    (*d.pick(&[b.x - 1, b.x, b.x + b.w / 2, b.x + b.w - 1, b.x + b.w]), *d.pick(&[b.y - 1, b.y, b.y + 1, b.y + b.h / 2, b.y + b.h - 1, b.y + b.h]))
                }
            };
            let was = landed(ed.on_press(x, y, r, &lined));
            let is = ask("pressed", vec![window.val(), shown.val(), Val::Whole(x as i64), Val::Whole(y as i64)]).map(|v| v.whole());
            if is != Some(was) {
                return Err(format!("a press at ({}, {}) lands on {} by the Rust, {:?} by Bravo\n        {}", x, y, was, is, said()));
            }
            // And what it comes to.
            let mut after = ed.clone();
            let (button, did) = after.press(x, y, r, &lined);
            let was = outcome_of(&after, button, &did);
            let is = ask("press", vec![window.val(), shown.val(), Val::Whole(x as i64), Val::Whole(y as i64)]).map(|v| pf::Outcome::of(&v));
            if is.as_ref() != Some(&was) {
                return Err(format!("a press at ({}, {}) comes to {:?} by the Rust ({:?}), {:?} by Bravo\n        {}", x, y, was, did, is, said()));
            }
            presses += 1;
        }
    }
    Ok((rounds, more, buttons, strokes, presses))
}

fn view_of(p: &Pages) -> pf::View {
    pf::View { fitted: p.fit, size: p.zoom as f64, down: p.scroll as i64, strip_down: p.side_scroll as i64, page: p.current as i64 + 1 }
}

fn as_rect(r: Rect) -> pf::Rect {
    pf::Rect { x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64 }
}

/// A key's name, as the part hears of it (None: one the window's Rust never names).
fn name_of(key: Key) -> String {
    match key {
        Key::Char(c) => String::from(c),
        Key::Ctrl(c) => format!("ctrl+{}", c),
        Key::Enter => String::from("enter"),
        Key::Backspace => String::from("backspace"),
        Key::Delete => String::from("delete"),
        Key::Tab => String::from("tab"),
        Key::Esc => String::from("esc"),
        Key::Left => String::from("left"),
        Key::Right => String::from("right"),
        Key::Up => String::from("up"),
        Key::Down => String::from("down"),
        Key::Home => String::from("home"),
        Key::End => String::from("end"),
        Key::PageUp => String::from("pageup"),
        Key::PageDown => String::from("pagedown"),
    }
}

/// How many windows, pages laid, places asked about, moves of the view, and keys.
type PageCounts = (usize, usize, usize, usize, usize);

fn same_pages(rounds: usize) -> Result<PageCounts, String> {
    let mut d = Dice(0x51a7_e0c3);
    let (mut laid, mut asked, mut moves, mut keys) = (0, 0, 0, 0);
    for round in 0..rounds {
        WIDER.with(|w| w.set(*d.pick(&[1, 1, 2, 3])));
        let r = Rect::new(
            d.below(300) as i32,
            d.below(200) as i32,
            match d.below(4) {
                0 => 100 + d.below(2600) as i32,
                1 => *d.pick(&[150i32, 180, 200, 300, 420]) + d.below(60) as i32,
                _ => *d.pick(&[640i32, 800, 1024, 1280, 1366, 1600, 1920, 2560]) + d.below(50) as i32,
            },
            *d.pick(&[60i32, 200, 330, 420, 600, 768, 1080]) + d.below(50) as i32,
        );
        let n = *d.pick(&[0usize, 0, 1, 2, 5, 40]);
        // Sheets: Letter and A4, upright and on their sides, and any size at all.
        let sheets: Vec<(f32, f32)> = (0..n)
            .map(|_| match d.below(6) {
                0 => (612.0, 792.0),
                1 => (792.0, 612.0),
                2 => (595.276, 841.89),
                3 => (841.89, 595.276),
                4 => (d.below(3000) as f32, d.below(3000) as f32),
                _ => (20.0 + d.below(300_000) as f32 / 97.0, 20.0 + d.below(300_000) as f32 / 89.0),
            })
            .collect();
        let pages = Pages {
            sheets,
            zoom: match d.below(3) {
                0 => *d.pick(&[0.2f32, 0.5, 0.755, 1.0, 1.25, 2.5, 4.0]),
                _ => 0.2 + d.below(3800) as f32 / 1000.0,
            },
            fit: d.below(2) == 0,
            scroll: match d.below(4) {
                0 => 0,
                1 => d.below(700) as i32,
                _ => d.below(60_000) as i32,
            },
            side_scroll: match d.below(3) {
                0 => 0,
                1 => *d.pick(&[75i32, 150, 1000]),
                _ => d.below(6200) as i32,
            },
            current: d.below(n.max(1) as u64) as usize,
            pad: d.below(5) == 0,
            selected: d.below(3) == 0,
        };
        // The frame the window has round them, for where the pages' part of it is and for
        // what the keys that are buttons come to.
        let ed = PdfEd {
            zoom: pages.zoom,
            fit: pages.fit,
            current: pages.current,
            pages: n,
            tool: [Tool::Select, Tool::Text, Tool::Draw, Tool::Highlight, Tool::Sign][d.below(5) as usize],
            color: d.below(5) as usize,
            dirty: d.below(2) == 0,
            pad: pages.pad,
            note: None,
            signature: d.below(2) == 0,
            written: d.below(2) == 0,
        };
        let lined = old::wrapped(ed.buttons(r), r);
        let a = PdfEd::main_area(r, PdfEd::tool_h(&lined, r));
        let window = as_rect(r);
        let sheets_val = || Val::List(pages.sheets.iter().map(|&(w, h)| pf::Sheet { wide: w as f64, tall: h as f64 }.val()).collect());
        let view = view_of(&pages);
        let said = || format!("round {}, a window {:?} (the pages in {:?}) with letters {} times as wide\n        {:?}", round, r, a, WIDER.with(|w| w.get()), pages);
        // Where everything lies.
        let was = pf::Laid {
            size: pages.zoom_now(a) as f64,
            tall: pages.total_h(a) as i64,
            pages: (0..n).map(|i| as_rect(pages.page_rect(a, i))).collect(),
            small: (0..n).map(|i| as_rect(pages.thumb_rect(r, a, i))).collect(),
        };
        let is = ask("laid", vec![window.val(), sheets_val(), view.val()]).map(|v| pf::Laid::of(&v));
        if is.as_ref() != Some(&was) {
            return Err(format!("everything lies {:?} by the Rust, {:?} by Bravo\n        {}", was, is, said()));
        }
        laid += n;
        // Which page a place is on: anywhere, and on the pages' and the small pages' corners.
        let mut boxes: Vec<Rect> = (0..n).map(|i| pages.page_rect(a, i)).collect();
        boxes.extend((0..n).map(|i| pages.thumb_rect(r, a, i)));
        for _ in 0..12 {
            let (x, y) = match (d.below(3), boxes.is_empty()) {
                (0, _) | (_, true) => (r.x - 20 + d.below(r.w as u64 + 40) as i32, r.y - 20 + d.below(r.h as u64 + 40) as i32),
                _ => {
                    let b = *d.pick(&boxes);
                    (*d.pick(&[b.x - 1, b.x, b.x + b.w / 2, b.x + b.w - 1, b.x + b.w]), *d.pick(&[b.y - 1, b.y, b.y + b.h / 2, b.y + b.h - 1, b.y + b.h]))
                }
            };
            let was = pages.hit_page(a, x, y).map_or(0, |i| i as i64 + 1);
            let is = ask("page_at", vec![window.val(), sheets_val(), view.val(), Val::Whole(x as i64), Val::Whole(y as i64)]).map(|v| v.whole());
            if is != Some(was) {
                return Err(format!("({}, {}) is on page {} by the Rust, {:?} by Bravo\n        {}", x, y, was, is, said()));
            }
            let was = pages.hit_thumb(r, a, x, y).map_or(0, |i| i as i64 + 1);
            let is = ask("small_page_at", vec![window.val(), view.val(), Val::Whole(n as i64), Val::Whole(x as i64), Val::Whole(y as i64)]).map(|v| v.whole());
            if is != Some(was) {
                return Err(format!("({}, {}) is on small page {} by the Rust, {:?} by Bravo\n        {}", x, y, was, is, said()));
            }
            asked += 2;
        }
        // The view moved: held, brought to a page, fitted, bigger, smaller, the wheel.
        let moved = |what: &str, function: &str, more: Vec<Val>, after: &Pages| -> Result<(), String> {
            let mut args = vec![window.val(), sheets_val(), view.val()];
            args.extend(more);
            let is = ask(function, args).map(|v| pf::View::of(&v));
            let was = view_of(after);
            if is.as_ref() != Some(&was) {
                return Err(format!("{}: the view is {:?} by the Rust, {:?} by Bravo\n        {}", what, was, is, said()));
            }
            // The part's answer by itself: the strip never past its ends.
            let v = is.unwrap_or_default();
            if v.strip_down < 0 || v.strip_down > (10 + n as i64 * 150 - a.h as i64).max(0) {
                return Err(format!("{}: the strip is {} down, past its ends\n        {}", what, v.strip_down, said()));
            }
            Ok(())
        };
        // (A page gone to: its small page in sight, where the strip has room for it.)
        let in_sight = |what: &str, after: &Pages| -> Result<(), String> {
            let (top, low) = (after.current as i32 * 150, after.current as i32 * 150 + 156);
            if after.current < n && a.h >= 156 && (after.side_scroll > top || after.side_scroll + a.h < low) {
                return Err(format!("{}: the small page of page {} isn't in sight, the strip {} down\n        {}", what, after.current + 1, after.side_scroll, said()));
            }
            Ok(())
        };
        let mut after = pages.clone();
        after.clamp(a);
        after.strip_hold(a);
        moved("held", "held", Vec::new(), &after)?;
        if n > 0 {
            let to = d.below(n as u64) as usize;
            let mut after = pages.clone();
            after.current = to;
            after.scroll_to(a, to);
            after.strip_follow(a);
            moved(&format!("brought to page {}", to + 1), "brought_to", vec![Val::Whole(to as i64 + 1)], &after)?;
            in_sight(&format!("brought to page {}", to + 1), &after)?;
            moves += 1;
        }
        let mut after = pages.clone();
        after.fit(a);
        after.strip_hold(a);
        moved("fitted", "fitted", Vec::new(), &after)?;
        for bigger in [false, true] {
            let mut after = pages.clone();
            after.resize(a, bigger);
            after.strip_hold(a);
            moved(if bigger { "bigger" } else { "smaller" }, "resized", vec![Val::Truth(bigger)], &after)?;
        }
        for _ in 0..3 {
            let steps = *d.pick(&[-120i8, -3, -1, -1, 1, 1, 2, 3, 127]);
            let mut after = pages.clone();
            after.on_wheel(steps, a);
            if after.current != pages.current {
                after.strip_follow(a);
                in_sight(&format!("the wheel {} notches", steps), &after)?;
            } else {
                after.strip_hold(a);
            }
            moved(&format!("the wheel {} notches", steps), "wheeled", vec![Val::Whole(steps as i64)], &after)?;
            // The same with the pointer somewhere: over the strip, the strip moves.
            // (Anywhere, and on the strip's own edges.)
            let (x, y) = match d.below(2) {
                0 => (r.x - 10 + d.below(r.w as u64 + 20) as i32, r.y - 10 + d.below(r.h as u64 + 20) as i32),
                _ => (*d.pick(&[r.x, r.x + 75, r.x + 149, r.x + 150]), *d.pick(&[a.y - 1, a.y, a.y + 1, a.y + a.h / 2])),
            };
            let mut there = pages.clone();
            if x < r.x + 150 && y > a.y {
                there.strip_wheel(steps, a);
            } else {
                there = after.clone();
            }
            moved(&format!("the wheel {} notches at ({}, {})", steps, x, y), "wheeled_at", vec![Val::Whole(steps as i64), Val::Whole(x as i64), Val::Whole(y as i64)], &there)?;
        }
        moves += 10;
        // The keys.
        let shown = shown_of(&ed);
        for key in [Key::Esc, Key::Delete, Key::Backspace, Key::PageDown, Key::Down, Key::Right, Key::PageUp, Key::Up, Key::Left, Key::Home, Key::End, Key::Ctrl('s'), Key::Ctrl('p'), Key::Ctrl('z'), Key::Ctrl('='), Key::Ctrl('-'), Key::Ctrl('q'), Key::Char('a'), Key::Enter, Key::Tab] {
            let mut after = pages.clone();
            let did = after.on_key(key, a);
            if did == Keyed::Redraw {
                after.strip_follow(a);
                in_sight(&format!("the key {:?}", key), &after)?;
            }
            let mut ed_after = ed.clone();
            ed_after.pad = after.pad;
            let plain = |ask: i64, ed: &PdfEd| pf::Outcome { shown: shown_of(ed), button: 0, ask, value: 0, says: String::new() };
            let outcome = match did {
                Keyed::None | Keyed::Redraw | Keyed::Shut => plain(0, &ed_after),
                Keyed::Removed => plain(24, &ed_after),
                Keyed::Dropped => plain(25, &ed_after),
                Keyed::Save => plain(4, &ed_after),
                Keyed::Print => plain(6, &ed_after),
                Keyed::Close => plain(3, &ed_after),
                Keyed::Button(k) => {
                    let b = match k {
                        5 => Btn::Undo,
                        6 => Btn::ZoomOut,
                        _ => Btn::ZoomIn,
                    };
                    let did = ed_after.press_button(b);
                    outcome_of(&ed_after, Some(b), &did)
                }
            };
            let was = pf::Step { heard: did != Keyed::None, view: view_of(&after), outcome };
            let is = ask("keyed", vec![window.val(), sheets_val(), view.val(), shown.val(), Val::Truth(pages.selected), Val::Text(name_of(key))]).map(|v| pf::Step::of(&v));
            if is.as_ref() != Some(&was) {
                return Err(format!("the key {:?} comes to {:?} by the Rust ({:?}), {:?} by Bravo\n        {}", key, was, did, is, said()));
            }
            keys += 1;
        }
    }
    Ok((rounds, laid, asked, moves, keys))
}

/// Something added to a page, as the part takes it.
fn added_of(o: &Overlay) -> pf::Added {
    match o {
        Overlay::Text { x, y, size, text, .. } => pf::Added { kind: 1, a: *x as f64, b: *y as f64, size: *size as f64, words: text.clone(), ..Default::default() },
        Overlay::Ink { strokes, width, .. } => pf::Added { kind: 2, size: *width as f64, points: strokes.iter().flatten().flat_map(|&(x, y)| [x as f64, y as f64]).collect(), ..Default::default() },
        Overlay::Highlight { x0, y0, x1, y1, .. } => pf::Added { kind: 3, a: *x0 as f64, b: *y0 as f64, c: *x1 as f64, d: *y1 as f64, ..Default::default() },
    }
}

/// Lines of points as the part takes and gives them: each x, y, x, y...
fn lines_val(lines: &[Vec<(f32, f32)>]) -> Val {
    Val::List(lines.iter().map(|l| Val::List(l.iter().flat_map(|&(x, y)| [Val::Number(x as f64), Val::Number(y as f64)]).collect())).collect())
}

fn lines_of(v: &Val) -> Vec<Vec<f64>> {
    v.items().iter().map(|l| l.items().iter().map(Val::number).collect()).collect()
}

fn flat(lines: &[Vec<(f32, f32)>]) -> Vec<Vec<f64>> {
    lines.iter().map(|l| l.iter().flat_map(|&(x, y)| [x as f64, y as f64]).collect()).collect()
}

/// How many pages, things added, places asked about, presses, and keys typed.
type AddedCounts = (usize, usize, usize, usize, usize);

fn same_added(rounds: usize) -> Result<AddedCounts, String> {
    let mut d = Dice(0x0add_ed29);
    let (mut things, mut places, mut presses, mut keys) = (0, 0, 0, 0);
    let words = ["", "Hello", "two\nlines", "a\n\nbb\n", "one\ntwo\nthree\nfour\nfive\nsix\nseven", "\u{e9}t\u{e9} \u{65e5}\u{672c}", "Signed by me, on the day it was signed, at home", " ", "x", "\n"];
    for round in 0..rounds {
        // A place on the page, in points: anywhere, to a thousandth.
        let point = |d: &mut Dice| (d.below(700_000) as f32 / 1000.0, d.below(900_000) as f32 / 1000.0);
        let overlays: Vec<Overlay> = (0..d.below(7))
            .map(|_| match d.below(3) {
                0 => {
                    let (x, y) = point(&mut d);
                    let size = match d.below(2) {
                        0 => *d.pick(&[8.0f32, 10.0, 12.0, 14.0, 18.0, 24.5, 0.7]),
                        _ => 1.0 + d.below(40_000) as f32 / 1000.0,
                    };
                    Overlay::Text { x, y, size, color: 0, text: String::from(*d.pick(&words)) }
                }
                1 => {
                    let strokes = (0..d.below(4))
                        .map(|_| {
                            let (mut x, mut y) = point(&mut d);
                            (0..d.below(30))
                                .map(|_| {
                                    x += d.below(9000) as f32 / 1000.0 - 4.5;
                                    y += d.below(9000) as f32 / 1000.0 - 4.5;
                                    (x, y)
                                })
                                .collect()
                        })
                        .collect();
                    Overlay::Ink { strokes, width: *d.pick(&[1.6f32, 2.0]), color: 0 }
                }
                _ => {
                    let ((x0, y0), (x1, y1)) = (point(&mut d), point(&mut d));
                    Overlay::Highlight { x0, y0, x1, y1, color: 0 }
                }
            })
            .collect();
        let as_added: Vec<pf::Added> = overlays.iter().map(added_of).collect();
        let added_val = || Val::List(as_added.iter().map(pf::Added::val).collect());
        let said = || format!("round {}\n        {:?}", round, overlays);
        things += overlays.len();
        // The box round each.
        for (k, o) in overlays.iter().enumerate() {
            let b = added::overlay_box(o);
            let was = pf::Corners { a: b.0 as f64, b: b.1 as f64, c: b.2 as f64, d: b.3 as f64 };
            let is = ask("box_of", vec![as_added[k].val()]).map(|v| pf::Corners::of(&v));
            if is.as_ref() != Some(&was) {
                return Err(format!("the box round thing {} is {:?} by the Rust, {:?} by Bravo\n        {}", k + 1, was, is, said()));
            }
        }
        // Places: anywhere, and at and beside each thing's corners and points.
        let mut near: Vec<(f32, f32)> = Vec::new();
        for o in &overlays {
            let b = added::overlay_box(o);
            near.extend([(b.0, b.1), (b.2, b.3), (b.0, b.3), ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0)]);
            if let Overlay::Text { x, y, size, .. } = o {
                near.extend([(*x - 4.0, *y), (*x + 24.0, *y + size), (*x + 20.0, *y)]);
            }
            if let Overlay::Ink { strokes, width, .. } = o {
                near.extend(strokes.iter().flatten().take(3).map(|&(x, y)| (x + width + 6.0, y)));
            }
        }
        let signature: Vec<Vec<(f32, f32)>> = (0..d.below(4)).map(|_| (0..d.below(12)).map(|_| (d.below(1000) as f32 / 1000.0, -(d.below(600) as f32) / 1000.0)).collect()).collect();
        for _ in 0..10 {
            let pt = match (d.below(3), near.is_empty()) {
                (0, _) | (_, true) => point(&mut d),
                _ => {
                    let p = *d.pick(&near);
                    (p.0 + *d.pick(&[0.0f32, 0.0, -0.001, 0.001, 0.5, -3.0]), p.1 + *d.pick(&[0.0f32, 0.0, -0.001, 0.001, 0.5, -3.0]))
                }
            };
            let was = added::overlay_hit(&overlays, pt).map_or(0, |k| k as i64 + 1);
            let is = ask("added_at", vec![added_val(), Val::Number(pt.0 as f64), Val::Number(pt.1 as f64)]).map(|v| v.whole());
            if is != Some(was) {
                return Err(format!("{:?} is on thing {} by the Rust, {:?} by Bravo\n        {}", pt, was, is, said()));
            }
            places += 1;
            // A press there, with each tool.
            let (ink, signed) = (d.below(5) as usize, d.below(2) == 0);
            for (t, tool) in [added::Tool::Select, added::Tool::Text, added::Tool::Draw, added::Tool::Highlight, added::Tool::Sign].into_iter().enumerate() {
                let began = added::press_pages(&overlays, tool, ink, signed.then_some(&signature), pt);
                let plain = |does: i64, which: usize| pf::Begun { does, which: which as i64, ..Default::default() };
                let was = match &began {
                    Began::Move(k) => plain(1, k + 1),
                    Began::Nothing => plain(2, 0),
                    Began::Edit(k) => plain(3, k + 1),
                    Began::Words(x, y, size, colour) => pf::Begun { does: 4, which: 0, x: *x as f64, y: *y as f64, size: *size as f64, colour: *colour as i64 },
                    Began::Ink => plain(5, 0),
                    Began::Box => plain(6, 0),
                    Began::Signed(_, wide, colour) => pf::Begun { does: 7, which: 0, x: pt.0 as f64, y: pt.1 as f64, size: *wide as f64, colour: *colour as i64 },
                    Began::Pad => plain(8, 0),
                };
                let is = ask("page_press", vec![Val::Whole(t as i64 + 1), Val::Whole(ink as i64 + 1), Val::Truth(signed), added_val(), Val::Number(pt.0 as f64), Val::Number(pt.1 as f64)]).map(|v| pf::Begun::of(&v));
                if is.as_ref() != Some(&was) {
                    return Err(format!("a press at {:?} with {:?}, ink {}, a signature {}: begins {:?} by the Rust ({:?}), {:?} by Bravo\n        {}", pt, tool, ink + 1, signed, was, began, is, said()));
                }
                if let Began::Signed(lines, _, _) = &began {
                    let is = ask("signature_at", vec![lines_val(&signature), Val::Number(pt.0 as f64), Val::Number(pt.1 as f64)]).map(|v| lines_of(&v));
                    if is.as_ref() != Some(&flat(lines)) {
                        return Err(format!("the signature {:?} put at {:?} is {:?} by the Rust, {:?} by Bravo", signature, pt, lines, is));
                    }
                }
                presses += 1;
            }
            // A highlight's box let go of, from there to somewhere: far, and about two points off.
            let to = match d.below(2) {
                0 => point(&mut d),
                _ => (pt.0 + *d.pick(&[2.0f32, 2.001, 1.999, -2.0, -2.001, 30.0]), pt.1 + *d.pick(&[2.0f32, 2.001, 1.999, -2.0, -2.001, 30.0])),
            };
            let was = added::release_box(ink, pt, to).map_or(-1, |c| c as i64);
            let is = ask("highlight_colour", vec![Val::Whole(ink as i64 + 1), Val::Number(pt.0 as f64), Val::Number(pt.1 as f64), Val::Number(to.0 as f64), Val::Number(to.1 as f64)]).map(|v| v.whole());
            if is != Some(was) {
                return Err(format!("a highlight from {:?} to {:?} in ink {} is coloured {} by the Rust, {:?} by Bravo", pt, to, ink + 1, was, is));
            }
        }
        // Keys typed into words, and whether words are kept.
        for _ in 0..8 {
            let before = String::from(*d.pick(&words));
            let (key, name) = match d.below(8) {
                0 => (added::Key::Enter, String::from("enter")),
                1 => (added::Key::Backspace, String::from("backspace")),
                2 => (added::Key::Esc, String::from("esc")),
                3 => (added::Key::Paste, String::from("ctrl+v")),
                4 => (added::Key::Other, String::from(*d.pick(&["delete", "tab", "left", "up", "down", "end", "home", "pageup", "ctrl+s", "ctrl+z"]))),
                _ => {
                    let c = *d.pick(&['a', 'Z', '7', ' ', '+', '\u{e9}', '\u{df}', '\u{65e5}', '{', '"', '\\']);
                    (added::Key::Char(c), String::from(c))
                }
            };
            let pasted = *d.pick(&["", "pasted words", "two\nlines"]);
            let mut after = before.clone();
            let (heard, done) = added::type_key(&mut after, key, pasted);
            let was = pf::Typed { heard, done, words: after };
            let is = ask("typed", vec![Val::Text(before.clone()), Val::Text(name.clone()), Val::Text(String::from(pasted))]).map(|v| pf::Typed::of(&v));
            if is.as_ref() != Some(&was) {
                return Err(format!("the key {:?} typed into {:?} comes to {:?} by the Rust, {:?} by Bravo", name, before, was, is));
            }
            keys += 1;
        }
        for w in ["", " ", "  \n ", "a", " a ", "\n", "\t", "\u{a0}", "\u{3000}", "\u{e9}"] {
            let is = ask("worth_keeping", vec![Val::Text(String::from(w))]).map(|v| v.truth());
            if is != Some(added::kept(w)) {
                return Err(format!("the words {:?} are kept: {} by the Rust, {:?} by Bravo", w, added::kept(w), is));
            }
        }
        // A signature taken from its box.
        let written: Vec<Vec<(i32, i32)>> = (0..d.below(4)).map(|_| (0..d.below(15)).map(|_| (300 + d.below(480) as i32, 200 + d.below(170) as i32)).collect()).collect();
        let was: Vec<Vec<f64>> = flat(&added::signature_of(&written));
        let handed = Val::List(written.iter().map(|l| Val::List(l.iter().flat_map(|&(x, y)| [Val::Whole(x as i64), Val::Whole(y as i64)]).collect())).collect());
        let is = ask("signature_of", vec![handed]).map(|v| lines_of(&v));
        if is.as_ref() != Some(&was) {
            return Err(format!("what's written, {:?}, is the signature {:?} by the Rust, {:?} by Bravo", written, was, is));
        }
    }
    Ok((rounds, things, places, presses, keys))
}

pub fn exact(score: &mut Score) {
    // (As the docs program runs it: with machine code. `PDFUI_PLAIN=1`: as instructions.)
    if std::env::var_os("PDFUI_PLAIN").is_none() {
        crate::host_parts::with_machine_code(|code| {
            bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
        });
    }
    let rounds = std::env::var("PDFUI_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(20000);
    let quiet = std::panic::take_hook();
    if std::env::var("PDFUI_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(|| same(rounds)).unwrap_or_else(|e| Err(format!("something stopped the program: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (windows, more, buttons, strokes, presses) = *done.as_ref().unwrap_or(&(0, 0, 0, 0, 0));
    score.check(
        &format!(
            "pdf window: {} windows, {} of them too narrow for the buttons' two rows (there on more lines, by the rule and sound by themselves): the places of {} buttons, {} strokes, what {} presses land on and what each comes to are the Rust's",
            windows, more, buttons, strokes, presses
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
    // Where the pages are, the wheel and the keys (`PDFUI_ROUNDS` as above; a quarter as
    // many windows by itself).
    let rounds = std::env::var("PDFUI_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(5000);
    let quiet = std::panic::take_hook();
    if std::env::var("PDFUI_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(|| same_pages(rounds)).unwrap_or_else(|e| Err(format!("something stopped the program: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (windows, laid, asked, moves, keys) = *done.as_ref().unwrap_or(&(0, 0, 0, 0, 0));
    score.check(
        &format!(
            "pdf window's pages: {} windows: how big the pages are shown and where {} pages and their small ones lie, which page {} places are on, the view after {} moves (held, brought to a page, fitted, bigger, smaller, the wheel, the wheel over the strip) and what {} keys come to are the Rust's, with the strip of small pages moved by the part's own rule",
            windows, laid, asked, moves, keys
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
    // What's added to a page (`PDFUI_ROUNDS` as above).
    let rounds = std::env::var("PDFUI_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(5000);
    let quiet = std::panic::take_hook();
    if std::env::var("PDFUI_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(|| same_added(rounds)).unwrap_or_else(|e| Err(format!("something stopped the program: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (pages, things, places, presses, keys) = *done.as_ref().unwrap_or(&(0, 0, 0, 0, 0));
    score.check(
        &format!(
            "pdf window's pages' additions: {} pages with {} things added (words, lines, highlights): the box round each, which of them {} places are on, what {} presses begin (each tool; a signature put there), a highlight let go of at each, what {} keys type, which words are kept and a signature taken from its box are the Rust's",
            pages, things, places, presses, keys
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}
