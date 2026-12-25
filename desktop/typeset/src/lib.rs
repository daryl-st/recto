//! Lays out chapters as pages of placed glyphs. Knows nothing about windows
//! or toolkits: whoever draws a page gets fonts, glyph numbers and positions.

mod breaking;
mod places;
mod traced;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use breaking::{Atom, Breaking, Face, Line};
use parley::fontique::Blob;
use parley::{FontContext, FontFamily, FontStyle, FontWeight, LayoutContext, StyleProperty};
use recto_core::{Align, Block, BlockKind, BlockStyle, Chapter, Style};

pub use parley::FontData;
pub use places::{Area, Letter};

/// Everything that decides where lines and pages break.
#[derive(Debug, Clone, PartialEq)]
pub struct Format {
    pub width: f32,
    pub height: f32,
    pub size: f32,
    /// Distance between baselines, relative to the text size.
    pub line: f32,
    pub justify: bool,
    /// Follow the book's alignment, indents and spacing.
    pub book_style: bool,
    pub family: String,
    /// Starts with two letters, such as "en". Decides how words are hyphenated.
    pub language: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub id: u32,
    /// Where its origin goes on the page, downwards from the top.
    pub x: f32,
    pub y: f32,
}

/// A word, or the part of one that shares a font, size and link.
#[derive(Debug, Clone)]
pub struct Run {
    pub font: FontData,
    /// Position on the axes of a variable font.
    pub coords: Vec<i16>,
    pub bold: bool,
    pub italic: bool,
    /// One of the fonts given to [`Typesetter::new`], rather than a stand-in.
    pub own: bool,
    pub size: f32,
    pub x: f32,
    pub width: f32,
    pub baseline: f32,
    pub glyphs: Vec<Glyph>,
    /// In reading order.
    pub letters: Vec<Letter>,
    /// Offsets in the chapter, in UTF-16 code units.
    pub start: u32,
    pub end: u32,
    pub underline: bool,
    pub strike: bool,
    pub link: Option<Arc<str>>,
    /// The number or dot of a list, which is not part of the text.
    pub marker: bool,
    /// Ends in a hyphen that is not part of the text.
    pub hyphenated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub path: Arc<str>,
    pub alt: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// A short line between two parts of a chapter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rule {
    pub x: f32,
    pub y: f32,
    pub width: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Page {
    /// Offsets in the chapter, in UTF-16 code units.
    pub start: u32,
    pub end: u32,
    pub runs: Vec<Run>,
    pub pictures: Vec<Picture>,
    pub rules: Vec<Rule>,
    /// How much of its height is used, with the space before what comes next.
    pub tall: f32,
}

impl Page {
    fn is_empty(&self) -> bool {
        self.runs.is_empty() && self.pictures.is_empty() && self.rules.is_empty()
    }
}

pub struct Typesetter {
    fonts: FontContext,
    layouts: LayoutContext<[u8; 4]>,
    /// Blobs of the reader's own fonts.
    own: Vec<u64>,
    hyphens: HashMap<(String, u32, bool), Option<Atom>>,
}

/// A paragraph broken into lines, before it is put on a page.
struct Set {
    atoms: Vec<Atom>,
    lines: Vec<Line>,
    /// Distance between baselines.
    pitch: f32,
    size: f32,
    left: f32,
    /// Where the block starts in the chapter.
    start: u32,
    /// Reads from right to left.
    rtl: bool,
    marker: Vec<Atom>,
}

/// The page being filled.
struct Filling<'a> {
    format: &'a Format,
    grid: f32,
    pages: Vec<Page>,
    page: Page,
    y: f32,
    /// Where the headings at the end of the page began, so that they can move
    /// on together with the text they belong to.
    heading: Option<(usize, f32, u32)>,
}

impl Filling<'_> {
    fn turn(&mut self, at: u32) {
        self.page.end = at;
        self.page.tall = self.y;
        self.pages.push(std::mem::replace(&mut self.page, Page { start: at, ..Page::default() }));
        self.y = 0.0;
        self.heading = None;
    }

    /// Ends the page before a new block, taking headings at its end along.
    fn turn_before(&mut self, at: u32) {
        let Some((first, y, start)) = self.heading.filter(|h| h.0 > 0) else { return self.turn(at) };
        let mut carried = self.page.runs.split_off(first);
        let below = self.y - y;
        self.y = y;
        self.turn(start);
        for run in &mut carried {
            run.baseline -= y;
            run.glyphs.iter_mut().for_each(|glyph| glyph.y -= y);
        }
        self.page.runs = carried;
        self.y = below;
    }

    /// Goes on to the next line of the grid, so that facing pages line up.
    fn snap(&mut self) {
        self.y = ((self.y / self.grid) - 0.01).ceil().max(0.0) * self.grid;
    }
}

impl Typesetter {
    pub fn new(fonts: impl IntoIterator<Item = &'static [u8]>) -> Self {
        let mut context = FontContext::new();
        let mut own = Vec::new();
        for font in fonts {
            let blob = Blob::new(Arc::new(font));
            own.push(blob.id());
            context.collection.register_fonts(blob, None);
        }
        Self { fonts: context, layouts: LayoutContext::new(), own, hyphens: HashMap::new() }
    }

    /// One more font, which goes by the family it says it is. Its glyphs are to
    /// be drawn from the file, as whoever draws may not know it by that name.
    pub fn add(&mut self, font: &'static [u8]) {
        self.fonts.collection.register_fonts(Blob::new(Arc::new(font)), None);
    }

    /// Breaks a chapter into pages. `picture` tells how large a picture is, in
    /// the units of the format, or nothing if it cannot be shown.
    pub fn pages(&mut self, chapter: &Chapter, format: &Format, mut picture: impl FnMut(&str) -> Option<(f32, f32)>) -> Vec<Page> {
        let grid = (format.size * format.line).round().max(1.0);
        let mut filling = Filling { format, grid, pages: Vec::new(), page: Page::default(), y: 0.0, heading: None };
        let mut previous: Option<&Block> = None;
        for block in &chapter.blocks {
            if !filling.page.is_empty() {
                if format.book_style && block.style.page_break {
                    filling.y += grid * 2.0;
                    filling.turn(block.start);
                } else {
                    filling.y += gap(previous, block, format, grid);
                }
            }
            match &block.kind {
                BlockKind::Image { path, alt } => {
                    let Some((width, height)) = picture(path).filter(|(w, h)| *w >= 1.0 && *h >= 1.0) else { continue };
                    let scale = (format.width / width).min(format.height / height).min(1.0);
                    let (mut width, mut height) = (width * scale, height * scale);
                    if filling.y + height > format.height && !filling.page.is_empty() {
                        filling.turn_before(block.start);
                        // A tall picture shrinks to stay with a heading that
                        // came along, unless that takes most of the page.
                        let room = format.height - filling.y;
                        if height > room && !filling.page.is_empty() {
                            if room >= format.height * 0.5 {
                                (width, height) = (width * room / height, room);
                            } else {
                                filling.turn(block.start);
                            }
                        }
                    }
                    let (x, y) = ((format.width - width) / 2.0, filling.y);
                    filling.page.pictures.push(Picture { path: path.as_str().into(), alt: alt.clone(), x, y, width, height });
                    filling.y += height;
                    filling.heading = None;
                }
                BlockKind::Separator => {
                    if filling.y + grid > format.height && !filling.page.is_empty() {
                        filling.turn(block.start);
                    }
                    let width = (format.width / 6.0).round();
                    filling.page.rules.push(Rule { x: ((format.width - width) / 2.0).round(), y: filling.y + (grid / 2.0).round(), width });
                    filling.y += grid;
                    filling.heading = None;
                }
                _ => {
                    let Some(set) = self.set(block, previous, format, grid) else { continue };
                    let is_heading = matches!(block.kind, BlockKind::Heading { .. });
                    fill(&mut filling, &set, is_heading);
                }
            }
            filling.snap();
            previous = Some(block);
        }
        if !filling.page.is_empty() || filling.pages.is_empty() {
            filling.turn(chapter.length + 1);
        }
        let mut pages = filling.pages;
        if let Some(last) = pages.last_mut() {
            last.end = chapter.length + 1;
        }
        pages
    }

    /// Breaks one block into lines. Nothing if there is nothing to see in it.
    fn set(&mut self, block: &Block, previous: Option<&Block>, format: &Format, grid: f32) -> Option<Set> {
        if block.text.trim().is_empty() {
            return None;
        }
        let plain = BlockStyle::default();
        let style = if format.book_style { &block.style } else { &plain };
        let mut family = format.family.as_str();
        let (scale, bold) = match block.kind {
            BlockKind::Heading { level } => {
                let level = level.clamp(1, 6) as usize - 1;
                ([1.65, 1.4, 1.15, 1.05, 1.0, 1.0][level], level >= 2)
            }
            BlockKind::Preformatted => {
                family = "monospace";
                (0.85, false)
            }
            _ => (style.scale.clamp(0.7, 2.0), false),
        };
        let size = format.size * scale;
        let is_heading = matches!(block.kind, BlockKind::Heading { .. });
        let flows = matches!(block.kind, BlockKind::Paragraph | BlockKind::Quote | BlockKind::ListItem { .. });
        // Left and right, never taking more than a quarter of the width each.
        let left = match block.kind {
            // A list needs room for its marker whatever the book says.
            BlockKind::ListItem { depth, .. } => 1.2 + 1.2 * f32::from(depth.min(4)) + style.left,
            BlockKind::Quote if style.left > 0.0 => style.left,
            BlockKind::Quote => 1.4,
            _ => style.left,
        };
        let right = if matches!(block.kind, BlockKind::Quote) && style.right == 0.0 && style.left == 0.0 { 1.4 } else { style.right };
        let widest = format.width * 0.25;
        let (left, right) = ((left * format.size).clamp(0.0, widest), (right * format.size).clamp(0.0, widest));

        let marker = match &block.kind {
            BlockKind::ListItem { marker: Some(marker), .. } => self.shape(&paragraph(marker), family, size, false).0,
            _ => Vec::new(),
        };
        // Long numbers push the text in rather than stick out.
        let left = left.max(marker.iter().map(|atom| atom.advance).sum::<f32>() + if marker.is_empty() { 0.0 } else { size * 0.5 });

        let (atoms, rtl) = self.shape(block, family, size, bold);
        let justify = format.justify && flows && matches!(style.align, None | Some(Align::Justify));
        let hyphen = self.hyphen(family, size, bold);
        let align = match style.align {
            Some(Align::Center) => Align::Center,
            Some(Align::End) if !rtl => Align::End,
            Some(Align::End) => Align::Start,
            _ if rtl => Align::End,
            _ => Align::Start,
        };
        let breaking = Breaking {
            width: format.width - left - right,
            indent: if flows { indent(block, previous, format.book_style) * format.size } else { 0.0 },
            justify,
            hyphenate: (flows && !rtl).then(|| language(&format.language)).flatten(),
            align,
        };
        let lines = breaking.lines(&atoms, hyphen);
        let pitch = if is_heading { (size * 1.25).max(grid) } else { (size * format.line).max(size * 1.1).min(grid.max(size * 1.25)) };
        // Text of the usual size keeps to the grid exactly.
        let pitch = if (pitch - grid).abs() < grid * 0.2 { grid } else { pitch };
        // Read from right to left, the wider margin is on the other side.
        let left = if rtl { right } else { left };
        Some(Set { atoms, lines, pitch, size, left, start: block.start, rtl, marker })
    }

    /// Turns text into atoms, in reading order. Also tells whether it reads
    /// from right to left.
    fn shape(&mut self, block: &Block, family: &str, size: f32, bold: bool) -> (Vec<Atom>, bool) {
        let text = block.text.as_str();
        let mut builder = self.layouts.ranged_builder(&mut self.fonts, text, 1.0, false);
        // Without a kind of font to stand in, other scripts can end up in one
        // where every letter is as wide as the next.
        let kind = if family.starts_with("Atkinson") { "sans-serif" } else { "serif" };
        let families = format!("{family}, {kind}");
        builder.push_default(StyleProperty::FontFamily(FontFamily::from(families.as_str())));
        builder.push_default(StyleProperty::FontSize(size));
        if bold {
            builder.push_default(StyleProperty::FontWeight(FontWeight::BOLD));
        }
        let mut spans = Vec::with_capacity(block.spans.len());
        for span in &block.spans {
            let range = bytes(text, span.start, span.end);
            if range.is_empty() {
                continue;
            }
            let has = |style| span.style.contains(style);
            if has(Style::BOLD) {
                builder.push(StyleProperty::FontWeight(FontWeight::BOLD), range.clone());
            }
            if has(Style::ITALIC) {
                builder.push(StyleProperty::FontStyle(FontStyle::Italic), range.clone());
            }
            if has(Style::MONOSPACE) {
                builder.push(StyleProperty::FontFamily(FontFamily::from("monospace")), range.clone());
            }
            if has(Style::SMALL_CAPS) {
                builder.push(StyleProperty::FontFeatures(parley::FontFeatures::from("\"smcp\"")), range.clone());
            }
            if has(Style::SUPERSCRIPT) || has(Style::SUBSCRIPT) {
                builder.push(StyleProperty::FontSize(size * 0.68), range.clone());
            }
            let link: Option<Arc<str>> = span.link.as_deref().map(Into::into);
            spans.push((range, span.style, link));
        }
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        let rtl = layout.is_rtl();
        let mut runs: Vec<_> = layout.lines().flat_map(|line| line.runs().collect::<Vec<_>>()).collect();
        // Runs come as they are seen; the breaker wants them as they are read.
        runs.sort_by_key(|run| run.text_range().start);
        let mut atoms = Vec::with_capacity(text.len());
        let mut unit = 0;
        for run in runs {
            let attributes = run.font_attrs();
            let face = Arc::new(Face {
                font: run.font().clone(),
                coords: run.normalized_coords().iter().map(|c| c.to_bits()).collect(),
                bold: attributes.weight.value() >= 600.0,
                italic: attributes.style != FontStyle::Normal,
                own: self.own.contains(&run.font().data.id()),
                size: run.font_size(),
            });
            let first = atoms.len();
            for cluster in run.clusters() {
                let range = cluster.text_range();
                let piece = &text[range.clone()];
                atoms.push(Atom {
                    unit: 0,
                    units: piece.encode_utf16().count() as u32,
                    text: piece.into(),
                    advance: cluster.advance(),
                    space: cluster.is_space_or_nbsp(),
                    joined: cluster.is_ligature_continuation(),
                    rtl: run.is_rtl(),
                    glyphs: cluster.glyphs().map(|g| (g.id, g.x, g.y, g.advance)).collect(),
                    face: face.clone(),
                    style: Style::default(),
                    link: None,
                    byte: range.start,
                });
            }
            atoms[first..].sort_by_key(|atom| atom.byte);
        }
        for atom in &mut atoms {
            atom.unit = unit;
            unit += atom.units;
        }
        for (range, style, link) in spans {
            let from = atoms.partition_point(|atom| atom.byte < range.start);
            let to = atoms.partition_point(|atom| atom.byte < range.end);
            for atom in &mut atoms[from..to.max(from)] {
                atom.style = atom.style.with(style);
                if link.is_some() {
                    atom.link.clone_from(&link);
                }
            }
        }
        (atoms, rtl)
    }

    /// The hyphen that ends a broken word, shaped once per font and size.
    fn hyphen(&mut self, family: &str, size: f32, bold: bool) -> Option<Atom> {
        let key = (family.to_owned(), size.to_bits(), bold);
        if let Some(known) = self.hyphens.get(&key) {
            return known.clone();
        }
        let atom = self.shape(&paragraph("-"), family, size, bold).0.into_iter().next();
        // Sizes change with a slider; there is no need to remember them all.
        if self.hyphens.len() > 64 {
            self.hyphens.clear();
        }
        self.hyphens.insert(key, atom.clone());
        atom
    }
}

fn paragraph(text: &str) -> Block {
    Block { kind: BlockKind::Paragraph, style: BlockStyle::default(), text: text.into(), spans: Vec::new(), start: 0 }
}

fn fill(filling: &mut Filling, set: &Set, is_heading: bool) {
    let at = |line: usize| set.start + set.atoms.get(set.lines[line].first).map_or(0, |atom| atom.unit);
    let mut line = 0;
    while line < set.lines.len() {
        let room = filling.format.height - filling.y;
        let end = fitting(set, line, room, filling.page.is_empty(), is_heading);
        if end == line {
            if line == 0 {
                filling.turn_before(set.start);
                // Headings that came along may fill the page by themselves.
                if !filling.page.is_empty() && fitting(set, 0, filling.format.height - filling.y, false, is_heading) == 0 {
                    filling.turn(set.start);
                }
            } else {
                filling.turn(at(line));
            }
            continue;
        }
        if is_heading && line == 0 {
            filling.heading.get_or_insert((filling.page.runs.len(), filling.y, set.start));
        } else if !is_heading {
            filling.heading = None;
        }
        for index in line..end {
            let baseline = (filling.y + set.pitch * 0.5 + set.size * 0.32).round();
            place(&mut filling.page.runs, set, index, baseline);
            filling.y += set.pitch;
        }
        line = end;
        if line < set.lines.len() {
            filling.turn(at(line));
        }
    }
}

/// The first line that no longer fits, leaving no single line on its own.
fn fitting(set: &Set, first: usize, room: f32, empty: bool, whole: bool) -> usize {
    let total = set.lines.len();
    let mut end = (first + (room / set.pitch + 0.01).max(0.0) as usize).min(total);
    if end < total {
        if whole && first == 0 && !empty {
            end = 0;
        }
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

/// The atoms of a line from left to right.
fn visual(atoms: &[Atom], rtl: bool) -> Vec<&Atom> {
    if !rtl && atoms.iter().all(|atom| !atom.rtl) {
        return atoms.iter().collect();
    }
    let mut parts: Vec<Vec<&Atom>> = atoms.chunk_by(|a, b| a.rtl == b.rtl).map(|part| part.iter().collect()).collect();
    for part in &mut parts {
        if part[0].rtl {
            part.reverse();
        }
    }
    if rtl {
        parts.reverse();
    }
    parts.into_iter().flatten().collect()
}

fn place(runs: &mut Vec<Run>, set: &Set, index: usize, baseline: f32) {
    let line = &set.lines[index];
    if index == 0 && !set.marker.is_empty() {
        let width: f32 = set.marker.iter().map(|atom| atom.advance).sum();
        let x = if set.rtl { set.left + line.x + line.width + set.size * 0.5 } else { set.left - width - set.size * 0.5 };
        let first = runs.len();
        words(runs, set.marker.iter(), x, 0.0, baseline, 0);
        for run in &mut runs[first..] {
            run.marker = true;
        }
    }
    let first = runs.len();
    let atoms = visual(&set.atoms[line.first..line.end], set.rtl);
    let x = words(runs, atoms.into_iter(), set.left + line.x, line.extra, baseline, set.start);
    if let Some(hyphen) = &line.hyphen {
        let last = if runs.len() > first { runs.last_mut() } else { None };
        match last {
            // The hyphen belongs to the word if it looks the same.
            Some(run) if run.font == hyphen.face.font && run.size == hyphen.face.size => {
                for &(id, dx, dy, _) in &hyphen.glyphs {
                    run.glyphs.push(Glyph { id, x: x + dx, y: run.baseline + dy });
                }
                run.width += hyphen.advance;
                run.hyphenated = true;
            }
            _ => {
                let start = runs.last().map_or(set.start, |run| run.end);
                words(runs, std::iter::once(hyphen), x, 0.0, baseline, start);
                if let Some(run) = runs.last_mut() {
                    (run.start, run.end, run.hyphenated) = (start, start, true);
                    run.letters.clear();
                }
            }
        }
    }
}

/// Adds atoms as runs of a word each. Returns where the last one ends.
fn words<'a>(runs: &mut Vec<Run>, atoms: impl Iterator<Item = &'a Atom>, mut x: f32, extra: f32, baseline: f32, start: u32) -> f32 {
    let first = runs.len();
    let mut open: Option<Run> = None;
    let mut last: Option<&Atom> = None;
    for atom in atoms {
        if atom.space {
            runs.extend(open.take());
            x += atom.advance + extra;
            continue;
        }
        if &*atom.text == "\n" {
            continue;
        }
        let face = &atom.face;
        let same = last.is_some_and(|l| Arc::ptr_eq(&l.face, face) && l.style == atom.style && l.link == atom.link);
        if !same {
            runs.extend(open.take());
        }
        last = Some(atom);
        let baseline = baseline
            - if atom.style.contains(Style::SUPERSCRIPT) {
                face.size * 0.5
            } else if atom.style.contains(Style::SUBSCRIPT) {
                face.size * -0.2
            } else {
                0.0
            };
        let at = start + atom.unit;
        let run = open.get_or_insert_with(|| Run {
            font: face.font.clone(),
            coords: face.coords.clone(),
            bold: face.bold,
            italic: face.italic,
            own: face.own,
            size: face.size,
            x,
            width: 0.0,
            baseline,
            glyphs: Vec::new(),
            letters: Vec::new(),
            start: at,
            end: at,
            underline: atom.style.contains(Style::UNDERLINE),
            strike: atom.style.contains(Style::STRIKE),
            link: atom.link.clone(),
            marker: false,
            hyphenated: false,
        });
        run.start = run.start.min(at);
        run.end = run.end.max(at + atom.units);
        run.letters.push(Letter { start: at, units: atom.units, x, width: atom.advance });
        let mut pen = x;
        for &(id, dx, dy, advance) in &atom.glyphs {
            run.glyphs.push(Glyph { id, x: pen + dx, y: run.baseline + dy });
            pen += advance;
        }
        x += atom.advance;
        run.width = x - run.x;
    }
    runs.extend(open);
    // Text from right to left was put down backwards.
    for run in &mut runs[first..] {
        run.letters.sort_by_key(|letter| letter.start);
    }
    x
}

fn language(code: &str) -> Option<hypher::Lang> {
    let code: [u8; 2] = code.get(..2)?.to_ascii_lowercase().as_bytes().try_into().ok()?;
    hypher::Lang::from_iso(code)
}

/// Space between two blocks, in whole lines of the grid.
fn gap(previous: Option<&Block>, next: &Block, format: &Format, grid: f32) -> f32 {
    let Some(previous) = previous else { return 0.0 };
    let below = previous.style.bottom.filter(|_| format.book_style);
    let above = next.style.top.filter(|_| format.book_style);
    let lines = if below.is_some() || above.is_some() {
        let em = below.unwrap_or(0.0).max(above.unwrap_or(0.0)).clamp(0.0, 6.0);
        (em * format.size / grid).round()
    } else {
        space(&previous.kind, false).max(space(&next.kind, true))
    };
    lines * grid
}

fn space(kind: &BlockKind, before: bool) -> f32 {
    match kind {
        BlockKind::Heading { .. } if before => 2.0,
        BlockKind::Heading { .. } | BlockKind::Image { .. } | BlockKind::Separator => 1.0,
        BlockKind::Quote | BlockKind::Preformatted => 1.0,
        BlockKind::Paragraph | BlockKind::ListItem { .. } => 0.0,
    }
}

/// First-line indent in em. Like a printed book: only after another paragraph.
fn indent(block: &Block, previous: Option<&Block>, book_style: bool) -> f32 {
    if block.kind != BlockKind::Paragraph {
        return 0.0;
    }
    if book_style {
        let style = &block.style;
        if matches!(style.align, Some(Align::Center | Align::End)) {
            return 0.0;
        }
        if let Some(indent) = style.indent {
            return indent.clamp(0.0, 4.0);
        }
        // Paragraphs set apart by space need no indent.
        if style.top.unwrap_or(0.0) > 0.3 || style.bottom.unwrap_or(0.0) > 0.3 {
            return 0.0;
        }
    }
    if previous.is_some_and(|p| p.kind == BlockKind::Paragraph) { 1.3 } else { 0.0 }
}

/// Turns offsets in UTF-16 code units into bytes.
fn bytes(text: &str, start: u32, end: u32) -> Range<usize> {
    let mut units = 0;
    let (mut from, mut to) = (None, text.len());
    for (at, c) in text.char_indices() {
        if units >= start && from.is_none() {
            from = Some(at);
        }
        if units >= end {
            to = at;
            break;
        }
        units += c.len_utf16() as u32;
    }
    from.unwrap_or(to).min(to)..to
}

#[cfg(test)]
mod tests;
