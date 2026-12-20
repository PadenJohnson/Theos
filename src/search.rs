//! Search from the Applications menu: what's typed there finds not only apps but your things
//! too: documents, photos, songs, videos and books in Theos storage (by name), people in
//! Contacts, notes (by what's written in them), and an offer to look the words up in the
//! Discover. Each result opens in its app, at that thing.
//!
//! The files are listed once when the search starts (`Index::build`); people and notes are
//! looked through as they are at that moment (the desktop does that, it owns those apps).

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::desktop::App;
use crate::fs::DirEntry;
use crate::library::Storage;
use crate::parts::Val;
use crate::usb::Usb;

/// What a result opens.
#[derive(Clone)]
pub enum Target {
    /// A file in Theos storage (and the folder it's in): its app decides how it opens.
    File { dir: DirEntry, entry: DirEntry },
    /// A person in Contacts, a note (their places in the lists).
    Contact(usize),
    Note(usize),
    /// Look the words up in Discover.
    LookUp(String),
}

#[derive(Clone)]
pub struct Hit {
    pub app: App,
    pub title: String,
    pub detail: String,
    pub target: Target,
    /// Lower is better (0: the name starts with what was typed).
    pub rank: u8,
}

struct File {
    dir: DirEntry,
    entry: DirEntry,
    /// The name without its extension, in small letters, to search in.
    key: String,
    app: App,
    /// A song's title and artist from its tags, once read (`Index::step`); they're searched
    /// too, and shown in place of the file's name.
    song: Option<(String, String)>,
    tags_read: bool,
}

pub struct Index {
    files: Vec<File>,
    /// An encyclopedia file is there (so looking words up can be offered).
    pub has_encyclopedia: bool,
}

// What's typed and how well things match it are the kernel's part in Bravo
// `parts/search.bravo` (with `parts/fuzzy.bravo` for slips of the fingers).

/// What was typed, as words in small letters.
pub fn words(q: &str) -> Vec<String> {
    crate::parts::ask("search", "words", vec![Val::Text(String::from(q))]).map(|v| v.texts()).unwrap_or_default()
}

/// How well each of `hays` (small letters) matches the words typed: every word must be in
/// it. 0: it starts with the first word; 1: one of its words starts with it; 2: it's
/// somewhere inside. With `near`, also, when every word is near one in it but for a slip
/// or two (a name or title): 4 with one slip, 5 with more. All asked at once.
pub fn ranks<T: AsRef<str>>(hays: &[T], words: &[String], near: bool) -> Vec<Option<u8>> {
    if hays.is_empty() {
        return Vec::new();
    }
    match crate::parts::ask("search", "ranks", vec![Val::of_texts(hays), Val::of_texts(words), Val::Truth(near)]) {
        Some(v) if v.items().len() == hays.len() => v.wholes().into_iter().map(|r| u8::try_from(r).ok()).collect(),
        _ => vec![None; hays.len()],
    }
}

/// The app a file opens in (None: nothing opens it, so it isn't offered).
pub fn app_for(name: &str) -> Option<App> {
    let n = name.to_ascii_lowercase();
    let ext = n.rsplit('.').next().unwrap_or("");
    if n.starts_with("~$") || n.starts_with('.') {
        return None;
    }
    Some(match ext {
        _ if crate::image::is_photo_name(name) => App::Photos,
        _ if crate::movie::is_music(name) => App::Music,
        _ if crate::movie::is_video(name) => App::Videos,
        "epub" => App::Books,
        "zim" => App::Discover,
        "xlsx" | "csv" => App::Documents,
        "pdf" => App::Pdf,
        "bravo" => App::Bravo,
        "txt" | "md" => App::TextEdit,
        _ if crate::docapps::opens_any(name) => App::Writer,
        _ => return None,
    })
}

fn kind_word(app: App) -> &'static str {
    match app {
        App::Photos => "Photo",
        App::Music => "Song",
        App::Videos => "Video",
        App::Books => "Book",
        App::Documents => "Spreadsheet",
        App::Pdf => "PDF",
        App::TextEdit => "Text",
        App::Bravo => "Program",
        _ => "Document",
    }
}

impl Index {
    /// List every file in Theos storage that some app opens.
    pub fn build(storage: &mut Storage, usb: &mut Usb) -> Index {
        let mut has_encyclopedia = false;
        let mut files = Vec::new();
        if storage.library.is_some() {
            for (dir, entry) in storage.all_files(usb, &|n| app_for(n).is_some()) {
                let Some(app) = app_for(&entry.name) else { continue };
                if app == App::Discover {
                    has_encyclopedia = true;
                    continue;
                }
                // (A folder's cover picture isn't one of your photos.)
                if app == App::Photos && crate::movie::is_cover_name(&entry.name) {
                    continue;
                }
                let stem = entry.name.rfind('.').map_or(entry.name.as_str(), |k| &entry.name[..k]);
                let key = stem.to_lowercase().replace(['-', '_'], " ");
                files.push(File { dir, entry, key, app, song: None, tags_read: app != App::Music });
            }
        }
        Index { files, has_encyclopedia }
    }

    /// Read a few more songs' tags (their titles, artists and albums are searched too): a
    /// little each time round while the search is open. True if any were read, so what's
    /// found should be looked for again.
    pub fn step(&mut self, storage: &mut Storage, usb: &mut Usb) -> bool {
        use crate::movie::Io;
        let t0 = crate::cpu::now_us();
        let mut read_any = false;
        let mut io = crate::movie::LibIo { storage, usb };
        for f in self.files.iter_mut().filter(|f| !f.tags_read) {
            if crate::cpu::now_us() - t0 > 12_000 {
                break;
            }
            f.tags_read = true;
            read_any = true;
            let src = crate::photos::Source::Library { dir: f.dir.clone(), entry: f.entry.clone() };
            let mut read = |off: u64, len: usize| io.read(&src, off, len);
            let t = crate::media::tags::read(&mut read, f.entry.size);
            let artist = t.artist.or(t.album_artist).unwrap_or_default();
            f.key = format!("{} {} {} {}", t.title.as_deref().unwrap_or(""), artist, t.album.as_deref().unwrap_or(""), f.key).to_lowercase();
            if let Some(title) = t.title {
                f.song = Some((title, artist));
            }
        }
        read_any
    }

    /// The files matching, best first (`allowed`: the apps that may be offered, for kids mode).
    pub fn find(&self, words: &[String], allowed: &dyn Fn(App) -> bool, max: usize) -> Vec<Hit> {
        let files: Vec<&File> = self.files.iter().filter(|f| allowed(f.app)).collect();
        let keys: Vec<&str> = files.iter().map(|f| f.key.as_str()).collect();
        let found = ranks(&keys, words, true);
        let mut out: Vec<Hit> = files
            .into_iter()
            .zip(found)
            .filter_map(|(f, r)| {
                let r = r?;
                let stem = f.entry.name.rfind('.').map_or(f.entry.name.as_str(), |k| &f.entry.name[..k]);
                let place = if f.dir.name.is_empty() { String::from("Theos storage") } else { f.dir.name.clone() };
                let (title, detail) = match &f.song {
                    Some((t, a)) if !a.is_empty() => (t.clone(), format!("Song  \u{b7}  {}", a)),
                    Some((t, _)) => (t.clone(), format!("Song  \u{b7}  {}", place)),
                    // A book's file is often named like-this: show it as a title.
                    None if f.app == App::Books => (crate::docapps::title_from_name(&f.entry.name), format!("Book  \u{b7}  {}", place)),
                    None => (String::from(stem), format!("{}  \u{b7}  {}", kind_word(f.app), place)),
                };
                Some(Hit { app: f.app, title, detail, target: Target::File { dir: f.dir.clone(), entry: f.entry.clone() }, rank: r })
            })
            .collect();
        out.sort_by(|a, b| a.rank.cmp(&b.rank).then_with(|| crate::fs::natural_cmp(&a.title, &b.title)));
        out.truncate(max);
        out
    }

    /// The photos in the same folder as one of them, for the viewer's next and previous.
    pub fn photos_beside(&self, dir: &DirEntry) -> Vec<(DirEntry, DirEntry)> {
        self.files.iter().filter(|f| f.app == App::Photos && f.dir.first_cluster == dir.first_cluster && f.dir.name == dir.name).map(|f| (f.dir.clone(), f.entry.clone())).collect()
    }
}
