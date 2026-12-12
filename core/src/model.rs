#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metadata {
    pub title: String,
    pub authors: Vec<String>,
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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    pub text: String,
    pub spans: Vec<Span>,
    /// Offset in the chapter, in UTF-16 code units.
    pub start: u32,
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

    pub fn with(self, other: Style) -> Style {
        Style(self.0 | other.0)
    }

    pub fn contains(self, other: Style) -> bool {
        self.0 & other.0 == other.0
    }
}
