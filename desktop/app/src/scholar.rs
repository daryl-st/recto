//! Looks things up: words in a book and in all of them, what a word means and
//! where a name was met. On a thread of its own, as some of it takes a while
//! and no page should wait for it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use recto_core::dictionary::{Dictionary, Entry};
use recto_core::{Book, Chapter, Hit, Index, Mentions, Query, SearchText, Store, index_words};

use crate::worker::Place;

static ENGLISH: &[u8] = include_bytes!("../../../android/app/src/main/assets/dictionary/en.dict");

/// Places shown for one book.
pub const LIMIT: usize = 500;
/// Places shown for each book when looking through all of them.
pub const FEW: usize = 4;
/// Latest places shown for a name, apart from the first.
const RECENT: usize = 6;

/// Questions carry a number, so that late answers can be told apart.
pub enum Question {
    InBook { number: u64, path: PathBuf, text: String },
    Everywhere { number: u64, text: String },
    /// What the words at a place mean, and who they name.
    Word { number: u64, path: PathBuf, text: String, before: Place },
    /// There may be new books to index.
    CatchUp,
}

/// Where named places are, by chapter, to tell which section a hit is in.
pub type Anchors = HashMap<usize, HashMap<String, u32>>;

impl Reply {
    pub fn number(&self) -> u64 {
        match self {
            Self::Found { number, .. } | Self::FoundIn { number, .. } | Self::LookedEverywhere { number } | Self::Meaning { number, .. } | Self::Name { number, .. } => *number,
        }
    }
}

pub enum Reply {
    /// More places in the book, and whether these were the last.
    Found { number: u64, hits: Vec<Hit>, anchors: Anchors, is_last: bool },
    FoundIn { number: u64, book: i64, hits: Vec<Hit>, count: usize },
    LookedEverywhere { number: u64 },
    Meaning { number: u64, entries: Vec<Entry> },
    Name { number: u64, mentions: Mentions, anchors: Anchors },
}

/// Looking through one book, a chapter at a time.
struct InBook {
    number: u64,
    path: PathBuf,
    query: Query,
    chapters: VecDeque<u32>,
    room: usize,
}

struct Everywhere {
    number: u64,
    query: Query,
    /// Books, and the chapters worth looking into if they are known.
    books: VecDeque<(i64, Option<Vec<u32>>)>,
}

struct Naming {
    number: u64,
    path: PathBuf,
    query: Query,
    cased: bool,
    next: usize,
    before: Place,
    mentions: Mentions,
    anchors: Anchors,
}

struct Scholar {
    store: Store,
    index: Option<Index>,
    dictionary: Option<Dictionary<Cursor<&'static [u8]>>>,
    open: Option<(PathBuf, Book)>,
    in_book: Option<InBook>,
    everywhere: Option<Everywhere>,
    naming: Option<Naming>,
    /// Books that are not in the index yet.
    unknown: VecDeque<(String, i64)>,
    /// Not worth another try before the next start.
    unreadable: HashSet<String>,
    replies: async_channel::Sender<Reply>,
}

/// Starts the scholar. It ends when the sender is dropped.
pub fn start(library: PathBuf, index: PathBuf) -> (Sender<Question>, async_channel::Receiver<Reply>) {
    let (questions, inbox) = channel();
    let (replies, outbox) = async_channel::unbounded();
    let work = move || {
        let Ok(store) = Store::open(&library.to_string_lossy()) else { return };
        // Searching works without an index, only slower.
        let index = Index::open(&index.to_string_lossy()).ok();
        let mut scholar = Scholar {
            store,
            index,
            dictionary: None,
            open: None,
            in_book: None,
            everywhere: None,
            naming: None,
            unknown: VecDeque::new(),
            unreadable: HashSet::new(),
            replies,
        };
        scholar.run(&inbox);
    };
    std::thread::Builder::new().name("scholar".into()).spawn(work).expect("cannot start a thread");
    (questions, outbox)
}

fn open(path: &Path, store: &Store) -> Option<Book> {
    let known = || store.password(&recto_core::fingerprint(&mut File::open(path).ok()?).ok()?).ok()?;
    crate::worker::open_book(File::open(path).ok()?, path, None, known).ok()
}

fn places(chapter: &Chapter) -> HashMap<String, u32> {
    chapter.anchors.iter().map(|anchor| (anchor.id.clone(), anchor.offset)).collect()
}

impl Scholar {
    fn run(&mut self, inbox: &Receiver<Question>) {
        loop {
            let is_idle = self.in_book.is_none() && self.everywhere.is_none() && self.naming.is_none() && self.unknown.is_empty();
            let question = if is_idle { inbox.recv().map_err(|_| TryRecvError::Disconnected) } else { inbox.try_recv() };
            // One small step at a time, so that a new question never waits.
            let goes_on = match question {
                Ok(question) => self.take(question),
                Err(TryRecvError::Disconnected) => return,
                Err(TryRecvError::Empty) if self.naming.is_some() => self.go_on_naming(),
                Err(TryRecvError::Empty) if self.in_book.is_some() => self.go_on_in_book(),
                Err(TryRecvError::Empty) if self.everywhere.is_some() => self.go_on_everywhere(),
                Err(TryRecvError::Empty) => {
                    self.index_next();
                    true
                }
            };
            if !goes_on {
                return;
            }
        }
    }

    fn say(&self, reply: Reply) -> bool {
        self.replies.send_blocking(reply).is_ok()
    }

    fn book(&mut self, path: &Path) -> Option<&mut Book> {
        if self.open.as_ref().is_none_or(|(open, _)| open != path) {
            self.open = Some((path.to_owned(), open(path, &self.store)?));
        }
        self.open.as_mut().map(|(_, book)| book)
    }

    fn take(&mut self, question: Question) -> bool {
        match question {
            Question::InBook { number, path, text } => {
                self.in_book = None;
                let Some(query) = Query::new(&text) else { return self.say(Reply::Found { number, hits: Vec::new(), anchors: Anchors::new(), is_last: true }) };
                let print = File::open(&path).ok().and_then(|mut file| recto_core::fingerprint(&mut file).ok());
                let known = print.zip(self.index.as_ref()).and_then(|(print, index)| index.chapters(&print, &query).ok()?);
                let Some(count) = self.book(&path).map(|book| book.chapter_count() as u32) else {
                    return self.say(Reply::Found { number, hits: Vec::new(), anchors: Anchors::new(), is_last: true });
                };
                let chapters = known.map_or_else(|| (0..count).collect(), VecDeque::from);
                self.in_book = Some(InBook { number, path, query, chapters, room: LIMIT });
                true
            }
            Question::Everywhere { number, text } => {
                self.everywhere = None;
                let Some(query) = Query::new(&text) else { return self.say(Reply::LookedEverywhere { number }) };
                let known = self.store.fingerprints().unwrap_or_default();
                let mut chapters = HashMap::new();
                let mut missing: HashSet<String> = known.iter().map(|(print, _)| print.clone()).collect();
                if let Some(index) = &self.index
                    && let Ok(waiting) = index.missing(missing.iter().cloned().collect())
                    && let Ok(found) = index.search(&query)
                {
                    missing = waiting.into_iter().collect();
                    chapters = found.into_iter().collect();
                }
                // First the ones that are certain to be quick.
                let sure = known.iter().filter_map(|(print, id)| Some((*id, Some(chapters.remove(print)?))));
                let mut books: VecDeque<_> = sure.collect();
                books.extend(known.iter().filter(|(print, _)| missing.contains(print) && !self.unreadable.contains(print)).map(|(_, id)| (*id, None)));
                self.everywhere = Some(Everywhere { number, query, books });
                true
            }
            Question::Word { number, path, text, before } => {
                self.naming = None;
                let entries = self.look_up(&text);
                if let Some(query) = Query::new(&text).filter(|_| looks_like_name(&text)) {
                    self.naming = Some(Naming { number, path, query, cased: true, next: 0, before, mentions: Mentions::new(RECENT), anchors: Anchors::new() });
                }
                self.say(Reply::Meaning { number, entries })
            }
            Question::CatchUp => {
                if let (Some(index), Ok(known)) = (&mut self.index, self.store.fingerprints()) {
                    let prints: Vec<String> = known.iter().map(|(print, _)| print.clone()).collect();
                    _ = index.keep(&prints);
                    let missing: HashSet<String> = index.missing(prints).unwrap_or_default().into_iter().collect();
                    let is_new = |print: &String| missing.contains(print) && !self.unreadable.contains(print);
                    self.unknown = known.into_iter().filter(|(print, _)| is_new(print)).collect();
                }
                true
            }
        }
    }

    fn look_up(&mut self, text: &str) -> Vec<Entry> {
        if self.dictionary.is_none() {
            self.dictionary = Dictionary::open(Cursor::new(ENGLISH)).ok();
        }
        self.dictionary.as_mut().and_then(|dictionary| dictionary.look_up(text).ok()).unwrap_or_default()
    }

    fn go_on_in_book(&mut self) -> bool {
        let Some(mut job) = self.in_book.take() else { return true };
        let (mut hits, mut anchors) = (Vec::new(), Anchors::new());
        while hits.is_empty()
            && let Some(index) = job.chapters.pop_front()
        {
            let chapter = self.book(&job.path).and_then(|book| book.chapter(index as usize).ok());
            if let Some(chapter) = chapter {
                SearchText::new(chapter.text()).find(&job.query, index, job.room, &mut hits);
                if !hits.is_empty() {
                    anchors.insert(index as usize, places(&chapter));
                }
            }
            // Long stretches without a hit must not hold up a new question.
            if index % 8 == 7 {
                break;
            }
        }
        job.room -= hits.len();
        let is_last = job.chapters.is_empty() || job.room == 0;
        if hits.is_empty() && !is_last {
            self.in_book = Some(job);
            return true;
        }
        let goes_on = self.say(Reply::Found { number: job.number, hits, anchors, is_last });
        if !is_last {
            self.in_book = Some(job);
        }
        goes_on
    }

    fn go_on_everywhere(&mut self) -> bool {
        let Some(mut job) = self.everywhere.take() else { return true };
        let Some((id, chapters)) = job.books.pop_front() else { return self.say(Reply::LookedEverywhere { number: job.number }) };
        let (mut hits, mut count) = (Vec::new(), 0);
        if let Some(mut book) = self.file(id).and_then(|path| open(&path, &self.store)) {
            for index in chapters.unwrap_or_else(|| (0..book.chapter_count() as u32).collect()) {
                let Ok(chapter) = book.chapter(index as usize) else { continue };
                count += SearchText::new(chapter.text()).find(&job.query, index, FEW - hits.len(), &mut hits);
            }
        }
        let goes_on = count == 0 || self.say(Reply::FoundIn { number: job.number, book: id, hits, count });
        self.everywhere = Some(job);
        goes_on
    }

    fn go_on_naming(&mut self) -> bool {
        let Some(mut job) = self.naming.take() else { return true };
        let index = job.next;
        if let Some(chapter) = self.book(&job.path).and_then(|book| book.chapter(index).ok()) {
            let before = (index == job.before.0).then_some(job.before.1);
            SearchText::new(chapter.text()).mentions(&job.query, index as u32, before, job.cased, &mut job.mentions);
            job.anchors.insert(index, places(&chapter));
        }
        if index >= job.before.0 {
            return self.say(Reply::Name { number: job.number, mentions: job.mentions, anchors: job.anchors });
        }
        job.next += 1;
        self.naming = Some(job);
        true
    }

    fn file(&self, book: i64) -> Option<PathBuf> {
        self.store.files(book).ok()?.into_iter().map(PathBuf::from).find(|path| path.is_file())
    }

    fn index_next(&mut self) {
        let Some((print, id)) = self.unknown.pop_front() else { return };
        // Nobody waits for this, so everything else may go first.
        let read = self.file(id).and_then(|path| open(&path, &self.store)).map(|mut book| index_words(&mut book));
        let added = read.zip(self.index.as_mut()).map(|(words, index)| index.add(&print, &words));
        if !matches!(added, Some(Ok(()))) {
            self.unreadable.insert(print);
        }
    }
}

/// Whether selected text looks like the name of someone or somewhere: a few
/// words with capitals, such as "Pip", "Miss Havisham" or "Isle of Man". The
/// same rule as on the phone.
pub fn looks_like_name(text: &str) -> bool {
    let length = text.chars().count();
    if !(2..=40).contains(&length) || text.contains('\n') {
        return false;
    }
    let words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    let capital = |word: &&str| word.chars().next().is_some_and(char::is_uppercase);
    (1..=4).contains(&words.len())
        && words.first().is_some_and(capital)
        && words.last().is_some_and(capital)
        && words.iter().all(|word| capital(word) || word.chars().count() <= 3)
}

/// Whether it is used as a name so far. Words that are also written small are
/// ordinary words, and so is a new one that the dictionary knows in small
/// letters.
pub fn is_name(mentions: &Mentions, entries: &[Entry]) -> bool {
    if mentions.uncased * 4 > mentions.count {
        return false;
    }
    mentions.count >= 2 || entries.iter().all(|entry| !entry.word.starts_with(char::is_lowercase))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn names_are_told_from_words() {
        for name in ["Pip", "Miss Havisham", "Isle of Man"] {
            assert!(looks_like_name(name), "{name}");
        }
        for other in ["pip", "The end", "I", "", "One Two Three Four Five", "A\nB"] {
            assert!(!looks_like_name(other), "{other}");
        }
    }

    fn next(replies: &async_channel::Receiver<Reply>) -> Reply {
        for _ in 0..500 {
            if let Ok(reply) = replies.try_recv() {
                return reply;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no reply");
    }

    #[test]
    fn finds_words_with_and_without_an_index() {
        let folder = std::env::temp_dir().join(format!("recto-scholar-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let book = folder.join("walk.txt");
        std::fs::write(&book, "Anna met Boris at the lighthouse.\n\nLater Boris went home. The lighthouse was dark, and Boris slept.").unwrap();
        let library = folder.join("library.db");
        let mut store = Store::open(&library.to_string_lossy()).unwrap();
        let print = recto_core::fingerprint(&mut File::open(&book).unwrap()).unwrap();
        let identity = recto_core::Identity { fingerprint: print, title: "Walk".into(), ..Default::default() };
        let (id, _) = store.record_open(&identity, &book.to_string_lossy(), 1).unwrap();

        let (ask, replies) = start(library, folder.join("search.db"));
        for indexed in [false, true] {
            if indexed {
                ask.send(Question::CatchUp).unwrap();
                std::thread::sleep(Duration::from_millis(300));
            }
            ask.send(Question::InBook { number: 1, path: book.clone(), text: "LIGHTHOUSE".into() }).unwrap();
            let mut found = Vec::new();
            loop {
                let Reply::Found { number: 1, hits, is_last, .. } = next(&replies) else { panic!("something else") };
                found.extend(hits);
                if is_last {
                    break;
                }
            }
            assert_eq!(found.len(), 2, "indexed: {indexed}");
            ask.send(Question::Everywhere { number: 2, text: "boris".into() }).unwrap();
            assert!(matches!(next(&replies), Reply::FoundIn { number: 2, book, count: 3, .. } if book == id));
            assert!(matches!(next(&replies), Reply::LookedEverywhere { number: 2 }));
        }

        // Only what comes before the place counts.
        ask.send(Question::Word { number: 3, path: book.clone(), text: "Boris".into(), before: (0, 38) }).unwrap();
        assert!(matches!(next(&replies), Reply::Meaning { number: 3, .. }));
        let Reply::Name { number: 3, mentions, .. } = next(&replies) else { panic!("something else") };
        assert_eq!(mentions.count, 1);
        ask.send(Question::Word { number: 4, path: book, text: "lighthouse".into(), before: (0, 0) }).unwrap();
        assert!(matches!(next(&replies), Reply::Meaning { number: 4, entries } if !entries.is_empty()));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
