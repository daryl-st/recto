//! Everything slow happens here, on a thread of its own: opening books,
//! laying out chapters, reading pictures and saving the place.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::RenderImage;
use image::{Frame, ImageReader, Limits, RgbaImage};
use recto_core::{Annotation, Book, Chapter, Identity, NORMALIZER_VERSION, PageContent, Position, Store, TocEntry, fingerprint};
use recto_typeset::{Format, Page, Typesetter};

use crate::clock::Read;
use crate::diary::Speed;
use crate::librarian::Errand;
use crate::reader::pages;
use crate::speech::{Sentence, body_of, sentences};
use crate::tiles::{self, Area, Drawing, Drawn, Finish, Kept, Tile, WHOLE};

/// A picture larger than this is not worth the memory.
const LARGEST: u32 = 12_000;
/// Parsed chapters kept at hand.
const KEPT: usize = 6;

/// A place in the book, as chapter and offset.
pub type Place = (usize, u32);

pub enum Ask {
    /// A book, and the password of a locked one if it was typed. One that is
    /// only made ready does not count as opened until it is entered.
    Open { path: PathBuf, password: Option<String>, counts: bool },
    /// The book that was made ready is being read now.
    Entered,
    /// Time spent reading, and what was read in it.
    Read(Read),
    /// Asks where the library has the open book, after it was synced.
    Elsewhere,
    /// Fonts that were added just now.
    Fonts(Vec<&'static [u8]>),
    /// Lay out these chapters, most wanted first. Replaces what was wanted before.
    Want(Format, Vec<usize>),
    /// A picture, how wide it is shown, and what it is shown on.
    Picture(Arc<str>, u32, Tone),
    /// Parts of fixed pages, most wanted first. Replaces what was wanted before.
    Tiles(Vec<Tile>, Finish),
    /// The same as large as it gets.
    Enlarge(Arc<str>, u32, Tone),
    /// Where a share of a chapter is.
    Within(usize, f32),
    /// What there is to read aloud in a chapter.
    Prose(usize),
    Follow { link: Arc<str>, label: String, format: Format },
    /// Where a named place in a chapter is.
    Anchor(usize, String),
    Save(Place, f32),
    /// A few lines from a place on, as wide as this format.
    Passage(Place, Format, usize),
    /// Saves a mark and what it says, or changes the one with its id.
    Mark(Annotation),
    Unmark(i64),
    /// Reads the marks again, after they changed elsewhere.
    Marks,
    /// Has the library look again, once everything before it is done.
    Settle,
    /// Answers once everything before it is done.
    Finish(Sender<()>),
}

/// What pictures are shown on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    /// Takes the place of white around a drawing.
    pub paper: u32,
    /// White as it is in every other picture.
    pub white: u32,
}

pub enum Answer {
    Opened(Opened),
    /// The book that was asked for cannot be shown. The other one stays.
    Failed(String),
    /// It needs a password, or another one than was typed.
    Locked { path: PathBuf, wrong: bool },
    Laid(Arc<Laid>),
    /// Nothing if that part cannot be drawn.
    Tile(Tile, Finish, Option<Arc<RenderImage>>),
    Picture(Arc<str>, Tone, Option<Arc<RenderImage>>),
    Large(Arc<str>, Option<Arc<RenderImage>>),
    Prose(usize, Vec<Sentence>),
    /// How fast the reader has read lately.
    Speed(Option<Speed>),
    /// A link leads here.
    Leads(Place),
    /// A link leads to a footnote, which is set as one page.
    Note(Page, Place),
    Passage(Option<Page>),
    /// Where the library has the open book, and how far that is.
    Elsewhere(Place, f32),
    /// Everything marked in a book, in reading order.
    Marks(i64, Vec<Annotation>),
}

pub struct Opened {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub language: String,
    pub toc: Vec<TocEntry>,
    pub weights: Vec<u64>,
    pub place: Place,
    pub path: PathBuf,
    pub marks: Vec<Annotation>,
    pub fixed: Option<Fixed>,
}

/// A book whose pages are what they are: a PDF or a comic. Each is a chapter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fixed {
    pub is_comic: bool,
    pub right_to_left: bool,
}

/// A chapter, ready to be drawn.
pub struct Laid {
    pub chapter: usize,
    pub format: Format,
    pub pages: Vec<Page>,
    pub length: u32,
    /// In UTF-16 code units, which is what every offset counts.
    pub text: Vec<u16>,
    /// Named places, for telling which section is being read.
    pub anchors: HashMap<String, u32>,
    /// Of a fixed page; nothing for others.
    pub size: (f32, f32),
    /// Left, top, right and bottom of the links on a fixed page.
    pub links: Vec<([f32; 4], Arc<str>)>,
}

impl Laid {
    /// A fixed page at another size.
    pub fn scaled(&self, by: f32) -> Self {
        Self {
            chapter: self.chapter,
            format: self.format.clone(),
            pages: self.pages.iter().map(|page| page.scaled(by)).collect(),
            length: self.length,
            text: self.text.clone(),
            anchors: HashMap::new(),
            size: (self.size.0 * by, self.size.1 * by),
            links: self.links.iter().map(|(area, target)| (area.map(|part| part * by), target.clone())).collect(),
        }
    }
}

struct Open {
    id: i64,
    identity: Identity,
    address: PathBuf,
    /// Was recorded as opened.
    counted: bool,
    book: Book,
    chapters: VecDeque<(usize, Arc<Chapter>)>,
    sizes: HashMap<String, Option<(f32, f32)>>,
    fixed: Option<Fixed>,
    kept: Kept,
    /// The parts of pages that have something on them.
    areas: HashMap<usize, Area>,
}

impl Open {
    /// A saved place, found again if books are read differently since.
    fn place(&mut self, position: &Position) -> Place {
        let index = (position.chapter as usize).min(self.book.chapter_count().saturating_sub(1));
        if position.normalizer != NORMALIZER_VERSION
            && !position.quote.is_empty()
            && let Some(chapter) = self.chapter(index)
        {
            return (index, chapter.relocate(position.offset, &position.quote));
        }
        (index, position.offset)
    }

    fn chapter(&mut self, index: usize) -> Option<Arc<Chapter>> {
        if let Some(at) = self.chapters.iter().position(|(i, _)| *i == index) {
            let known = self.chapters.remove(at)?;
            self.chapters.push_front(known);
        } else {
            self.chapters.push_front((index, Arc::new(self.book.chapter(index).ok()?)));
            self.chapters.truncate(KEPT);
        }
        self.chapters.front().map(|(_, chapter)| chapter.clone())
    }

    /// The sentences of a chapter. Printed pages lose their running heads.
    fn prose(&mut self, index: usize) -> Vec<Sentence> {
        let Some(chapter) = self.chapter(index) else { return Vec::new() };
        if self.fixed.is_none() {
            let has_words = |block: &&recto_core::Block| !matches!(block.kind, recto_core::BlockKind::Image { .. } | recto_core::BlockKind::Separator);
            return chapter.blocks.iter().filter(has_words).flat_map(|block| sentences(block.start, &block.text)).collect();
        }
        let text = chapter.text();
        let mut nearby = Vec::new();
        for away in [-2, -1, 1, 2] {
            // Not kept, as only their edges are looked at.
            if let Some(page) = usize::try_from(index as i64 + away).ok().and_then(|page| self.book.chapter(page).ok()) {
                nearby.push((away, page.text()));
            }
        }
        let body = body_of(&text, &nearby);
        sentences(text[..body.start].encode_utf16().count() as u32, &text[body])
    }

    fn area(&mut self, page: usize) -> Area {
        *self.areas.entry(page).or_insert_with(|| tiles::filled(&mut self.book, page))
    }

    /// A fixed page with its letters and links, in the page's own units.
    fn leaf(&mut self, index: usize, format: Format) -> Laid {
        let text: Vec<u16> = self.chapter(index).map(|chapter| chapter.text().encode_utf16().collect()).unwrap_or_default();
        let pages = self.book.pages();
        // A damaged page still has its place in the book.
        let (mut size, mut boxes, mut links) = ((600.0, 800.0), Vec::new(), Vec::new());
        if let Some(pages) = pages
            && let Ok(found) = pages.size(index)
        {
            size = (found.width, found.height);
            boxes = pages.text(index).unwrap_or_default().boxes;
            links = pages.links(index).unwrap_or_default().into_iter().map(|link| (link.area, link.target.into())).collect();
        }
        if pages::crops(&format) {
            let [left, top, right, bottom] = self.area(index);
            let (x, y) = (left * size.0, top * size.1);
            boxes.iter_mut().for_each(|letter| *letter = [letter[0] - x, letter[1] - y, letter[2] - x, letter[3] - y]);
            links.iter_mut().for_each(|(area, _): &mut ([f32; 4], Arc<str>)| *area = [area[0] - x, area[1] - y, area[2] - x, area[3] - y]);
            size = ((right - left) * size.0, (bottom - top) * size.1);
        }
        let page = Page::traced(&text, &boxes, size.1);
        Laid { chapter: index, format, pages: vec![page], length: text.len() as u32, text, anchors: HashMap::new(), size, links }
    }

    fn size(&mut self, path: &str) -> Option<(f32, f32)> {
        if let Some(known) = self.sizes.get(path) {
            return *known;
        }
        let size = self.book.resource(path).ok().and_then(|data| {
            let (width, height) = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?.into_dimensions().ok()?;
            (width <= LARGEST && height <= LARGEST).then_some((width as f32, height as f32))
        });
        self.sizes.insert(path.to_owned(), size);
        size
    }

    fn picture(&mut self, path: &str, width: u32, tone: Tone) -> Option<Arc<RenderImage>> {
        let data = self.book.resource(path).ok()?;
        let mut pixels = decode(data, width)?;
        let white = if is_on_white(&pixels) { tone.paper } else { tone.white };
        if white != WHITE {
            print_on(&mut pixels, white);
        }
        Some(on_screen(pixels))
    }
}

/// Reads a picture and makes it no wider than this.
pub fn decode(data: Vec<u8>, width: u32) -> Option<RgbaImage> {
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST);
    limits.max_image_height = Some(LARGEST);
    limits.max_alloc = Some(512 << 20);
    reader.limits(limits);
    let mut picture = reader.decode().ok()?;
    if picture.width() > width.max(1) {
        picture = picture.thumbnail(width.max(1), u32::MAX);
    }
    Some(picture.into_rgba8())
}

pub fn on_screen(mut pixels: RgbaImage) -> Arc<RenderImage> {
    // GPUI wants blue first.
    pixels.pixels_mut().for_each(|pixel| pixel.0.swap(0, 2));
    Arc::new(RenderImage::new(vec![Frame::new(pixels)]))
}

/// The paper that leaves pictures as they are.
pub const WHITE: u32 = 0xff_ffff;

/// Whether a picture is a drawing on white, judged by its edge. Photographs
/// and paintings are not, and keep their colors.
fn is_on_white(pixels: &RgbaImage) -> bool {
    let (width, height) = pixels.dimensions();
    if width < 2 || height < 2 {
        return false;
    }
    let sides = (0..height).flat_map(|y| [(0, y), (width - 1, y)]);
    let edge = (0..width).flat_map(|x| [(x, 0), (x, height - 1)]).chain(sides);
    let white = edge.filter(|&(x, y)| pixels.get_pixel(x, y).0[..3].iter().all(|&part| part > 236)).count();
    white as f32 > 0.85 * 2.0 * (width + height) as f32
}

/// Lets the paper show through, as if the picture were printed on it.
pub fn print_on(pixels: &mut RgbaImage, paper: u32) {
    let [_, tone @ ..] = paper.to_be_bytes();
    for pixel in pixels.pixels_mut() {
        for (part, tone) in pixel.0.iter_mut().zip(tone) {
            *part = (u16::from(*part) * u16::from(tone) / 255) as u8;
        }
    }
}

/// Opens a book, with the password that was typed or the one that is known.
pub fn open_book(file: File, path: &Path, typed: Option<&str>, known: impl FnOnce() -> Option<String>) -> recto_core::Result<Book> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if let Some(typed) = typed {
        return Book::open_with_password(file, &name, Some(typed));
    }
    match Book::open(file, &name) {
        Err(recto_core::Error::Password) => {
            let known = known().ok_or(recto_core::Error::Password)?;
            Book::open_with_password(File::open(path)?, &name, Some(&known))
        }
        result => result,
    }
}

struct Worker {
    typesetter: Typesetter,
    store: Option<Store>,
    open: Option<Open>,
    want: Option<(Format, VecDeque<usize>)>,
    tiles: (VecDeque<Tile>, Finish),
    drawing: Drawing,
    /// Marks may have to move because the file changed. That can wait until
    /// the page is there.
    unchecked: bool,
    answers: async_channel::Sender<Answer>,
    librarian: Sender<Errand>,
}

/// Starts the worker. It ends when the sender is dropped.
pub fn start(library: PathBuf, fonts: &'static [&'static [u8]], librarian: Sender<Errand>, drawing: Drawing) -> (Sender<Ask>, async_channel::Receiver<Answer>) {
    let (asks, inbox) = channel();
    let (answers, outbox) = async_channel::unbounded();
    let work = move || {
        let store = Store::open(&library.to_string_lossy());
        if let Err(error) = &store {
            eprintln!("recto: places cannot be saved: {error}");
        }
        let mut typesetter = Typesetter::new(fonts.iter().copied());
        crate::fonts::files().into_iter().for_each(|file| typesetter.add(file));
        let mut worker =
            Worker { typesetter, store: store.ok(), open: None, want: None, tiles: Default::default(), drawing, unchecked: false, answers, librarian };
        worker.run(&inbox);
    };
    std::thread::Builder::new().name("worker".into()).spawn(work).expect("cannot start a thread");
    (asks, outbox)
}

/// The book that was read last, if its file is still there.
pub fn last_read(library: &Path) -> Option<PathBuf> {
    let books = Store::open(&library.to_string_lossy()).ok()?.books().ok()?;
    let last = books.into_iter().filter(|b| b.opened_at > 0 && !b.finished).max_by_key(|b| b.opened_at)?;
    Some(PathBuf::from(last.uri)).filter(|path| path.is_file())
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// The start of the text at an offset, to find the place again if books are
/// ever read differently. As long as on the phone.
fn quote(chapter: &Chapter, offset: u32) -> String {
    let units: Vec<u16> = chapter.text().encode_utf16().skip(offset as usize).take(40).collect();
    String::from_utf16_lossy(&units).trim_end_matches('\u{fffd}').to_owned()
}

fn between(chapter: &Chapter, start: u32, end: u32) -> String {
    let units: Vec<u16> = chapter.text().encode_utf16().skip(start as usize).take(end.saturating_sub(start) as usize).collect();
    String::from_utf16_lossy(&units)
}

impl Worker {
    fn run(&mut self, inbox: &Receiver<Ask>) {
        loop {
            // Whatever was asked comes before chapters that might be needed.
            let ask = if self.want.is_some() || self.unchecked || !self.tiles.0.is_empty() {
                match inbox.try_recv() {
                    Ok(ask) => Some(ask),
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                    Err(_) => return,
                }
            } else {
                match inbox.recv() {
                    Ok(ask) => Some(ask),
                    Err(_) => return,
                }
            };
            let alive = match ask {
                Some(ask) => self.answer(ask),
                None if !self.tiles.0.is_empty() => self.draw_next(),
                None if self.want.is_some() => self.lay_out_next(),
                None => self.check_marks(),
            };
            if !alive {
                return;
            }
        }
    }

    fn send(&self, answer: Answer) -> bool {
        self.answers.send_blocking(answer).is_ok()
    }

    fn answer(&mut self, ask: Ask) -> bool {
        match ask {
            Ask::Fonts(files) => {
                files.into_iter().for_each(|file| self.typesetter.add(file));
                true
            }
            Ask::Entered => {
                if let (Some(open), Some(store)) = (&mut self.open, &mut self.store)
                    && !std::mem::replace(&mut open.counted, true)
                {
                    _ = store.record_open(&open.identity, &open.address.to_string_lossy(), now());
                }
                true
            }
            Ask::Read(read) => {
                let day = crate::dates::number(crate::dates::today());
                if let Some(Err(error)) = self.store.as_ref().map(|store| store.add_reading(read.book, day, read.seconds, &read.steady)) {
                    eprintln!("recto: the time could not be saved: {error}");
                }
                true
            }
            Ask::Elsewhere => {
                let known = self.open.as_ref().and_then(|open| self.store.as_ref()?.known(&open.identity.fingerprint).ok()?);
                let (Some((_, position, progress)), Some(open)) = (known, &mut self.open) else { return true };
                let place = open.place(&position);
                self.send(Answer::Elsewhere(place, progress))
            }
            Ask::Open { path, password, counts } => {
                let answer = self.open(&path, password.as_deref(), counts);
                self.send(answer.unwrap_or_else(Answer::Failed))
            }
            Ask::Tiles(tiles, finish) => {
                self.tiles = (tiles.into(), finish);
                true
            }
            Ask::Want(format, chapters) => {
                self.want = Some((format, chapters.into()));
                true
            }
            Ask::Picture(path, width, tone) => {
                let picture = self.open.as_mut().and_then(|open| open.picture(&path, width, tone));
                self.send(Answer::Picture(path, tone, picture))
            }
            Ask::Enlarge(path, width, tone) => {
                let picture = self.open.as_mut().and_then(|open| open.picture(&path, width, tone));
                self.send(Answer::Large(path, picture))
            }
            Ask::Prose(chapter) => {
                let sentences = self.open.as_mut().map(|open| open.prose(chapter)).unwrap_or_default();
                self.send(Answer::Prose(chapter, sentences))
            }
            Ask::Within(chapter, share) => {
                let length = self.open.as_mut().and_then(|open| open.chapter(chapter)).map_or(0, |chapter| chapter.length);
                self.send(Answer::Leads((chapter, (length as f32 * share) as u32)))
            }
            Ask::Follow { link, label, format } => self.follow(&link, &label, &format),
            Ask::Anchor(chapter, name) => {
                let laid = self.open.as_mut().and_then(|open| open.chapter(chapter));
                let offset = laid.and_then(|c| c.anchors.iter().find(|a| a.id == name).map(|a| a.offset));
                self.send(Answer::Leads((chapter, offset.unwrap_or(0))))
            }
            Ask::Save(place, progress) => {
                self.save(place, progress);
                true
            }
            Ask::Passage(place, format, lines) => {
                let page = self.passage(place, &format, lines);
                self.send(Answer::Passage(page))
            }
            Ask::Mark(mark) => {
                self.mark(mark);
                self.tell_marks()
            }
            Ask::Unmark(id) => {
                if let Some(Err(error)) = self.store.as_ref().map(|store| store.remove_annotation(id)) {
                    eprintln!("recto: the mark could not be removed: {error}");
                }
                self.tell_marks()
            }
            Ask::Marks => self.tell_marks(),
            Ask::Settle => {
                _ = self.librarian.send(Errand::Refresh);
                true
            }
            Ask::Finish(done) => {
                _ = done.send(());
                true
            }
        }
    }

    fn open(&mut self, path: &Path, password: Option<&str>, counts: bool) -> Result<Answer, String> {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let say = |error: &dyn std::fmt::Display| format!("“{name}” cannot be opened: {error}");
        let mut file = File::open(path).map_err(|e| say(&e))?;
        let print = fingerprint(&mut file).map_err(|e| say(&e))?;
        // One that opened it before is kept in the library.
        let known = || self.store.as_ref()?.password(&print).ok()?;
        let mut book = match open_book(file, path, password, known) {
            Ok(book) => book,
            Err(recto_core::Error::Password) => return Ok(Answer::Locked { path: path.to_owned(), wrong: password.is_some() }),
            Err(recto_core::Error::Malformed(_)) => return Err(format!("“{name}” is damaged and cannot be opened.")),
            Err(error) => return Err(say(&error)),
        };
        if let (Some(password), Some(store)) = (password, &self.store) {
            _ = store.save_password(&print, password);
        }
        let fixed = book.pages().map(|pages| Fixed {
            is_comic: matches!(pages.content(0), PageContent::Image(_)),
            right_to_left: pages.is_right_to_left(),
        });
        let identity = Identity::new(&print, book.format(), book.metadata());
        let address = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        let known = self.store.as_ref().filter(|_| !counts).and_then(|store| store.known(&print).ok()?);
        let counted = known.is_none();
        let record = |store: &mut Store| store.record_open(&identity, &address.to_string_lossy(), now()).ok();
        let known = known.map(|(id, position, _)| (id, position));
        let (id, position) = known.or_else(|| self.store.as_mut().and_then(record)).unwrap_or_default();
        let mut open =
            Open { id, identity, address: address.clone(), counted, book, chapters: VecDeque::new(), sizes: HashMap::new(), fixed, kept: None, areas: HashMap::new() };
        let place = open.place(&position);
        let metadata = open.book.metadata();
        let opened = Opened {
            id,
            title: metadata.title.clone(),
            author: metadata.authors.join(", "),
            language: metadata.language.clone().unwrap_or_else(|| "en".into()),
            toc: open.book.toc().to_vec(),
            weights: open.book.chapter_weights(),
            place,
            path: address,
            marks: self.marks(id),
            fixed,
        };
        self.unchecked = true;
        self.open = Some(open);
        self.want = None;
        self.tiles.0.clear();
        Ok(Answer::Opened(opened))
    }

    fn marks(&self, book: i64) -> Vec<Annotation> {
        self.store.as_ref().and_then(|store| store.annotations(book).ok()).unwrap_or_default()
    }

    fn tell_marks(&self) -> bool {
        let Some(open) = &self.open else { return true };
        self.send(Answer::Marks(open.id, self.marks(open.id)))
    }

    /// How fast someone read in the last three months.
    fn speed(&self) -> Option<Speed> {
        let (today, store) = (crate::dates::number(crate::dates::today()), self.store.as_ref()?);
        let totals = store.period(today - 90, today + 1, 0, 0).ok()?.totals;
        crate::diary::speed(&totals)
    }

    /// What can wait until the page is there: how fast it will be read, and
    /// finding marks again in a file that is not quite the same as before.
    fn check_marks(&mut self) -> bool {
        self.unchecked = false;
        if !self.send(Answer::Speed(self.speed())) {
            return false;
        }
        let Some(open) = &self.open else { return true };
        let marks = self.marks(open.id);
        let (Some(open), Some(store)) = (&mut self.open, &self.store) else { return true };
        let moved = recto_core::relocate_annotations(&mut open.book, marks);
        if moved.is_empty() {
            return true;
        }
        for mark in &moved {
            _ = store.save_annotation(mark);
        }
        self.tell_marks()
    }

    /// The section and progress come with the mark; what it says is read here.
    fn mark(&mut self, mut mark: Annotation) {
        let (Some(store), Some(open)) = (&self.store, &mut self.open) else { return };
        mark.book = open.id;
        if let Some(chapter) = open.chapter(mark.chapter as usize) {
            mark.quote = if mark.is_bookmark() { quote(&chapter, mark.start) } else { between(&chapter, mark.start, mark.end) };
        }
        mark.normalizer = NORMALIZER_VERSION;
        if mark.created_at == 0 {
            mark.created_at = now();
        }
        if let Err(error) = store.save_annotation(&mark) {
            eprintln!("recto: the mark could not be saved: {error}");
        }
    }

    fn lay_out_next(&mut self) -> bool {
        let Some((format, chapters)) = &mut self.want else { return true };
        let Some(index) = chapters.pop_front() else {
            self.want = None;
            return true;
        };
        let format = format.clone();
        let Some(open) = &mut self.open else { return true };
        if open.fixed.is_some() {
            let leaf = open.leaf(index, format);
            return self.send(Answer::Laid(Arc::new(leaf)));
        }
        // A damaged chapter is an empty page, so that reading can go on.
        let chapter = open.chapter(index).unwrap_or_default();
        let pages = self.typesetter.pages(&chapter, &format, |path| open.size(path));
        self.send(Answer::Laid(Arc::new(Laid {
            chapter: index,
            format,
            pages,
            length: chapter.length,
            text: chapter.text().encode_utf16().collect(),
            anchors: chapter.anchors.iter().map(|anchor| (anchor.id.clone(), anchor.offset)).collect(),
            size: (0.0, 0.0),
            links: Vec::new(),
        })))
    }

    fn draw_next(&mut self) -> bool {
        let (Some(tile), finish) = (self.tiles.0.pop_front(), self.tiles.1) else { return true };
        let Some(open) = &mut self.open else { return true };
        let area = if finish.crop { open.area(tile.page) } else { WHOLE };
        match tiles::draw(&mut open.book, tile, finish, area, &self.drawing, &mut open.kept) {
            Drawn::Tile(picture) => self.send(Answer::Tile(tile, finish, picture)),
            Drawn::Stopped => true,
        }
    }

    /// Sets the lines from a place on, without laying out the whole chapter.
    fn passage(&mut self, place: Place, format: &Format, lines: usize) -> Option<Page> {
        let chapter = self.open.as_mut()?.chapter(place.0)?;
        let has_text = |block: &&recto_core::Block| !matches!(block.kind, recto_core::BlockKind::Image { .. });
        let first = chapter.blocks.iter().rposition(|block| block.start <= place.1).unwrap_or(0);
        let blocks: Vec<_> = chapter.blocks[first.min(chapter.blocks.len())..].iter().filter(has_text).take(lines + 1).cloned().collect();
        let length = blocks.last().map_or(0, |block| block.start + block.text.encode_utf16().count() as u32);
        let format = Format { height: 100_000.0, ..format.clone() };
        let few = Chapter { blocks, length, ..Chapter::default() };
        let mut page = self.typesetter.pages(&few, &format, |_| None).into_iter().next()?;
        let top = page.runs.iter().filter(|run| run.start <= place.1).map(|run| run.baseline).fold(0.0, f32::max);
        let top = if top > 0.0 { top } else { page.runs.first()?.baseline };
        let grid = (format.size * format.line).round();
        let (up, end) = (top - format.size, top + grid * (lines as f32 - 0.5));
        // Marks of footnotes stand a little higher than their line.
        page.runs.retain(|run| run.baseline > top - grid * 0.5 && run.baseline < end);
        for run in &mut page.runs {
            run.baseline -= up;
            run.glyphs.iter_mut().for_each(|glyph| glyph.y -= up);
        }
        page.rules.clear();
        Some(page)
    }

    fn follow(&mut self, link: &str, label: &str, format: &Format) -> bool {
        let Some(open) = &mut self.open else { return true };
        let Some((index, anchor)) = open.book.resolve_link(link) else { return true };
        let target = open.chapter(index);
        let offset = |chapter: &Chapter| {
            let anchor = anchor.as_ref()?;
            chapter.anchors.iter().find(|a| a.id == *anchor).map(|a| a.offset)
        };
        let place = (index, target.as_deref().and_then(offset).unwrap_or(0));
        if let Some((_, note)) = open.book.note(link, label)
            && let Some(page) = self.typesetter.pages(&note, format, |_| None).into_iter().next()
        {
            return self.send(Answer::Note(page, place));
        }
        self.send(Answer::Leads(place))
    }

    fn save(&mut self, place: Place, progress: f32) {
        let (Some(store), Some(open)) = (&self.store, &mut self.open) else { return };
        let quote = open.chapter(place.0).map(|chapter| quote(&chapter, place.1)).unwrap_or_default();
        let position = Position { chapter: place.0 as u32, offset: place.1, quote, normalizer: NORMALIZER_VERSION };
        if let Err(error) = store.save_position(open.id, &position, progress, now()) {
            eprintln!("recto: the place could not be saved: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_files_open_with_a_password_that_is_typed_or_known() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/tests/data/locked.pdf");
        let open = |typed: Option<&str>, known: Option<&str>| open_book(File::open(&path).unwrap(), &path, typed, || known.map(str::to_owned));
        assert!(matches!(open(None, None), Err(recto_core::Error::Password)));
        assert!(matches!(open(Some("wrong"), Some("open sesame")), Err(recto_core::Error::Password)));
        assert!(open(Some("open sesame"), None).is_ok());
        assert!(open(None, Some("open sesame")).is_ok_and(|mut book| book.pages().is_some()));
    }

    #[test]
    fn drawings_on_white_are_printed_on_the_paper() {
        let mut drawing = RgbaImage::from_pixel(20, 20, image::Rgba([255; 4]));
        drawing.put_pixel(10, 10, image::Rgba([0, 0, 0, 255]));
        assert!(is_on_white(&drawing));
        print_on(&mut drawing, 0xf0_e0c0);
        assert_eq!(drawing.get_pixel(0, 0).0, [0xf0, 0xe0, 0xc0, 255]);
        assert_eq!(drawing.get_pixel(10, 10).0, [0, 0, 0, 255]);
        assert!(!is_on_white(&RgbaImage::from_pixel(20, 20, image::Rgba([90, 120, 200, 255]))));
        assert!(!is_on_white(&RgbaImage::new(0, 0)));
    }
}
