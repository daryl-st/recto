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
    pub text: String,
    pub spans: Vec<Span>,
    pub start: u32,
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
    /// 32 subscript, 64 monospace.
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
        let file = File::from(unsafe { OwnedFd::from_raw_fd(fd) });
        Ok(Self { inner: Mutex::new(core::Book::open(BufReader::new(file), &name)?) })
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
