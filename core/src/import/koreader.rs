//! KOReader keeps what it knows about a book in a folder next to it, named
//! like the book with `.sdr` added, in `metadata.<extension>.lua`. The same
//! folders may instead be in KOReader's own `docsettings` folder.

use super::lua::{self, Value};
use super::{ForeignBook, ForeignMark, Hint, local_time, named_highlighter};
use crate::Result;

/// One book's settings. `modified` is when the file was written, which is
/// when the book was last closed; `offset` is how far local time is ahead
/// of UTC, in milliseconds.
pub fn read_koreader(source: &str, modified: i64, offset: i64) -> Result<ForeignBook> {
    let settings = lua::parse(source)?;
    let path = settings.get("doc_path").text().unwrap_or_default();
    let props = settings.get("doc_props");
    let mut book = ForeignBook {
        file_name: path.rsplit(['/', '\\']).next().unwrap_or_default().to_owned(),
        title: props.get("title").text().unwrap_or_default().trim().to_owned(),
        authors: props.get("authors").text().unwrap_or_default().lines().map(str::trim).collect::<Vec<_>>().join(", "),
        read_at: modified.max(0),
        ..Default::default()
    };
    let ratio = settings.get("percent_finished").number().filter(|r| (0.0..=1.0).contains(r));
    let chapter = match settings.get("last_xpointer").text() {
        Some(pointer) => fragment(pointer),
        None => settings.get("last_page").number().and_then(page),
    };
    if ratio.is_some() || chapter.is_some() {
        book.place = Some(Hint { chapter, ratio, offset: None });
    }
    book.finished = match settings.get("summary").get("status").text() {
        Some("complete") => Some(true),
        Some("reading") if ratio.is_some_and(|r| r < 0.99) => Some(false),
        _ => None,
    };
    let time = |v: &Value| v.text().and_then(|t| local_time(t, offset)).unwrap_or(0);
    let annotations = settings.get("annotations");
    if annotations.is_table() {
        for a in annotations.items() {
            let is_highlight = !matches!(a.get("pos0"), Value::Nil);
            let at = if is_highlight { a.get("pos0") } else { a.get("page") };
            book.marks.push(ForeignMark {
                text: a.get("text").text().unwrap_or_default().to_owned(),
                note: a.get("note").text().unwrap_or_default().to_owned(),
                color: a.get("color").text().map_or(0, named_highlighter),
                bookmark: !is_highlight,
                created: time(a.get("datetime")),
                hint: hint(at).or_else(|| hint(a.get("page"))).unwrap_or_default(),
            });
        }
    } else {
        old_marks(&settings, &mut book, &time);
    }
    Ok(book)
}

/// Before 2024, highlights were listed by page, and notes were kept with
/// bookmarks.
fn old_marks(settings: &Value, book: &mut ForeignBook, time: &dyn Fn(&Value) -> i64) {
    let bookmarks = settings.get("bookmarks").items();
    for page in settings.get("highlight").items() {
        for h in page.items() {
            let created = h.get("datetime").text();
            let note = bookmarks
                .iter()
                .find(|b| b.get("datetime").text() == created && b.get("highlighted") == &Value::Bool(true))
                .and_then(|b| b.get("text").text())
                .filter(|t| Some(*t) != h.get("text").text() && !t.starts_with("Page "))
                .unwrap_or_default();
            book.marks.push(ForeignMark {
                text: h.get("text").text().unwrap_or_default().to_owned(),
                note: note.to_owned(),
                color: h.get("color").text().map_or(0, named_highlighter),
                bookmark: false,
                created: time(h.get("datetime")),
                hint: hint(h.get("pos0")).unwrap_or_default(),
            });
        }
    }
    for b in bookmarks.iter().filter(|b| b.get("highlighted") != &Value::Bool(true)) {
        book.marks.push(ForeignMark {
            bookmark: true,
            created: time(b.get("datetime")),
            hint: hint(b.get("page")).unwrap_or_default(),
            ..Default::default()
        });
    }
}

/// A place: a pointer into an EPUB, or a page number counted from 1.
fn hint(at: &Value) -> Option<Hint> {
    let chapter = match at {
        Value::Text(pointer) => fragment(pointer),
        Value::Number(n) => page(*n),
        Value::Table(_) => at.get("page").number().and_then(page),
        _ => None,
    }?;
    Some(Hint { chapter: Some(chapter), ..Default::default() })
}

fn page(number: f64) -> Option<u32> {
    (1.0..1e7).contains(&number).then(|| number as u32 - 1)
}

/// The chapter in "/body/DocFragment[12]/body/p[3]/text().45": KOReader
/// counts the files of an EPUB from 1, in the order they are read.
fn fragment(pointer: &str) -> Option<u32> {
    let rest = &pointer[pointer.find("DocFragment[")? + "DocFragment[".len()..];
    let number: u32 = rest[..rest.find(']')?].parse().ok()?;
    number.checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_annotations_of_today() {
        let source = r#"-- we can read Lua syntax here!
return {
    ["annotations"] = {
        [1] = {
            ["chapter"] = "Chapter II",
            ["color"] = "green",
            ["datetime"] = "2025-03-01 20:15:00",
            ["drawer"] = "lighten",
            ["note"] = "A thought",
            ["page"] = "/body/DocFragment[3]/body/p[5]/text().10",
            ["pageno"] = 12,
            ["pos0"] = "/body/DocFragment[3]/body/p[5]/text().10",
            ["pos1"] = "/body/DocFragment[3]/body/p[5]/text().40",
            ["text"] = "the best of times",
        },
        [2] = {
            ["datetime"] = "2025-03-02 08:00:00",
            ["page"] = "/body/DocFragment[7]/body/div/p[1]/text().0",
            ["text"] = "in Chapter VI",
        },
    },
    ["doc_path"] = "/storage/emulated/0/Books/Dickens - A Tale.epub",
    ["doc_props"] = {
        ["authors"] = "Charles Dickens",
        ["title"] = "A Tale of Two Cities",
    },
    ["last_xpointer"] = "/body/DocFragment[9]/body/p[2]/text().0",
    ["percent_finished"] = 0.4321,
    ["summary"] = {
        ["modified"] = "2025-03-02",
        ["status"] = "complete",
    },
}
"#;
        let book = read_koreader(source, 1_000, 0).unwrap();
        assert_eq!((book.file_name.as_str(), book.title.as_str(), book.authors.as_str()), ("Dickens - A Tale.epub", "A Tale of Two Cities", "Charles Dickens"));
        assert_eq!(book.place, Some(Hint { chapter: Some(8), ratio: Some(0.4321), offset: None }));
        assert_eq!((book.finished, book.read_at), (Some(true), 1_000));
        let [highlight, bookmark] = &book.marks[..] else { panic!() };
        assert_eq!((highlight.text.as_str(), highlight.note.as_str(), highlight.color, highlight.bookmark), ("the best of times", "A thought", 2, false));
        assert_eq!(highlight.hint.chapter, Some(2));
        assert_eq!(highlight.created, local_time("2025-03-01 20:15:00", 0).unwrap());
        assert!(bookmark.bookmark);
        assert_eq!(bookmark.hint.chapter, Some(6));
    }

    #[test]
    fn reads_older_settings_and_pdf_pages() {
        let source = r#"return {
    ["bookmarks"] = {
        [1] = { ["datetime"] = "2020-01-01 10:00:00", ["highlighted"] = true, ["notes"] = "words", ["page"] = 4, ["text"] = "My note" },
        [2] = { ["datetime"] = "2020-01-02 10:00:00", ["page"] = 9, ["notes"] = "Page 9" },
    },
    ["highlight"] = {
        [4] = { [1] = { ["datetime"] = "2020-01-01 10:00:00", ["text"] = "words", ["pos0"] = { ["page"] = 4, ["x"] = 1, ["y"] = 2 } } },
    },
    ["doc_path"] = "C:\\Books\\paper.pdf",
    ["last_page"] = 12,
}"#;
        let book = read_koreader(source, 0, 0).unwrap();
        assert_eq!(book.file_name, "paper.pdf");
        assert_eq!(book.place, Some(Hint { chapter: Some(11), ..Default::default() }));
        let [highlight, bookmark] = &book.marks[..] else { panic!() };
        assert_eq!((highlight.text.as_str(), highlight.note.as_str(), highlight.hint.chapter), ("words", "My note", Some(3)));
        assert_eq!((bookmark.bookmark, bookmark.hint.chapter), (true, Some(8)));
    }
}
