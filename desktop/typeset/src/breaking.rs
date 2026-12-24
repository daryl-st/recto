//! Breaks a paragraph into lines by weighing all of it at once, after Knuth
//! and Plass, so that no line is loose only because the one before was full.

use std::ops::Range;
use std::sync::Arc;

use hypher::Lang;
use parley::FontData;
use recto_core::{Align, Style};

#[derive(Debug)]
pub struct Face {
    pub font: FontData,
    pub coords: Vec<i16>,
    pub bold: bool,
    pub italic: bool,
    pub own: bool,
    pub size: f32,
}

/// The smallest piece of text that stays whole.
#[derive(Debug, Clone)]
pub struct Atom {
    pub text: Box<str>,
    /// Offset in the block and length, in UTF-16 code units.
    pub unit: u32,
    pub units: u32,
    pub byte: usize,
    pub advance: f32,
    pub space: bool,
    /// Drawn as part of the atom before, as in "fi".
    pub joined: bool,
    pub rtl: bool,
    /// Glyph, offset to the right and up, and advance.
    pub glyphs: Vec<(u32, f32, f32, f32)>,
    pub face: Arc<Face>,
    pub style: Style,
    pub link: Option<Arc<str>>,
}

pub struct Breaking {
    pub width: f32,
    pub indent: f32,
    pub justify: bool,
    pub hyphenate: Option<Lang>,
    pub align: Align,
}

#[derive(Debug)]
pub struct Line {
    pub first: usize,
    /// Leaves out the space the line ends in.
    pub end: usize,
    pub x: f32,
    /// Of the text, once its spaces are stretched.
    pub width: f32,
    /// Added to every space.
    pub extra: f32,
    pub hyphen: Option<Atom>,
}

/// A place where a line may end.
#[derive(Debug, Clone, Copy)]
struct Place {
    /// Atoms on the line stop here.
    end: usize,
    /// The next line starts here.
    next: usize,
    hyphen: bool,
    forced: bool,
}

#[derive(Clone, Copy)]
struct Best {
    cost: f64,
    from: usize,
}

const HYPHEN: f64 = 3000.0;
const SECOND_HYPHEN: f64 = 8000.0;
/// Spaces may shrink by this much and like to grow by no more than that.
const SHRINK: f32 = 0.22;
const STRETCH: f32 = 0.5;

impl Breaking {
    pub fn lines(&self, atoms: &[Atom], hyphen: Option<Atom>) -> Vec<Line> {
        let hangs = self.justify && matches!(self.align, Align::Start);
        let dash = hyphen.as_ref().map_or(0.0, |h| h.advance);
        let places = self.places(atoms, hyphen.is_some());
        // Widths and spaces up to each atom, so that any line is a subtraction.
        let mut sums = Vec::with_capacity(atoms.len() + 1);
        let (mut width, mut spaces, mut space) = (0.0, 0u32, 0.0);
        sums.push((width, spaces, space));
        for atom in atoms {
            width += atom.advance;
            if atom.space {
                spaces += 1;
                space += atom.advance;
            }
            sums.push((width, spaces, space));
        }
        let measure = |from: usize, to: usize| {
            let start = if from == 0 { 0 } else { places[from].next };
            let place = places[to];
            let end = place.end.max(start);
            let (a, b) = (sums[start], sums[end]);
            let mut width = b.0 - a.0 + if from == 0 { self.indent } else { 0.0 };
            if hangs {
                width -= hang(atoms, start, end, place.hyphen, dash).1;
            }
            (width + if place.hyphen { dash } else { 0.0 }, b.1 - a.1, b.2 - a.2)
        };

        // places[0] is the start of the paragraph.
        let mut best = vec![Best { cost: f64::INFINITY, from: 0 }; places.len()];
        best[0].cost = 0.0;
        let mut oldest = 0;
        for to in 1..places.len() {
            let last = places[to].forced;
            for from in (oldest..to).rev() {
                if best[from].cost.is_finite() {
                    let (width, _, space) = measure(from, to);
                    let left = self.width - width;
                    let tight = if self.justify { space * SHRINK } else { 0.0 };
                    if left < -tight - 0.01 {
                        // Longer lines only get worse. One that cannot be
                        // broken at all sticks out.
                        if best[to].cost.is_infinite() {
                            best[to] = Best { cost: best[from].cost + 1e12, from };
                        }
                        break;
                    }
                    let ratio = if last && left >= 0.0 {
                        0.0
                    } else if !self.justify {
                        left / (self.width * 0.15)
                    } else if left < 0.0 {
                        left / tight.max(0.01)
                    } else {
                        left / (space * STRETCH).max(1.0)
                    };
                    let mut cost = (10.0 + 100.0 * f64::from(ratio.abs().min(20.0)).powi(3)).powi(2);
                    if places[to].hyphen {
                        cost += HYPHEN + if places[from].hyphen { SECOND_HYPHEN } else { 0.0 };
                    }
                    if best[from].cost + cost < best[to].cost {
                        best[to] = Best { cost: best[from].cost + cost, from };
                    }
                }
                if places[from].forced {
                    break;
                }
            }
            if last {
                oldest = to;
            }
        }

        let mut chosen = Vec::new();
        let mut at = places.len() - 1;
        while at > 0 {
            chosen.push((best[at].from, at));
            at = best[at].from;
        }
        chosen.reverse();
        chosen
            .into_iter()
            .map(|(from, to)| {
                let start = if from == 0 { 0 } else { places[from].next };
                let place = places[to];
                let end = place.end.max(start);
                let (width, spaces, _) = measure(from, to);
                let left = self.width - width;
                let indent = if from == 0 { self.indent } else { 0.0 };
                let outside = if hangs { hang(atoms, start, end, place.hyphen, dash).0 } else { 0.0 };
                let full = self.justify && spaces > 0 && (!place.forced || left < 0.0);
                let x = match self.align {
                    Align::Center => left / 2.0,
                    Align::End if full => 0.0,
                    Align::End => left,
                    _ => 0.0,
                };
                Line {
                    first: start,
                    end,
                    // Read from right to left, the indent is on the right.
                    x: if matches!(self.align, Align::End) { x } else { x + indent - outside },
                    width: if full { self.width } else { width } - indent,
                    extra: if full { left / spaces as f32 } else { 0.0 },
                    hyphen: place.hyphen.then(|| hyphen.clone()).flatten(),
                }
            })
            .collect()
    }

    fn places(&self, atoms: &[Atom], can_hyphenate: bool) -> Vec<Place> {
        let mut places = vec![Place { end: 0, next: 0, hyphen: false, forced: true }];
        let mut word = 0;
        for (i, atom) in atoms.iter().enumerate() {
            let piece = &*atom.text;
            let newline = piece.contains(['\n', '\u{2028}']);
            let breaks = atom.space && !piece.contains(['\u{a0}', '\u{202f}']);
            if newline || breaks {
                if can_hyphenate {
                    self.hyphenate(atoms, word..i, &mut places);
                }
                places.push(Place { end: i, next: i + 1, hyphen: false, forced: newline });
                word = i + 1;
            } else if matches!(piece, "-" | "\u{2010}" | "\u{2013}" | "\u{2014}") && i > word
                // A closing mark never starts a line.
                && atoms.get(i + 1).is_some_and(|next| next.text.starts_with(|c: char| c.is_alphanumeric() || "\u{201c}\u{2018}(".contains(c)))
            {
                places.push(Place { end: i + 1, next: i + 1, hyphen: false, forced: false });
                word = i + 1;
            } else if atoms.get(i + 1).is_some_and(|next| breaks_between(piece, &next.text)) {
                places.push(Place { end: i + 1, next: i + 1, hyphen: false, forced: false });
                word = i + 1;
            }
        }
        if can_hyphenate {
            self.hyphenate(atoms, word..atoms.len(), &mut places);
        }
        places.push(Place { end: atoms.len(), next: atoms.len(), hyphen: false, forced: true });
        places
    }

    fn hyphenate(&self, atoms: &[Atom], word: Range<usize>, places: &mut Vec<Place>) {
        let Some(language) = self.hyphenate else { return };
        if word.len() < 5 {
            return;
        }
        let whole: String = atoms[word.clone()].iter().map(|atom| &*atom.text).collect();
        let first = atoms[word.start].byte;
        let bare = whole.trim_start_matches(|c: char| !c.is_alphabetic());
        let from = first + whole.len() - bare.len();
        let bare = bare.trim_end_matches(|c: char| !c.is_alphabetic());
        // Names and words with signs inside stay whole.
        if bare.chars().count() < 6 || !bare.chars().all(char::is_alphabetic) || bare.starts_with(char::is_uppercase) {
            return;
        }
        let mut at = from;
        let mut atom = word.start;
        for part in hypher::hyphenate(bare, language) {
            at += part.len();
            if at >= from + bare.len() {
                break;
            }
            while atom < word.end && atoms[atom].byte < at {
                atom += 1;
            }
            if atom < word.end && atoms[atom].byte == at && !atoms[atom].joined {
                places.push(Place { end: atom, next: atom, hyphen: true, forced: false });
            }
        }
    }
}

/// Chinese and Japanese may break between any two characters, except that no
/// closing mark starts a line and no opening mark ends one.
fn breaks_between(this: &str, next: &str) -> bool {
    let wide = |c: char| matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}');
    let (Some(a), Some(b)) = (this.chars().next(), next.chars().next()) else { return false };
    (wide(a) || wide(b))
        && !next.starts_with(char::is_whitespace)
        && !"「『（〔［｛〈《【([{“‘".contains(a)
        && !"、。，．・：；？！」』）〕］｝〉》】ーぁぃぅぇぉっゃゅょァィゥェォッャュョ々…,.:;?!)]}”’".contains(b)
}

/// How far the marks at both ends of a line hang into the margins. Edges look
/// straighter when small marks sit a little outside.
fn hang(atoms: &[Atom], start: usize, end: usize, hyphen: bool, dash: f32) -> (f32, f32) {
    if start >= end {
        return (0.0, 0.0);
    }
    let left = match &*atoms[start].text {
        "\u{201c}" | "\"" | "\u{2018}" | "'" => atoms[start].advance * 0.5,
        _ => 0.0,
    };
    let right = if hyphen {
        dash * 0.6
    } else {
        let share = match &*atoms[end - 1].text {
            "." | "," | "-" => 0.6,
            "\u{201d}" | "\"" | "\u{2019}" | "'" => 0.5,
            ":" | ";" => 0.3,
            "\u{2014}" | "!" | "?" => 0.15,
            _ => 0.0,
        };
        atoms[end - 1].advance * share
    };
    (left, left + right)
}
