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
        if fd < 0 {
            return Err(BookError::Io("invalid file".into()));
        }
        // SAFETY: the caller detached the descriptor and hands it over.
        let mut file = File::from(unsafe { OwnedFd::from_raw_fd(fd) });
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

#[derive(Clone, uniffi::Record)]
pub struct StoredBook {
    pub id: i64,
    pub uri: String,
    pub title: String,
    pub author: String,
    pub position: Position,
    pub progress: f32,
    pub opened_at: i64,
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

    pub fn books(&self) -> Result<Vec<StoredBook>, BookError> {
        Ok(self.lock().books()?.into_iter().map(Into::into).collect())
    }

    /// Finds or adds the entry for an opened book, even if its file moved.
    pub fn record_open(&self, book: &Book, author: String, uri: String, now: i64) -> Result<StoredBook, BookError> {
        let metadata = book.lock().metadata().clone();
        let identity = core::Identity {
            fingerprint: book.fingerprint.clone(),
            identifier: metadata.identifier,
            title: metadata.title,
            author,
            uri,
        };
        Ok(self.lock().record_open(&identity, now)?.into())
    }

    pub fn save_position(&self, id: i64, position: Position, progress: f32, now: i64) -> Result<(), BookError> {
        Ok(self.lock().save_position(id, &position.into(), progress, now)?)
    }

    /// Adds an entry from the prototype's library file.
    pub fn import_book(&self, book: StoredBook) -> Result<i64, BookError> {
        Ok(self.lock().import(&core::StoredBook {
            id: book.id,
            uri: book.uri,
            title: book.title,
            author: book.author,
            position: book.position.into(),
            progress: book.progress,
            opened_at: book.opened_at,
        })?)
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

impl From<core::StoredBook> for StoredBook {
    fn from(b: core::StoredBook) -> Self {
        let p = b.position;
        Self {
            id: b.id,
            uri: b.uri,
            title: b.title,
            author: b.author,
            position: Position { chapter: p.chapter, offset: p.offset, quote: p.quote, normalizer: p.normalizer },
            progress: b.progress,
            opened_at: b.opened_at,
        }
    }
}
