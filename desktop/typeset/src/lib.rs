//! Lays out chapters as pages of placed glyphs. Knows nothing about windows
//! or toolkits: whoever draws a page gets fonts, glyph numbers and positions.
//!
//! Experiment for Stage 1 of `docs/desktop.md`: text from left to right only,
//! and pictures are left out.

mod breaking;
pub mod reading;

use std::collections::HashMap;
use std::ops::Range;

use breaking::{Atom, Breaking, Line};
use parley::fontique::Blob;
use parley::{FontContext, FontData, FontFamily, FontStyle, FontWeight, LayoutContext, StyleProperty};
use recto_core::{Align, Block, BlockKind, Chapter, Style};

/// Everything that decides where lines and pages break.
#[derive(Debug, Clone, PartialEq)]
pub struct Format {
    pub width: f32,
    pub height: f32,
    pub size: f32,
    /// Distance between baselines, relative to the text size.
    pub line: f32,
    pub justify: bool,
    pub family: String,
    /// Two letters, such as "en". Decides how words are hyphenated.
    pub language: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub id: u32,
    pub x: f32,
}

/// Glyphs that share a font, size and baseline.
#[derive(Debug, Clone)]
pub struct Run {
    pub font: FontData,
    /// Position on the axes of a variable font.
    pub coords: Vec<i16>,
    pub bold: bool,
    pub italic: bool,
    /// The reader's own font, rather than one that stands in for it.
    pub own: bool,
    pub size: f32,
    pub baseline: f32,
    pub glyphs: Vec<Glyph>,
    /// What the glyphs say, for selecting and for screen readers.
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct Page {
    /// Offsets in the chapter, in UTF-16 code units.
    pub start: u32,
    pub end: u32,
    pub runs: Vec<Run>,
}

pub struct Typesetter {
    fonts: FontContext,
    layouts: LayoutContext<[u8; 4]>,
    /// Blobs of the reader's own fonts.
    own: Vec<u64>,
    hyphens: HashMap<(u32, bool, bool), Atom>,
}

/// A paragraph broken into lines, before it is put on a page.
struct Set {
    atoms: Vec<Atom>,
    lines: Vec<Line>,
    /// Distance between baselines.
    pitch: f32,
    left: f32,
    /// Offset in the block of each line, in UTF-16 code units.
    starts: Vec<u32>,
}

impl Typesetter {
    pub fn new(fonts: impl IntoIterator<Item = &'static [u8]>) -> Self {
        let mut context = FontContext::new();
        let mut own = Vec::new();
        for font in fonts {
            let blob = Blob::from(font.to_vec());
            own.push(blob.id());
            context.collection.register_fonts(blob, None);
        }
        Self { fonts: context, layouts: LayoutContext::new(), own, hyphens: HashMap::new() }
    }

    pub fn pages(&mut self, chapter: &Chapter, format: &Format) -> Vec<Page> {
        let mut pages = Vec::new();
        let mut page = Page::default();
        // Everything sits on one grid of lines, so facing pages line up.
        let grid = (format.size * format.line).round();
        let mut y = 0.0;
        let mut previous: Option<&Block> = None;
        for block in &chapter.blocks {
            if !page.runs.is_empty() {
                y += gap(previous, block) * grid;
            }
            let Some(set) = self.set(block, previous, format, grid) else { continue };
            previous = Some(block);
            let mut line = 0;
            while line < set.lines.len() {
                let end = fitting(&set, line, format.height - y, page.runs.is_empty());
                if end == line {
                    turn(&mut pages, &mut page, &mut y, block.start + set.starts[line]);
                    continue;
                }
                for index in line..end {
                    let ascent = set.pitch * 0.5 + format.size * 0.3;
                    place(&mut page.runs, &set, index, y + ascent);
                    y += set.pitch;
                }
                line = end;
                if line < set.lines.len() {
                    turn(&mut pages, &mut page, &mut y, block.start + set.starts[line]);
                }
            }
            // Large headings take whole lines of the grid.
            y = (y / grid).ceil() * grid;
        }
        if !page.runs.is_empty() || pages.is_empty() {
            page.end = chapter.length + 1;
            pages.push(page);
        }
        pages
    }

    fn set(&mut self, block: &Block, previous: Option<&Block>, format: &Format, grid: f32) -> Option<Set> {
        if block.text.trim().is_empty() || matches!(block.kind, BlockKind::Image { .. } | BlockKind::Separator) {
            return None;
        }
        let (scale, bold) = match block.kind {
            BlockKind::Heading { level } => {
                let level = level.clamp(1, 6) as usize - 1;
                ([1.65, 1.4, 1.15, 1.05, 1.0, 1.0][level], level >= 2)
            }
            BlockKind::Preformatted => (0.85, false),
            _ => (block.style.scale.clamp(0.7, 2.0), false),
        };
        let size = format.size * scale;
        let heading = matches!(block.kind, BlockKind::Heading { .. });
        let flows = matches!(block.kind, BlockKind::Paragraph | BlockKind::Quote | BlockKind::ListItem { .. });
        let left = match block.kind {
            BlockKind::Quote => 1.2,
            BlockKind::ListItem { depth, .. } => 0.4 + 1.2 * f32::from(depth.min(4)),
            _ => 0.0,
        };
        let left = ((left + block.style.left) * format.size).min(format.width * 0.25);
        let right = (block.style.right * format.size).min(format.width * 0.25);
        let atoms = self.shape(block, format, size, bold);
        let justify = format.justify && flows && matches!(block.style.align, None | Some(Align::Justify));
        let hyphen = self.hyphen(format, size, bold);
        let breaking = Breaking {
            width: format.width - left - right,
            indent: if flows { indent(block, previous) * format.size } else { 0.0 },
            justify,
            hyphenate: flows.then(|| language(&format.language)).flatten(),
            align: if heading && block.style.align.is_none() { Align::Start } else { block.style.align.unwrap_or(Align::Start) },
        };
        let lines = breaking.lines(&block.text, &atoms, hyphen);
        // Offsets are counted once, along the way, not from the start each time.
        let (mut byte, mut offset) = (0, 0);
        let starts = lines
            .iter()
            .map(|line| {
                let at = atoms.get(line.first).map_or(block.text.len(), |a| a.bytes.start);
                offset += block.text[byte..at].encode_utf16().count() as u32;
                byte = at;
                offset
            })
            .collect();
        Some(Set { atoms, lines, pitch: if heading { (size * 1.2).max(grid) } else { grid }, left, starts })
    }

    fn shape(&mut self, block: &Block, format: &Format, size: f32, bold: bool) -> Vec<Atom> {
        let text = block.text.as_str();
        let mut builder = self.layouts.ranged_builder(&mut self.fonts, text, 1.0, false);
        builder.push_default(StyleProperty::FontFamily(FontFamily::from(format.family.as_str())));
        builder.push_default(StyleProperty::FontSize(size));
        if bold {
            builder.push_default(StyleProperty::FontWeight(FontWeight::BOLD));
        }
        for span in &block.spans {
            let range = bytes(text, span.start, span.end);
            if span.style.contains(Style::BOLD) {
                builder.push(StyleProperty::FontWeight(FontWeight::BOLD), range.clone());
            }
            if span.style.contains(Style::ITALIC) {
                builder.push(StyleProperty::FontStyle(FontStyle::Italic), range.clone());
            }
            if span.style.contains(Style::SUPERSCRIPT) || span.style.contains(Style::SUBSCRIPT) {
                builder.push(StyleProperty::FontSize(size * 0.7), range);
            }
        }
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        let mut atoms = Vec::with_capacity(text.len());
        for line in layout.lines() {
            for run in line.runs() {
                let own = self.own.contains(&run.font().data.id());
                let attributes = run.font_attrs();
                let face = breaking::Face {
                    font: run.font().clone(),
                    coords: run.normalized_coords().iter().map(|c| c.to_bits()).collect(),
                    bold: attributes.weight.value() >= 600.0,
                    italic: attributes.style != FontStyle::Normal,
                    own,
                    size: run.font_size(),
                };
                let face = std::sync::Arc::new(face);
                for cluster in run.clusters() {
                    atoms.push(Atom {
                        text: text[cluster.text_range()].into(),
                        bytes: cluster.text_range(),
                        advance: cluster.advance(),
                        space: cluster.is_space_or_nbsp(),
                        joined: cluster.is_ligature_continuation(),
                        glyphs: cluster.glyphs().map(|g| (g.id, g.x, g.advance)).collect(),
                        face: face.clone(),
                    });
                }
            }
        }
        atoms
    }

    /// The hyphen that ends a broken word, shaped once per size and weight.
    fn hyphen(&mut self, format: &Format, size: f32, bold: bool) -> Option<Atom> {
        let key = (size.to_bits(), bold, false);
        if !self.hyphens.contains_key(&key) {
            let block = Block { kind: BlockKind::Paragraph, style: Default::default(), text: "-".into(), spans: Vec::new(), start: 0 };
            let atom = self.shape(&block, format, size, bold).into_iter().next()?;
            self.hyphens.insert(key, atom);
        }
        self.hyphens.get(&key).cloned()
    }
}

fn turn(pages: &mut Vec<Page>, page: &mut Page, y: &mut f32, at: u32) {
    page.end = at;
    pages.push(std::mem::replace(page, Page { start: at, ..Page::default() }));
    *y = 0.0;
}

/// The first line that no longer fits, leaving no single line on its own.
fn fitting(set: &Set, first: usize, room: f32, empty: bool) -> usize {
    let total = set.lines.len();
    let mut end = (first + (room / set.pitch + 0.001).max(0.0) as usize).min(total);
    if end < total {
        if total - end == 1 && end > first + 2 {
            end -= 1;
        }
        if first == 0 && end == 1 && !empty {
            end = 0;
        }
    }
    // Always make progress, even on a page smaller than a line.
    if empty { end.max(first + 1) } else { end }
}

fn place(runs: &mut Vec<Run>, set: &Set, index: usize, baseline: f32) {
    let line = &set.lines[index];
    let mut x = set.left + line.x;
    let mut open: Option<Run> = None;
    let atoms = set.atoms[line.first..line.end].iter().chain(line.hyphen.as_ref());
    for atom in atoms {
        if atom.space {
            // A run is a word, so that a toolkit may shape it by itself.
            runs.extend(open.take());
            x += atom.advance + line.extra;
            continue;
        }
        let face = &atom.face;
        let same = open.as_ref().is_some_and(|r| r.font == face.font && r.size == face.size && r.coords == face.coords);
        if !same {
            runs.extend(open.take());
        }
        let run = open.get_or_insert_with(|| Run {
            font: face.font.clone(),
            coords: face.coords.clone(),
            bold: face.bold,
            italic: face.italic,
            own: face.own,
            size: face.size,
            baseline,
            glyphs: Vec::new(),
            text: String::new(),
        });
        run.text.push_str(&atom.text);
        let mut pen = x;
        for &(id, offset, advance) in &atom.glyphs {
            run.glyphs.push(Glyph { id, x: pen + offset });
            pen += advance;
        }
        x += atom.advance;
    }
    runs.extend(open);
}

fn language(code: &str) -> Option<hypher::Lang> {
    let code: [u8; 2] = code.get(..2)?.to_ascii_lowercase().as_bytes().try_into().ok()?;
    hypher::Lang::from_iso(code)
}

/// Space between two blocks, in lines.
fn gap(previous: Option<&Block>, next: &Block) -> f32 {
    let Some(previous) = previous else { return 0.0 };
    let space = |kind: &BlockKind, before: bool| -> f32 { match kind {
        BlockKind::Heading { .. } => if before { 2.0 } else { 1.0 },
        BlockKind::Image { .. } | BlockKind::Separator => 1.0,
        BlockKind::Quote | BlockKind::Preformatted => 1.0,
        _ => 0.0,
    } };
    space(&previous.kind, false).max(space(&next.kind, true))
}

/// First-line indent in em. Like a printed book: only after another paragraph.
fn indent(block: &Block, previous: Option<&Block>) -> f32 {
    if block.kind != BlockKind::Paragraph || matches!(block.style.align, Some(Align::Center | Align::End)) {
        return 0.0;
    }
    if previous.is_some_and(|p| p.kind == BlockKind::Paragraph) { 1.3 } else { 0.0 }
}

/// Turns offsets in UTF-16 code units into bytes.
fn bytes(text: &str, start: u32, end: u32) -> Range<usize> {
    let mut units = 0;
    let (mut from, mut to) = (text.len(), text.len());
    for (at, c) in text.char_indices() {
        if units >= start && from == text.len() {
            from = at;
        }
        if units >= end {
            to = at;
            break;
        }
        units += c.len_utf16() as u32;
    }
    from.min(to)..to
}
