//! Backup to one JSON file, and reading time. The format is described in
//! docs/backup.md.
//!
//! Books are known by their fingerprint, so a backup can be restored before
//! or after their files are found. Restoring adds to what is there: the later
//! reading place wins and nothing is deleted.

use crate::store::NEW_UID;
use crate::{Error, Result, Steady, Store};
use rusqlite::{OptionalExtension, params};

/// Far more than a lifetime of notes.
pub(crate) const MAX_SIZE: usize = 64 << 20;
const VERSION: i64 = 1;

/// Seconds read on one day, counted in days since 1970 where the reader is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadingDay {
    pub day: i64,
    pub seconds: i64,
}

/// What a restored backup held.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Restored {
    pub books: u32,
    /// As given to `backup`. Empty if there were none.
    pub settings: String,
}

impl Store {
    /// Everything that cannot be found again by looking at the books.
    /// `settings` is a JSON object that belongs to the app.
    pub fn backup(&self, settings: &str, now: i64) -> Result<String> {
        Ok(self.db.query_row(
            "SELECT json_object('recto', ?1, 'created', ?2, 'settings', json(?3), 'books', json((
                SELECT json_group_array(json_object(
                    'fingerprint', fingerprint, 'identifier', identifier, 'title', title, 'author', author,
                    'authorSort', author_sort, 'series', series, 'seriesIndex', series_index, 'format', format,
                    'chapter', chapter, 'offset', offset, 'quote', quote, 'normalizer', normalizer,
                    'progress', progress, 'finished', finished, 'opened', opened_at, 'moved', moved_at,
                    'added', added_at, 'style', style,
                    'collections', json((SELECT json_group_array(c.name) FROM collection_books m
                        JOIN collections c ON c.id = m.collection_id WHERE m.book_id = b.id)),
                    'reading', json((SELECT json_group_array(json_object('day', day, 'seconds', seconds, 'words', words, 'wordSeconds', word_seconds,
                        'chars', chars, 'charSeconds', char_seconds))
                        FROM reading WHERE book_id = b.id)),
                    'annotations', json((SELECT json_group_array(json_object(
                        'chapter', chapter, 'start', start, 'end', end, 'quote', quote, 'normalizer', normalizer,
                        'color', color, 'note', note, 'section', section, 'progress', progress, 'created', created_at,
                        'id', uid, 'changed', changed_at))
                        FROM annotations WHERE book_id = b.id))))
                FROM books b WHERE fingerprint IS NOT NULL AND (opened_at > 0 OR finished OR style <> ''
                    OR EXISTS (SELECT 1 FROM annotations WHERE book_id = b.id)
                    OR EXISTS (SELECT 1 FROM collection_books WHERE book_id = b.id)))))",
            params![VERSION, now, if settings.is_empty() { "{}" } else { settings }],
            |r| r.get(0),
        )?)
    }

    /// Adds what a backup holds, all of it or nothing.
    pub fn restore(&mut self, backup: &str) -> Result<Restored> {
        if backup.len() > MAX_SIZE {
            return Err(Error::TooLarge);
        }
        let foreign = || Error::Malformed("not a Recto backup".into());
        let tx = self.db.transaction()?;
        if !tx.query_row("SELECT json_valid(?1)", [backup], |r| r.get::<_, bool>(0))? {
            return Err(foreign());
        }
        let (version, kind, settings): (Option<i64>, Option<String>, Option<String>) = tx.query_row(
            "SELECT iif(json_type(?1, '$.recto') = 'integer', json_extract(?1, '$.recto'), NULL), json_type(?1, '$.books'),
                    iif(json_type(?1, '$.settings') = 'object', json_extract(?1, '$.settings'), NULL)",
            [backup],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        match version {
            Some(VERSION) if kind.as_deref() == Some("array") => {}
            Some(v) if v > VERSION => return Err(Error::Unsupported),
            _ => return Err(foreign()),
        }
        let mut restored = Restored { books: 0, settings: settings.unwrap_or_default() };
        {
            let mut entries = tx.prepare("SELECT value FROM json_each(?1, '$.books') WHERE type = 'object'")?;
            let mut add_book = tx.prepare(&add_book())?;
            let mut add_annotations = tx.prepare(&add_annotations())?;
            let mut add_collections = tx.prepare(
                "INSERT OR IGNORE INTO collections (name) SELECT trim(value) FROM json_each(?1, '$.collections')
                 WHERE type = 'text' AND trim(value) <> ''",
            )?;
            let mut join_collections = tx.prepare(
                "INSERT OR IGNORE INTO collection_books (collection_id, book_id)
                 SELECT c.id, ?2 FROM json_each(?1, '$.collections') j JOIN collections c ON c.name = trim(j.value)
                 WHERE j.type = 'text'",
            )?;
            let mut add_reading = tx.prepare(&format!(
                "INSERT INTO reading (book_id, day, seconds, words, word_seconds, chars, char_seconds)
                 SELECT ?2, {day}, max({seconds}), max({words}), max({word_seconds}), max({chars}), max({char_seconds})
                 FROM json_each(?1, '$.reading') j WHERE j.type = 'object' GROUP BY 2
                 ON CONFLICT (book_id, day) DO UPDATE SET seconds = max(seconds, excluded.seconds),
                     words = max(words, excluded.words), word_seconds = max(word_seconds, excluded.word_seconds),
                     chars = max(chars, excluded.chars), char_seconds = max(char_seconds, excluded.char_seconds)",
                day = whole("j.value", "day", 10_000_000),
                seconds = whole("j.value", "seconds", 86_400),
                words = whole("j.value", "words", MOST_WORDS),
                word_seconds = whole("j.value", "wordSeconds", 86_400),
                chars = whole("j.value", "chars", MOST_WORDS),
                char_seconds = whole("j.value", "charSeconds", 86_400),
            ))?;
            let mut rows = entries.query([backup])?;
            while let Some(row) = rows.next()? {
                let entry: String = row.get(0)?;
                let Some(book) = add_book.query_row([&entry], |r| r.get::<_, i64>(0)).optional()? else { continue };
                add_annotations.execute(params![entry, book])?;
                add_collections.execute([&entry])?;
                join_collections.execute(params![entry, book])?;
                add_reading.execute(params![entry, book])?;
                restored.books += 1;
            }
        }
        tx.commit()?;
        Ok(restored)
    }

    /// Adds time read on a day, and what was read in the part of it that
    /// was steady reading.
    pub fn add_reading(&self, book: i64, day: i64, seconds: i64, steady: &Steady) -> Result<()> {
        let (amount, time) = (|v: i64| v.clamp(0, MOST_WORDS), |v: i64| v.clamp(0, 86_400));
        self.db
            .prepare_cached(
                "INSERT INTO reading (book_id, day, seconds, words, word_seconds, chars, char_seconds)
                 SELECT id, ?2, ?3, ?4, ?5, ?6, ?7 FROM books WHERE id = ?1
                 ON CONFLICT (book_id, day) DO UPDATE SET seconds = min(seconds + excluded.seconds, 86400),
                     words = min(words + excluded.words, ?8), word_seconds = min(word_seconds + excluded.word_seconds, 86400),
                     chars = min(chars + excluded.chars, ?8), char_seconds = min(char_seconds + excluded.char_seconds, 86400)",
            )?
            .execute([
                book,
                day,
                time(seconds),
                amount(steady.words),
                time(steady.word_seconds),
                amount(steady.chars),
                time(steady.char_seconds),
                MOST_WORDS,
            ])?;
        Ok(())
    }

    /// Days with any reading since `since`, oldest first, in one book or in
    /// all of them if `book` is 0.
    pub fn reading(&self, book: i64, since: i64) -> Result<Vec<ReadingDay>> {
        let mut query = self.db.prepare(
            "SELECT day, sum(seconds) FROM reading WHERE day >= ?2 AND (?1 = 0 OR book_id = ?1) GROUP BY day ORDER BY day",
        )?;
        let days = query
            .query_map([book, since], |r| Ok(ReadingDay { day: r.get(0)?, seconds: r.get(1)? }))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(days)
    }

    /// How this book should look, in the app's own words. Empty means like
    /// every other book.
    pub fn style(&self, book: i64) -> Result<String> {
        let style = self.db.query_row("SELECT style FROM books WHERE id = ?1", [book], |r| r.get(0)).optional()?;
        Ok(style.unwrap_or_default())
    }

    pub fn set_style(&self, book: i64, style: &str) -> Result<()> {
        self.db.execute("UPDATE books SET style = ?2 WHERE id = ?1", params![book, style])?;
        Ok(())
    }
}

/// The file may hold anything, so every value is forced into the range that
/// the rest of the app relies on.
pub(crate) fn whole(json: &str, key: &str, max: i64) -> String {
    format!("max(0, min({max}, CAST(coalesce(json_extract({json}, '$.{key}'), 0) AS INTEGER)))")
}

pub(crate) fn share(json: &str, key: &str) -> String {
    format!("max(0.0, min(1.0, CAST(coalesce(json_extract({json}, '$.{key}'), 0) AS REAL)))")
}

pub(crate) fn text(json: &str, key: &str) -> String {
    format!("CAST(coalesce(json_extract({json}, '$.{key}'), '') AS TEXT)")
}

pub(crate) const PLACE: i64 = u32::MAX as i64;
/// More than anyone reads in a day: 2,000 words a minute around the clock.
const MOST_WORDS: i64 = 2_000 * 60 * 24;

/// The year 5138, in milliseconds.
pub(crate) const TIME: i64 = 100_000_000_000_000;

fn add_book() -> String {
    let number = |key, max| whole("?1", key, max);
    let words = |key| text("?1", key);
    format!(
        "INSERT INTO books (fingerprint, identifier, title, author, author_sort, series, series_index, format,
            chapter, offset, quote, normalizer, progress, finished, opened_at, moved_at, added_at, style)
         SELECT {fingerprint}, nullif({identifier}, ''), {title}, {author}, {author_sort}, {series},
            CAST(json_extract(?1, '$.seriesIndex') AS REAL), {format}, {chapter}, {offset}, {quote}, {normalizer},
            {progress}, {finished}, {opened}, {moved}, {added}, {style}
         WHERE {fingerprint} <> ''
         ON CONFLICT (fingerprint) DO UPDATE SET
            chapter = iif(excluded.moved_at > moved_at, excluded.chapter, chapter),
            offset = iif(excluded.moved_at > moved_at, excluded.offset, offset),
            quote = iif(excluded.moved_at > moved_at, excluded.quote, quote),
            normalizer = iif(excluded.moved_at > moved_at, excluded.normalizer, normalizer),
            progress = iif(excluded.moved_at > moved_at, excluded.progress, progress),
            finished = iif(excluded.moved_at > moved_at, excluded.finished, max(finished, excluded.finished)),
            moved_at = max(moved_at, excluded.moved_at),
            opened_at = max(opened_at, excluded.opened_at),
            style = iif(style = '', excluded.style, style)
         RETURNING id",
        fingerprint = words("fingerprint"),
        identifier = words("identifier"),
        title = words("title"),
        author = words("author"),
        author_sort = words("authorSort"),
        series = words("series"),
        format = words("format"),
        chapter = number("chapter", PLACE),
        offset = number("offset", PLACE),
        quote = words("quote"),
        normalizer = number("normalizer", PLACE),
        progress = share("?1", "progress"),
        finished = number("finished", 1),
        opened = number("opened", TIME),
        moved = number("moved", TIME),
        added = number("added", TIME),
        style = words("style"),
    )
}

/// The same annotation may have moved within the book since the backup, but
/// keeps its id, or else its text and the moment it was made.
fn add_annotations() -> String {
    let number = |key, max| whole("j.value", key, max);
    let words = |key| text("j.value", key);
    format!(
        "INSERT OR IGNORE INTO annotations
            (book_id, chapter, start, end, quote, normalizer, color, note, section, progress, created_at, uid, changed_at)
         SELECT ?2, {chapter}, {start}, max({start}, {end}), {quote}, {normalizer}, {color}, {note}, {section}, {progress},
            {created}, coalesce(nullif({uid}, ''), {NEW_UID}), max({created}, {changed})
         FROM json_each(?1, '$.annotations') j WHERE j.type = 'object' AND NOT EXISTS
            (SELECT 1 FROM annotations a WHERE a.book_id = ?2 AND a.created_at = {created} AND a.quote = {quote})
            AND NOT EXISTS (SELECT 1 FROM removed r WHERE r.uid = {uid})",
        chapter = number("chapter", PLACE),
        start = number("start", PLACE),
        end = number("end", PLACE),
        quote = words("quote"),
        normalizer = number("normalizer", PLACE),
        color = number("color", PLACE),
        note = words("note"),
        section = words("section"),
        progress = share("j.value", "progress"),
        created = number("created", TIME),
        uid = uid("j.value"),
        changed = number("changed", TIME),
    )
}

/// An id from a file: only hexadecimal digits and dashes are kept, so a
/// strange value cannot collide with a real one by accident.
pub(crate) fn uid(json: &str) -> String {
    let raw = text(json, "id");
    format!("iif(length({raw}) BETWEEN 8 AND 64 AND NOT {raw} GLOB '*[^0-9a-f-]*', {raw}, '')")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Annotation, FoundFile, Identity, Position};

    fn store() -> Store {
        Store::open(":memory:").unwrap()
    }

    fn book(fingerprint: &str) -> Identity {
        Identity { fingerprint: fingerprint.into(), title: "T \"é\"".into(), series_index: Some(1.5), ..Default::default() }
    }

    fn at(offset: u32) -> Position {
        Position { chapter: 2, offset, quote: "q\n".into(), normalizer: 2 }
    }

    fn full() -> Store {
        let mut store = store();
        let (id, _) = store.record_open(&book("f1"), "a", 10).unwrap();
        store.save_position(id, &at(7), 0.5, 20).unwrap();
        let note = Annotation { book: id, start: 3, end: 9, quote: "some".into(), note: "n".into(), created_at: 15, ..Default::default() };
        store.save_annotation(&note).unwrap();
        let shelf = store.add_collection("Best").unwrap();
        store.set_in_collection(shelf, id, true).unwrap();
        store.add_reading(id, 100, 60, &Steady { words: 200, word_seconds: 50, chars: 0, char_seconds: 0 }).unwrap();
        store.add_reading(id, 100, 30, &Steady { words: 100, word_seconds: 20, chars: 900, char_seconds: 180 }).unwrap();
        store.set_style(id, "big").unwrap();
        store
    }

    #[test]
    fn a_backup_restores_into_an_empty_library() {
        let backup = full().backup("{\"theme\":\"Dusk\"}", 50).unwrap();
        let mut new = store();
        let restored = new.restore(&backup).unwrap();
        assert_eq!(restored, Restored { books: 1, settings: "{\"theme\":\"Dusk\"}".into() });
        // Not listed until its file turns up, in whichever folder.
        assert!(new.books().unwrap().is_empty());
        let folder = new.add_folder("tree", "Books").unwrap();
        let file = FoundFile { uri: "tree/b".into(), name: "b.epub".into(), size: 1, modified: 1 };
        new.add_files(folder, 60, &[file]).unwrap();
        let id = new.index("tree/b", &book("f1"), 61).unwrap().unwrap();
        let found = &new.books().unwrap()[0];
        assert_eq!((found.progress, found.opened_at, found.title.as_str()), (0.5, 10, "T \"é\""));
        assert_eq!(new.annotations(id).unwrap()[0].note, "n");
        assert_eq!(new.collections().unwrap()[0].books, [id]);
        assert_eq!(new.reading(0, 0).unwrap(), [ReadingDay { day: 100, seconds: 90 }]);
        let speed = new.book_stats(id).unwrap().totals;
        assert_eq!((speed.words, speed.word_seconds, speed.chars, speed.char_seconds), (300, 70, 900, 180));
        assert_eq!(new.style(id).unwrap(), "big");
        assert_eq!(new.record_open(&book("f1"), "tree/b", 70).unwrap().1, at(7));
    }

    #[test]
    fn restoring_keeps_what_is_newer() {
        let mut store = full();
        let backup = store.backup("", 50).unwrap();
        let id = store.books().unwrap()[0].id;
        store.save_position(id, &at(99), 0.9, 80).unwrap();
        for _ in 0..2 {
            store.restore(&backup).unwrap();
        }
        assert_eq!(store.record_open(&book("f1"), "a", 90).unwrap(), (id, at(99)));
        assert_eq!(store.annotations(id).unwrap().len(), 1);
        assert_eq!(store.reading(id, 0).unwrap(), [ReadingDay { day: 100, seconds: 90 }]);
    }

    #[test]
    fn strange_files_do_no_harm() {
        let mut store = full();
        for text in ["", "no", "[]", "{}", "{\"recto\":1}", "{\"recto\":\"1\",\"books\":[]}", "{\"recto\":1,\"books\":{}}"] {
            assert!(matches!(store.restore(text), Err(Error::Malformed(_))), "{text}");
        }
        assert!(matches!(store.restore("{\"recto\":2,\"books\":[]}"), Err(Error::Unsupported)));
        let odd = "{\"recto\":1,\"settings\":3,\"books\":[4,{},{\"fingerprint\":\"x\",\"title\":{},\"chapter\":-5,
            \"offset\":1e99,\"progress\":\"abc\",\"finished\":7,\"opened\":[],\"seriesIndex\":\"z\",\"collections\":[1,\" \",\"A\"],
            \"reading\":[{\"day\":1},{\"day\":1,\"seconds\":-4},3],\"annotations\":[{\"start\":9,\"end\":2,\"color\":-1},null]}]}";
        assert_eq!(store.restore(odd).unwrap(), Restored { books: 1, settings: String::new() });
        let (id, position) = store.record_open(&book("x"), "x", 100).unwrap();
        assert_eq!((position.chapter, position.offset), (0, u32::MAX));
        let marked = &store.annotations(id).unwrap()[0];
        assert_eq!((marked.start, marked.end, marked.color), (9, 9, 0));
        assert_eq!(store.books().unwrap().len(), 2);
    }
}
