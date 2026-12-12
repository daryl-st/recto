//! Books that were opened and where reading stopped.

use crate::Result;
use rusqlite::{Connection, OptionalExtension, Row, params};
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom};

/// A place in a book that survives any change of layout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Position {
    pub chapter: u32,
    /// UTF-16 code units into the chapter's normalized text.
    pub offset: u32,
    /// Text at the offset, to find it again if the normalizer changed.
    pub quote: String,
    pub normalizer: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredBook {
    pub id: i64,
    pub uri: String,
    pub title: String,
    pub author: String,
    pub position: Position,
    /// From 0 to 1.
    pub progress: f32,
    /// Milliseconds since 1970.
    pub opened_at: i64,
}

/// What identifies a file that is being opened.
#[derive(Debug, Clone, Default)]
pub struct Identity {
    pub fingerprint: String,
    pub identifier: Option<String>,
    pub title: String,
    pub author: String,
    /// Empty if the file can only be read this once. Its place is still kept,
    /// but it is not listed.
    pub uri: String,
}

pub struct Store {
    db: Connection,
}

/// Each entry upgrades the database by one version. Never edit a released one.
const MIGRATIONS: &[&str] = &["
    CREATE TABLE books (
        id          INTEGER PRIMARY KEY,
        fingerprint TEXT UNIQUE,
        identifier  TEXT,
        title       TEXT NOT NULL,
        author      TEXT NOT NULL,
        uri         TEXT NOT NULL,
        chapter     INTEGER NOT NULL DEFAULT 0,
        offset      INTEGER NOT NULL DEFAULT 0,
        quote       TEXT NOT NULL DEFAULT '',
        normalizer  INTEGER NOT NULL DEFAULT 0,
        progress    REAL NOT NULL DEFAULT 0,
        opened_at   INTEGER NOT NULL,
        moved_at    INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX books_uri ON books (uri);
"];

const COLUMNS: &str = "id, uri, title, author, chapter, offset, quote, normalizer, progress, opened_at";

fn read_book(row: &Row) -> rusqlite::Result<StoredBook> {
    Ok(StoredBook {
        id: row.get(0)?,
        uri: row.get(1)?,
        title: row.get(2)?,
        author: row.get(3)?,
        position: Position { chapter: row.get(4)?, offset: row.get(5)?, quote: row.get(6)?, normalizer: row.get(7)? },
        progress: row.get(8)?,
        opened_at: row.get(9)?,
    })
}

impl Store {
    pub fn open(path: &str) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    fn prepare(mut db: Connection) -> Result<Self> {
        // With a write-ahead log, NORMAL can lose the last page turn in a
        // power cut but never damages the database.
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        let version: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        for (i, migration) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let step = db.transaction()?;
            step.execute_batch(migration)?;
            step.pragma_update(None, "user_version", i as u32 + 1)?;
            step.commit()?;
        }
        Ok(Self { db })
    }

    /// Most recent first.
    pub fn books(&self) -> Result<Vec<StoredBook>> {
        let mut query =
            self.db.prepare(&format!("SELECT {COLUMNS} FROM books WHERE uri <> '' ORDER BY opened_at DESC, id DESC"))?;
        let books = query.query_map([], read_book)?.collect::<rusqlite::Result<_>>()?;
        Ok(books)
    }

    /// Finds the book a file belongs to, or adds it, and marks it as opened.
    pub fn record_open(&mut self, file: &Identity, now: i64) -> Result<StoredBook> {
        let tx = self.db.transaction()?;
        let find = |condition: &str, values: &[&dyn rusqlite::ToSql]| -> rusqlite::Result<Option<i64>> {
            tx.query_row(
                &format!("SELECT id FROM books WHERE {condition} ORDER BY opened_at DESC LIMIT 1"),
                values,
                |r| r.get(0),
            )
            .optional()
        };
        // The same content, wherever it is now.
        let mut id = find("fingerprint = ?1", &[&file.fingerprint])?;
        // The same file with changed content, or an entry from before
        // fingerprints existed.
        if id.is_none() && !file.uri.is_empty() {
            id = find("uri = ?1 AND (fingerprint IS NULL OR title = ?2)", &[&file.uri, &file.title])?;
        }
        // Another copy of the same book, for example with a new cover.
        if id.is_none()
            && let Some(identifier) = file.identifier.as_ref().filter(|i| i.len() >= 6)
        {
            id = find("identifier = ?1 AND title = ?2 AND author = ?3", &[identifier, &file.title, &file.author])?;
        }
        // A different book now lives at this address.
        tx.execute("UPDATE books SET uri = '' WHERE uri = ?1 AND id IS NOT ?2", params![file.uri, id])?;
        let id = match id {
            Some(id) => {
                tx.execute(
                    "UPDATE books SET fingerprint = ?2, identifier = ?3, title = ?4, author = ?5,
                     uri = iif(?6 = '', uri, ?6), opened_at = ?7
                     WHERE id = ?1",
                    params![id, file.fingerprint, file.identifier, file.title, file.author, file.uri, now],
                )?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO books (fingerprint, identifier, title, author, uri, opened_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![file.fingerprint, file.identifier, file.title, file.author, file.uri, now],
                )?;
                tx.last_insert_rowid()
            }
        };
        let book = tx.query_row(&format!("SELECT {COLUMNS} FROM books WHERE id = ?1"), [id], read_book)?;
        tx.commit()?;
        Ok(book)
    }

    pub fn save_position(&self, id: i64, position: &Position, progress: f32, now: i64) -> Result<()> {
        self.db.prepare_cached(
            "UPDATE books SET chapter = ?2, offset = ?3, quote = ?4, normalizer = ?5, progress = ?6, moved_at = ?7 WHERE id = ?1",
        )?
        .execute(params![id, position.chapter, position.offset, position.quote, position.normalizer, progress, now])?;
        Ok(())
    }

    /// Adds an entry from the prototype's library file, which had no
    /// fingerprints. Returns its new id.
    pub fn import(&self, book: &StoredBook) -> Result<i64> {
        let p = &book.position;
        self.db.execute(
            "INSERT INTO books (uri, title, author, chapter, offset, quote, normalizer, progress, opened_at, moved_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![book.uri, book.title, book.author, p.chapter, p.offset, p.quote, p.normalizer, book.progress, book.opened_at],
        )?;
        Ok(self.db.last_insert_rowid())
    }
}

/// Identifies a file by its size, start and end, so large books stay fast to
/// open. The end of an EPUB lists the checksum of every file inside it.
pub fn fingerprint(source: &mut (impl Read + Seek)) -> Result<String> {
    const SAMPLE: u64 = 64 * 1024;
    let length = source.seek(SeekFrom::End(0))?;
    let mut hash = Sha256::new();
    hash.update(length.to_le_bytes());
    let mut sample = Vec::with_capacity(2 * SAMPLE as usize);
    source.seek(SeekFrom::Start(0))?;
    source.by_ref().take(SAMPLE).read_to_end(&mut sample)?;
    source.seek(SeekFrom::Start(length.saturating_sub(SAMPLE).max(SAMPLE.min(length))))?;
    source.by_ref().take(SAMPLE).read_to_end(&mut sample)?;
    source.seek(SeekFrom::Start(0))?;
    hash.update(&sample);
    Ok(hash.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn store() -> Store {
        Store::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn file(fingerprint: &str, uri: &str, title: &str) -> Identity {
        Identity {
            fingerprint: fingerprint.into(),
            identifier: Some("isbn:123456".into()),
            title: title.into(),
            author: "A".into(),
            uri: uri.into(),
        }
    }

    fn at(offset: u32) -> Position {
        Position { chapter: 2, offset, quote: "q".into(), normalizer: 1 }
    }

    #[test]
    fn a_moved_file_keeps_its_place() {
        let mut store = store();
        let book = store.record_open(&file("f1", "a", "T"), 1).unwrap();
        store.save_position(book.id, &at(7), 0.5, 2).unwrap();
        let again = store.record_open(&file("f1", "b", "T"), 3).unwrap();
        assert_eq!((again.id, again.position.clone(), again.progress, again.uri.as_str()), (book.id, at(7), 0.5, "b"));
        assert_eq!(store.books().unwrap(), [again]);
    }

    #[test]
    fn edited_metadata_keeps_its_place() {
        let mut store = store();
        let book = store.record_open(&file("f1", "a", "T"), 1).unwrap();
        // Same address, then another address.
        assert_eq!(store.record_open(&file("f2", "a", "T"), 2).unwrap().id, book.id);
        assert_eq!(store.record_open(&file("f3", "c", "T"), 3).unwrap().id, book.id);
    }

    #[test]
    fn a_different_book_at_the_same_address_is_new() {
        let mut store = store();
        let book = store.record_open(&file("f1", "a", "T"), 1).unwrap();
        store.save_position(book.id, &at(7), 0.5, 2).unwrap();
        let other = store.record_open(&file("f2", "a", "Other"), 3).unwrap();
        assert_ne!(other.id, book.id);
        assert_eq!(other.position, Position::default());
        assert_eq!(store.books().unwrap().len(), 1);
        // The first one is remembered if it turns up elsewhere.
        assert_eq!(store.record_open(&file("f1", "z", "T"), 4).unwrap().position, at(7));
        assert_eq!(store.books().unwrap().len(), 2);
    }

    #[test]
    fn a_file_readable_once_keeps_its_place_unlisted() {
        let mut store = store();
        let once = store.record_open(&file("f1", "", "T"), 1).unwrap();
        store.save_position(once.id, &at(7), 0.5, 2).unwrap();
        assert!(store.books().unwrap().is_empty());
        assert_eq!(store.record_open(&file("f1", "a", "T"), 3).unwrap().position, at(7));
        // Opening it that way again must not lose the lasting address.
        assert_eq!(store.record_open(&file("f1", "", "T"), 4).unwrap().uri, "a");
        assert_ne!(store.record_open(&file("f9", "", "U"), 5).unwrap().id, once.id);
    }

    #[test]
    fn imported_entries_are_matched_by_address() {
        let mut store = store();
        let old = StoredBook {
            id: 0, uri: "a".into(), title: "Old title".into(), author: String::new(), position: at(9), progress: 0.1, opened_at: 5,
        };
        let id = store.import(&old).unwrap();
        let opened = store.record_open(&file("f1", "a", "T"), 6).unwrap();
        assert_eq!((opened.id, opened.position, opened.title.as_str()), (id, at(9), "T"));
    }

    #[test]
    fn data_survives_reopening() {
        let path = std::env::temp_dir().join(format!("recto-store-{}.db", std::process::id()));
        let path = path.to_str().unwrap();
        for round in 0..2 {
            let mut store = Store::open(path).unwrap();
            assert_eq!(store.books().unwrap().len(), round);
            store.record_open(&file("f1", "a", "T"), 1).unwrap();
        }
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{path}{suffix}"));
        }
    }

    #[test]
    fn fingerprints_notice_size_start_and_end() {
        let base = vec![1u8; 300_000];
        let print = |bytes: &[u8]| fingerprint(&mut Cursor::new(bytes.to_vec())).unwrap();
        let original = print(&base);
        for i in [0, 299_999] {
            let mut changed = base.clone();
            changed[i] = 2;
            assert_ne!(print(&changed), original);
        }
        assert_ne!(print(&base[..299_999]), original);
        assert_eq!(print(&base), original);
        print(b"");
        assert_ne!(print(&[1; 70_000]), print(&[[1u8; 65_536].as_slice(), &[2; 4_464]].concat()));
    }
}
