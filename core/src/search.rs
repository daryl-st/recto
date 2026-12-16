//! Finding words in a book, and knowing which books contain them.
//!
//! The index only says which chapters hold all the words. The exact places
//! always come from the text itself, so the index stays small, can be thrown
//! away at any time, and a book that is not indexed yet can be searched too.

use crate::{Book, Result};
use memchr::memmem;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashSet;
use unicode_normalization::{UnicodeNormalization, char::canonical_combining_class};

/// Bump whenever folding or splitting into words changes.
const INDEX_VERSION: u32 = 1;
/// Row ids hold the book above this many bits of chapter.
const CHAPTER_BITS: u32 = 20;
/// Folded bytes between places that remember where they came from.
const STRIDE: usize = 256;

/// A place where the words were found, in UTF-16 units of the chapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub chapter: u32,
    pub start: u32,
    pub end: u32,
    /// Text around it, from the same paragraph.
    pub before: String,
    pub found: String,
    pub after: String,
}

/// Where a name was met: the first time, the latest few after that, and how
/// often in all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mentions {
    pub first: Option<Hit>,
    /// The latest, oldest first, apart from the first one.
    pub recent: Vec<Hit>,
    pub count: usize,
    /// Places written without a capital, when only capitals count.
    pub uncased: usize,
    /// How many of the latest to keep.
    kept: usize,
}

impl Mentions {
    pub fn new(kept: usize) -> Self {
        Self { first: None, recent: Vec::new(), count: 0, uncased: 0, kept }
    }
}

/// What someone typed, ready to compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    folded: String,
}

impl Query {
    /// None if there is too little to look for.
    pub fn new(typed: &str) -> Option<Self> {
        let mut folded = String::new();
        for c in typed.trim().chars() {
            fold(if c == '\n' { ' ' } else { c }, &mut folded);
        }
        let folded = folded.trim().to_owned();
        let letters = folded.chars().filter(|c| c.is_alphanumeric()).count();
        (letters >= 2 || folded.chars().any(is_unspaced)).then_some(Self { folded })
    }

    /// Every word must be in the chapter; the last one may be unfinished.
    fn expression(&self) -> String {
        let words = words(&self.folded);
        let last = words.len().saturating_sub(1);
        let quote = |(i, w): (usize, &String)| if i == last { format!("\"{w}\"*") } else { format!("\"{w}\"") };
        words.iter().enumerate().map(quote).collect::<Vec<_>>().join(" ")
    }
}

/// A chapter's text together with a simplified copy: lowercase, without
/// accents, and with plain quotes, dashes and spaces.
pub struct SearchText {
    text: String,
    folded: String,
    /// Offsets of the same place in `folded`, in `text` and in UTF-16 units.
    marks: Vec<(usize, usize, u32)>,
}

impl SearchText {
    pub fn new(text: String) -> Self {
        let mut folded = String::with_capacity(text.len());
        let mut marks = vec![(0, 0, 0)];
        let mut units = 0;
        for (at, c) in text.char_indices() {
            if folded.len() >= marks[marks.len() - 1].0 + STRIDE {
                marks.push((folded.len(), at, units));
            }
            fold(c, &mut folded);
            units += c.len_utf16() as u32;
        }
        Self { text, folded, marks }
    }

    /// Adds up to `limit` hits to `hits` and returns how many there are.
    pub fn find(&self, query: &Query, chapter: u32, limit: usize, hits: &mut Vec<Hit>) -> usize {
        let mut count = 0;
        for at in self.places(query, false) {
            count += 1;
            if count <= limit {
                hits.push(self.hit(chapter, at, at + query.folded.len()));
            }
        }
        count
    }

    /// Adds where a name was met in this chapter to `mentions`: as a whole
    /// word, and only before UTF-16 offset `before` if there is one. With
    /// `cased`, only places written with a capital count, as names are; the
    /// others are only counted, as a sign that it is an ordinary word.
    pub fn mentions(&self, query: &Query, chapter: u32, before: Option<u32>, cased: bool, mentions: &mut Mentions) {
        for at in self.places(query, true) {
            let hit = self.hit(chapter, at, at + query.folded.len());
            if before.is_some_and(|before| hit.start >= before) {
                break;
            }
            if cased && !hit.found.chars().next().is_some_and(char::is_uppercase) {
                mentions.uncased += 1;
                continue;
            }
            mentions.count += 1;
            if mentions.first.is_none() {
                mentions.first = Some(hit);
            } else {
                if mentions.recent.len() == mentions.kept {
                    mentions.recent.remove(0);
                }
                mentions.recent.push(hit);
            }
        }
    }

    /// Where `query` starts in the folded text: at the start of a word, and
    /// with `whole`, ending where a word does too.
    fn places<'a>(&'a self, query: &'a Query, whole: bool) -> impl Iterator<Item = usize> + 'a {
        let first = query.folded.chars().next().expect("never empty");
        let last = query.folded.chars().next_back().expect("never empty");
        let joins = |c: char| c.is_alphanumeric() && !is_unspaced(c);
        memmem::find_iter(self.folded.as_bytes(), query.folded.as_bytes()).filter(move |&at| {
            let rest = &self.folded[at + query.folded.len()..];
            // Only at the start of a word, so "art" does not find "heart".
            let inside = joins(first) && self.folded[..at].chars().next_back().is_some_and(joins);
            // A sound mark after the match makes its last letter another one.
            let cut = rest.starts_with(['\u{3099}', '\u{309a}']);
            // "Pip" is not in "Pipe".
            let longer = whole && joins(last) && rest.chars().next().is_some_and(|c| joins(c) || canonical_combining_class(c) != 0);
            !inside && !cut && !longer
        })
    }

    fn hit(&self, chapter: u32, from: usize, to: usize) -> Hit {
        let (start, start_units, _) = self.origin(from, to);
        let (_, _, (end, end_units)) = self.origin(from, to);
        let paragraph = self.text[..start].rfind('\n').map_or(0, |i| i + 1);
        let paragraph_end = self.text[end..].find('\n').map_or(self.text.len(), |i| end + i);
        Hit {
            chapter,
            start: start_units,
            end: end_units,
            before: clean(shorten_start(&self.text[paragraph..start], 36)),
            found: clean(&self.text[start..end]),
            after: clean(shorten_end(&self.text[end..paragraph_end], 90)),
        }
    }

    /// Where a range of the folded text came from: the start as bytes and
    /// UTF-16 units, and the same for the end.
    fn origin(&self, from: usize, to: usize) -> (usize, u32, (usize, u32)) {
        let mark = self.marks[self.marks.partition_point(|m| m.0 <= from) - 1];
        let mut folded = self.folded[..mark.0].chars().next_back().map(String::from).unwrap_or_default();
        // Folding depends on the character before, so start with that one.
        let skip = folded.len();
        let (mut start, mut start_units) = (mark.1, mark.2);
        let mut units = mark.2;
        for (i, c) in self.text[mark.1..].char_indices() {
            let at = mark.0 + folded.len() - skip;
            let place = (mark.1 + i, units);
            if at <= from {
                (start, start_units) = place;
            }
            let before = folded.len();
            fold(c, &mut folded);
            // Marks that vanished in folding belong to the letter before.
            if at >= to && folded.len() > before {
                return (start, start_units, place);
            }
            units += c.len_utf16() as u32;
        }
        (start, start_units, (self.text.len(), units))
    }
}

fn clean(text: &str) -> String {
    text.replace(['\u{fffc}', '\u{ad}'], "")
}

fn shorten_start(text: &str, limit: usize) -> &str {
    let Some((cut, _)) = text.char_indices().rev().nth(limit) else { return text };
    let rest = &text[cut..];
    rest.find(' ').map_or(rest, |i| &rest[i + 1..])
}

fn shorten_end(text: &str, limit: usize) -> &str {
    let Some((cut, _)) = text.char_indices().nth(limit) else { return text };
    let rest = &text[..cut];
    rest.rfind(' ').map_or(rest, |i| &rest[..i])
}

/// Appends what a character looks like to someone searching.
fn fold(c: char, out: &mut String) {
    match c {
        '\n' => out.push(c),
        _ if c.is_whitespace() => {
            if !out.ends_with([' ', '\n']) {
                out.push(' ');
            }
        }
        _ if c.is_ascii() => out.push(c.to_ascii_lowercase()),
        '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' => {}
        '‘' | '’' | '‛' | 'ʼ' => out.push('\''),
        '“' | '”' | '„' | '‟' => out.push('"'),
        '\u{2010}'..='\u{2015}' | '−' => out.push('-'),
        'ß' | 'ẞ' => out.push_str("ss"),
        'ı' => out.push('i'),
        _ => {
            for lower in c.to_lowercase() {
                // Accents go, but the Japanese sound marks change the letter.
                let kept = std::iter::once(lower).nfkd().filter(|&d| {
                    canonical_combining_class(d) == 0 || matches!(d, '\u{3099}' | '\u{309a}')
                });
                out.extend(kept.flat_map(char::to_lowercase).map(|d| if d == 'ς' { 'σ' } else { d }));
            }
        }
    }
}

/// Scripts written without spaces between words.
fn is_unspaced(c: char) -> bool {
    matches!(u32::from(c), 0x0e00..=0x0eff | 0x1000..=0x109f | 0x1780..=0x17ff | 0x2e80..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x3ffff)
}

/// Splits folded text into words. Text without spaces becomes overlapping
/// pairs of characters.
fn words(folded: &str) -> Vec<String> {
    let mut words = Vec::new();
    for run in folded.split(|c: char| !c.is_alphanumeric() && canonical_combining_class(c) == 0) {
        let mut rest = run;
        while let Some(first) = rest.chars().next() {
            let unspaced = is_unspaced(first);
            let end = rest.find(|c| is_unspaced(c) != unspaced).unwrap_or(rest.len());
            let part = &rest[..end];
            rest = &rest[end..];
            let chars: Vec<char> = if unspaced { part.chars().collect() } else { Vec::new() };
            if chars.len() > 1 {
                words.extend(chars.windows(2).map(|pair| pair.iter().collect()));
            } else {
                words.push(part.to_owned());
            }
        }
    }
    words
}

/// Which books and chapters contain which words. Books are known by their
/// fingerprint, so this does not depend on the library database.
pub struct Index {
    db: Connection,
}

impl Index {
    /// Opens the index, or starts over if it is damaged or outdated.
    pub fn open(path: &str) -> Result<Self> {
        Self::prepare(Connection::open(path)?).or_else(|_| {
            for suffix in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{path}{suffix}"));
            }
            Self::prepare(Connection::open(path)?)
        })
    }

    fn prepare(db: Connection) -> Result<Self> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        let version: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version != INDEX_VERSION {
            db.execute_batch(
                "BEGIN;
                 DROP TABLE IF EXISTS words;
                 DROP TABLE IF EXISTS books;
                 CREATE TABLE books (id INTEGER PRIMARY KEY, fingerprint TEXT NOT NULL UNIQUE, chapters INTEGER NOT NULL);
                 CREATE VIRTUAL TABLE words USING fts5 (text, content = '', contentless_delete = 1, detail = none,
                     tokenize = \"unicode61 remove_diacritics 0 categories 'L* N* M* Co'\");
                 COMMIT;",
            )?;
            db.pragma_update(None, "user_version", INDEX_VERSION)?;
        }
        Ok(Self { db })
    }

    /// Those of `fingerprints` that are not indexed yet, in the same order.
    pub fn missing(&self, fingerprints: Vec<String>) -> Result<Vec<String>> {
        let known = self.known()?;
        Ok(fingerprints.into_iter().filter(|f| !known.contains(f)).collect())
    }

    /// Forgets every book that is not in `fingerprints`.
    pub fn keep(&mut self, fingerprints: &[String]) -> Result<()> {
        let keep: HashSet<&String> = fingerprints.iter().collect();
        let gone: Vec<String> = self.known()?.into_iter().filter(|f| !keep.contains(f)).collect();
        for fingerprint in gone {
            let tx = self.db.transaction()?;
            let book: Option<(i64, i64)> = tx
                .query_row("DELETE FROM books WHERE fingerprint = ?1 RETURNING id, chapters", [fingerprint], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()?;
            if let Some((id, chapters)) = book {
                let mut remove = tx.prepare("DELETE FROM words WHERE rowid = ?1")?;
                for chapter in 0..chapters {
                    remove.execute([(id << CHAPTER_BITS) | chapter])?;
                }
            }
            tx.commit()?;
        }
        Ok(())
    }

    fn known(&self) -> Result<HashSet<String>> {
        let mut query = self.db.prepare("SELECT fingerprint FROM books")?;
        let known = query.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(known)
    }

    /// Adds the words of each chapter. Does nothing if the book is known.
    pub fn add(&mut self, fingerprint: &str, chapters: &[String]) -> Result<()> {
        let tx = self.db.transaction()?;
        let count = chapters.len().min(1 << CHAPTER_BITS);
        let added = tx.execute(
            "INSERT OR IGNORE INTO books (fingerprint, chapters) VALUES (?1, ?2)",
            params![fingerprint, count as i64],
        )?;
        if added > 0 {
            let id = tx.last_insert_rowid();
            let mut insert = tx.prepare("INSERT INTO words (rowid, text) VALUES (?1, ?2)")?;
            for (chapter, words) in chapters.iter().take(count).enumerate() {
                insert.execute(params![(id << CHAPTER_BITS) | chapter as i64, words])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Chapters of one book that contain every word, or none if the book is
    /// not indexed.
    pub fn chapters(&self, fingerprint: &str, query: &Query) -> Result<Option<Vec<u32>>> {
        let book: Option<(i64, i64)> = self
            .db
            .query_row("SELECT id, chapters FROM books WHERE fingerprint = ?1", [fingerprint], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((id, count)) = book else { return Ok(None) };
        let expression = query.expression();
        if expression.is_empty() {
            return Ok(Some(Vec::new()));
        }
        let first = id << CHAPTER_BITS;
        let mut find = self
            .db
            .prepare_cached("SELECT rowid FROM words WHERE words MATCH ?1 AND rowid >= ?2 AND rowid < ?3 ORDER BY rowid")?;
        let chapters = find
            .query_map(params![expression, first, first + count], |r| Ok((r.get::<_, i64>(0)? - first) as u32))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(chapters))
    }

    /// Books with chapters that contain every word of the query. Whether the
    /// words stand together is for `SearchText` to find out.
    pub fn search(&self, query: &Query) -> Result<Vec<(String, Vec<u32>)>> {
        let expression = query.expression();
        if expression.is_empty() {
            return Ok(Vec::new());
        }
        let mut find = self.db.prepare_cached("SELECT rowid FROM words WHERE words MATCH ?1 ORDER BY rowid")?;
        let mut name = self.db.prepare_cached("SELECT fingerprint FROM books WHERE id = ?1")?;
        let mut found: Vec<(i64, Vec<u32>)> = Vec::new();
        for row in find.query_map([expression], |r| r.get::<_, i64>(0))? {
            let row = row?;
            let (book, chapter) = (row >> CHAPTER_BITS, (row & ((1 << CHAPTER_BITS) - 1)) as u32);
            match found.last_mut() {
                Some(last) if last.0 == book => last.1.push(chapter),
                _ => found.push((book, vec![chapter])),
            }
        }
        let mut books = Vec::with_capacity(found.len());
        for (book, chapters) in found {
            if let Some(fingerprint) = name.query_row([book], |r| r.get(0)).optional()? {
                books.push((fingerprint, chapters));
            }
        }
        Ok(books)
    }
}

/// The words of every chapter, ready for `Index::add`. Chapters that cannot
/// be read are empty.
pub fn index_words(book: &mut Book) -> Vec<String> {
    (0..book.chapter_count())
        .map(|i| {
            let mut folded = String::new();
            for c in book.chapter(i).map(|c| c.text()).unwrap_or_default().chars() {
                fold(c, &mut folded);
            }
            // Each word once: how often it occurs is not used.
            let mut seen = HashSet::new();
            let mut unique = words(&folded);
            unique.retain(|w| seen.insert(w.clone()));
            unique.join(" ")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(text: &str, query: &str) -> Vec<(String, u32)> {
        let text = SearchText::new(text.to_owned());
        let mut hits = Vec::new();
        text.find(&Query::new(query).unwrap(), 0, 100, &mut hits);
        // The offsets must point at exactly what was found.
        let units: Vec<u16> = text.text.encode_utf16().collect();
        for hit in &hits {
            let at = String::from_utf16(&units[hit.start as usize..hit.end as usize]).unwrap();
            assert_eq!(clean(&at), hit.found);
        }
        hits.into_iter().map(|h| (h.found, h.start)).collect()
    }

    #[test]
    fn finds_what_people_mean() {
        let one = |text, query| find(text, query).into_iter().map(|h| h.0).collect::<Vec<_>>();
        assert_eq!(one("Art, heart and ARTISTS", "art"), ["Art", "ART"]);
        assert_eq!(one("Le Café déjà vu", "cafe deja"), ["Café déjà"]);
        assert_eq!(one("cafe\u{301}s", "café"), ["cafe\u{301}"]);
        assert_eq!(one("“Don’t,” she said", "don't"), ["Don’t"]);
        assert_eq!(one("well\u{2014}known  and\u{a0}far", "known and far"), ["known  and\u{a0}far"]);
        assert_eq!(one("extra\u{ad}ordinary", "extraordinary"), ["extraordinary"]);
        assert_eq!(one("Große Straße", "strasse"), ["Straße"]);
        assert_eq!(one("the oﬃce", "office"), ["oﬃce"]);
        assert_eq!(one("賈寶玉初試雲雨情", "寶玉"), ["寶玉"]);
        assert_eq!(one("がか", "か"), ["か"]);
        assert_eq!(one("ΛΟΓΟΣ λόγος", "λογος"), ["ΛΟΓΟΣ", "λόγος"]);
        // Words in different paragraphs are not a phrase.
        assert!(one("to\nbe", "to be").is_empty());
        assert!(Query::new(" a ").is_none() && Query::new("...").is_none() && Query::new("玉").is_some());
    }

    #[test]
    fn names_are_met_only_before_a_place() {
        let text = SearchText::new("Pip met Joe. The pipe was Pip's. Pipkin came.\npip, said Pip to Joe. Pip left.".to_owned());
        let query = Query::new("Pip").unwrap();
        let mut met = Mentions::new(2);
        text.mentions(&query, 3, None, true, &mut met);
        let starts = |m: &Mentions| m.recent.iter().map(|h| h.start).collect::<Vec<_>>();
        assert_eq!((met.count, met.uncased), (4, 1));
        assert_eq!(met.first.as_ref().map(|h| (h.chapter, h.start, h.found.as_str())), Some((3, 0, "Pip")));
        assert_eq!(starts(&met), [56, 68]);
        // Nothing from the tapped place on.
        let mut before = Mentions::new(5);
        text.mentions(&query, 3, Some(56), true, &mut before);
        assert_eq!((before.count, before.uncased, starts(&before)), (2, 1, vec![26]));
        // Ordinary words count without capitals too.
        let mut any = Mentions::new(5);
        text.mentions(&query, 3, None, false, &mut any);
        assert_eq!((any.count, any.uncased), (5, 0));
    }

    #[test]
    fn offsets_are_right_far_into_a_text() {
        let mut text = String::new();
        let mut expected = Vec::new();
        for i in 0..2_000 {
            if i % 97 == 0 {
                expected.push(text.encode_utf16().count() as u32);
                text.push_str("Nëedle ");
            }
            text.push_str(["ﬁne \u{ad}", "📚 été ", "plain  words ", "x\u{301}\n"][i % 4]);
        }
        let found = find(&text, "needle");
        assert_eq!(found.iter().map(|f| f.1).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn snippets_stay_in_the_paragraph() {
        let text = SearchText::new(format!("Before it.\n{} the needle {}\nAfter it.", "left ".repeat(30), "right ".repeat(40)));
        let mut hits = Vec::new();
        assert_eq!(text.find(&Query::new("needle").unwrap(), 4, 1, &mut hits), 1);
        assert_eq!(hits[0].chapter, 4);
        assert!(hits[0].before.starts_with("left") && hits[0].before.ends_with("the ") && hits[0].before.len() < 45);
        assert!(hits[0].after.ends_with("right") && hits[0].after.len() < 100);
    }

    #[test]
    fn the_index_finds_books_and_forgets_them() {
        let mut index = Index::prepare(Connection::open_in_memory().unwrap()).unwrap();
        let book = |text: &str| index_words(&mut Book::open(std::io::Cursor::new(text.as_bytes().to_vec()), "a.txt").unwrap());
        index.add("f1", &book("The Café was closed. It's हिन्दी.")).unwrap();
        index.add("f2", &book("A closed door; 賈寶玉初試雲雨情")).unwrap();
        index.add("f2", &book("ignored")).unwrap();
        let search = |index: &Index, q: &str| {
            index.search(&Query::new(q).unwrap()).unwrap().into_iter().map(|b| b.0).collect::<Vec<_>>()
        };
        assert_eq!(search(&index, "clos"), ["f1", "f2"]);
        assert_eq!(search(&index, "cafe clo"), ["f1"]);
        assert_eq!(search(&index, "clos cafe"), Vec::<String>::new());
        assert_eq!(search(&index, "寶玉"), ["f2"]);
        assert_eq!(search(&index, "玉初試"), ["f2"]);
        assert_eq!(search(&index, "寶"), ["f2"]);
        assert_eq!(search(&index, "हिन्दी"), ["f1"]);
        assert_eq!(search(&index, "it's"), ["f1"]);
        assert_eq!(search(&index, "\"or\" NOT* near("), Vec::<String>::new());
        let chapters = |f: &str, q: &str| index.chapters(f, &Query::new(q).unwrap()).unwrap();
        assert_eq!(chapters("f2", "clos"), Some(vec![0]));
        assert_eq!(chapters("f2", "cafe"), Some(vec![]));
        assert_eq!(chapters("f3", "cafe"), None);
        assert_eq!(index.missing(vec!["f3".into(), "f1".into()]).unwrap(), ["f3"]);
        index.keep(&["f2".into()]).unwrap();
        assert_eq!(search(&index, "clos"), ["f2"]);
        index.add("f1", &book("Back again")).unwrap();
        assert_eq!(search(&index, "again"), ["f1"]);
    }

    #[test]
    fn a_damaged_index_is_replaced() {
        let path = std::env::temp_dir().join(format!("recto-index-{}.db", std::process::id()));
        std::fs::write(&path, "not a database, but long enough to look at ".repeat(50)).unwrap();
        let mut index = Index::open(path.to_str().unwrap()).unwrap();
        index.add("f", &["word".into()]).unwrap();
        drop(index);
        let index = Index::open(path.to_str().unwrap()).unwrap();
        assert_eq!(index.search(&Query::new("word").unwrap()).unwrap().len(), 1);
        let _ = std::fs::remove_file(path);
    }
}
