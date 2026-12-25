//! Keeps the library: folders, titles, covers and collections. It works on a
//! thread of its own, so that reading never waits for it.
//!
//! Listing a folder is quick and puts every book on the shelf under its file
//! name; titles follow, newest files first. Stopping at any point is safe: the
//! rest is done next time. Covers take the longest by far, so they are made
//! when they are first looked at.

use std::collections::{HashSet, VecDeque};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant, UNIX_EPOCH};

use gpui::RenderImage;
use recto_core::{BookStats, MarkedBook, Collection, Folder, FoundFile, Identity, PendingFile, Scan, ShelfBook, Store};

use crate::dates;
use crate::diary::Diary;
use crate::facts::Facts;
use crate::migration::{self, App};
use crate::sync::{self, Sync as SyncState};
use crate::worker::{decode, now, on_screen};

/// Of the small copies of covers, in pixels.
const COVER: u32 = 480;
/// Files that are looked into at once: half of what the computer can do, so
/// that it stays free for everything else.
fn at_once() -> usize {
    std::thread::available_parallelism().map_or(2, |all| (all.get() / 2).clamp(1, 8))
}

pub enum Errand {
    /// Tells everything that is marked in any book.
    Marks,
    Unmark(i64),
    /// Looks through all folders for what is new, moved or gone.
    Scan,
    /// Something changed elsewhere, as when a book was opened.
    Refresh,
    AddFolder(PathBuf),
    RemoveFolder(i64),
    Finished(i64, bool),
    /// Takes a book off the shelf that was opened by hand.
    Forget(i64),
    /// Makes a collection, and puts a book into it.
    Collect(String, Option<i64>),
    DropCollection(i64),
    Member { collection: i64, book: i64, member: bool },
    /// Reads what other devices wrote, and writes what this one knows.
    Sync,
    /// Syncs through this folder from now on, or not at all.
    SyncFolder(Option<PathBuf>),
    /// Writes everything into a file, with these settings.
    Backup(PathBuf, String),
    Restore(PathBuf),
    /// Brings over what another reading app knows.
    Bring(App, PathBuf),
    /// What was read lately and in this year.
    Diary(i16),
    /// A year, or one of its months, to look back on.
    Facts(i16, Option<i8>),
    Stats(i64),
    /// Syncs once more, and answers when that is done.
    Finish(Sender<()>),
    /// The cover of a book, as wide as this in pixels of the screen.
    Cover { book: i64, uri: String, width: u32 },
}

#[derive(Default, Clone)]
pub struct Library {
    /// Most recently read first, then newest.
    pub books: Vec<ShelfBook>,
    pub folders: Vec<Folder>,
    pub collections: Vec<Collection>,
    /// Folders that could not be read, such as one on a drive that is away.
    pub unreachable: Vec<i64>,
}

pub enum News {
    Marks(Vec<MarkedBook>),
    Library(Library),
    /// Of a book, this wide.
    Cover(i64, u32, Option<Arc<RenderImage>>),
    Synced(Synced),
    /// Something came from another device or a backup.
    Arrived,
    /// The settings in a backup, and how many books it had.
    Restored(String, u32),
    Diary(Box<Diary>),
    Facts(Box<Facts>),
    Stats(i64, BookStats),
    /// What is going on, if it takes a while.
    Status(Option<String>),
    Problem(String),
}

/// How syncing goes, for the screen.
#[derive(Default, Clone)]
pub struct Synced {
    pub folder: Option<PathBuf>,
    pub at: i64,
    pub problem: Option<String>,
}

struct Librarian {
    store: Store,
    sync: SyncState,
    covers: PathBuf,
    news: async_channel::Sender<News>,
    pending: VecDeque<PendingFile>,
    /// How many were pending when this round began, or 0 between rounds.
    round: usize,
    unreachable: Vec<i64>,
    /// Books without a cover, which need not be looked into again.
    coverless: HashSet<i64>,
    told: Instant,
}

/// Starts the librarian. It ends when the sender is dropped.
pub fn start(library: PathBuf, covers: PathBuf) -> (Sender<Errand>, async_channel::Receiver<News>) {
    let (errands, inbox) = channel();
    let (news, outbox) = async_channel::unbounded();
    let work = move || match Librarian::new(&library, covers, news.clone()) {
        Ok(mut librarian) => librarian.run(&inbox),
        Err(error) => _ = news.send_blocking(News::Problem(format!("The library cannot be read: {error}"))),
    };
    std::thread::Builder::new().name("librarian".into()).spawn(work).expect("cannot start a thread");
    (errands, outbox)
}

impl Librarian {
    fn new(library: &Path, covers: PathBuf, news: async_channel::Sender<News>) -> recto_core::Result<Self> {
        let store = Store::open(&library.to_string_lossy())?;
        std::fs::create_dir_all(&covers)?;
        Ok(Self {
            store,
            sync: SyncState::load(library.with_file_name("sync.json")),
            covers,
            news,
            pending: VecDeque::new(),
            round: 0,
            unreachable: Vec::new(),
            coverless: HashSet::new(),
            told: Instant::now(),
        })
    }

    fn run(&mut self, inbox: &Receiver<Errand>) {
        // The shelf first; what other devices wrote comes right after.
        if !self.tell() || !self.sync().unwrap_or(true) {
            return;
        }
        let mut covers = Vec::new();
        loop {
            let is_idle = self.round == 0 && covers.is_empty();
            let errand = if is_idle { inbox.recv().map_err(|_| TryRecvError::Disconnected) } else { inbox.try_recv() };
            let done = match errand {
                Ok(Errand::Cover { book, uri, width }) => {
                    covers.push((book, uri, width));
                    continue;
                }
                Ok(errand) => self.run_errand(errand),
                Err(TryRecvError::Disconnected) => return,
                // What was asked for last is most likely still in sight.
                Err(TryRecvError::Empty) if !covers.is_empty() => {
                    let some = covers.split_off(covers.len().saturating_sub(at_once()));
                    Ok(self.make_covers(&some))
                }
                Err(TryRecvError::Empty) => self.look_into_some(),
            };
            match done {
                Ok(true) => {}
                Ok(false) => return,
                Err(error) => {
                    // Trying the same again would fail the same way.
                    self.pending.clear();
                    self.round = 0;
                    let problem = News::Problem(format!("The library could not be changed: {error}"));
                    if !(self.send(News::Status(None)) && self.send(problem)) {
                        return;
                    }
                }
            }
        }
    }

    fn send(&self, news: News) -> bool {
        self.news.send_blocking(news).is_ok()
    }

    /// Tells what is in the library now.
    fn tell(&mut self) -> bool {
        self.told = Instant::now();
        let read = || -> recto_core::Result<Library> {
            Ok(Library {
                books: self.store.books()?,
                folders: self.store.folders()?,
                collections: self.store.collections()?,
                unreachable: self.unreachable.clone(),
            })
        };
        match read() {
            Ok(library) => self.send(News::Library(library)),
            Err(error) => self.send(News::Problem(format!("The library cannot be read: {error}"))),
        }
    }

    /// False once nobody listens any more.
    fn run_errand(&mut self, errand: Errand) -> recto_core::Result<bool> {
        match errand {
            Errand::Cover { book, uri, width } => return Ok(self.make_covers(&[(book, uri, width)])),
            Errand::Scan => self.scan()?,
            Errand::Refresh => {}
            Errand::Sync => return self.sync(),
            Errand::SyncFolder(folder) => {
                self.sync.choose(folder);
                return self.sync();
            }
            Errand::Backup(path, settings) => {
                let text = self.store.backup(&settings, now())?;
                let path = if path.extension().is_none() { path.with_extension("json") } else { path };
                let said = match sync::write(&path, &text) {
                    Ok(()) => format!("Everything is in “{}”.", path.file_name().unwrap_or_default().to_string_lossy()),
                    Err(error) => format!("The backup could not be written: {error}"),
                };
                return Ok(self.send(News::Problem(said)));
            }
            Errand::Restore(path) => {
                let text = std::fs::read_to_string(&path).map_err(recto_core::Error::from);
                match text.and_then(|text| self.store.restore(&text)) {
                    Ok(restored) => {
                        return Ok(self.send(News::Restored(restored.settings, restored.books)) && self.tell() && self.send(News::Arrived) && self.sync()?);
                    }
                    Err(recto_core::Error::Malformed(_)) => return Ok(self.send(News::Problem("That file is not a Recto backup.".into()))),
                    Err(error) => return Ok(self.send(News::Problem(format!("The backup could not be read: {error}")))),
                }
            }
            Errand::Bring(app, path) => {
                let (news, scratch) = (self.news.clone(), self.covers.with_file_name("moon.tmp"));
                let said = migration::bring(&mut self.store, app, &path, &scratch, |status| _ = news.send_blocking(News::Status(Some(status))));
                let said = said.unwrap_or_else(|error| format!("Nothing could be brought over: {error}"));
                return Ok(self.send(News::Status(None)) && self.send(News::Problem(said)) && self.tell() && self.send(News::Arrived) && self.sync()?);
            }
            Errand::Diary(year) => {
                let diary = Diary::read(&self.store, dates::today(), year)?;
                return Ok(self.send(News::Diary(Box::new(diary))));
            }
            Errand::Facts(year, month) => {
                let facts = Facts::read(&self.store, dates::today(), year, month)?;
                return Ok(self.send(News::Facts(Box::new(facts))));
            }
            Errand::Stats(book) => {
                let stats = self.store.book_stats(book)?;
                return Ok(self.send(News::Stats(book, stats)));
            }
            Errand::Finish(done) => {
                _ = self.sync.run(&mut self.store);
                _ = done.send(());
                return Ok(true);
            }
            Errand::AddFolder(path) => {
                let name = path.file_name().map_or_else(|| "Books".into(), |name| name.to_string_lossy().into_owned());
                self.store.add_folder(&path.to_string_lossy(), &name)?;
                self.scan()?;
            }
            Errand::RemoveFolder(id) => {
                let gone = self.store.remove_folder(id)?;
                self.forget_covers(&gone);
                // Files of that folder are no longer looked into.
                self.pending = self.store.pending()?.into();
            }
            Errand::Finished(book, finished) => self.store.set_finished(book, finished)?,
            Errand::Forget(book) => _ = self.store.forget(book)?,
            Errand::Collect(name, book) => {
                if !name.trim().is_empty() {
                    let collection = self.store.add_collection(&name)?;
                    if let Some(book) = book {
                        self.store.set_in_collection(collection, book, true)?;
                    }
                }
            }
            Errand::Marks => {
                let marked = self.store.marked_books()?;
                return Ok(self.send(News::Marks(marked)));
            }
            Errand::Unmark(id) => {
                self.store.remove_annotation(id)?;
                let marked = self.store.marked_books()?;
                return Ok(self.send(News::Marks(marked)));
            }
            Errand::DropCollection(id) => self.store.remove_collection(id)?,
            Errand::Member { collection, book, member } => self.store.set_in_collection(collection, book, member)?,
        }
        Ok(self.tell())
    }

    fn sync(&mut self) -> recto_core::Result<bool> {
        let done = self.sync.run(&mut self.store);
        let changed = matches!(done, Ok(true));
        let synced = Synced { folder: self.sync.folder.clone(), at: self.sync.at, problem: done.err() };
        Ok(self.send(News::Synced(synced)) && (!changed || (self.tell() && self.send(News::Arrived))))
    }

    fn scan(&mut self) -> recto_core::Result<()> {
        self.unreachable.clear();
        for folder in self.store.folders()? {
            // Always later than the last one, even if the clock was set back.
            let scan = now().max(folder.scanned_at + 1);
            let mut files = Vec::new();
            let is_whole = list(Path::new(&folder.uri), &mut files);
            self.store.add_files(folder.id, scan, &files)?;
            // Nothing is dropped unless everything was seen.
            if is_whole {
                self.store.finish_scan(folder.id, scan)?;
            } else {
                self.unreachable.push(folder.id);
            }
        }
        self.pending = self.store.pending()?.into();
        // Even with nothing to look into, lost books are dropped at the end.
        self.round = self.pending.len().max(1);
        Ok(())
    }

    fn look_into_some(&mut self) -> recto_core::Result<bool> {
        let some: Vec<PendingFile> = self.pending.drain(..self.pending.len().min(200)).collect();
        if some.is_empty() {
            self.round = 0;
            let gone = self.store.drop_lost()?;
            self.forget_covers(&gone);
            return Ok(self.send(News::Status(None)) && self.tell());
        }
        for (file, found) in some.iter().zip(at_the_same_time(&some, |file| look_into(Path::new(&file.uri), &file.name))) {
            match found {
                Some((identity, _)) => _ = self.store.index(&file.uri, &identity, now())?,
                None => self.store.skip(&file.uri)?,
            }
        }
        if self.round > 500 {
            let done = self.round.saturating_sub(self.pending.len());
            self.send(News::Status(Some(format!("Reading titles, {done} of {}", self.round))));
        }
        Ok(self.told.elapsed() < Duration::from_millis(1200) || self.tell())
    }

    fn cover_file(&self, book: i64) -> PathBuf {
        self.covers.join(format!("{book}.jpg"))
    }

    /// Reads covers, and makes the small copies that are not there yet.
    fn make_covers(&mut self, wanted: &[(i64, String, u32)]) -> bool {
        // The threads get only what they need: the store is for one thread.
        let (folder, coverless) = (&self.covers, &self.coverless);
        let covers = at_the_same_time(wanted, |(book, uri, width)| {
            let saved = folder.join(format!("{book}.jpg"));
            if !saved.exists() {
                if coverless.contains(book) {
                    return None;
                }
                let file = Path::new(uri);
                let (_, cover) = look_into(file, &file.file_name().unwrap_or_default().to_string_lossy())?;
                // Written beside and moved over, so that half a file is never shown.
                let draft = folder.join(format!("{book}.new"));
                std::fs::write(&draft, small(cover?)?).ok()?;
                std::fs::rename(&draft, &saved).ok()?;
            }
            Some(on_screen(decode(std::fs::read(saved).ok()?, *width)?))
        });
        for ((book, _, width), cover) in wanted.iter().zip(covers) {
            if cover.is_none() {
                self.coverless.insert(*book);
            }
            if !self.send(News::Cover(*book, *width, cover)) {
                return false;
            }
        }
        true
    }

    /// Ids are used again, so the cover of a book that is gone goes at once.
    fn forget_covers(&mut self, gone: &[i64]) {
        for &book in gone {
            _ = std::fs::remove_file(self.cover_file(book));
            self.coverless.remove(&book);
        }
    }
}

/// What a file is and its cover, or nothing if it is not a book.
fn look_into(path: &Path, name: &str) -> Option<(Identity, Option<Vec<u8>>)> {
    let scan: Scan = recto_core::scan(File::open(path).ok()?, name).ok()?;
    Some((Identity::from(&scan), scan.cover))
}

/// A small copy of a cover, as JPEG.
fn small(cover: Vec<u8>) -> Option<Vec<u8>> {
    let picture = image::DynamicImage::ImageRgba8(decode(cover, COVER)?).into_rgb8();
    let mut data = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut data, image::ImageFormat::Jpeg).ok()?;
    Some(data.into_inner())
}

/// Does the same with everything, on several threads, and keeps the order.
fn at_the_same_time<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> Option<R> + Sync) -> Vec<Option<R>> {
    let next = AtomicUsize::new(0);
    let take = || {
        let mut done = Vec::new();
        while let Some((index, one)) = Some(next.fetch_add(1, Relaxed)).and_then(|index| Some((index, all.get(index)?))) {
            done.push((index, work(one)));
        }
        done
    };
    let mut results: Vec<Option<R>> = all.iter().map(|_| None).collect();
    let done = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..at_once().min(all.len())).map(|_| scope.spawn(take)).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap_or_default()).collect::<Vec<_>>()
    });
    for (index, result) in done {
        results[index] = result;
    }
    results
}

/// Every file below a folder. False if a part could not be listed.
fn list(folder: &Path, files: &mut Vec<FoundFile>) -> bool {
    let mut waiting = vec![folder.to_owned()];
    let mut is_whole = true;
    while let Some(folder) = waiting.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            is_whole = false;
            continue;
        };
        for entry in entries {
            // A path that is not text cannot be kept.
            let Ok(entry) = entry else {
                is_whole = false;
                continue;
            };
            let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else { continue };
            if name.starts_with('.') {
                continue;
            }
            if kind.is_dir() {
                waiting.push(entry.path());
                continue;
            }
            // Links to files are followed, links to folders may go in circles.
            let Ok(about) = std::fs::metadata(entry.path()) else { continue };
            let Some(uri) = entry.path().to_str().map(str::to_owned).filter(|_| about.is_file()) else { continue };
            let modified = about.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok());
            files.push(FoundFile { uri, name, size: about.len() as i64, modified: modified.map_or(0, |d| d.as_millis() as i64) });
        }
    }
    is_whole
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs errands to their end and returns the last library told.
    fn after(librarian: &mut Librarian, outbox: &async_channel::Receiver<News>, errands: Vec<Errand>) -> Library {
        for errand in errands {
            assert!(librarian.run_errand(errand).unwrap());
        }
        while librarian.round > 0 {
            assert!(librarian.look_into_some().unwrap());
        }
        let mut last = Library::default();
        while let Ok(news) = outbox.try_recv() {
            if let News::Library(library) = news {
                last = library;
            }
        }
        last
    }

    #[test]
    fn follows_a_folder_and_never_drops_what_it_cannot_see() {
        let home = std::env::temp_dir().join(format!("recto-librarian-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&home);
        let books = home.join("Books");
        std::fs::create_dir_all(books.join("deep/.hidden")).unwrap();
        std::fs::write(books.join("One.txt"), "The first book.").unwrap();
        std::fs::write(books.join("deep/Two.md"), "# Second\n\nThe other book.").unwrap();
        std::fs::write(books.join("deep/.hidden/Three.txt"), "Not to be found.").unwrap();
        std::fs::write(books.join("picture.png"), "not a book").unwrap();

        let (news, outbox) = async_channel::unbounded();
        let mut librarian = Librarian::new(&home.join("library.db"), home.join("covers"), news).unwrap();
        let library = after(&mut librarian, &outbox, vec![Errand::AddFolder(books.clone())]);
        let mut titles: Vec<&str> = library.books.iter().map(|b| b.title.as_str()).collect();
        titles.sort_unstable();
        assert_eq!(titles, ["One", "Second"]);
        assert_eq!((library.folders[0].name.as_str(), library.folders[0].books), ("Books", 2));

        // Collections, and a file that moves.
        let one = library.books.iter().find(|b| b.title == "One").unwrap().id;
        std::fs::rename(books.join("One.txt"), books.join("deep/One.txt")).unwrap();
        let library = after(&mut librarian, &outbox, vec![Errand::Collect("Best".into(), Some(one)), Errand::Scan]);
        assert_eq!(library.books.len(), 2);
        let moved = library.books.iter().find(|b| b.uri.ends_with("deep/One.txt")).unwrap();
        assert_eq!(library.collections[0].books, [moved.id]);

        // A drive that is away takes nothing with it.
        std::fs::rename(&books, home.join("away")).unwrap();
        let library = after(&mut librarian, &outbox, vec![Errand::Scan]);
        assert_eq!((library.books.len(), library.unreachable.len()), (2, 1));
        std::fs::rename(home.join("away"), &books).unwrap();
        std::fs::remove_file(books.join("deep/Two.md")).unwrap();
        let library = after(&mut librarian, &outbox, vec![Errand::Scan]);
        assert_eq!((library.books.len(), library.unreachable.len()), (1, 0));

        drop(librarian);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
