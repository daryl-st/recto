//! Brings places, highlights and notes over from other reading apps: from the
//! folders KOReader keeps next to each book, and from the backups of ReadEra
//! and Moon+ Reader. Doing it again adds nothing twice.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use recto_core::{Error, ForeignBook, Result, Store, fingerprint, place, read_koreader, read_moon, read_readera};

use crate::worker::open_book;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum App {
    KoReader,
    ReadEra,
    Moon,
}

impl App {
    pub const ALL: [App; 3] = [App::KoReader, App::ReadEra, App::Moon];

    pub fn name(self) -> &'static str {
        match self {
            App::KoReader => "KOReader",
            App::ReadEra => "ReadEra",
            App::Moon => "Moon+ Reader",
        }
    }

    /// What has to be chosen for it.
    pub fn from(self) -> &'static str {
        match self {
            App::KoReader => "From the folder with its books",
            App::ReadEra | App::Moon => "From a backup it saved",
        }
    }

    fn id(self) -> &'static str {
        match self {
            App::KoReader => "koreader",
            App::ReadEra => "readera",
            App::Moon => "moon",
        }
    }
}

const MOST_FOLDERS: usize = 50_000;
const LARGEST_SIDECAR: u64 = 16 << 20;

/// Every `metadata.*.lua` in a folder named `*.sdr` below this one, and when
/// it was written.
fn sidecars(folder: &Path) -> Vec<(String, i64)> {
    let mut found = Vec::new();
    let mut waiting = vec![folder.to_owned()];
    let mut seen = 0;
    while let Some(folder) = waiting.pop().filter(|_| seen < MOST_FOLDERS) {
        seen += 1;
        let is_sidecar = folder.extension().is_some_and(|kind| kind == "sdr");
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else { continue };
            if kind.is_dir() {
                if !name.starts_with('.') || name.ends_with(".sdr") {
                    waiting.push(entry.path());
                }
            } else if is_sidecar && name.starts_with("metadata.") && name.ends_with(".lua")
                && let Ok(about) = entry.metadata()
                && about.len() <= LARGEST_SIDECAR
                && let Ok(text) = std::fs::read(entry.path())
            {
                let modified = about.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0, |at| at.as_millis() as i64);
                found.push((String::from_utf8_lossy(&text).into_owned(), modified));
            }
        }
    }
    found
}

fn read(app: App, path: &Path, scratch: &Path) -> Result<Vec<ForeignBook>> {
    match app {
        App::KoReader => {
            let offset = i64::from(jiff::Zoned::now().offset().seconds()) * 1000;
            // One that is damaged does not keep the others from coming over.
            Ok(sidecars(path).iter().filter_map(|(text, modified)| read_koreader(text, *modified, offset).ok()).collect())
        }
        App::ReadEra => read_readera(BufReader::new(File::open(path)?)),
        App::Moon => read_moon(BufReader::new(File::open(path)?), scratch),
    }
}

fn count(number: usize, one: &str, many: &str) -> String {
    if number == 1 { format!("1 {one}") } else { format!("{number} {many}") }
}

/// Brings over what is there, tells how far it is, and says what came of it.
pub fn bring(store: &mut Store, app: App, path: &Path, scratch: &Path, mut tell: impl FnMut(String)) -> Result<String> {
    tell(format!("Reading what {} left", app.name()));
    let foreign = match read(app, path, scratch) {
        Ok(foreign) => foreign,
        Err(Error::Malformed(_) | Error::Unsupported) => return Ok(format!("That file isn’t a {} backup.", app.name())),
        Err(error) => return Err(error),
    };
    let foreign: Vec<ForeignBook> = foreign.into_iter().filter(|book| book.place.is_some() || !book.marks.is_empty() || book.finished.is_some()).collect();
    let (mut books, mut marks, mut places, mut missed, mut absent) = (0, 0, 0, 0, Vec::new());
    for (index, other) in foreign.iter().enumerate() {
        tell(format!("Bringing over book {} of {}", index + 1, foreign.len()));
        let name = || if other.title.is_empty() { other.file_name.clone() } else { other.title.clone() };
        let Some(id) = store.find_foreign(other)? else {
            absent.push(name());
            continue;
        };
        let uri = store.books()?.into_iter().find(|book| book.id == id).map(|book| PathBuf::from(book.uri));
        let opened = uri.and_then(|path| {
            let mut file = File::open(&path).ok()?;
            let print = fingerprint(&mut file).ok()?;
            open_book(file, &path, None, || store.password(&print).ok()?).ok()
        });
        let Some(mut book) = opened else {
            absent.push(name());
            continue;
        };
        let placed = place(&mut book, app.id(), other);
        let imported = store.import(id, &placed, other.read_at, other.finished)?;
        books += 1;
        marks += imported.annotations as usize;
        places += usize::from(imported.moved);
        missed += placed.missed as usize;
    }
    if books == 0 && absent.is_empty() {
        return Ok(match app {
            App::KoReader => "KOReader’s notes aren’t in that folder.".into(),
            _ => "There is nothing in that backup to bring over.".into(),
        });
    }
    let mut said = Vec::new();
    if books > 0 {
        let marks = (marks > 0).then(|| count(marks, "highlight, note or bookmark", "highlights, notes and bookmarks"));
        let places = (places > 0).then(|| count(places, "reading place", "reading places"));
        let what: Vec<String> = [marks, places].into_iter().flatten().collect();
        said.push(format!("From {}: {}.", count(books, "book", "books"), if what.is_empty() { "nothing new".into() } else { what.join(" and ") }));
    }
    if missed > 0 {
        said.push(format!("{} couldn’t be found in the text.", count(missed, "highlight", "highlights")));
    }
    if !absent.is_empty() {
        let more = if absent.len() > 3 { format!(" and {} more", absent.len() - 3) } else { String::new() };
        said.push(format!("Not in your library yet: {}{more}. Add their folder, then do this again.", absent[..absent.len().min(3)].join(", ")));
    }
    Ok(said.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_core::{FoundFile, Identity};

    #[test]
    fn koreader_notes_come_over_once() {
        let home = std::env::temp_dir().join(format!("recto-migration-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("Tale.sdr")).unwrap();
        let tale = home.join("Tale.txt");
        std::fs::write(&tale, "It began on a cold morning. Nobody was awake but the baker.").unwrap();
        let notes = r#"return { ["doc_path"] = "/sd/Tale.txt", ["percent_finished"] = 0.5, ["annotations"] = { [1] = { ["datetime"] = "2026-01-02 10:00:00", ["drawer"] = "lighten", ["text"] = "Nobody was awake", ["note"] = "Only the baker", ["page"] = 1, ["pos0"] = "a", ["pos1"] = "b" } } }"#;
        std::fs::write(home.join("Tale.sdr/metadata.txt.lua"), notes).unwrap();
        let mut store = Store::open(":memory:").unwrap();
        let folder = store.add_folder("books", "Books").unwrap();
        let uri = tale.to_string_lossy().into_owned();
        store.add_files(folder, 1, &[FoundFile { uri: uri.clone(), name: "Tale.txt".into(), size: 60, modified: 1 }]).unwrap();
        let id = store.index(&uri, &Identity { fingerprint: "f".into(), title: "Tale".into(), ..Default::default() }, 2).unwrap().unwrap();
        let scratch = home.join("scratch");
        let mut told = 0;
        let said = bring(&mut store, App::KoReader, &home, &scratch, |_| told += 1).unwrap();
        assert!(said.starts_with("From 1 book: 1 highlight, note or bookmark") && told == 2, "{said}");
        let marks = store.annotations(id).unwrap();
        assert_eq!((marks[0].quote.as_str(), marks[0].note.as_str()), ("Nobody was awake", "Only the baker"));
        let again = bring(&mut store, App::KoReader, &home, &scratch, |_| ()).unwrap();
        assert!(again.contains("nothing new"), "{again}");
        assert_eq!(bring(&mut store, App::ReadEra, &tale, &scratch, |_| ()).unwrap(), "That file isn’t a ReadEra backup.");
        std::fs::remove_dir_all(&home).unwrap();
    }

    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in files {
            out.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            out.write_all(bytes).unwrap();
        }
        out.finish().unwrap().into_inner()
    }

    #[test]
    fn backups_of_readera_and_moon_come_over() {
        let home = std::env::temp_dir().join(format!("recto-backups-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let tale = home.join("Tale.txt");
        std::fs::write(&tale, "It began on a cold morning. Nobody was awake but the baker.").unwrap();
        let docs = br#"{"docs":[{"data":{"doc_format":"TXT","doc_file_name_title":"Tale","doc_title":"Tale","doc_last_read_time":1700000000000},
            "citations":[{"note_body":"Nobody was awake","note_extra":"Only the baker","note_mark":2,"note_insert_time":1690000000000}]}]}"#;
        std::fs::write(home.join("ReadEra.bak"), zip(&[("library.json", docs)])).unwrap();
        let database = home.join("mrbooks.db");
        let made = rusqlite::Connection::open(&database).unwrap();
        made.execute_batch(
            "CREATE TABLE books (_id INTEGER PRIMARY KEY, book TEXT, filename TEXT, author TEXT);
             INSERT INTO books VALUES (1, 'Tale', '/sdcard/Tale.txt', '');
             CREATE TABLE notes (_id INTEGER PRIMARY KEY, book TEXT, filename TEXT, lastChapter INTEGER, lastSplitIndex INTEGER,
                lastPosition INTEGER, highlightLength INTEGER, highlightColor INTEGER, time INTEGER, bookmark TEXT, note TEXT,
                original TEXT, underline INTEGER, strikethrough INTEGER, bak TEXT);
             INSERT INTO notes VALUES (1, 'Tale', '/sdcard/Tale.txt', 0, 0, 28, 16, -16725933, 1690000000000, '', 'Only the baker', 'Nobody was awake', 0, 0, '');",
        )
        .unwrap();
        drop(made);
        let names = b"com.flyersoft.moonreaderp/databases/mrbooks.db\n";
        std::fs::write(home.join("Moon.mrpro"), zip(&[("_names.list", names), ("1.tag", &std::fs::read(&database).unwrap())])).unwrap();
        for (app, file) in [(App::ReadEra, "ReadEra.bak"), (App::Moon, "Moon.mrpro")] {
            let mut store = Store::open(":memory:").unwrap();
            let folder = store.add_folder("books", "Books").unwrap();
            let uri = tale.to_string_lossy().into_owned();
            store.add_files(folder, 1, &[FoundFile { uri: uri.clone(), name: "Tale.txt".into(), size: 60, modified: 1 }]).unwrap();
            let id = store.index(&uri, &Identity { fingerprint: "f".into(), title: "Tale".into(), ..Default::default() }, 2).unwrap().unwrap();
            let said = bring(&mut store, app, &home.join(file), &home.join("scratch"), |_| ()).unwrap();
            assert!(said.starts_with("From 1 book: 1 highlight, note or bookmark"), "{file}: {said}");
            let marks = store.annotations(id).unwrap();
            assert_eq!((marks[0].quote.as_str(), marks[0].note.as_str()), ("Nobody was awake", "Only the baker"), "{file}");
            assert!(!home.join("scratch").exists());
        }
        std::fs::remove_dir_all(&home).unwrap();
    }
}
