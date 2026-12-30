//! The taskbar (29 December 2026): laid out and drawn by the kernel's part
//! `src/parts/dockui.bravo` and by the Rust that did it before (`reference/dockui.rs`), for
//! the same made-up desktops, and compared: where the bar is and everything in it, the
//! clock's room, and every stroke of the drawing. The words' widths are made up, the same
//! for both.

use crate::dockfacts as df;
use crate::host_parts::{Val, Value};
use crate::reference::dockui::{Desktop, DockItem, Rec, Rect};
use crate::six::Dice;
use crate::Score;

/// How wide words are (made up: each letter by what it is, thick letters a little wider,
/// the bigger letters a quarter wider again).
pub fn wide(s: &str, big: bool, bold: bool) -> i32 {
    let small: i32 = s.chars().map(|c| 5 + (c as u32 % 4) as i32 + bold as i32).sum();
    if big { small + small / 4 } else { small }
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
            _ => Err(format!("the taskbar's part asked for `{}`", function)),
        }
    }
}

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::host_parts::ask_hosted("dockui", function, args, &mut Measures { big: false, bold: false })
}

fn as_rect(r: Rect) -> df::Rect {
    df::Rect { x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64 }
}

/// A thing's kind, and which of the things on the left it is, as the part says them.
fn kind_of(item: DockItem, place: usize) -> (i64, i64) {
    match item {
        DockItem::Apps => (1, place as i64 + 1),
        DockItem::Entry(_) => (2, place as i64 + 1),
        DockItem::Gather => (3, place as i64 + 1),
        DockItem::Lock => (4, place as i64 + 1),
        DockItem::Keyboard => (5, place as i64 + 1),
        DockItem::Battery => (6, 0),
        DockItem::Sound => (7, 0),
        DockItem::Listen => (8, 0),
        DockItem::Power => (9, 0),
    }
}

/// What the taskbar is drawn from, as the part takes it. `over`: the place of what the
/// pointer's on among everything laid out (from 1; 0: nothing).
fn facts_of(d: &Desktop, s: Rect, in_use: bool, over: i64) -> df::Facts {
    df::Facts {
        screen: as_rect(s),
        kinds: d.items.iter().enumerate().map(|(k, i)| kind_of(*i, k).0).collect(),
        open: d.open.clone(),
        front: d.focused.clone(),
        recording: d.recording.clone(),
        clock: d.clock.clone(),
        date: d.date.clone(),
        battery: d.power,
        dictation: d.listen,
        in_use,
        menu_open: d.apps_menu,
        sound_open: d.sound_panel,
        power_open: d.power_menu,
        keyboard_open: d.osk_open,
        heard: d.listen_state as i64,
        over,
        label: d.label.clone().unwrap_or_default(),
        accent: d.accent as i64,
        accent_deep: d.accent_deep as i64,
        accent_pale: d.accent_pale as i64,
    }
}

/// How many taskbars, how many of them on screens too narrow for the icons' usual
/// spacing, things laid out, and strokes.
type Counts = (usize, usize, usize, usize);

fn same(rounds: usize) -> Result<Counts, String> {
    let mut d = Dice(0x7a5c_ba21);
    let (mut narrow, mut things, mut strokes) = (0, 0, 0);
    let clocks = ["9:38 PM", "21:38", "12:00 AM", "7:05"];
    let dates = ["", "Tue, Dec 29", "Wed, Sep 30", ""];
    let labels = ["All apps", "Settings", "Volume 60%", "Bring all windows back", "Getting ready to listen: say it now, it's typed in a moment", "Turn off or restart", "A program of the person's own with a long name"];
    for round in 0..rounds {
        // A screen: any of the usual sizes, a narrow one, and anywhere among several.
        let s = Rect::new(
            *d.pick(&[0i32, 0, 1920, -1280, 300]),
            *d.pick(&[0i32, 0, 1080, -200]),
            match d.below(5) {
                0 => 560 + d.below(500) as i32,
                // (Too narrow for the taskbar at all: what's shared out is less than nothing.)
                1 => 120 + d.below(400) as i32,
                _ => *d.pick(&[800i32, 1024, 1280, 1366, 1600, 1920, 2560, 3840]),
            },
            *d.pick(&[600i32, 768, 800, 900, 1080, 1440]),
        );
        // What's on the left: the Applications button, some apps, and the ones that come
        // and go.
        let apps = match d.below(4) {
            0 => 0,
            1 => 1 + d.below(3) as usize,
            _ => d.below(14) as usize,
        };
        let mut items = vec![DockItem::Apps];
        items.extend((0..apps).map(|k| DockItem::Entry(k + 1)));
        for extra in [DockItem::Gather, DockItem::Lock, DockItem::Keyboard] {
            if d.below(3) == 0 {
                items.push(extra);
            }
        }
        let n = items.len();
        let flags = |d: &mut Dice, one_in: u64| -> Vec<bool> { (0..n).map(|k| matches!(items[k], DockItem::Entry(_)) && d.below(one_in) == 0).collect() };
        let open = flags(&mut d, 2);
        let mut focused = vec![false; n];
        if let Some(k) = (0..n).filter(|k| open[*k]).nth(d.below(3) as usize) {
            focused[k] = d.below(2) == 0;
        }
        let recording = flags(&mut d, 6);
        let which = d.below(4) as usize;
        let mut desk = Desktop {
            items,
            open,
            focused,
            recording,
            clock: String::from(clocks[which]),
            date: String::from(dates[which]),
            power: d.below(2) == 0,
            listen: d.below(2) == 0,
            apps_menu: d.below(4) == 0,
            sound_panel: d.below(4) == 0,
            power_menu: d.below(4) == 0,
            osk_open: d.below(3) == 0,
            listen_state: *d.pick(&[0u32, 0, 2, 2 | 4, 2 | 16, 8, 1, 2 | 8]),
            hover: None,
            label: None,
            accent: *d.pick(&[0x2f6fe0u32, 0xb0306a, 0x207a4a]),
            accent_deep: *d.pick(&[0x2458b8u32, 0x8a2052]),
            accent_pale: *d.pick(&[0xdbe7fbu32, 0xf6dce8]),
        };
        let in_use = d.below(3) != 0;
        let (dock, laid) = desk.dock_layout_on(s);
        // The pointer on one of them, two times in three; then it has a name.
        let mut over = 0;
        // (Not on a screen narrower than a name may be: see below.)
        if d.below(3) != 0 && s.w >= 700 {
            let k = d.below(laid.len() as u64) as usize;
            desk.hover = Some(laid[k].0);
            desk.label = Some(String::from(*d.pick(&labels)));
            over = k as i64 + 1;
        }
        let f = facts_of(&desk, s, in_use, over);
        let said = || format!("round {}, a screen {:?}, in use {}\n        {:?}", round, s, in_use, desk);
        // Where everything is.
        let was = df::Laid {
            bar: as_rect(dock),
            things: laid.iter().enumerate().map(|(k, (item, r))| { let (kind, which) = kind_of(*item, k); df::Thing { kind, which, x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64 } }).collect(),
            clock: as_rect(desk.clock_room(s)),
        };
        let is = ask("laid", vec![f.val()]).map(|v| df::Laid::of(&v));
        if is.as_ref() != Some(&was) {
            return Err(format!("the taskbar is laid out {:?} by the Rust, {:?} by Bravo\n        {}", was, is, said()));
        }
        things += laid.len();
        if laid.len() > 1 && laid[1].1.x - laid[0].1.x < 50 + 14 {
            narrow += 1;
        }
        // Every stroke. (A name wider than the screen has room for stopped the Rust: its
        // place was held between two ends the wrong way round. Not made up here.)
        let mut c = Rec::default();
        desk.draw_dock(&mut c, s, in_use);
        let Some(got) = ask("drawn", vec![f.val()]) else { return Err(format!("the part drew nothing\n        {}", said())) };
        let is: Vec<df::Stroke> = got.items().iter().map(df::Stroke::of).collect();
        if c.strokes != is {
            let k = c.strokes.iter().zip(&is).position(|(a, b)| a != b).unwrap_or(c.strokes.len().min(is.len()));
            return Err(format!("stroke {} of {} (the part has {}): {:?} by the Rust, {:?} by Bravo\n        {}", k + 1, c.strokes.len(), is.len(), c.strokes.get(k), is.get(k), said()));
        }
        strokes += is.len();
    }
    Ok((rounds, narrow, things, strokes))
}

pub fn exact(score: &mut Score) {
    // (As the kernel runs it: with machine code. `DOCK_PLAIN=1`: as instructions.)
    if std::env::var_os("DOCK_PLAIN").is_none() {
        crate::host_parts::with_machine_code(|code| {
            bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
        });
    }
    let rounds = std::env::var("DOCK_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(20000);
    let quiet = std::panic::take_hook();
    if std::env::var("DOCK_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(|| same(rounds)).unwrap_or_else(|e| Err(format!("something stopped the program: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (bars, narrow, things, strokes) = *done.as_ref().unwrap_or(&(0, 0, 0, 0));
    score.check(
        &format!("taskbar: {} made-up taskbars, {} of them on screens too narrow for the icons' usual spacing: where {} things are and {} strokes are the Rust's", bars, narrow, things, strokes),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}
