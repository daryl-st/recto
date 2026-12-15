//! A Moon+ Reader backup (`.mrpro`, or `.mrstd` from the free version) is a
//! zip of numbered `N.tag` files, named by line N of `_names.list`. The
//! highlights are in the SQLite database `mrbooks.db`, and reading places in
//! `.po` files or in `positions10.xml`.

use super::{ForeignBook, ForeignMark, Hint, highlighter, millis};
use crate::{Error, Result};
use rusqlite::{Connection, OpenFlags};
use std::collections::BTreeMap;
use std::io::{Read, Seek, Write};
use std::path::Path;

const MAX_DATABASE: u64 = 512 << 20;
const MAX_TEXT: u64 = 16 << 20;
const MAX_ENTRIES: usize = 200_000;

/// `scratch` is a file it may write the database to while reading it.
pub fn read_moon(source: impl Read + Seek, scratch: &Path) -> Result<Vec<ForeignBook>> {
    let not_moon = || Error::Malformed("not a Moon+ Reader backup".into());
    let mut zip = zip::ZipArchive::new(source).map_err(|_| not_moon())?;
    if zip.len() > MAX_ENTRIES {
        return Err(not_moon());
    }
    let names = match zip.by_name("_names.list") {
        Ok(mut entry) => read_text(&mut entry)?,
        Err(_) => String::new(),
    };
    // What each logical file is stored as.
    let mut stored: Vec<(String, String)> = Vec::new();
    for (i, name) in names.lines().enumerate() {
        stored.push((name.trim().to_owned(), format!("{}.tag", i + 1)));
    }
    for i in 0..zip.len() {
        let name = name_of(i, &zip);
        stored.push((name.clone(), name));
    }
    let base = |name: &str| name.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
    let database = stored.iter().find(|(name, _)| base(name) == "mrbooks.db").map(|(_, tag)| tag.clone()).ok_or_else(not_moon)?;
    {
        let mut entry = zip.by_name(&database).map_err(|_| not_moon())?;
        let mut out = std::fs::File::create(scratch)?;
        let copied = std::io::copy(&mut entry.by_ref().take(MAX_DATABASE + 1), &mut out)?;
        if copied > MAX_DATABASE {
            let _ = std::fs::remove_file(scratch);
            return Err(Error::TooLarge);
        }
        out.flush()?;
    }
    let read = read_database(scratch);
    let _ = std::fs::remove_file(scratch);
    let mut books = read?;

    let mut places: BTreeMap<String, (Hint, i64)> = BTreeMap::new();
    for (name, tag) in &stored {
        let file = base(name);
        if let Some(book) = file.strip_suffix(".po") {
            if let Ok(mut entry) = zip.by_name(tag)
                && let Some(place) = parse_po(&read_text(&mut entry)?) {
                    places.insert(book.to_lowercase(), place);
                }
        } else if file.starts_with("positions") && file.ends_with(".xml")
            && let Ok(mut entry) = zip.by_name(tag) {
                for (book, place) in parse_positions(&read_text(&mut entry)?) {
                    places.insert(base(&book).to_lowercase(), place);
                }
            }
    }
    for (key, (hint, time)) in places {
        let index = match books.iter().position(|b| b.file_name.to_lowercase() == key) {
            Some(i) => i,
            None => {
                books.push(ForeignBook { file_name: key.clone(), ..Default::default() });
                books.len() - 1
            }
        };
        let book = &mut books[index];
        book.place = Some(hint);
        book.read_at = time;
        if hint.ratio.is_some_and(|r| r >= 0.999) {
            book.finished = Some(true);
        }
    }
    Ok(books)
}

/// Zip entries are stored under their own name too.
fn name_of<R: Read + Seek>(i: usize, zip: &zip::ZipArchive<R>) -> String {
    zip.name_for_index(i).and_then(|n| n.ok()).map(|n| n.into_owned()).unwrap_or_default()
}

fn read_text(entry: &mut impl Read) -> Result<String> {
    let mut bytes = Vec::new();
    entry.take(MAX_TEXT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_TEXT {
        return Err(Error::TooLarge);
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_database(path: &Path) -> Result<Vec<ForeignBook>> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    // The file comes from elsewhere: nothing in it may run code of ours.
    db.pragma_update(None, "trusted_schema", false)?;
    db.pragma_update(None, "cell_size_check", true)?;
    let columns = |table: &str| -> Result<Vec<String>> {
        let is_table: bool = db.query_row(
            "SELECT count(*) > 0 FROM sqlite_schema WHERE type = 'table' AND name = ?1",
            [table],
            |r| r.get(0),
        )?;
        if !is_table {
            return Ok(Vec::new());
        }
        let mut query = db.prepare(&format!("PRAGMA table_info({table})"))?;
        let names = query.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(names.into_iter().map(|n| n.to_lowercase()).collect())
    };
    let pick = |have: &[String], name: &str| {
        if have.iter().any(|c| c == &name.to_lowercase()) { format!("\"{name}\"") } else { "NULL".into() }
    };
    let base = |name: &str| name.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
    let mut books: Vec<ForeignBook> = Vec::new();
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    let mut book_for = |books: &mut Vec<ForeignBook>, file: &str| -> usize {
        let key = base(file).to_lowercase();
        *index.entry(key).or_insert_with(|| {
            books.push(ForeignBook { file_name: base(file), ..Default::default() });
            books.len() - 1
        })
    };
    let have = columns("books")?;
    if !have.is_empty() {
        let mut query = db.prepare(&format!(
            "SELECT {}, {}, {} FROM books",
            pick(&have, "filename"),
            pick(&have, "book"),
            pick(&have, "author")
        ))?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let file: String = row.get::<_, Option<String>>(0).unwrap_or_default().unwrap_or_default();
            if file.is_empty() {
                continue;
            }
            let i = book_for(&mut books, &file);
            books[i].title = row.get::<_, Option<String>>(1).unwrap_or_default().unwrap_or_default().trim().to_owned();
            books[i].authors = row.get::<_, Option<String>>(2).unwrap_or_default().unwrap_or_default().trim().to_owned();
        }
    }
    let have = columns("notes")?;
    if !have.is_empty() {
        let names = ["filename", "book", "lastChapter", "lastPosition", "highlightColor", "time", "note", "original"];
        let list: Vec<String> = names.iter().map(|n| pick(&have, n)).collect();
        let mut query = db.prepare(&format!("SELECT {} FROM notes", list.join(", ")))?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let text = |i| row.get::<_, Option<String>>(i).ok().flatten().unwrap_or_default();
            let number = |i| row.get::<_, Option<f64>>(i).ok().flatten();
            let file = text(0);
            if file.is_empty() {
                continue;
            }
            let i = book_for(&mut books, &file);
            if books[i].title.is_empty() {
                books[i].title = text(1).trim().to_owned();
            }
            let original = text(7);
            let color = number(4).map_or(0, |c| {
                let c = c as i64 as u32;
                highlighter((c >> 16) as u8, (c >> 8) as u8, c as u8)
            });
            let hint = Hint {
                chapter: number(2).filter(|c| (0.0..1e7).contains(c)).map(|c| c as u32),
                offset: number(3).filter(|c| (0.0..1e9).contains(c)).map(|c| c as u32),
                ratio: None,
            };
            books[i].marks.push(ForeignMark {
                bookmark: original.trim().is_empty(),
                text: original,
                note: text(6),
                color,
                created: millis(number(5).unwrap_or(0.0)),
                hint,
            });
        }
    }
    Ok(books)
}

/// "1700000000000*12@3#456:45.6%": when, chapter, part, offset and share.
fn parse_po(text: &str) -> Option<(Hint, i64)> {
    let text = text.trim();
    let digits = |s: &str| s.chars().take_while(char::is_ascii_digit).collect::<String>();
    let time = digits(text).parse::<f64>().ok()?;
    let rest = text.get(digits(text).len()..)?;
    let chapter = rest.strip_prefix('*').and_then(|r| digits(r).parse::<u32>().ok());
    let offset = rest.find('#').and_then(|i| digits(&rest[i + 1..]).parse::<u32>().ok());
    let ratio = rest.find(':').and_then(|i| {
        let number: String = rest[i + 1..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        number.parse::<f64>().ok().filter(|p| (0.0..=100.0).contains(p)).map(|p| p / 100.0)
    });
    (chapter.is_some() || ratio.is_some()).then_some((Hint { chapter, offset, ratio }, millis(time)))
}

/// Elements naming a book file and holding its place, written as in `.po`.
fn parse_positions(xml: &str) -> Vec<(String, (Hint, i64))> {
    let Ok(document) = roxmltree::Document::parse(xml) else { return Vec::new() };
    document
        .descendants()
        .filter_map(|e| {
            let file = ["filename", "file", "book"].iter().find_map(|a| e.attribute(*a)).filter(|f| !f.trim().is_empty())?;
            let place = ["position", "pos", "value"].iter().find_map(|a| e.attribute(*a)).or_else(|| e.text())?;
            Some((file.to_owned(), parse_po(place)?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn backup(dir: &Path) -> Vec<u8> {
        let path = dir.join("mrbooks.db");
        let _ = std::fs::remove_file(&path);
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE books (_id INTEGER PRIMARY KEY, book TEXT, filename TEXT, author TEXT);
             INSERT INTO books VALUES (1, 'A Tale of Two Cities', '/sdcard/Books/Tale.epub', 'Charles Dickens');
             CREATE TABLE notes (_id INTEGER PRIMARY KEY, book TEXT, filename TEXT, lastChapter INTEGER, lastSplitIndex INTEGER,
                lastPosition INTEGER, highlightLength INTEGER, highlightColor INTEGER, time INTEGER, bookmark TEXT, note TEXT,
                original TEXT, underline INTEGER, strikethrough INTEGER, bak TEXT);
             INSERT INTO notes VALUES (1, 'A Tale of Two Cities', '/sdcard/Books/Tale.epub', 3, 0, 120, 17, -16725933, 1690000000000,
                '', 'Mine', 'the best of times', 0, 0, '');
             INSERT INTO notes VALUES (2, 'A Tale of Two Cities', '/sdcard/Books/Tale.epub', 5, 0, 0, 0, 0, 1690000001000,
                'Chapter 5', '', '', 0, 0, '');
             INSERT INTO notes VALUES (3, 'Other', '/sdcard/Other.pdf', 0, 0, 0, 0, 0, 1, '', '', 'words', 0, 0, '');",
        )
        .unwrap();
        drop(db);
        let database = std::fs::read(&path).unwrap();
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        let names = "com.flyersoft.moonreaderp/databases/mrbooks.db\n/sdcard/Books/.Moon+/Cache/Tale.epub.po\n";
        for (name, bytes) in [("_names.list", names.as_bytes()), ("1.tag", &database), ("2.tag", b"1700000000000*7@0#250:41.5%")] {
            out.start_file(name, options).unwrap();
            out.write_all(bytes).unwrap();
        }
        out.finish().unwrap().into_inner()
    }

    #[test]
    fn reads_notes_and_places() {
        let dir = std::env::temp_dir().join(format!("recto-moon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = backup(&dir);
        let scratch = dir.join("scratch.db");
        let books = read_moon(Cursor::new(file), &scratch).unwrap();
        assert!(!scratch.exists());
        let tale = books.iter().find(|b| b.file_name == "Tale.epub").unwrap();
        assert_eq!((tale.title.as_str(), tale.authors.as_str()), ("A Tale of Two Cities", "Charles Dickens"));
        assert_eq!(tale.place, Some(Hint { chapter: Some(7), offset: Some(250), ratio: Some(0.415) }));
        assert_eq!(tale.read_at, 1_700_000_000_000);
        let [highlight, bookmark] = &tale.marks[..] else { panic!() };
        assert_eq!((highlight.text.as_str(), highlight.note.as_str(), highlight.color), ("the best of times", "Mine", 2));
        assert_eq!(highlight.hint, Hint { chapter: Some(3), offset: Some(120), ratio: None });
        assert!(bookmark.bookmark);
        assert_eq!(books.iter().find(|b| b.file_name == "Other.pdf").unwrap().marks.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn places_are_read_in_any_form() {
        assert_eq!(parse_po("1700000000000*12:45.6%"), Some((Hint { chapter: Some(12), offset: None, ratio: Some(0.456) }, 1_700_000_000_000)));
        assert_eq!(parse_po("garbage"), None);
        let xml = r#"<positions><p filename="/x/Tale.epub" position="1700000000000*2@0#5:10%"/><p filename="" position="1*1:1%"/></positions>"#;
        assert_eq!(parse_positions(xml).len(), 1);
        assert!(parse_positions("<!DOCTYPE x [<!ENTITY a 'b'>]><x/>").is_empty());
        let dir = std::env::temp_dir();
        assert!(read_moon(Cursor::new(b"nope".to_vec()), &dir.join("recto-moon-none.db")).is_err());
    }
}
