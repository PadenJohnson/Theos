//! Discover (the Encyclopedia until December 2026): learning for children, from an
//! encyclopedia kept on the computer, without the internet: Vikidia (written for children),
//! Simple English Wikipedia, or any of Kiwix's ZIM files (`zim.rs`).
//!
//! The home page has the fact of the day and thirteen topics, each a tile with its own
//! picture from the encyclopedia; a topic shows its articles as cards with their pictures.
//! An article is read in big, clear letters, or read aloud, and ends with a quiz made from it
//! (`discover.rs`): three questions, a star for each right answer. "My stars" shows what's
//! been read and won, topic by topic; each person has their own. Typing anywhere looks
//! something up; links lead on to other articles, Back returns.
//!
//! Files come from the "books" folder of Theos's stick, an Encyclopedia or Books folder in
//! Theos storage, and USB drives. With several, the children's one opens first.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::discover::{self, Progress, Quiz};
use crate::epub::{dir_of, join};
use crate::gfx::{rgb, text_width, Canvas, Rect, Size};
use crate::image::Image;
use crate::library::Storage;
use crate::movie::Io;
use crate::movieui::LibIo;
use crate::photos::{ellipsize, Source};
use crate::reader::{Laid, Style};
use crate::textfield::{TextEvent, TextField};
use crate::topics::TOPICS;
use crate::usb::Usb;
use crate::zim::{At, Kind, Zim};

const INK: u32 = rgb(32, 33, 36);
const DIM: u32 = rgb(108, 112, 120);
const PAPER: u32 = rgb(255, 253, 248);
const GOOD: u32 = rgb(46, 158, 92);
const BAD: u32 = rgb(214, 72, 72);
const GOLD: u32 = rgb(246, 186, 32);
const BAR: i32 = 56;
const ROW: i32 = 34;
/// A topic's tile, and an article's card: their size and their picture's.
const TILE_W: i32 = 196;
const TILE_H: i32 = 168;
const PIC_W: i32 = 180;
const PIC_H: i32 = 112;
/// The fact of the day's picture.
const FACT_W: i32 = 240;
const FACT_H: i32 = 164;

pub enum WikiAction {
    None,
    Redraw,
}

/// What the window shows (once an encyclopedia is open).
#[derive(Clone, Copy, PartialEq)]
enum View {
    Home,
    Topic(usize),
    Article,
    Quiz,
    Stars,
}

struct ZimIo<'a> {
    io: LibIo<'a>,
    src: &'a Source,
}

impl At for ZimIo<'_> {
    fn at(&mut self, off: u64, len: usize) -> Option<Vec<u8>> {
        self.io.read(self.src, off, len)
    }
}

struct File {
    name: String,
    /// Its path on the USB drive it's on (for keeping it on the computer); else empty.
    path: String,
    src: Source,
    size: u64,
    title: String,
    about: String,
    zim: Option<Zim>,
    problem: Option<&'static str>,
}

struct Page {
    entry: u32,
    title: String,
    /// Its path with the namespace ("C/Paris"), for following its links.
    path: String,
    laid: Laid,
    doc: crate::html::Doc,
    made_for: i32,
    scroll: i32,
    goto_anchor: Option<String>,
    /// Reading aloud: where each line of the text being read starts in it, and its place.
    aloud: Option<Vec<(usize, i32)>>,
}

pub struct WikiApp {
    files: Vec<File>,
    scanned: bool,
    drives: Vec<(u32, usize)>,
    open: Option<usize>,
    view: View,
    /// Where Back goes from an article when there's no article to go back to.
    came_from: View,
    page: Option<Page>,
    /// Articles to go back to: (entry, scroll).
    back: Vec<(u32, i32)>,
    search: TextField,
    search_focus: bool,
    results: Vec<(u32, String)>,
    sel: usize,
    /// Pictures on the page, decoded once, and scaled to how they're shown.
    pictures: Vec<(String, Option<Image>)>,
    scaled: Vec<(String, i32, i32, Image)>,
    /// Each topic's articles that the open file has: (title, entry).
    topic_articles: Vec<Vec<(String, u32)>>,
    /// Pictures for the tiles and cards (and the fact of the day's, `big`), by entry; None:
    /// the article has none.
    thumbs: BTreeMap<(u32, bool), Option<Image>>,
    /// The fact of the day: its article, title and first sentences.
    fact: Option<(u32, String, String)>,
    quiz: Option<Quiz>,
    progress: Progress,
    /// The home page's, a topic's or the stars' scroll; how tall what scrolls is.
    scroll: i32,
    content_h: i32,
    list_scroll: i32,
    note: Option<String>,
    body: Rect,
    /// Files from USB drives asked to be kept on the computer (copying in the background).
    asked: Vec<String>,
}

fn is_zim(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".zim")
}

/// An encyclopedia file's name as Kiwix gives it, "wikipedia_en_all_mini_2026-09.zim": the
/// encyclopedia ("wikipedia_en_all_mini") and its edition ("2026-09"; empty if none).
fn edition(name: &str) -> (String, String) {
    let stem = name.strip_suffix(".zim").or_else(|| name.strip_suffix(".ZIM")).unwrap_or(name);
    if let Some((base, date)) = stem.rsplit_once('_') {
        let b = date.as_bytes();
        if b.len() == 7 && b[4] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || c.is_ascii_digit()) {
            return (base.to_ascii_lowercase(), String::from(date));
        }
    }
    (stem.to_ascii_lowercase(), String::new())
}

/// How well an encyclopedia suits a child, to open the best first: Vikidia (written for
/// children), then Simple English Wikipedia, then the rest.
fn for_children(name: &str) -> u8 {
    let n = name.to_ascii_lowercase();
    if n.contains("vikidia") || n.contains("wikikids") || n.contains("kiwix_kids") {
        3
    } else if n.contains("simple") {
        2
    } else if n.contains("wikipedia") {
        1
    } else {
        0
    }
}

/// A file in Theos storage's path there.
fn storage_path(src: &Source) -> Option<String> {
    match src {
        Source::Library { dir, entry } if dir.name.is_empty() || dir.name == "/" => Some(entry.name.clone()),
        Source::Library { dir, entry } => Some(format!("{}/{}", dir.name, entry.name)),
        _ => None,
    }
}

fn size_text(b: u64) -> String {
    if b >= 1 << 30 {
        format!("{}.{} GB", b >> 30, (b % (1 << 30)) * 10 >> 30)
    } else {
        format!("{} MB", (b >> 20).max(1))
    }
}

/// A picture cut to fill a box (its middle kept), made no bigger than it is.
fn cover(img: &Image, bw: i32, bh: i32) -> Image {
    let (bw, bh) = (bw.max(1) as usize, bh.max(1) as usize);
    let (w, h) = (img.w.max(1), img.h.max(1));
    let (tw, th) = if w * bh > h * bw { ((w * bh).div_ceil(h), bh) } else { (bw, (h * bw).div_ceil(w)) };
    let s = img.shrink_to_fit(tw, th);
    let (cw, ch) = (s.w.min(bw), s.h.min(bh));
    let (x0, y0) = ((s.w - cw) / 2, (s.h - ch) / 2);
    let mut px = Vec::with_capacity(cw * ch);
    for y in 0..ch {
        px.extend_from_slice(&s.px[(y0 + y) * s.w + x0..(y0 + y) * s.w + x0 + cw]);
    }
    Image { w: cw, h: ch, px, opaque: s.opaque }
}

impl WikiApp {
    pub fn new() -> WikiApp {
        let progress = theos_app::read_own(Progress::FILE).map(|b| Progress::parse(&String::from_utf8_lossy(&b))).unwrap_or_default();
        WikiApp {
            files: Vec::new(),
            scanned: false,
            drives: Vec::new(),
            open: None,
            view: View::Home,
            came_from: View::Home,
            page: None,
            back: Vec::new(),
            search: TextField::any("", 80, false),
            search_focus: false,
            results: Vec::new(),
            sel: 0,
            pictures: Vec::new(),
            scaled: Vec::new(),
            topic_articles: Vec::new(),
            thumbs: BTreeMap::new(),
            fact: None,
            quiz: None,
            progress,
            scroll: 0,
            content_h: 0,
            list_scroll: 0,
            note: None,
            body: Rect::new(0, 0, 0, 0),
            asked: Vec::new(),
        }
    }

    /// Find the encyclopedias (when the window opens); the best one for a child opens straight
    /// away.
    pub fn opened(&mut self, storage: &mut Storage, usb: &mut Usb) {
        let drives: Vec<(u32, usize)> = usb.sources().iter().filter(|s| !s.phone).map(|s| (s.drive, s.vol)).collect();
        if self.scanned && drives == self.drives {
            return;
        }
        // A drive with the open file went away: back to the list.
        self.drives = drives;
        let mut found: Vec<(String, Source, u64, String)> = Vec::new();
        if let Ok(list) = crate::display::boot_folder(storage, usb, "books") {
            for e in list.into_iter().filter(|e| !e.is_dir && is_zim(&e.name)) {
                found.push((e.name.clone(), Source::Boot { entry: e.clone() }, e.size, String::new()));
            }
        }
        if storage.library.is_some() {
            if let Ok(root) = storage.root(usb) {
                let mut stack = alloc::vec![(root, 0u32)];
                while let Some((dir, depth)) = stack.pop() {
                    for e in storage.list(usb, &dir).unwrap_or_default() {
                        if e.is_dir {
                            let lower = e.name.to_ascii_lowercase();
                            if depth < 2 && (depth > 0 || lower == "encyclopedia" || lower == "books" || lower == "documents") {
                                stack.push((e, depth + 1));
                            }
                        } else if is_zim(&e.name) {
                            found.push((e.name.clone(), Source::Library { dir: dir.clone(), entry: e.clone() }, e.size, String::new()));
                        }
                    }
                }
            }
        }
        for s in usb.sources().into_iter().filter(|s| !s.phone) {
            let Some(root) = usb.source_root(s.drive, s.vol) else { continue };
            let mut stack = alloc::vec![(root, 0u32, String::new())];
            while let Some((dir, depth, at)) = stack.pop() {
                let Ok(list) = usb.list(s.drive, s.vol, &dir) else { continue };
                for e in list {
                    let path = if at.is_empty() { e.name.clone() } else { format!("{}/{}", at, e.name) };
                    if e.is_dir {
                        if depth < 2 && !e.name.starts_with('.') {
                            stack.push((e, depth + 1, path));
                        }
                    } else if is_zim(&e.name) {
                        found.push((e.name.clone(), Source::Usb { drive: s.drive, vol: s.vol, entry: e.clone() }, e.size, path));
                    }
                }
            }
        }
        // The children's encyclopedias first.
        found.sort_by(|a, b| for_children(&b.0).cmp(&for_children(&a.0)).then(a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        found.dedup_by(|a, b| a.0 == b.0 && a.2 == b.2);
        kprintln!("discover: {} encyclopedia file(s) found", found.len());
        let keep = self.open.and_then(|k| self.files.get(k)).map(|f| (f.name.clone(), f.size));
        let mut old = core::mem::take(&mut self.files);
        self.files = found
            .into_iter()
            .map(|(name, src, size, path)| {
                // Already open ones stay open.
                if let Some(k) = old.iter().position(|f| f.name == name && f.size == size) {
                    let mut f = old.swap_remove(k);
                    f.src = src;
                    f.path = path;
                    return f;
                }
                File { title: String::from(name.trim_end_matches(".zim")), name, path, src, size, about: String::new(), zim: None, problem: None }
            })
            .collect();
        self.open = keep.and_then(|(n, s)| self.files.iter().position(|f| f.name == n && f.size == s));
        if self.open.is_none() {
            self.page = None;
            self.back.clear();
        }
        for k in 0..self.files.len() {
            self.load(k, storage, usb);
        }
        if self.open.is_none() {
            if let Some(k) = self.files.iter().position(|f| f.zim.is_some()) {
                self.open_file(k, storage, usb);
            }
        }
        self.scanned = true;
    }

    /// Read a file's header and what it's called.
    fn load(&mut self, k: usize, storage: &mut Storage, usb: &mut Usb) {
        let f = &mut self.files[k];
        if f.zim.is_some() || f.problem.is_some() {
            return;
        }
        let mut rd = ZimIo { io: LibIo { storage, usb }, src: &f.src };
        match Zim::open(&mut rd) {
            Ok(mut z) => {
                if let Some(t) = z.meta(&mut rd, "Title").filter(|t| !t.trim().is_empty()) {
                    f.title = t;
                }
                f.about = z.meta(&mut rd, "Description").unwrap_or_default();
                f.zim = Some(z);
            }
            Err(p) => f.problem = Some(p),
        }
    }

    /// Open an encyclopedia: find each topic's articles in it, and the fact of the day.
    fn open_file(&mut self, k: usize, storage: &mut Storage, usb: &mut Usb) {
        self.open = Some(k);
        self.back.clear();
        self.page = None;
        self.view = View::Home;
        self.scroll = 0;
        self.thumbs.clear();
        self.fact = None;
        let f = &mut self.files[k];
        let Some(z) = f.zim.as_mut() else { return };
        let mut rd = ZimIo { io: LibIo { storage, usb }, src: &f.src };
        self.topic_articles = TOPICS.iter().map(|t| t.titles.iter().filter_map(|title| z.article(&mut rd, title).map(|e| (String::from(*title), e))).collect()).collect();
        let n: usize = self.topic_articles.iter().map(|t| t.len()).sum();
        kprintln!("discover: \"{}\": {} of the topics' articles", f.title, n);
        // The fact of the day: one of the topics' articles, a different one each day.
        let all: Vec<&(String, u32)> = self.topic_articles.iter().flatten().collect();
        if !all.is_empty() {
            let (y, m, d) = crate::rtc::date();
            let day = y as usize * 372 + m as usize * 31 + d as usize;
            let (title, e) = all[(day * 7919) % all.len()].clone();
            if let Some((_, html)) = z.content(&mut rd, e) {
                let doc = crate::html::parse(&String::from_utf8_lossy(&html));
                if let Some(text) = discover::fact(&doc) {
                    self.fact = Some((e, title, text));
                }
            }
        }
    }

    /// "Surprise me": an article picked at random.
    fn surprise(&mut self, storage: &mut Storage, usb: &mut Usb) {
        let Some(k) = self.open else { return };
        let seed = crate::cpu::now_us() ^ (crate::interrupts::TICKS.load(core::sync::atomic::Ordering::Relaxed) << 20);
        let f = &mut self.files[k];
        let Some(z) = f.zim.as_mut() else { return };
        let mut rd = ZimIo { io: LibIo { storage, usb }, src: &f.src };
        match z.random_article(&mut rd, seed) {
            Some(i) => {
                self.came_from = self.view_to_return();
                self.show(i, 0, None, storage, usb);
            }
            None => self.note = Some(String::from("Couldn't find an article to show")),
        }
    }

    /// Where an article opened from now should go back to.
    fn view_to_return(&self) -> View {
        match self.view {
            View::Article | View::Quiz => self.came_from,
            v => v,
        }
    }

    /// Show entry `i` (an article), scrolled to `scroll` or to an anchor.
    fn show(&mut self, i: u32, scroll: i32, anchor: Option<String>, storage: &mut Storage, usb: &mut Usb) -> bool {
        let Some(k) = self.open else { return false };
        // Another article: stop reading the last one aloud.
        if crate::speak::reading_for(crate::speak::DISCOVER) {
            crate::speak::stop();
        }
        let f = &mut self.files[k];
        let Some(z) = f.zim.as_mut() else { return false };
        let mut rd = ZimIo { io: LibIo { storage, usb }, src: &f.src };
        let Some((i, e)) = z.resolve(&mut rd, i) else { return false };
        let Kind::Blob { mime, .. } = e.kind else { return false };
        if !z.mime(mime).starts_with("text/html") {
            self.note = Some(String::from("That's not an article"));
            return false;
        }
        let Some((_, html)) = z.content(&mut rd, i) else {
            self.note = Some(String::from("That article can't be read"));
            return false;
        };
        let doc = crate::html::parse(&String::from_utf8_lossy(&html));
        let title = e.name();
        kprintln!("discover: \"{}\" ({} bytes)", title, html.len());
        if let Some(p) = self.page.take() {
            if p.entry != i && self.view == View::Article {
                self.back.push((p.entry, p.scroll));
                if self.back.len() > 100 {
                    self.back.remove(0);
                }
            }
        }
        self.progress.read(&title);
        self.pictures.clear();
        self.scaled.clear();
        self.note = None;
        self.quiz = None;
        self.view = View::Article;
        self.page = Some(Page { entry: i, title, path: format!("{}/{}", e.ns as char, e.url), laid: Laid::default(), doc, made_for: 0, scroll, goto_anchor: anchor, aloud: None });
        true
    }

    /// Follow a link on the page.
    fn follow(&mut self, href: &str, storage: &mut Storage, usb: &mut Usb) -> bool {
        if href.contains("://") || href.starts_with("mailto:") || href.starts_with("//") {
            self.note = Some(String::from("That link is to a website: Theos stays offline"));
            return true;
        }
        let (path, frag) = match href.split_once('#') {
            Some((p, f)) => (p, Some(String::from(f))),
            None => (href, None),
        };
        let Some(page) = &mut self.page else { return false };
        if path.is_empty() {
            page.goto_anchor = frag;
            return true;
        }
        let path = path.split('?').next().unwrap_or("");
        let full = join(dir_of(&page.path), path);
        let Some(k) = self.open else { return false };
        let f = &mut self.files[k];
        let Some(z) = f.zim.as_mut() else { return false };
        let mut rd = ZimIo { io: LibIo { storage, usb }, src: &f.src };
        let found = match full.split_once('/') {
            Some((ns, rest)) if ns.len() == 1 => z.find(&mut rd, ns.as_bytes()[0], rest),
            _ => None,
        }
        .or_else(|| {
            let ns = z.content_ns;
            z.find(&mut rd, ns, &full)
        });
        match found {
            Some(i) => {
                self.show(i, 0, frag, storage, usb);
            }
            None => self.note = Some(String::from("That article isn't in this file")),
        }
        true
    }

    /// A quiz on the article being read.
    fn start_quiz(&mut self) {
        let Some(p) = &self.page else { return };
        let seed = crate::cpu::now_us() ^ (p.entry as u64) << 32;
        // Its topic's other titles (or every topic's, for an article from elsewhere) for wrong
        // answers when the article has too few words of its own.
        let topic = TOPICS.iter().find(|t| t.titles.iter().any(|x| x.eq_ignore_ascii_case(&p.title)));
        let kin: Vec<&str> = match topic {
            Some(t) => t.titles.to_vec(),
            None => TOPICS.iter().flat_map(|t| t.titles.iter().copied()).collect(),
        };
        match discover::make_quiz(&p.doc, &p.title, seed, &kin) {
            Some(q) => {
                kprintln!("discover: a quiz on \"{}\", {} questions", p.title, q.questions.len());
                if crate::speak::reading_for(crate::speak::DISCOVER) {
                    crate::speak::stop();
                }
                self.quiz = Some(q);
                self.view = View::Quiz;
            }
            None => self.note = Some(String::from("This article is too short for a quiz: try another one")),
        }
    }

    /// Back: the article before, else wherever the articles were opened from.
    fn go_back(&mut self, storage: &mut Storage, usb: &mut Usb) {
        match self.view {
            View::Quiz => self.view = View::Article,
            View::Article => {
                if let Some((i, s)) = self.back.pop() {
                    let n = self.back.len();
                    self.page = None; // not put on the back list again
                    self.show(i, s, None, storage, usb);
                    self.back.truncate(n);
                } else {
                    if crate::speak::reading_for(crate::speak::DISCOVER) {
                        crate::speak::stop();
                    }
                    self.view = self.came_from;
                    self.page = None;
                }
            }
            View::Topic(_) | View::Stars => {
                self.view = View::Home;
                self.scroll = 0;
            }
            View::Home => {}
        }
    }

    fn go_home(&mut self) {
        if crate::speak::reading_for(crate::speak::DISCOVER) {
            crate::speak::stop();
        }
        self.view = View::Home;
        self.page = None;
        self.back.clear();
        self.scroll = 0;
    }

    // ---- pictures for the tiles and cards -----------------------------------------------------

    /// The pictures the view needs that aren't made yet.
    fn wanted(&self) -> Vec<(u32, bool)> {
        let mut want: Vec<(u32, bool)> = Vec::new();
        match self.view {
            View::Home => {
                if let Some((e, ..)) = &self.fact {
                    want.push((*e, true));
                }
                // Each topic's picture: its first article's, or the next one's that has one.
                for t in &self.topic_articles {
                    for (_, e) in t {
                        match self.thumbs.get(&(*e, false)) {
                            None => {
                                want.push((*e, false));
                                break;
                            }
                            Some(None) => continue,
                            Some(Some(_)) => break,
                        }
                    }
                }
            }
            View::Topic(k) => want.extend(self.topic_articles.get(k).into_iter().flatten().map(|(_, e)| (*e, false))),
            _ => {}
        }
        want.retain(|w| !self.thumbs.contains_key(w));
        want
    }

    /// An article's first picture, cut to a tile's (or the fact's) size.
    fn make_thumb(&mut self, e: u32, big: bool, storage: &mut Storage, usb: &mut Usb) -> Option<Image> {
        let f = &mut self.files[self.open?];
        let z = f.zim.as_mut()?;
        let mut rd = ZimIo { io: LibIo { storage, usb }, src: &f.src };
        let entry = z.entry(&mut rd, e)?;
        let (_, html) = z.content(&mut rd, e)?;
        let doc = crate::html::parse(&String::from_utf8_lossy(&html));
        let src = discover::first_picture(&doc)?;
        let full = join(dir_of(&format!("{}/{}", entry.ns as char, entry.url)), src.split('?').next().unwrap_or(""));
        let (ns, rest) = full.split_once('/')?;
        let i = z.find(&mut rd, *ns.as_bytes().first()?, rest)?;
        let (i, _) = z.resolve(&mut rd, i)?;
        let (_, bytes) = z.content(&mut rd, i)?;
        let (bw, bh) = if big { (FACT_W, FACT_H) } else { (PIC_W, PIC_H) };
        let (img, _) = crate::image::decode_preview(&bytes, bw as usize * 2, bh as usize * 2).ok()?;
        Some(cover(&img, bw, bh))
    }

    /// Now and then: a picture or two made, what's been read kept. (Redraw, more to do.)
    pub fn tick(&mut self, storage: &mut Storage, usb: &mut Usb) -> (bool, bool) {
        let mut redraw = false;
        if self.progress.changed {
            self.progress.changed = false;
            theos_app::write_own(Progress::FILE, self.progress.text().as_bytes());
        }
        let want = self.wanted();
        for &(e, big) in want.iter().take(2) {
            let t = self.make_thumb(e, big, storage, usb);
            self.thumbs.insert((e, big), t);
            redraw = true;
        }
        (redraw, want.len() > 2)
    }

    // ---- layout ---------------------------------------------------------------------------

    fn column(r: Rect) -> (i32, i32) {
        let w = (r.w - 80).clamp(240, 780);
        (r.x + (r.w - w) / 2, w)
    }
    fn area(r: Rect) -> Rect {
        Rect::new(r.x, r.y + BAR, r.w, r.h - BAR)
    }
    /// The home page's, a topic's and the stars' width.
    fn wide(r: Rect) -> (i32, i32) {
        let w = (r.w - 48).min(1100);
        (r.x + (r.w - w) / 2, w)
    }
    fn back_btn(r: Rect) -> Rect {
        Rect::new(r.x + 12, r.y + 12, 40, 32)
    }
    fn home_btn(r: Rect) -> Rect {
        Rect::new(r.x + 58, r.y + 12, 70, 32)
    }
    fn files_btn(r: Rect) -> Rect {
        Rect::new(r.x + r.w - 12 - 96, r.y + 12, 96, 32)
    }
    fn stars_btn(r: Rect) -> Rect {
        Rect::new(r.x + r.w - 12 - 96 - 8 - 92, r.y + 12, 92, 32)
    }
    fn aloud_btn(r: Rect) -> Rect {
        Rect::new(Self::stars_btn(r).x - 8 - 120, r.y + 12, 120, 32)
    }
    fn quiz_btn(r: Rect) -> Rect {
        Rect::new(Self::aloud_btn(r).x - 8 - 96, r.y + 12, 96, 32)
    }
    fn search_box(&self, r: Rect) -> Rect {
        let left = Self::home_btn(r).x + Self::home_btn(r).w + 12;
        let right = if self.view == View::Article { Self::quiz_btn(r).x } else { Self::stars_btn(r).x } - 12;
        let w = (right - left).clamp(120, 520);
        Rect::new(left + ((right - left) - w) / 2, r.y + 12, w, 32)
    }
    fn results_box(&self, r: Rect) -> Rect {
        let s = self.search_box(r);
        Rect::new(s.x, s.y + s.h + 4, s.w, self.results.len() as i32 * ROW + 8)
    }

    /// The tiles (or cards) across, in a width.
    fn columns(w: i32) -> i32 {
        ((w + 16) / (TILE_W + 16)).max(1)
    }

    /// Where the home page's parts are: the fact's card, and the first tile's top.
    fn home_places(&self, r: Rect) -> (Option<Rect>, i32) {
        let (x, w) = Self::wide(r);
        let area = Self::area(r);
        let mut y = area.y + 20 + 50 - self.scroll;
        let card = self.fact.as_ref().map(|_| {
            let c = Rect::new(x, y, w, FACT_H + 24);
            y += c.h + 24;
            c
        });
        (card, y + 40)
    }

    fn tile(&self, r: Rect, top: i32, k: usize) -> Rect {
        let (x, w) = Self::wide(r);
        let cols = Self::columns(w);
        let span = cols * TILE_W + (cols - 1) * 16;
        let x0 = x + (w - span) / 2;
        Rect::new(x0 + (k as i32 % cols) * (TILE_W + 16), top + (k as i32 / cols) * (TILE_H + 16), TILE_W, TILE_H)
    }

    fn read_more_btn(card: Rect) -> Rect {
        Rect::new(card.x + card.w - 16 - 130, card.y + card.h - 16 - 36, 130, 36)
    }

    /// A topic's first card's top.
    fn topic_top(&self, r: Rect) -> i32 {
        Self::area(r).y + 96 - self.scroll
    }

    fn ensure_layout(&mut self, r: Rect, storage: &mut Storage, usb: &mut Usb) {
        let (_, w) = Self::column(r);
        let ah = Self::area(r).h;
        let Some(p) = &mut self.page else { return };
        if p.made_for != w {
            // (Bigger letters than a grown-up's book: easier for a child.)
            let st = Style { px: 19, serif: false, width: w, max_image_h: (ah * 2 / 3).max(120), ink: INK, justify: false };
            // Only pictures that are in the file.
            let f = &mut self.files[self.open.unwrap_or(0)];
            let mut rd = ZimIo { io: LibIo { storage, usb }, src: &f.src };
            let mut z = f.zim.as_mut();
            let dir = String::from(dir_of(&p.path));
            let pictures = &mut self.pictures;
            let mut size_of = |src: &str| -> Option<(u32, u32)> {
                let full = join(&dir, src.split('?').next().unwrap_or(""));
                if let Some((_, img)) = pictures.iter().find(|(p, _)| *p == full) {
                    return img.as_ref().map(|i| (i.w as u32, i.h as u32));
                }
                let z = z.as_mut()?;
                let (ns, rest) = full.split_once('/')?;
                let i = z.find(&mut rd, *ns.as_bytes().first()?, rest)?;
                z.resolve(&mut rd, i)?;
                // There; its size is the tag's (Wikipedia's pictures all have one).
                Some((0, 0))
            };
            p.laid = crate::reader::layout(&p.doc, &st, &mut size_of);
            p.made_for = w;
            self.scaled.clear();
        }
        if let Some(a) = p.goto_anchor.take() {
            if let Some(y) = p.laid.anchor(&a) {
                p.scroll = y - 10;
            }
        }
        // (Room at the end for the quiz's button.)
        let max = (p.laid.height + 140 - ah).max(0);
        p.scroll = p.scroll.clamp(0, max);
    }

    /// The "Quiz me!" button at the end of an article.
    fn end_quiz_btn(&self, r: Rect) -> Option<Rect> {
        let p = self.page.as_ref()?;
        let (x0, w) = Self::column(r);
        let y = Self::area(r).y + 20 + p.laid.height + 30 - p.scroll;
        Some(Rect::new(x0 + (w - 260) / 2, y, 260, 52))
    }

    /// While reading aloud: keep the sentence being read on screen. True if it scrolled.
    pub fn follow_reading(&mut self) -> bool {
        let r = self.body;
        let Some(p) = &mut self.page else { return false };
        let Some(map) = &p.aloud else { return false };
        if !crate::speak::reading_for(crate::speak::DISCOVER) {
            p.aloud = None;
            return true;
        }
        let Some(st) = crate::speak::state() else { return false };
        let y = map.iter().rev().find(|(at, _)| *at <= st.start).map(|(_, y)| *y).unwrap_or(0);
        let h = Self::area(r).h;
        if y < p.scroll || y > p.scroll + h - 120 {
            p.scroll = (y - 40).max(0);
            return true;
        }
        false
    }

    pub fn scroll_info(&self, r: Rect) -> Option<(Rect, i32, i32)> {
        let a = Self::area(r);
        match self.view {
            View::Article => {
                let p = self.page.as_ref()?;
                let max = (p.laid.height + 140 - a.h).max(0);
                (max > 0).then_some((a, max, p.scroll))
            }
            View::Home | View::Topic(_) | View::Stars => {
                let max = (self.content_h - a.h).max(0);
                (max > 0).then_some((a, max, self.scroll))
            }
            View::Quiz => None,
        }
    }

    pub fn set_scroll(&mut self, v: i32) {
        match self.view {
            View::Article => {
                if let Some(p) = &mut self.page {
                    p.scroll = v.max(0);
                }
            }
            _ => self.scroll = v.max(0),
        }
    }

    // ---- drawing ---------------------------------------------------------------------------

    pub fn draw(&mut self, c: &mut Canvas, r: Rect, storage: &mut Storage, usb: &mut Usb) {
        self.body = r;
        c.fill_rect(r.x, r.y, r.w, r.h, PAPER);
        if self.open.is_none() {
            self.draw_list(c, r);
            return;
        }
        let area = Self::area(r);
        c.set_clip(area);
        match self.view {
            View::Home => self.draw_home(c, r),
            View::Topic(k) => self.draw_topic(c, r, k),
            View::Stars => self.draw_stars(c, r),
            View::Quiz => self.draw_quiz(c, r),
            View::Article => {
                self.ensure_layout(r, storage, usb);
                self.draw_article(c, r, storage, usb);
            }
        }
        c.reset_clip();
        self.draw_bar(c, r);
    }

    fn draw_article(&mut self, c: &mut Canvas, r: Rect, storage: &mut Storage, usb: &mut Usb) {
        let area = Self::area(r);
        let Some(p) = &self.page else { return };
        let (x0, _) = Self::column(r);
        let top = p.scroll;
        let k = self.open.unwrap();
        let f = &mut self.files[k];
        let path = p.path.clone();
        let pictures = &mut self.pictures;
        let scaled = &mut self.scaled;
        let mut rd = ZimIo { io: LibIo { storage, usb }, src: &f.src };
        let mut z = f.zim.as_mut();
        let mut pic = |c: &mut Canvas, src: &str, b: Rect| -> bool {
            let full_path = join(dir_of(&path), src.split('?').next().unwrap_or(""));
            let k = match scaled.iter().position(|(p, w, h, _)| *p == full_path && *w == b.w && *h == b.h) {
                Some(k) => k,
                None => {
                    if !pictures.iter().any(|(p, _)| *p == full_path) {
                        let img = z.as_mut().and_then(|z| {
                            let (ns, rest) = full_path.split_once('/')?;
                            let i = z.find(&mut rd, *ns.as_bytes().first()?, rest)?;
                            let (_, d) = z.content(&mut rd, i)?;
                            crate::image::decode(&d).ok()
                        });
                        pictures.push((full_path.clone(), img));
                    }
                    let Some(img) = pictures.iter().find(|(p, _)| *p == full_path).and_then(|(_, i)| i.as_ref()) else { return false };
                    scaled.push((full_path, b.w, b.h, img.shrink_to_fit(b.w.max(1) as usize, b.h.max(1) as usize)));
                    scaled.len() - 1
                }
            };
            let img = &scaled[k].3;
            c.draw_image(img, b.x + (b.w - img.w as i32) / 2, b.y + (b.h - img.h as i32) / 2);
            true
        };
        p.laid.draw(c, x0, area.y + 20, top, top + area.h, &mut pic);
        // At the end: the quiz.
        if let Some(b) = self.end_quiz_btn(r) {
            c.text_centered(b.x + b.w / 2, b.y - 30, "Read it all? See what you remember:", Size::Small, false, DIM);
            c.round_rect(b.x, b.y, b.w, b.h, 26, rgb(255, 196, 46));
            c.text_centered(b.x + b.w / 2, b.y + 14, "Quiz me!", Size::Medium, true, INK);
            star(c, b.x + 34, b.y + b.h / 2, 13, rgb(255, 255, 255), true);
            star(c, b.x + b.w - 34, b.y + b.h / 2, 13, rgb(255, 255, 255), true);
        }
    }

    fn draw_home(&mut self, c: &mut Canvas, r: Rect) {
        let area = Self::area(r);
        let (x, _) = Self::wide(r);
        let greeting = match self.progress.count() {
            0 => "What shall we discover today?",
            _ => "What shall we discover next?",
        };
        c.text(x, area.y + 20 - self.scroll, greeting, Size::Large, true, INK);
        let (card, top) = self.home_places(r);
        if let (Some(b), Some((e, title, text))) = (card, &self.fact) {
            c.shadow(b.x, b.y + 4, b.w, b.h, 16, 14, 40);
            c.round_rect(b.x, b.y, b.w, b.h, 16, rgb(255, 246, 214));
            let px = b.x + 12;
            match self.thumbs.get(&(*e, true)) {
                Some(Some(img)) => c.draw_image(img, px + (FACT_W - img.w as i32) / 2, b.y + 12 + (FACT_H - img.h as i32) / 2),
                _ => c.round_rect(px, b.y + 12, FACT_W, FACT_H, 10, rgb(246, 230, 180)),
            }
            let tx = px + FACT_W + 20;
            let tw = b.x + b.w - 16 - tx;
            if tw > 120 {
                c.text(tx, b.y + 16, "Did you know?", Size::Medium, true, rgb(196, 120, 10));
                c.text(tx, b.y + 46, &ellipsize(title, tw, Size::Medium, true), Size::Medium, true, INK);
                let lines = wrap(text, tw, Size::Small, false);
                for (i, l) in lines.iter().take(4).enumerate() {
                    let l = if i == 3 && lines.len() > 4 { format!("{}...", l) } else { l.clone() };
                    c.text(tx, b.y + 78 + i as i32 * 21, &l, Size::Small, false, INK);
                }
            }
            let rb = Self::read_more_btn(b);
            c.round_rect(rb.x, rb.y, rb.w, rb.h, 18, rgb(196, 120, 10));
            c.text_centered(rb.x + rb.w / 2, rb.y + 9, "Read more", Size::Small, true, rgb(255, 255, 255));
        }
        c.text(x, top - 36, "Choose a topic", Size::Medium, true, INK);
        for k in 0..=TOPICS.len() {
            let b = self.tile(r, top, k);
            if b.y > area.y + area.h || b.y + b.h < area.y {
                continue;
            }
            c.shadow(b.x, b.y + 3, b.w, b.h, 14, 10, 40);
            if k == TOPICS.len() {
                // The last: an article at random.
                let col = rgb(124, 92, 214);
                c.round_rect(b.x, b.y, b.w, b.h, 14, col);
                c.round_rect(b.x + 8, b.y + 8, PIC_W, PIC_H, 10, lighter(0x7C5CD6, 60));
                c.text_centered(b.x + b.w / 2, b.y + 36, "?", Size::Large, true, rgb(255, 255, 255));
                c.text_centered(b.x + b.w / 2, b.y + b.h - 38, "Surprise me!", Size::Medium, true, rgb(255, 255, 255));
                continue;
            }
            let t = &TOPICS[k];
            c.round_rect(b.x, b.y, b.w, b.h, 14, t.color);
            let face = self.topic_articles.get(k).into_iter().flatten().find_map(|(_, e)| match self.thumbs.get(&(*e, false)) {
                Some(Some(img)) => Some(Some(img)),
                Some(None) => None,
                None => Some(None),
            });
            match face {
                Some(Some(img)) => c.draw_image(img, b.x + 8 + (PIC_W - img.w as i32) / 2, b.y + 8 + (PIC_H - img.h as i32) / 2),
                _ => c.round_rect(b.x + 8, b.y + 8, PIC_W, PIC_H, 10, lighter(t.color, 70)),
            }
            c.text_centered(b.x + b.w / 2, b.y + b.h - 38, t.name, Size::Medium, true, rgb(255, 255, 255));
            // How many of its articles have been read.
            let arts = self.topic_articles.get(k).map(|a| a.as_slice()).unwrap_or(&[]);
            let read = arts.iter().filter(|(t, _)| self.progress.has_read(t)).count();
            if read > 0 {
                let label = format!("{}", read);
                let w = text_width(&label, Size::Small, true) + 34;
                c.round_rect(b.x + b.w - 8 - w, b.y + 14, w, 26, 13, rgb(255, 255, 255));
                star(c, b.x + b.w - 8 - w + 14, b.y + 27, 9, GOLD, true);
                c.text(b.x + b.w - 8 - w + 26, b.y + 18, &label, Size::Small, true, INK);
            }
        }
        let last = self.tile(r, top, TOPICS.len());
        self.content_h = last.y + last.h + 30 - (area.y - self.scroll);
    }

    fn draw_topic(&mut self, c: &mut Canvas, r: Rect, k: usize) {
        let area = Self::area(r);
        let t = &TOPICS[k];
        let (x, w) = Self::wide(r);
        let head = Rect::new(x, area.y + 16 - self.scroll, w, 64);
        c.round_rect(head.x, head.y, head.w, head.h, 16, t.color);
        c.text(head.x + 20, head.y + 14, t.name, Size::Large, true, rgb(255, 255, 255));
        let arts = self.topic_articles.get(k).map(|a| a.as_slice()).unwrap_or(&[]);
        let read = arts.iter().filter(|(t, _)| self.progress.has_read(t)).count();
        let line = if arts.is_empty() {
            String::from("This encyclopedia hasn't these articles: look them up instead")
        } else if read == 0 {
            format!("{} articles to discover", arts.len())
        } else {
            format!("You've read {} of {}", read, arts.len())
        };
        let lw = text_width(&line, Size::Small, true);
        c.text(head.x + head.w - 20 - lw, head.y + 24, &line, Size::Small, true, rgb(255, 255, 255));
        let top = self.topic_top(r);
        for (i, (title, e)) in arts.iter().enumerate() {
            let b = self.tile(r, top, i);
            if b.y > area.y + area.h || b.y + b.h < area.y {
                continue;
            }
            c.shadow(b.x, b.y + 3, b.w, b.h, 14, 10, 36);
            c.round_rect(b.x, b.y, b.w, b.h, 14, rgb(255, 255, 255));
            match self.thumbs.get(&(*e, false)) {
                Some(Some(img)) => c.draw_image(img, b.x + 8 + (PIC_W - img.w as i32) / 2, b.y + 8 + (PIC_H - img.h as i32) / 2),
                Some(None) => {
                    c.round_rect(b.x + 8, b.y + 8, PIC_W, PIC_H, 10, lighter(t.color, 150));
                    c.text_centered(b.x + b.w / 2, b.y + 50, &title[..title.char_indices().nth(1).map_or(title.len(), |(i, _)| i)], Size::Large, true, t.color);
                }
                None => c.round_rect(b.x + 8, b.y + 8, PIC_W, PIC_H, 10, lighter(t.color, 200)),
            }
            c.text_centered(b.x + b.w / 2, b.y + b.h - 40, &ellipsize(title, b.w - 16, Size::Small, true), Size::Small, true, INK);
            if self.progress.has_read(title) {
                // Read: its stars (outlines for those still to win).
                let won = self.progress.stars_for(title);
                for s in 0..3 {
                    star(c, b.x + b.w / 2 - 22 + s * 22, b.y + b.h - 13, 8, if s < won as i32 { GOLD } else { rgb(200, 204, 210) }, s < won as i32);
                }
            }
        }
        let n = arts.len().max(1);
        let last = self.tile(r, top, n - 1);
        self.content_h = last.y + last.h + 30 - (area.y - self.scroll);
    }

    /// The quiz's card, and its answer buttons.
    fn quiz_card(r: Rect) -> Rect {
        let a = Self::area(r);
        let w = (r.w - 48).min(760);
        Rect::new(r.x + (r.w - w) / 2, a.y + 20, w, a.h - 40)
    }
    fn answer_btn(r: Rect, k: usize) -> Rect {
        let c = Self::quiz_card(r);
        Rect::new(c.x + 40, c.y + 200 + k as i32 * 66, c.w - 80, 54)
    }
    /// "Read it to me": the question and its answers aloud.
    fn hear_btn(r: Rect) -> Rect {
        let c = Self::quiz_card(r);
        Rect::new(c.x + c.w - 32 - 150, c.y + 56, 150, 32)
    }
    fn next_btn(r: Rect) -> Rect {
        let c = Self::quiz_card(r);
        Rect::new(c.x + c.w - 40 - 220, c.y + 200 + 3 * 66 + 46, 220, 46)
    }
    /// The quiz's end: three buttons.
    fn end_btn(r: Rect, k: usize) -> Rect {
        let c = Self::quiz_card(r);
        let w = ((c.w - 80 - 32) / 3).min(220);
        let x0 = c.x + (c.w - (3 * w + 32)) / 2;
        Rect::new(x0 + k as i32 * (w + 16), c.y + 290, w, 48)
    }

    fn draw_quiz(&mut self, c: &mut Canvas, r: Rect) {
        let Some(q) = &self.quiz else { return };
        let card = Self::quiz_card(r);
        c.shadow(card.x, card.y + 4, card.w, card.h, 18, 16, 40);
        c.round_rect(card.x, card.y, card.w, card.h, 18, rgb(255, 255, 255));
        c.text(card.x + 32, card.y + 22, &ellipsize(&format!("Quiz: {}", q.title), card.w - 200, Size::Medium, true), Size::Medium, true, INK);
        // A star for each question: gold for one answered right.
        for s in 0..q.questions.len() {
            let done_right = s < q.at && s < q.score as usize;
            star(c, card.x + card.w - 40 - (q.questions.len() - 1 - s) as i32 * 34, card.y + 34, 13, if done_right { GOLD } else { rgb(210, 214, 220) }, done_right);
        }
        if q.done() {
            let n = q.score;
            let total = q.questions.len() as u32;
            c.text_centered(card.x + card.w / 2, card.y + 90, &format!("You got {} of {} right!", n, total), Size::Large, true, INK);
            for s in 0..total {
                let won = s < n;
                star(c, card.x + card.w / 2 - (total as i32 - 1) * 34 + s as i32 * 68, card.y + 180, 28, if won { GOLD } else { rgb(214, 218, 224) }, won);
            }
            let msg = match (n, total) {
                (n, t) if n == t => "Brilliant! You're a star.",
                (n, t) if n * 3 >= t * 2 => "Great work!",
                (0, _) => "Have another read, then try again.",
                _ => "Good try! Read it again and have another go.",
            };
            c.text_centered(card.x + card.w / 2, card.y + 228, msg, Size::Medium, false, DIM);
            for (k, label) in ["Try again", "Back to the article", "Choose a topic"].iter().enumerate() {
                let b = Self::end_btn(r, k);
                c.round_rect(b.x, b.y, b.w, b.h, 24, if k == 0 { crate::gfx::accent() } else { rgb(236, 238, 242) });
                c.text_centered(b.x + b.w / 2, b.y + 13, &ellipsize(label, b.w - 16, Size::Small, true), Size::Small, true, if k == 0 { rgb(255, 255, 255) } else { INK });
            }
            return;
        }
        let qn = &q.questions[q.at];
        c.text(card.x + 32, card.y + 62, &format!("Question {} of {}", q.at + 1, q.questions.len()), Size::Small, true, DIM);
        let hb = Self::hear_btn(r);
        c.round_rect(hb.x, hb.y, hb.w, hb.h, 16, rgb(236, 242, 252));
        c.text_centered(hb.x + hb.w / 2, hb.y + 7, if crate::speak::reading_for(crate::speak::DISCOVER) { "Stop" } else { "Read it to me" }, Size::Small, true, crate::gfx::accent());
        // The sentence, its gap filled in once answered.
        let gap = match q.chosen {
            Some(_) => qn.choices[qn.right].clone(),
            None => String::from("_______"),
        };
        let sentence = format!("{}{}{}", qn.before, gap, qn.after);
        for (i, l) in wrap(&sentence, card.w - 64, Size::Medium, false).iter().take(4).enumerate() {
            c.text(card.x + 32, card.y + 92 + i as i32 * 26, l, Size::Medium, false, INK);
        }
        let colors = [rgb(225, 238, 252), rgb(253, 236, 220), rgb(238, 230, 252)];
        for (k, choice) in qn.choices.iter().enumerate() {
            let b = Self::answer_btn(r, k);
            let (bg, fg) = match q.chosen {
                Some(_) if k == qn.right => (GOOD, rgb(255, 255, 255)),
                Some(ch) if ch == k => (BAD, rgb(255, 255, 255)),
                Some(_) => (rgb(244, 245, 247), rgb(170, 174, 180)),
                None => (colors[k], INK),
            };
            c.round_rect(b.x, b.y, b.w, b.h, 27, bg);
            c.text_centered(b.x + b.w / 2, b.y + 16, &ellipsize(choice, b.w - 40, Size::Medium, true), Size::Medium, true, fg);
        }
        if let Some(ch) = q.chosen {
            let (msg, col) = if ch == qn.right { (String::from("Yes! Well done."), GOOD) } else { (format!("Not quite: it's \"{}\".", qn.choices[qn.right]), BAD) };
            let nb = Self::next_btn(r);
            c.text(card.x + 40, nb.y + 12, &ellipsize(&msg, nb.x - card.x - 56, Size::Medium, true), Size::Medium, true, col);
            c.round_rect(nb.x, nb.y, nb.w, nb.h, 23, crate::gfx::accent());
            let label = if q.at + 1 < q.questions.len() { "Next question" } else { "See how I did" };
            c.text_centered(nb.x + nb.w / 2, nb.y + 13, label, Size::Small, true, rgb(255, 255, 255));
        }
    }

    fn draw_stars(&mut self, c: &mut Canvas, r: Rect) {
        let area = Self::area(r);
        let (x, w) = Self::wide(r);
        let mut y = area.y + 24 - self.scroll;
        star(c, x + 26, y + 22, 24, GOLD, true);
        let total = self.progress.total_stars();
        c.text(x + 62, y + 2, &format!("{} star{}", total, if total == 1 { "" } else { "s" }), Size::Large, true, INK);
        let n = self.progress.count();
        let sub = match n {
            0 => String::from("Read an article and take its quiz to win stars"),
            1 => String::from("You've discovered 1 article"),
            n => format!("You've discovered {} articles", n),
        };
        c.text(x + 62, y + 40, &sub, Size::Small, false, DIM);
        y += 92;
        c.text(x, y, "Topic by topic", Size::Medium, true, INK);
        y += 36;
        let bar_x = x + 190;
        let bar_w = (w - 190 - 120).max(80);
        for (k, t) in TOPICS.iter().enumerate() {
            let arts = self.topic_articles.get(k).map(|a| a.as_slice()).unwrap_or(&[]);
            if arts.is_empty() {
                continue;
            }
            let read = arts.iter().filter(|(t, _)| self.progress.has_read(t)).count();
            let won: u32 = arts.iter().map(|(t, _)| self.progress.stars_for(t) as u32).sum();
            c.text(x, y + 6, t.name, Size::Small, true, INK);
            c.round_rect(bar_x, y + 8, bar_w, 16, 8, rgb(234, 236, 240));
            let fill = (bar_w as usize * read / arts.len()) as i32;
            if fill > 0 {
                c.round_rect(bar_x, y + 8, fill.max(16), 16, 8, t.color);
            }
            c.text(bar_x + bar_w + 14, y + 6, &format!("{} of {}", read, arts.len()), Size::Small, false, DIM);
            if won > 0 {
                star(c, bar_x + bar_w + 84, y + 16, 8, GOLD, true);
                c.text(bar_x + bar_w + 96, y + 6, &format!("{}", won), Size::Small, true, INK);
            }
            y += 34;
        }
        let recent = self.progress.recent(8);
        if !recent.is_empty() {
            y += 18;
            c.text(x, y, "Lately", Size::Medium, true, INK);
            y += 34;
            for t in &recent {
                c.text(x, y, &ellipsize(t, w - 120, Size::Small, false), Size::Small, false, INK);
                let won = self.progress.stars_for(t);
                for s in 0..won as i32 {
                    star(c, x + w - 80 + s * 22, y + 9, 8, GOLD, true);
                }
                y += 28;
            }
        }
        self.content_h = y + 30 - (area.y - self.scroll);
    }

    fn draw_bar(&self, c: &mut Canvas, r: Rect) {
        c.fill_rect(r.x, r.y, r.w, BAR, rgb(255, 255, 255));
        c.fill_rect(r.x, r.y + BAR - 1, r.w, 1, rgb(232, 226, 212));
        let btn = |c: &mut Canvas, b: Rect, label: &str, on: bool| {
            c.round_rect(b.x, b.y, b.w, b.h, 16, rgb(240, 238, 232));
            c.text_centered(b.x + b.w / 2, b.y + 7, label, Size::Small, true, if on { INK } else { rgb(180, 184, 190) });
        };
        let can_go_back = self.view != View::Home;
        btn(c, Self::back_btn(r), "<", can_go_back);
        btn(c, Self::home_btn(r), "Home", true);
        btn(c, Self::files_btn(r), if self.list_useful() { "Libraries" } else { "About" }, true);
        // My stars.
        let sb = Self::stars_btn(r);
        c.round_rect(sb.x, sb.y, sb.w, sb.h, 16, rgb(255, 240, 196));
        star(c, sb.x + 20, sb.y + 16, 10, GOLD, true);
        c.text(sb.x + 36, sb.y + 7, &format!("{}", self.progress.total_stars()), Size::Small, true, INK);
        if self.view == View::Article {
            if let Some(p) = &self.page {
                btn(c, Self::aloud_btn(r), if p.aloud.is_some() { "Stop reading" } else { "Read aloud" }, true);
            }
            let qb = Self::quiz_btn(r);
            c.round_rect(qb.x, qb.y, qb.w, qb.h, 16, rgb(255, 196, 46));
            c.text_centered(qb.x + qb.w / 2, qb.y + 7, "Quiz me", Size::Small, true, INK);
        }
        let s = self.search_box(r);
        if self.search_focus {
            self.search.draw(c, s);
        } else {
            c.round_rect(s.x, s.y, s.w, s.h, 16, rgb(255, 255, 255));
            c.outline_rect(s.x + 8, s.y, s.w - 16, 1, rgb(226, 222, 210));
            c.outline_rect(s.x + 8, s.y + s.h - 1, s.w - 16, 1, rgb(226, 222, 210));
            let t = if self.search.text.is_empty() { "What do you want to learn about?" } else { self.search.text.as_str() };
            c.text(s.x + 16, s.y + 8, &ellipsize(t, s.w - 32, Size::Small, false), Size::Small, false, if self.search.text.is_empty() { rgb(150, 154, 160) } else { INK });
        }
        if let Some(n) = &self.note {
            let w = text_width(n, Size::Small, false) + 32;
            c.round_rect(r.x + (r.w - w) / 2, r.y + r.h - 52, w, 36, 18, rgb(50, 54, 62));
            c.text_centered(r.x + r.w / 2, r.y + r.h - 43, n, Size::Small, false, rgb(255, 255, 255));
        }
        if self.search_focus && !self.results.is_empty() {
            let b = self.results_box(r);
            c.shadow(b.x, b.y + 4, b.w, b.h, 10, 16, 80);
            c.round_rect(b.x, b.y, b.w, b.h, 10, rgb(255, 255, 255));
            for (k, (_, t)) in self.results.iter().enumerate() {
                let y = b.y + 4 + k as i32 * ROW;
                if k == self.sel {
                    c.round_rect(b.x + 4, y, b.w - 8, ROW, 6, rgb(232, 241, 252));
                }
                c.text(b.x + 16, y + 8, &ellipsize(t, b.w - 32, Size::Small, false), Size::Small, false, INK);
            }
        }
    }

    fn draw_list(&self, c: &mut Canvas, r: Rect) {
        c.text(r.x + 24, r.y + 20, "Discover", Size::Large, true, INK);
        if self.files.is_empty() {
            let x = r.x + 40;
            let mut y = r.y + 96;
            c.text(x, y, "Learn about anything, without the internet", Size::Medium, true, INK);
            y += 44;
            for l in [
                "Discover reads an encyclopedia kept on this computer. For children, the best is Vikidia",
                "(written for 8 to 13 year olds), or Simple English Wikipedia. To get one:",
                "",
                "1.  On a computer with the internet, go to  library.kiwix.org  and look for Vikidia, or",
                "     \"Wikipedia (simple English)\". The \"maxi\" files have the pictures.",
                "2.  Save the .zim file onto a USB drive (exFAT or NTFS for files over 4 GB).",
                "3.  Plug the drive in here, or copy the file into a folder called Encyclopedia in",
                "     Theos storage with Files.",
                "",
                "The whole of Wikipedia, Wiktionary and many more come the same way.",
            ] {
                c.text(x, y, l, Size::Small, false, DIM);
                y += 28;
            }
            return;
        }
        match &self.note {
            Some(n) => c.text(r.x + 24, r.y + 64, &ellipsize(n, r.w - 48, Size::Small, true), Size::Small, true, crate::gfx::accent()),
            None => c.text(r.x + 24, r.y + 64, "Choose one to open. One on a USB drive can be kept on this computer, or bring a newer edition up to date.", Size::Small, false, DIM),
        };
        for (k, f) in self.files.iter().enumerate() {
            let b = self.file_row(r, k);
            if b.y + b.h < r.y + 90 || b.y > r.y + r.h {
                continue;
            }
            c.round_rect(b.x, b.y, b.w, b.h, 10, rgb(246, 244, 238));
            c.text(b.x + 18, b.y + 12, &ellipsize(&f.title, b.w - 160, Size::Small, true), Size::Small, true, INK);
            let sub = match f.problem {
                Some(p) => String::from(p),
                None => format!("{}   \u{b7}   {}", f.about, f.name),
            };
            let keep = self.keep_choice(k);
            let room = if keep.is_some() { 260 } else { 160 };
            c.text(b.x + 18, b.y + 38, &ellipsize(&sub, b.w - room, Size::Small, false), Size::Small, false, DIM);
            let s = size_text(f.size);
            let where_ = if matches!(f.src, Source::Usb { .. }) { format!("{} on USB", s) } else { s };
            c.text(b.x + b.w - 18 - text_width(&where_, Size::Small, false), b.y + 10, &where_, Size::Small, false, DIM);
            if let Some((words, _)) = keep {
                let kb = Self::keep_btn(b);
                let on = words != "Copying...";
                c.round_rect(kb.x, kb.y, kb.w, kb.h, 8, if on { crate::gfx::accent() } else { rgb(226, 230, 236) });
                c.text_centered(kb.x + kb.w / 2, kb.y + 4, words, Size::Small, true, if on { rgb(255, 255, 255) } else { DIM });
            }
        }
    }

    /// What can be done with file `k` if it's on a USB drive: kept on the computer, or (a
    /// newer edition of an encyclopedia that's in Theos storage) put in place of the old one;
    /// the button's words and the file it replaces. None: nothing (not on USB, or the computer
    /// has this edition or a newer one).
    fn keep_choice(&self, k: usize) -> Option<(&'static str, String)> {
        let f = self.files.get(k)?;
        if !matches!(f.src, Source::Usb { .. }) || f.path.is_empty() {
            return None;
        }
        if self.asked.contains(&f.name) {
            return Some(("Copying...", String::new()));
        }
        let (base, date) = edition(&f.name);
        let mut older = None;
        for g in self.files.iter().filter(|g| matches!(g.src, Source::Library { .. })) {
            let (b2, d2) = edition(&g.name);
            if b2 != base {
                continue;
            }
            if d2 >= date {
                return None;
            }
            older = storage_path(&g.src);
        }
        Some(match older {
            Some(old) => ("Update", old),
            None => ("Keep on this computer", String::new()),
        })
    }

    fn keep_btn(row: Rect) -> Rect {
        Rect::new(row.x + row.w - 18 - 200, row.y + 32, 200, 28)
    }

    /// Whether the list of files is worth going back to (several, or one on a USB drive that
    /// can be kept).
    fn list_useful(&self) -> bool {
        self.files.len() > 1 || (0..self.files.len()).any(|k| self.keep_choice(k).is_some())
    }

    fn file_row(&self, r: Rect, k: usize) -> Rect {
        Rect::new(r.x + 24, r.y + 96 + k as i32 * 76 - self.list_scroll, (r.w - 48).min(900), 66)
    }

    // ---- input ---------------------------------------------------------------------------

    /// Start a search for these words (from the Applications menu's search): the box holds
    /// them and shows what was found, ready to pick from.
    pub fn look_up(&mut self, text: &str, storage: &mut Storage, usb: &mut Usb) {
        if self.open.is_none() {
            return;
        }
        self.search = TextField::any(text, 80, false);
        self.search_focus = true;
        self.run_search(storage, usb);
    }

    fn run_search(&mut self, storage: &mut Storage, usb: &mut Usb) {
        self.results.clear();
        self.sel = 0;
        let Some(k) = self.open else { return };
        let f = &mut self.files[k];
        let Some(z) = f.zim.as_mut() else { return };
        let mut rd = ZimIo { io: LibIo { storage, usb }, src: &f.src };
        self.results = z.search(&mut rd, &self.search.text, 10);
    }

    fn pick(&mut self, n: usize, storage: &mut Storage, usb: &mut Usb) -> WikiAction {
        if let Some((i, _)) = self.results.get(n).cloned() {
            self.search_focus = false;
            self.search = TextField::any("", 80, false);
            self.results.clear();
            self.came_from = self.view_to_return();
            self.show(i, 0, None, storage, usb);
        }
        WikiAction::Redraw
    }

    pub fn on_press(&mut self, x: i32, y: i32, r: Rect, storage: &mut Storage, usb: &mut Usb) -> WikiAction {
        self.note = None;
        if self.open.is_none() {
            for k in 0..self.files.len() {
                let row = self.file_row(r, k);
                if y > r.y + 90 && Self::keep_btn(row).contains(x, y) {
                    if let Some((words, replaces)) = self.keep_choice(k) {
                        if words != "Copying..." {
                            let f = &self.files[k];
                            let to = format!("Encyclopedia/{}", f.name);
                            if theos_app::keep_from_usb(&f.path, f.size, &to, &replaces) {
                                self.asked.push(f.name.clone());
                                self.note = Some(String::from(if replaces.is_empty() {
                                    "Copying it onto the computer in the background: leave the USB drive plugged in"
                                } else {
                                    "Copying the new edition in the background; the old one goes once it's whole"
                                }));
                            } else {
                                self.note = Some(String::from("It can't be kept: this computer has no Theos storage"));
                            }
                        }
                        return WikiAction::Redraw;
                    }
                }
                if row.contains(x, y) && y > r.y + 90 && self.files[k].zim.is_some() {
                    self.open_file(k, storage, usb);
                    return WikiAction::Redraw;
                }
            }
            return WikiAction::None;
        }
        if self.search_focus && !self.results.is_empty() {
            let b = self.results_box(r);
            if b.contains(x, y) {
                let n = ((y - b.y - 4) / ROW).max(0) as usize;
                return self.pick(n, storage, usb);
            }
        }
        let was = self.search_focus;
        self.search_focus = self.search_box(r).contains(x, y);
        if self.search_focus {
            return WikiAction::Redraw;
        }
        if Self::back_btn(r).contains(x, y) {
            self.go_back(storage, usb);
            return WikiAction::Redraw;
        }
        if Self::home_btn(r).contains(x, y) {
            self.go_home();
            return WikiAction::Redraw;
        }
        if Self::stars_btn(r).contains(x, y) {
            if crate::speak::reading_for(crate::speak::DISCOVER) {
                crate::speak::stop();
            }
            if matches!(self.view, View::Home | View::Topic(_)) {
                self.came_from = self.view;
            }
            self.view = View::Stars;
            self.scroll = 0;
            return WikiAction::Redraw;
        }
        if Self::files_btn(r).contains(x, y) {
            if self.list_useful() {
                self.open = None;
                self.page = None;
                self.back.clear();
            } else if let Some(f) = self.open.and_then(|k| self.files.get(k)) {
                self.note = Some(format!("{}: {} ({})", f.title, if f.about.is_empty() { f.name.as_str() } else { f.about.as_str() }, size_text(f.size)));
            }
            return WikiAction::Redraw;
        }
        let area = Self::area(r);
        match self.view {
            View::Article => {
                if Self::quiz_btn(r).contains(x, y) || self.end_quiz_btn(r).is_some_and(|b| b.contains(x, y) && area.contains(x, y)) {
                    self.start_quiz();
                    return WikiAction::Redraw;
                }
                if Self::aloud_btn(r).contains(x, y) {
                    if let Some(p) = &mut self.page {
                        if p.aloud.take().is_some() {
                            crate::speak::stop();
                        } else {
                            // From the top of what's on screen to the end of the article.
                            let (text, map) = p.laid.text_from(p.scroll);
                            crate::speak::say(crate::speak::DISCOVER, &text);
                            p.aloud = crate::speak::reading_for(crate::speak::DISCOVER).then_some(map);
                        }
                    }
                    return WikiAction::Redraw;
                }
                if let Some(p) = &self.page {
                    if area.contains(x, y) {
                        let (x0, _) = Self::column(r);
                        if let Some(href) = p.laid.link_at(x - x0, y - area.y - 20 + p.scroll) {
                            self.follow(&href, storage, usb);
                            return WikiAction::Redraw;
                        }
                    }
                }
            }
            View::Home if area.contains(x, y) => {
                let (card, top) = self.home_places(r);
                if let (Some(b), Some((e, ..))) = (card, &self.fact) {
                    if b.contains(x, y) {
                        let e = *e;
                        self.came_from = View::Home;
                        self.show(e, 0, None, storage, usb);
                        return WikiAction::Redraw;
                    }
                }
                for k in 0..=TOPICS.len() {
                    if self.tile(r, top, k).contains(x, y) {
                        if k == TOPICS.len() {
                            self.surprise(storage, usb);
                        } else {
                            self.view = View::Topic(k);
                            self.scroll = 0;
                        }
                        return WikiAction::Redraw;
                    }
                }
            }
            View::Topic(k) if area.contains(x, y) => {
                let top = self.topic_top(r);
                let arts = self.topic_articles.get(k).cloned().unwrap_or_default();
                for (i, (_, e)) in arts.iter().enumerate() {
                    if self.tile(r, top, i).contains(x, y) {
                        self.came_from = View::Topic(k);
                        self.show(*e, 0, None, storage, usb);
                        return WikiAction::Redraw;
                    }
                }
            }
            View::Quiz => return self.quiz_press(x, y, r, storage, usb),
            _ => {}
        }
        if was { WikiAction::Redraw } else { WikiAction::None }
    }

    fn quiz_press(&mut self, x: i32, y: i32, r: Rect, storage: &mut Storage, usb: &mut Usb) -> WikiAction {
        let Some(q) = &mut self.quiz else { return WikiAction::None };
        if q.done() {
            for k in 0..3 {
                if Self::end_btn(r, k).contains(x, y) {
                    match k {
                        0 => self.start_quiz(),
                        1 => self.view = View::Article,
                        _ => {
                            let to = match self.came_from {
                                View::Topic(t) => View::Topic(t),
                                _ => View::Home,
                            };
                            self.go_home();
                            self.view = to;
                        }
                    }
                    let _ = (storage, usb);
                    return WikiAction::Redraw;
                }
            }
            return WikiAction::None;
        }
        if Self::hear_btn(r).contains(x, y) {
            if crate::speak::reading_for(crate::speak::DISCOVER) {
                crate::speak::stop();
            } else {
                let qn = &q.questions[q.at];
                let gap = if q.chosen.is_some() { qn.choices[qn.right].clone() } else { String::from("blank") };
                let mut say = format!("{}{}{}", qn.before, gap, qn.after);
                if q.chosen.is_none() {
                    let c = &qn.choices;
                    say.push_str(&format!(" Is it: {}, {}, or {}?", c[0], c[1], c[2]));
                }
                crate::speak::say(crate::speak::DISCOVER, &say);
            }
            return WikiAction::Redraw;
        }
        match q.chosen {
            None => {
                for k in 0..q.questions[q.at].choices.len() {
                    if Self::answer_btn(r, k).contains(x, y) {
                        q.chosen = Some(k);
                        if k == q.questions[q.at].right {
                            q.score += 1;
                        }
                        return WikiAction::Redraw;
                    }
                }
            }
            Some(_) => {
                if Self::next_btn(r).contains(x, y) {
                    q.at += 1;
                    q.chosen = None;
                    if q.done() {
                        let (title, score) = (q.title.clone(), q.score);
                        kprintln!("discover: quiz on \"{}\": {} of {}", title, score, q.questions.len());
                        self.progress.won(&title, score as u8);
                    }
                    return WikiAction::Redraw;
                }
            }
        }
        WikiAction::None
    }

    pub fn on_wheel(&mut self, delta: i8, r: Rect) -> bool {
        if self.open.is_none() {
            let max = (self.files.len() as i32 * 76 + 120 - r.h).max(0);
            self.list_scroll = (self.list_scroll + delta as i32 * 76).clamp(0, max);
            return true;
        }
        match self.view {
            View::Article => match &mut self.page {
                Some(p) => {
                    p.scroll = (p.scroll + delta as i32 * 90).max(0);
                    true
                }
                None => false,
            },
            View::Quiz => false,
            _ => {
                let max = (self.content_h - Self::area(r).h).max(0);
                self.scroll = (self.scroll + delta as i32 * 90).clamp(0, max);
                true
            }
        }
    }

    pub fn on_key(&mut self, sc: u8, storage: &mut Storage, usb: &mut Usb) -> Option<WikiAction> {
        if self.open.is_none() {
            return None;
        }
        if self.search_focus {
            if sc & 0x80 != 0 && sc != 0xE0 {
                // (The box must hear Shift being let go, or everything after a capital
                // letter comes out in capitals.)
                if matches!(sc, 0xAA | 0xB6) {
                    let _ = self.search.on_key(sc);
                }
                return Some(WikiAction::None);
            }
            match sc {
                0x48 if !self.results.is_empty() => {
                    self.sel = self.sel.saturating_sub(1);
                    return Some(WikiAction::Redraw);
                }
                0x50 if !self.results.is_empty() => {
                    self.sel = (self.sel + 1).min(self.results.len() - 1);
                    return Some(WikiAction::Redraw);
                }
                _ => {}
            }
            return Some(match self.search.on_key(sc) {
                TextEvent::Changed => {
                    self.run_search(storage, usb);
                    WikiAction::Redraw
                }
                TextEvent::Submit => {
                    let n = self.sel;
                    self.pick(n, storage, usb)
                }
                TextEvent::Cancel => {
                    self.search_focus = false;
                    self.results.clear();
                    WikiAction::Redraw
                }
                TextEvent::None => WikiAction::None,
            });
        }
        if sc & 0x80 != 0 {
            return Some(WikiAction::None);
        }
        // A quiz: 1, 2 or 3 to answer, Enter or Space for the next question.
        if self.view == View::Quiz {
            let q = self.quiz.as_mut()?;
            if q.done() {
                return None;
            }
            match sc {
                0x02..=0x04 if q.chosen.is_none() => {
                    let k = (sc - 0x02) as usize;
                    if k < q.questions[q.at].choices.len() {
                        q.chosen = Some(k);
                        if k == q.questions[q.at].right {
                            q.score += 1;
                        }
                    }
                    return Some(WikiAction::Redraw);
                }
                0x1C | 0x39 if q.chosen.is_some() => {
                    let r = self.body;
                    let nb = Self::next_btn(r);
                    return Some(self.quiz_press(nb.x + 1, nb.y + 1, r, storage, usb));
                }
                0x0E => {
                    self.view = View::Article;
                    return Some(WikiAction::Redraw);
                }
                _ => return None,
            }
        }
        if sc == 0x0E {
            // Backspace: back.
            self.go_back(storage, usb);
            return Some(WikiAction::Redraw);
        }
        // Typing a letter anywhere starts a search.
        if matches!(sc, 0x10..=0x19 | 0x1E..=0x26 | 0x2C..=0x32) {
            self.search_focus = true;
            self.search = TextField::any("", 80, false);
            let _ = self.search.on_key(sc);
            self.run_search(storage, usb);
            return Some(WikiAction::Redraw);
        }
        let page_h = Self::area(self.body).h - 60;
        let scroll = match self.view {
            View::Article => &mut self.page.as_mut()?.scroll,
            _ => &mut self.scroll,
        };
        let d = match sc {
            0x48 => -60,
            0x50 => 60,
            0x49 => -page_h,
            0x51 | 0x39 => page_h,
            0x47 => -*scroll,
            0x4F => i32::MAX / 2,
            _ => return None,
        };
        *scroll = (*scroll + d).max(0);
        if self.view != View::Article {
            let max = (self.content_h - Self::area(self.body).h).max(0);
            self.scroll = self.scroll.min(max);
        }
        Some(WikiAction::Redraw)
    }
}

// ---- drawing helpers ----------------------------------------------------------------------------------

/// A five-pointed star, filled (or its outline, for one not yet won).
pub fn star(c: &mut Canvas, cx: i32, cy: i32, r: i32, color: u32, filled: bool) {
    let pts: Vec<(i32, i32)> = (0..10)
        .map(|k| {
            let a = core::f32::consts::PI * (k as f32 / 5.0) - core::f32::consts::FRAC_PI_2;
            let rr = if k % 2 == 0 { r as f32 } else { r as f32 * 0.42 };
            (cx + (libm::cosf(a) * rr) as i32, cy + (libm::sinf(a) * rr) as i32)
        })
        .collect();
    if filled {
        for k in 0..10 {
            c.triangle([(cx, cy), pts[k], pts[(k + 1) % 10]], color);
        }
    } else {
        for k in 0..10 {
            let (a, b) = (pts[k], pts[(k + 1) % 10]);
            c.line_thick(a.0, a.1, b.0, b.1, 2, color);
        }
    }
}

/// Text broken into lines that fit `w` pixels, at a size.
pub fn wrap(text: &str, w: i32, size: Size, bold: bool) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let t = if cur.is_empty() { word.to_string() } else { format!("{} {}", cur, word) };
        if text_width(&t, size, bold) <= w || cur.is_empty() {
            cur = t;
        } else {
            lines.push(core::mem::replace(&mut cur, word.to_string()));
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// A colour a little lighter (`k` of 255 towards white).
pub fn lighter(c: u32, k: u32) -> u32 {
    let ch = |s: u32| {
        let v = (c >> s) & 255;
        v + (255 - v) * k / 255
    };
    ch(16) << 16 | ch(8) << 8 | ch(0)
}
