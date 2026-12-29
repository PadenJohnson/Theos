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

use crate::host_parts::{Val, Value};
use crate::pdfuifacts as pf;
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
}
