//! The library: books, the files they were found in, and collections.
//!
//! A book is the thing being read. It keeps its place however often its file
//! is moved, copied or replaced, so files are stored apart from books.

use crate::scan::{FormatName, Scan};
use crate::{Result, epub::title_from_name};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom};

/// Reading this far counts as finished. The last page reads as 1.
const FINISHED: f32 = 0.995;
/// The present moment in milliseconds since 1970, in SQL.
pub(crate) const NOW: &str = "CAST(unixepoch('subsec') * 1000 AS INTEGER)";
/// A new random id of 32 hexadecimal digits, in SQL.
pub(crate) const NEW_UID: &str = "lower(hex(randomblob(16)))";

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

/// A book as the library shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ShelfBook {
    pub id: i64,
    pub uri: String,
    pub title: String,
    pub author: String,
    /// The author as it should be sorted.
    pub author_sort: String,
    /// Empty if there is none.
    pub series: String,
    pub series_index: Option<f32>,
    /// Empty until the file was looked at.
    pub format: String,
    /// From 0 to 1.
    pub progress: f32,
    pub finished: bool,
    /// Milliseconds since 1970, or 0 if it was never opened.
    pub opened_at: i64,
    pub added_at: i64,
    /// Found in a library folder, rather than picked by hand.
    pub in_folder: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub id: i64,
    pub uri: String,
    pub name: String,
    /// 0 until it was scanned completely once.
    pub scanned_at: i64,
    pub books: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub books: Vec<i64>,
}

/// A file listed in a folder.
#[derive(Debug, Clone)]
pub struct FoundFile {
    pub uri: String,
    pub name: String,
    pub size: i64,
    pub modified: i64,
}

/// A file whose metadata is not known yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingFile {
    pub uri: String,
    pub name: String,
}

/// What identifies a file and describes the book in it.
#[derive(Debug, Clone, Default)]
pub struct Identity {
    pub fingerprint: String,
    pub identifier: Option<String>,
    pub title: String,
    pub author: String,
    pub author_sort: String,
    pub series: String,
    pub series_index: Option<f32>,
    pub format: String,
}

impl Identity {
    pub fn new(fingerprint: &str, format: FormatName, metadata: &crate::Metadata) -> Self {
        Self {
            fingerprint: fingerprint.to_owned(),
            identifier: metadata.identifier.clone(),
            title: metadata.title.clone(),
            author: metadata.authors.join(", "),
            author_sort: metadata.author_sort.clone(),
            series: metadata.series.clone().unwrap_or_default(),
            series_index: metadata.series_index,
            format: format.as_str().to_owned(),
        }
    }
}

impl From<&Scan> for Identity {
    fn from(scan: &Scan) -> Self {
        Self::new(&scan.fingerprint, scan.format, &scan.metadata)
    }
}

pub struct Store {
    pub(crate) db: Connection,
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
", "
    CREATE TABLE folders (
        id          INTEGER PRIMARY KEY,
        uri         TEXT NOT NULL UNIQUE,
        name        TEXT NOT NULL,
        scanned_at  INTEGER NOT NULL DEFAULT 0
    );
    -- Where books were found. folder_id is null for files picked by hand,
    -- seen is the scan that last found the file.
    CREATE TABLE files (
        uri         TEXT PRIMARY KEY,
        book_id     INTEGER NOT NULL REFERENCES books (id) ON DELETE CASCADE,
        folder_id   INTEGER REFERENCES folders (id) ON DELETE CASCADE,
        name        TEXT NOT NULL DEFAULT '',
        size        INTEGER NOT NULL DEFAULT -1,
        modified    INTEGER NOT NULL DEFAULT -1,
        seen        INTEGER NOT NULL DEFAULT 0,
        pending     INTEGER NOT NULL DEFAULT 0
    ) WITHOUT ROWID;
    CREATE INDEX files_book ON files (book_id);
    CREATE INDEX files_folder ON files (folder_id);
    CREATE INDEX files_pending ON files (pending) WHERE pending;
    INSERT OR IGNORE INTO files (uri, book_id, pending)
        SELECT uri, id, 1 FROM books WHERE uri <> '' ORDER BY opened_at DESC;
    DROP INDEX books_uri;
    ALTER TABLE books DROP COLUMN uri;

    ALTER TABLE books ADD COLUMN author_sort TEXT NOT NULL DEFAULT '';
    ALTER TABLE books ADD COLUMN series TEXT NOT NULL DEFAULT '';
    ALTER TABLE books ADD COLUMN series_index REAL;
    ALTER TABLE books ADD COLUMN format TEXT NOT NULL DEFAULT '';
    ALTER TABLE books ADD COLUMN finished INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE books ADD COLUMN added_at INTEGER NOT NULL DEFAULT 0;
    UPDATE books SET added_at = opened_at, finished = progress >= 0.995;
    CREATE INDEX books_identifier ON books (identifier);

    CREATE TABLE collections (
        id          INTEGER PRIMARY KEY,
        name        TEXT NOT NULL UNIQUE COLLATE NOCASE
    );
    CREATE TABLE collection_books (
        collection_id INTEGER NOT NULL REFERENCES collections (id) ON DELETE CASCADE,
        book_id       INTEGER NOT NULL REFERENCES books (id) ON DELETE CASCADE,
        PRIMARY KEY (collection_id, book_id)
    ) WITHOUT ROWID;
    CREATE INDEX collection_books_book ON collection_books (book_id);
", "
    -- Bookmarks, highlights and notes. A bookmark has start = end.
    CREATE TABLE annotations (
        id          INTEGER PRIMARY KEY,
        book_id     INTEGER NOT NULL REFERENCES books (id) ON DELETE CASCADE,
        chapter     INTEGER NOT NULL,
        start       INTEGER NOT NULL,
        end         INTEGER NOT NULL,
        quote       TEXT NOT NULL,
        normalizer  INTEGER NOT NULL,
        color       INTEGER NOT NULL DEFAULT 0,
        note        TEXT NOT NULL DEFAULT '',
        section     TEXT NOT NULL DEFAULT '',
        progress    REAL NOT NULL DEFAULT 0,
        created_at  INTEGER NOT NULL
    );
    CREATE INDEX annotations_book ON annotations (book_id, chapter, start);
", "
    -- How one book should look, if not like the others.
    ALTER TABLE books ADD COLUMN style TEXT NOT NULL DEFAULT '';
    CREATE TABLE reading (
        book_id     INTEGER NOT NULL REFERENCES books (id) ON DELETE CASCADE,
        day         INTEGER NOT NULL,
        seconds     INTEGER NOT NULL,
        PRIMARY KEY (book_id, day)
    ) WITHOUT ROWID;
", "
    -- For syncing: every annotation has an id of its own and the moment it
    -- last changed, and a removed one leaves its id behind.
    ALTER TABLE annotations ADD COLUMN uid TEXT;
    ALTER TABLE annotations ADD COLUMN changed_at INTEGER NOT NULL DEFAULT 0;
    UPDATE annotations SET uid = lower(hex(randomblob(16))), changed_at = created_at;
    CREATE UNIQUE INDEX annotations_uid ON annotations (uid);
    CREATE TABLE removed (
        uid         TEXT PRIMARY KEY,
        fingerprint TEXT NOT NULL,
        removed_at  INTEGER NOT NULL
    ) WITHOUT ROWID;
    CREATE INDEX removed_fingerprint ON removed (fingerprint);
    -- When finished last changed.
    ALTER TABLE books ADD COLUMN finished_at INTEGER NOT NULL DEFAULT 0;
", "
    -- For reading speed: words read while reading steadily, and the seconds
    -- they took. Skimming and jumping count in seconds only.
    ALTER TABLE reading ADD COLUMN words INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE reading ADD COLUMN word_seconds INTEGER NOT NULL DEFAULT 0;
    -- Books finished before the moment was kept: the last time they were read.
    UPDATE books SET finished_at = max(moved_at, opened_at) WHERE finished AND finished_at = 0;
    -- Passwords of locked PDFs. They stay on this phone: never in a backup or
    -- a sync file.
    CREATE TABLE passwords (
        fingerprint TEXT PRIMARY KEY,
        password    TEXT NOT NULL
    ) WITHOUT ROWID;
", "
    -- Chinese and Japanese are read in characters, not spaced words, so their
    -- speed is kept apart.
    ALTER TABLE reading ADD COLUMN chars INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE reading ADD COLUMN char_seconds INTEGER NOT NULL DEFAULT 0;
"];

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
        db.pragma_update(None, "foreign_keys", true)?;
        Ok(Self { db })
    }

    /// Every book that has a file, most recently read first, then newest.
    pub fn books(&self) -> Result<Vec<ShelfBook>> {
        // With several files, prefer one a scan has seen. SQLite takes the
        // other columns from the row that has the max().
        let mut query = self.db.prepare(
            "SELECT b.id, f.uri, b.title, b.author, b.author_sort, b.series, b.series_index, b.format,
                    b.progress, b.finished, b.opened_at, b.added_at, f.folder_id IS NOT NULL, max(f.seen)
             FROM books b JOIN files f ON f.book_id = b.id
             GROUP BY b.id ORDER BY b.opened_at DESC, b.added_at DESC, b.id DESC",
        )?;
        let books = query
            .query_map([], |r| {
                Ok(ShelfBook {
                    id: r.get(0)?,
                    uri: r.get(1)?,
                    title: r.get(2)?,
                    author: r.get(3)?,
                    author_sort: r.get(4)?,
                    series: r.get(5)?,
                    series_index: r.get(6)?,
                    format: r.get(7)?,
                    progress: r.get(8)?,
                    finished: r.get(9)?,
                    opened_at: r.get(10)?,
                    added_at: r.get(11)?,
                    in_folder: r.get(12)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(books)
    }

    /// Other places to look when a book's file cannot be opened.
    pub fn files(&self, book: i64) -> Result<Vec<String>> {
        let mut query = self.db.prepare("SELECT uri FROM files WHERE book_id = ?1 ORDER BY seen DESC")?;
        let files = query.query_map([book], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(files)
    }

    /// Finds the book an opened file belongs to, or adds it, and marks it as
    /// opened. `uri` is empty if the file can only be read this once: its
    /// place is kept, but it is not listed.
    pub fn record_open(&mut self, file: &Identity, uri: &str, now: i64) -> Result<(i64, Position)> {
        let tx = self.db.transaction()?;
        let id = identify(&tx, file, uri, now)?;
        tx.execute("UPDATE books SET opened_at = ?2 WHERE id = ?1", params![id, now])?;
        if !uri.is_empty() {
            // A file picked again after it moved replaces the old address.
            tx.execute("DELETE FROM files WHERE book_id = ?1 AND folder_id IS NULL AND uri <> ?2", params![id, uri])?;
        }
        let position = tx.query_row(
            "SELECT chapter, offset, quote, normalizer FROM books WHERE id = ?1",
            [id],
            |r: &Row| Ok(Position { chapter: r.get(0)?, offset: r.get(1)?, quote: r.get(2)?, normalizer: r.get(3)? }),
        )?;
        tx.commit()?;
        Ok((id, position))
    }

    /// The book with this fingerprint, where reading is in it and how far
    /// that is, without counting as opening it.
    pub fn known(&self, fingerprint: &str) -> Result<Option<(i64, Position, f32)>> {
        let mut query = self.db.prepare_cached("SELECT id, chapter, offset, quote, normalizer, progress FROM books WHERE fingerprint = ?1")?;
        let known = query.query_row([fingerprint], |r: &Row| {
            Ok((r.get(0)?, Position { chapter: r.get(1)?, offset: r.get(2)?, quote: r.get(3)?, normalizer: r.get(4)? }, r.get(5)?))
        });
        Ok(known.optional()?)
    }

    pub fn save_position(&self, id: i64, position: &Position, progress: f32, now: i64) -> Result<()> {
        // Going back to the start of a finished book means reading it again.
        self.db
            .prepare_cached(
                "UPDATE books SET chapter = ?2, offset = ?3, quote = ?4, normalizer = ?5, progress = ?6, moved_at = ?7,
                 finished = CASE WHEN ?6 >= ?8 THEN 1 WHEN ?6 < 0.05 THEN 0 ELSE finished END,
                 finished_at = iif((CASE WHEN ?6 >= ?8 THEN 1 WHEN ?6 < 0.05 THEN 0 ELSE finished END) <> finished, ?7, finished_at)
                 WHERE id = ?1",
            )?
            .execute(params![
                id, position.chapter, position.offset, position.quote, position.normalizer, progress, now, FINISHED
            ])?;
        Ok(())
    }

    pub fn set_finished(&self, id: i64, finished: bool) -> Result<()> {
        self.db.execute(
            &format!("UPDATE books SET finished = ?2, finished_at = {NOW} WHERE id = ?1 AND finished <> ?2"),
            params![id, finished],
        )?;
        Ok(())
    }

    /// Takes a book that was picked by hand off the shelf. Its place is kept
    /// in case it is opened again. Returns its addresses.
    pub fn forget(&mut self, id: i64) -> Result<Vec<String>> {
        let tx = self.db.transaction()?;
        let files = tx
            .prepare("DELETE FROM files WHERE book_id = ?1 AND folder_id IS NULL RETURNING uri")?
            .query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        tx.commit()?;
        Ok(files)
    }

    pub fn folders(&self) -> Result<Vec<Folder>> {
        let mut query = self.db.prepare(
            "SELECT id, uri, name, scanned_at, (SELECT count(DISTINCT book_id) FROM files WHERE folder_id = folders.id)
             FROM folders ORDER BY name COLLATE NOCASE, id",
        )?;
        let folders = query
            .query_map([], |r| {
                Ok(Folder { id: r.get(0)?, uri: r.get(1)?, name: r.get(2)?, scanned_at: r.get(3)?, books: r.get(4)? })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(folders)
    }

    pub fn add_folder(&self, uri: &str, name: &str) -> Result<i64> {
        Ok(self.db.query_row(
            "INSERT INTO folders (uri, name) VALUES (?1, ?2) ON CONFLICT (uri) DO UPDATE SET name = ?2 RETURNING id",
            [uri, name],
            |r| r.get(0),
        )?)
    }

    /// Returns the ids of books that are gone for good.
    pub fn remove_folder(&mut self, id: i64) -> Result<Vec<i64>> {
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM folders WHERE id = ?1", [id])?;
        let gone = clean_up(&tx)?;
        tx.commit()?;
        Ok(gone)
    }

    /// Lists files found by scan number `scan`, which must be higher than any
    /// before. New ones appear on the shelf under their file name. Files that
    /// are not books are skipped. Returns how many are new or changed.
    pub fn add_files(&mut self, folder: i64, scan: i64, files: &[FoundFile]) -> Result<u32> {
        let tx = self.db.transaction()?;
        let mut changed = 0;
        {
            let mut known = tx.prepare(
                "UPDATE files SET seen = ?2, name = ?3, size = ?4, modified = ?5,
                 pending = pending OR size <> ?4 OR modified <> ?5 WHERE uri = ?1 RETURNING pending",
            )?;
            let mut add_book =
                tx.prepare("INSERT INTO books (title, author, format, opened_at, added_at) VALUES (?1, '', ?2, 0, ?3)")?;
            let mut add_file = tx.prepare(
                "INSERT INTO files (uri, book_id, folder_id, name, size, modified, seen, pending)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1)",
            )?;
            for file in files {
                let Some(format) = FormatName::from_name(&file.name) else { continue };
                let pending: Option<bool> = known
                    .query_row(params![file.uri, scan, file.name, file.size, file.modified], |r| r.get(0))
                    .optional()?;
                if pending.is_none() {
                    // The file's date says more than the date of the first scan.
                    let added = if file.modified > 0 { file.modified.min(scan) } else { scan };
                    add_book.execute(params![title_from_name(&file.name), format.as_str(), added])?;
                    let book = tx.last_insert_rowid();
                    add_file.execute(params![file.uri, book, folder, file.name, file.size, file.modified, scan])?;
                }
                changed += u32::from(pending != Some(false));
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Call only after the whole folder was listed: drops files that scan
    /// `scan` did not find. Their books may turn up at a pending address, so
    /// call `drop_lost` once nothing is pending.
    pub fn finish_scan(&mut self, folder: i64, scan: i64) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM files WHERE folder_id = ?1 AND seen <> ?2", [folder, scan])?;
        tx.execute("UPDATE folders SET scanned_at = ?2 WHERE id = ?1", [folder, scan])?;
        tx.commit()?;
        Ok(())
    }

    /// Deletes books that lost their file and were never used. Returns their
    /// ids, which may be given to other books from now on.
    pub fn drop_lost(&mut self) -> Result<Vec<i64>> {
        let tx = self.db.transaction()?;
        let gone = clean_up(&tx)?;
        tx.commit()?;
        Ok(gone)
    }

    /// Files to look into. Returns the same ones until `index` or `skip`.
    pub fn pending(&self) -> Result<Vec<PendingFile>> {
        let mut query = self.db.prepare("SELECT uri, name FROM files WHERE pending ORDER BY modified DESC")?;
        let files = query
            .query_map([], |r| Ok(PendingFile { uri: r.get(0)?, name: r.get(1)? }))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(files)
    }

    /// Every book whose content is known, as fingerprint and id, most
    /// recently read first.
    pub fn fingerprints(&self) -> Result<Vec<(String, i64)>> {
        let mut query = self.db.prepare(
            "SELECT fingerprint, id FROM books b WHERE fingerprint IS NOT NULL
             AND EXISTS (SELECT 1 FROM files WHERE book_id = b.id) ORDER BY opened_at DESC, added_at DESC, id DESC",
        )?;
        let known = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(known)
    }

    /// Saves what a scan found out about a file. Returns the id of its book,
    /// or none if the file is no longer in the library.
    pub fn index(&mut self, uri: &str, file: &Identity, now: i64) -> Result<Option<i64>> {
        let tx = self.db.transaction()?;
        let known = tx.query_row("SELECT 1 FROM files WHERE uri = ?1", [uri], |_| Ok(())).optional()?;
        if known.is_none() {
            return Ok(None);
        }
        let id = identify(&tx, file, uri, now)?;
        tx.commit()?;
        Ok(Some(id))
    }

    /// Leaves an unreadable file under its file name until it changes.
    pub fn skip(&self, uri: &str) -> Result<()> {
        self.db.execute("UPDATE files SET pending = 0 WHERE uri = ?1", [uri])?;
        Ok(())
    }

    pub fn collections(&self) -> Result<Vec<Collection>> {
        let mut collections: Vec<Collection> = self
            .db
            .prepare("SELECT id, name FROM collections ORDER BY name COLLATE NOCASE")?
            .query_map([], |r| Ok(Collection { id: r.get(0)?, name: r.get(1)?, books: Vec::new() }))?
            .collect::<rusqlite::Result<_>>()?;
        let mut query = self.db.prepare("SELECT book_id FROM collection_books WHERE collection_id = ?1")?;
        for collection in &mut collections {
            collection.books = query.query_map([collection.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        }
        Ok(collections)
    }

    /// Returns the existing collection if the name is taken.
    pub fn add_collection(&self, name: &str) -> Result<i64> {
        Ok(self.db.query_row(
            "INSERT INTO collections (name) VALUES (?1) ON CONFLICT (name) DO UPDATE SET name = name RETURNING id",
            [name.trim()],
            |r| r.get(0),
        )?)
    }

    /// Books stay on the shelf.
    pub fn remove_collection(&self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM collections WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn set_in_collection(&self, collection: i64, book: i64, member: bool) -> Result<()> {
        let change = if member {
            "INSERT OR IGNORE INTO collection_books (collection_id, book_id) VALUES (?1, ?2)"
        } else {
            "DELETE FROM collection_books WHERE collection_id = ?1 AND book_id = ?2"
        };
        self.db.execute(change, [collection, book])?;
        Ok(())
    }
}

/// Finds or adds the book that a file contains, updates its details and
/// points `uri` at it.
fn identify(tx: &Transaction, file: &Identity, uri: &str, now: i64) -> Result<i64> {
    let find = |condition: &str, values: &[&dyn rusqlite::ToSql]| -> rusqlite::Result<Option<i64>> {
        tx.query_row(
            &format!("SELECT id FROM books WHERE {condition} ORDER BY opened_at DESC LIMIT 1"),
            values,
            |r| r.get(0),
        )
        .optional()
    };
    let current: Option<(i64, bool)> = tx
        .query_row(
            "SELECT b.id, b.fingerprint IS NULL OR b.title = ?2 FROM files f JOIN books b ON b.id = f.book_id WHERE f.uri = ?1",
            [uri, &file.title],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    // The same content, wherever it is now.
    let mut id = find("fingerprint = ?1", &[&file.fingerprint])?;
    // The same book with other content, such as a new cover, replacing one
    // whose file is gone. While a folder has both files, they stay apart.
    if id.is_none()
        && let Some(identifier) = file.identifier.as_ref().filter(|i| i.len() >= 6)
    {
        id = find(
            "identifier = ?1 AND title = ?2 AND author = ?3 AND NOT EXISTS
             (SELECT 1 FROM files WHERE book_id = books.id AND folder_id IS NOT NULL AND uri <> ?4)",
            &[identifier, &file.title, &file.author, &uri],
        )?;
    }
    // The same file with changed content, or one that was not read before.
    let id = match id.or(current.filter(|c| c.1).map(|c| c.0)) {
        Some(id) => id,
        None => {
            tx.execute("INSERT INTO books (title, author, opened_at, added_at) VALUES ('', '', 0, ?1)", [now])?;
            tx.last_insert_rowid()
        }
    };
    // An empty title means the name was not known; keep what is there.
    tx.prepare_cached(
        "UPDATE books SET fingerprint = ?2, identifier = ?3, title = iif(?4 = '', title, ?4), author = ?5,
         author_sort = ?6, series = ?7, series_index = ?8, format = ?9 WHERE id = ?1",
    )?
    .execute(params![
        id, file.fingerprint, file.identifier, file.title, file.author, file.author_sort, file.series, file.series_index,
        file.format
    ])?;
    if !uri.is_empty() {
        tx.prepare_cached(
            "INSERT INTO files (uri, book_id) VALUES (?1, ?2) ON CONFLICT (uri) DO UPDATE SET book_id = ?2, pending = 0",
        )?
        .execute(params![uri, id])?;
    }
    // The entry that stood in for this file until now is not needed if it
    // turned out to be a known book.
    if let Some((old, _)) = current.filter(|c| c.0 != id) {
        let spare = "SELECT 1 FROM books WHERE id = ?1 AND fingerprint IS NULL AND opened_at = 0
                     AND NOT EXISTS (SELECT 1 FROM files WHERE book_id = ?1)";
        if tx.query_row(spare, [old], |_| Ok(())).optional()?.is_some() {
            tx.execute("UPDATE OR IGNORE collection_books SET book_id = ?2 WHERE book_id = ?1", [old, id])?;
            tx.execute("DELETE FROM books WHERE id = ?1", [old])?;
        }
    }
    Ok(id)
}

/// Deletes books without a file that hold nothing worth keeping.
fn clean_up(tx: &Transaction) -> Result<Vec<i64>> {
    let gone = tx
        .prepare(
            "DELETE FROM books WHERE opened_at = 0 AND NOT finished
             AND NOT EXISTS (SELECT 1 FROM files WHERE book_id = books.id)
             AND NOT EXISTS (SELECT 1 FROM annotations WHERE book_id = books.id)
             AND NOT EXISTS (SELECT 1 FROM collection_books WHERE book_id = books.id) RETURNING id",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(gone)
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
    use crate::{Annotation, Error};
    use std::io::Cursor;

    fn store() -> Store {
        Store::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn file(fingerprint: &str, title: &str) -> Identity {
        Identity {
            fingerprint: fingerprint.into(),
            identifier: Some("isbn:123456".into()),
            title: title.into(),
            author: "A".into(),
            ..Default::default()
        }
    }

    fn at(offset: u32) -> Position {
        Position { chapter: 2, offset, quote: "q".into(), normalizer: 1 }
    }

    /// A phone with no room left: every write fails with an error and
    /// nothing is lost or damaged, and all works again once there is room.
    #[test]
    fn survives_a_full_disk() {
        let path = std::env::temp_dir().join(format!("recto-full-{}.db", std::process::id()));
        let path = path.to_str().unwrap().to_owned();
        let mut store = Store::open(&path).unwrap();
        let (id, _) = store.record_open(&file("f1", "Kept"), "a", 10).unwrap();
        store.save_position(id, &at(7), 0.5, 20).unwrap();
        let pages: i64 = store.db.pragma_query_value(None, "page_count", |r| r.get(0)).unwrap();
        store.db.pragma_update(None, "max_page_count", pages).unwrap();
        let big = "x".repeat(200_000);
        let mut failed = 0;
        for i in 0..20 {
            let note = Annotation { book: id, start: i, end: i + 1, quote: big.clone(), note: big.clone(), created_at: 30, ..Default::default() };
            failed += usize::from(matches!(store.save_annotation(&note), Err(Error::Storage(_))));
        }
        assert!(failed > 0);
        let _ = store.record_open(&file("f2", &big), "b", 40);
        let _ = store.add_reading(id, 100, 60, &crate::Steady { words: 10, word_seconds: 10, ..Default::default() });
        let _ = store.backup("{}", 50);
        // What was there is still there, and the file is whole.
        let check: String = store.db.pragma_query_value(None, "integrity_check", |r| r.get(0)).unwrap();
        assert_eq!(check, "ok");
        assert_eq!(store.books().unwrap().iter().find(|b| b.id == id).unwrap().title, "Kept");
        drop(store);
        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.record_open(&file("f1", "Kept"), "a", 60).unwrap().1, at(7));
        store.save_position(id, &at(9), 0.6, 70).unwrap();
        drop(store);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{path}{suffix}"));
        }
    }

    fn found(names: &[&str]) -> Vec<FoundFile> {
        names.iter().map(|n| FoundFile { uri: format!("tree/{n}"), name: n.to_string(), size: 1, modified: 5 }).collect()
    }

    fn titles(store: &Store) -> Vec<String> {
        let mut titles: Vec<_> = store.books().unwrap().into_iter().map(|b| b.title).collect();
        titles.sort();
        titles
    }

    #[test]
    fn a_moved_file_keeps_its_place() {
        let mut store = store();
        let (id, _) = store.record_open(&file("f1", "T"), "a", 1).unwrap();
        store.save_position(id, &at(7), 0.5, 2).unwrap();
        assert_eq!(store.record_open(&file("f1", "T"), "b", 3).unwrap(), (id, at(7)));
        let books = store.books().unwrap();
        assert_eq!((books.len(), books[0].uri.as_str(), books[0].progress), (1, "b", 0.5));
    }

    #[test]
    fn edited_metadata_keeps_its_place() {
        let mut store = store();
        let (id, _) = store.record_open(&file("f1", "T"), "a", 1).unwrap();
        // Same address, then another address.
        assert_eq!(store.record_open(&file("f2", "T"), "a", 2).unwrap().0, id);
        assert_eq!(store.record_open(&file("f3", "T"), "c", 3).unwrap().0, id);
    }

    #[test]
    fn a_different_book_at_the_same_address_is_new() {
        let mut store = store();
        let (id, _) = store.record_open(&file("f1", "T"), "a", 1).unwrap();
        store.save_position(id, &at(7), 0.5, 2).unwrap();
        let (other, position) = store.record_open(&file("f2", "Other"), "a", 3).unwrap();
        assert_ne!(other, id);
        assert_eq!(position, Position::default());
        assert_eq!(titles(&store), ["Other"]);
        // The first one is remembered if it turns up elsewhere.
        assert_eq!(store.record_open(&file("f1", "T"), "z", 4).unwrap().1, at(7));
        assert_eq!(titles(&store), ["Other", "T"]);
    }

    #[test]
    fn a_file_readable_once_keeps_its_place_unlisted() {
        let mut store = store();
        let (once, _) = store.record_open(&file("f1", "T"), "", 1).unwrap();
        store.save_position(once, &at(7), 0.5, 2).unwrap();
        assert!(store.books().unwrap().is_empty());
        assert_eq!(store.record_open(&file("f1", "T"), "a", 3).unwrap(), (once, at(7)));
        // Opening it that way again must not lose the lasting address.
        store.record_open(&file("f1", "T"), "", 4).unwrap();
        assert_eq!(store.files(once).unwrap(), ["a"]);
        assert_ne!(store.record_open(&file("f9", "U"), "", 5).unwrap().0, once);
    }

    #[test]
    fn scanning_lists_at_once_and_fills_in_later() {
        let mut store = store();
        let folder = store.add_folder("tree", "Books").unwrap();
        assert_eq!(store.add_files(folder, 10, &found(&["my_book.epub", "b.txt", "cat.jpg", ".epub"])).unwrap(), 2);
        store.finish_scan(folder, 10).unwrap();
        assert_eq!(titles(&store), ["b", "my book"]);
        assert_eq!(store.pending().unwrap().len(), 2);
        let id = store.index("tree/my_book.epub", &file("f1", "My Book"), 11).unwrap().unwrap();
        store.skip("tree/b.txt").unwrap();
        assert!(store.pending().unwrap().is_empty());
        let book = store.books().unwrap().into_iter().find(|b| b.id == id).unwrap();
        assert_eq!((book.title.as_str(), book.opened_at, book.added_at, book.in_folder), ("My Book", 0, 5, true));
        // Nothing to do when nothing changed; a changed file is read again.
        assert_eq!(store.add_files(folder, 12, &found(&["my_book.epub", "b.txt"])).unwrap(), 0);
        let mut changed = found(&["my_book.epub"]);
        changed[0].size = 2;
        assert_eq!(store.add_files(folder, 13, &changed).unwrap(), 1);
        assert_eq!(store.index("tree/my_book.epub", &file("f2", "My Book"), 14).unwrap(), Some(id));
        assert_eq!(store.index("tree/unknown.epub", &file("f3", "X"), 14).unwrap(), None);
        assert_eq!((store.folders().unwrap()[0].books, store.folders().unwrap()[0].scanned_at), (2, 10));
    }

    #[test]
    fn files_moved_within_a_folder_keep_everything() {
        let mut store = store();
        let folder = store.add_folder("tree", "Books").unwrap();
        store.add_files(folder, 10, &found(&["a.epub", "b.epub"])).unwrap();
        store.finish_scan(folder, 10).unwrap();
        let a = store.index("tree/a.epub", &file("f1", "A"), 11).unwrap().unwrap();
        let b = store.index("tree/b.epub", &file("f2", "B"), 11).unwrap().unwrap();
        let shelf = store.add_collection("Favourites").unwrap();
        store.set_in_collection(shelf, a, true).unwrap();
        store.save_position(a, &at(7), 0.5, 12).unwrap();
        // Both are renamed: the read one and the unread one.
        store.add_files(folder, 20, &found(&["c.epub", "d.epub"])).unwrap();
        store.finish_scan(folder, 20).unwrap();
        assert_eq!(store.index("tree/c.epub", &file("f1", "A"), 21).unwrap(), Some(a));
        assert_eq!(store.index("tree/d.epub", &file("f2", "B"), 21).unwrap(), Some(b));
        assert!(store.drop_lost().unwrap().is_empty());
        assert_eq!(titles(&store), ["A", "B"]);
        assert_eq!(store.collections().unwrap()[0].books, [a]);
        // Deleted files leave the shelf. Unread ones are forgotten.
        store.add_files(folder, 30, &[]).unwrap();
        store.finish_scan(folder, 30).unwrap();
        assert_eq!(store.drop_lost().unwrap(), [b]);
        assert!(store.books().unwrap().is_empty());
        assert_eq!(store.record_open(&file("f1", "A"), "", 31).unwrap(), (a, at(7)));
    }

    #[test]
    fn copies_are_one_book_but_editions_stay_apart() {
        let mut store = store();
        let (picked, _) = store.record_open(&file("f1", "T"), "a", 1).unwrap();
        let folder = store.add_folder("tree", "Books").unwrap();
        for scan in [10, 20] {
            store.add_files(folder, scan, &found(&["1.epub", "2.epub", "3.epub"])).unwrap();
            store.finish_scan(folder, scan).unwrap();
            if scan == 10 {
                for (uri, print) in [("tree/1.epub", "f1"), ("tree/2.epub", "f1"), ("tree/3.epub", "f2")] {
                    store.index(uri, &file(print, "T"), 11).unwrap();
                }
            }
            assert!(store.pending().unwrap().is_empty());
            assert_eq!(store.books().unwrap().len(), 2);
        }
        assert_eq!(store.files(picked).unwrap().len(), 3);
        // Removing the folder leaves the file that was picked by hand.
        store.remove_folder(folder).unwrap();
        let books = store.books().unwrap();
        assert_eq!((books.len(), books[0].id, books[0].uri.as_str(), books[0].in_folder), (1, picked, "a", false));
        assert_eq!(store.forget(picked).unwrap(), ["a"]);
        assert!(store.books().unwrap().is_empty());
    }

    #[test]
    fn an_unread_stand_in_hands_its_collections_over() {
        let mut store = store();
        let (known, _) = store.record_open(&file("f1", "T"), "", 1).unwrap();
        let folder = store.add_folder("tree", "Books").unwrap();
        store.add_files(folder, 10, &found(&["x.epub"])).unwrap();
        let shelf = store.add_collection(" Trips ").unwrap();
        store.set_in_collection(shelf, store.books().unwrap()[0].id, true).unwrap();
        assert_eq!(store.index("tree/x.epub", &file("f1", "T"), 11).unwrap(), Some(known));
        let collections = store.collections().unwrap();
        assert_eq!((collections[0].name.as_str(), collections[0].books.as_slice()), ("Trips", [known].as_slice()));
        assert_eq!(store.add_collection("trips").unwrap(), shelf);
        store.remove_collection(shelf).unwrap();
        assert_eq!(titles(&store), ["T"]);
    }

    #[test]
    fn finishing_and_starting_again() {
        let mut store = store();
        let (id, _) = store.record_open(&file("f1", "T"), "a", 1).unwrap();
        let finished = |store: &Store| store.books().unwrap()[0].finished;
        store.save_position(id, &at(1), 1.0, 2).unwrap();
        assert!(finished(&store));
        store.save_position(id, &at(1), 0.6, 3).unwrap();
        assert!(finished(&store));
        store.save_position(id, &at(1), 0.0, 4).unwrap();
        assert!(!finished(&store));
        store.set_finished(id, true).unwrap();
        assert!(finished(&store));
    }

    #[test]
    fn upgrades_the_first_version() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(MIGRATIONS[0]).unwrap();
        db.execute_batch(
            "PRAGMA user_version = 1;
             INSERT INTO books (fingerprint, title, author, uri, offset, progress, opened_at) VALUES
                 ('f1', 'One', 'A', 'a', 9, 0.4, 100), (NULL, 'Two', '', 'b', 8, 1.0, 200), ('f3', 'Once', '', '', 7, 0.2, 300);",
        )
        .unwrap();
        let mut store = Store::prepare(db).unwrap();
        let books = store.books().unwrap();
        assert_eq!(books.iter().map(|b| (b.title.as_str(), b.uri.as_str(), b.finished)).collect::<Vec<_>>(),
            [("Two", "b", true), ("One", "a", false)]);
        // Details the first version did not save are filled in by a scan.
        assert_eq!(store.pending().unwrap().len(), 2);
        assert_eq!(store.index("b", &file("f2", ""), 400).unwrap(), Some(books[0].id));
        assert_eq!(store.books().unwrap()[0].title, "Two");
        assert_eq!(store.record_open(&file("f3", "Once"), "", 500).unwrap().1.offset, 7);
    }

    #[test]
    fn data_survives_reopening() {
        let path = std::env::temp_dir().join(format!("recto-store-{}.db", std::process::id()));
        let path = path.to_str().unwrap();
        for round in 0..2 {
            let mut store = Store::open(path).unwrap();
            assert_eq!(store.books().unwrap().len(), round);
            store.record_open(&file("f1", "T"), "a", 1).unwrap();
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
