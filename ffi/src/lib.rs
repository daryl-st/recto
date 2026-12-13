//! Coarse, handle-based API: one call opens a book, one call returns a chapter.

use recto_core as core;
use std::fs::File;
use std::io::BufReader;
use std::os::fd::{FromRawFd, OwnedFd};
use std::sync::{Mutex, MutexGuard};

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
    NotFound(String),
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
            core::Error::NotFound => Self::NotFound(message),
            core::Error::Storage(_) => Self::Storage(message),
        }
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
    inner: Mutex<core::Book<BufReader<File>>>,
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

    pub fn info(&self) -> BookInfo {
        let book = self.lock();
        let metadata = book.metadata().clone();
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
        }
    }

    pub fn chapter(&self, index: u32) -> Result<Chapter, BookError> {
        Ok(self.lock().chapter(index as usize)?.into())
    }

    /// Where a place saved by another normalizer version is now.
    pub fn relocate(&self, position: Position) -> Result<u32, BookError> {
        let chapter = self.lock().chapter(position.chapter as usize)?;
        Ok(chapter.relocate(position.offset, &position.quote))
    }

    pub fn resource(&self, path: String) -> Result<Vec<u8>, BookError> {
        Ok(self.lock().resource(&path)?)
    }

    pub fn resolve_link(&self, link: String) -> Option<LinkTarget> {
        let (chapter, anchor) = self.lock().resolve_link(&link)?;
        Some(LinkTarget { chapter: chapter as u32, anchor })
    }
}

impl Book {
    fn lock(&self) -> MutexGuard<'_, core::Book<BufReader<File>>> {
        // Reading never leaves the book half-changed, so a poisoned lock is safe.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn take(fd: i32) -> Result<File, BookError> {
    if fd < 0 {
        return Err(BookError::Io("invalid file".into()));
    }
    // SAFETY: the caller detached the descriptor and hands it over.
    Ok(File::from(unsafe { OwnedFd::from_raw_fd(fd) }))
}

/// Version of the text normalizer, saved with every position.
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
    /// "EPUB" or "TXT"; empty until the file was looked at.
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
