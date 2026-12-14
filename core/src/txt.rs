use crate::model::*;
use crate::text::{decode, utf16_len};
use crate::{Adapter, Error, Result, epub::title_from_name};
use std::io::Read;

const MAX_FILE: u64 = 128 * 1024 * 1024;
/// Plain text has no chapters, so it is cut into sections of about this many
/// bytes. Part of the normalizer: changing it moves saved positions.
const SECTION: usize = 48 * 1024;

pub struct Txt {
    metadata: Metadata,
    sections: Vec<Vec<String>>,
}

impl Txt {
    pub fn open(source: impl Read, name: &str) -> Result<Self> {
        Self::from_text(&decode(&read_all(source)?, None), metadata(name))
    }

    pub fn from_text(text: &str, metadata: Metadata) -> Result<Self> {
        // Binary files decode to something; NUL never appears in real text.
        if text.contains('\0') {
            return Err(Error::Unsupported);
        }
        let mut sections = vec![Vec::new()];
        let mut size = 0;
        for paragraph in paragraphs(text) {
            if size >= SECTION {
                sections.push(Vec::new());
                size = 0;
            }
            size += paragraph.len();
            sections.last_mut().expect("never empty").push(paragraph);
        }
        Ok(Self { metadata, sections })
    }
}

impl Adapter for Txt {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    fn chapter_count(&self) -> usize {
        self.sections.len()
    }

    fn chapter_weights(&self) -> Vec<u64> {
        self.sections.iter().map(|s| s.iter().map(|p| p.len() as u64).sum()).collect()
    }

    fn chapter(&mut self, index: usize) -> Result<Chapter> {
        let section = self.sections.get(index).ok_or(Error::NotFound)?;
        let mut start = 0;
        let mut blocks = Vec::with_capacity(section.len());
        for text in section {
            blocks.push(Block { kind: BlockKind::Paragraph, style: BlockStyle::default(), text: text.clone(), spans: Vec::new(), start });
            start += utf16_len(text) + 1;
        }
        Ok(Chapter { blocks, anchors: Vec::new(), length: start.saturating_sub(1) })
    }
}

/// Reads a file that has to be in memory as a whole.
pub fn read_all(source: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    source.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(Error::TooLarge);
    }
    Ok(bytes)
}

pub fn metadata(name: &str) -> Metadata {
    Metadata { title: title_from_name(name), ..Default::default() }
}

/// Files wrapped at a fixed width separate paragraphs with blank lines; others
/// put one paragraph on each line.
fn paragraphs(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let filled = lines.iter().filter(|l| !l.is_empty()).count();
    let long = lines.iter().filter(|l| l.chars().nth(100).is_some()).count();
    let continued = lines.windows(2).filter(|w| !w[0].is_empty() && !w[1].is_empty()).count();
    let wrapped = long * 20 < filled && continued * 2 > filled;
    if !wrapped {
        return lines.into_iter().filter(|l| !l.is_empty()).map(str::to_owned).collect();
    }
    lines
        .split(|l| l.is_empty())
        .filter(|group| !group.is_empty())
        .map(|group| group.join(" "))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_wrapped_lines_but_keeps_single_line_paragraphs() {
        assert_eq!(paragraphs("a b\nc d\ne f\n\ng h\ni j\nk l\n"), ["a b c d e f", "g h i j k l"]);
        assert_eq!(paragraphs("First.\n\nSecond.\n\nThird."), ["First.", "Second.", "Third."]);
        let long = "word ".repeat(40);
        assert_eq!(paragraphs(&format!("{long}\n{long}\n{long}")).len(), 3);
    }

    #[test]
    fn splits_long_files_into_sections() {
        let text = format!("{}\n\n", "word ".repeat(200)).repeat(500);
        let mut book = Txt::open(text.as_bytes(), "my_book.txt").unwrap();
        assert_eq!(book.metadata.title, "my book");
        assert!(book.chapter_count() > 5);
        let total: usize = (0..book.chapter_count()).map(|i| book.chapter(i).unwrap().blocks.len()).sum();
        assert_eq!(total, 500);
    }

    #[test]
    fn empty_and_binary_files() {
        assert_eq!(Txt::open(&b""[..], "a").unwrap().chapter(0).unwrap().length, 0);
        assert!(matches!(Txt::open(&b"\x7fELF\0\0\x01"[..], "a"), Err(Error::Unsupported)));
    }
}
