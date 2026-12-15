//! A ReadEra backup (`.bak`) is a zip of JSON files: `library.json` in older
//! versions, `docs_1.json`, `docs_2.json`… in newer ones. Each book holds its
//! highlights ("citations") and bookmarks. The JSON is read with SQLite.

use super::{ForeignBook, ForeignMark, Hint, millis};
use crate::{Error, Result};
use rusqlite::Connection;
use rusqlite::types::Value as Sql;
use std::io::{Read, Seek};

const MAX_FILE: u64 = 64 << 20;
const MAX_TOTAL: u64 = 256 << 20;
const MAX_FILES: usize = 1000;

/// ReadEra's highlighters: yellow, red, blue, green, orange.
const COLORS: [u32; 5] = [0, 1, 3, 2, 0];

pub fn read_readera(source: impl Read + Seek) -> Result<Vec<ForeignBook>> {
    let not_readera = || Error::Malformed("not a ReadEra backup".into());
    let mut zip = zip::ZipArchive::new(source).map_err(|_| not_readera())?;
    let mut parts: Vec<(u32, String)> = Vec::new();
    for i in 0..zip.len() {
        let name = zip.name_for_index(i).and_then(|n| n.ok()).map(|n| n.into_owned()).unwrap_or_default();
        let order = match name.as_str() {
            "library.json" => 0,
            _ => match name.strip_prefix("docs_").and_then(|n| n.strip_suffix(".json")).and_then(|n| n.parse().ok()) {
                Some(n) => n,
                None => continue,
            },
        };
        parts.push((order, name));
    }
    if parts.is_empty() || parts.len() > MAX_FILES {
        return Err(not_readera());
    }
    parts.sort();
    let db = Connection::open_in_memory()?;
    let mut books = Vec::new();
    let mut total = 0;
    for (_, name) in parts {
        let mut entry = zip.by_name(&name).map_err(|_| not_readera())?;
        let mut bytes = Vec::new();
        entry.by_ref().take(MAX_FILE + 1).read_to_end(&mut bytes)?;
        total += bytes.len() as u64;
        if bytes.len() as u64 > MAX_FILE || total > MAX_TOTAL {
            return Err(Error::TooLarge);
        }
        let text = String::from_utf8_lossy(&bytes);
        if !db.query_row("SELECT json_valid(?1)", [&*text], |r| r.get::<_, bool>(0))? {
            return Err(not_readera());
        }
        let docs: Vec<String> = db
            .prepare(
                "SELECT value FROM json_each(?1, iif(json_type(?1) = 'array', '$', '$.docs')) WHERE type = 'object'",
            )?
            .query_map([&*text], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for doc in docs {
            if let Some(book) = read_doc(&db, &doc)? {
                books.push(book);
            }
        }
    }
    Ok(books)
}

struct Json<'a> {
    db: &'a Connection,
    text: &'a str,
}

impl Json<'_> {
    fn value(&self, path: &str) -> Result<Sql> {
        Ok(self.db.prepare_cached("SELECT json_extract(?1, ?2)")?.query_row([self.text, path], |r| r.get(0))?)
    }

    fn text(&self, path: &str) -> Result<String> {
        Ok(match self.value(path)? {
            Sql::Text(t) => t.trim().to_owned(),
            Sql::Integer(n) => n.to_string(),
            _ => String::new(),
        })
    }

    fn number(&self, path: &str) -> Result<Option<f64>> {
        Ok(match self.value(path)? {
            Sql::Integer(n) => Some(n as f64),
            Sql::Real(n) if n.is_finite() => Some(n),
            Sql::Text(t) => t.trim().parse().ok().filter(|n: &f64| n.is_finite()),
            _ => None,
        })
    }

    fn list(&self, path: &str) -> Result<Vec<String>> {
        Ok(self
            .db
            .prepare_cached("SELECT value FROM json_each(?1, ?2) WHERE type = 'object'")?
            .query_map([self.text, path], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()
            .unwrap_or_default())
    }
}

fn read_doc(db: &Connection, doc: &str) -> Result<Option<ForeignBook>> {
    let doc = Json { db, text: doc };
    if doc.number("$.data.doc_delete_time")?.is_some_and(|t| t > 0.0) {
        return Ok(None);
    }
    let first = |a: String, b: String| if a.is_empty() { b } else { a };
    let format = doc.text("$.data.doc_format")?.to_ascii_lowercase();
    let is_pages = matches!(format.as_str(), "pdf" | "djvu" | "cbz" | "cbr");
    let name = doc.text("$.data.doc_file_name_title")?;
    let mut book = ForeignBook {
        file_name: if name.is_empty() || format.is_empty() { name } else { format!("{name}.{format}") },
        title: first(doc.text("$.data.user_title")?, doc.text("$.data.doc_title")?),
        authors: first(doc.text("$.data.user_authors")?, doc.text("$.data.doc_authors")?),
        size: doc.number("$.data.doc_file_size")?.filter(|s| *s > 0.0).map(|s| s as u64),
        read_at: millis(doc.number("$.data.doc_last_read_time")?.unwrap_or(0.0)),
        ..Default::default()
    };
    book.place = place(db, &doc.text("$.data.doc_position")?, is_pages)?;
    if doc.number("$.data.doc_have_read_time")?.is_some_and(|t| t > 0.0) {
        book.finished = Some(true);
    }
    for (path, bookmark) in [("$.citations", false), ("$.bookmarks", true)] {
        for item in doc.list(path)? {
            let item = Json { db, text: &item };
            let created = millis(item.number("$.note_insert_time")?.unwrap_or(0.0));
            let mark = item.number("$.note_mark")?.unwrap_or(0.0);
            book.marks.push(ForeignMark {
                // A bookmark's text is a name ReadEra made up.
                text: if bookmark { String::new() } else { item.text("$.note_body")? },
                note: item.text("$.note_extra")?,
                color: COLORS.get(mark as usize).copied().unwrap_or(0),
                bookmark,
                created,
                hint: place(db, &item.text("$.note_data")?, is_pages)?.unwrap_or_default(),
            });
        }
    }
    Ok(Some(book))
}

/// A place, written as JSON inside a string: `{"ratio":0.4,"xPath":"…"}`.
fn place(db: &Connection, json: &str, is_pages: bool) -> Result<Option<Hint>> {
    if json.is_empty() || !db.query_row("SELECT json_valid(?1)", [json], |r| r.get::<_, bool>(0))? {
        return Ok(None);
    }
    let place = Json { db, text: json };
    let ratio = place.number("$.ratio")?.filter(|r| (0.0..=1.0).contains(r));
    let pointer = place.text("$.xPath")?;
    let chapter = if is_pages {
        number_after(&pointer, "/page[").or_else(|| place.number("$.page").ok().flatten().map(|p| p as u32))
    } else {
        number_after(&pointer, "DocFragment[").and_then(|n| n.checked_sub(1))
    };
    Ok((ratio.is_some() || chapter.is_some()).then_some(Hint { chapter, ratio, offset: None }))
}

fn number_after(text: &str, prefix: &str) -> Option<u32> {
    let rest = &text[text.find(prefix)? + prefix.len()..];
    rest[..rest.find(']')?].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    pub(crate) fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in files {
            out.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            out.write_all(text.as_bytes()).unwrap();
        }
        out.finish().unwrap().into_inner()
    }

    const DOC: &str = r#"{"data":{"doc_format":"EPUB","doc_file_name_title":"Dickens - A Tale","doc_title":"A Tale of Two Cities",
        "doc_authors":"Charles Dickens","user_title":"","doc_file_size":12345,"doc_last_read_time":1700000000000,
        "doc_position":"{\"ratio\":0.25,\"xPath\":\"/body/DocFragment[4]/body/p[2]/text().7\"}"},
        "citations":[{"note_uri":"x","note_body":"the best of times","note_extra":"Mine","note_mark":2,
            "note_insert_time":1690000000000,"note_data":"{\"ratio\":0.1,\"xPath\":\"/body/DocFragment[2]/body/p[1]/text().0\"}"}],
        "bookmarks":[{"note_uri":"y","note_body":"Bookmark 1","note_insert_time":1690000001000,"note_data":"{\"ratio\":0.5}"}]}"#;

    #[test]
    fn reads_old_and_new_backups() {
        let old = zip(&[("library.json", &format!("{{\"docs\":[{DOC}]}}")), ("other.txt", "x")]);
        let deleted = r#"{"data":{"doc_delete_time":5,"doc_title":"Gone"}}"#;
        let new = zip(&[("docs_2.json", &format!("[{deleted}]")), ("docs_1.json", &format!("[{DOC}, 3]"))]);
        for file in [old, new] {
            let books = read_readera(Cursor::new(file)).unwrap();
            let [book] = &books[..] else { panic!("{books:?}") };
            assert_eq!((book.file_name.as_str(), book.title.as_str(), book.size), ("Dickens - A Tale.epub", "A Tale of Two Cities", Some(12345)));
            assert_eq!(book.place, Some(Hint { chapter: Some(3), ratio: Some(0.25), offset: None }));
            assert_eq!(book.read_at, 1_700_000_000_000);
            let [highlight, bookmark] = &book.marks[..] else { panic!() };
            assert_eq!((highlight.text.as_str(), highlight.note.as_str(), highlight.color), ("the best of times", "Mine", 3));
            assert_eq!(highlight.hint.chapter, Some(1));
            assert_eq!((bookmark.bookmark, bookmark.text.as_str(), bookmark.hint.ratio), (true, "", Some(0.5)));
        }
    }

    #[test]
    fn other_files_are_refused() {
        for file in [b"not a zip".to_vec(), zip(&[("a.txt", "x")]), zip(&[("library.json", "{oops")])] {
            assert!(read_readera(Cursor::new(file)).is_err());
        }
        let odd = zip(&[("library.json", r#"{"docs":[{"data":{"doc_position":"{bad","doc_file_size":"x"},"citations":5}]}"#)]);
        assert_eq!(read_readera(Cursor::new(odd)).unwrap().len(), 1);
    }
}
