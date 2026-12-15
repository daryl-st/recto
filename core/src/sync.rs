//! Syncing through a folder that another app, such as Syncthing, keeps the
//! same on several devices. Each device writes only its own file and reads
//! everyone else's, so no file is ever changed in two places at once. The
//! format is described in docs/sync.md.
//!
//! Every file holds all that its device knows, not only what changed, so
//! merging the same file twice, or files in any order, gives the same result.
//! What changed last wins: the reading place by when it moved, finished by
//! when it was set, and each annotation by when it changed or was removed.

use crate::backup::{MAX_SIZE, PLACE, TIME, share, text, uid, whole};
use crate::{Error, Result, Store};
use rusqlite::{OptionalExtension, params};

const VERSION: i64 = 1;

/// What merging another device's file changed here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Merged {
    /// Books whose place or finished mark changed, or that are new.
    pub books: u32,
    /// Annotations that were added, changed or removed.
    pub annotations: u32,
}

impl Store {
    /// This device's file. `device` is its id, `name` what people call it.
    pub fn sync_file(&self, device: &str, name: &str, now: i64) -> Result<String> {
        Ok(self.db.query_row(
            "SELECT json_object('rectoSync', ?1, 'device', ?2, 'name', ?3, 'written', ?4, 'books', json((
                SELECT json_group_array(json_object(
                    'fingerprint', fingerprint, 'identifier', identifier, 'title', title, 'author', author,
                    'authorSort', author_sort, 'series', series, 'seriesIndex', series_index, 'format', format,
                    'chapter', chapter, 'offset', offset, 'quote', quote, 'normalizer', normalizer,
                    'progress', progress, 'moved', moved_at, 'opened', opened_at, 'added', added_at,
                    'finished', finished, 'finishedAt', finished_at,
                    'annotations', json((SELECT json_group_array(json_object(
                        'id', uid, 'chapter', chapter, 'start', start, 'end', end, 'quote', quote, 'normalizer', normalizer,
                        'color', color, 'note', note, 'section', section, 'progress', progress,
                        'created', created_at, 'changed', changed_at))
                        FROM annotations WHERE book_id = b.id AND uid IS NOT NULL)),
                    'removed', json((SELECT json_group_array(json_object('id', uid, 'at', removed_at))
                        FROM removed WHERE fingerprint = b.fingerprint))))
                FROM books b WHERE fingerprint IS NOT NULL AND (moved_at > 0 OR finished_at > 0
                    OR EXISTS (SELECT 1 FROM annotations WHERE book_id = b.id)
                    OR EXISTS (SELECT 1 FROM removed WHERE fingerprint = b.fingerprint)))))",
            params![VERSION, device, name, now],
            |r| r.get(0),
        )?)
    }

    /// Takes in another device's file, all of it or nothing.
    pub fn merge_sync(&mut self, file: &str) -> Result<Merged> {
        if file.len() > MAX_SIZE {
            return Err(Error::TooLarge);
        }
        let foreign = || Error::Malformed("not a Recto sync file".into());
        let tx = self.db.transaction()?;
        if !tx.query_row("SELECT json_valid(?1)", [file], |r| r.get::<_, bool>(0))? {
            return Err(foreign());
        }
        let (version, kind): (Option<i64>, Option<String>) = tx.query_row(
            "SELECT iif(json_type(?1, '$.rectoSync') = 'integer', json_extract(?1, '$.rectoSync'), NULL), json_type(?1, '$.books')",
            [file],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        match version {
            Some(VERSION) if kind.as_deref() == Some("array") => {}
            Some(v) if v > VERSION => return Err(Error::Unsupported),
            _ => return Err(foreign()),
        }
        let mut merged = Merged::default();
        {
            let mut entries = tx.prepare("SELECT value FROM json_each(?1, '$.books') WHERE type = 'object'")?;
            let mut find = tx.prepare("SELECT id FROM books WHERE fingerprint = ?1")?;
            let mut add_book = tx.prepare(&add_book())?;
            let mut move_book = tx.prepare(&move_book())?;
            let mut forget = tx.prepare(&forget())?;
            let mut remember = tx.prepare(&remember())?;
            let mut add_annotations = tx.prepare(&add_annotations())?;
            let mut rows = entries.query([file])?;
            while let Some(row) = rows.next()? {
                let entry: String = row.get(0)?;
                let fingerprint: String = tx.query_row(&format!("SELECT {}", text("?1", "fingerprint")), [&entry], |r| r.get(0))?;
                if fingerprint.is_empty() {
                    continue;
                }
                let found = find.query_row([&fingerprint], |r| r.get::<_, i64>(0)).optional()?;
                let book = match found {
                    Some(id) => {
                        if move_book.execute(params![entry, id])? > 0 {
                            merged.books += 1;
                        }
                        id
                    }
                    None => {
                        merged.books += 1;
                        add_book.query_row([&entry], |r| r.get(0))?
                    }
                };
                merged.annotations += forget.execute(params![entry, book])? as u32;
                remember.execute(params![entry, fingerprint])?;
                merged.annotations += add_annotations.execute(params![entry, book])? as u32;
            }
        }
        tx.commit()?;
        Ok(merged)
    }
}

fn add_book() -> String {
    let number = |key, max| whole("?1", key, max);
    let words = |key| text("?1", key);
    format!(
        "INSERT INTO books (fingerprint, identifier, title, author, author_sort, series, series_index, format,
            chapter, offset, quote, normalizer, progress, finished, finished_at, opened_at, moved_at, added_at)
         VALUES ({fingerprint}, nullif({identifier}, ''), {title}, {author}, {author_sort}, {series},
            CAST(json_extract(?1, '$.seriesIndex') AS REAL), {format}, {chapter}, {offset}, {quote}, {normalizer},
            {progress}, {finished}, {finished_at}, {opened}, {moved}, {added})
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
        finished_at = number("finishedAt", TIME),
        opened = number("opened", TIME),
        moved = number("moved", TIME),
        added = number("added", TIME),
    )
}

/// Takes the other place if it is later, and the other finished mark if it
/// was set later. Changes nothing, and counts nothing, otherwise.
fn move_book() -> String {
    let number = |key, max| whole("?1", key, max);
    let words = |key| text("?1", key);
    let moved = number("moved", TIME);
    let finished_at = number("finishedAt", TIME);
    format!(
        "UPDATE books SET
            chapter = iif({moved} > moved_at, {chapter}, chapter),
            offset = iif({moved} > moved_at, {offset}, offset),
            quote = iif({moved} > moved_at, {quote}, quote),
            normalizer = iif({moved} > moved_at, {normalizer}, normalizer),
            progress = iif({moved} > moved_at, {progress}, progress),
            moved_at = max(moved_at, {moved}),
            opened_at = max(opened_at, {opened}),
            finished = iif({finished_at} > finished_at, {finished}, finished),
            finished_at = max(finished_at, {finished_at})
         WHERE id = ?2 AND ({moved} > moved_at OR {finished_at} > finished_at)",
        chapter = number("chapter", PLACE),
        offset = number("offset", PLACE),
        quote = words("quote"),
        normalizer = number("normalizer", PLACE),
        progress = share("?1", "progress"),
        opened = number("opened", TIME),
        finished = number("finished", 1),
    )
}

/// Removes annotations that were removed over there after they last changed
/// here.
fn forget() -> String {
    let at = whole("j.value", "at", TIME);
    let id = uid("j.value");
    format!(
        "DELETE FROM annotations WHERE book_id = ?2 AND EXISTS (SELECT 1 FROM json_each(?1, '$.removed') j
            WHERE j.type = 'object' AND {id} = annotations.uid AND {at} >= annotations.changed_at)"
    )
}

/// Remembers what was removed, so that it is not added again from a file
/// that has not heard of it yet.
fn remember() -> String {
    let at = whole("j.value", "at", TIME);
    let id = uid("j.value");
    format!(
        "INSERT INTO removed (uid, fingerprint, removed_at)
         SELECT {id}, ?2, max({at}) FROM json_each(?1, '$.removed') j WHERE j.type = 'object' AND {id} <> '' GROUP BY 1
         ON CONFLICT (uid) DO UPDATE SET removed_at = max(removed_at, excluded.removed_at)"
    )
}

/// Adds annotations that are new here, and takes changes made later there.
fn add_annotations() -> String {
    let number = |key, max| whole("j.value", key, max);
    let words = |key| text("j.value", key);
    let id = uid("j.value");
    let changed = number("changed", TIME);
    format!(
        "INSERT INTO annotations
            (book_id, chapter, start, end, quote, normalizer, color, note, section, progress, created_at, uid, changed_at)
         SELECT ?2, {chapter}, {start}, max({start}, {end}), {quote}, {normalizer}, {color}, {note}, {section},
            {progress}, {created}, {id}, {changed}
         FROM json_each(?1, '$.annotations') j WHERE j.type = 'object' AND {id} <> ''
            AND NOT EXISTS (SELECT 1 FROM removed r WHERE r.uid = {id} AND r.removed_at >= {changed})
         ON CONFLICT (uid) DO UPDATE SET chapter = excluded.chapter, start = excluded.start, end = excluded.end,
            quote = excluded.quote, normalizer = excluded.normalizer, color = excluded.color, note = excluded.note,
            section = excluded.section, progress = excluded.progress, changed_at = excluded.changed_at
         WHERE excluded.changed_at > annotations.changed_at AND annotations.book_id = excluded.book_id",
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
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Annotation, Identity, Position};

    fn book(fingerprint: &str) -> Identity {
        Identity { fingerprint: fingerprint.into(), title: "A book".into(), ..Default::default() }
    }

    fn at(offset: u32) -> Position {
        Position { chapter: 1, offset, quote: "q".into(), normalizer: 2 }
    }

    fn device() -> (Store, i64) {
        let mut store = Store::open(":memory:").unwrap();
        let (id, _) = store.record_open(&book("f1"), "a", 10).unwrap();
        (store, id)
    }

    fn mark(book: i64, start: u32, note: &str) -> Annotation {
        Annotation { book, chapter: 1, start, end: start + 4, quote: "text".into(), note: note.into(), created_at: 5, ..Default::default() }
    }

    fn sync(from: &Store, to: &mut Store) -> Merged {
        to.merge_sync(&from.sync_file("d", "Phone", 1).unwrap()).unwrap()
    }

    #[test]
    fn a_new_device_gets_everything() {
        let (phone, id) = device();
        phone.save_position(id, &at(40), 0.3, 20).unwrap();
        phone.save_annotation(&mark(id, 3, "mine")).unwrap();
        let mut tablet = Store::open(":memory:").unwrap();
        assert_eq!(sync(&phone, &mut tablet), Merged { books: 1, annotations: 1 });
        // Twice changes nothing.
        assert_eq!(sync(&phone, &mut tablet), Merged::default());
        let (there, position) = tablet.record_open(&book("f1"), "b", 30).unwrap();
        assert_eq!(position, at(40));
        let marks = tablet.annotations(there).unwrap();
        assert_eq!((marks[0].note.as_str(), &marks[0].uid), ("mine", &phone.annotations(id).unwrap()[0].uid));
    }

    #[test]
    fn the_latest_change_wins_both_ways() {
        let (mut phone, a) = device();
        let (mut tablet, b) = device();
        phone.save_annotation(&mark(a, 3, "first")).unwrap();
        sync(&phone, &mut tablet);
        // The tablet reads on and changes the note; the phone removes another.
        tablet.save_position(b, &at(90), 0.6, 50).unwrap();
        let mut changed = tablet.annotations(b).unwrap().remove(0);
        changed.note = "second".into();
        std::thread::sleep(std::time::Duration::from_millis(5));
        tablet.save_annotation(&changed).unwrap();
        let other = phone.save_annotation(&mark(a, 20, "gone")).unwrap();
        sync(&phone, &mut tablet);
        phone.remove_annotation(other).unwrap();
        phone.save_position(a, &at(10), 0.1, 40).unwrap();
        for _ in 0..2 {
            sync(&tablet, &mut phone);
            sync(&phone, &mut tablet);
        }
        for (store, id) in [(&mut phone, a), (&mut tablet, b)] {
            let notes: Vec<_> = store.annotations(id).unwrap().into_iter().map(|m| m.note).collect();
            assert_eq!(notes, ["second"]);
            assert_eq!(store.record_open(&book("f1"), "x", 99).unwrap().1, at(90));
        }
    }

    #[test]
    fn finished_follows_when_it_was_set() {
        let (phone, a) = device();
        let (mut tablet, b) = device();
        phone.set_finished(a, true).unwrap();
        sync(&phone, &mut tablet);
        assert!(tablet.books().unwrap().iter().any(|x| x.id == b && x.finished));
        std::thread::sleep(std::time::Duration::from_millis(5));
        tablet.set_finished(b, false).unwrap();
        let mut phone = phone;
        sync(&tablet, &mut phone);
        assert!(!phone.books().unwrap()[0].finished);
    }

    #[test]
    fn strange_files_do_no_harm() {
        let (mut store, id) = device();
        store.save_annotation(&mark(id, 3, "kept")).unwrap();
        for text in ["", "[]", "{}", "{\"recto\":1,\"books\":[]}", "{\"rectoSync\":1,\"books\":{}}"] {
            assert!(matches!(store.merge_sync(text), Err(Error::Malformed(_))), "{text}");
        }
        assert!(matches!(store.merge_sync("{\"rectoSync\":9,\"books\":[]}"), Err(Error::Unsupported)));
        let odd = "{\"rectoSync\":1,\"books\":[1,{},{\"fingerprint\":\"f1\",\"moved\":-3,\"removed\":[{\"id\":\"x\"},{\"id\":\"' OR 1\",\"at\":1e30}],
            \"annotations\":[{\"id\":\"abcdef0123\",\"start\":9,\"end\":2},{\"start\":1},null]}]}";
        assert_eq!(store.merge_sync(odd).unwrap(), Merged { books: 0, annotations: 1 });
        let notes: Vec<_> = store.annotations(id).unwrap().into_iter().map(|m| (m.note, m.start, m.end)).collect();
        assert_eq!(notes, [(String::new(), 9, 9), ("kept".to_string(), 3, 7)]);
    }
}
