//! Coarse, handle-based API: one call opens a book, one call returns a chapter.

use recto_core as core;
use std::fs::File;
use std::io::BufReader;
use std::os::fd::{FromRawFd, OwnedFd};
use std::sync::{Arc, Mutex, MutexGuard};

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum BookError {
    #[error("{0}")]
    Io(String),
    #[error("{0}")]
    Unsupported(String),
    #[error("{0}")]
    Malformed(String),
    #[error("{0}")]
    Protected(String),
    #[error("{0}")]
    Password(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Stopped(String),
    #[error("{0}")]
    Storage(String),
}

impl From<core::Error> for BookError {
    fn from(e: core::Error) -> Self {
        let message = e.to_string();
        match e {
            core::Error::Io(_) => Self::Io(message),
            core::Error::Unsupported => Self::Unsupported(message),
            core::Error::Malformed(_) | core::Error::TooLarge => Self::Malformed(message),
            core::Error::Protected => Self::Protected(message),
            core::Error::Password => Self::Password(message),
            core::Error::Stopped => Self::Stopped(message),
            core::Error::NotFound => Self::NotFound(message),
            core::Error::Storage(_) => Self::Storage(message),
        }
    }
}

/// Stops [`Book::render_page`] while it runs.
#[derive(uniffi::Object, Default)]
pub struct Drawing(core::Stopper);

#[uniffi::export]
impl Drawing {
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stop(&self) {
        self.0.stop();
    }
}

#[derive(uniffi::Record)]
pub struct BookInfo {
    pub title: String,
    pub authors: Vec<String>,
    pub language: Option<String>,
    pub identifier: Option<String>,
    pub cover: Option<String>,
    pub toc: Vec<TocEntry>,
    /// Relative size of each chapter, for estimating progress.
    pub chapter_weights: Vec<u64>,
    /// Present if the book has fixed pages. Each chapter is one page then.
    pub pages: Option<Pages>,
}

#[derive(uniffi::Record)]
pub struct Pages {
    /// Pages follow each other from right to left, as in manga.
    pub right_to_left: bool,
}

/// Sizes are in the document's own units.
#[derive(uniffi::Record)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    /// The resource to show, or none if the page has to be drawn.
    pub image: Option<String>,
}

/// A part of a page: the whole would be `scale` times its size.
#[derive(uniffi::Record)]
pub struct Viewport {
    pub scale: f32,
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

/// The text of a page, as in its chapter.
#[derive(uniffi::Record)]
pub struct PageText {
    pub text: String,
    /// Left, top, right and bottom of every character.
    pub boxes: Vec<f32>,
}

#[derive(uniffi::Record)]
pub struct PageLink {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub target: String,
}

#[derive(uniffi::Record)]
pub struct TocEntry {
    pub title: String,
    pub depth: u32,
    pub chapter: u32,
    pub anchor: Option<String>,
}

/// All offsets are UTF-16 code units, the same as Kotlin string indices.
#[derive(uniffi::Record)]
pub struct Chapter {
    pub blocks: Vec<Block>,
    pub anchors: Vec<Anchor>,
    pub length: u32,
}

#[derive(uniffi::Record)]
pub struct Anchor {
    pub id: String,
    pub offset: u32,
}

#[derive(uniffi::Record)]
pub struct Block {
    pub kind: BlockKind,
    pub style: BlockStyle,
    pub text: String,
    pub spans: Vec<Span>,
    pub start: u32,
}

/// The book's own styling, in em. `None` leaves it to the reader.
#[derive(uniffi::Record)]
pub struct BlockStyle {
    pub align: Option<Align>,
    pub indent: Option<f32>,
    pub top: Option<f32>,
    pub bottom: Option<f32>,
    pub left: f32,
    pub right: f32,
    pub scale: f32,
    pub page_break: bool,
}

#[derive(uniffi::Enum)]
pub enum Align {
    Start,
    Center,
    End,
    Justify,
}

#[derive(uniffi::Enum)]
pub enum BlockKind {
    Paragraph,
    Heading { level: u8 },
    ListItem { depth: u8, marker: Option<String> },
    Quote,
    Preformatted,
    Image { path: String, alt: String },
    Separator,
}

#[derive(uniffi::Record)]
pub struct Span {
    pub start: u32,
    pub end: u32,
    /// Bit set: 1 bold, 2 italic, 4 underline, 8 strike, 16 superscript,
    /// 32 subscript, 64 monospace, 128 small capitals.
    pub style: u32,
    pub link: Option<String>,
}

#[derive(uniffi::Record)]
pub struct LinkTarget {
    pub chapter: u32,
    pub anchor: Option<String>,
}

#[derive(uniffi::Object)]
pub struct Book {
    inner: Mutex<core::Book>,
    fingerprint: String,
}

#[uniffi::export]
impl Book {
    /// Takes ownership of `fd`, which must be seekable, and closes it.
    #[uniffi::constructor]
    pub fn open(fd: i32, name: String) -> Result<Self, BookError> {
        let mut file = take(fd)?;
        let fingerprint = core::fingerprint(&mut file)?;
        Ok(Self { inner: Mutex::new(core::Book::open(BufReader::new(file), &name)?), fingerprint })
    }

    /// Like `open`, for a PDF locked with a password.
    #[uniffi::constructor]
    pub fn open_with_password(fd: i32, name: String, password: String) -> Result<Self, BookError> {
        let mut file = take(fd)?;
        let fingerprint = core::fingerprint(&mut file)?;
        let book = core::Book::open_with_password(BufReader::new(file), &name, Some(&password))?;
        Ok(Self { inner: Mutex::new(book), fingerprint })
    }

    pub fn info(&self) -> BookInfo {
        let mut book = self.lock();
        let metadata = book.metadata().clone();
        let pages = book.pages().map(|p| Pages { right_to_left: p.is_right_to_left() });
        BookInfo {
            title: metadata.title,
            authors: metadata.authors,
            language: metadata.language,
            identifier: metadata.identifier,
            cover: metadata.cover,
            toc: book
                .toc()
                .iter()
                .map(|e| TocEntry {
                    title: e.title.clone(),
                    depth: e.depth,
                    chapter: e.chapter as u32,
                    anchor: e.anchor.clone(),
                })
                .collect(),
            chapter_weights: book.chapter_weights(),
            pages,
        }
    }

    pub fn chapter(&self, index: u32) -> Result<Chapter, BookError> {
        Ok(self.lock().chapter(index as usize)?.into())
    }

    pub fn page(&self, index: u32) -> Result<Page, BookError> {
        let mut book = self.lock();
        let pages = book.pages().ok_or(core::Error::NotFound)?;
        let size = pages.size(index as usize)?;
        let image = match pages.content(index as usize) {
            core::PageContent::Image(path) => Some(path),
            core::PageContent::Drawn => None,
        };
        Ok(Page { width: size.width, height: size.height, image })
    }

    /// Draws a part of a page into memory at `address`, which must have room
    /// for four bytes for each pixel: red, green, blue and alpha. Passing the
    /// pixels back instead would copy them several times.
    pub fn render_page(&self, index: u32, view: Viewport, address: u64, length: u64, drawing: &Drawing) -> Result<(), BookError> {
        if address == 0 || length != u64::from(view.width) * u64::from(view.height) * 4 || length > MAX_RENDER {
            return Err(BookError::Io("invalid target".into()));
        }
        // SAFETY: the caller owns the memory, keeps it during the call and
        // does not touch it meanwhile. Any bytes are valid pixels.
        let target = unsafe { std::slice::from_raw_parts_mut(address as *mut u8, length as usize) };
        let view = core::Viewport {
            scale: view.scale,
            left: view.left,
            top: view.top,
            width: view.width,
            height: view.height,
        };
        let mut book = self.lock();
        Ok(book.pages().ok_or(core::Error::NotFound)?.render(index as usize, view, target, &drawing.0)?)
    }

    pub fn page_text(&self, index: u32) -> Result<PageText, BookError> {
        let mut book = self.lock();
        let text = book.chapter(index as usize)?.text();
        let boxes = book.pages().ok_or(core::Error::NotFound)?.text(index as usize)?.boxes;
        Ok(PageText { text, boxes: boxes.into_iter().flatten().collect() })
    }

    pub fn page_links(&self, index: u32) -> Result<Vec<PageLink>, BookError> {
        let mut book = self.lock();
        let links = book.pages().ok_or(core::Error::NotFound)?.links(index as usize)?;
        Ok(links
            .into_iter()
            .map(|l| {
                let [left, top, right, bottom] = l.area;
                PageLink { left, top, right, bottom, target: l.target }
            })
            .collect())
    }

    /// Where a place saved by another normalizer version is now.
    pub fn relocate(&self, position: Position) -> Result<u32, BookError> {
        let chapter = self.lock().chapter(position.chapter as usize)?;
        Ok(chapter.relocate(position.offset, &position.quote))
    }

    pub fn resource(&self, path: String) -> Result<Vec<u8>, BookError> {
        Ok(self.lock().resource(&path)?)
    }

    /// Identifies the content, also in the search index.
    pub fn fingerprint(&self) -> String {
        self.fingerprint.clone()
    }

    /// Looks for `text` in these chapters. Returns at most `limit` hits, but
    /// counts all of them.
    pub fn find(&self, text: String, chapters: Vec<u32>, limit: u32) -> Found {
        let mut found = Found { hits: Vec::new(), count: 0 };
        let Some(query) = core::Query::new(&text) else { return found };
        let mut hits = Vec::new();
        for index in chapters {
            // Taking turns, so that pages can be laid out meanwhile.
            let chapter = self.lock().chapter(index as usize);
            let Ok(chapter) = chapter else { continue };
            let room = (limit as usize).saturating_sub(hits.len());
            found.count += core::SearchText::new(chapter.text()).find(&query, index, room, &mut hits) as u32;
        }
        found.hits = hits.into_iter().map(Into::into).collect();
        found
    }

    /// Where a name was met before the place at `before_offset` in chapter
    /// `before_chapter`, so that nothing later is given away. Written with a
    /// capital, only places with a capital count.
    pub fn mentions(&self, text: String, before_chapter: u32, before_offset: u32, kept: u32) -> Mentions {
        let mut found = core::Mentions::new(kept as usize);
        if let Some(query) = core::Query::new(&text) {
            let cased = text.trim().chars().next().is_some_and(char::is_uppercase);
            let last = before_chapter.min(self.lock().chapter_count().saturating_sub(1) as u32);
            for index in 0..=last {
                // Taking turns, so that pages can be laid out meanwhile.
                let chapter = self.lock().chapter(index as usize);
                let Ok(chapter) = chapter else { continue };
                let before = (index == before_chapter).then_some(before_offset);
                core::SearchText::new(chapter.text()).mentions(&query, index, before, cased, &mut found);
            }
        }
        Mentions {
            first: found.first.map(Into::into),
            recent: found.recent.into_iter().map(Into::into).collect(),
            count: found.count as u32,
            uncased: found.uncased as u32,
        }
    }

    /// Checks where annotations are, and returns those that had to move.
    pub fn relocate_annotations(&self, annotations: Vec<Annotation>) -> Vec<Annotation> {
        let annotations = annotations.into_iter().map(Into::into).collect();
        core::relocate_annotations(&mut self.lock(), annotations).into_iter().map(Into::into).collect()
    }

    pub fn resolve_link(&self, link: String) -> Option<LinkTarget> {
        let (chapter, anchor) = self.lock().resolve_link(&link)?;
        Some(LinkTarget { chapter: chapter as u32, anchor })
    }

    /// The footnote that a link with this text leads to, if it is one.
    pub fn note(&self, link: String, label: String) -> Option<Note> {
        let (chapter, text) = self.lock().note(&link, &label)?;
        Some(Note { chapter: chapter as u32, text: text.into() })
    }
}

impl Book {
    fn lock(&self) -> MutexGuard<'_, core::Book> {
        // Reading never leaves the book half-changed, so a poisoned lock is safe.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(uniffi::Record)]
pub struct Note {
    pub chapter: u32,
    /// Only the note, with offsets of the chapter it is in.
    pub text: Chapter,
}

/// A dictionary that is part of a larger file, such as the app itself.
#[derive(uniffi::Object)]
pub struct Dictionary(Mutex<core::dictionary::Dictionary<Section>>);

#[uniffi::export]
impl Dictionary {
    /// Takes ownership of the descriptor.
    #[uniffi::constructor]
    pub fn open(fd: i32, start: u64, length: u64) -> Result<Self, BookError> {
        let section = Section { file: take(fd)?, start, length, at: 0 };
        Ok(Self(Mutex::new(core::dictionary::Dictionary::open(section)?)))
    }

    /// Everything about a word in any of its forms; nothing if it is unknown.
    pub fn look_up(&self, text: String) -> Result<Vec<Definition>, BookError> {
        let entries = self.0.lock().unwrap_or_else(|e| e.into_inner()).look_up(&text)?;
        Ok(entries.into_iter().map(Into::into).collect())
    }
}

/// One word as one part of speech.
#[derive(uniffi::Record)]
pub struct Definition {
    pub word: String,
    /// Such as "noun", or empty for words like "although".
    pub part: String,
    pub senses: Vec<Sense>,
}

#[derive(uniffi::Record)]
pub struct Sense {
    pub meaning: String,
    pub examples: Vec<String>,
    /// Other words with this meaning.
    pub synonyms: Vec<String>,
}

impl From<core::dictionary::Entry> for Definition {
    fn from(entry: core::dictionary::Entry) -> Self {
        use core::dictionary::Part;
        let part = match entry.part {
            Part::Noun => "noun",
            Part::Verb => "verb",
            Part::Adjective => "adjective",
            Part::Adverb => "adverb",
            Part::Other => "",
        };
        let senses = entry.senses.into_iter().map(|s| Sense {
            meaning: s.meaning,
            examples: s.examples,
            synonyms: s.words.into_iter().filter(|w| *w != entry.word).collect(),
        });
        Self { senses: senses.collect(), part: part.into(), word: entry.word }
    }
}

/// A stretch of a file. Reads name their place, as the descriptor is shared.
struct Section {
    file: File,
    start: u64,
    length: u64,
    at: u64,
}

impl std::io::Read for Section {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        use std::os::unix::fs::FileExt;
        let room = self.length.saturating_sub(self.at).min(out.len() as u64) as usize;
        let count = self.file.read_at(&mut out[..room], self.start.saturating_add(self.at))?;
        self.at += count as u64;
        Ok(count)
    }
}

impl std::io::Seek for Section {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            std::io::SeekFrom::Start(n) => Some(n),
            std::io::SeekFrom::Current(n) => self.at.checked_add_signed(n),
            std::io::SeekFrom::End(n) => self.length.checked_add_signed(n),
        };
        self.at = at.ok_or(std::io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

/// The same limit as in the core.
const MAX_RENDER: u64 = 256 * 1024 * 1024;

fn take(fd: i32) -> Result<File, BookError> {
    if fd < 0 {
        return Err(BookError::Io("invalid file".into()));
    }
    // SAFETY: the caller detached the descriptor and hands it over.
    Ok(File::from(unsafe { OwnedFd::from_raw_fd(fd) }))
}

/// What a file is known by, without opening it as a book. Takes ownership
/// of `fd` and closes it.
#[uniffi::export]
pub fn fingerprint_of(fd: i32) -> Result<String, BookError> {
    Ok(core::fingerprint(&mut take(fd)?)?)
}

/// Version of the text normalizer, saved with every position.
/// What a font file says about itself.
#[derive(uniffi::Record)]
pub struct FontInfo {
    pub family: String,
    /// From 1 to 1000; regular is 400 and bold is 700.
    pub weight: u16,
    pub italic: bool,
    /// One file that contains every weight.
    pub variable: bool,
}

#[uniffi::export]
pub fn font_info(data: Vec<u8>) -> Result<FontInfo, BookError> {
    let core::FontInfo { family, weight, italic, variable } = core::font_info(&data)?;
    Ok(FontInfo { family, weight, italic, variable })
}

#[uniffi::export]
pub fn normalizer_version() -> u32 {
    core::NORMALIZER_VERSION
}

impl From<core::Chapter> for Chapter {
    fn from(c: core::Chapter) -> Self {
        Self {
            blocks: c
                .blocks
                .into_iter()
                .map(|b| Block {
                    kind: match b.kind {
                        core::BlockKind::Paragraph => BlockKind::Paragraph,
                        core::BlockKind::Heading { level } => BlockKind::Heading { level },
                        core::BlockKind::ListItem { depth, marker } => BlockKind::ListItem { depth, marker },
                        core::BlockKind::Quote => BlockKind::Quote,
                        core::BlockKind::Preformatted => BlockKind::Preformatted,
                        core::BlockKind::Image { path, alt } => BlockKind::Image { path, alt },
                        core::BlockKind::Separator => BlockKind::Separator,
                    },
                    style: BlockStyle {
                        align: b.style.align.map(|a| match a {
                            core::Align::Start => Align::Start,
                            core::Align::Center => Align::Center,
                            core::Align::End => Align::End,
                            core::Align::Justify => Align::Justify,
                        }),
                        indent: b.style.indent,
                        top: b.style.top,
                        bottom: b.style.bottom,
                        left: b.style.left,
                        right: b.style.right,
                        scale: b.style.scale,
                        page_break: b.style.page_break,
                    },
                    text: b.text,
                    spans: b
                        .spans
                        .into_iter()
                        .map(|s| Span { start: s.start, end: s.end, style: s.style.0, link: s.link })
                        .collect(),
                    start: b.start,
                })
                .collect(),
            anchors: c.anchors.into_iter().map(|a| Anchor { id: a.id, offset: a.offset }).collect(),
            length: c.length,
        }
    }
}

/// A place in a book. `offset` is in UTF-16 code units.
#[derive(Clone, uniffi::Record)]
pub struct Position {
    pub chapter: u32,
    pub offset: u32,
    pub quote: String,
    pub normalizer: u32,
}

/// What opening a book found in the library.
#[derive(uniffi::Record)]
pub struct Opened {
    pub id: i64,
    pub position: Position,
}

/// A book as the library shows it. Times are milliseconds since 1970.
#[derive(uniffi::Record)]
pub struct ShelfBook {
    pub id: i64,
    pub uri: String,
    pub title: String,
    pub author: String,
    pub author_sort: String,
    /// Empty if there is none.
    pub series: String,
    pub series_index: Option<f32>,
    /// Such as "EPUB" or "PDF"; empty until the file was looked at.
    pub format: String,
    pub progress: f32,
    pub finished: bool,
    /// 0 if never opened.
    pub opened_at: i64,
    pub added_at: i64,
    /// Found in a library folder, rather than picked by hand.
    pub in_folder: bool,
}

#[derive(uniffi::Record)]
pub struct Folder {
    pub id: i64,
    pub uri: String,
    pub name: String,
    /// 0 until it was scanned completely once.
    pub scanned_at: i64,
    pub books: u32,
}

#[derive(uniffi::Record)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub books: Vec<i64>,
}

#[derive(uniffi::Record)]
pub struct FoundFile {
    pub uri: String,
    pub name: String,
    pub size: i64,
    pub modified: i64,
}

#[derive(uniffi::Record)]
pub struct PendingFile {
    pub uri: String,
    pub name: String,
}

/// Metadata and cover of a file, read without opening the book.
#[derive(uniffi::Object)]
pub struct Scan {
    identity: core::Identity,
    cover: Option<Vec<u8>>,
}

#[uniffi::export]
impl Scan {
    /// Takes ownership of `fd`, which must be seekable, and closes it.
    #[uniffi::constructor]
    pub fn read(fd: i32, name: String) -> Result<Self, BookError> {
        let scan = core::scan(BufReader::new(take(fd)?), &name)?;
        Ok(Self { identity: (&scan).into(), cover: scan.cover })
    }

    pub fn cover(&self) -> Option<Vec<u8>> {
        self.cover.clone()
    }
}

/// A place where the words were found.
#[derive(uniffi::Record)]
pub struct Hit {
    pub chapter: u32,
    pub start: u32,
    pub end: u32,
    /// Text around it, from the same paragraph.
    pub before: String,
    pub found: String,
    pub after: String,
}

/// Where a name was met: the first time, the latest few, and how often.
#[derive(uniffi::Record)]
pub struct Mentions {
    pub first: Option<Hit>,
    /// The latest, oldest first, apart from the first one.
    pub recent: Vec<Hit>,
    pub count: u32,
    /// Places written without a capital, a sign of an ordinary word.
    pub uncased: u32,
}

#[derive(uniffi::Record)]
pub struct Found {
    pub hits: Vec<Hit>,
    pub count: u32,
}

impl From<core::Hit> for Hit {
    fn from(h: core::Hit) -> Self {
        Self { chapter: h.chapter, start: h.start, end: h.end, before: h.before, found: h.found, after: h.after }
    }
}

/// Whether this is enough to look for.
#[uniffi::export]
pub fn is_searchable(text: String) -> bool {
    core::Query::new(&text).is_some()
}

/// A book that has every word somewhere, though perhaps not together.
#[derive(uniffi::Record)]
pub struct Candidate {
    pub fingerprint: String,
    pub chapters: Vec<u32>,
}

/// Knows which books contain which words. It can be deleted at any time.
#[derive(uniffi::Object)]
pub struct SearchIndex {
    inner: Mutex<core::Index>,
}

#[uniffi::export]
impl SearchIndex {
    #[uniffi::constructor]
    pub fn open(path: String) -> Result<Self, BookError> {
        Ok(Self { inner: Mutex::new(core::Index::open(&path)?) })
    }

    /// Those that are not indexed yet, in the same order.
    pub fn missing(&self, fingerprints: Vec<String>) -> Result<Vec<String>, BookError> {
        Ok(self.lock().missing(fingerprints)?)
    }

    /// Forgets all other books.
    pub fn keep(&self, fingerprints: Vec<String>) -> Result<(), BookError> {
        Ok(self.lock().keep(&fingerprints)?)
    }

    pub fn add(&self, book: &Book) -> Result<(), BookError> {
        // Reading the book takes the longest, and needs no database.
        let words = core::index_words(&mut book.lock());
        Ok(self.lock().add(&book.fingerprint, &words)?)
    }

    pub fn search(&self, text: String) -> Result<Vec<Candidate>, BookError> {
        let Some(query) = core::Query::new(&text) else { return Ok(Vec::new()) };
        let found = self.lock().search(&query)?;
        Ok(found.into_iter().map(|(fingerprint, chapters)| Candidate { fingerprint, chapters }).collect())
    }

    /// The chapters to look in, or none if the book is not indexed.
    pub fn chapters(&self, fingerprint: String, text: String) -> Result<Option<Vec<u32>>, BookError> {
        let Some(query) = core::Query::new(&text) else { return Ok(Some(Vec::new())) };
        Ok(self.lock().chapters(&fingerprint, &query)?)
    }
}

impl SearchIndex {
    fn lock(&self) -> MutexGuard<'_, core::Index> {
        // Every change is a transaction, so a poisoned lock is safe.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A marked place: a highlight, or a bookmark if `start` equals `end`.
#[derive(Clone, uniffi::Record)]
pub struct Annotation {
    /// 0 until it is saved.
    pub id: i64,
    pub book: i64,
    pub chapter: u32,
    pub start: u32,
    pub end: u32,
    pub quote: String,
    pub normalizer: u32,
    pub color: u32,
    pub note: String,
    pub section: String,
    pub progress: f32,
    pub created_at: i64,
    /// The same on every device it is synced to. Given by the store.
    #[uniffi(default = "")]
    pub uid: String,
    /// Set by the store.
    #[uniffi(default = 0)]
    pub changed_at: i64,
}

impl From<core::Annotation> for Annotation {
    fn from(a: core::Annotation) -> Self {
        Self {
            id: a.id,
            book: a.book,
            chapter: a.chapter,
            start: a.start,
            end: a.end,
            quote: a.quote,
            normalizer: a.normalizer,
            color: a.color,
            note: a.note,
            section: a.section,
            progress: a.progress,
            created_at: a.created_at,
            uid: a.uid,
            changed_at: a.changed_at,
        }
    }
}

impl From<Annotation> for core::Annotation {
    fn from(a: Annotation) -> Self {
        Self {
            id: a.id,
            book: a.book,
            chapter: a.chapter,
            start: a.start,
            // Offsets come from outside; a reversed range would underflow.
            end: a.end.max(a.start),
            quote: a.quote,
            normalizer: a.normalizer,
            color: a.color,
            note: a.note,
            section: a.section,
            progress: a.progress,
            created_at: a.created_at,
            uid: a.uid,
            changed_at: a.changed_at,
        }
    }
}

/// Everything marked in one book, in reading order.
#[derive(uniffi::Record)]
pub struct MarkedBook {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub annotations: Vec<Annotation>,
}

/// Annotations as a Markdown document.
#[uniffi::export]
pub fn markdown(books: Vec<MarkedBook>) -> String {
    let books: Vec<_> = books
        .into_iter()
        .map(|b| core::MarkedBook {
            id: b.id,
            title: b.title,
            author: b.author,
            annotations: b.annotations.into_iter().map(Into::into).collect(),
        })
        .collect();
    core::markdown(&books)
}

/// A book whose content is known to the library.
#[derive(uniffi::Record)]
pub struct KnownBook {
    pub fingerprint: String,
    pub id: i64,
}

/// The library database.
#[derive(uniffi::Object)]
pub struct Store {
    inner: Mutex<core::Store>,
}

#[uniffi::export]
impl Store {
    #[uniffi::constructor]
    pub fn open(path: String) -> Result<Self, BookError> {
        Ok(Self { inner: Mutex::new(core::Store::open(&path)?) })
    }

    /// Most recently read first, then newest.
    pub fn books(&self) -> Result<Vec<ShelfBook>, BookError> {
        Ok(self.lock().books()?.into_iter().map(Into::into).collect())
    }

    /// Every address of a book.
    pub fn files(&self, book: i64) -> Result<Vec<String>, BookError> {
        Ok(self.lock().files(book)?)
    }

    /// Finds or adds the entry for an opened book, even if its file moved.
    pub fn record_open(&self, book: &Book, uri: String, now: i64) -> Result<Opened, BookError> {
        let identity = {
            let inner = book.lock();
            core::Identity::new(&book.fingerprint, inner.format(), inner.metadata())
        };
        let (id, p) = self.lock().record_open(&identity, &uri, now)?;
        Ok(Opened {
            id,
            position: Position { chapter: p.chapter, offset: p.offset, quote: p.quote, normalizer: p.normalizer },
        })
    }

    pub fn save_position(&self, id: i64, position: Position, progress: f32, now: i64) -> Result<(), BookError> {
        Ok(self.lock().save_position(id, &position.into(), progress, now)?)
    }

    pub fn set_finished(&self, id: i64, finished: bool) -> Result<(), BookError> {
        Ok(self.lock().set_finished(id, finished)?)
    }

    /// Takes a book picked by hand off the shelf. Returns its addresses.
    pub fn forget(&self, id: i64) -> Result<Vec<String>, BookError> {
        Ok(self.lock().forget(id)?)
    }

    pub fn folders(&self) -> Result<Vec<Folder>, BookError> {
        let folders = self.lock().folders()?;
        Ok(folders
            .into_iter()
            .map(|f| Folder { id: f.id, uri: f.uri, name: f.name, scanned_at: f.scanned_at, books: f.books })
            .collect())
    }

    pub fn add_folder(&self, uri: String, name: String) -> Result<i64, BookError> {
        Ok(self.lock().add_folder(&uri, &name)?)
    }

    /// Returns the ids of books that are gone for good.
    pub fn remove_folder(&self, id: i64) -> Result<Vec<i64>, BookError> {
        Ok(self.lock().remove_folder(id)?)
    }

    /// Lists files found by scan number `scan`, which must be higher than any
    /// before. Returns how many are new or changed.
    pub fn add_files(&self, folder: i64, scan: i64, files: Vec<FoundFile>) -> Result<u32, BookError> {
        let files: Vec<_> = files
            .into_iter()
            .map(|f| core::FoundFile { uri: f.uri, name: f.name, size: f.size, modified: f.modified })
            .collect();
        Ok(self.lock().add_files(folder, scan, &files)?)
    }

    /// Call only after the whole folder was listed.
    pub fn finish_scan(&self, folder: i64, scan: i64) -> Result<(), BookError> {
        Ok(self.lock().finish_scan(folder, scan)?)
    }

    /// Call once nothing is pending. Returns the ids of forgotten books.
    pub fn drop_lost(&self) -> Result<Vec<i64>, BookError> {
        Ok(self.lock().drop_lost()?)
    }

    pub fn pending(&self) -> Result<Vec<PendingFile>, BookError> {
        Ok(self.lock().pending()?.into_iter().map(|f| PendingFile { uri: f.uri, name: f.name }).collect())
    }

    /// Returns the book's id, or none if the file left the library meanwhile.
    pub fn index(&self, uri: String, scan: &Scan, now: i64) -> Result<Option<i64>, BookError> {
        Ok(self.lock().index(&uri, &scan.identity, now)?)
    }

    /// Leaves an unreadable file under its file name until it changes.
    pub fn skip(&self, uri: String) -> Result<(), BookError> {
        Ok(self.lock().skip(&uri)?)
    }

    /// Books that can be searched, most recently read first.
    pub fn known_books(&self) -> Result<Vec<KnownBook>, BookError> {
        let known = self.lock().fingerprints()?;
        Ok(known.into_iter().map(|(fingerprint, id)| KnownBook { fingerprint, id }).collect())
    }

    /// In reading order.
    pub fn annotations(&self, book: i64) -> Result<Vec<Annotation>, BookError> {
        Ok(self.lock().annotations(book)?.into_iter().map(Into::into).collect())
    }

    /// Every book with annotations, the latest marked first.
    pub fn marked_books(&self) -> Result<Vec<MarkedBook>, BookError> {
        let books = self.lock().marked_books()?;
        Ok(books
            .into_iter()
            .map(|b| MarkedBook {
                id: b.id,
                title: b.title,
                author: b.author,
                annotations: b.annotations.into_iter().map(Into::into).collect(),
            })
            .collect())
    }

    /// Adds it, or replaces the one with the same id. Returns its id.
    pub fn save_annotation(&self, annotation: Annotation) -> Result<i64, BookError> {
        Ok(self.lock().save_annotation(&annotation.into())?)
    }

    pub fn remove_annotation(&self, id: i64) -> Result<(), BookError> {
        Ok(self.lock().remove_annotation(id)?)
    }

    pub fn collections(&self) -> Result<Vec<Collection>, BookError> {
        let collections = self.lock().collections()?;
        Ok(collections.into_iter().map(|c| Collection { id: c.id, name: c.name, books: c.books }).collect())
    }

    /// Returns the existing collection if the name is taken.
    pub fn add_collection(&self, name: String) -> Result<i64, BookError> {
        Ok(self.lock().add_collection(&name)?)
    }

    pub fn remove_collection(&self, id: i64) -> Result<(), BookError> {
        Ok(self.lock().remove_collection(id)?)
    }

    pub fn set_in_collection(&self, collection: i64, book: i64, member: bool) -> Result<(), BookError> {
        Ok(self.lock().set_in_collection(collection, book, member)?)
    }

    /// Reading places, annotations, collections and reading time as JSON.
    /// `settings` is a JSON object that is kept as it is.
    pub fn backup(&self, settings: String, now: i64) -> Result<String, BookError> {
        Ok(self.lock().backup(&settings, now)?)
    }

    /// Adds what a backup holds. Nothing is deleted, and later places win.
    pub fn restore(&self, backup: String) -> Result<Restored, BookError> {
        let restored = self.lock().restore(&backup)?;
        Ok(Restored { books: restored.books, settings: restored.settings })
    }

    /// `day` counts from 1970, where the reader is. `steady` is what was
    /// read in part of the time, while reading steadily.
    pub fn add_reading(&self, book: i64, day: i64, seconds: i64, steady: Steady) -> Result<(), BookError> {
        let Steady { words, word_seconds, chars, char_seconds } = steady;
        Ok(self.lock().add_reading(book, day, seconds, &core::Steady { words, word_seconds, chars, char_seconds })?)
    }

    /// Reading from day `from` up to day `to`; books finished from moment
    /// `since` up to `until`, in milliseconds.
    pub fn period(&self, from: i64, to: i64, since: i64, until: i64) -> Result<Period, BookError> {
        let period = self.lock().period(from, to, since, until)?;
        Ok(Period {
            totals: period.totals.into(),
            days: period.days.into_iter().map(|(day, seconds)| ReadingDay { day, seconds }).collect(),
            books: period.books.into_iter().map(Into::into).collect(),
            finished: period.finished.into_iter().map(Into::into).collect(),
            highlights: period.highlights,
        })
    }

    pub fn book_stats(&self, book: i64) -> Result<BookStats, BookError> {
        let stats = self.lock().book_stats(book)?;
        Ok(BookStats {
            totals: stats.totals.into(),
            first_day: stats.first_day,
            last_day: stats.last_day,
            finished_at: stats.finished_at,
            added_at: stats.added_at,
        })
    }

    /// The password that opened this locked PDF before, kept on this phone only.
    pub fn password(&self, fingerprint: String) -> Result<Option<String>, BookError> {
        Ok(self.lock().password(&fingerprint)?)
    }

    pub fn save_password(&self, fingerprint: String, password: String) -> Result<(), BookError> {
        Ok(self.lock().save_password(&fingerprint, &password)?)
    }

    /// Days with any reading, oldest first. Book 0 means all of them.
    pub fn reading(&self, book: i64, since: i64) -> Result<Vec<ReadingDay>, BookError> {
        let days = self.lock().reading(book, since)?;
        Ok(days.into_iter().map(|d| ReadingDay { day: d.day, seconds: d.seconds }).collect())
    }

    /// This device's sync file. `device` is its id, `name` what people call it.
    pub fn sync_file(&self, device: String, name: String, now: i64) -> Result<String, BookError> {
        Ok(self.lock().sync_file(&device, &name, now)?)
    }

    /// Takes in another device's sync file. What changed last wins.
    pub fn merge_sync(&self, file: String) -> Result<Merged, BookError> {
        let merged = self.lock().merge_sync(&file)?;
        Ok(Merged { books: merged.books, annotations: merged.annotations })
    }

    /// The book in the library that another app's book number `index` is.
    pub fn find_foreign(&self, foreign: &Foreign, index: u32) -> Result<Option<i64>, BookError> {
        let Some(book) = foreign.books.get(index as usize) else { return Ok(None) };
        Ok(self.lock().find_foreign(book)?)
    }

    /// Adds what was placed in a book. Running it twice adds nothing more.
    pub fn import(&self, book: i64, placement: &Placement) -> Result<Imported, BookError> {
        let imported = self.lock().import(book, &placement.placed, placement.read_at, placement.finished)?;
        Ok(Imported { annotations: imported.annotations, moved: imported.moved, missed: placement.placed.missed })
    }

    /// How this book should look. Empty means like every other book.
    pub fn style(&self, book: i64) -> Result<String, BookError> {
        Ok(self.lock().style(book)?)
    }

    pub fn set_style(&self, book: i64, style: String) -> Result<(), BookError> {
        Ok(self.lock().set_style(book, &style)?)
    }
}

impl Store {
    fn lock(&self) -> MutexGuard<'_, core::Store> {
        // Every change is a transaction, so a poisoned lock is safe.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl From<Position> for core::Position {
    fn from(p: Position) -> Self {
        Self { chapter: p.chapter, offset: p.offset, quote: p.quote, normalizer: p.normalizer }
    }
}

impl From<core::ShelfBook> for ShelfBook {
    fn from(b: core::ShelfBook) -> Self {
        Self {
            id: b.id,
            uri: b.uri,
            title: b.title,
            author: b.author,
            author_sort: b.author_sort,
            series: b.series,
            series_index: b.series_index,
            format: b.format,
            progress: b.progress,
            finished: b.finished,
            opened_at: b.opened_at,
            added_at: b.added_at,
            in_folder: b.in_folder,
        }
    }
}

#[derive(uniffi::Record)]
pub struct ReadingDay {
    pub day: i64,
    pub seconds: i64,
}

#[derive(uniffi::Record)]
pub struct Totals {
    pub seconds: i64,
    /// Words read steadily, and the seconds that took.
    pub words: i64,
    pub word_seconds: i64,
    /// Chinese and Japanese characters, the same way.
    pub chars: i64,
    pub char_seconds: i64,
    /// Days with any reading.
    pub days: i64,
}

impl From<core::Totals> for Totals {
    fn from(t: core::Totals) -> Self {
        Self {
            seconds: t.seconds,
            words: t.words,
            word_seconds: t.word_seconds,
            chars: t.chars,
            char_seconds: t.char_seconds,
            days: t.days,
        }
    }
}

/// Words, and Chinese and Japanese characters, read steadily, with the
/// seconds each took.
#[derive(uniffi::Record)]
pub struct Steady {
    pub words: i64,
    pub word_seconds: i64,
    pub chars: i64,
    pub char_seconds: i64,
}

#[derive(uniffi::Record)]
pub struct BookTime {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub seconds: i64,
    pub words: i64,
    pub word_seconds: i64,
    pub chars: i64,
    pub char_seconds: i64,
    /// Milliseconds, or 0 if not finished.
    pub finished_at: i64,
}

impl From<core::BookTime> for BookTime {
    fn from(b: core::BookTime) -> Self {
        Self {
            id: b.id,
            title: b.title,
            author: b.author,
            seconds: b.seconds,
            words: b.words,
            word_seconds: b.word_seconds,
            chars: b.chars,
            char_seconds: b.char_seconds,
            finished_at: b.finished_at,
        }
    }
}

#[derive(uniffi::Record)]
pub struct Period {
    pub totals: Totals,
    pub days: Vec<ReadingDay>,
    /// The most read first, with the time in the period.
    pub books: Vec<BookTime>,
    /// In the order they were finished, with all the time spent in them.
    pub finished: Vec<BookTime>,
    /// Passages highlighted, bookmarks apart.
    pub highlights: i64,
}

#[derive(uniffi::Record)]
pub struct BookStats {
    pub totals: Totals,
    pub first_day: Option<i64>,
    pub last_day: Option<i64>,
    /// Milliseconds, or 0 if not finished.
    pub finished_at: i64,
    pub added_at: i64,
}

#[derive(uniffi::Record)]
pub struct Restored {
    pub books: u32,
    /// Empty if the backup had none.
    pub settings: String,
}

#[derive(uniffi::Record)]
pub struct Merged {
    pub books: u32,
    pub annotations: u32,
}

/// One of KOReader's settings files, and when it was written.
#[derive(uniffi::Record)]
pub struct SidecarFile {
    pub text: String,
    pub modified: i64,
}

/// What another reading app knows: books, places and annotations.
#[derive(uniffi::Object)]
pub struct Foreign {
    app: &'static str,
    books: Vec<core::ForeignBook>,
}

#[uniffi::export]
impl Foreign {
    /// KOReader's settings files; ones that cannot be read are left out.
    /// `offset` is how far local time is ahead of UTC, in milliseconds.
    #[uniffi::constructor]
    pub fn koreader(files: Vec<SidecarFile>, offset: i64) -> Self {
        let books = files.iter().filter_map(|f| core::read_koreader(&f.text, f.modified, offset).ok()).collect();
        Self { app: "koreader", books }
    }

    /// A ReadEra backup. Takes ownership of `fd` and closes it.
    #[uniffi::constructor]
    pub fn readera(fd: i32) -> Result<Self, BookError> {
        let books = core::read_readera(BufReader::new(take(fd)?))?;
        Ok(Self { app: "readera", books })
    }

    /// A Moon+ Reader backup. Takes ownership of `fd` and closes it.
    /// `scratch` is a file it may use meanwhile.
    #[uniffi::constructor]
    pub fn moon(fd: i32, scratch: String) -> Result<Self, BookError> {
        let books = core::read_moon(BufReader::new(take(fd)?), std::path::Path::new(&scratch))?;
        Ok(Self { app: "moon", books })
    }

    pub fn count(&self) -> u32 {
        self.books.len() as u32
    }

    /// The title, or else the file name.
    pub fn title(&self, index: u32) -> String {
        self.books.get(index as usize).map_or_else(String::new, |b| {
            if b.title.is_empty() { b.file_name.clone() } else { b.title.clone() }
        })
    }

    /// Whether it has anything worth bringing over.
    pub fn has_anything(&self, index: u32) -> bool {
        self.books.get(index as usize).is_some_and(|b| b.place.is_some() || !b.marks.is_empty() || b.finished.is_some())
    }

    /// Finds book number `index`'s places and annotations in Recto's text.
    pub fn place(&self, index: u32, book: &Book) -> Arc<Placement> {
        let Some(foreign) = self.books.get(index as usize) else { return Arc::new(Placement::default()) };
        let placed = core::place(&mut book.lock(), self.app, foreign);
        Arc::new(Placement { placed, read_at: foreign.read_at, finished: foreign.finished })
    }
}

/// Another app's places and annotations, found in one book.
#[derive(uniffi::Object, Default)]
pub struct Placement {
    placed: core::Placed,
    read_at: i64,
    finished: Option<bool>,
}

#[derive(uniffi::Record)]
pub struct Imported {
    pub annotations: u32,
    pub moved: bool,
    /// Highlights whose text could not be found.
    pub missed: u32,
}
