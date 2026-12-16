//! Format adapters and the document model. Knows nothing about Android or UniFFI.

mod annotations;
mod backup;
mod comic;
mod content;
mod css;
pub mod dictionary;
mod epub;
mod error;
mod fb2;
mod flow;
mod font;
mod import;
mod markdown;
mod mobi;
mod model;
mod notes;
mod pages;
mod pdf;
mod path;
mod scan;
mod search;
mod store;
mod stats;
mod sync;
mod text;
mod txt;
mod xml;

use std::io::{Read, Seek};

pub use annotations::{Annotation, MarkedBook, markdown, relocate_annotations};
pub use backup::{ReadingDay, Restored};
pub use stats::{BookStats, BookTime, Period, Steady, Totals};
pub use error::{Error, Result};
pub use font::{FontInfo, font_info};
pub use import::{ForeignBook, ForeignMark, Hint, Imported, Placed, place, read_koreader, read_moon, read_readera};
pub use model::*;
pub use pages::*;
pub use scan::{FormatName, Scan, scan};
pub use search::{Hit, Index, Mentions, Query, SearchText, index_words};
pub use store::*;
pub use sync::Merged;

/// Bump whenever normalized chapter text can change for an unchanged file.
/// Saved locators carry this so they can be re-anchored by their quote.
pub const NORMALIZER_VERSION: u32 = 2;

/// What every format provides. Page-based formats add [`Pages`].
trait Adapter: Send {
    fn metadata(&self) -> &Metadata;

    fn toc(&self) -> &[TocEntry] {
        &[]
    }

    /// Relative size of each chapter; there are as many chapters as weights.
    fn chapter_weights(&self) -> Vec<u64>;

    fn chapter_count(&self) -> usize;

    fn chapter(&mut self, index: usize) -> Result<Chapter>;

    fn resource(&mut self, _path: &str) -> Result<Vec<u8>> {
        Err(Error::NotFound)
    }

    fn resolve_link(&self, _link: &str) -> Option<(usize, Option<String>)> {
        None
    }

    fn pages(&mut self) -> Option<&mut dyn Pages> {
        None
    }
}

/// An open book of any format.
pub struct Book {
    format: FormatName,
    adapter: Box<dyn Adapter>,
}

impl Book {
    /// Detects the format from the content. `name` is only a title fallback,
    /// and tells Markdown from plain text.
    pub fn open(source: impl Read + Seek + Send + 'static, name: &str) -> Result<Self> {
        Self::open_with_password(source, name, None)
    }

    /// Like [`Book::open`], for a PDF that is locked with a password.
    pub fn open_with_password(mut source: impl Read + Seek + Send + 'static, name: &str, password: Option<&str>) -> Result<Self> {
        let format = FormatName::detect(&mut source, name)?;
        let adapter: Box<dyn Adapter> = match format {
            FormatName::Epub => Box::new(epub::Epub::open(source, name)?),
            FormatName::Txt => Box::new(txt::Txt::open(source, name)?),
            FormatName::Fb2 => Box::new(fb2::Fb2::open(source, name)?),
            FormatName::Markdown => Box::new(markdown::Markdown::open(source, name)?),
            FormatName::Cbz | FormatName::Cbr => Box::new(comic::Comic::open(source, name)?),
            FormatName::Pdf => Box::new(pdf::Pdf::open(source, name, password)?),
            FormatName::Mobi | FormatName::Azw3 => Box::new(mobi::Mobi::open(source, name)?),
        };
        Ok(Self { format, adapter })
    }

    pub fn format(&self) -> FormatName {
        self.format
    }

    pub fn metadata(&self) -> &Metadata {
        self.adapter.metadata()
    }

    pub fn toc(&self) -> &[TocEntry] {
        self.adapter.toc()
    }

    pub fn chapter_count(&self) -> usize {
        self.adapter.chapter_count()
    }

    /// Relative chapter sizes, for estimating progress before pagination.
    pub fn chapter_weights(&self) -> Vec<u64> {
        self.adapter.chapter_weights()
    }

    /// In a page-based book, a chapter is the text of one page.
    pub fn chapter(&mut self, index: usize) -> Result<Chapter> {
        self.adapter.chapter(index)
    }

    /// Raw bytes of an image referenced by a block, a page or the cover.
    pub fn resource(&mut self, path: &str) -> Result<Vec<u8>> {
        self.adapter.resource(path)
    }

    /// Resolves an internal link to a chapter and an optional anchor in it.
    pub fn resolve_link(&self, link: &str) -> Option<(usize, Option<String>)> {
        self.adapter.resolve_link(link)
    }

    /// The footnote that a link leads to, as a chapter of only its blocks.
    /// `label` is the text of the link. Returns nothing if this looks like
    /// any other link, so that following it is the right thing to do.
    pub fn note(&mut self, link: &str, label: &str) -> Option<(usize, Chapter)> {
        if !notes::is_label(label) || self.pages().is_some() {
            return None;
        }
        let (index, anchor) = self.resolve_link(link)?;
        let chapter = self.chapter(index).ok()?;
        notes::find(chapter, &anchor?).map(|note| (index, note))
    }

    /// Present if the book has fixed pages instead of flowing text.
    pub fn pages(&mut self) -> Option<&mut dyn Pages> {
        self.adapter.pages()
    }
}
