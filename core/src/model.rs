#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadata {
    pub title: String,
    pub authors: Vec<String>,
    /// The first author as it should be sorted, such as "Austen, Jane".
    pub author_sort: String,
    pub series: Option<String>,
    pub series_index: Option<f32>,
    pub language: Option<String>,
    /// The file's own identifier, used with the content hash for book identity.
    pub identifier: Option<String>,
    pub cover: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    pub title: String,
    pub depth: u32,
    pub chapter: usize,
    pub anchor: Option<String>,
}

/// One spine item. Its normalized text is every block's text joined by a
/// single separator, so `Block::start` is the block's offset in that text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chapter {
    pub blocks: Vec<Block>,
    pub anchors: Vec<Anchor>,
    /// Length of the normalized text in UTF-16 code units.
    pub length: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    pub id: String,
    pub offset: u32,
    /// Where the element with this name ends, if it holds whole blocks.
    pub end: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    pub style: BlockStyle,
    pub text: String,
    pub spans: Vec<Span>,
    /// Offset in the chapter, in UTF-16 code units.
    pub start: u32,
}

/// What the book's own styling asks for. `None` leaves it to the reader.
/// Lengths are in em.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockStyle {
    pub align: Option<Align>,
    pub indent: Option<f32>,
    pub top: Option<f32>,
    pub bottom: Option<f32>,
    pub left: f32,
    pub right: f32,
    /// Text size relative to body text.
    pub scale: f32,
    pub page_break: bool,
}

impl Default for BlockStyle {
    fn default() -> Self {
        Self { align: None, indent: None, top: None, bottom: None, left: 0.0, right: 0.0, scale: 1.0, page_break: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    Justify,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    Heading { level: u8 },
    ListItem { depth: u8, marker: Option<String> },
    Quote,
    Preformatted,
    /// The text is a single object replacement character.
    Image { path: String, alt: String },
    /// The text is a single object replacement character.
    Separator,
}

/// A styled range within a block, in UTF-16 code units from the block start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub end: u32,
    pub style: Style,
    pub link: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style(pub u32);

impl Style {
    pub const BOLD: Style = Style(1);
    pub const ITALIC: Style = Style(1 << 1);
    pub const UNDERLINE: Style = Style(1 << 2);
    pub const STRIKE: Style = Style(1 << 3);
    pub const SUPERSCRIPT: Style = Style(1 << 4);
    pub const SUBSCRIPT: Style = Style(1 << 5);
    pub const MONOSPACE: Style = Style(1 << 6);
    pub const SMALL_CAPS: Style = Style(1 << 7);

    pub fn with(self, other: Style) -> Style {
        Style(self.0 | other.0)
    }

    pub fn set(self, other: Style, on: bool) -> Style {
        Style(if on { self.0 | other.0 } else { self.0 & !other.0 })
    }

    pub fn contains(self, other: Style) -> bool {
        self.0 & other.0 == other.0
    }
}

impl Chapter {
    /// The normalized text that every offset refers to.
    pub fn text(&self) -> String {
        self.blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>().join("\n")
    }

    /// Finds a saved place again. `offset` is right unless the normalizer
    /// changed since; then the nearest match of `quote` wins.
    pub fn relocate(&self, offset: u32, quote: &str) -> u32 {
        let text: Vec<u16> = self.text().encode_utf16().collect();
        let quote: Vec<u16> = quote.trim_end().encode_utf16().collect();
        // The end of a quote may cross something that changed, so a shorter
        // one gets a second chance.
        for length in [quote.len(), quote.len().min(16)] {
            let needle = &quote[..length];
            if needle.len() < 4 {
                break;
            }
            let nearest = (0..text.len().saturating_sub(needle.len() - 1))
                .filter(|&i| text[i..i + needle.len()] == *needle)
                .min_by_key(|&i| (i as u32).abs_diff(offset));
            if let Some(found) = nearest {
                return found as u32;
            }
        }
        offset.min(self.length)
    }
}
