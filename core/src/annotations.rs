//! Bookmarks, highlights and notes, and how they leave the app again.

use crate::store::{NEW_UID, NOW};
use crate::{Book, NORMALIZER_VERSION, Result, Store};
use rusqlite::{Row, params};
use std::collections::BTreeMap;
use std::fmt::Write;

/// A marked place. Without any text between `start` and `end` it is a
/// bookmark. Offsets are UTF-16 units into the chapter's normalized text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Annotation {
    /// 0 until it is saved.
    pub id: i64,
    pub book: i64,
    pub chapter: u32,
    pub start: u32,
    pub end: u32,
    /// The highlighted text, or the text after a bookmark.
    pub quote: String,
    pub normalizer: u32,
    /// Which highlighter; what it looks like is up to the app.
    pub color: u32,
    pub note: String,
    /// Title of the section, so it can be shown without opening the book.
    pub section: String,
    /// Place in the whole book, from 0 to 1.
    pub progress: f32,
    /// Milliseconds since 1970.
    pub created_at: i64,
    /// The same everywhere the annotation is synced to. Empty until it is
    /// saved, and then given by the store.
    pub uid: String,
    /// When it last changed, in milliseconds since 1970. Set by the store.
    pub changed_at: i64,
}

impl Annotation {
    pub fn is_bookmark(&self) -> bool {
        self.start == self.end
    }
}

/// Everything marked in one book, in reading order.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkedBook {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub annotations: Vec<Annotation>,
}

const COLUMNS: &str = "a.id, a.book_id, a.chapter, a.start, a.end, a.quote, a.normalizer, a.color, a.note, a.section,
    a.progress, a.created_at, a.uid, a.changed_at";

fn read(r: &Row) -> rusqlite::Result<Annotation> {
    Ok(Annotation {
        id: r.get(0)?,
        book: r.get(1)?,
        chapter: r.get(2)?,
        start: r.get(3)?,
        end: r.get(4)?,
        quote: r.get(5)?,
        normalizer: r.get(6)?,
        color: r.get(7)?,
        note: r.get(8)?,
        section: r.get(9)?,
        progress: r.get(10)?,
        created_at: r.get(11)?,
        uid: r.get::<_, Option<String>>(12)?.unwrap_or_default(),
        changed_at: r.get(13)?,
    })
}

impl Store {
    /// In reading order.
    pub fn annotations(&self, book: i64) -> Result<Vec<Annotation>> {
        let mut query = self.db.prepare(&format!(
            "SELECT {COLUMNS} FROM annotations a WHERE a.book_id = ?1 ORDER BY a.chapter, a.start, a.id"
        ))?;
        let found = query.query_map([book], read)?.collect::<rusqlite::Result<_>>()?;
        Ok(found)
    }

    /// Every book with annotations, the latest marked first, also those whose
    /// file is gone.
    pub fn marked_books(&self) -> Result<Vec<MarkedBook>> {
        let mut query = self.db.prepare(
            "SELECT b.id, b.title, b.author FROM books b JOIN annotations a ON a.book_id = b.id
             GROUP BY b.id ORDER BY max(a.created_at) DESC, b.id DESC",
        )?;
        let mut books: Vec<MarkedBook> = query
            .query_map([], |r| {
                Ok(MarkedBook { id: r.get(0)?, title: r.get(1)?, author: r.get(2)?, annotations: Vec::new() })
            })?
            .collect::<rusqlite::Result<_>>()?;
        for book in &mut books {
            book.annotations = self.annotations(book.id)?;
        }
        Ok(books)
    }

    /// Adds it, or replaces the one with the same id. Returns its id.
    pub fn save_annotation(&self, a: &Annotation) -> Result<i64> {
        let id = (a.id != 0).then_some(a.id);
        Ok(self
            .db
            .prepare_cached(&format!(
                "INSERT INTO annotations
                 (id, book_id, chapter, start, end, quote, normalizer, color, note, section, progress, created_at, uid, changed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, coalesce(nullif(?13, ''), {NEW_UID}), {NOW})
                 ON CONFLICT (id) DO UPDATE SET chapter = ?3, start = ?4, end = ?5, quote = ?6, normalizer = ?7,
                 color = ?8, note = ?9, section = ?10, progress = ?11,
                 changed_at = iif(color = ?8 AND note = ?9 AND quote = ?6, changed_at, {NOW}) RETURNING id"
            ))?
            .query_row(
                params![
                    id, a.book, a.chapter, a.start, a.end, a.quote, a.normalizer, a.color, a.note, a.section, a.progress,
                    a.created_at, a.uid
                ],
                |r| r.get(0),
            )?)
    }

    /// Removes it, and remembers that it was, so that syncing removes it
    /// everywhere else too.
    pub fn remove_annotation(&self, id: i64) -> Result<()> {
        self.db.execute(
            &format!(
                "INSERT OR REPLACE INTO removed (uid, fingerprint, removed_at)
                 SELECT a.uid, b.fingerprint, {NOW} FROM annotations a JOIN books b ON b.id = a.book_id
                 WHERE a.id = ?1 AND a.uid IS NOT NULL AND b.fingerprint IS NOT NULL"
            ),
            [id],
        )?;
        self.db.execute("DELETE FROM annotations WHERE id = ?1", [id])?;
        Ok(())
    }
}

/// Checks where annotations are in the text, and returns those that had to
/// move because the file or the normalizer changed.
pub fn relocate_annotations(book: &mut Book, annotations: Vec<Annotation>) -> Vec<Annotation> {
    let mut chapters: BTreeMap<u32, Vec<Annotation>> = BTreeMap::new();
    for annotation in annotations {
        chapters.entry(annotation.chapter).or_default().push(annotation);
    }
    let mut moved = Vec::new();
    for (index, annotations) in chapters {
        let Ok(chapter) = book.chapter(index as usize) else { continue };
        let text: Vec<u16> = chapter.text().encode_utf16().collect();
        for mut annotation in annotations {
            let quote: Vec<u16> = annotation.quote.encode_utf16().collect();
            let in_place = text.get(annotation.start as usize..).is_some_and(|rest| rest.starts_with(&quote));
            if in_place && annotation.normalizer == NORMALIZER_VERSION {
                continue;
            }
            if !in_place {
                let length = annotation.end - annotation.start;
                annotation.start = chapter.relocate(annotation.start, &annotation.quote);
                annotation.end = (annotation.start + length).min(chapter.length);
                if length > 0 && annotation.start == annotation.end {
                    // Nothing of it is left; it stays listed as it was.
                    continue;
                }
            }
            annotation.normalizer = NORMALIZER_VERSION;
            moved.push(annotation);
        }
    }
    moved
}

/// Annotations as a Markdown document. Each one ends with its exact place:
/// chapter number, and offsets into the chapter's text.
pub fn markdown(books: &[MarkedBook]) -> String {
    let mut out = String::new();
    for book in books {
        if !out.is_empty() {
            out.push_str("---\n\n");
        }
        let _ = writeln!(out, "# {}\n", escape(&book.title));
        if !book.author.is_empty() {
            let _ = writeln!(out, "{}\n", escape(&book.author));
        }
        let mut section = "";
        for a in &book.annotations {
            if a.section != section {
                section = &a.section;
                if !section.is_empty() {
                    let _ = writeln!(out, "## {}\n", escape(section));
                }
            }
            let percent = (a.progress * 100.0) as u32;
            if a.is_bookmark() {
                let start = a.quote.lines().next().unwrap_or_default().trim();
                let _ = writeln!(out, "Bookmark: {}…\n", escape(start));
                let _ = writeln!(out, "*{percent}%, {}:{}*\n", a.chapter + 1, a.start);
            } else {
                for line in a.quote.lines() {
                    let line = line.trim();
                    let _ = if line.is_empty() { writeln!(out, ">") } else { writeln!(out, "> {}\n>", escape(line)) };
                }
                // The last paragraph needs no empty line after it.
                if out.ends_with("\n>\n") {
                    out.truncate(out.len() - 2);
                }
                out.push('\n');
                if !a.note.trim().is_empty() {
                    // Notes are the reader's own words, perhaps already Markdown.
                    let _ = writeln!(out, "{}\n", a.note.trim());
                }
                let _ = writeln!(out, "*{percent}%, {}:{}–{}*\n", a.chapter + 1, a.start, a.end);
            }
        }
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

/// Keeps text from being read as formatting.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let numbered = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let list_mark = (numbered.len() < text.len() && numbered.starts_with(['.', ')'])).then(|| text.len() - numbered.len());
    for (i, c) in text.char_indices() {
        let first = i == 0 && matches!(c, '#' | '-' | '+' | '=' | '~' | '|');
        if first || Some(i) == list_mark || matches!(c, '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '>') {
            out.push('\\');
        }
        // Pictures inside a highlight leave a placeholder.
        if c != '\u{fffc}' {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Identity;
    use std::io::Cursor;

    fn mark(book: i64, start: u32, end: u32, quote: &str) -> Annotation {
        Annotation { book, start, end, quote: quote.into(), normalizer: NORMALIZER_VERSION, color: 1, ..Default::default() }
    }

    #[test]
    fn annotations_are_saved_changed_and_removed() {
        let mut store = Store::open(":memory:").unwrap();
        let file = |f: &str| Identity { fingerprint: f.into(), title: f.into(), ..Default::default() };
        let (book, _) = store.record_open(&file("f1"), "a", 1).unwrap();
        let (other, _) = store.record_open(&file("f2"), "b", 1).unwrap();
        let late = store.save_annotation(&mark(book, 50, 60, "later")).unwrap();
        let early = store.save_annotation(&mark(book, 5, 5, "early")).unwrap();
        store.save_annotation(&Annotation { created_at: 9, ..mark(other, 1, 2, "x") }).unwrap();
        let mut changed = store.annotations(book).unwrap();
        assert_eq!(changed.iter().map(|a| a.id).collect::<Vec<_>>(), [early, late]);
        changed[1].note = "A thought".into();
        assert_eq!(store.save_annotation(&changed[1]).unwrap(), late);
        let saved = store.annotations(book).unwrap();
        assert!(saved[1].changed_at >= changed[1].changed_at);
        changed[1].changed_at = saved[1].changed_at;
        assert_eq!(saved, changed);
        // Losing the file does not lose the notes.
        store.forget(book).unwrap();
        store.drop_lost().unwrap();
        let marked = store.marked_books().unwrap();
        assert_eq!(marked.iter().map(|b| (b.id, b.annotations.len())).collect::<Vec<_>>(), [(other, 1), (book, 2)]);
        store.remove_annotation(late).unwrap();
        assert_eq!(store.annotations(book).unwrap().len(), 1);
    }

    #[test]
    fn annotations_follow_changed_text() {
        let open = |text: &str| Book::open(Cursor::new(text.as_bytes().to_vec()), "a.txt").unwrap();
        let text = "A new foreword.\n\nIt was the best of times, it was the worst of times.";
        let mut book = open(text);
        let place = book.chapter(0).unwrap().text().find("the best").unwrap() as u32;
        let right = mark(1, place, place + 17, "the best of times");
        let wrong = mark(1, 7, 24, "the best of times");
        let lost = mark(1, 900, 910, "not there!");
        let moved = relocate_annotations(&mut book, vec![right.clone(), wrong, lost]);
        assert_eq!(moved, std::slice::from_ref(&right));
        let old = Annotation { normalizer: 1, ..right.clone() };
        assert_eq!(relocate_annotations(&mut book, vec![old]), [right]);
    }

    #[test]
    fn markdown_is_readable_and_exact() {
        let book = MarkedBook {
            id: 1,
            title: "Notes *on* C#".into(),
            author: "A. Writer".into(),
            annotations: vec![
                Annotation { section: "One".into(), progress: 0.129, ..mark(1, 7, 7, "It began\nthere") },
                Annotation { section: "One".into(), note: "**Mine**".into(), ..mark(1, 10, 30, "First _line_.\n1. Second") },
            ],
        };
        let expected = "# Notes \\*on\\* C#\n\nA. Writer\n\n## One\n\nBookmark: It began…\n\n*12%, 1:7*\n\n\
                        > First \\_line\\_.\n>\n> 1\\. Second\n\n**Mine**\n\n*0%, 1:10–30*\n";
        assert_eq!(markdown(std::slice::from_ref(&book)), expected);
        assert!(markdown(&[book.clone(), book]).contains("*\n\n---\n\n# Notes"));
    }
}
