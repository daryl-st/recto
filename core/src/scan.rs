//! What a library needs to know about a file, without reading the book.

use crate::text::decode;
use crate::{Error, Metadata, Result, comic, epub, fb2, fingerprint, markdown, mobi, pdf, txt};
use std::io::{Read, Seek, SeekFrom};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatName {
    Epub,
    Txt,
    Fb2,
    Markdown,
    Mobi,
    Azw3,
    Cbz,
    Cbr,
    Pdf,
}

impl FormatName {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Epub => "EPUB",
            Self::Txt => "TXT",
            Self::Fb2 => "FB2",
            Self::Markdown => "MD",
            Self::Mobi => "MOBI",
            Self::Azw3 => "AZW3",
            Self::Cbz => "CBZ",
            Self::Cbr => "CBR",
            Self::Pdf => "PDF",
        }
    }

    /// Detects the format from the content, leaving `source` at its start.
    /// The name only tells Markdown from plain text.
    pub fn detect(source: &mut (impl Read + Seek), name: &str) -> Result<Self> {
        let mut start = Vec::with_capacity(START);
        source.seek(SeekFrom::Start(0))?;
        source.by_ref().take(START as u64).read_to_end(&mut start)?;
        source.seek(SeekFrom::Start(0))?;
        if start.starts_with(b"PK\x03\x04") {
            // EPUB requires this entry to be the first, uncompressed.
            if start.get(30..58) == Some(b"mimetypeapplication/epub+zip") {
                return Ok(Self::Epub);
            }
            let format = Self::of_archive(&zip::ZipArchive::new(&mut *source)?);
            source.seek(SeekFrom::Start(0))?;
            return format.ok_or(Error::Unsupported);
        }
        if start.starts_with(b"Rar!\x1a\x07") {
            return Ok(Self::Cbr);
        }
        // Some files have other data in front of it.
        if memchr::memmem::find(&start[..start.len().min(1024)], b"%PDF-").is_some() {
            return Ok(Self::Pdf);
        }
        if start.get(60..68) == Some(b"BOOKMOBI") {
            let format = if mobi::is_kf8(&mut *source)? { Self::Azw3 } else { Self::Mobi };
            source.seek(SeekFrom::Start(0))?;
            return Ok(format);
        }
        let start = decode(&start, None);
        Ok(if start.contains("<FictionBook") {
            Self::Fb2
        } else if Self::from_name(name) == Some(Self::Markdown) {
            Self::Markdown
        } else {
            Self::Txt
        })
    }

    fn of_archive<R: Read + Seek>(archive: &zip::ZipArchive<R>) -> Option<Self> {
        let names: Vec<_> = archive.file_names().flatten().map(|n| n.to_lowercase()).collect();
        let any = |test: &dyn Fn(&str) -> bool| names.iter().any(|n| test(n));
        if any(&|n| n == "meta-inf/container.xml" || n.ends_with(".opf")) {
            Some(Self::Epub)
        } else if any(&|n| n.ends_with(".fb2")) {
            Some(Self::Fb2)
        } else if any(&comic::is_image) {
            Some(Self::Cbz)
        } else {
            None
        }
    }

    /// Judges by the name alone, for files that were not opened yet.
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.to_ascii_lowercase();
        let (stem, extension) = name.rsplit_once('.')?;
        match extension {
            _ if stem.is_empty() => None,
            "epub" => Some(Self::Epub),
            "txt" => Some(Self::Txt),
            "fb2" | "fbz" => Some(Self::Fb2),
            "zip" if stem.ends_with(".fb2") => Some(Self::Fb2),
            "md" | "markdown" => Some(Self::Markdown),
            "mobi" | "prc" | "azw" => Some(Self::Mobi),
            "cbz" => Some(Self::Cbz),
            "cbr" => Some(Self::Cbr),
            "pdf" => Some(Self::Pdf),
            "azw3" => Some(Self::Azw3),
            _ => None,
        }
    }
}

/// Enough of a file to recognize it.
const START: usize = 4096;

#[derive(Debug, Clone)]
pub struct Scan {
    pub fingerprint: String,
    pub format: FormatName,
    pub metadata: Metadata,
    /// The cover image as stored in the book.
    pub cover: Option<Vec<u8>>,
}

/// Reads the metadata and cover of a file.
pub fn scan(mut source: impl Read + Seek + Send + 'static, name: &str) -> Result<Scan> {
    let fingerprint = fingerprint(&mut source)?;
    let format = FormatName::detect(&mut source, name)?;
    let (metadata, cover) = match format {
        FormatName::Epub => epub::peek(source, name)?,
        // Plain text has no metadata, so there is no need to read it.
        FormatName::Txt => (txt::metadata(name), None),
        FormatName::Fb2 => fb2::peek(source, name)?,
        FormatName::Cbz | FormatName::Cbr => comic::peek(source, name)?,
        FormatName::Pdf => pdf::peek(source, name)?,
        FormatName::Mobi | FormatName::Azw3 => mobi::peek(source, name)?,
        FormatName::Markdown => (markdown::peek(source, name)?, None),
    };
    Ok(Scan { fingerprint, format, metadata, cover })
}
