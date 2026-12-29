//! The PDF app: view PDFs (page thumbnails, zoom, scrolling), add text, draw, highlight and
//! sign, turn/move/delete pages, add pages from other PDFs or photos, save and print.
//! "PDF from photos" starts a new PDF from pictures.
//!
//! The window's frame (its buttons, on as many lines as the window's width needs; the line of
//! words at the bottom; the strip of small pages; the box a signature is written in) and what
//! a press lands on are its part's in Bravo (`pdfui.bravo`, carried by this program:
//! `pdfpart.rs`), since 29 December 2026; and since that evening where the pages and their small
//! pictures are, how far down them the window is after the wheel, a key or a page gone to,
//! and what each key comes to; and, later that night, what a press on a page begins, which
//! of the things added to a page a place is on and the box round one, what a key types into
//! words, a highlight's colour, and a signature taken from its box and put on a page. What's
//! here draws the pages, their small pictures and a signature as it's written, where the
//! part says they go, and does to the file what the part says a press, a drag or a key
//! comes to.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::docshell::{DocEditor, EdAction, Kind, DIM};
use crate::gfx::{rgb, text_width, Canvas, Rect, Size};
use crate::keys::{Key, Keys};
use crate::parts::Val;
use crate::pdf::edit::{self, Overlay, PageSrc, Photo};
use crate::pdf::file::PdfFile;
use crate::pdf::render::{self, PdfDoc, M};
use crate::pdfuifacts as told;
use crate::print::Paper;

const ACCENT: u32 = rgb(200, 40, 40);
const PICK_PDF: u8 = 1;
const PICK_PHOTOS: u8 = 2;

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::pdfpart::ask_window(function, args, &mut crate::strokes::Measures::of("pdf"))
}

crate::strokes::is_stroke!(told::Stroke);

fn rect(r: Rect) -> told::Rect {
    told::Rect { x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64 }
}

fn unrect(r: &told::Rect) -> Rect {
    Rect::new(r.x as i32, r.y as i32, r.wide as i32, r.tall as i32)
}

/// How wide the window's letters are just now (they change with the settings' thicker
/// letters): what the part laid out for one width isn't right for another.
fn letters() -> i32 {
    text_width("Delete page", Size::Small, true)
}

/// Where everything lies for a view, as the window's part says (`laid`): how big the pages
/// are shown (dots to a point), where each page is in the window, and each small page.
struct Laid {
    zoom: f32,
    pages: Vec<Rect>,
    small: Vec<Rect>,
}

/// Something added to a page, as the part takes it: its kind (1 words, 2 a line drawn, 3 a
/// highlight) and what that kind has.
fn added_of(o: &Overlay) -> told::Added {
    match o {
        Overlay::Text { x, y, size, text, .. } => told::Added { kind: 1, a: *x as f64, b: *y as f64, size: *size as f64, words: text.clone(), ..Default::default() },
        Overlay::Ink { strokes, width, .. } => told::Added { kind: 2, size: *width as f64, points: strokes.iter().flatten().flat_map(|&(x, y)| [x as f64, y as f64]).collect(), ..Default::default() },
        Overlay::Highlight { x0, y0, x1, y1, .. } => told::Added { kind: 3, a: *x0 as f64, b: *y0 as f64, c: *x1 as f64, d: *y1 as f64, ..Default::default() },
    }
}

/// Lines of points as the part gave them (each x, y, x, y...).
fn lines_of(v: &Val) -> Vec<Vec<(f32, f32)>> {
    v.items().iter().map(|l| l.items().chunks_exact(2).map(|p| (p[0].number() as f32, p[1].number() as f32)).collect()).collect()
}

/// A key's name, as the part hears of it (as an app in Bravo does; None: one it has no
/// name for).
fn key_name(key: Key) -> Option<String> {
    Some(match key {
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
        _ => return None,
    })
}

fn icon(c: &mut Canvas, x: i32, y: i32) {
    c.round_rect(x, y, 26, 28, 4, ACCENT);
    c.text_centered(x + 13, y + 7, "PDF", Size::Small, true, rgb(255, 255, 255));
}

pub static KIND: Kind = Kind {
    app: "PDF",
    list_title: "PDF files",
    new_label: "New empty PDF",
    exts: crate::docapps::PDF,
    save_ext: "pdf",
    keeps: crate::docapps::PDF,
    accent: ACCENT,
    empty: ["No PDF files yet.", "Plug in a USB drive that has PDFs, or make one from photos."],
    extra: &[("PDF from photos", PICK_PHOTOS, &crate::image::PHOTO_EXTS, "Choose photos for the PDF")],
    icon,
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Src {
    Pdf(usize, usize),
    Photo(usize),
    /// A blank sheet of Letter paper, upright or (true) on its side.
    Blank(bool),
}

#[derive(Clone)]
struct PageItem {
    src: Src,
    rotate: i32,
    overlays: Vec<Overlay>,
    /// Changes when the overlays do (for the drawing cache).
    ver: u32,
}

/// (In the part's order: its number for a tool is one more.)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Select,
    Text,
    Draw,
    Highlight,
    Sign,
}

const COLORS: [u32; 5] = [rgb(20, 20, 20), rgb(30, 60, 170), rgb(200, 30, 30), rgb(20, 130, 60), rgb(255, 220, 0)];

enum Drag {
    Ink { page: usize, pts: Vec<(f32, f32)> },
    Box { page: usize, a: (f32, f32), b: (f32, f32) },
    Move { page: usize, idx: usize, last: (f32, f32) },
}

struct SigPad {
    strokes: Vec<Vec<(i32, i32)>>,
    drawing: bool,
}

pub struct PdfEd {
    docs: Vec<Rc<PdfDoc>>,
    photos: Vec<Photo>,
    pages: Vec<PageItem>,
    undo: Vec<Vec<PageItem>>,
    cache: RefCell<BTreeMap<(Src, i32, i32, u32), Rc<Canvas>>>,
    bases: RefCell<BTreeMap<(Src, i32, i32), Rc<Canvas>>>,
    thumbs: RefCell<BTreeMap<(Src, i32), Rc<Canvas>>>,
    photo_imgs: RefCell<BTreeMap<usize, Rc<render::Img>>>,
    /// The frame's strokes as the part last gave them, with what they were given for (the
    /// window, what it says of itself, the letters' width): asked again when one differs.
    frame: RefCell<Option<(Rect, told::Shown, i32, Rc<Vec<told::Stroke>>)>>,
    /// Where everything lies as the part last said, with what it said it for (the window,
    /// the letters' width, the view, the pages' sheets): asked again when one differs.
    lies: RefCell<Option<(Rect, i32, told::View, Vec<told::Sheet>, Rc<Laid>)>>,
    zoom: f32,
    fit: bool,
    scroll: i32,
    side_scroll: i32,
    current: usize,
    tool: Tool,
    color: usize,
    editing: Option<(usize, usize)>,
    selected: Option<(usize, usize)>,
    drag: Option<Drag>,
    keys: Keys,
    dirty: bool,
    signature: Option<Vec<Vec<(f32, f32)>>>,
    pad: Option<SigPad>,
    note: Option<String>,
    /// The one blank page a new PDF starts with is still all there is, untouched: the first
    /// PDF or photos added take its place and don't come after it.
    starter: bool,
}

/// A new PDF: one blank page to begin on (it had none, and nothing could be done in it
/// until a PDF or photos were added, until 28 December 2026).
pub fn new_doc() -> PdfEd {
    let mut ed = empty();
    ed.pages.push(PageItem { src: Src::Blank(false), rotate: 0, overlays: Vec::new(), ver: 0 });
    ed.starter = true;
    ed
}

fn empty() -> PdfEd {
    PdfEd {
        docs: Vec::new(),
        photos: Vec::new(),
        pages: Vec::new(),
        undo: Vec::new(),
        cache: RefCell::new(BTreeMap::new()),
        bases: RefCell::new(BTreeMap::new()),
        thumbs: RefCell::new(BTreeMap::new()),
        photo_imgs: RefCell::new(BTreeMap::new()),
        frame: RefCell::new(None),
        lies: RefCell::new(None),
        zoom: 1.0,
        fit: true,
        scroll: 0,
        side_scroll: 0,
        current: 0,
        tool: Tool::Select,
        color: 0,
        editing: None,
        selected: None,
        drag: None,
        keys: Keys::default(),
        dirty: false,
        signature: None,
        pad: None,
        note: None,
        starter: false,
    }
}

pub fn load(_name: &str, b: &[u8]) -> Result<PdfEd, String> {
    let file = PdfFile::open(b.to_vec())?;
    let mut ed = empty();
    let n = file.pages.len();
    if file.encrypted() {
        ed.note = Some(String::from("This PDF was protected; saving makes an unprotected copy"));
    }
    ed.docs.push(Rc::new(PdfDoc::new(file)));
    ed.pages = (0..n).map(|i| PageItem { src: Src::Pdf(0, i), rotate: 0, overlays: Vec::new(), ver: 0 }).collect();
    Ok(ed)
}

fn photo_from(bytes: &[u8]) -> Option<Photo> {
    match crate::image::sniff(bytes) {
        Some(crate::image::Format::Jpeg) if crate::imgfmt::jpeg_orientation(bytes) == 1 => {
            let info = crate::imgfmt::jpeg::info(bytes)?;
            let gray = info.components == 1;
            // CMYK JPEGs would need more care: re-encode those.
            if info.components == 1 || info.components == 3 {
                return Some(Photo::Jpeg { data: bytes.to_vec(), w: info.w, h: info.h, gray });
            }
            let img = crate::image::decode(bytes).ok()?;
            Some(rgb_photo(&img))
        }
        Some(_) => {
            let img = crate::image::decode(bytes).ok()?;
            Some(rgb_photo(&img))
        }
        None => None,
    }
}

fn rgb_photo(img: &crate::image::Image) -> Photo {
    let mut px = Vec::with_capacity(img.w * img.h * 3);
    for &p in &img.px {
        // Transparent parts go on white.
        let a = p >> 24;
        let ch = |s: u32| (((p >> s) & 0xFF) * a + 255 * (255 - a)) / 255;
        px.extend_from_slice(&[ch(16) as u8, ch(8) as u8, ch(0) as u8]);
    }
    Photo::Rgb { px, w: img.w, h: img.h }
}

impl PdfEd {
    // ---- pages ---------------------------------------------------------------------------

    /// The fake page a photo sits on (for matrices).
    fn photo_page(ph: &Photo) -> crate::pdf::file::Page {
        let (w, h) = ph.page_size();
        crate::pdf::file::Page { id: 0, dict: Default::default(), resources: Default::default(), media: [0.0, 0.0, w, h], crop: [0.0, 0.0, w, h], rotate: 0 }
    }

    /// A blank sheet as a page (Letter paper: a page of its own kind since 29 December 2026;
    /// until then it was a photo of one white dot).
    fn blank_page(on_its_side: bool) -> crate::pdf::file::Page {
        let (w, h) = if on_its_side { (792.0, 612.0) } else { (612.0, 792.0) };
        crate::pdf::file::Page { id: 0, dict: Default::default(), resources: Default::default(), media: [0.0, 0.0, w, h], crop: [0.0, 0.0, w, h], rotate: 0 }
    }

    fn page_obj(&self, it: &PageItem) -> crate::pdf::file::Page {
        match it.src {
            Src::Pdf(d, i) => self.docs[d].file.pages[i].clone(),
            Src::Photo(k) => Self::photo_page(&self.photos[k]),
            Src::Blank(on_its_side) => Self::blank_page(on_its_side),
        }
    }

    /// Size on screen of page `i` in points (after turning).
    fn page_pt(&self, i: usize) -> (f32, f32) {
        let it = &self.pages[i];
        let (crop, turned) = match it.src {
            Src::Pdf(d, k) => {
                let p = &self.docs[d].file.pages[k];
                (p.crop, p.rotate)
            }
            _ => {
                let p = self.page_obj(it);
                (p.crop, p.rotate)
            }
        };
        let (w, h) = ((crop[2] - crop[0]).abs(), (crop[3] - crop[1]).abs());
        if (turned + it.rotate).rem_euclid(180) == 90 {
            (h, w)
        } else {
            (w, h)
        }
    }

    /// The pages' sheets, as the part takes them.
    fn sheets(&self) -> Vec<told::Sheet> {
        (0..self.pages.len())
            .map(|i| {
                let (w, h) = self.page_pt(i);
                told::Sheet { wide: w as f64, tall: h as f64 }
            })
            .collect()
    }

    /// Where the window is among its pages, as the part takes it.
    fn view(&self) -> told::View {
        told::View { fitted: self.fit, size: self.zoom as f64, down: self.scroll as i64, strip_down: self.side_scroll as i64, page: self.current as i64 + 1 }
    }

    /// The view as the part gave it back, taken.
    fn take(&mut self, v: &told::View) {
        self.fit = v.fitted;
        self.zoom = v.size as f32;
        self.scroll = v.down as i32;
        self.side_scroll = v.strip_down as i32;
        self.current = (v.page.max(1) - 1) as usize;
    }

    /// The view after one of the part's moves of it (`held`: no further down than the pages
    /// go; `brought_to` a page; `fitted`; `resized`; `wheeled`, `wheeled_at`), with what the
    /// move takes.
    /// (If the part can't say, the view stays.)
    fn moved(&mut self, r: Rect, how: &str, more: &[Val]) {
        let mut args = Vec::from([rect(r).val(), Val::List(self.sheets().iter().map(told::Sheet::val).collect()), self.view().val()]);
        args.extend_from_slice(more);
        if let Some(v) = ask(how, args) {
            self.take(&told::View::of(&v));
        }
    }

    /// Where everything lies just now. Asked of the part once for a window, its letters, a
    /// view and the pages' sheets, and remembered. (If the part can't say: nowhere.)
    fn laid(&self, r: Rect) -> Rc<Laid> {
        // (Which page the window's at changes nothing's place.)
        let (wide, view, sheets) = (letters(), told::View { page: 1, ..self.view() }, self.sheets());
        if let Some((window, w, v, s, laid)) = &*self.lies.borrow() {
            if *window == r && *w == wide && *v == view && *s == sheets {
                return laid.clone();
            }
        }
        let said = ask("laid", Vec::from([rect(r).val(), Val::List(sheets.iter().map(told::Sheet::val).collect()), view.val()])).map(|v| told::Laid::of(&v));
        let laid = Rc::new(said.map_or(Laid { zoom: self.zoom, pages: Vec::new(), small: Vec::new() }, |l| Laid { zoom: l.size as f32, pages: l.pages.iter().map(unrect).collect(), small: l.small.iter().map(unrect).collect() }));
        *self.lies.borrow_mut() = Some((r, wide, view, sheets, laid.clone()));
        laid
    }

    fn zoom_now(&self, r: Rect) -> f32 {
        self.laid(r).zoom
    }

    /// Screen rectangle of page i.
    fn page_rect(&self, r: Rect, i: usize) -> Rect {
        self.laid(r).pages.get(i).copied().unwrap_or(Rect::new(r.x, r.y, 0, 0))
    }

    /// User space -> screen matrix for page i.
    fn matrix(&self, r: Rect, i: usize) -> M {
        let pr = self.page_rect(r, i);
        let z = self.zoom_now(r);
        let p = self.page_obj(&self.pages[i]);
        let m = render::page_matrix(&p, z, self.pages[i].rotate);
        [m[0], m[1], m[2], m[3], m[4] + pr.x as f32, m[5] + pr.y as f32]
    }

    fn hit_page(&self, r: Rect, x: i32, y: i32) -> Option<(usize, (f32, f32))> {
        // (Which page a place is on is the part's to say.)
        let on = ask("page_at", Vec::from([rect(r).val(), Val::List(self.sheets().iter().map(told::Sheet::val).collect()), self.view().val(), Val::Whole(x as i64), Val::Whole(y as i64)]))?.whole();
        let i = usize::try_from(on - 1).ok().filter(|&i| i < self.pages.len())?;
        let inv = render::invert(&self.matrix(r, i))?;
        Some((i, render::apply(&inv, x as f32 + 0.5, y as f32 + 0.5)))
    }

    /// Draw page `i` (with what's been added) at `z` pixels per point.
    fn render_page(&self, i: usize, z: f32) -> Canvas {
        let base = self.render_base(i, z);
        self.with_overlays(i, z, base)
    }

    /// The page itself, without what's been added (cached: typing only redraws the additions).
    fn base_cached(&self, i: usize, z: f32) -> Rc<Canvas> {
        let it = &self.pages[i];
        let key = (it.src, it.rotate, (z * 1000.0) as i32);
        if let Some(c) = self.bases.borrow().get(&key) {
            return c.clone();
        }
        let c = Rc::new(self.render_base(i, z));
        let mut b = self.bases.borrow_mut();
        if b.len() > 6 {
            b.clear();
        }
        b.insert(key, c.clone());
        c
    }

    fn with_overlays(&self, i: usize, z: f32, mut c: Canvas) -> Canvas {
        let it = &self.pages[i];
        if !it.overlays.is_empty() {
            let pg = self.page_obj(it);
            let m = render::page_matrix(&pg, z, it.rotate);
            let content = edit::overlay_content(&it.overlays);
            let doc = self.docs.first().cloned();
            match doc {
                Some(d) => d.draw_overlay(&mut c, &m, &content),
                None => PdfDoc::draw_overlay_plain(&mut c, &m, &content),
            }
        }
        c
    }

    fn render_base(&self, i: usize, z: f32) -> Canvas {
        let it = &self.pages[i];
        match it.src {
            Src::Pdf(d, p) => self.docs[d].render(p, z, it.rotate),
            Src::Blank(on_its_side) => {
                let (w, h) = render::page_pixels(&Self::blank_page(on_its_side), z, it.rotate);
                let mut c = Canvas::new(w, h);
                c.px.fill(0xFF_FFFF);
                c
            }
            Src::Photo(k) => {
                let ph = &self.photos[k];
                let pg = Self::photo_page(ph);
                let (w, h) = render::page_pixels(&pg, z, it.rotate);
                let mut c = Canvas::new(w, h);
                c.px.fill(0xFF_FFFF);
                let img = self.photo_img(k);
                if let Some(img) = img {
                    let m = render::page_matrix(&pg, z, it.rotate);
                    let (x, y, pw, phh) = ph.placement();
                    let im = render::mul(&[pw, 0.0, 0.0, phh, x, y], &m);
                    render::draw_image(&mut c, &img, &im, None, 255, 0);
                }
                c
            }
        }
    }

    fn photo_img(&self, k: usize) -> Option<Rc<render::Img>> {
        if let Some(i) = self.photo_imgs.borrow().get(&k) {
            return Some(i.clone());
        }
        let img = match &self.photos[k] {
            Photo::Jpeg { data, .. } => {
                let im = crate::image::decode(data).ok()?;
                render::Img { w: im.w, h: im.h, px: im.px.iter().map(|p| p | 0xFF00_0000).collect(), mask_only: false }
            }
            Photo::Rgb { px, w, h } => render::Img { w: *w, h: *h, px: px.chunks_exact(3).map(|p| 0xFF00_0000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect(), mask_only: false },
        };
        let img = Rc::new(img);
        self.photo_imgs.borrow_mut().insert(k, img.clone());
        Some(img)
    }

    fn snapshot(&mut self) {
        self.undo.push(self.pages.clone());
        if self.undo.len() > 40 {
            self.undo.remove(0);
        }
        self.dirty = true;
    }

    fn touch(&mut self, i: usize) {
        if let Some(p) = self.pages.get_mut(i) {
            p.ver = p.ver.wrapping_add(1);
        }
        self.dirty = true;
    }

    fn finish_text(&mut self) {
        if let Some((p, k)) = self.editing.take() {
            if let Some(Overlay::Text { text, .. }) = self.pages.get(p).and_then(|pg| pg.overlays.get(k)) {
                // (Words with nothing in them aren't kept: the part's to say.)
                if !ask("worth_keeping", Vec::from([Val::Text(text.clone())])).is_none_or(|v| v.truth()) {
                    self.pages[p].overlays.remove(k);
                    self.touch(p);
                }
            }
        }
    }

    // ---- toolbar -------------------------------------------------------------------------

    /// What the window says of itself to its part.
    fn shown(&self, r: Rect) -> told::Shown {
        told::Shown {
            tool: self.tool as i64 + 1,
            ink: self.color as i64 + 1,
            fitted: self.fit,
            changed: self.dirty,
            percent: (self.zoom_now(r) * 100.0 + 0.5) as i32 as i64,
            page: self.current as i64 + 1,
            pages: self.pages.len() as i64,
            note: self.note.clone().unwrap_or_default(),
            signing: self.pad.is_some(),
            signed: self.signature.is_some(),
            written: self.pad.as_ref().is_some_and(|pad| pad.strokes.iter().any(|s| s.len() > 1)),
        }
    }

    /// The place a signature is written in, in its box.
    fn sig_area(r: Rect) -> Rect {
        ask("signing_place", Vec::from([rect(r).val()])).map_or(Rect::new(r.x, r.y, 0, 0), |v| unrect(&told::Rect::of(&v)))
    }

    /// The pages that show in their part of the window, with what's been added to them, the
    /// one chosen marked, and what's being drawn or dragged out just now.
    fn draw_pages(&self, c: &mut Canvas, r: Rect, a: Rect) {
        let laid = self.laid(r);
        let z = laid.zoom;
        let zk = (z * 1000.0) as i32;
        let mut cache = self.cache.borrow_mut();
        for i in 0..self.pages.len().min(laid.pages.len()) {
            let pr = laid.pages[i];
            if pr.y > a.y + a.h || pr.y + pr.h < a.y {
                continue;
            }
            let it = &self.pages[i];
            let key = (it.src, it.rotate, zk, it.ver);
            let img = match cache.get(&key) {
                Some(im) => im.clone(),
                None => {
                    if cache.len() > 10 {
                        cache.clear();
                    }
                    let base = (*self.base_cached(i, z)).clone();
                    let im = Rc::new(self.with_overlays(i, z, base));
                    cache.insert(key, im.clone());
                    im
                }
            };
            c.shadow(pr.x, pr.y + 2, pr.w, pr.h, 2, 10, 60);
            let im = crate::image::Image { w: img.w, h: img.h, px: Vec::new(), opaque: true };
            let _ = im;
            blit(c, &img, pr.x, pr.y);
            if i == self.current && self.pages.len() > 1 {
                c.outline_rect(pr.x - 3, pr.y - 3, pr.w + 6, pr.h + 6, rgb(90, 140, 230));
            }
            // Selection / editing outline.
            if let Some((p, k)) = self.selected.or(self.editing) {
                if p == i {
                    if let Some(o) = it.overlays.get(k) {
                        // (The box round it, in the page's points, is the part's to say.)
                        if let Some(b) = ask("box_of", Vec::from([added_of(o).val()])).map(|v| told::Corners::of(&v)) {
                            let m = self.matrix(r, i);
                            let pts = [render::apply(&m, b.a as f32, b.b as f32), render::apply(&m, b.c as f32, b.d as f32)];
                            let (sx0, sy0) = (pts[0].0.min(pts[1].0) as i32, pts[0].1.min(pts[1].1) as i32);
                            let (sx1, sy1) = (pts[0].0.max(pts[1].0) as i32, pts[0].1.max(pts[1].1) as i32);
                            c.outline_rect(sx0 - 3, sy0 - 3, sx1 - sx0 + 6, sy1 - sy0 + 6, rgb(40, 110, 230));
                        }
                    }
                }
            }
        }
        // Drag previews.
        match &self.drag {
            Some(Drag::Ink { page, pts }) => {
                let m = self.matrix(r, *page);
                for w in pts.windows(2) {
                    let (a0, b0) = (render::apply(&m, w[0].0, w[0].1), render::apply(&m, w[1].0, w[1].1));
                    line(c, a0, b0, COLORS[self.color]);
                }
            }
            Some(Drag::Box { page, a: p0, b: p1 }) => {
                let m = self.matrix(r, *page);
                let (q0, q1) = (render::apply(&m, p0.0, p0.1), render::apply(&m, p1.0, p1.1));
                let (x0, y0) = (q0.0.min(q1.0) as i32, q0.1.min(q1.1) as i32);
                c.fill_rect_alpha(x0, y0, (q1.0 - q0.0).abs() as i32, (q1.1 - q0.1).abs() as i32, COLORS[4], 110);
            }
            _ => {}
        }
    }

    /// The pages' small pictures down the strip, each with its number.
    fn draw_small_pages(&self, c: &mut Canvas, r: Rect, side: Rect) {
        let laid = self.laid(r);
        let mut thumbs = self.thumbs.borrow_mut();
        for i in 0..self.pages.len().min(laid.small.len()) {
            let tr = laid.small[i];
            if tr.y > side.y + side.h || tr.y + tr.h < side.y {
                continue;
            }
            if i == self.current {
                c.round_rect(tr.x - 6, tr.y - 4, tr.w + 12, tr.h + 8, 8, rgb(208, 222, 248));
            }
            let (pw, ph) = self.page_pt(i);
            let s = ((tr.w - 10) as f32 / pw).min((tr.h - 24) as f32 / ph);
            let it = &self.pages[i];
            let key = (it.src, it.rotate);
            let t = match thumbs.get(&key) {
                Some(t) => t.clone(),
                None => {
                    let t = Rc::new(match it.src {
                        Src::Pdf(d, p) => self.docs[d].render(p, s, it.rotate),
                        Src::Photo(_) | Src::Blank(_) => self.render_page(i, s),
                    });
                    thumbs.insert(key, t.clone());
                    t
                }
            };
            let tx = tr.x + (tr.w - t.w as i32) / 2;
            blit(c, &t, tx, tr.y);
            c.outline_rect(tx - 1, tr.y - 1, t.w as i32 + 2, t.h as i32 + 2, rgb(200, 204, 212));
            c.text_centered(tr.x + tr.w / 2, tr.y + t.h as i32 + 4, &format!("{}", i + 1), Size::Small, false, DIM);
        }
    }

    /// The signature being written in its box.
    fn draw_signature(&self, c: &mut Canvas) {
        let Some(pad) = &self.pad else { return };
        for s in &pad.strokes {
            for w in s.windows(2) {
                line(c, (w[0].0 as f32, w[0].1 as f32), (w[1].0 as f32, w[1].1 as f32), rgb(20, 40, 120));
                line(c, (w[0].0 as f32 + 0.6, w[0].1 as f32), (w[1].0 as f32 + 0.6, w[1].1 as f32), rgb(20, 40, 120));
            }
        }
    }

    /// What a press came to by the part, carried out.
    fn carry_out(&mut self, o: told::Outcome, x: i32, y: i32, r: Rect) -> EdAction {
        match o.ask {
            // (On the pages or beside them, and on the strip of small pages: looked into here.)
            1 => return self.press_pages(x, y, r),
            2 => {
                let on = ask("small_page_at", Vec::from([rect(r).val(), self.view().val(), Val::Whole(self.pages.len() as i64), Val::Whole(x as i64), Val::Whole(y as i64)])).map_or(0, |v| v.whole());
                if on >= 1 && on <= self.pages.len() as i64 {
                    self.finish_text();
                    self.moved(r, "brought_to", &[Val::Whole(on)]);
                    return EdAction::Redraw;
                }
                return EdAction::None;
            }
            _ => {}
        }
        if o.button != 0 {
            self.finish_text();
        }
        // (What's asked first: making the pages bigger goes by how big they were, and a
        // signature is taken from its box before the box is shut.)
        let done = self.asked(&o, x, y, r);
        self.tool = [Tool::Select, Tool::Text, Tool::Draw, Tool::Highlight, Tool::Sign][(o.shown.tool.clamp(1, 5) - 1) as usize];
        self.color = (o.shown.ink.clamp(1, 5) - 1) as usize;
        self.fit = o.shown.fitted;
        if !o.shown.signing {
            self.pad = None;
        } else if self.pad.is_none() {
            self.pad = Some(SigPad { strokes: Vec::new(), drawing: false });
        }
        done
    }

    /// A press on the pages or beside them: by the tool in hand.
    fn press_pages(&mut self, x: i32, y: i32, r: Rect) -> EdAction {
        let Some((p, pt)) = self.hit_page(r, x, y) else {
            self.finish_text();
            self.selected = None;
            return EdAction::Redraw;
        };
        self.current = p;
        // (Words being typed are done with first: if there was nothing in them they go, and
        // what the part is told is on the page is what's there then.)
        self.finish_text();
        let on_page = Val::List(self.pages[p].overlays.iter().map(|o| added_of(o).val()).collect());
        let args = Vec::from([Val::Whole(self.tool as i64 + 1), Val::Whole(self.color as i64 + 1), Val::Truth(self.signature.is_some()), on_page, Val::Number(pt.0 as f64), Val::Number(pt.1 as f64)]);
        let Some(b) = ask("page_press", args).map(|v| told::Begun::of(&v)) else { return EdAction::Redraw };
        let which = (b.which.max(1) - 1) as usize;
        // What the press begins (numbered in `pdfui.bravo`).
        match b.does {
            // Something chosen, and its moving begun; nothing chosen.
            1 if which < self.pages[p].overlays.len() => {
                self.selected = Some((p, which));
                self.snapshot();
                self.drag = Some(Drag::Move { page: p, idx: which, last: pt });
            }
            2 => self.selected = None,
            // Words there already to type into; new words.
            3 if which < self.pages[p].overlays.len() => self.editing = Some((p, which)),
            4 => {
                self.snapshot();
                self.pages[p].overlays.push(Overlay::Text { x: b.x as f32, y: b.y as f32, size: b.size as f32, color: b.colour as u32, text: String::new() });
                self.editing = Some((p, self.pages[p].overlays.len() - 1));
                self.touch(p);
            }
            // A line begun; a highlight's box.
            5 => self.drag = Some(Drag::Ink { page: p, pts: Vec::from([pt]) }),
            6 => self.drag = Some(Drag::Box { page: p, a: pt, b: pt }),
            // The signature put there (where its lines go is the part's to say); its box opened.
            7 => {
                let lines = self.signature.as_ref().map(|sig| Val::List(sig.iter().map(|l| Val::List(l.iter().flat_map(|&(u, v)| [Val::Number(u as f64), Val::Number(v as f64)]).collect())).collect()));
                if let Some(put) = lines.and_then(|l| ask("signature_at", Vec::from([l, Val::Number(b.x), Val::Number(b.y)]))) {
                    self.snapshot();
                    self.pages[p].overlays.push(Overlay::Ink { strokes: lines_of(&put), width: b.size as f32, color: b.colour as u32 });
                    self.touch(p);
                }
            }
            8 => self.pad = Some(SigPad { strokes: Vec::new(), drawing: false }),
            _ => {}
        }
        EdAction::Redraw
    }

    /// What a press left for the window to do, done: the part's `ask` (numbered in
    /// `pdfui.bravo`), with the number and the words that go with it. The part has seen to
    /// it that there's a page to turn, somewhere to move one, more than one to delete from.
    fn asked(&mut self, o: &told::Outcome, x: i32, y: i32, r: Rect) -> EdAction {
        let n = self.pages.len();
        let cur = self.current.min(n.saturating_sub(1));
        match o.ask {
            3 => return EdAction::Close,
            4 => return EdAction::Save,
            5 => return EdAction::SaveAs,
            6 => return EdAction::Print,
            7 => {
                if let Some(p) = self.undo.pop() {
                    self.pages = p;
                    self.selected = None;
                    self.editing = None;
                    self.current = self.current.min(self.pages.len().saturating_sub(1));
                    self.cache.borrow_mut().clear();
                    self.bases.borrow_mut().clear();
                    self.dirty = true;
                }
            }
            8 | 9 => self.moved(r, "resized", &[Val::Truth(o.ask == 9)]),
            10 => self.moved(r, "fitted", &[]),
            11 => self.selected = None,
            12 => {
                if let Some((p, i)) = self.selected.or(self.editing) {
                    let c = COLORS[(o.value.clamp(1, 5) - 1) as usize];
                    self.snapshot();
                    match self.pages[p].overlays.get_mut(i) {
                        Some(Overlay::Text { color, .. }) | Some(Overlay::Ink { color, .. }) | Some(Overlay::Highlight { color, .. }) => *color = c,
                        None => {}
                    }
                    self.touch(p);
                }
            }
            13 if n > 0 => {
                self.snapshot();
                self.pages[cur].rotate = (self.pages[cur].rotate + o.value as i32).rem_euclid(360);
                self.moved(r, "held", &[]);
            }
            14 if (0..n as i64).contains(&(cur as i64 + o.value)) => {
                self.snapshot();
                let to = (cur as i64 + o.value) as usize;
                self.pages.swap(cur, to);
                self.moved(r, "brought_to", &[Val::Whole(to as i64 + 1)]);
            }
            15 if n > 1 => {
                self.snapshot();
                self.pages.remove(cur);
                self.current = cur.min(self.pages.len() - 1);
                self.selected = None;
                self.moved(r, "held", &[]);
                return EdAction::Toast(o.says.clone());
            }
            16 => {
                // A blank page after the one in view, lying as that one does.
                self.snapshot();
                self.starter = false;
                let on_its_side = n > 0 && {
                    let (w, h) = self.page_pt(cur);
                    w > h
                };
                let pos = (o.value.max(0) as usize).min(n);
                self.pages.insert(pos, PageItem { src: Src::Blank(on_its_side), rotate: 0, overlays: Vec::new(), ver: 0 });
                self.selected = None;
                self.moved(r, "brought_to", &[Val::Whole(pos as i64 + 1)]);
                return EdAction::Toast(o.says.clone());
            }
            17 => return EdAction::Pick { purpose: PICK_PDF, exts: &["pdf"], title: "Add the pages of which PDF?", many: false },
            18 => return EdAction::Pick { purpose: PICK_PHOTOS, exts: &crate::image::PHOTO_EXTS, title: "Choose photos to add as pages", many: true },
            19 => return EdAction::Message(o.says.clone()),
            20 => return EdAction::Toast(o.says.clone()),
            // The signature's box: a line begun at the press; what's written cleared; what's
            // written taken as the signature (in a box 1.0 wide, y up, left and top at 0).
            21 => {
                if let Some(pad) = &mut self.pad {
                    pad.strokes.push(Vec::from([(x, y)]));
                    pad.drawing = true;
                }
            }
            22 => {
                if let Some(pad) = &mut self.pad {
                    pad.strokes.clear();
                }
            }
            23 => {
                if let Some(pad) = &self.pad {
                    let written = Val::List(pad.strokes.iter().map(|l| Val::List(l.iter().flat_map(|&(px, py)| [Val::Whole(px as i64), Val::Whole(py as i64)]).collect())).collect());
                    if let Some(sig) = ask("signature_of", Vec::from([written])) {
                        self.signature = Some(lines_of(&sig));
                    }
                }
            }
            // A key's: what's chosen on a page removed; let go of.
            24 => {
                if let Some((p, k)) = self.selected.take() {
                    self.snapshot();
                    if k < self.pages[p].overlays.len() {
                        self.pages[p].overlays.remove(k);
                    }
                    self.touch(p);
                }
            }
            25 => self.selected = None,
            _ => {}
        }
        EdAction::Redraw
    }
}

fn move_overlay(o: &mut Overlay, dx: f32, dy: f32) {
    match o {
        Overlay::Text { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
        Overlay::Highlight { x0, y0, x1, y1, .. } => {
            *x0 += dx;
            *x1 += dx;
            *y0 += dy;
            *y1 += dy;
        }
        Overlay::Ink { strokes, .. } => {
            for s in strokes {
                for p in s {
                    p.0 += dx;
                    p.1 += dy;
                }
            }
        }
    }
}

impl DocEditor for PdfEd {
    fn draw(&self, c: &mut Canvas, r: Rect) {
        // The frame is the part's, remembered while nothing it's drawn from changes. The
        // pages, their small pictures and a signature being written are drawn here, each
        // where one of the part's strokes says it goes.
        let (shown, wide) = (self.shown(r), letters());
        let kept = match &*self.frame.borrow() {
            Some((window, was, w, strokes)) if *window == r && *was == shown && *w == wide => Some(strokes.clone()),
            _ => None,
        };
        let strokes = kept.unwrap_or_else(|| {
            let made: Rc<Vec<told::Stroke>> = Rc::new(ask("drawn", Vec::from([rect(r).val(), shown.val()])).map_or(Vec::new(), |v| v.items().iter().map(told::Stroke::of).collect()));
            *self.frame.borrow_mut() = Some((r, shown, wide, made.clone()));
            made
        });
        crate::strokes::play(c, &strokes, &mut |c, s| {
            let place = Rect::new(s.a as i32, s.b as i32, s.c as i32, s.d as i32);
            match s.kind {
                30 => self.draw_pages(c, r, place),
                31 => self.draw_small_pages(c, r, place),
                32 => self.draw_signature(c),
                _ => {}
            }
        });
    }

    fn on_press(&mut self, x: i32, y: i32, r: Rect, _now: u64) -> EdAction {
        // What the press comes to, by the window's part: what the window says of itself
        // afterwards (the tool, the ink, fitted or not, the signature's box), and what's
        // left for it to do here.
        let said = ask("press", Vec::from([rect(r).val(), self.shown(r).val(), Val::Whole(x as i64), Val::Whole(y as i64)]));
        said.map_or(EdAction::None, |v| self.carry_out(told::Outcome::of(&v), x, y, r))
    }

    fn on_drag(&mut self, x: i32, y: i32, r: Rect) -> bool {
        if let Some(pad) = &mut self.pad {
            let ar = Self::sig_area(r);
            if pad.drawing {
                if let Some(s) = pad.strokes.last_mut() {
                    s.push((x.clamp(ar.x, ar.x + ar.w), y.clamp(ar.y, ar.y + ar.h)));
                }
                return true;
            }
            return false;
        }
        let page = match &self.drag {
            Some(Drag::Ink { page, .. }) | Some(Drag::Box { page, .. }) | Some(Drag::Move { page, .. }) => *page,
            None => return false,
        };
        let Some(inv) = render::invert(&self.matrix(r, page)) else { return false };
        let pt = render::apply(&inv, x as f32, y as f32);
        match &mut self.drag {
            Some(Drag::Ink { pts, .. }) => pts.push(pt),
            Some(Drag::Box { b, .. }) => *b = pt,
            Some(Drag::Move { idx, last, .. }) => {
                let (dx, dy) = (pt.0 - last.0, pt.1 - last.1);
                let k = *idx;
                *last = pt;
                if let Some(o) = self.pages[page].overlays.get_mut(k) {
                    move_overlay(o, dx, dy);
                }
                self.touch(page);
            }
            None => {}
        }
        true
    }

    fn on_release(&mut self) -> bool {
        if let Some(pad) = &mut self.pad {
            pad.drawing = false;
            return true;
        }
        match self.drag.take() {
            Some(Drag::Ink { page, pts }) if !pts.is_empty() => {
                self.snapshot();
                self.pages[page].overlays.push(Overlay::Ink { strokes: Vec::from([pts]), width: 2.0, color: COLORS[self.color] });
                self.touch(page);
                true
            }
            Some(Drag::Box { page, a, b }) => {
                // (Its colour, or that the box is too small to be one: the part's to say.)
                let colour = ask("highlight_colour", Vec::from([Val::Whole(self.color as i64 + 1), Val::Number(a.0 as f64), Val::Number(a.1 as f64), Val::Number(b.0 as f64), Val::Number(b.1 as f64)])).map_or(-1, |v| v.whole());
                if colour >= 0 {
                    self.snapshot();
                    self.pages[page].overlays.push(Overlay::Highlight { x0: a.0, y0: a.1, x1: b.0, y1: b.1, color: colour as u32 });
                    self.touch(page);
                }
                true
            }
            _ => false,
        }
    }

    fn on_wheel(&mut self, delta: i8, r: Rect) -> bool {
        // (How far the view moves, and which page the window's then at: the part's.)
        let old = self.scroll;
        self.moved(r, "wheeled", &[Val::Whole(delta as i64)]);
        old != self.scroll
    }

    fn on_wheel_at(&mut self, delta: i8, x: i32, y: i32, r: Rect) -> bool {
        // (Over the strip of small pages it's the strip that moves.)
        let old = (self.scroll, self.side_scroll);
        self.moved(r, "wheeled_at", &[Val::Whole(delta as i64), Val::Whole(x as i64), Val::Whole(y as i64)]);
        old != (self.scroll, self.side_scroll)
    }

    fn on_key(&mut self, sc: u8, r: Rect) -> EdAction {
        let Some(key) = self.keys.feed(sc) else { return EdAction::None };
        // Words being typed onto a page take the keys (not while the signature's box is open).
        if let (None, Some((p, k))) = (&self.pad, self.editing) {
            if let Some(Overlay::Text { text, .. }) = self.pages.get_mut(p).and_then(|pg| pg.overlays.get_mut(k)) {
                // (What the key types is the part's to say: `typed`.)
                let Some(name) = key_name(key) else { return EdAction::None };
                let pasted = if key == Key::Ctrl('v') { crate::keys::paste() } else { String::new() };
                let Some(t) = ask("typed", Vec::from([Val::Text(text.clone()), Val::Text(name), Val::Text(pasted)])).map(|v| told::Typed::of(&v)) else { return EdAction::None };
                if !t.heard {
                    return EdAction::None;
                }
                if t.done {
                    self.finish_text();
                    return EdAction::Redraw;
                }
                *text = t.words;
                self.touch(p);
                return EdAction::Redraw;
            }
        }
        // Any other key: what it comes to is the part's to say (`keyed`): whether the window
        // takes it, where the window then is among its pages, and the rest as a press's.
        let Some(name) = key_name(key) else { return EdAction::None };
        let args = Vec::from([rect(r).val(), Val::List(self.sheets().iter().map(told::Sheet::val).collect()), self.view().val(), self.shown(r).val(), Val::Truth(self.selected.is_some()), Val::Text(name)]);
        let Some(step) = ask("keyed", args).map(|v| told::Step::of(&v)) else { return EdAction::None };
        if !step.heard {
            return EdAction::None;
        }
        self.take(&step.view);
        self.carry_out(step.outcome, 0, 0, r)
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn mark_saved(&mut self) {
        self.dirty = false;
    }

    fn encode(&mut self, _ext: &str) -> Result<Vec<u8>, String> {
        self.finish_text();
        if self.pages.is_empty() {
            return Err(String::from("there are no pages"));
        }
        let pages: Vec<edit::OutPage> = self
            .pages
            .iter()
            .map(|it| edit::OutPage {
                src: match it.src {
                    Src::Pdf(d, i) => PageSrc::Pdf { file: &self.docs[d].file, index: i },
                    Src::Photo(k) => PageSrc::Photo(&self.photos[k]),
                    Src::Blank(on_its_side) => PageSrc::Blank { on_its_side },
                },
                rotate: it.rotate,
                overlays: &it.overlays,
            })
            .collect();
        let title = self.docs.first().and_then(|d| d.file.title());
        Ok(edit::save(&pages, title.as_deref()))
    }

    fn print_pages(&mut self, _paper: Paper) -> Vec<Canvas> {
        self.finish_text();
        (0..self.pages.len()).map(|i| self.render_page(i, 100.0 / 72.0)).collect()
    }

    fn picked(&mut self, purpose: u8, name: &str, bytes: Vec<u8>) -> EdAction {
        // (A new PDF's one blank page, with nothing on it yet: what's added takes its place.)
        let starter = self.starter && self.pages.len() == 1 && self.pages[0].overlays.is_empty();
        let at = if self.pages.is_empty() || starter { 0 } else { self.current + 1 };
        match purpose {
            PICK_PDF => match PdfFile::open(bytes) {
                Ok(f) => {
                    self.snapshot();
                    if starter {
                        self.pages.clear();
                    }
                    self.starter = false;
                    let n = f.pages.len();
                    self.docs.push(Rc::new(PdfDoc::new(f)));
                    let d = self.docs.len() - 1;
                    for i in (0..n).rev() {
                        self.pages.insert(at, PageItem { src: Src::Pdf(d, i), rotate: 0, overlays: Vec::new(), ver: 0 });
                    }
                    EdAction::Toast(format!("Added {} page{} from \"{}\"", n, if n == 1 { "" } else { "s" }, name))
                }
                Err(e) => EdAction::Message(format!("Couldn't open \"{}\": {}", name, e)),
            },
            PICK_PHOTOS => match photo_from(&bytes) {
                Some(ph) => {
                    self.snapshot();
                    if starter {
                        self.pages.clear();
                    }
                    self.starter = false;
                    self.photos.push(ph);
                    let k = self.photos.len() - 1;
                    let pos = at.min(self.pages.len());
                    self.pages.insert(pos, PageItem { src: Src::Photo(k), rotate: 0, overlays: Vec::new(), ver: 0 });
                    self.current = pos;
                    EdAction::Redraw
                }
                None => EdAction::Message(format!("\"{}\" isn't a photo Theos can read.", name)),
            },
            _ => EdAction::None,
        }
    }
}

fn blit(c: &mut Canvas, src: &Canvas, x: i32, y: i32) {
    c.blit(src, x, y);
}

fn line(c: &mut Canvas, a: (f32, f32), b: (f32, f32), col: u32) {
    let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) as i32).max(1);
    for k in 0..=n {
        let t = k as f32 / n as f32;
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        c.fill_rect(x as i32 - 1, y as i32 - 1, 2, 2, col);
    }
}
