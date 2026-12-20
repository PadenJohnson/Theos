//! Photos app: a scrollable thumbnail grid and a full-size viewer. In Theos's library the
//! grid also has Favorites (a heart in the viewer) and Albums (named groups of photos, kept
//! in the library as Favorites.txt and Albums.txt), and a search box finds photos by their
//! name or their folder's (imports are in dated, named folders: "2024", "vacation").

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::Ordering::Relaxed;

use crate::edit::Edits;
use crate::editor::{Editor, EditorAction, SaveChoice};
use crate::printui::{PrintAction, PrintDialog};

use crate::gfx::{rgb, text_width, Canvas, Rect, Size};
use crate::image::{self, Image};
use crate::interrupts::{HZ, TICKS};

const HEADER_H: i32 = 48;
/// The row under the grid's header: Favorites and Albums tabs, the search box.
const TOOL_H: i32 = 46;
const PAD: i32 = 20;
const THUMB_W: i32 = 168;
const THUMB_H: i32 = 120;
const CELL_W: i32 = 184;
const CELL_H: i32 = 164;
const WHEEL_STEP: i32 = 60;

const INK: u32 = rgb(40, 44, 52);
const INK_DIM: u32 = rgb(110, 116, 126);
const VIEW_BG: u32 = rgb(24, 26, 30);
const VIEW_BAR: u32 = rgb(38, 41, 48);
const VIEW_TEXT: u32 = rgb(230, 232, 236);

/// The viewer's zoom: 100 is the whole photo; up to sixteen times that.
const ZOOM_MAX: u32 = 1600;
/// A click on the whole photo zooms in this far, to where it was clicked.
const CLICK_ZOOM: u32 = 250;

/// What a zoomed view was worked out from (worked out again when any of it changes).
#[derive(Clone, Copy, PartialEq)]
struct ZoomKey {
    i: usize,
    zoom: u32,
    centre: (i32, i32),
    d: (i32, i32, i32, i32),
    sharp: bool,
    quick: bool,
}

/// The view's `ow` by `oh` screen pixels of `src` with `centre` (ten-thousandths of the
/// photo) in the middle, the photo `zw` by `zh` screen pixels big. `smooth`: each pixel from
/// the four photo pixels round it (bilinear), else from the nearest (always past four
/// times, where the photo's pixels are meant to be seen). Rows on every core.
fn zoom_pixels(src: &Image, ow: usize, oh: usize, centre: (i32, i32), zw: i64, zh: i64, smooth: bool) -> Vec<u32> {
    let mut out = alloc::vec![VIEW_BG | crate::gfx::KEEP; ow * oh];
    if src.w == 0 || src.h == 0 || zw <= 0 || zh <= 0 {
        return out;
    }
    let (w, h) = (src.w as i64, src.h as i64);
    // In 16.16 photo pixels: the step from one screen pixel to the next, and where the
    // view's first pixel's middle falls (pixels' middles at .5).
    let (du, dv) = (w * 65536 / zw, h * 65536 / zh);
    let u0 = centre.0 as i64 * w * 65536 / 10_000 - (ow as i64 / 2) * du + du / 2 - 32768;
    let v0 = centre.1 as i64 * h * 65536 / 10_000 - (oh as i64 / 2) * dv + dv / 2 - 32768;
    let smooth = smooth && du >= 65536 / 4;
    struct Out(*mut u32);
    unsafe impl Sync for Out {}
    let o = Out(out.as_mut_ptr());
    const BAND: usize = 32;
    crate::math::par::run(oh.div_ceil(BAND), &|b| {
        let o = &o;
        for y in b * BAND..((b + 1) * BAND).min(oh) {
            let v = v0 + y as i64 * dv;
            if v < -32768 || v >= h * 65536 - 32768 {
                continue;
            }
            // SAFETY: each band writes its own rows.
            let line = unsafe { core::slice::from_raw_parts_mut(o.0.add(y * ow), ow) };
            if smooth {
                let (y0, fy) = (v >> 16, (v & 0xFFFF) as u32);
                let (ya, yb) = (y0.clamp(0, h - 1) as usize, (y0 + 1).clamp(0, h - 1) as usize);
                let (ra, rb) = (&src.px[ya * src.w..][..src.w], &src.px[yb * src.w..][..src.w]);
                for (x, p) in line.iter_mut().enumerate() {
                    let u = u0 + x as i64 * du;
                    if u < -32768 || u >= w * 65536 - 32768 {
                        continue;
                    }
                    let (x0, fx) = (u >> 16, (u & 0xFFFF) as u32);
                    let (xa, xb) = (x0.clamp(0, w - 1) as usize, (x0 + 1).clamp(0, w - 1) as usize);
                    let (a, bb, cc, dd) = (ra[xa], ra[xb], rb[xa], rb[xb]);
                    let mut px = 0u32;
                    for sh in [0, 8, 16] {
                        let ch = |q: u32| (q >> sh) & 255;
                        let top = ch(a) * (65536 - fx) + ch(bb) * fx;
                        let bot = ch(cc) * (65536 - fx) + ch(dd) * fx;
                        let v = ((top >> 8) * (65536 - fy) / 65536 + (bot >> 8) * fy / 65536 + 128) >> 8;
                        px |= v.min(255) << sh;
                    }
                    *p = px | crate::gfx::KEEP;
                }
            } else {
                let row = &src.px[((v + 32768) >> 16).clamp(0, h - 1) as usize * src.w..][..src.w];
                for (x, p) in line.iter_mut().enumerate() {
                    let u = u0 + x as i64 * du + 32768;
                    if u >= 0 && u < w * 65536 {
                        *p = (row[(u >> 16) as usize] & 0xFF_FFFF) | crate::gfx::KEEP;
                    }
                }
            }
        }
    });
    out
}

pub use crate::photos::Source;
#[allow(unused_imports)]
use crate::gfx::{ellipsize, ellipsize_left};

/// Something the Photos app needs the desktop to do (it owns storage).
pub enum PhotoAction {
    /// The slideshow: these photos (none: every one).
    Slideshow(Vec<usize>),
    /// Favorites or albums changed: save these (Favorites.txt, Albums.txt).
    Collections(String, String),
    /// When the photos were taken was found out (or the order chosen changed): save this
    /// (PhotoDates.txt).
    Dates(String),
    /// Open the editor on this photo (the desktop checks what saving is possible).
    Edit(usize),
    Save(usize, SaveChoice, Edits, Vec<crate::edit::Spot>),
    Revert(usize),
    /// Open the print dialog (the desktop supplies the printer list).
    Print(usize),
    /// Use this photo as the desktop background.
    Wallpaper(usize),
    /// Use this photo as the picture of the person using the computer (Settings > People).
    Picture(usize),
    /// Print these photos.
    DoPrint { indices: Vec<usize>, layout: crate::print::Layout, printer: crate::print::PrinterInfo },
    /// Move these photos to the Recycle bin (copies of others, from Duplicates).
    Recycle(Vec<usize>),
}

pub use crate::photos::Bytes;

enum State {
    Pending,
    /// A thumbnail, and a screen-sized copy while the photo is being looked at (only one
    /// photo keeps it, so thousands of photos fit in memory).
    Ready { image: Option<Image>, thumb: Image },
    Failed(&'static str),
}

pub struct Photo {
    pub name: String,
    /// "folder/name" for library photos (what favorites and albums remember), else empty.
    key: String,
    /// Its place in the full list (filters hide photos and bring them back in this order).
    order: usize,
    /// Its own number (a saved copy shares its original's place, not this).
    id: usize,
    /// Original pixel size of the file.
    pub src_w: usize,
    pub src_h: usize,
    source: Source,
    state: State,
    /// When it was taken (year, month, day): from the photo itself once it's been read, till
    /// then from the list kept of those, or else the file's own date. (0, 0, 0): not known.
    date: (u16, u8, u8),
    /// Once read: its bytes' hash (XXH64) and how it looks (a perceptual hash of its
    /// thumbnail), to find copies and look-alikes.
    fp: Option<(u64, u64)>,
}

/// A photo file's size in bytes.
fn source_size(source: &Source) -> u64 {
    match source {
        Source::Library { entry, .. } | Source::Usb { entry, .. } | Source::Boot { entry } => entry.size,
        Source::Memory(b) => b.len() as u64,
    }
}

/// "2.4 MB", "830 KB".
fn size_text(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{}.{} MB", bytes / 1_000_000, bytes % 1_000_000 / 100_000)
    } else {
        format!("{} KB", (bytes + 999) / 1000)
    }
}

/// A file's date from its FAT-style time.
fn file_date(source: &Source) -> (u16, u8, u8) {
    let t = match source {
        Source::Library { entry, .. } | Source::Usb { entry, .. } | Source::Boot { entry } => entry.mtime,
        Source::Memory(_) => 0,
    };
    if t == 0 {
        (0, 0, 0)
    } else {
        (1980 + (t >> 25) as u16, ((t >> 21) & 15) as u8, ((t >> 16) & 31) as u8)
    }
}

const LONG_MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Grid,
    View(usize),
}

/// What the grid shows (library photos only; elsewhere always All).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    All,
    Favorites,
    /// Photos taken on today's date in earlier years.
    OnThisDay,
    /// The list of albums.
    Albums,
    Album(usize),
    /// Copies of the same photo and photos that look alike, in groups.
    Duplicates,
}

fn key_of(source: &Source) -> String {
    match source {
        Source::Library { dir, entry } => format!("{}/{}", dir.name, entry.name),
        _ => String::new(),
    }
}

/// A heart, `size` across, centred at (cx, cy).
pub fn heart(c: &mut Canvas, cx: i32, cy: i32, size: i32, color: u32) {
    let r = size / 4 + 1;
    c.circle(cx - r + 1, cy - r / 2, r, color);
    c.circle(cx + r - 1, cy - r / 2, r, color);
    c.triangle([(cx - 2 * r + 1, cy - r / 4), (cx + 2 * r - 1, cy - r / 4), (cx, cy + size / 2)], color);
}

impl Photos {
    /// How a finger moving on Photos acts (touch screens): the grid scrolls, a photo being
    /// viewed swipes to the next one, the editor takes drags.
    pub fn touch_kind(&self) -> crate::touch::Kind {
        match self.mode {
            _ if self.editor.is_some() => crate::touch::Kind::Drag,
            Mode::Grid => crate::touch::Kind::Scroll,
            // Zoomed in, a finger moves the photo around.
            Mode::View(_) if self.zoom > 100 => crate::touch::Kind::Drag,
            Mode::View(_) => crate::touch::Kind::Pages,
        }
    }
}

pub struct Photos {
    photos: Vec<Photo>,
    mode: Mode,
    selected: Option<usize>,
    scroll: i32,
    /// Grid: the first photo on screen and how many fit.
    visible: (usize, usize),
    /// The viewed photo scaled to the current view area: (index, w, h, image).
    view_cache: Option<(usize, i32, i32, Image)>,
    /// The viewer's zoom (100: the whole photo fits; up to `ZOOM_MAX`), the point of the
    /// photo at the middle of the view (in ten-thousandths of its width and height, whichever
    /// copy of it is drawn), and where a drag to move it started.
    zoom: u32,
    centre: (i32, i32),
    pan_from: Option<(i32, i32, (i32, i32))>,
    /// A press on the photo, and whether the pointer has moved much since: a click zooms in
    /// where it was (or back out to the whole photo), a drag moves a zoomed photo about.
    press: Option<(i32, i32)>,
    moved: bool,
    /// A sharper copy of the viewed photo for zooming in (its index, and the copy: up to
    /// `editor::DETAIL` across), and the photo it's wanted for.
    detail: Option<(usize, Image)>,
    detail_want: Option<usize>,
    /// The zoomed view as last worked out (from what, and its pixels), so it's worked out
    /// again only when the zoom, the place or the copy changes.
    zoom_view: Option<(ZoomKey, Vec<u32>)>,
    /// The screen's own pixels to two layout pixels, as last drawn (for the zoom's "100%":
    /// one photo pixel to one of the screen's).
    scale: i32,
    last_click: Option<(usize, u64)>,
    /// Where these photos came from, e.g. "VACATION / DCIM".
    origin: String,
    max_w: usize,
    max_h: usize,
    /// The editor, when a photo is being edited (drawn over the viewer).
    editor: Option<Editor>,
    print: Option<PrintDialog>,
    pending: Option<PhotoAction>,
    /// Photos the filter hides (favorites, an album, the search).
    hidden: Vec<Photo>,
    shown: Shown,
    search: crate::textfield::TextField,
    search_focus: bool,
    /// Favorites and albums work (Theos's library is showing).
    collections: bool,
    favorites: Vec<String>,
    albums: Vec<(String, Vec<String>)>,
    /// The "Add to album" list in the viewer, with the name for a new album.
    album_popup: Option<crate::textfield::TextField>,
    /// The slideshow's choices, open under the Slideshow button.
    slide_panel: Option<crate::slidepanel::SlidePanel>,
    /// The right mouse button's menu on a photo.
    menu: Option<crate::popmenu::PopMenu>,
    /// The library in date order, newest first, under a heading for each month (else by
    /// folder and name).
    by_date: bool,
    /// When each library photo was taken, as found out so far (PhotoDates.txt), and whether
    /// that list or the order chosen has changed since it was saved.
    dates: alloc::collections::BTreeMap<String, (u16, u8, u8)>,
    dates_dirty: bool,
    /// The thumbnails and what else was found out about each photo last time
    /// (`thumbstore`, "PhotoThumbs.bin"), so they show without the photos being read again.
    store: crate::thumbstore::Store,
    store_read: bool,
    /// A date turned out different from what the photo was sorted by: sort again once the
    /// photos have all been read.
    resort: bool,
    /// The grid's layout: each photo's column and how far down it is, the month headings,
    /// and the whole height; and what it was worked out for (columns, photos, a count of
    /// changes).
    layout: Vec<(i32, i32)>,
    heads: Vec<(i32, String)>,
    layout_h: i32,
    layout_for: (i32, usize, u32),
    stamp: u32,
    /// Copies and look-alikes found once every photo was read: each group's photos (by their
    /// place in the full list, the one to keep first) and whether they're the same bytes.
    dups: Vec<(Vec<usize>, bool)>,
    /// In Duplicates: the photos to keep (the others go to the Recycle bin), and where each
    /// group's heading is in the grid.
    dup_keep: alloc::collections::BTreeSet<usize>,
    dup_heads: Vec<(i32, usize)>,
    /// The number the next photo added gets (`Photo::id`).
    next_id: usize,
}

fn ticks() -> u64 {
    TICKS.load(Relaxed)
}

fn shrink_owned(img: Image, max_w: usize, max_h: usize) -> Image {
    if img.w <= max_w && img.h <= max_h {
        img
    } else {
        img.shrink_to_fit(max_w, max_h)
    }
}

// (Cutting text to a width: `gfx::ellipsize` and `gfx::ellipsize_left`, known here too.)

impl Photos {
    /// An empty library. Photos are kept at no more than `max_w` x `max_h` (the screen size).
    pub fn new(max_w: usize, max_h: usize) -> Self {
        Self {
            photos: Vec::new(),
            mode: Mode::Grid,
            selected: None,
            scroll: 0,
            visible: (0, 0),
            view_cache: None,
            zoom: 100,
            centre: (5000, 5000),
            pan_from: None,
            press: None,
            moved: false,
            detail: None,
            detail_want: None,
            zoom_view: None,
            scale: 2,
            last_click: None,
            origin: String::new(),
            max_w,
            max_h,
            editor: None,
            print: None,
            pending: None,
            hidden: Vec::new(),
            shown: Shown::All,
            search: crate::textfield::TextField::any("", 60, false),
            search_focus: false,
            collections: false,
            favorites: Vec::new(),
            albums: Vec::new(),
            album_popup: None,
            slide_panel: None,
            menu: None,
            by_date: true,
            dates: alloc::collections::BTreeMap::new(),
            dates_dirty: false,
            store: crate::thumbstore::Store::default(),
            store_read: false,
            resort: false,
            layout: Vec::new(),
            heads: Vec::new(),
            layout_h: 0,
            layout_for: (0, 0, 0),
            stamp: 0,
            dups: Vec::new(),
            dup_keep: alloc::collections::BTreeSet::new(),
            dup_heads: Vec::new(),
            next_id: 0,
        }
    }

    /// When the library's photos were taken, as found out before (PhotoDates.txt: "order=name"
    /// if the order by name was chosen, then "YYYY-MM-DD<TAB>folder/name" a line).
    pub fn set_dates(&mut self, text: Option<&str>) {
        self.dates.clear();
        self.by_date = true;
        for line in text.unwrap_or("").lines() {
            if line.trim() == "order=name" {
                self.by_date = false;
                continue;
            }
            let Some((d, key)) = line.split_once('\t') else { continue };
            let mut p = d.split('-').filter_map(|n| n.parse::<u16>().ok());
            if let (Some(y), Some(m), Some(day)) = (p.next(), p.next(), p.next()) {
                self.dates.insert(String::from(key), (y, m as u8, day as u8));
            }
        }
        for p in self.photos.iter_mut().chain(self.hidden.iter_mut()) {
            if let Some(&d) = self.dates.get(&p.key) {
                p.date = d;
            }
        }
        self.dates_dirty = false;
        self.refilter();
    }

    fn dates_text(&self) -> String {
        let mut s = String::from(if self.by_date { "" } else { "order=name\n" });
        for (key, (y, m, d)) in &self.dates {
            s += &format!("{:04}-{:02}-{:02}\t{}\n", y, m, d, key);
        }
        s
    }

    /// A photo's file has been read: when it was taken, if the file says.
    fn note_date(&mut self, i: usize, exif: Option<(u16, u8, u8)>) {
        let Some(d) = exif else { return };
        let Some(p) = self.photos.get_mut(i) else { return };
        if p.date != d {
            p.date = d;
            self.resort = true;
        }
        if !p.key.is_empty() && self.dates.get(&p.key) != Some(&d) {
            self.dates.insert(p.key.clone(), d);
            self.dates_dirty = true;
        }
    }

    /// The photos have all been read: put them in their real date order (if any date turned
    /// out different), and have the dates saved for next time.
    fn dates_settled(&mut self) {
        if self.resort && self.by_date && self.collections && self.shown != Shown::Duplicates && matches!(self.mode, Mode::Grid) && self.editor.is_none() {
            self.resort = false;
            let keep = self.selected.and_then(|i| self.photos.get(i)).map(|p| p.order);
            self.photos.sort_by(|a, b| b.date.cmp(&a.date).then(a.order.cmp(&b.order)));
            self.selected = keep.and_then(|o| self.photos.iter().position(|p| p.order == o));
            self.stamp += 1;
        }
        if self.dates_dirty && self.collections && self.pending.is_none() {
            self.dates_dirty = false;
            self.pending = Some(PhotoAction::Dates(self.dates_text()));
        }
    }

    /// How many photos were taken on today's date in earlier years.
    fn on_this_day(&self) -> usize {
        let (y, m, d) = crate::rtc::date();
        self.photos.iter().chain(self.hidden.iter()).filter(|p| p.date.0 != 0 && p.date.0 < y && (p.date.1, p.date.2) == (m, d)).count()
    }

    /// The grid in date order with month headings (the library, when that order is chosen).
    fn dated(&self) -> bool {
        self.by_date && self.collections && !matches!(self.shown, Shown::Albums | Shown::Duplicates)
    }

    /// Find the copies and look-alikes among the photos read so far (every pair compared).
    fn find_duplicates(&mut self) {
        self.dups.clear();
        if !self.collections {
            return;
        }
        let t0 = ticks();
        let all: Vec<&Photo> = self.photos.iter().chain(self.hidden.iter()).collect();
        // (A photo not read has a key of its own, so it's no one's copy.)
        let exact: Vec<(u64, u64)> = all.iter().map(|p| p.fp.map_or((p.id as u64, u64::MAX), |f| (f.0, source_size(&p.source)))).collect();
        let look: Vec<Option<u64>> = all.iter().map(|p| p.fp.map(|f| f.1)).collect();
        let groups = crate::math::similar::groups(&exact, &look, crate::math::similar::ALIKE);
        for g in groups {
            let mut g: Vec<&Photo> = g.iter().map(|&i| all[i]).collect();
            // The one to keep first: the most pixels, then the biggest file, then the first.
            g.sort_by(|a, b| (b.src_w * b.src_h).cmp(&(a.src_w * a.src_h)).then(source_size(&b.source).cmp(&source_size(&a.source))).then(a.order.cmp(&b.order)));
            let same = g.iter().all(|p| p.fp.map(|f| f.0) == g[0].fp.map(|f| f.0) && source_size(&p.source) == source_size(&g[0].source));
            self.dups.push((g.iter().map(|p| p.id).collect(), same));
        }
        let photos: usize = self.dups.iter().map(|g| g.0.len()).sum();
        let copies = self.dups.iter().filter(|g| g.1).count();
        kprintln!("photos: {} group(s) of duplicates ({} photos; {} of exact copies) among {} in {} ms", self.dups.len(), photos, copies, all.len(), (ticks() - t0) * 1000 / HZ);
        for (g, same) in self.dups.iter().take(12) {
            let names: Vec<&str> = g.iter().filter_map(|o| all.iter().find(|p| p.id == *o)).map(|p| if p.key.is_empty() { p.name.as_str() } else { p.key.as_str() }).collect();
            kprintln!("photos: {}: {}", if *same { "same photo" } else { "look alike" }, names.join(", "));
        }
    }

    /// The Duplicates view's heading for group `g`.
    fn dup_title(&self, g: usize) -> String {
        match self.dups.get(g) {
            Some((orders, true)) => format!("The same photo, {} copies", orders.len()),
            Some((orders, false)) => format!("{} photos that look alike", orders.len()),
            None => String::new(),
        }
    }

    /// The photos of group `g` not kept (their places in the grid): what its button deletes.
    fn dup_gone(&self, g: usize) -> Vec<usize> {
        let Some((orders, _)) = self.dups.get(g) else { return Vec::new() };
        orders.iter().filter(|o| !self.dup_keep.contains(o)).filter_map(|o| self.photos.iter().position(|p| p.id == *o)).collect()
    }

    fn dup_delete_btn(&self, r: Rect, hy: i32, n: usize) -> Rect {
        let cols = Self::cols(r);
        let left = r.x + (r.w - cols * CELL_W) / 2;
        let w = text_width(&Self::delete_label(n), Size::Small, true) + 32;
        Rect::new(left + cols * CELL_W - 14 - w, Self::grid_area(r).y + hy - self.scroll + 6, w, 32)
    }

    fn delete_label(n: usize) -> String {
        if n == 1 { String::from("Delete 1 photo") } else { format!("Delete {} photos", n) }
    }

    /// In Duplicates: the "Keep" / "Delete" label on photo `i`'s thumbnail.
    fn keep_pill(&self, i: usize, r: Rect) -> Option<Rect> {
        let p = self.photos.get(i)?;
        let State::Ready { thumb, .. } = &p.state else { return None };
        let cell = self.cell_rect(i, r);
        let (bx, by) = (cell.x + (CELL_W - THUMB_W) / 2, cell.y + 8);
        let (tx, ty) = (bx + (THUMB_W - thumb.w as i32) / 2, by + (THUMB_H - thumb.h as i32) / 2);
        Some(Rect::new(tx + 6, ty + 6, 72, 26))
    }

    /// Photos at these places went to the Recycle bin: take them out (and out of their
    /// groups).
    pub fn remove_items(&mut self, gone: &[usize]) {
        let orders: Vec<usize> = gone.iter().filter_map(|&i| self.photos.get(i)).map(|p| p.id).collect();
        self.photos.retain(|p| !orders.contains(&p.id));
        for g in self.dups.iter_mut() {
            g.0.retain(|o| !orders.contains(o));
        }
        self.dups.retain(|g| g.0.len() > 1);
        self.refilter();
        // The photo being looked at went: the next one (or the grid if none is left).
        self.selected = None;
        if let Mode::View(i) = self.mode {
            self.mode = if self.photos.is_empty() { Mode::Grid } else { Mode::View(i.min(self.photos.len() - 1)) };
            self.zoom = 100;
        }
    }

    /// Photo `i` can be moved to the Recycle bin from here (it's in Theos storage).
    fn deletable(&self, i: usize) -> bool {
        matches!(self.photos.get(i).map(|p| &p.source), Some(Source::Library { .. }))
    }

    /// Photo `i` to the Recycle bin (the desktop offers Undo), if it's in Theos storage.
    fn delete(&mut self, i: usize) -> bool {
        if self.deletable(i) {
            self.pending = Some(PhotoAction::Recycle(alloc::vec![i]));
        } else {
            theos_app::notice("This photo is on a USB drive or a phone: Photos only deletes photos in Theos storage", 6);
        }
        true
    }

    /// The right mouse button on a photo (in the grid or the viewer): its menu.
    pub fn on_right_press(&mut self, x: i32, y: i32, r: Rect) -> bool {
        self.menu = None;
        if self.editor.is_some() || self.print.is_some() || self.slide_panel.is_some() {
            return false;
        }
        let (i, viewing) = match self.mode {
            Mode::Grid if self.shown != Shown::Albums => match (0..self.photos.len()).find(|&i| self.cell_rect(i, r).contains(x, y)) {
                Some(i) => (i, false),
                None => return false,
            },
            Mode::View(i) => (i, true),
            _ => return false,
        };
        self.selected = Some(i);
        let mut items = Vec::new();
        if !viewing {
            items.push(("Open", false));
        }
        if self.collections && !self.photos[i].key.is_empty() {
            items.push((if self.favorites.contains(&self.photos[i].key) { "Remove from favourites" } else { "Add to favourites" }, false));
        }
        items.push(("Print...", false));
        if self.deletable(i) {
            items.push(("Delete", true));
        }
        self.menu = Some(crate::popmenu::PopMenu::new(x, y, i, items, viewing));
        true
    }

    fn menu_choice(&mut self, what: &str, i: usize) -> bool {
        if i >= self.photos.len() {
            return true;
        }
        match what {
            "Open" => self.open_view(i),
            "Add to favourites" | "Remove from favourites" => self.toggle_favorite(i),
            "Print..." => self.pending = Some(PhotoAction::Print(i)),
            "Delete" => return self.delete(i),
            _ => {}
        }
        true
    }

    /// The viewer's Delete button (photos in Theos storage), before Add to album.
    fn delete_button(&self, r: Rect) -> Rect {
        let right = if self.collections {
            Self::album_button(r).x
        } else if Self::picture_offered() {
            Self::picture_button(r).x
        } else {
            Self::wallpaper_button(r).x
        };
        Rect::new(right - 10 - 90, r.y + 8, 90, 32)
    }

    /// The grid's Delete button, there while a photo in Theos storage is chosen: before the
    /// buttons along the top.
    fn grid_delete_button(&self, r: Rect) -> Option<Rect> {
        let i = self.selected.filter(|&i| self.deletable(i) && matches!(self.mode, Mode::Grid) && self.shown != Shown::Albums)?;
        let _ = i;
        let printing = !(self.photos.is_empty() && self.hidden.is_empty());
        let first = Self::more_buttons(r, printing)[0].0;
        Some(Rect::new(first.x - 8 - 90, first.y, 90, first.h))
    }

    /// Work out where each photo goes in the grid (and the month headings), if anything
    /// changed since it was last worked out.
    fn ensure_layout(&mut self, r: Rect) {
        let cols = Self::cols(r);
        let key = (cols, self.photos.len(), self.stamp.wrapping_mul(2) + self.dated() as u32);
        if self.layout_for == key && self.layout.len() == self.photos.len() {
            return;
        }
        self.layout_for = key;
        self.layout.clear();
        self.heads.clear();
        self.dup_heads.clear();
        let dated = self.dated();
        let dups = self.shown == Shown::Duplicates;
        let dup_at: alloc::collections::BTreeMap<usize, usize> = self.dups.iter().enumerate().flat_map(|(g, d)| d.0.iter().map(move |&o| (o, g))).collect();
        let group_of = |o: usize| dup_at.get(&o).copied();
        let mut y = 8;
        let mut col = 0;
        let mut month = None;
        let mut group = None;
        for p in &self.photos {
            if dups && group != group_of(p.id) {
                // A new group: its heading (and its button) on a row of its own.
                if col > 0 {
                    y += CELL_H;
                }
                group = group_of(p.id);
                if let Some(g) = group {
                    let title = self.dup_title(g);
                    self.heads.push((y, title));
                    self.dup_heads.push((y, g));
                }
                y += 44;
                col = 0;
            }
            if dated && month != Some((p.date.0, p.date.1)) {
                // A new month: its heading, on a row of its own.
                if col > 0 {
                    y += CELL_H;
                }
                month = Some((p.date.0, p.date.1));
                let title = if p.date.0 == 0 { String::from("No date") } else { format!("{} {}", LONG_MONTHS[(p.date.1 as usize).clamp(1, 12) - 1], p.date.0) };
                self.heads.push((y, title));
                y += 44;
                col = 0;
            }
            self.layout.push((col, y));
            col += 1;
            if col == cols {
                col = 0;
                y += CELL_H;
            }
        }
        self.layout_h = y + if col > 0 { CELL_H } else { 0 };
    }

    /// The photo a row up or down from photo `i` (the nearest column in that row).
    fn row_step(&self, i: usize, down: bool) -> usize {
        let Some(&(col, y)) = self.layout.get(i) else { return i };
        let rows = self.layout.iter().enumerate().filter(|(_, l)| if down { l.1 > y } else { l.1 < y });
        let target = if down { rows.clone().map(|(_, l)| l.1).min() } else { rows.clone().map(|(_, l)| l.1).max() };
        let Some(ty) = target else { return i };
        rows.filter(|(_, l)| l.1 == ty).min_by_key(|(_, l)| (l.0 - col).abs()).map_or(i, |(k, _)| k)
    }

    /// Favorites and albums from the library (Favorites.txt: a "folder/name" per line;
    /// Albums.txt: "[Album name]" then its photos a line each).
    /// Favourites and albums are in use (the library is shown).
    pub fn has_collections(&self) -> bool {
        self.collections
    }

    pub fn set_collections(&mut self, favorites: Option<&str>, albums: Option<&str>) {
        self.collections = true;
        self.favorites = favorites.unwrap_or("").lines().map(|l| String::from(l.trim())).filter(|l| !l.is_empty()).collect();
        self.albums.clear();
        for line in albums.unwrap_or("").lines() {
            let l = line.trim();
            if let Some(name) = l.strip_prefix('[').and_then(|n| n.strip_suffix(']')) {
                self.albums.push((String::from(name), Vec::new()));
            } else if !l.is_empty() {
                if let Some(a) = self.albums.last_mut() {
                    a.1.push(String::from(l));
                }
            }
        }
    }

    fn save_collections(&mut self) {
        let fav: String = self.favorites.iter().map(|k| format!("{}\n", k)).collect();
        let mut alb = String::new();
        for (name, keys) in &self.albums {
            alb += &format!("[{}]\n", name);
            for k in keys {
                alb += &format!("{}\n", k);
            }
        }
        self.pending = Some(PhotoAction::Collections(fav, alb));
    }

    /// Show what the tabs and search ask for: every photo goes back in order, then those
    /// that don't fit are set aside (with their thumbnails).
    fn refilter(&mut self) {
        let mut all = core::mem::take(&mut self.photos);
        all.append(&mut self.hidden);
        all.sort_by_key(|p| p.order);
        let q = self.search.text.trim().to_lowercase();
        let today = crate::rtc::date();
        let (favs, albums, shown) = (&self.favorites, &self.albums, self.shown);
        // Duplicates: each photo's group and place in it.
        let mut dup_at = alloc::collections::BTreeMap::new();
        for (g, (orders, _)) in self.dups.iter().enumerate() {
            for (k, &o) in orders.iter().enumerate() {
                dup_at.insert(o, (g, k));
            }
        }
        let in_view = |p: &Photo| match shown {
            Shown::All | Shown::Albums => true,
            Shown::Duplicates => dup_at.contains_key(&p.id),
            Shown::Favorites => favs.contains(&p.key),
            Shown::OnThisDay => p.date.0 != 0 && p.date.0 < today.0 && (p.date.1, p.date.2) == (today.1, today.2),
            Shown::Album(k) => albums.get(k).is_some_and(|a| a.1.contains(&p.key)),
        };
        let has = |p: &Photo| q.is_empty() || p.name.to_lowercase().contains(&q) || p.key.to_lowercase().contains(&q);
        // (A name or folder a slip or two from what's typed counts too: the kernel's part
        // `fuzzy.bravo`, asked for all of those at once.)
        let mut fits: Vec<bool> = all.iter().map(|p| in_view(p) && has(p)).collect();
        let maybe: Vec<usize> = (0..all.len()).filter(|&k| !fits[k] && in_view(&all[k])).collect();
        if !maybe.is_empty() {
            let keys: Vec<String> = maybe.iter().map(|&k| all[k].key.to_lowercase()).collect();
            let words: Vec<&str> = q.split_whitespace().collect();
            if let Some(slips) = crate::parts::ask("fuzzy", "near_alls", alloc::vec![crate::parts::Val::of_texts(&keys), crate::parts::Val::of_texts(&words)]) {
                for (&k, s) in maybe.iter().zip(slips.wholes()) {
                    fits[k] = s >= 0;
                }
            }
        }
        let (mut shown_photos, hidden): (Vec<Photo>, Vec<Photo>) = {
            let (yes, no): (Vec<(bool, Photo)>, Vec<(bool, Photo)>) = fits.into_iter().zip(all).partition(|(f, _)| *f);
            (yes.into_iter().map(|(_, p)| p).collect(), no.into_iter().map(|(_, p)| p).collect())
        };
        // The library by date: the newest first. Duplicates in their groups, the one to keep
        // first.
        if shown == Shown::Duplicates {
            shown_photos.sort_by_key(|p| dup_at.get(&p.id).copied());
            let in_groups: alloc::collections::BTreeSet<usize> = dup_at.keys().copied().collect();
            self.dup_keep.retain(|o| in_groups.contains(o));
            for (orders, _) in &self.dups {
                if !orders.iter().any(|o| self.dup_keep.contains(o)) {
                    self.dup_keep.insert(orders[0]);
                }
            }
        } else if self.by_date && self.collections {
            shown_photos.sort_by(|a, b| b.date.cmp(&a.date).then(a.order.cmp(&b.order)));
        }
        self.photos = shown_photos;
        self.hidden = hidden;
        self.stamp += 1;
        self.selected = None;
        self.scroll = 0;
        self.view_cache = None;
        self.mode = Mode::Grid;
    }

    fn is_favorite(&self, i: usize) -> bool {
        self.photos.get(i).is_some_and(|p| !p.key.is_empty() && self.favorites.contains(&p.key))
    }

    fn toggle_favorite(&mut self, i: usize) {
        let Some(key) = self.photos.get(i).map(|p| p.key.clone()).filter(|k| !k.is_empty()) else { return };
        match self.favorites.iter().position(|k| *k == key) {
            Some(at) => {
                self.favorites.remove(at);
            }
            None => self.favorites.push(key),
        }
        self.save_collections();
    }

    /// Replace the shown photos. They're decoded later, one per `load_next` call.
    pub fn set(&mut self, origin: String, items: Vec<(String, Source)>, open_at: Option<usize>) {
        self.editor = None;
        self.photos = items
            .into_iter()
            .enumerate()
            .map(|(order, (name, source))| Photo { key: key_of(&source), order, id: order, name, src_w: 0, src_h: 0, date: file_date(&source), source, state: State::Pending, fp: None })
            .collect();
        self.next_id = self.photos.len();
        self.dups.clear();
        self.dup_keep.clear();
        self.stamp += 1;
        self.resort = false;
        self.hidden.clear();
        self.shown = Shown::All;
        self.search = crate::textfield::TextField::any("", 60, false);
        self.search_focus = false;
        self.collections = false;
        self.album_popup = None;
        self.origin = origin;
        self.scroll = 0;
        self.view_cache = None;
        self.last_click = None;
        self.selected = open_at;
        self.mode = match open_at {
            Some(i) if i < self.photos.len() => Mode::View(i),
            _ => Mode::Grid,
        };
        kprintln!("theos: photos from {} ({} files)", self.origin, self.photos.len());
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    // ---- editing support (driven by the desktop) ---------------------------------------

    pub fn take_action(&mut self) -> Option<PhotoAction> {
        self.pending.take()
    }

    pub fn source(&self, i: usize) -> Option<&Source> {
        self.photos.get(i).map(|p| &p.source)
    }

    pub fn name(&self, i: usize) -> Option<&str> {
        self.photos.get(i).map(|p| p.name.as_str())
    }

    /// Open the editor on photo `i` (it must be loaded).
    pub fn start_edit(&mut self, i: usize, can_save: bool, can_replace: bool, has_original: bool) -> bool {
        let Some(p) = self.photos.get(i) else { return false };
        let State::Ready { image: Some(image), .. } = &p.state else { return false };
        kprintln!("editor: open {}", p.name);
        self.editor = Some(Editor::new(i, p.name.clone(), image, p.src_w, p.src_h, can_save, can_replace, has_original));
        self.mode = Mode::View(i);
        true
    }

    /// A photo is open in the editor.
    pub fn editing(&self) -> bool {
        self.editor.is_some()
    }

    pub fn end_edit(&mut self) {
        if self.editor.take().is_some() {
            kprintln!("editor: closed");
        }
    }

    /// A saved copy: add it right after the original and show it.
    pub fn insert_after(&mut self, i: usize, name: String, source: Source) {
        let at = (i + 1).min(self.photos.len());
        let order = self.photos.get(i).map(|p| p.order).unwrap_or(0);
        let date = self.photos.get(i).map_or((0, 0, 0), |p| p.date);
        let id = self.next_id;
        self.next_id += 1;
        self.photos.insert(at, Photo { key: key_of(&source), order, id, name, src_w: 0, src_h: 0, date, source, state: State::Pending, fp: None });
        self.stamp += 1;
        self.view_cache = None;
        self.mode = Mode::View(at);
        self.selected = Some(at);
    }

    /// The photo at `i` was replaced (or reverted): point it at the new file and reload it.
    pub fn replace_item(&mut self, i: usize, name: String, source: Source) {
        if let Some(p) = self.photos.get_mut(i) {
            *p = Photo { key: key_of(&source), order: p.order, id: p.id, name, src_w: 0, src_h: 0, date: p.date, source, state: State::Pending, fp: None };
            self.view_cache = None;
            self.mode = Mode::View(i);
        }
    }

    /// Mouse moved with the left button held (editor sliders and crop box; a zoomed photo
    /// moved around).
    pub fn on_drag(&mut self, x: i32, y: i32, r: Rect) -> bool {
        if self.editor.is_none() {
            if let Some((px, py)) = self.press {
                if (x - px).abs() > 4 || (y - py).abs() > 4 {
                    self.moved = true;
                }
            }
            if let (Some((x0, y0, c0)), Mode::View(i)) = (self.pan_from, self.mode) {
                let (zw, zh) = self.zoomed_size(i, r);
                self.centre = (c0.0 - ((x - x0) as i64 * 10_000 / zw.max(1) as i64) as i32, c0.1 - ((y - y0) as i64 * 10_000 / zh.max(1) as i64) as i32);
                self.clamp_centre(i, r);
                return true;
            }
        }
        self.editor.as_mut().map(|e| e.on_drag(x, y, r)).unwrap_or(false)
    }

    pub fn on_release(&mut self, r: Rect) -> bool {
        let dragged = self.pan_from.take().is_some() && self.moved;
        // A click on the photo (pressed and let go without moving): in to where it was, or
        // out to the whole photo if it's zoomed already.
        if let (Some((x, y)), false, Mode::View(i), None) = (self.press.take(), self.moved, self.mode, &self.editor) {
            return if self.zoom > 100 { self.zoom_to(i, 100, None, r) } else { self.zoom_to(i, CLICK_ZOOM, Some((x, y)), r) };
        }
        if dragged {
            // (Drawn while moving the quick way; now smoothly again.)
            return true;
        }
        self.editor.as_mut().map(|e| e.on_release()).unwrap_or(false)
    }

    /// The pointer moved with no button held (the editor's brush follows it).
    pub fn on_hover(&mut self, x: i32, y: i32, r: Rect) -> bool {
        self.editor.as_mut().map(|e| e.on_hover(x, y, r)).unwrap_or(false)
    }

    /// The viewed photo's loaded size.
    fn image_size(&self, i: usize) -> Option<(i32, i32)> {
        match &self.photos.get(i)?.state {
            State::Ready { image: Some(img), .. } => Some((img.w as i32, img.h as i32)),
            _ => None,
        }
    }

    /// How big the photo is on screen at this zoom (layout pixels across and down).
    fn zoomed_size(&self, i: usize, r: Rect) -> (i32, i32) {
        let Some((w, h)) = self.image_size(i) else { return (1, 1) };
        let ia = Self::image_area(r);
        let fit = (ia.w as i64 * 1000 / w.max(1) as i64).min(ia.h as i64 * 1000 / h.max(1) as i64);
        let k = fit * self.zoom as i64 / 100;
        ((w as i64 * k / 1000) as i32, (h as i64 * k / 1000) as i32)
    }

    /// The middle kept where the photo fills the view (no empty edge beside a zoomed photo),
    /// and in the middle across or down where it doesn't fill it.
    fn clamp_centre(&mut self, i: usize, r: Rect) {
        let ia = Self::image_area(r);
        let (zw, zh) = self.zoomed_size(i, r);
        let keep = |c: i32, view: i32, size: i32| {
            if size <= view {
                5000
            } else {
                let half = (view as i64 * 5000 / size as i64) as i32;
                c.clamp(half, 10_000 - half)
            }
        };
        self.centre = (keep(self.centre.0, ia.w, zw), keep(self.centre.1, ia.h, zh));
    }

    /// Zoom to `z` (100: the whole photo), keeping the point under (x, y) where it is if
    /// given, else the middle. True if anything changed.
    fn zoom_to(&mut self, i: usize, z: u32, at: Option<(i32, i32)>, r: Rect) -> bool {
        if self.image_size(i).is_none() {
            return false;
        }
        let z = z.clamp(100, ZOOM_MAX);
        let z = if z < 110 { 100 } else { z };
        if z == self.zoom {
            return false;
        }
        let ia = Self::image_area(r);
        let (cx, cy) = (ia.x + ia.w / 2, ia.y + ia.h / 2);
        let (zw, zh) = self.zoomed_size(i, r);
        let (x, y) = at.unwrap_or((cx, cy));
        // The photo's point under (x, y), in ten-thousandths.
        let p = (self.centre.0 as i64 + (x - cx) as i64 * 10_000 / zw.max(1) as i64, self.centre.1 as i64 + (y - cy) as i64 * 10_000 / zh.max(1) as i64);
        self.zoom = z;
        let (zw, zh) = self.zoomed_size(i, r);
        self.centre = ((p.0 - (x - cx) as i64 * 10_000 / zw.max(1) as i64) as i32, (p.1 - (y - cy) as i64 * 10_000 / zh.max(1) as i64) as i32);
        self.clamp_centre(i, r);
        true
    }

    /// Zoom in (true) or out a step (a quarter), about the middle; out to 100 fits it again.
    fn zoom_by(&mut self, inward: bool, r: Rect) -> bool {
        let Mode::View(i) = self.mode else { return false };
        let z = if inward { self.zoom * 5 / 4 } else { self.zoom * 4 / 5 };
        self.zoom_to(i, z, None, r)
    }

    /// How big the photo is shown, as a share of its own pixels to the screen's (100: each to
    /// each).
    fn shown_percent(&self, i: usize, r: Rect) -> u32 {
        let Some(p) = self.photos.get(i) else { return 100 };
        let (zw, _) = self.zoomed_size(i, r);
        (zw as i64 * self.scale.max(1) as i64 / 2 * 100 / p.src_w.max(1) as i64) as u32
    }

    /// The zoom at which one of the photo's pixels is one of the screen's ("100%").
    fn actual_zoom(&self, i: usize, r: Rect) -> u32 {
        let Some(p) = self.photos.get(i) else { return 100 };
        let Some((w, h)) = self.image_size(i) else { return 100 };
        let ia = Self::image_area(r);
        let fit = (ia.w as i64 * 1000 / w.max(1) as i64).min(ia.h as i64 * 1000 / h.max(1) as i64);
        // Layout pixels across at fit, in the screen's own; against the photo's own width.
        let fit_screen = w as i64 * fit / 1000 * self.scale.max(1) as i64 / 2;
        (p.src_w.max(1) as i64 * 100 / fit_screen.max(1)).clamp(100, ZOOM_MAX as i64) as u32
    }

    /// The zoom bar at the foot of the photo: minus, how big, plus.
    fn zoom_bar(r: Rect) -> (Rect, Rect, Rect) {
        let ia = Self::image_area(r);
        let bar = Rect::new(ia.x + ia.w / 2 - 104, ia.y + ia.h - 56, 208, 44);
        (Rect::new(bar.x + 4, bar.y + 4, 44, 36), Rect::new(bar.x + 52, bar.y + 4, 104, 36), Rect::new(bar.x + 160, bar.y + 4, 44, 36))
    }

    fn editor_action(&mut self, a: EditorAction) -> bool {
        match a {
            EditorAction::None => false,
            EditorAction::Redraw => true,
            EditorAction::Cancel => {
                self.end_edit();
                true
            }
            EditorAction::Save(choice, edits, spots) => {
                if let Some(e) = &self.editor {
                    self.pending = Some(PhotoAction::Save(e.index, choice, edits, spots));
                }
                true
            }
            EditorAction::Revert => {
                if let Some(e) = &self.editor {
                    self.pending = Some(PhotoAction::Revert(e.index));
                }
                true
            }
        }
    }

    fn edit_button(r: Rect) -> Rect {
        Rect::new(r.x + r.w - 12 - 90, r.y + 8, 90, 32)
    }

    /// What was remembered of the photos last time ("PhotoThumbs.bin"), read once.
    pub fn set_store(&mut self, read: &mut dyn FnMut() -> Option<Vec<u8>>) {
        if !self.store_read {
            self.store_read = true;
            self.store = read().map(|b| crate::thumbstore::Store::parse(&b)).unwrap_or_default();
            kprintln!("photos: {} thumbnails remembered", self.store.len());
        }
    }

    /// The remembered thumbnails to write back, once every photo has its thumbnail and some
    /// are new.
    pub fn store_to_write(&mut self) -> Option<Vec<u8>> {
        if !self.store.dirty || self.needs_loading() {
            return None;
        }
        self.store.dirty = false;
        let here: alloc::collections::BTreeSet<String> = self.photos.iter().filter_map(|p| crate::thumbstore::key(&p.source)).collect();
        let bytes = self.store.to_bytes(&|k| here.contains(k));
        kprintln!("photos: {} thumbnails kept for next time ({} KB)", self.store.len(), bytes.len() / 1024);
        Some(bytes)
    }

    /// Thumbnails remembered from last time put back without reading the photos: the ones on
    /// screen first, up to 48 at a time. True if any was.
    fn restore_kept(&mut self) -> bool {
        if self.store.len() == 0 {
            return false;
        }
        let n = self.photos.len();
        let (first, count) = self.visible;
        let mut done = 0;
        for i in (first..(first + count).min(n)).chain(0..n) {
            if done >= 48 {
                break;
            }
            if !matches!(self.photos[i].state, State::Pending) {
                continue;
            }
            let Some(k) = crate::thumbstore::key(&self.photos[i].source) else { continue };
            let Some(e) = self.store.get(&k).cloned() else { continue };
            let Some(thumb) = crate::thumbstore::picture(&e.jpeg) else {
                self.store.remove(&k);
                continue;
            };
            let p = &mut self.photos[i];
            p.src_w = (e.n[0] >> 32) as usize;
            p.src_h = (e.n[0] & 0xFFFF_FFFF) as usize;
            p.fp = (e.n[2] != 0 || e.n[3] != 0).then_some((e.n[2], e.n[3]));
            p.state = State::Ready { image: None, thumb };
            let d = e.n[1];
            self.note_date(i, (d != 0).then_some(((d >> 16) as u16, (d >> 8) as u8, d as u8)));
            done += 1;
        }
        if done > 0 && !self.needs_loading() {
            kprintln!("theos: all photos loaded");
            self.dates_settled();
            self.find_duplicates();
        }
        done > 0
    }

    /// Photo `i`'s thumbnail and what was found out about it, kept for next time.
    fn remember(&mut self, i: usize, taken: Option<(u16, u8, u8)>) {
        let Some(p) = self.photos.get(i) else { return };
        let (Some(k), State::Ready { thumb, .. }) = (crate::thumbstore::key(&p.source), &p.state) else { return };
        let date = taken.map(|(y, m, d)| (y as u64) << 16 | (m as u64) << 8 | d as u64).unwrap_or(0);
        let (h1, h2) = p.fp.unwrap_or((0, 0));
        let e = crate::thumbstore::Entry { n: [(p.src_w as u64) << 32 | p.src_h as u64, date, h1, h2], text: String::new(), jpeg: crate::thumbstore::jpeg(thumb) };
        self.store.put(k, e);
    }

    pub fn needs_loading(&self) -> bool {
        self.photos.iter().any(|p| matches!(p.state, State::Pending)) || self.needs_full().is_some() || self.editor.as_ref().is_some_and(|e| e.wants_big()) || self.detail_want.is_some()
    }

    /// Decode the next pending photos: the one being viewed on its own (full size), or else
    /// thumbnails, several at once over all the cores. Returns true if any was processed.
    pub fn load_next(&mut self, fetch: &mut dyn FnMut(&Source) -> Result<Bytes, &'static str>) -> bool {
        // The viewer zoomed in past its screen-sized copy: a sharper one, decoded again.
        if let Some(i) = self.detail_want.take() {
            if matches!(self.mode, Mode::View(v) if v == i) && !matches!(&self.detail, Some((k, _)) if *k == i) {
                let t0 = ticks();
                match self.photos.get(i).map(|p| p.source.clone()).ok_or("gone").and_then(|s| fetch(&s)).and_then(|b| image::decode(&b)) {
                    Ok(full) => {
                        let img = shrink_owned(full, crate::editor::DETAIL, crate::editor::DETAIL);
                        kprintln!("photos: a sharper copy for zooming in, {}x{} in {} ms", img.w, img.h, (ticks() - t0) * 1000 / HZ);
                        self.detail = Some((i, img));
                        self.zoom_view = None;
                    }
                    Err(e) => kprintln!("photos: no sharper copy for zooming in: {}", e),
                }
                return true;
            }
        }
        // The editor zoomed in past its small copy: the photo decoded again, kept no bigger
        // than `editor::DETAIL` across.
        if let Some(e) = self.editor.as_mut().filter(|e| e.wants_big()) {
            let i = e.index;
            let t0 = crate::interrupts::TICKS.load(core::sync::atomic::Ordering::Relaxed);
            let big = self.photos.get(i).map(|p| p.source.clone()).ok_or("gone").and_then(|s| fetch(&s)).and_then(|b| image::decode(&b));
            let e = self.editor.as_mut().unwrap();
            match big {
                Ok(full) => {
                    let img = shrink_owned(full, crate::editor::DETAIL, crate::editor::DETAIL);
                    kprintln!("editor: photo decoded again for zooming in, {}x{} in {} ms", img.w, img.h, (crate::interrupts::TICKS.load(core::sync::atomic::Ordering::Relaxed) - t0) * 1000 / crate::interrupts::HZ);
                    e.set_big(Some(img));
                }
                Err(err) => {
                    kprintln!("editor: couldn't decode the photo again for zooming in: {}", err);
                    e.set_big(None);
                }
            }
            return true;
        }
        let viewing = match self.mode {
            Mode::View(i) if matches!(self.photos[i].state, State::Pending) => Some(i),
            _ => self.needs_full(),
        };
        if viewing.is_none() && self.restore_kept() {
            return true;
        }
        if viewing.is_none() && crate::smp::threads() > 1 {
            return self.load_thumbs(fetch);
        }
        // The ones on screen first, then the rest in order.
        let (first, count) = self.visible;
        let on_screen = (first..first + count).take_while(|&k| k < self.photos.len()).find(|&k| matches!(self.photos[k].state, State::Pending));
        let Some(i) = viewing.or(on_screen).or_else(|| self.photos.iter().position(|p| matches!(p.state, State::Pending))) else {
            return false;
        };
        let t0 = ticks();
        let (max_w, max_h) = (self.max_w, self.max_h);
        let p = &mut self.photos[i];
        // The grid only needs a thumbnail: HEIC photos carry one, much quicker than the full picture.
        let want_full = viewing == Some(i);
        let mut taken = None;
        let mut bytes_hash = None;
        p.state = match fetch(&p.source).and_then(|bytes| {
            taken = image::exif_date(&bytes);
            bytes_hash = Some(crate::math::check::xxh64(&bytes, 0));
            if want_full { image::decode(&bytes).map(|f| (f.w, f.h, f)) } else { image::decode_preview(&bytes, THUMB_W as usize, THUMB_H as usize).map(|(f, (w, h))| (w, h, f)) }
        }) {
            Ok((src_w, src_h, full)) => {
                p.src_w = src_w;
                p.src_h = src_h;
                let image = shrink_owned(full, max_w, max_h);
                let thumb = image.shrink_to_fit(THUMB_W as usize, THUMB_H as usize);
                p.fp = bytes_hash.map(|b| (b, crate::math::similar::phash(&thumb.px, thumb.w, thumb.h)));
                kprintln!("theos: photo {} {}x{} loaded in {} ms", p.name, p.src_w, p.src_h, (ticks() - t0) * 1000 / HZ);
                State::Ready { image: (viewing == Some(i)).then_some(image), thumb }
            }
            Err(e) => {
                kprintln!("theos: photo {} failed: {}", p.name, e);
                State::Failed(e)
            }
        };
        if viewing == Some(i) {
            // Only the photo being looked at keeps its big copy.
            for (k, q) in self.photos.iter_mut().enumerate() {
                if let (true, State::Ready { image, .. }) = (k != i, &mut q.state) {
                    *image = None;
                }
            }
        }
        self.note_date(i, taken);
        self.remember(i, taken);
        if !self.needs_loading() {
            kprintln!("theos: all photos loaded");
            self.dates_settled();
            self.find_duplicates();
        }
        true
    }

    /// Thumbnails for the next pending photos (the ones on screen first), as many as there are
    /// cores: read one at a time (the disks belong to the first core), then decoded together,
    /// in groups whose pictures fit in about 512 MB at once.
    fn load_thumbs(&mut self, fetch: &mut dyn FnMut(&Source) -> Result<Bytes, &'static str>) -> bool {
        const BUDGET: usize = 512 << 20;
        let t0 = ticks();
        let want = crate::smp::threads().clamp(1, 16);
        let (first, count) = self.visible;
        let pending = |k: usize| matches!(self.photos[k].state, State::Pending);
        let mut order: Vec<usize> = (first..first + count).take_while(|&k| k < self.photos.len()).filter(|&k| pending(k)).collect();
        for k in 0..self.photos.len() {
            if order.len() >= want {
                break;
            }
            if pending(k) && !order.contains(&k) {
                order.push(k);
            }
        }
        order.truncate(want);
        if order.is_empty() {
            return false;
        }
        let work: Vec<(usize, Result<Bytes, &'static str>)> = order.iter().map(|&i| (i, fetch(&self.photos[i].source))).collect();
        // A decoded picture takes about 8 bytes a pixel while being made (plus the copies).
        // (A JPEG is read for its thumbnail at a fraction of its size: an eighth for a
        // camera's photo, half for a small one. A quarter's room is allowed for.)
        let estimate = |b: &Result<Bytes, &'static str>| match b {
            Ok(bytes) if image::sniff(bytes) == Some(image::Format::Jpeg) => match image::peek_size(bytes) {
                Some((w, h)) => (w / 4 + 1).saturating_mul(h / 4 + 1).saturating_mul(8) + (16 << 20),
                None => bytes.len().saturating_mul(12) + (16 << 20),
            },
            Ok(bytes) => match image::peek_size(bytes) {
                Some((w, h)) => w.saturating_mul(h).saturating_mul(8) + (16 << 20),
                None => bytes.len().saturating_mul(12) + (16 << 20),
            },
            Err(_) => 0,
        };
        let results: Vec<crate::sync::Mutex<Option<Result<(usize, usize, Image, (u64, u64)), &'static str>>>> = (0..work.len()).map(|_| crate::sync::Mutex::new(None)).collect();
        let (max_w, max_h) = (self.max_w, self.max_h);
        let mut start = 0;
        let mut groups = 0;
        while start < work.len() {
            let (mut end, mut used) = (start, 0usize);
            while end < work.len() {
                let est = estimate(&work[end].1);
                if end > start && used + est > BUDGET {
                    break;
                }
                used += est;
                end += 1;
            }
            let group = &work[start..end];
            let results = &results;
            crate::smp::run(group.len(), &|j| {
                let r = match &group[j].1 {
                    Ok(bytes) => image::decode_preview(bytes, THUMB_W as usize, THUMB_H as usize).map(|(full, (w, h))| {
                        let image = shrink_owned(full, max_w, max_h);
                        let thumb = image.shrink_to_fit(THUMB_W as usize, THUMB_H as usize);
                        // Its bytes' hash and how it looks (for Duplicates).
                        let fp = (crate::math::check::xxh64(bytes, 0), crate::math::similar::phash(&thumb.px, thumb.w, thumb.h));
                        (w, h, thumb, fp)
                    }),
                    Err(e) => Err(*e),
                };
                *results[start + j].lock() = Some(r);
            });
            start = end;
            groups += 1;
        }
        let ms = (ticks() - t0) * 1000 / HZ;
        let taken: Vec<(usize, Option<(u16, u8, u8)>)> = work.iter().map(|(i, b)| (*i, b.as_ref().ok().and_then(|bytes| image::exif_date(bytes)))).collect();
        for &(i, d) in &taken {
            self.note_date(i, d);
        }
        for (k, (i, _)) in work.iter().enumerate() {
            let p = &mut self.photos[*i];
            p.state = match results[k].lock().take() {
                Some(Ok((w, h, thumb, fp))) => {
                    p.src_w = w;
                    p.src_h = h;
                    p.fp = Some(fp);
                    kprintln!("theos: photo {} {}x{} loaded in {} ms", p.name, w, h, ms);
                    State::Ready { image: None, thumb }
                }
                Some(Err(e)) => {
                    kprintln!("theos: photo {} failed: {}", p.name, e);
                    State::Failed(e)
                }
                None => State::Failed("not decoded"),
            };
        }
        if work.len() > 1 {
            kprintln!("theos: {} photos decoded at once on {} cores ({} group{}) in {} ms", work.len(), crate::smp::threads(), groups, if groups == 1 { "" } else { "s" }, ms);
        }
        for (i, d) in taken {
            self.remember(i, d);
        }
        if !self.needs_loading() {
            kprintln!("theos: all photos loaded");
            self.dates_settled();
            self.find_duplicates();
        }
        true
    }

    /// The photo being looked at, if its big copy has to be made (again).
    fn needs_full(&self) -> Option<usize> {
        match self.mode {
            Mode::View(i) if matches!(self.photos.get(i).map(|p| &p.state), Some(State::Ready { image: None, .. })) => Some(i),
            _ => None,
        }
    }

    /// Photo `i` is ready to look at full size (Edit, Print and so on can be used).
    fn has_full(&self, i: usize) -> bool {
        matches!(self.photos.get(i).map(|p| &p.state), Some(State::Ready { image: Some(_), .. }))
    }

    /// A drive went away: photos from it that weren't loaded yet can't be anymore.
    pub fn drive_removed(&mut self, gone: &dyn Fn(u32) -> bool) {
        for p in &mut self.photos {
            if let (State::Pending, Source::Usb { drive, .. }) = (&p.state, &p.source) {
                if gone(*drive) {
                    p.state = State::Failed("Unplugged - open it again");
                }
            }
        }
    }

    fn loaded(&self) -> usize {
        self.photos.iter().filter(|p| !matches!(p.state, State::Pending)).count()
    }

    // ---- layout -----------------------------------------------------------

    fn cols(r: Rect) -> i32 {
        ((r.w - 2 * PAD) / CELL_W).max(1)
    }

    fn grid_area(r: Rect) -> Rect {
        Rect::new(r.x, r.y + HEADER_H + TOOL_H, r.w, r.h - HEADER_H - TOOL_H)
    }

    fn cell_rect(&self, i: usize, r: Rect) -> Rect {
        let cols = Self::cols(r);
        let left = r.x + (r.w - cols * CELL_W) / 2;
        // (As laid out by `ensure_layout`; plain rows until that has run.)
        let (col, y) = match self.layout.get(i) {
            Some(&l) if self.layout.len() == self.photos.len() && self.layout_for.0 == cols => l,
            _ => (i as i32 % cols, 8 + i as i32 / cols * CELL_H),
        };
        Rect::new(left + col * CELL_W, Self::grid_area(r).y + y - self.scroll, CELL_W, CELL_H)
    }

    /// The order button ("By date" / "By name") and the "On this day" one, after the tabs.
    fn order_btn(r: Rect) -> Rect {
        Rect::new(r.x + PAD + 336, r.y + HEADER_H + 7, 104, 32)
    }
    fn day_btn(r: Rect) -> Rect {
        let o = Self::order_btn(r);
        Rect::new(o.x + o.w + 8, o.y, 150, 32)
    }
    /// Whether those buttons are there: in the library, outside the albums, with room
    /// before the search box.
    fn order_shown(&self, r: Rect) -> bool {
        self.collections && !matches!(self.shown, Shown::Albums | Shown::Album(_)) && Self::order_btn(r).x + 104 + 16 < Self::search_box(r).x
    }
    fn day_shown(&self, r: Rect) -> bool {
        self.order_shown(r) && Self::day_btn(r).x + 150 + 16 < Self::search_box(r).x && (self.shown == Shown::OnThisDay || self.on_this_day() > 0)
    }
    /// "Duplicates", after those, when copies or look-alikes were found (with room for it).
    fn dup_btn(&self, r: Rect) -> Rect {
        let after = if self.day_shown(r) { Self::day_btn(r) } else { Self::order_btn(r) };
        Rect::new(after.x + after.w + 8, after.y, 124, 32)
    }
    fn dup_shown(&self, r: Rect) -> bool {
        self.collections
            && (self.shown == Shown::Duplicates || (!self.dups.is_empty() && !matches!(self.shown, Shown::Albums | Shown::Album(_))))
            && self.dup_btn(r).x + 124 + 16 < Self::search_box(r).x
    }

    /// The toolbar: the three tabs (library only) and the search box.
    fn tabs(r: Rect) -> [Rect; 3] {
        let y = r.y + HEADER_H + 7;
        [Rect::new(r.x + PAD, y, 112, 32), Rect::new(r.x + PAD + 118, y, 104, 32), Rect::new(r.x + PAD + 228, y, 92, 32)]
    }
    fn search_box(r: Rect) -> Rect {
        let w = 280.min(r.w - 380).max(140);
        Rect::new(r.x + r.w - PAD - w, r.y + HEADER_H + 6, w, 34)
    }
    fn remove_album_btn(r: Rect) -> Rect {
        let s = Self::search_box(r);
        Rect::new(s.x - 12 - 150, s.y, 150, 34)
    }
    /// The albums list: a tile per album.
    fn album_tile(r: Rect, k: usize) -> Rect {
        let a = Self::grid_area(r);
        let cols = ((r.w - 2 * PAD) / 220).max(1);
        Rect::new(r.x + PAD + (k as i32 % cols) * 220, a.y + 12 + (k as i32 / cols) * 210, 204, 196)
    }
    /// Viewer: the heart and "Add to album", left of the other buttons.
    /// "My picture" is offered once the computer has people (Settings > People).
    fn picture_offered() -> bool {
        crate::people::offered()
    }
    fn picture_button(r: Rect) -> Rect {
        let w = Self::wallpaper_button(r);
        Rect::new(w.x - 10 - 120, r.y + 8, 120, 32)
    }
    fn heart_button(r: Rect) -> Rect {
        let w = if Self::picture_offered() { Self::picture_button(r) } else { Self::wallpaper_button(r) };
        Rect::new(w.x - 10 - 44, r.y + 8, 44, 32)
    }
    fn album_button(r: Rect) -> Rect {
        let h = Self::heart_button(r);
        Rect::new(h.x - 10 - 130, r.y + 8, 130, 32)
    }
    fn album_popup_box(&self, r: Rect) -> Rect {
        let b = Self::album_button(r);
        let n = self.albums.len() as i32;
        Rect::new(b.x, b.y + b.h + 6, 300, 16 + n * 38 + 108)
    }
    fn album_row(&self, r: Rect, k: usize) -> Rect {
        let p = self.album_popup_box(r);
        Rect::new(p.x + 8, p.y + 8 + k as i32 * 38, p.w - 16, 34)
    }
    fn album_new_field(&self, r: Rect) -> Rect {
        let p = self.album_popup_box(r);
        Rect::new(p.x + 12, p.y + p.h - 92, p.w - 24, 34)
    }
    fn album_create_btn(&self, r: Rect) -> Rect {
        let p = self.album_popup_box(r);
        Rect::new(p.x + p.w - 12 - 120, p.y + p.h - 46, 120, 34)
    }

    /// For the desktop's scroll bar: (list area, how far it scrolls, where it is).
    pub fn scroll_info(&self, r: Rect) -> Option<(Rect, i32, i32)> {
        (self.editor.is_none() && self.print.is_none() && matches!(self.mode, Mode::Grid)).then(|| (Self::grid_area(r), self.max_scroll(r), self.scroll))
    }
    pub fn set_scroll(&mut self, v: i32) {
        self.scroll = v.max(0);
    }


    fn max_scroll(&self, r: Rect) -> i32 {
        if self.layout.len() == self.photos.len() && self.layout_for.0 == Self::cols(r) {
            return (self.layout_h + 16 - Self::grid_area(r).h).max(0);
        }
        let rows = (self.photos.len() as i32 + Self::cols(r) - 1) / Self::cols(r);
        (rows * CELL_H + 16 - Self::grid_area(r).h).max(0)
    }

    fn scroll_to_selected(&mut self, r: Rect) {
        if let Some(i) = self.selected {
            let cell = self.cell_rect(i, r);
            let area = Self::grid_area(r);
            if cell.y < area.y {
                self.scroll -= area.y - cell.y + 8;
            } else if cell.y + cell.h > area.y + area.h {
                self.scroll += cell.y + cell.h - (area.y + area.h) + 8;
            }
        }
        self.scroll = self.scroll.clamp(0, self.max_scroll(r));
    }

    fn back_button(r: Rect) -> Rect {
        Rect::new(r.x + 12, r.y + 8, 144, 32)
    }

    fn image_area(r: Rect) -> Rect {
        Rect::new(r.x + PAD, r.y + HEADER_H + PAD, r.w - 2 * PAD, r.h - HEADER_H - 2 * PAD)
    }

    /// Hit areas for the previous / next arrows in the viewer.
    fn arrow(r: Rect, next: bool) -> Rect {
        let ia = Self::image_area(r);
        let cx = if next { ia.x + ia.w - 36 } else { ia.x + 36 };
        Rect::new(cx - 28, ia.y + ia.h / 2 - 28, 56, 56)
    }

    // ---- drawing ----------------------------------------------------------

    pub fn draw(&mut self, c: &mut Canvas, r: Rect) {
        if let Some(e) = &mut self.editor {
            e.draw(c, r);
            return;
        }
        if matches!(self.mode, Mode::Grid) {
            self.ensure_layout(r);
            // Which photos are on screen (they're loaded first).
            let h = Self::grid_area(r).h;
            let first = self.layout.iter().position(|l| l.1 + CELL_H > self.scroll).unwrap_or(0);
            let count = self.layout[first..].iter().take_while(|l| l.1 < self.scroll + h + CELL_H).count();
            self.visible = (first, count.max(1));
        }
        match self.mode {
            Mode::Grid => self.draw_grid(c, r),
            Mode::View(i) => {
                self.draw_view(c, r, i);
                self.draw_album_popup(c, r, i);
            }
        }
        if let (Some(sp), Mode::Grid) = (&self.slide_panel, self.mode) {
            sp.draw(c, r);
        }
        if let Some(m) = &self.menu {
            m.draw(c, r);
        }
        if let Some(mut d) = self.print.take() {
            let photos = &self.photos;
            d.draw(c, r, &|i| match photos.get(i).map(|p| &p.state) {
                Some(State::Ready { thumb, .. }) => Some(Image { w: thumb.w, h: thumb.h, px: thumb.px.clone(), opaque: thumb.opaque }),
                _ => None,
            });
            self.print = Some(d);
        }
    }

    /// Open the print dialog on photo `i` with these printers.
    pub fn start_print(&mut self, i: usize, printers: alloc::vec::Vec<crate::print::PrinterInfo>) {
        self.print = Some(PrintDialog::new(i.min(self.photos.len().saturating_sub(1)), self.photos.len(), printers));
    }

    fn print_button(r: Rect) -> Rect {
        Rect::new(r.x + r.w - 12 - 90 - 10 - 90, r.y + 8, 90, 32)
    }

    fn wallpaper_button(r: Rect) -> Rect {
        Rect::new(r.x + r.w - 12 - 90 - 10 - 90 - 10 - 160, r.y + 8, 160, 32)
    }

    fn grid_print_button(r: Rect) -> Rect {
        Rect::new(r.x + r.w - PAD - 90, r.y + 8, 90, 32)
    }

    /// What else Photos does, each a button along the top before Print: bringing photos in
    /// from a phone, a camera or a USB drive (Import's window), taking photos with the
    /// computer's camera (Camera's), and the photos full screen one after another (the
    /// slideshow itself, as Photo Frame's Start begins it; no app named). Each button's words
    /// and the app it opens.
    const MORE: [(&'static str, &'static str); 3] = [("Bring in photos", "Import"), ("Camera", "Camera"), ("Slideshow", "")];

    fn more_buttons(r: Rect, printing: bool) -> [(Rect, &'static str, &'static str); 3] {
        let pb = Self::grid_print_button(r);
        let mut right = if printing { pb.x - 8 } else { pb.x + pb.w };
        let mut out = [(Rect::new(0, 0, 0, 0), "", ""); 3];
        for (k, &(label, app)) in Self::MORE.iter().enumerate().rev() {
            let w = text_width(label, Size::Small, true) + 28;
            right -= w;
            out[k] = (Rect::new(right, pb.y, w, pb.h), label, app);
            right -= 8;
        }
        out
    }

    fn draw_more_buttons(&self, c: &mut Canvas, r: Rect, printing: bool) -> i32 {
        let bs = Self::more_buttons(r, printing);
        for (k, (b, label, _)) in bs.iter().enumerate() {
            // (The first, bringing photos in, stands out when there are none yet.)
            let main = k == 0 && self.photos.is_empty();
            c.round_rect(b.x, b.y, b.w, b.h, 8, if main { rgb(52, 120, 246) } else { rgb(226, 230, 236) });
            c.text_centered(b.x + b.w / 2, b.y + 7, label, Size::Small, true, if main { rgb(255, 255, 255) } else { INK });
        }
        bs[0].0.x
    }

    fn slide_action(&mut self, a: crate::slidepanel::PanelAction) -> bool {
        use crate::slidepanel::PanelAction;
        match a {
            PanelAction::None => false,
            PanelAction::Redraw => true,
            PanelAction::Close => {
                self.slide_panel = None;
                true
            }
            PanelAction::Start { these } => {
                self.slide_panel = None;
                self.pending = Some(PhotoAction::Slideshow(if these { (0..self.photos.len()).collect() } else { Vec::new() }));
                true
            }
        }
    }

    fn print_action(&mut self, a: PrintAction) -> bool {
        match a {
            PrintAction::None => false,
            PrintAction::Redraw => true,
            PrintAction::Cancel => {
                self.print = None;
                true
            }
            PrintAction::Print { indices, layout, printer } => {
                self.print = None;
                self.pending = Some(PhotoAction::DoPrint { indices, layout, printer });
                true
            }
        }
    }

    fn draw_toolbar(&self, c: &mut Canvas, r: Rect) {
        let y = r.y + HEADER_H;
        c.fill_rect(r.x, y, r.w, TOOL_H, rgb(248, 249, 251));
        c.fill_rect(r.x, y + TOOL_H - 1, r.w, 1, rgb(228, 231, 236));
        if self.collections {
            let labels = ["All photos", "Favorites", "Albums"];
            let on = match self.shown {
                Shown::All => 0,
                Shown::OnThisDay | Shown::Duplicates => 9,
                Shown::Favorites => 1,
                Shown::Albums | Shown::Album(_) => 2,
            };
            for (k, t) in Self::tabs(r).iter().enumerate() {
                c.round_rect(t.x, t.y, t.w, t.h, 16, if k == on { crate::gfx::accent() } else { rgb(232, 235, 240) });
                c.text_centered(t.x + t.w / 2, t.y + 7, labels[k], Size::Small, true, if k == on { rgb(255, 255, 255) } else { INK });
            }
            // The order (newest first under month headings, or by folder and name), and
            // photos from this day in earlier years, when there are some.
            if self.order_shown(r) {
                let o = Self::order_btn(r);
                c.round_rect(o.x, o.y, o.w, o.h, 8, rgb(255, 255, 255));
                c.outline_rect(o.x, o.y, o.w, o.h, rgb(214, 218, 226));
                c.text_centered(o.x + o.w / 2, o.y + 7, if self.by_date { "By date" } else { "By name" }, Size::Small, true, INK);
            }
            if self.day_shown(r) {
                let d = Self::day_btn(r);
                let on = self.shown == Shown::OnThisDay;
                c.round_rect(d.x, d.y, d.w, d.h, 16, if on { crate::gfx::accent() } else { rgb(255, 236, 200) });
                c.text_centered(d.x + d.w / 2, d.y + 7, "On this day", Size::Small, true, if on { rgb(255, 255, 255) } else { rgb(120, 70, 0) });
            }
            if self.dup_shown(r) {
                let d = self.dup_btn(r);
                let on = self.shown == Shown::Duplicates;
                c.round_rect(d.x, d.y, d.w, d.h, 16, if on { crate::gfx::accent() } else { rgb(228, 236, 250) });
                c.text_centered(d.x + d.w / 2, d.y + 7, "Duplicates", Size::Small, true, if on { rgb(255, 255, 255) } else { rgb(30, 70, 140) });
            }
            if let Shown::Album(k) = self.shown {
                let t = Self::tabs(r)[2];
                let name = self.albums.get(k).map(|a| a.0.as_str()).unwrap_or("");
                let name = ellipsize(name, Self::remove_album_btn(r).x - t.x - t.w - 40, Size::Small, true);
                c.text(t.x + t.w + 14, t.y + 7, &format!("> {}", name), Size::Small, true, INK);
                let b = Self::remove_album_btn(r);
                c.round_rect(b.x, b.y, b.w, b.h, 8, rgb(232, 235, 240));
                c.text_centered(b.x + b.w / 2, b.y + 8, "Remove album", Size::Small, true, INK);
            }
        }
        let sb = Self::search_box(r);
        if self.search_focus {
            c.round_rect_alpha(sb.x - 3, sb.y - 3, sb.w + 6, sb.h + 6, 9, crate::gfx::accent(), 90);
        }
        self.search.draw(c, sb);
        if self.search.text.is_empty() && !self.search_focus {
            c.text(sb.x + 12, sb.y + 8, "Search photos", Size::Small, false, rgb(160, 166, 176));
        }
    }

    fn draw_albums(&self, c: &mut Canvas, r: Rect) {
        let a = Self::grid_area(r);
        if self.albums.is_empty() {
            c.text_centered(a.x + a.w / 2, a.y + 70, "No albums yet.", Size::Medium, true, INK);
            c.text_centered(a.x + a.w / 2, a.y + 104, "Open a photo and click \"Add to album\" to start one.", Size::Small, false, INK_DIM);
            return;
        }
        for (k, (name, keys)) in self.albums.iter().enumerate() {
            let t = Self::album_tile(r, k);
            c.round_rect(t.x, t.y, t.w, t.h, 12, rgb(255, 255, 255));
            c.round_rect(t.x + 10, t.y + 10, t.w - 20, 130, 8, rgb(232, 235, 240));
            // The cover: the album's first photo, if its thumbnail is loaded.
            let cover = keys.first().and_then(|k0| self.photos.iter().chain(self.hidden.iter()).find(|p| &p.key == k0));
            if let Some(Photo { state: State::Ready { thumb, .. }, .. }) = cover {
                let (tx, ty) = (t.x + 10 + (t.w - 20 - thumb.w as i32) / 2, t.y + 10 + (130 - thumb.h as i32) / 2);
                c.draw_image(thumb, tx, ty);
            }
            let label = ellipsize(name, t.w - 20, Size::Small, true);
            c.text(t.x + 12, t.y + 150, &label, Size::Small, true, INK);
            let n = keys.len();
            c.text(t.x + 12, t.y + 172, &if n == 1 { String::from("1 photo") } else { format!("{} photos", n) }, Size::Small, false, INK_DIM);
        }
    }

    fn draw_grid(&self, c: &mut Canvas, r: Rect) {
        if self.photos.is_empty() && self.hidden.is_empty() {
            self.draw_more_buttons(c, r, false);
            c.text_centered(r.x + r.w / 2, r.y + r.h / 2 - 30, "No photos yet.", Size::Medium, true, INK);
            c.text_centered(
                r.x + r.w / 2,
                r.y + r.h / 2,
                "Plug in a phone, a camera or a USB drive, then click Bring in photos.",
                Size::Small,
                false,
                INK_DIM,
            );
            return;
        }

        let n = self.photos.len();
        let title = if n == 1 { String::from("1 photo") } else { format!("{} photos", n) };
        let tw = c.text(r.x + PAD, r.y + 14, &title, Size::Medium, true, INK);
        let loaded = self.loaded();
        let sub = if loaded < n {
            format!("{}   |   loading {} of {}...", self.origin, loaded + 1, n)
        } else {
            self.origin.clone()
        };
        let pb = Self::grid_print_button(r);
        c.round_rect(pb.x, pb.y, pb.w, pb.h, 8, rgb(226, 230, 236));
        c.text_centered(pb.x + pb.w / 2, pb.y + 7, "Print", Size::Small, true, INK);
        let first = self.draw_more_buttons(c, r, true);
        let first = self.grid_delete_button(r).map_or(first, |b| b.x);
        let sub = ellipsize(&sub, (first - 24 - (r.x + PAD + tw + 16)).max(0), Size::Small, false);
        let sub_end = c.text(r.x + PAD + tw + 16, r.y + 17, &sub, Size::Small, false, INK_DIM);
        // (How to open one, where there's room for it.)
        let hint = if crate::clicks::one_click() { "Click a photo to view it" } else { "Double-click a photo to view it" };
        let hw = text_width(hint, Size::Small, false);
        if let Some(db) = self.grid_delete_button(r) {
            // (A photo is chosen: Delete in the hint's place.)
            c.round_rect(db.x, db.y, db.w, db.h, 8, rgb(252, 232, 230));
            c.text_centered(db.x + db.w / 2, db.y + 7, "Delete", Size::Small, true, rgb(200, 50, 40));
        } else if first - 16 - hw > r.x + PAD + tw + 16 + sub_end + 24 {
            c.text(first - 16 - hw, r.y + 17, hint, Size::Small, false, INK_DIM);
        }
        c.fill_rect(r.x, r.y + HEADER_H - 1, r.w, 1, rgb(228, 231, 236));
        self.draw_toolbar(c, r);
        if self.shown == Shown::Albums {
            self.draw_albums(c, r);
            return;
        }
        if self.photos.is_empty() {
            let msg = match self.shown {
                _ if !self.search.text.trim().is_empty() => "No photo's name or folder has those words.",
                Shown::Favorites => "No favorites yet: open a photo and click the heart.",
                Shown::Album(_) => "This album is empty.",
                Shown::Duplicates => "No copies left: every photo is different.",
                _ => "",
            };
            let a = Self::grid_area(r);
            c.text_centered(a.x + a.w / 2, a.y + 80, msg, Size::Small, false, INK_DIM);
            return;
        }

        let area = Self::grid_area(r);
        c.set_clip(area);
        // The month headings (the library by date).
        let left = r.x + (r.w - Self::cols(r) * CELL_W) / 2;
        for (hy, title) in &self.heads {
            let y = area.y + hy - self.scroll;
            if y + 44 >= area.y && y <= area.y + area.h {
                c.text(left + 14, y + 12, title, Size::Medium, true, INK);
            }
        }
        // Duplicates: each group's button for the photos not kept.
        for &(hy, g) in &self.dup_heads {
            let gone = self.dup_gone(g);
            let b = self.dup_delete_btn(r, hy, gone.len());
            if gone.is_empty() || b.y + b.h < area.y || b.y > area.y + area.h {
                continue;
            }
            c.round_rect(b.x, b.y, b.w, b.h, 8, rgb(200, 60, 50));
            c.text_centered(b.x + b.w / 2, b.y + 7, &Self::delete_label(gone.len()), Size::Small, true, rgb(255, 255, 255));
        }
        for (i, p) in self.photos.iter().enumerate() {
            let cell = self.cell_rect(i, r);
            if cell.y + cell.h < area.y || cell.y > area.y + area.h {
                continue;
            }
            if self.selected == Some(i) {
                c.round_rect_alpha(cell.x + 4, cell.y, cell.w - 8, cell.h - 4, 10, crate::gfx::accent(), 45);
            }
            let (bx, by) = (cell.x + (CELL_W - THUMB_W) / 2, cell.y + 8);
            match &p.state {
                State::Ready { thumb: t, .. } => {
                    let (tx, ty) = (bx + (THUMB_W - t.w as i32) / 2, by + (THUMB_H - t.h as i32) / 2);
                    c.fill_rect_alpha(tx + 2, ty + 3, t.w as i32, t.h as i32, 0, 50); // shadow
                    if !t.opaque {
                        c.fill_rect(tx, ty, t.w as i32, t.h as i32, rgb(236, 238, 242));
                    }
                    c.draw_image(t, tx, ty);
                    if !p.key.is_empty() && self.favorites.contains(&p.key) {
                        c.circle(tx + t.w as i32 - 14, ty + 14, 11, rgb(255, 255, 255));
                        heart(c, tx + t.w as i32 - 14, ty + 14, 14, rgb(226, 62, 84));
                    }
                }
                State::Pending => {
                    c.round_rect(bx, by, THUMB_W, THUMB_H, 8, rgb(240, 242, 245));
                    c.text_centered(bx + THUMB_W / 2, by + THUMB_H / 2 - 8, "Loading...", Size::Small, false, INK_DIM);
                }
                State::Failed(e) => {
                    c.round_rect(bx, by, THUMB_W, THUMB_H, 8, rgb(236, 238, 242));
                    c.text_centered(bx + THUMB_W / 2, by + THUMB_H / 2 - 18, "Can't open", Size::Small, true, INK_DIM);
                    let msg = ellipsize(e, THUMB_W - 12, Size::Small, false);
                    c.text_centered(bx + THUMB_W / 2, by + THUMB_H / 2 + 2, &msg, Size::Small, false, INK_DIM);
                }
            }
            if self.shown == Shown::Duplicates {
                // Keep or delete, on the thumbnail; its size and file size under it.
                if let Some(k) = self.keep_pill(i, r) {
                    let keep = self.dup_keep.contains(&p.id);
                    c.round_rect(k.x, k.y, k.w, k.h, 13, if keep { rgb(30, 140, 70) } else { rgb(255, 255, 255) });
                    c.text_centered(k.x + k.w / 2, k.y + 4, if keep { "Keep" } else { "Delete" }, Size::Small, true, if keep { rgb(255, 255, 255) } else { rgb(200, 60, 50) });
                }
                let label = ellipsize(&format!("{} x {}, {}", p.src_w, p.src_h, size_text(source_size(&p.source))), CELL_W - 16, Size::Small, false);
                c.text_centered(cell.x + CELL_W / 2, cell.y + THUMB_H + 16, &label, Size::Small, false, INK);
                continue;
            }
            let label = ellipsize(&p.name, CELL_W - 16, Size::Small, false);
            c.text_centered(cell.x + CELL_W / 2, cell.y + THUMB_H + 16, &label, Size::Small, false, INK);
        }


        c.set_clip(r);
    }

    fn draw_view(&mut self, c: &mut Canvas, r: Rect, i: usize) {
        c.fill_rect(r.x, r.y, r.w, r.h, VIEW_BG);
        c.fill_rect(r.x, r.y, r.w, HEADER_H, VIEW_BAR);

        // Back button
        let b = Self::back_button(r);
        c.round_rect(b.x, b.y, b.w, b.h, 8, rgb(60, 64, 74));
        c.triangle([(b.x + 14, b.y + 16), (b.x + 22, b.y + 10), (b.x + 22, b.y + 22)], VIEW_TEXT);
        c.text(b.x + 30, b.y + 7, "All photos", Size::Small, true, VIEW_TEXT);

        // Title: name, position, size
        let p = &self.photos[i];
        let info = if p.src_w > 0 && p.date.0 != 0 {
            format!("{}   |   {} of {}   |   {} {}, {}   |   {} x {}", p.name, i + 1, self.photos.len(), &LONG_MONTHS[(p.date.1 as usize).clamp(1, 12) - 1][..3], p.date.2, p.date.0, p.src_w, p.src_h)
        } else if p.src_w > 0 {
            format!("{}   |   {} of {}   |   {} x {}", p.name, i + 1, self.photos.len(), p.src_w, p.src_h)
        } else {
            format!("{}   |   {} of {}", p.name, i + 1, self.photos.len())
        };
        // Left, between the back button and the buttons on the right.
        let right = if self.deletable(i) {
            let db = self.delete_button(r);
            c.round_rect(db.x, db.y, db.w, db.h, 8, rgb(60, 64, 74));
            c.text_centered(db.x + db.w / 2, db.y + 7, "Delete", Size::Small, true, rgb(255, 120, 110));
            db.x
        } else if self.collections {
            Self::album_button(r).x
        } else if Self::picture_offered() {
            Self::picture_button(r).x
        } else {
            Self::wallpaper_button(r).x
        };
        let left = Self::back_button(r).x + Self::back_button(r).w + 16;
        let info = ellipsize(&info, right - left - 16, Size::Small, false);
        c.text(left, r.y + 15, &info, Size::Small, false, VIEW_TEXT);
        if self.has_full(i) {
            let eb = Self::edit_button(r);
            c.round_rect(eb.x, eb.y, eb.w, eb.h, 8, crate::gfx::accent());
            c.text_centered(eb.x + eb.w / 2, eb.y + 7, "Edit", Size::Small, true, rgb(255, 255, 255));
            let pb = Self::print_button(r);
            c.round_rect(pb.x, pb.y, pb.w, pb.h, 8, rgb(60, 64, 74));
            c.text_centered(pb.x + pb.w / 2, pb.y + 7, "Print", Size::Small, true, VIEW_TEXT);
            let wb = Self::wallpaper_button(r);
            c.round_rect(wb.x, wb.y, wb.w, wb.h, 8, rgb(60, 64, 74));
            c.text_centered(wb.x + wb.w / 2, wb.y + 7, "Desktop picture", Size::Small, true, VIEW_TEXT);
            if Self::picture_offered() {
                let mb = Self::picture_button(r);
                c.round_rect(mb.x, mb.y, mb.w, mb.h, 8, rgb(60, 64, 74));
                c.text_centered(mb.x + mb.w / 2, mb.y + 7, "My picture", Size::Small, true, VIEW_TEXT);
            }
        }
        if self.collections && !self.photos[i].key.is_empty() {
            let hb = Self::heart_button(r);
            c.round_rect(hb.x, hb.y, hb.w, hb.h, 8, rgb(60, 64, 74));
            if self.is_favorite(i) {
                heart(c, hb.x + hb.w / 2, hb.y + hb.h / 2, 18, rgb(240, 70, 96));
            } else {
                heart(c, hb.x + hb.w / 2, hb.y + hb.h / 2, 18, VIEW_TEXT);
                heart(c, hb.x + hb.w / 2, hb.y + hb.h / 2 + 1, 12, rgb(60, 64, 74));
            }
            let ab = Self::album_button(r);
            c.round_rect(ab.x, ab.y, ab.w, ab.h, 8, rgb(60, 64, 74));
            c.text_centered(ab.x + ab.w / 2, ab.y + 7, "Add to album", Size::Small, true, VIEW_TEXT);
        }

        let ia = Self::image_area(r);
        match &self.photos[i].state {
            State::Pending | State::Ready { image: None, .. } => {
                c.text_centered(ia.x + ia.w / 2, ia.y + ia.h / 2 - 10, "Loading...", Size::Medium, true, VIEW_TEXT);
            }
            State::Ready { image: Some(img), .. } => {
                // (The photo is fitted to its place in the screen's own pixels: at a larger
                // size of things that's more of them than the place is laid out in, and
                // the photo is as sharp as the screen can show it.)
                let d = c.device_rect(ia);
                let stale = !matches!(&self.view_cache, Some((ci, w, h, _)) if *ci == i && *w == d.w && *h == d.h);
                if stale {
                    let scaled = img.shrink_to_fit(d.w.max(1) as usize, d.h.max(1) as usize);
                    self.view_cache = Some((i, d.w, d.h, scaled));
                }
                self.scale = c.scale as i32;
                if self.zoom > 100 {
                    // Zoomed: the part of the photo round `centre`, from the sharper copy
                    // once it's here (asked for as soon as the screen shows more of the
                    // photo's pixels than its screen-sized copy has), worked out again only
                    // when something changed; smoothly, or each screen pixel from the
                    // nearest photo pixel while it's being moved and when it's enlarged
                    // past four times.
                    let (zw, zh) = self.zoomed_size(i, r);
                    let (dzw, dzh) = (zw as i64 * c.scale as i64 / 2, zh as i64 * c.scale as i64 / 2);
                    let sharp = matches!(&self.detail, Some((k, _)) if *k == i);
                    if !sharp && dzw > img.w as i64 && self.photos[i].src_w > img.w {
                        self.detail_want = Some(i);
                    }
                    let src = match &self.detail {
                        Some((k, big)) if *k == i => big,
                        _ => img,
                    };
                    let quick = self.moved && self.pan_from.is_some();
                    let key = ZoomKey { i, zoom: self.zoom, centre: self.centre, d: (d.x, d.y, d.w, d.h), sharp, quick };
                    if self.zoom_view.as_ref().map(|z| z.0) != Some(key) {
                        let px = zoom_pixels(src, d.w.max(0) as usize, d.h.max(0) as usize, self.centre, dzw, dzh, !quick);
                        self.zoom_view = Some((key, px));
                    }
                    if let Some((_, px)) = &self.zoom_view {
                        let (cw, chh) = (c.w as i32, c.px.len() as i32 / (c.w as i32).max(1));
                        for row in 0..d.h {
                            let sy = d.y + row;
                            if sy < 0 || sy >= chh {
                                continue;
                            }
                            let (x0, x1) = (d.x.max(0), (d.x + d.w).min(cw));
                            if x1 <= x0 {
                                continue;
                            }
                            let from = (row * d.w + (x0 - d.x)) as usize;
                            let at = sy as usize * c.w + x0 as usize;
                            c.px[at..at + (x1 - x0) as usize].copy_from_slice(&px[from..from + (x1 - x0) as usize]);
                        }
                    }
                } else if let Some((_, _, _, s)) = &self.view_cache {
                    // (How big it is as things are laid out, for its place; its pixels go on
                    // the screen as they are.)
                    let (lw, lh) = (s.w as i32 * 2 / c.scale as i32, s.h as i32 * 2 / c.scale as i32);
                    let (x, y) = (ia.x + (ia.w - lw) / 2, ia.y + (ia.h - lh) / 2);
                    if !s.opaque {
                        // Light checkerboard behind transparent images
                        for ty in (0..lh).step_by(16) {
                            for tx in (0..lw).step_by(16) {
                                let shade = if (tx / 16 + ty / 16) % 2 == 0 { rgb(200, 200, 204) } else { rgb(160, 160, 166) };
                                c.fill_rect(x + tx, y + ty, 16.min(lw - tx), 16.min(lh - ty), shade);
                            }
                        }
                    }
                    c.draw_image_sharp(s, Some(s), x, y);
                }
            }
            State::Failed(e) => {
                c.text_centered(ia.x + ia.w / 2, ia.y + ia.h / 2 - 24, "Can't open this file", Size::Medium, true, VIEW_TEXT);
                c.text_centered(ia.x + ia.w / 2, ia.y + ia.h / 2 + 8, e, Size::Small, false, rgb(170, 176, 186));
            }
        }

        // The zoom bar: minus, how big (the whole photo, or how many of its pixels to one of
        // the screen's: 100% is each to each), plus. Frosted, at the photo's foot.
        if self.has_full(i) {
            let (minus, label, plus) = Self::zoom_bar(r);
            let bar = Rect::new(minus.x - 4, minus.y - 4, plus.x + plus.w + 4 - (minus.x - 4), minus.h + 8);
            c.shadow(bar.x, bar.y + 3, bar.w, bar.h, bar.h / 2, 12, 70);
            c.glass(bar.x, bar.y, bar.w, bar.h, bar.h / 2, rgb(28, 30, 38), 190);
            let can_out = self.zoom > 100;
            let can_in = self.zoom < ZOOM_MAX;
            let ink = |on: bool| if on { rgb(240, 242, 246) } else { rgb(110, 114, 124) };
            let (mx, my) = (minus.x + minus.w / 2, minus.y + minus.h / 2);
            c.line_thick(mx - 8, my, mx + 8, my, 3, ink(can_out));
            let (px, py) = (plus.x + plus.w / 2, plus.y + plus.h / 2);
            c.line_thick(px - 8, py, px + 8, py, 3, ink(can_in));
            c.line_thick(px, py - 8, px, py + 8, 3, ink(can_in));
            let text = if self.zoom == 100 { String::from("Whole photo") } else { format!("{}%", self.shown_percent(i, r)) };
            c.round_rect_alpha(label.x, label.y + 2, label.w, label.h - 4, (label.h - 4) / 2, rgb(255, 255, 255), 26);
            c.text_centered(label.x + label.w / 2, label.y + 8, &text, Size::Small, true, VIEW_TEXT);
        }

        // Prev / next arrows
        for next in [false, true] {
            let show = if next { i + 1 < self.photos.len() } else { i > 0 };
            if !show {
                continue;
            }
            let a = Self::arrow(r, next);
            let (cx, cy) = (a.x + a.w / 2, a.y + a.h / 2);
            c.circle_alpha(cx, cy, 24, 0, 140);
            let pts = if next {
                [(cx - 5, cy - 10), (cx - 5, cy + 10), (cx + 9, cy)]
            } else {
                [(cx + 5, cy - 10), (cx + 5, cy + 10), (cx - 9, cy)]
            };
            c.triangle(pts, rgb(255, 255, 255));
        }
    }

    /// The "Add to album" list: each album with a tick if this photo is in it, then a box
    /// for a new album's name.
    fn draw_album_popup(&self, c: &mut Canvas, r: Rect, i: usize) {
        let Some(field) = &self.album_popup else { return };
        let key = &self.photos[i].key;
        let p = self.album_popup_box(r);
        c.shadow(p.x, p.y + 4, p.w, p.h, 12, 16, 90);
        c.round_rect(p.x, p.y, p.w, p.h, 12, rgb(255, 255, 255));
        for (k, (name, keys)) in self.albums.iter().enumerate() {
            let row = self.album_row(r, k);
            let on = keys.contains(key);
            c.round_rect(row.x + 6, row.y + 7, 20, 20, 5, if on { crate::gfx::accent() } else { rgb(214, 218, 226) });
            if on {
                c.line_thick(row.x + 10, row.y + 17, row.x + 15, row.y + 22, 2, rgb(255, 255, 255));
                c.line_thick(row.x + 15, row.y + 22, row.x + 22, row.y + 12, 2, rgb(255, 255, 255));
            }
            let label = ellipsize(name, row.w - 50, Size::Small, false);
            c.text(row.x + 38, row.y + 8, &label, Size::Small, false, INK);
        }
        let nf = self.album_new_field(r);
        c.text(nf.x, nf.y - 22, "New album", Size::Small, true, INK);
        field.draw(c, nf);
        if field.text.is_empty() {
            c.text(nf.x + 12, nf.y + 8, "A name, like \"Grandkids\"", Size::Small, false, rgb(160, 166, 176));
        }
        let cb = self.album_create_btn(r);
        c.round_rect(cb.x, cb.y, cb.w, cb.h, 8, if field.text.trim().is_empty() { rgb(200, 206, 214) } else { crate::gfx::accent() });
        c.text_centered(cb.x + cb.w / 2, cb.y + 8, "Create", Size::Small, true, rgb(255, 255, 255));
    }

    /// The viewer's photo joins or leaves album `k`.
    fn toggle_in_album(&mut self, i: usize, k: usize) {
        let Some(key) = self.photos.get(i).map(|p| p.key.clone()) else { return };
        if let Some((_, keys)) = self.albums.get_mut(k) {
            match keys.iter().position(|x| *x == key) {
                Some(at) => {
                    keys.remove(at);
                }
                None => keys.push(key),
            }
            self.save_collections();
        }
    }

    fn create_album(&mut self, i: usize) {
        let Some(field) = &self.album_popup else { return };
        let name: String = field.text.trim().chars().filter(|c| *c != '[' && *c != ']').collect();
        if name.is_empty() {
            return;
        }
        let Some(key) = self.photos.get(i).map(|p| p.key.clone()) else { return };
        match self.albums.iter().position(|a| a.0.eq_ignore_ascii_case(&name)) {
            Some(k) => {
                if !self.albums[k].1.contains(&key) {
                    self.albums[k].1.push(key);
                }
            }
            None => self.albums.push((name, alloc::vec![key])),
        }
        self.album_popup = Some(crate::textfield::TextField::any("", 40, true));
        self.save_collections();
    }

    // ---- input ------------------------------------------------------------

    fn open_view(&mut self, i: usize) {
        self.mode = Mode::View(i);
        self.zoom = 100;
        self.centre = (5000, 5000);
        self.pan_from = None;
        self.press = None;
        // (Another photo's sharper copy and zoomed view are let go.)
        if !matches!(&self.detail, Some((k, _)) if *k == i) {
            self.detail = None;
        }
        self.zoom_view = None;
        self.selected = Some(i);
        kprintln!("theos: view photo {}", self.photos[i].name);
    }

    fn back_to_grid(&mut self, r: Rect) {
        self.mode = Mode::Grid;
        self.view_cache = None;
        self.detail = None;
        self.zoom_view = None;
        self.zoom = 100;
        self.scroll_to_selected(r);
        kprintln!("theos: photo grid");
    }

    fn step(&mut self, delta: i32) -> bool {
        if let Mode::View(i) = self.mode {
            let j = i as i32 + delta;
            if j >= 0 && (j as usize) < self.photos.len() {
                self.open_view(j as usize);
                return true;
            }
        }
        false
    }

    /// Left button pressed at (x, y) inside the app area `r`. Returns true if a redraw is needed.
    pub fn on_press(&mut self, x: i32, y: i32, r: Rect, now: u64) -> bool {
        if let Some(e) = &mut self.editor {
            let a = e.on_press(x, y, r);
            return self.editor_action(a);
        }
        if let Some(d) = &mut self.print {
            let a = d.on_press(x, y, r);
            return self.print_action(a);
        }
        if let Some(sp) = &mut self.slide_panel {
            let a = sp.on_press(x, y, r);
            return self.slide_action(a);
        }
        // A right-click menu: a line chosen, or a click elsewhere closes it.
        if let Some(m) = self.menu.take() {
            if let Some(what) = m.item_at(x, y, r) {
                return self.menu_choice(what, m.target);
            }
            return true;
        }
        if let Mode::View(i) = self.mode {
            if self.deletable(i) && self.delete_button(r).contains(x, y) {
                return self.delete(i);
            }
        }
        if let (Some(b), Some(i)) = (self.grid_delete_button(r), self.selected) {
            if b.contains(x, y) {
                return self.delete(i);
            }
        }
        // The "Add to album" list takes clicks first; outside it, it closes.
        if let (Some(_), Mode::View(i)) = (&self.album_popup, self.mode) {
            if let Some(k) = (0..self.albums.len()).find(|&k| self.album_row(r, k).contains(x, y)) {
                self.toggle_in_album(i, k);
                return true;
            }
            if self.album_create_btn(r).contains(x, y) {
                self.create_album(i);
                return true;
            }
            if self.album_popup_box(r).contains(x, y) {
                return true;
            }
            self.album_popup = None;
            if !Self::album_button(r).contains(x, y) {
                return true;
            }
            return true;
        }
        if matches!(self.mode, Mode::Grid) {
            // The toolbar: tabs, the search box, "Remove album", and album tiles.
            let was_focus = self.search_focus;
            self.search_focus = Self::search_box(r).contains(x, y);
            if self.search_focus {
                return true;
            }
            if self.collections {
                let tabs = Self::tabs(r);
                let pick = [Shown::All, Shown::Favorites, Shown::Albums];
                if let Some(k) = (0..3).find(|&k| tabs[k].contains(x, y)) {
                    self.shown = pick[k];
                    self.refilter();
                    return true;
                }
                if self.order_shown(r) && Self::order_btn(r).contains(x, y) {
                    self.by_date = !self.by_date;
                    self.dates_dirty = true;
                    self.refilter();
                    self.dates_settled();
                    return true;
                }
                if self.day_shown(r) && Self::day_btn(r).contains(x, y) {
                    self.shown = if self.shown == Shown::OnThisDay { Shown::All } else { Shown::OnThisDay };
                    self.refilter();
                    return true;
                }
                if self.dup_shown(r) && self.dup_btn(r).contains(x, y) {
                    self.shown = if self.shown == Shown::Duplicates { Shown::All } else { Shown::Duplicates };
                    self.refilter();
                    return true;
                }
                if self.shown == Shown::Duplicates && Self::grid_area(r).contains(x, y) {
                    for &(hy, g) in &self.dup_heads {
                        let gone = self.dup_gone(g);
                        if !gone.is_empty() && self.dup_delete_btn(r, hy, gone.len()).contains(x, y) {
                            self.pending = Some(PhotoAction::Recycle(gone));
                            return true;
                        }
                    }
                    for i in 0..self.photos.len() {
                        if self.keep_pill(i, r).is_some_and(|k| k.contains(x, y)) {
                            let o = self.photos[i].id;
                            if !self.dup_keep.remove(&o) {
                                self.dup_keep.insert(o);
                            } else if let Some((orders, _)) = self.dups.iter().find(|g| g.0.contains(&o)) {
                                // One of each group stays.
                                if !orders.iter().any(|q| self.dup_keep.contains(q)) {
                                    self.dup_keep.insert(o);
                                }
                            }
                            return true;
                        }
                    }
                }
                if let Shown::Album(k) = self.shown {
                    if Self::remove_album_btn(r).contains(x, y) && k < self.albums.len() {
                        self.albums.remove(k);
                        self.shown = Shown::Albums;
                        self.save_collections();
                        self.refilter();
                        return true;
                    }
                }
                if self.shown == Shown::Albums {
                    if let Some(k) = (0..self.albums.len()).find(|&k| Self::album_tile(r, k).contains(x, y)) {
                        self.shown = Shown::Album(k);
                        self.refilter();
                    }
                    return true;
                }
            }
            if was_focus {
                return true;
            }
        }
        if let Mode::View(i) = self.mode {
            if self.collections && !self.photos[i].key.is_empty() {
                if Self::heart_button(r).contains(x, y) {
                    self.toggle_favorite(i);
                    return true;
                }
                if Self::album_button(r).contains(x, y) {
                    self.album_popup = Some(crate::textfield::TextField::any("", 40, true));
                    return true;
                }
            }
        }
        if matches!(self.mode, Mode::Grid) {
            let printing = !(self.photos.is_empty() && self.hidden.is_empty());
            if let Some((b, _, app)) = Self::more_buttons(r, printing).into_iter().find(|(b, _, _)| b.contains(x, y)) {
                if app.is_empty() {
                    // The slideshow's choices first (Start is there).
                    let all = self.photos.len() + self.hidden.len();
                    let shown = if matches!(self.shown, Shown::Albums) { all } else { self.photos.len() };
                    self.slide_panel = Some(crate::slidepanel::SlidePanel::open(b, shown, all));
                } else {
                    theos_app::open_app(app);
                }
                return true;
            }
        }
        if !self.photos.is_empty() && match self.mode {
            Mode::View(i) => Self::print_button(r).contains(x, y) && self.has_full(i),
            Mode::Grid => Self::grid_print_button(r).contains(x, y),
        } {
            let i = match self.mode {
                Mode::View(i) => i,
                Mode::Grid => self.selected.unwrap_or(0),
            };
            self.pending = Some(PhotoAction::Print(i));
            return true;
        }
        match self.mode {
            Mode::View(i) => {
                if Self::wallpaper_button(r).contains(x, y) && self.has_full(i) {
                    self.pending = Some(PhotoAction::Wallpaper(i));
                    return true;
                }
                if Self::picture_offered() && Self::picture_button(r).contains(x, y) && self.has_full(i) {
                    self.pending = Some(PhotoAction::Picture(i));
                    return true;
                }
                if Self::edit_button(r).contains(x, y) && self.has_full(i) {
                    self.pending = Some(PhotoAction::Edit(i));
                    return true;
                }
                if Self::back_button(r).contains(x, y) {
                    self.back_to_grid(r);
                    return true;
                }
                // The zoom bar: out a step, in a step; how big: the whole photo again, or (from
                // the whole photo) each of its pixels to one of the screen's.
                if self.has_full(i) {
                    let (minus, label, plus) = Self::zoom_bar(r);
                    if minus.contains(x, y) {
                        return self.zoom_by(false, r);
                    }
                    if plus.contains(x, y) {
                        return self.zoom_by(true, r);
                    }
                    if label.contains(x, y) {
                        let z = if self.zoom > 100 { 100 } else { self.actual_zoom(i, r) };
                        return self.zoom_to(i, z, None, r);
                    }
                }
                if Self::arrow(r, false).contains(x, y) {
                    return self.step(-1);
                }
                if Self::arrow(r, true).contains(x, y) {
                    return self.step(1);
                }
                // The photo pressed: a click zooms (when it's let go without moving), a drag
                // moves a zoomed photo about.
                if Self::image_area(r).contains(x, y) && self.has_full(i) {
                    self.press = Some((x, y));
                    self.moved = false;
                    if self.zoom > 100 {
                        self.pan_from = Some((x, y, self.centre));
                    }
                }
                false
            }
            Mode::Grid => {
                if !Self::grid_area(r).contains(x, y) {
                    return false;
                }
                let hit = (0..self.photos.len()).find(|&i| self.cell_rect(i, r).contains(x, y));
                match hit {
                    Some(i) => {
                        let double = matches!(self.last_click, Some((j, t)) if j == i && crate::clicks::double(t, now));
                        self.selected = Some(i);
                        self.last_click = Some((i, now));
                        if crate::clicks::opens(double) {
                            self.last_click = None;
                            self.open_view(i);
                        }
                        true
                    }
                    None => {
                        self.last_click = None;
                        self.selected.take().is_some()
                    }
                }
            }
        }
    }

    pub fn on_wheel(&mut self, delta: i8, x: i32, y: i32, r: Rect) -> bool {
        if let Some(e) = &mut self.editor {
            return e.on_wheel(delta, r);
        }
        if self.print.is_some() {
            return false;
        }
        match self.mode {
            Mode::Grid => {
                let old = self.scroll;
                self.scroll = (self.scroll + delta as i32 * WHEEL_STEP).clamp(0, self.max_scroll(r));
                self.scroll != old
            }
            // In the viewer the wheel zooms, about the point under the pointer (the arrows,
            // the keys and a swipe go from photo to photo).
            Mode::View(i) => {
                if !Self::image_area(r).contains(x, y) {
                    return false;
                }
                let mut z = self.zoom;
                for _ in 0..delta.unsigned_abs().min(4) {
                    z = if delta < 0 { z * 5 / 4 } else { z * 4 / 5 };
                }
                self.zoom_to(i, z, Some((x, y)), r)
            }
        }
    }

    /// Scancode (set 1). None = not handled here (let the desktop deal with it),
    /// Some(redraw) = handled.
    pub fn on_key(&mut self, sc: u8, r: Rect) -> Option<bool> {
        if let Some(e) = &mut self.editor {
            let a = e.on_key(sc);
            return Some(self.editor_action(a));
        }
        if let Some(d) = &mut self.print {
            if sc & 0x80 != 0 {
                return Some(false);
            }
            let a = d.on_key(sc);
            return Some(self.print_action(a));
        }
        if let Some(sp) = &mut self.slide_panel {
            if sc & 0x80 != 0 {
                return Some(false);
            }
            let a = sp.on_key(sc);
            return Some(self.slide_action(a));
        }
        // (Any key closes a right-click menu.)
        if sc & 0x80 == 0 && self.menu.take().is_some() {
            return Some(true);
        }
        // Typing a new album's name, or in the search box.
        if let Some(field) = &mut self.album_popup {
            if let Mode::View(i) = self.mode {
                match field.on_key(sc) {
                    crate::textfield::TextEvent::Submit => self.create_album(i),
                    crate::textfield::TextEvent::Cancel => self.album_popup = None,
                    _ => {}
                }
                return Some(true);
            }
        }
        if self.search_focus && matches!(self.mode, Mode::Grid) {
            match self.search.on_key(sc) {
                crate::textfield::TextEvent::Changed => self.refilter(),
                crate::textfield::TextEvent::Cancel => {
                    self.search = crate::textfield::TextField::any("", 60, false);
                    self.search_focus = false;
                    self.refilter();
                }
                crate::textfield::TextEvent::Submit => self.search_focus = false,
                crate::textfield::TextEvent::None => {}
            }
            return Some(true);
        }
        if sc & 0x80 != 0 {
            return Some(false); // key release
        }
        match self.mode {
            Mode::View(i) => Some(match sc {
                0x53 => self.delete(i), // Delete
                // + (or =) and -: zoom (a pinch on a touch screen sends these, with Ctrl);
                // 0: fit again.
                0x0D | 0x4E => self.zoom_by(true, r),
                0x0C | 0x4A => self.zoom_by(false, r),
                0x0B => self.zoom_to(i, 100, None, r),
                0x1D => false,
                0x19 => {
                    // P: print
                    self.pending = Some(PhotoAction::Print(i));
                    true
                }
                0x12 if matches!(self.photos[i].state, State::Ready { .. }) => {
                    // E: edit
                    self.pending = Some(PhotoAction::Edit(i));
                    true
                }
                0x01 | 0x0E => {
                    // Esc / Backspace
                    self.back_to_grid(r);
                    true
                }
                0x4B | 0x49 => self.step(-1), // Left / PageUp
                0x4D | 0x51 | 0x39 => self.step(1), // Right / PageDown / Space
                _ => false,
            }),
            Mode::Grid => {
                let n = self.photos.len() as i32;
                if n == 0 {
                    return None;
                }
                let cols = Self::cols(r);
                let delta = match sc {
                    0x19 => {
                        self.pending = Some(PhotoAction::Print(self.selected.unwrap_or(0)));
                        return Some(true);
                    }
                    // Delete: the chosen photo to the Recycle bin.
                    0x53 => return Some(self.selected.is_some_and(|i| self.delete(i))),
                    0x4B => -1,
                    0x4D => 1,
                    0x48 => -cols,
                    0x50 => cols,
                    0x1C => {
                        // Enter
                        if let Some(i) = self.selected {
                            self.open_view(i);
                            return Some(true);
                        }
                        return Some(false);
                    }
                    _ => return None,
                };
                let cur = self.selected.map(|i| i as i32);
                let next = match cur {
                    None => 0,
                    // Up and down: the row above or below, as laid out (month headings
                    // make the rows uneven).
                    Some(i) if matches!(sc, 0x48 | 0x50) && self.layout.len() == self.photos.len() => self.row_step(i as usize, sc == 0x50) as i32,
                    Some(i) => (i + delta).clamp(0, n - 1),
                };
                self.selected = Some(next as usize);
                self.scroll_to_selected(r);
                Some(true)
            }
        }
    }
}
