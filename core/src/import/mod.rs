//! Reading places and annotations from other reading apps, read from the
//! files those apps leave: KOReader's settings next to each book, and the
//! backups of ReadEra and Moon+ Reader.
//!
//! Other apps count places their own way, so nothing they say is trusted as
//! an exact place. A highlight is found again by its text, and the chapter
//! and share of the book they give only choose between several matches. A
//! reading place, which has no text, goes to the chapter and share they give.

mod koreader;
mod lua;
mod moon;
mod readera;

pub use koreader::read_koreader;
pub use moon::read_moon;
pub use readera::read_readera;

use crate::store::{NEW_UID, NOW};
use crate::{Annotation, Book, NORMALIZER_VERSION, Position, Result, Store};
use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

/// Where another app says something is. Any part may be missing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hint {
    /// Chapter, or page in a PDF or comic, counted from 0.
    pub chapter: Option<u32>,
    /// Share of the whole book, from 0 to 1.
    pub ratio: Option<f64>,
    /// Characters into the chapter, as the other app counts them.
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ForeignMark {
    /// The highlighted text; for a bookmark, perhaps some text near it.
    pub text: String,
    pub note: String,
    /// One of Recto's highlighters.
    pub color: u32,
    pub bookmark: bool,
    /// Milliseconds since 1970.
    pub created: i64,
    pub hint: Hint,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ForeignBook {
    /// File name with its extension, without folders.
    pub file_name: String,
    pub title: String,
    pub authors: String,
    pub size: Option<u64>,
    pub place: Option<Hint>,
    /// When it was last read there, in milliseconds since 1970, or 0.
    pub read_at: i64,
    pub finished: Option<bool>,
    pub marks: Vec<ForeignMark>,
}

/// Everything about one book, placed in Recto's own text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Placed {
    pub position: Option<(Position, f32)>,
    pub annotations: Vec<Annotation>,
    /// Highlights whose text could not be found.
    pub missed: u32,
}

/// What importing one book added.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Imported {
    pub annotations: u32,
    pub moved: bool,
}

const QUOTE_LENGTH: usize = 40;
/// Highlights are found by at most this much of their start.
const NEEDLE: usize = 80;

/// Places what another app knows about this book in its text.
pub fn place(book: &mut Book, app: &str, foreign: &ForeignBook) -> Placed {
    let mut text = Texts::new(book);
    let mut placed = Placed::default();
    if let Some(hint) = foreign.place
        && let Some((chapter, offset)) = text.at(hint) {
            let quote = text.quote(chapter, offset);
            let progress = foreign.place.and_then(|h| h.ratio).map_or_else(|| text.progress(chapter, offset), |r| r as f32);
            placed.position =
                Some((Position { chapter, offset, quote, normalizer: NORMALIZER_VERSION }, progress.clamp(0.0, 1.0)));
        }
    for mark in &foreign.marks {
        let found = if mark.bookmark {
            text.find(&mark.text, mark.hint).map(|(c, s, _)| (c, s, s)).or_else(|| text.at(mark.hint).map(|(c, o)| (c, o, o)))
        } else {
            text.find(&mark.text, mark.hint)
        };
        let Some((chapter, start, end)) = found else {
            placed.missed += 1;
            continue;
        };
        let quote = if start == end { text.quote(chapter, start) } else { text.slice(chapter, start, end) };
        let mut hash = Sha256::new();
        for part in [app, &mark.created.to_string(), &mark.text, &chapter.to_string(), &start.to_string()] {
            hash.update(part.as_bytes());
            hash.update([0]);
        }
        let uid: String = hash.finalize()[..16].iter().map(|b| format!("{b:02x}")).collect();
        placed.annotations.push(Annotation {
            chapter,
            start,
            end,
            quote,
            normalizer: NORMALIZER_VERSION,
            color: mark.color,
            note: mark.note.trim().to_owned(),
            section: text.section(chapter, start),
            progress: text.progress(chapter, start),
            created_at: mark.created,
            changed_at: mark.created,
            uid,
            ..Default::default()
        });
    }
    placed
}

/// The book's text, folded so that small differences do not matter, read
/// only as far as needed.
struct Texts<'a> {
    book: &'a mut Book,
    weights: Vec<u64>,
    chapters: HashMap<u32, Option<Folded>>,
}

struct Folded {
    /// The chapter's text as Recto has it.
    text: Vec<u16>,
    /// Lower case, one space for any white space, without soft hyphens.
    folded: String,
    /// For each byte of `folded`, where it came from in `text`.
    from: Vec<u32>,
    /// Named places in the chapter, for the table of contents.
    anchors: Vec<(String, u32)>,
}

impl<'a> Texts<'a> {
    fn new(book: &'a mut Book) -> Self {
        let weights = book.chapter_weights();
        Self { book, weights, chapters: HashMap::new() }
    }

    fn count(&self) -> u32 {
        self.weights.len() as u32
    }

    fn chapter(&mut self, index: u32) -> Option<&Folded> {
        if index >= self.count() {
            return None;
        }
        let book = &mut *self.book;
        self.chapters
            .entry(index)
            .or_insert_with(|| {
                book.chapter(index as usize).ok().map(|c| {
                    let anchors = c.anchors.iter().map(|a| (a.id.clone(), a.offset)).collect();
                    fold_chapter(c.text().encode_utf16().collect(), anchors)
                })
            })
            .as_ref()
    }

    /// Where a chapter starts, as a share of the book.
    fn share(&self, chapter: u32) -> (f64, f64) {
        let total: u64 = self.weights.iter().sum::<u64>().max(1);
        let before: u64 = self.weights.iter().take(chapter as usize).sum();
        let own = self.weights.get(chapter as usize).copied().unwrap_or(0);
        (before as f64 / total as f64, own as f64 / total as f64)
    }

    fn progress(&self, chapter: u32, offset: u32) -> f32 {
        let (start, own) = self.share(chapter);
        let length = self.chapters.get(&chapter).and_then(|c| c.as_ref()).map_or(0, |c| c.text.len());
        let within = if length == 0 { 0.0 } else { f64::from(offset) / length as f64 };
        (start + own * within.min(1.0)) as f32
    }

    /// The chapter a share of the book falls in.
    fn chapter_at(&self, ratio: f64) -> u32 {
        let total: u64 = self.weights.iter().sum::<u64>().max(1);
        let target = (ratio.clamp(0.0, 1.0) * total as f64) as u64;
        let mut sum = 0;
        for (i, w) in self.weights.iter().enumerate() {
            sum += w;
            if sum > target {
                return i as u32;
            }
        }
        self.count().saturating_sub(1)
    }

    /// The best guess at a chapter and a place in it, in Recto's units.
    fn guess(&mut self, hint: Hint) -> Option<(u32, Option<f64>)> {
        if self.count() == 0 {
            return None;
        }
        let chapter = match hint.chapter {
            Some(c) if c < self.count() => c,
            _ => self.chapter_at(hint.ratio?),
        };
        let (start, own) = self.share(chapter);
        let within = match (hint.offset, hint.ratio) {
            (Some(offset), _) => self.chapter(chapter).map(|c| f64::from(offset) / c.text.len().max(1) as f64),
            (None, Some(ratio)) if own > 0.0 => Some((ratio - start) / own),
            _ => None,
        };
        Some((chapter, within.map(|w| w.clamp(0.0, 1.0))))
    }

    /// A place without text: the start of a line near where the hint says.
    fn at(&mut self, hint: Hint) -> Option<(u32, u32)> {
        let (chapter, within) = self.guess(hint)?;
        let text = &self.chapter(chapter)?.text;
        let mut offset = (within.unwrap_or(0.0) * text.len() as f64) as usize;
        if offset > 0 {
            // Back to the start of the paragraph, or of the word.
            let line = text[..offset].iter().rposition(|&c| c == u16::from(b'\n')).map(|i| i + 1);
            let word = text[..offset].iter().rposition(|&c| c == u16::from(b' ')).map(|i| i + 1);
            offset = match line {
                Some(l) if offset - l < 400 => l,
                _ => word.unwrap_or(offset),
            };
        }
        Some((chapter, offset.min(text.len()) as u32))
    }

    /// Where a highlighted text is: chapter, start and end.
    fn find(&mut self, wanted: &str, hint: Hint) -> Option<(u32, u32, u32)> {
        let needle = fold_text(wanted);
        if needle.chars().count() < 3 {
            return None;
        }
        let (first, within) = self.guess(hint).unwrap_or((0, None));
        let mut order: Vec<u32> = (0..self.count()).collect();
        order.sort_by_key(|&c| (c.abs_diff(first), c));
        let head: String = needle.chars().take(NEEDLE).collect();
        let tail: String = {
            let chars: Vec<char> = needle.chars().collect();
            chars[chars.len().saturating_sub(NEEDLE / 2)..].iter().collect()
        };
        let whole = head.len() == needle.len();
        for chapter in order {
            let Some(c) = self.chapter(chapter) else { continue };
            let target = if chapter == first { within.map_or(0, |w| (w * c.folded.len() as f64) as usize) } else { 0 };
            let Some(start) = c.folded.match_indices(&head).map(|(i, _)| i).take(1000).min_by_key(|&i| i.abs_diff(target))
            else {
                continue;
            };
            let end = if whole {
                start + needle.len()
            } else {
                // The rest of a long highlight may differ a little; its end
                // is wherever its last words are.
                let limit = (start + needle.len() * 2).min(c.folded.len());
                let from = start + head.len();
                match c.folded.get(from..limit).and_then(|rest| rest.find(&tail)) {
                    Some(i) => from + i + tail.len(),
                    None => (start + needle.len()).min(c.folded.len()),
                }
            };
            let begin = c.from[start];
            let finish = if end >= c.from.len() { c.text.len() as u32 } else { c.from[end - 1] + 1 };
            // A character that took two units ends one later.
            let finish = if (finish as usize) < c.text.len() && is_high_surrogate(c.text[finish as usize - 1]) {
                finish + 1
            } else {
                finish
            };
            return Some((chapter, begin, finish.max(begin)));
        }
        None
    }

    fn slice(&mut self, chapter: u32, start: u32, end: u32) -> String {
        self.chapter(chapter).map_or_else(String::new, |c| {
            let end = (end as usize).min(c.text.len());
            String::from_utf16_lossy(&c.text[(start as usize).min(end)..end])
        })
    }

    fn quote(&mut self, chapter: u32, offset: u32) -> String {
        self.chapter(chapter).map_or_else(String::new, |c| {
            let start = (offset as usize).min(c.text.len());
            let mut end = (start + QUOTE_LENGTH).min(c.text.len());
            if end < c.text.len() && is_high_surrogate(c.text[end - 1]) {
                end += 1;
            }
            String::from_utf16_lossy(&c.text[start..end])
        })
    }

    /// The section a place is in, named as the app names it.
    fn section(&mut self, chapter: u32, offset: u32) -> String {
        let anchors = self.chapter(chapter).map(|c| c.anchors.clone()).unwrap_or_default();
        let is_pages = self.book.pages().is_some();
        let toc = self.book.toc();
        if is_pages {
            // Pages are named by their number too, as in the app.
            let title = toc.iter().rev().find(|e| e.chapter as u32 <= chapter).map(|e| e.title.as_str()).unwrap_or_default();
            let mut name = [title, &format!("page {}", chapter + 1)].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(", ");
            if let Some(first) = name.get(..1) {
                name = first.to_uppercase() + &name[1..];
            }
            return name;
        }
        toc.iter()
            .rev()
            .find(|e| {
                let other = e.chapter as u32;
                other < chapter
                    || other == chapter
                        && e.anchor.as_ref().is_none_or(|anchor| anchors.iter().any(|(id, at)| id == anchor && *at <= offset))
            })
            .map(|e| e.title.clone())
            .unwrap_or_default()
    }
}

fn is_high_surrogate(unit: u16) -> bool {
    (0xD800..0xDC00).contains(&unit)
}

/// Characters that one app keeps and another leaves out.
fn ignored(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{fffc}')
}

fn same(c: char) -> char {
    match c {
        '\u{2018}' | '\u{2019}' | '\u{201b}' | '\u{2032}' => '\'',
        '\u{201c}' | '\u{201d}' | '\u{201f}' | '\u{2033}' => '"',
        _ => c,
    }
}

fn fold_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.nfc() {
        push(&mut out, c, |_| {});
    }
    out.trim_end().to_owned()
}

/// Adds one character, folded; `mark` is called once for each byte added.
fn push(out: &mut String, c: char, mut mark: impl FnMut(usize)) {
    if ignored(c) {
        return;
    }
    if c.is_whitespace() {
        if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
            mark(1);
        }
        return;
    }
    for lower in same(c).to_lowercase() {
        out.push(lower);
        mark(lower.len_utf8());
    }
}

fn fold_chapter(text: Vec<u16>, anchors: Vec<(String, u32)>) -> Folded {
    let mut folded = String::with_capacity(text.len());
    let mut from = Vec::with_capacity(text.len());
    let mut unit = 0u32;
    for c in char::decode_utf16(text.iter().copied()) {
        let c = c.unwrap_or(char::REPLACEMENT_CHARACTER);
        push(&mut folded, c, |bytes| from.extend(std::iter::repeat_n(unit, bytes)));
        unit += c.len_utf16() as u32;
    }
    Folded { text, folded, from, anchors }
}

impl Store {
    /// The book in the library that another app's book is, if it has a file
    /// to open: by file name, and size when known, else by title and author.
    pub fn find_foreign(&self, book: &ForeignBook) -> Result<Option<i64>> {
        if !book.file_name.is_empty() {
            let by_name = self
                .db
                .query_row(
                    "SELECT book_id FROM files WHERE name = ?1 COLLATE NOCASE
                     ORDER BY (?2 IS NOT NULL AND size = ?2) DESC, seen DESC LIMIT 1",
                    params![book.file_name, book.size.map(|s| s as i64)],
                    |r| r.get(0),
                )
                .optional()?;
            if by_name.is_some() {
                return Ok(by_name);
            }
        }
        if book.title.trim().is_empty() {
            return Ok(None);
        }
        let mut query = self.db.prepare(
            "SELECT b.id, b.author FROM books b WHERE b.title = trim(?1) COLLATE NOCASE
             AND EXISTS (SELECT 1 FROM files WHERE book_id = b.id)",
        )?;
        let found: Vec<(i64, String)> =
            query.query_map([&book.title], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let wanted = fold_text(&book.authors);
        let same_author: Vec<i64> = found
            .iter()
            .filter(|(_, author)| {
                let author = fold_text(author);
                wanted.is_empty() || author.is_empty() || author.contains(&wanted) || wanted.contains(&author)
                    || author.split([' ', ',']).filter(|w| w.len() > 2).any(|w| wanted.contains(w))
            })
            .map(|(id, _)| *id)
            .collect();
        Ok(match same_author[..] {
            [id] => Some(id),
            _ => None,
        })
    }

    /// Adds what was placed. Annotations already here, by id or by place,
    /// are left alone; the place moves only if it was read there later.
    pub fn import(&mut self, book: i64, placed: &Placed, read_at: i64, finished: Option<bool>) -> Result<Imported> {
        let tx = self.db.transaction()?;
        let mut imported = Imported::default();
        {
            let mut add = tx.prepare(&format!(
                "INSERT INTO annotations
                    (book_id, chapter, start, end, quote, normalizer, color, note, section, progress, created_at, uid, changed_at)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, coalesce(nullif(?12, ''), {NEW_UID}), max(?11, 1)
                 WHERE NOT EXISTS (SELECT 1 FROM annotations WHERE uid = ?12)
                    AND NOT EXISTS (SELECT 1 FROM removed WHERE uid = ?12)
                    AND NOT EXISTS (SELECT 1 FROM annotations WHERE book_id = ?1 AND chapter = ?2 AND start = ?3 AND end = ?4)"
            ))?;
            for a in &placed.annotations {
                imported.annotations += add.execute(params![
                    book, a.chapter, a.start, a.end, a.quote, a.normalizer, a.color, a.note, a.section, a.progress,
                    a.created_at, a.uid
                ])? as u32;
            }
        }
        if let Some((p, progress)) = &placed.position {
            imported.moved = tx.execute(
                "UPDATE books SET chapter = ?2, offset = ?3, quote = ?4, normalizer = ?5, progress = ?6, moved_at = ?7
                 WHERE id = ?1 AND moved_at < ?7",
                params![book, p.chapter, p.offset, p.quote, p.normalizer, progress, read_at],
            )? > 0;
        }
        if let Some(finished) = finished {
            tx.execute(
                &format!(
                    "UPDATE books SET finished = ?2, finished_at = max({NOW}, ?3) WHERE id = ?1 AND finished <> ?2
                     AND finished_at < ?3"
                ),
                params![book, finished, read_at],
            )?;
        }
        tx.commit()?;
        Ok(imported)
    }
}

/// Days from 1970 to a date, for times written as text.
pub(crate) fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let of_era_days = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_era_days - 719_468
}

/// Milliseconds from a time written as "2024-01-31 12:00:00", in the local
/// time that is `offset` milliseconds ahead of UTC.
pub(crate) fn local_time(text: &str, offset: i64) -> Option<i64> {
    let numbers: Vec<i64> = text.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map_while(|p| p.parse().ok()).collect();
    let [year, month, day, ref rest @ ..] = numbers[..] else { return None };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || !(1900..=3000).contains(&year) {
        return None;
    }
    let seconds = rest.first().unwrap_or(&0) * 3600 + rest.get(1).unwrap_or(&0) * 60 + rest.get(2).unwrap_or(&0);
    Some((days(year, month, day) * 86_400 + seconds) * 1000 - offset)
}

/// Times from other apps may be seconds or milliseconds.
pub(crate) fn millis(time: f64) -> i64 {
    if !time.is_finite() || time <= 0.0 {
        0
    } else if time < 100_000_000_000.0 {
        (time * 1000.0) as i64
    } else {
        time.min(100_000_000_000_000.0) as i64
    }
}

/// The nearest of Recto's highlighters to a color: yellow, red, green or
/// blue, numbered as in the app.
pub(crate) fn highlighter(red: u8, green: u8, blue: u8) -> u32 {
    let (r, g, b) = (f32::from(red), f32::from(green), f32::from(blue));
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max - min < 30.0 {
        return 0;
    }
    let hue = if max == r {
        60.0 * ((g - b) / (max - min)).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / (max - min) + 2.0)
    } else {
        60.0 * ((r - g) / (max - min) + 4.0)
    };
    match hue {
        h if !(25.0..300.0).contains(&h) => 1,
        h if h < 70.0 => 0,
        h if h < 165.0 => 2,
        _ => 3,
    }
}

/// A highlighter by the name of a color.
pub(crate) fn named_highlighter(name: &str) -> u32 {
    match name.trim().to_ascii_lowercase().as_str() {
        "red" | "orange" | "pink" | "purple" | "magenta" => 1,
        "green" | "olive" => 2,
        "blue" | "cyan" | "teal" => 3,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FoundFile, Identity};
    use std::io::Cursor;

    fn book(text: &str) -> Book {
        Book::open(Cursor::new(text.as_bytes().to_vec()), "a.txt").unwrap()
    }

    fn mark(text: &str, hint: Hint) -> ForeignMark {
        ForeignMark { text: text.into(), created: 7, hint, ..Default::default() }
    }

    #[test]
    fn highlights_are_found_by_their_text() {
        let text = "It was the best of times, it was the worst of times.\n\nAnd then it was the best of times again, \u{2019}quoted\u{2019}.";
        let mut book = book(text);
        let chapter = book.chapter(0).unwrap().text();
        let second = chapter.rfind("the best").unwrap() as u32;
        let foreign = ForeignBook {
            marks: vec![
                // Near the end, so the later of two matches.
                mark("THE  best of\ntimes", Hint { ratio: Some(0.9), ..Default::default() }),
                mark("the worst of times", Hint::default()),
                mark("'quoted'", Hint::default()),
                mark("not in this book", Hint::default()),
                ForeignMark { bookmark: true, ..mark("", Hint { ratio: Some(0.6), ..Default::default() }) },
            ],
            ..Default::default()
        };
        let placed = place(&mut book, "test", &foreign);
        assert_eq!(placed.missed, 1);
        let found: Vec<_> = placed.annotations.iter().map(|a| (a.start, a.end, a.quote.as_str())).collect();
        let quoted = chapter.find('\u{2019}').unwrap() as u32;
        assert_eq!(found[0], (second, second + 17, "the best of times"));
        assert_eq!(found[1].2, "the worst of times");
        assert_eq!(found[2].2, "\u{2019}quoted\u{2019}");
        assert_eq!(found[2].0, quoted);
        // The bookmark goes to the start of the paragraph it falls in.
        assert_eq!(found[3].0, chapter.find("And then").unwrap() as u32);
        assert_eq!(found[3].0, found[3].1);
        assert_eq!(placed.annotations[0].uid.len(), 32);
        assert_ne!(placed.annotations[0].uid, placed.annotations[1].uid);
    }

    #[test]
    fn long_highlights_end_where_their_last_words_are() {
        let long = "word ".repeat(40);
        let text = format!("Start. {long}and the very end of it. After.");
        let mut book = book(&text);
        let wanted = format!("{long}and the VERY end of it.");
        let placed = place(&mut book, "t", &ForeignBook { marks: vec![mark(&wanted, Hint::default())], ..Default::default() });
        assert_eq!(placed.annotations[0].quote, format!("{long}and the very end of it."));
    }

    #[test]
    fn importing_twice_adds_once_and_keeps_later_places() {
        let mut store = Store::open(":memory:").unwrap();
        let folder = store.add_folder("tree", "Books").unwrap();
        let file = FoundFile { uri: "tree/a".into(), name: "Tale.txt".into(), size: 10, modified: 1 };
        store.add_files(folder, 1, &[file]).unwrap();
        let identity = Identity { fingerprint: "f".into(), title: "A Tale".into(), author: "Charles Dickens".into(), ..Default::default() };
        let id = store.index("tree/a", &identity, 2).unwrap().unwrap();
        let named = |file_name: &str, title: &str, authors: &str| ForeignBook {
            file_name: file_name.into(),
            title: title.into(),
            authors: authors.into(),
            ..Default::default()
        };
        assert_eq!(store.find_foreign(&named("tale.TXT", "", "")).unwrap(), Some(id));
        assert_eq!(store.find_foreign(&named("other.epub", "a tale", "Dickens, Charles")).unwrap(), Some(id));
        assert_eq!(store.find_foreign(&named("", "A Tale", "Someone Else")).unwrap(), None);

        let mut book = book("Some text here to mark.");
        let foreign = ForeignBook {
            place: Some(Hint { ratio: Some(0.5), ..Default::default() }),
            marks: vec![mark("text here", Hint::default())],
            ..Default::default()
        };
        let placed = place(&mut book, "t", &foreign);
        assert_eq!(store.import(id, &placed, 100, Some(true)).unwrap(), Imported { annotations: 1, moved: true });
        assert_eq!(store.import(id, &placed, 50, None).unwrap(), Imported { annotations: 0, moved: false });
        let shelf = &store.books().unwrap()[0];
        assert!(shelf.finished);
        assert_eq!(shelf.progress, 0.5);
        assert_eq!(store.annotations(id).unwrap()[0].quote, "text here");
    }

    #[test]
    fn times_and_colors() {
        assert_eq!(local_time("2024-01-31 12:30:05", 3_600_000), Some(1_706_700_605_000));
        assert_eq!(local_time("2024-13-01", 0), None);
        assert_eq!(millis(1_700_000_000.0), 1_700_000_000_000);
        assert_eq!(millis(1_700_000_000_123.0), 1_700_000_000_123);
        let colors: Vec<u32> = [(255, 235, 59), (244, 67, 54), (76, 175, 80), (33, 150, 243), (128, 128, 128)]
            .iter()
            .map(|&(r, g, b)| highlighter(r, g, b))
            .collect();
        assert_eq!(colors, [0, 1, 2, 3, 0]);
    }
}
