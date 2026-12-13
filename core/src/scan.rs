//! What a library needs to know about a file, without reading the book.

use crate::{Error, Metadata, Result, epub, fingerprint, txt};
use std::io::{Read, Seek, SeekFrom};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatName {
    Epub,
    Txt,
}

impl FormatName {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Epub => "EPUB",
            Self::Txt => "TXT",
        }
    }

    /// Detects the format from the content, leaving `source` at its start.
    pub fn detect(source: &mut (impl Read + Seek)) -> Result<Self> {
        let mut magic = Vec::with_capacity(4);
        source.seek(SeekFrom::Start(0))?;
        source.by_ref().take(4).read_to_end(&mut magic)?;
        source.seek(SeekFrom::Start(0))?;
        match magic.as_slice() {
            b"PK\x03\x04" => Ok(Self::Epub),
            b"%PDF" | b"Rar!" => Err(Error::Unsupported),
            _ => Ok(Self::Txt),
        }
    }

    /// Judges by the name alone, for files that were not opened yet.
    pub fn from_name(name: &str) -> Option<Self> {
        let (stem, extension) = name.rsplit_once('.')?;
        match extension.to_ascii_lowercase().as_str() {
            _ if stem.is_empty() => None,
            "epub" => Some(Self::Epub),
            "txt" => Some(Self::Txt),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Scan {
    pub fingerprint: String,
    pub format: FormatName,
    pub metadata: Metadata,
    /// The cover image as stored in the book.
    pub cover: Option<Vec<u8>>,
}

/// Reads the metadata and cover of a file.
pub fn scan(mut source: impl Read + Seek, name: &str) -> Result<Scan> {
    let fingerprint = fingerprint(&mut source)?;
    let format = FormatName::detect(&mut source)?;
    let (metadata, cover) = match format {
        FormatName::Epub => epub::peek(source, name)?,
        // Plain text has no metadata, so there is no need to read it.
        FormatName::Txt => (txt::metadata(name), None),
    };
    Ok(Scan { fingerprint, format, metadata, cover })
}
