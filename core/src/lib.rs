//! Format adapters and the document model. Knows nothing about Android or UniFFI.

mod content;
mod css;
mod epub;
mod error;
mod model;
mod path;
mod store;
mod text;
mod txt;
mod xml;

use std::io::{Read, Seek, SeekFrom};

pub use error::{Error, Result};
pub use model::*;
pub use store::{Identity, Position, Store, StoredBook, fingerprint};

/// Bump whenever normalized chapter text can change for an unchanged file.
/// Saved locators carry this so they can be re-anchored by their quote.
pub const NORMALIZER_VERSION: u32 = 2;

enum Format<R> {
    Epub(epub::Epub<R>),
    Txt(txt::Txt),
}

pub struct Book<R> {
    format: Format<R>,
}

impl<R: Read + Seek> Book<R> {
    /// Detects the format from the content. `name` is only a title fallback.
    pub fn open(mut source: R, name: &str) -> Result<Self> {
        let mut magic = Vec::with_capacity(4);
        source.by_ref().take(4).read_to_end(&mut magic)?;
        source.seek(SeekFrom::Start(0))?;
        let format = if magic == b"PK\x03\x04" {
            Format::Epub(epub::Epub::open(source, name)?)
        } else if magic == b"%PDF" || magic == b"Rar!" {
            return Err(Error::Unsupported);
        } else {
            Format::Txt(txt::Txt::open(source, name)?)
        };
        Ok(Self { format })
    }

    pub fn metadata(&self) -> &Metadata {
        match &self.format {
            Format::Epub(b) => &b.metadata,
            Format::Txt(b) => &b.metadata,
        }
    }

    pub fn toc(&self) -> &[TocEntry] {
        match &self.format {
            Format::Epub(b) => &b.toc,
            Format::Txt(_) => &[],
        }
    }

    pub fn chapter_count(&self) -> usize {
        match &self.format {
            Format::Epub(b) => b.chapter_count(),
            Format::Txt(b) => b.chapter_count(),
        }
    }

    /// Relative chapter sizes, for estimating progress before pagination.
    pub fn chapter_weights(&self) -> Vec<u64> {
        match &self.format {
            Format::Epub(b) => b.chapter_weights(),
            Format::Txt(b) => b.chapter_weights(),
        }
    }

    pub fn chapter(&mut self, index: usize) -> Result<Chapter> {
        match &mut self.format {
            Format::Epub(b) => b.chapter(index),
            Format::Txt(b) => b.chapter(index),
        }
    }

    /// Raw bytes of an image referenced by a block or by the cover.
    pub fn resource(&mut self, path: &str) -> Result<Vec<u8>> {
        match &mut self.format {
            Format::Epub(b) => b.resource(path),
            Format::Txt(_) => Err(Error::NotFound),
        }
    }

    /// Resolves an internal link to a chapter and an optional anchor in it.
    pub fn resolve_link(&self, link: &str) -> Option<(usize, Option<String>)> {
        match &self.format {
            Format::Epub(b) => b.resolve_link(link),
            Format::Txt(_) => None,
        }
    }
}
