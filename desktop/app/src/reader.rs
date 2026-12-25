//! The reader: one sheet with the book on it. Everything else waits at the
//! edges of the window until it is asked for.

mod finding;
mod marking;
mod pages;
mod words;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use gpui::{
    Role, 
    App, Context, CursorStyle, Entity, FocusHandle, ListAlignment, ListState, KeyDownEvent, MouseButton, MouseMoveEvent,
    Render, ScrollDelta, ScrollEvent, ScrollHandle, Stateful, TouchPhase, Window, canvas, div, linear_color_stop, linear_gradient, point,
    prelude::*, px, relative,
};
use recto_core::{Annotation, TocEntry};
use recto_typeset::{Format, Page, Run};

use crate::clock::{Clock, Read, Words, words};
use crate::desk::Desk;
use crate::draw::{Paint, Pictures};
use crate::field::{Field, Typed};
use crate::bar::{RAIL, frame, is_docked, left, out, pushed, top};
use crate::keys::{Command, Group, shown};
use crate::motion::Glide;
use crate::scholar::{Anchors, Question, Reply};
use crate::settings::{FAMILIES, Settings};
use crate::strip;
use crate::tiles::Drawing;
use crate::page;
use crate::press::{Button, scroller};
use crate::theme::{PALETTES, Palette, color, palette};
use crate::worker::{Answer, Ask, Laid, Opened, Place, WHITE};

pub use finding::{Part, snippet};
pub use marking::marker;
use finding::Search;
use pages::Fixtures;
use marking::{Card, Known, Press, Selection, Tint};

/// Around the sheet.
pub const FRAME: f32 = 8.0;
/// The pointer this close to a side brings in its panel.
pub const EDGE: f32 = 14.0;
pub const PANEL: f32 = 320.0;
const NOTE: f32 = 380.0;
/// Kept free for the footer below a strip.
const FOOT: f32 = 40.0;
/// How long a push on the touchpad rolls on.
const ROLL: Duration = Duration::from_millis(650);

/// A panel over the sheet, as far in as `part` of the way.
pub fn panel(inside: Stateful<gpui::Div>, is_left: bool, part: f32, top: f32, colors: Palette) -> Stateful<gpui::Div> {
    let away = px(FRAME - (PANEL + 2.0 * FRAME) * (1.0 - part));
    // Tab comes here before what lies behind.
    inside.tab_group().tab_index(-1).tab_stop(false).absolute().top(px(top.max(FRAME))).bottom(px(FRAME)).w(px(PANEL)).max_w(relative(0.92)).rounded(px(12.0)).occlude()
        .bg(color(colors.surface)).border_1().border_color(color(colors.line)).shadow_lg()
        .map(|panel| if is_left { panel.left(away) } else { panel.right(away) })
}

/// Which part of the window a book has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Half {
    Whole,
    First,
    Second,
}

/// Between two books that lie side by side.
const FOLD: f32 = 8.0;

/// Where a reader is, from the left of the window.
#[derive(Debug, Clone, Copy)]
pub struct Room {
    /// Everything that is its own, with what is around the sheet.
    pub from: f32,
    pub to: f32,
    /// The sheet.
    pub left: f32,
    pub right: f32,
}

impl Room {
    pub fn of(half: Half, window: &Window) -> Self {
        let width = f32::from(window.viewport_size().width);
        let (left, right) = (left(window), width - frame(window));
        let middle = ((left + right) / 2.0).round();
        match half {
            Half::Whole => Self { from: 0.0, to: width, left, right },
            Half::First => Self { from: 0.0, to: middle, left, right: middle - FOLD / 2.0 },
            Half::Second => Self { from: middle, to: width, left: middle + FOLD / 2.0, right },
        }
    }

    fn width(self) -> f32 {
        self.right - self.left
    }
}

/// The settings were changed here.
pub struct Changed;

impl gpui::EventEmitter<Changed> for Reader {}

/// Questions of the second reader are counted from here, so that the answers
/// find their way back.
pub const SECOND: u64 = 1 << 40;

/// The reader wants to go back to the shelf.
pub struct Leave;

impl gpui::EventEmitter<Leave> for Reader {}

/// Asks for the page with the shortcuts.
pub struct ShowKeys;

impl gpui::EventEmitter<ShowKeys> for Reader {}

struct Shelf {
    id: i64,
    path: PathBuf,
    title: String,
    author: String,
    language: String,
    toc: Vec<TocEntry>,
    weights: Vec<u64>,
}

/// Where to go once the chapter is there.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Going {
    To(Place),
    /// The last page of a chapter, for turning back into it.
    End(usize),
}

impl Going {
    fn chapter(self) -> usize {
        match self {
            Self::To((chapter, _)) | Self::End(chapter) => chapter,
        }
    }
}

/// A page on the sheet, and where it is.
#[derive(Clone)]
struct Piece {
    laid: Arc<Laid>,
    index: usize,
    left: f32,
    top: f32,
}

impl Piece {
    fn page(&self) -> &Page {
        &self.laid.pages[self.index]
    }

    /// Fixed pages have widths of their own.
    fn width(&self, desk: &Desk) -> f32 {
        if self.laid.size.0 > 0.0 { self.laid.size.0 } else { desk.width }
    }
}

/// What is on the sheet: the pages from this one on.
#[derive(Clone)]
struct Spread {
    laid: Arc<Laid>,
    at: usize,
    desk: Desk,
    /// When scrolling, how far down in the chapter the top of the text is.
    y: Option<f32>,
    /// Fixed pages that are turned, in their order.
    plates: Vec<Piece>,
}

impl Spread {
    fn pages(&self) -> &[Page] {
        let end = (self.at + self.desk.columns).min(self.laid.pages.len());
        &self.laid.pages[self.at.min(end)..end]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    Contents,
    Look,
}

pub struct Panel {
    pub glide: Glide,
    /// Came because the pointer touched the edge, so it leaves with it.
    pub by_edge: bool,
}

impl Panel {
    pub fn is_open(&self) -> bool {
        self.glide.target() > 0.0
    }
}

struct Note {
    page: Page,
    place: Place,
    /// Where the link is on the sheet.
    at: (f32, f32),
}

pub struct Reader {
    asks: Sender<Ask>,
    drawing: Drawing,
    /// Of a PDF or a comic.
    fixed: Option<Fixtures>,
    questions: Sender<Question>,
    pub settings: Settings,
    settings_path: PathBuf,
    pub focus: FocusHandle,
    book: Option<Shelf>,
    desk: Desk,
    /// Chapters laid out in the present format.
    laid: HashMap<usize, Arc<Laid>>,
    wanted: Vec<usize>,
    format: Option<Format>,
    shown: Option<Spread>,
    /// The pages before, fading out.
    leaving: Option<Spread>,
    turning: Glide,
    forward: bool,
    going: Option<Going>,
    /// Where reading is, which a new size or window must not move.
    place: Place,
    /// Places that links were followed from.
    back: Vec<Place>,
    pictures: Pictures,
    /// The paper that the pictures were made for.
    printed_on: u32,
    /// In reading order.
    marks: Vec<Annotation>,
    selection: Option<Selection>,
    press: Option<Press>,
    card: Option<Card>,
    known: Known,
    /// Counts what was looked up.
    asked: u64,
    /// The highlighter used last.
    marker: u32,
    writing: Entity<Field>,
    typing: Entity<Field>,
    search: Search,
    /// Named places in chapters that were looked through.
    anchors: Anchors,
    part: Part,
    /// Where to go in the book that is being opened, and what to look for.
    then: Option<(Place, String)>,
    contents: Panel,
    look: Panel,
    toc_scroll: ScrollHandle,
    /// The entry the rail shows.
    toc_at: usize,
    marks_scroll: ScrollHandle,
    look_scroll: ScrollHandle,
    note: Option<Note>,
    clicked: (f32, f32),
    over_link: bool,
    over_text: bool,
    over_ribbon: bool,
    wheel: f32,
    wheel_at: Instant,
    turned_by_wheel: bool,
    /// Scrolling under way, and how much of it is done.
    rolling: Glide,
    rolled: f32,
    /// Pixels a second on the touchpad.
    speed: f32,
    /// Reading went on since the place was saved last.
    moved: bool,
    /// The place up to which words were counted.
    counted: Place,
    clock: Clock,
    is_in_view: bool,
    /// A field was left with the keyboard.
    wants_focus: bool,
    /// The place moved, and is saved in a moment.
    saving: bool,
    pub first_frame: bool,
    pub half: Half,
    /// It has the keys, of two that lie side by side.
    pub is_active: bool,
}

impl Reader {
    pub fn new(asks: Sender<Ask>, drawing: Drawing, questions: Sender<Question>, settings: Settings, settings_path: PathBuf, cx: &mut Context<Self>) -> Self {
        let panel = || Panel { glide: Glide::still(0.0), by_edge: false };
        let colors = palette("Auto", gpui::WindowAppearance::Light);
        let writing = cx.new(|cx| Field::new("Your note", colors, cx).many());
        let typing = cx.new(|cx| Field::new("Words in this book", colors, cx));
        cx.subscribe(&writing, |this, _, typed: &Typed, cx| {
            if matches!(typed, Typed::Done) {
                this.put_away(cx);
                this.wants_focus = true;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&typing, |this, _, typed: &Typed, cx| match typed {
            Typed::Changed => this.search_typed(cx),
            Typed::Done => this.next_hit(true, cx),
        })
        .detach();
        Self {
            desk: Desk::new(1000.0, 700.0, &settings),
            asks,
            drawing,
            fixed: None,
            questions,
            settings,
            settings_path,
            focus: cx.focus_handle(),
            book: None,
            laid: HashMap::new(),
            wanted: Vec::new(),
            format: None,
            shown: None,
            leaving: None,
            turning: Glide::still(1.0),
            forward: true,
            going: None,
            place: (0, 0),
            back: Vec::new(),
            pictures: Pictures::new(),
            printed_on: WHITE,
            marks: Vec::new(),
            selection: None,
            press: None,
            card: None,
            known: Known::default(),
            asked: 0,
            marker: 0,
            writing,
            typing,
            search: Search { text: String::new(), hits: Vec::new(), at: None, number: 0, is_done: true, list: ListState::new(0, ListAlignment::Top, px(300.0)) },
            anchors: Anchors::new(),
            part: Part::Contents,
            then: None,
            wants_focus: false,
            contents: panel(),
            look: panel(),
            toc_scroll: ScrollHandle::new(),
            toc_at: 0,
            marks_scroll: ScrollHandle::new(),
            look_scroll: ScrollHandle::new(),
            note: None,
            clicked: (0.0, 0.0),
            over_link: false,
            over_text: false,
            over_ribbon: false,
            wheel: 0.0,
            wheel_at: Instant::now(),
            turned_by_wheel: false,
            rolling: Glide::still(0.0),
            rolled: 0.0,
            speed: 0.0,
            moved: false,
            counted: (0, 0),
            clock: Clock::new(),
            is_in_view: false,
            saving: false,
            first_frame: true,
            half: Half::Whole,
            is_active: true,
        }
    }

    /// Another one, for a book beside this one.
    pub fn second(&self, asks: Sender<Ask>, drawing: Drawing, cx: &mut Context<Self>) -> Self {
        let mut other = Self::new(asks, drawing, self.questions.clone(), self.settings.clone(), self.settings_path.clone(), cx);
        (other.half, other.asked, other.search.number, other.first_frame) = (Half::Second, SECOND, SECOND, false);
        other
    }

    /// Takes over what was changed in the other one.
    pub fn adopt(&mut self, settings: &Settings, cx: &mut Context<Self>) {
        if self.settings != *settings {
            self.settings = settings.clone();
            cx.notify();
        }
    }

    fn room(&self, window: &Window) -> Room {
        Room::of(self.half, window)
    }

    /// The rail is that of the first book.
    fn is_docked(&self) -> bool {
        self.half != Half::Second && is_docked()
    }

    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        // A note being written belongs to the book before.
        self.put_away(cx);
        self.then = None;
        self.save();
        self.unlock(path, None);
    }

    /// Has a book ready, without counting it as opened.
    pub fn make_ready(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.put_away(cx);
        self.then = None;
        self.save();
        _ = self.asks.send(Ask::Open { path, password: None, counts: false });
        self.drawing.stop_unless(&[]);
    }

    pub fn path(&self) -> Option<&PathBuf> {
        self.book.as_ref().map(|book| &book.path)
    }

    /// The book comes into view, and reading begins.
    pub fn enter(&mut self) {
        self.is_in_view = true;
        if let Some(book) = &self.book {
            _ = self.asks.send(Ask::Entered);
            let read = self.clock.stop(self.sides(), Instant::now());
            self.clock.start(book.id, Instant::now());
            self.tell_read(read);
        }
    }

    /// The window is looked at, or is not any more.
    pub fn attend(&mut self, attends: bool) {
        if attends {
            self.clock.resume(Instant::now());
        } else {
            let read = self.clock.pause(self.sides(), Instant::now());
            self.tell_read(read);
        }
    }

    fn tell_read(&self, read: Option<Read>) {
        if let Some(read) = read {
            _ = self.asks.send(Ask::Read(read));
        }
    }

    /// Asks whether reading went on elsewhere.
    pub fn ask_elsewhere(&self) {
        _ = self.asks.send(Ask::Elsewhere);
    }

    /// How many pages are seen at once.
    fn sides(&self) -> u32 {
        self.shown.as_ref().map_or(1, |shown| shown.plates.len().max(if shown.y.is_some() { 1 } else { shown.desk.columns })) as u32
    }

    /// The words from the place counted last to where reading is now, or
    /// nothing if that is not reading on: going back, or jumping ahead.
    fn words_since(&self) -> Option<Words> {
        let (from, to) = (self.counted, self.place);
        if to < from || to.0 > from.0 + self.sides() as usize {
            return None;
        }
        let mut sum = Words::default();
        for chapter in from.0..=to.0 {
            let text = &self.laid.get(&chapter)?.text;
            let start = if chapter == from.0 { from.1 as usize } else { 0 };
            let end = if chapter == to.0 { to.1 as usize } else { text.len() };
            sum += words(text.get(start.min(text.len())..end.min(text.len()))?);
        }
        Some(sum)
    }

    /// Opens a book, with the password that was typed for it.
    pub fn unlock(&self, path: PathBuf, password: Option<String>) {
        _ = self.asks.send(Ask::Open { path, password, counts: true });
        self.drawing.stop_unless(&[]);
    }

    /// Opens a book at a place, and looks for some words in it.
    pub fn open_at(&mut self, path: PathBuf, place: Place, text: &str, cx: &mut Context<Self>) {
        self.open(path, cx);
        self.then = Some((place, text.to_owned()));
    }

    /// The same if that book is open already.
    pub fn show_place(&mut self, place: Place, text: &str, cx: &mut Context<Self>) {
        self.typing.update(cx, |field, cx| field.fill(text, cx));
        self.search_typed(cx);
        self.jump(place, cx);
    }

    /// Has the marks read again, after they changed elsewhere.
    pub fn marks_changed(&self) {
        _ = self.asks.send(Ask::Marks);
    }

    /// The book that is open, and where reading is in it.
    pub fn reading(&self) -> Option<(i64, Place)> {
        self.book.as_ref().map(|book| (book.id, self.place))
    }

    /// Letters go into a field now.
    pub fn is_typing(&self, window: &Window, cx: &gpui::App) -> bool {
        [&self.typing, &self.writing].iter().any(|field| field.read(cx).focus.is_focused(window))
    }

    pub fn is_writing(&self) -> bool {
        self.card == Some(Card::Writing)
    }

    /// The text on the page, for a screen reader. A new page is a new element,
    /// so that it is read out.
    fn spoken(&self, window: &Window) -> Option<Stateful<gpui::Div>> {
        let shown = self.shown.as_ref().filter(|_| window.is_a11y_active())?;
        let pieces = self.pieces(shown, false);
        let start = pieces.first().map(|piece| (piece.laid.chapter as u64) << 32 | u64::from(piece.page().start))?;
        let text: Vec<String> = pieces.iter().map(|piece| words::slice(&piece.laid.text, piece.page().start..piece.page().end)).collect();
        Some(div().id(("page", start)).role(Role::Paragraph).aria_label(text.join("\n")).aria_active_descendant().absolute().size_full())
    }

    /// The part of the book that is being read.
    pub fn part_now(&self) -> Option<String> {
        self.toc().get(self.entry()).map(|entry| entry.title.trim().to_owned()).filter(|title| !title.is_empty())
    }

    pub fn toc(&self) -> &[TocEntry] {
        self.book.as_ref().map_or(&[], |book| &book.toc)
    }

    /// The format of a few lines of this book on another page.
    pub fn format_of(&self, width: f32) -> Option<Format> {
        Some(Format {
            width: width.floor(),
            height: 1000.0,
            size: 19.0,
            line: 1.55,
            justify: self.settings.justify,
            book_style: false,
            family: FAMILIES[self.settings.family].1.into(),
            language: self.book.as_ref()?.language.clone(),
        })
    }

    pub fn ask_for_passage(&self, place: Place, format: Format, lines: usize) {
        _ = self.asks.send(Ask::Passage(place, format, lines));
    }

    pub fn name_window(&self, window: &mut Window) {
        if let Some(book) = &self.book {
            window.set_window_title(&format!("{} · Recto", book.title));
        }
    }

    /// Saves the place, and has the shelf show it.
    pub fn settle(&mut self, cx: &mut Context<Self>) {
        self.put_away(cx);
        self.save();
        self.is_in_view = false;
        let read = self.clock.stop(self.sides(), Instant::now());
        self.tell_read(read);
        _ = self.asks.send(Ask::Settle);
    }

    // What the worker says.

    pub fn hear(&mut self, answer: Answer, window: &mut Window, cx: &mut Context<Self>) {
        match answer {
            Answer::Opened(book) => self.opened(book, window, cx),
            Answer::Marks(book, marks) => {
                if self.book.as_ref().is_some_and(|open| open.id == book) {
                    self.marks = marks;
                }
            }
            // The window shows these.
            Answer::Failed(_) | Answer::Locked { .. } | Answer::Passage(_) | Answer::Elsewhere(..) => {}
            Answer::Tile(tile, print, picture) => self.tile_came(tile, print, picture),
            Answer::Laid(laid) => {
                if Some(&laid.format) == self.format.as_ref() {
                    if let Some(fixed) = &mut self.fixed {
                        fixed.learn(&laid);
                    }
                    self.laid.insert(laid.chapter, laid);
                    self.arrive(cx);
                }
            }
            Answer::Picture(path, paper, picture) => {
                if paper == self.printed_on {
                    self.pictures.insert(path, picture);
                }
            }
            Answer::Leads(place) => self.jump(place, cx),
            Answer::Note(page, place) => self.note = Some(Note { page, place, at: self.clicked }),
        }
        cx.notify();
    }

    pub fn learned(&mut self, reply: Reply, cx: &mut Context<Self>) {
        match reply {
            Reply::Found { number, hits, anchors, is_last } => {
                self.anchors.extend(anchors);
                self.found(number, hits, is_last);
            }
            Reply::Meaning { number, entries } => self.learn(number, Some(entries), None),
            Reply::Name { number, mentions, anchors } => {
                self.anchors.extend(anchors);
                self.learn(number, None, Some(mentions));
            }
            // The page with all books shows these.
            Reply::FoundIn { .. } | Reply::LookedEverywhere { .. } => {}
        }
        cx.notify();
    }

    fn opened(&mut self, mut book: Opened, window: &mut Window, cx: &mut Context<Self>) {
        let then = self.then.take();
        if let Some((place, _)) = &then {
            book.place = *place;
        }
        (self.selection, self.card, self.press) = (None, None, None);
        self.marks = std::mem::take(&mut book.marks);
        self.reset_parts(cx);
        for picture in self.pictures.drain().filter_map(|(_, picture)| picture) {
            _ = window.drop_image(picture);
        }
        if let Some(fixed) = self.fixed.take() {
            fixed.close(window);
        }
        self.fixed = book.fixed.map(Fixtures::new);
        self.stop();
        self.place = book.place;
        self.going = Some(Going::To(book.place));
        (self.moved, self.counted) = (false, book.place);
        self.book = Some(Shelf { id: book.id, path: book.path, title: book.title, author: book.author, language: book.language, toc: book.toc, weights: book.weights });
        self.laid.clear();
        self.anchors.clear();
        self.wanted.clear();
        self.back.clear();
        (self.shown, self.leaving, self.format, self.note) = (None, None, None, None);
        if let Some((_, text)) = then.filter(|(_, text)| !text.is_empty()) {
            self.typing.update(cx, |field, cx| field.fill(&text, cx));
            self.search_typed(cx);
        }
    }

    /// Shows the chapter that was waited for, if it is there now.
    fn arrive(&mut self, cx: &mut Context<Self>) {
        if self.fixed.is_some() {
            return self.arrive_at_page(cx);
        }
        let going = self.going.unwrap_or(Going::To(self.place));
        let is_current = self.shown.as_ref().is_some_and(|s| Some(&s.laid.format) == self.format.as_ref());
        if self.going.is_none() && is_current {
            return;
        }
        let Some(laid) = self.laid.get(&going.chapter()).cloned() else { return };
        let step = self.desk.columns;
        let at = match going {
            Going::To((_, offset)) => laid.pages.iter().rposition(|page| page.start <= offset).unwrap_or(0),
            Going::End(_) => laid.pages.len() - 1,
        } / step
            * step;
        // A new size or look replaces the page; a turn fades.
        let turns = self.going.take().is_some() && is_current;
        let place = match going {
            Going::To(place) => place,
            Going::End(chapter) => (chapter, laid.pages[at].start),
        };
        let y = self.settings.scroll.then(|| match going {
            Going::To((_, offset)) => strip::height_of(&laid.pages, offset),
            Going::End(_) => (strip::tall(&laid.pages) - self.desk.height).max(0.0),
        });
        self.stop();
        self.show(Spread { laid, at, desk: self.desk, y, plates: Vec::new() }, place, turns, cx);
    }

    fn show(&mut self, spread: Spread, place: Place, turns: bool, cx: &mut Context<Self>) {
        self.leaving = if turns { self.shown.take() } else { None };
        self.turning = Glide::still(if turns { 0.0 } else { 1.0 });
        self.turning.toward(1.0, !cx.reduce_motion());
        self.shown = Some(spread);
        self.note = None;
        // A card belongs to what is on the sheet; the selection stays, so that
        // Shift and a click can take it further.
        if self.card == Some(Card::Writing) {
            self.put_away(cx);
            self.wants_focus = true;
        }
        self.card = None;
        self.over_link = false;
        if self.place != place {
            self.place = place;
            self.moved = true;
            // Fixed pages are saved once the ones beside them are there too.
            if self.fixed.is_none() {
                self.save();
            }
        }
        self.prepare();
    }

    /// Saves the place if reading went on. One that only was looked at stays
    /// as it was: another device may be further by now.
    fn save(&mut self) {
        if self.book.is_none() || self.shown.is_none() {
            return;
        }
        let progress = self.progress();
        if std::mem::take(&mut self.moved) {
            let words = self.words_since();
            self.counted = self.place;
            if self.is_in_view {
                let read = self.clock.moved(words, self.sides(), Instant::now());
                self.tell_read(read);
            }
        } else if !self.is_in_view || self.place != (0, 0) || progress < 1.0 {
            // A book of a single page is read without ever turning one.
            return;
        }
        _ = self.asks.send(Ask::Save(self.place, progress));
    }

    pub fn finish(&mut self, cx: &mut Context<Self>) {
        self.drawing.stop_unless(&[]);
        self.put_away(cx);
        self.save();
        let read = self.clock.stop(self.sides(), Instant::now());
        self.tell_read(read);
        let (done, wait) = std::sync::mpsc::channel();
        if self.asks.send(Ask::Finish(done)).is_ok() {
            _ = wait.recv_timeout(Duration::from_secs(2));
        }
    }

    /// Share of the book that was read, up to the end of what is shown.
    fn progress(&self) -> f32 {
        let (Some(book), Some(shown)) = (&self.book, &self.shown) else { return 0.0 };
        let laid = &shown.laid;
        let end = shown.plates.last().map_or(laid.chapter, |piece| piece.laid.chapter) + 1;
        let is_last = end == book.weights.len() && match shown.y {
                Some(y) => y + shown.desk.height >= strip::tall(&laid.pages) - 1.0,
                None => shown.at + shown.desk.columns >= laid.pages.len(),
            };
        let within = if is_last {
            return 1.0;
        } else if self.fixed.is_some() {
            shown.y.map_or(0.0, |y| (y / strip::tall(&laid.pages).max(1.0)).clamp(0.0, 1.0))
        } else { self.place.1 as f32 / laid.length.max(1) as f32 };
        progress(&book.weights, laid.chapter, within)
    }

    /// Has the chapter being read and the ones around it laid out in time.
    fn prepare(&mut self) {
        let (Some(book), Some(format)) = (&self.book, &self.format) else { return };
        let chapter = self.going.map_or(self.place.0, Going::chapter);
        // Short chapters may follow each other on one strip.
        let after = if self.settings.scroll { 4 } else { 1 };
        let is_fixed = self.fixed.is_some();
        let near = [Some(chapter), Some(chapter + 1), chapter.checked_sub(1)].into_iter().chain((2..=after).map(|by| Some(chapter + by)));
        let near: Vec<usize> = if is_fixed { pages::near(chapter) } else { near.flatten().collect() };
        let near: Vec<usize> = near.into_iter().filter(|&c| c < book.weights.len()).collect();
        if let Some(fixed) = &mut self.fixed {
            fixed.keep(&near);
        }
        self.laid.retain(|index, _| near.contains(index));
        let missing: Vec<usize> = near.into_iter().filter(|index| !self.laid.contains_key(index)).collect();
        if missing != self.wanted && !missing.is_empty() {
            _ = self.asks.send(Ask::Want(format.clone(), missing.clone()));
        }
        self.wanted = missing;
    }

    /// Called with every frame: a new size or look means new pages.
    fn fit(&mut self, width: f32, height: f32, now: Instant, cx: &mut Context<Self>) {
        if self.fixed.is_some() {
            return self.fit_pages(width, height, now, cx);
        }
        let Some(book) = &self.book else { return };
        self.desk = Desk::new(width, height, &self.settings);
        let format = Format {
            width: self.desk.width,
            height: self.desk.height,
            size: self.settings.size as f32,
            line: self.settings.line(),
            justify: self.settings.justify,
            book_style: self.settings.book_style,
            family: FAMILIES[self.settings.family].1.into(),
            language: book.language.clone(),
        };
        if self.format.as_ref() != Some(&format) {
            self.format = Some(format);
            self.laid.clear();
            self.wanted.clear();
            self.leaving = None;
            self.note = None;
            self.prepare();
        } else if let Some(shown) = &mut self.shown
            && shown.laid.format == format
        {
            // The same pages in a wider or narrower window.
            if shown.desk.columns != self.desk.columns {
                shown.at = shown.at / self.desk.columns * self.desk.columns;
            }
            shown.desk = self.desk;
            if shown.y.is_some() != self.settings.scroll {
                shown.at = shown.laid.pages.iter().rposition(|page| page.start <= self.place.1).unwrap_or(0);
                shown.y = self.settings.scroll.then(|| strip::height_of(&shown.laid.pages, self.place.1));
                self.prepare();
            }
        }
    }

    // Moving around.

    pub fn turn(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.has_plates() {
            return self.turn_pages(forward, false, cx);
        }
        self.forward = forward;
        // Turning again before the chapter came goes on from there.
        let Some(shown) = self.shown.clone().filter(|_| self.going.is_none()) else { return };
        if shown.y.is_some() {
            // Two lines stay, to find the way on.
            let screen = (self.desk.height - 2.0 * self.line()).max(self.line());
            return self.roll(if forward { screen } else { -screen }, cx);
        }
        let step = self.desk.columns;
        let count = shown.laid.pages.len();
        let at = if forward { Some(shown.at + step).filter(|&at| at < count) } else { shown.at.checked_sub(step) };
        if let Some(at) = at {
            let place = (shown.laid.chapter, shown.laid.pages[at].start);
            self.show(Spread { at, desk: self.desk, ..shown }, place, true, cx);
        } else {
            let chapter = shown.laid.chapter;
            let last = self.book.as_ref().map_or(0, |book| book.weights.len());
            self.going = if forward {
                Some(chapter + 1).filter(|&next| next < last).map(|next| Going::To((next, 0)))
            } else {
                chapter.checked_sub(1).map(Going::End)
            };
            if self.going.is_some() {
                self.prepare();
                self.arrive(cx);
            }
        }
        cx.notify();
    }

    /// The height of a line.
    fn line(&self) -> f32 {
        if self.fixed.is_some() { 36.0 } else { self.settings.size as f32 * self.settings.line() }
    }

    /// Scrolls some way, on top of what is still under way.
    fn roll(&mut self, by: f32, cx: &mut Context<Self>) {
        let left = self.rolling.target() - self.rolled;
        // Turning around does not wait for the old way to end.
        let left = if left * by < 0.0 { 0.0 } else { left };
        self.stop();
        self.rolling.toward(left + by, !cx.reduce_motion());
        cx.notify();
    }

    fn stop(&mut self) {
        (self.rolling, self.rolled) = (Glide::still(0.0), 0.0);
    }

    /// Called with every frame: does the part of the scrolling that is due.
    fn roll_on(&mut self, now: Instant, cx: &mut Context<Self>) {
        let at = self.rolling.at(now);
        let by = at - self.rolled;
        self.rolled = at;
        if by != 0.0 && !self.move_strip(by, cx) {
            self.stop();
        }
    }

    /// Moves the strip at once. False at either end of the book.
    fn move_strip(&mut self, by: f32, cx: &mut Context<Self>) -> bool {
        if self.has_plates() {
            self.pan(0.0, -by, cx);
            return true;
        }
        let gap = self.gap();
        let last = self.book.as_ref().map_or(0, |book| book.weights.len().saturating_sub(1));
        let Some(shown) = self.shown.as_mut().filter(|_| self.going.is_none()) else { return false };
        let Some(before) = shown.y else { return false };
        let chapter = shown.laid.chapter;
        let mut y = before + by;
        while y < 0.0
            && let Some(laid) = shown.laid.chapter.checked_sub(1).and_then(|index| self.laid.get(&index))
        {
            y += strip::tall(&laid.pages) + gap;
            shown.laid = laid.clone();
        }
        while y >= strip::tall(&shown.laid.pages) + gap
            && let Some(laid) = self.laid.get(&(shown.laid.chapter + 1))
        {
            y -= strip::tall(&shown.laid.pages) + gap;
            shown.laid = laid.clone();
        }
        let tall = strip::tall(&shown.laid.pages);
        // The next chapter may not be there yet; the book ends with its text.
        let lowest = if shown.laid.chapter == last { tall - shown.desk.height } else { tall + gap - 1.0 };
        let within = y.clamp(0.0, lowest.max(0.0));
        shown.y = Some(within);
        shown.at = strip::page_at(&shown.laid.pages, within).0;
        self.place = (shown.laid.chapter, strip::offset_at(&shown.laid.pages, within));
        let moved_on = shown.laid.chapter != chapter;
        self.moved |= by != 0.0;
        self.note = None;
        if moved_on {
            self.prepare();
        }
        // Once a second at most, and always after the last movement.
        if !std::mem::replace(&mut self.saving, true) {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                _ = this.update(cx, |this, _| {
                    this.saving = false;
                    this.save();
                });
            })
            .detach();
        }
        (within - y).abs() < 0.5
    }

    /// The pages on a sheet, and with `beyond` those that come soon.
    fn pieces(&self, spread: &Spread, beyond: bool) -> Vec<Piece> {
        if !spread.plates.is_empty() {
            return spread.plates.clone();
        }
        let laid = &spread.laid;
        let Some(y) = spread.y else {
            let count = spread.desk.columns * if beyond { 2 } else { 1 };
            let shown = (spread.at..laid.pages.len()).take(count).enumerate();
            return shown.map(|(n, index)| Piece { laid: laid.clone(), index, left: spread.desk.left[n % spread.desk.columns], top: spread.desk.top }).collect();
        };
        let height = spread.desk.height + 2.0 * spread.desk.top;
        let (above, below) = if beyond { (-height, 2.0 * height) } else { (0.0, height) };
        let gap = self.gap();
        let near = |index: usize| self.laid.get(&index).filter(|near| near.format == laid.format);
        // From the first chapter that reaches onto the sheet to the last.
        let (mut first, mut top) = (laid.clone(), spread.desk.top - y);
        while top > above
            && let Some(before) = first.chapter.checked_sub(1).and_then(near)
        {
            top -= strip::tall(&before.pages) + gap;
            first = before.clone();
        }
        let mut pieces = Vec::new();
        let mut next = Some(first);
        while let Some(chapter) = next.take_if(|_| top < below) {
            for (index, page) in chapter.pages.iter().enumerate() {
                // Letters and marks may reach a little out of their page.
                if top + page.tall > above - 40.0 && top < below + 40.0 {
                    let left = self.strip_left(&chapter, &spread.desk);
                    pieces.push(Piece { laid: chapter.clone(), index, left, top });
                }
                top += page.tall;
            }
            top += gap;
            next = near(chapter.chapter + 1).cloned();
        }
        pieces
    }

    fn go(&mut self, place: Place, cx: &mut Context<Self>) {
        self.forward = place >= self.place;
        self.going = Some(Going::To(place));
        self.prepare();
        self.arrive(cx);
        cx.notify();
    }

    /// Like [`Self::go`], and Backspace leads back.
    fn jump(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.back.last() != Some(&self.place) {
            self.back.push(self.place);
        }
        self.go(place, cx);
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(place) = self.back.pop() {
            self.go(place, cx);
        }
    }

    pub fn change(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings);
        if let Err(error) = self.settings.save(&self.settings_path) {
            eprintln!("recto: the settings could not be saved: {error}");
        }
        cx.emit(Changed);
        cx.notify();
    }

    fn panel(&mut self, side: Side) -> &mut Panel {
        match side {
            Side::Contents => &mut self.contents,
            Side::Look => &mut self.look,
        }
    }

    fn slide(&mut self, side: Side, open: bool, by_edge: bool, cx: &mut Context<Self>) {
        let moves = !cx.reduce_motion();
        if open && side == Side::Contents && self.is_docked() {
            return;
        }
        if open && side == Side::Contents && !self.contents.is_open() {
            self.toc_scroll.scroll_to_top_of_item(self.entry().saturating_sub(4));
        }
        let panel = self.panel(side);
        if panel.is_open() != open {
            panel.by_edge = by_edge;
            panel.glide.toward(if open { 1.0 } else { 0.0 }, moves);
            cx.notify();
        }
    }

    pub fn close_all(&mut self, cx: &mut Context<Self>) -> bool {
        let any = self.contents.is_open() || self.look.is_open() || self.note.is_some();
        let any = self.put_away(cx) || any;
        self.slide(Side::Contents, false, false, cx);
        self.slide(Side::Look, false, false, cx);
        self.note = None;
        any
    }

    // Keys and the pointer.

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keys = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        // Letters typed into a field are not commands.
        let (typing, writing) = (self.typing.read(cx).focus.is_focused(window), self.writing.read(cx).focus.is_focused(window));
        if typing || writing {
            match key {
                "escape" => {
                    if writing {
                        self.put_away(cx);
                    } else {
                        self.slide(Side::Contents, false, false, cx);
                    }
                    window.focus(&self.focus, cx);
                }
                "down" if typing => self.next_hit(true, cx),
                "up" if typing => self.next_hit(false, cx),
                _ if typing && keys.control && self.settings.keys.command(Group::Book, &event.keystroke) == Some(Command::Search) => self.toggle_part(Part::Search, window, cx),
                _ => return,
            }
            cx.stop_propagation();
            return cx.notify();
        }
        if key == "escape" {
            if !self.close_all(cx) && !self.end_search() {
                cx.emit(Leave);
            }
            return cx.notify();
        }
        let chosen = self.selection.as_ref().and_then(|_| self.settings.keys.command(Group::Selection, &event.keystroke));
        let Some(command) = chosen.or_else(|| self.settings.keys.command(Group::Book, &event.keystroke)) else { return };
        self.run(command, window, cx);
    }

    fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let (is_fixed, has_plates) = (self.fixed.is_some(), self.has_plates());
        match command {
            Command::Marker1 => self.highlight(0, cx),
            Command::Marker2 => self.highlight(1, cx),
            Command::Marker3 => self.highlight(2, cx),
            Command::Marker4 => self.highlight(3, cx),
            Command::Write => self.write(window, cx),
            Command::Copy => self.copy(cx),
            Command::Onward | Command::Backward if has_plates => self.step(command == Command::Onward, cx),
            Command::Onward | Command::Backward => self.turn(command == Command::Onward, cx),
            Command::Right | Command::Left if has_plates => self.turn((command == Command::Right) != self.is_right_to_left(), cx),
            Command::Right | Command::Left => self.turn(command == Command::Right, cx),
            Command::Down | Command::Up => {
                let down = command == Command::Down;
                if has_plates {
                    self.step(down, cx);
                } else if self.scrolls() {
                    self.roll(self.line() * if down { 3.0 } else { -3.0 }, cx);
                } else {
                    self.turn(down, cx);
                }
            }
            Command::NextChapter | Command::PreviousChapter if is_fixed => self.go_entry((command == Command::NextChapter) != self.is_right_to_left(), cx),
            Command::NextChapter => self.go_chapter(1, cx),
            Command::PreviousChapter => self.go_chapter(-1, cx),
            Command::Start if is_fixed => self.go((0, 0), cx),
            Command::End if is_fixed => self.go((self.book.as_ref().map_or(0, |book| book.weights.len().saturating_sub(1)), 0), cx),
            Command::Start => self.go((self.place.0, 0), cx),
            Command::End => {
                self.going = Some(Going::End(self.place.0));
                self.arrive(cx);
            }
            Command::Return => self.go_back(cx),
            Command::Contents => self.toggle_part(Part::Contents, window, cx),
            Command::Marks => self.toggle_part(Part::Marks, window, cx),
            Command::Search => self.toggle_part(Part::Search, window, cx),
            Command::NextHit => self.next_hit(true, cx),
            Command::PreviousHit => self.next_hit(false, cx),
            Command::Bookmark => self.toggle_bookmark(cx),
            Command::Look => self.slide(Side::Look, !self.look.is_open(), false, cx),
            Command::Scroll => self.change(cx, |s| s.scroll = !s.scroll),
            Command::Larger if is_fixed => self.zoom_to(self.zoom() * 1.2, None, true, cx),
            Command::Smaller if is_fixed => self.zoom_to(self.zoom() / 1.2, None, true, cx),
            Command::UsualSize if is_fixed => self.zoom_to(1.0, None, true, cx),
            Command::Larger => self.change(cx, |s| s.step_size(1)),
            Command::Smaller => self.change(cx, |s| s.step_size(-1)),
            Command::UsualSize => self.change(cx, |s| s.size = Settings::default().size),
            Command::FitWidth if is_fixed => self.zoom_to_width(cx),
            // Not for a book.
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn go_chapter(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(book) = &self.book else { return };
        let chapter = self.place.0.saturating_add_signed(by);
        if chapter < book.weights.len() {
            self.go((chapter, 0), cx);
        }
    }

    /// The link at a point. Footnote marks are tiny, so a near miss counts.
    fn link_at(&self, x: f32, y: f32) -> Option<Arc<str>> {
        let shown = self.shown.as_ref()?;
        let away = |run: &Run, x: f32, y: f32| {
            let reach = if run.width < 16.0 { 7.0 } else { 2.0 };
            let aside = (run.x - x).max(x - run.x - run.width).max(0.0);
            let is_near = aside <= reach && (run.baseline - 20.0_f32.max(run.size)..run.baseline + run.size * 0.35).contains(&y);
            is_near.then_some(aside)
        };
        let pieces = self.pieces(shown, false);
        let on_page = pieces.iter().find_map(|piece| {
            let (x, y) = (x - piece.left, y - piece.top);
            let link = piece.laid.links.iter().find(|([left, top, right, bottom], _)| (*left..*right).contains(&x) && (*top..*bottom).contains(&y))?;
            Some(link.1.clone())
        });
        if on_page.is_some() {
            return on_page;
        }
        let near = pieces.iter().flat_map(|piece| piece.page().runs.iter().filter_map(|run| Some((away(run, x - piece.left, y - piece.top)?, run.link.as_ref()?))));
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, link)| link.clone())
    }

    fn moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
        let room = self.room(window);
        if self.press.is_some() {
            if event.pressed_button == Some(MouseButton::Left) {
                return self.dragged(x - room.left, y - top(window), cx);
            }
            // Let go outside the window.
            self.press = None;
        }
        // The left panel stays while something is typed into it.
        if self.typing.read(cx).focus.is_focused(window) {
            self.contents.by_edge = false;
        }
        if event.pressed_button.is_none() && self.book.is_some() {
            // Not at the fold, which is crossed on the way to the other book.
            if x < EDGE && self.half != Half::Second {
                self.slide(Side::Contents, true, true, cx);
            } else if x > room.to - EDGE && self.half != Half::First {
                self.slide(Side::Look, true, true, cx);
            }
        }
        if self.contents.by_edge && x > room.from + PANEL + 60.0 {
            self.slide(Side::Contents, false, false, cx);
        }
        if self.look.by_edge && x < room.to - PANEL - 60.0 {
            self.slide(Side::Look, false, false, cx);
        }
        let (x, y) = (x - room.left, y - top(window));
        let over = (self.link_at(x, y).is_some(), self.is_on_text(x, y), self.is_on_ribbon(x, y, room.width()));
        if over != (self.over_link, self.over_text, self.over_ribbon) {
            (self.over_link, self.over_text, self.over_ribbon) = over;
            cx.notify();
        }
    }

    fn follow(&mut self, link: Arc<str>, at: (f32, f32), cx: &mut Context<Self>) {
        if link.starts_with("http://") || link.starts_with("https://") || link.starts_with("mailto:") {
            return cx.open_url(&link);
        }
        let label = self.label(&link);
        self.clicked = at;
        if let Some(format) = &self.format {
            let format = Format { width: NOTE - 48.0, height: 100_000.0, size: format.size * 0.88, ..format.clone() };
            _ = self.asks.send(Ask::Follow { link, label, format });
        }
    }

    /// The text of a link, which tells whether it is a footnote.
    fn label(&self, link: &str) -> String {
        // Footnote labels are one short run; anything longer is not one.
        let Some(shown) = &self.shown else { return String::new() };
        let pieces = self.pieces(shown, false);
        let runs: Vec<&Run> = pieces.iter().flat_map(|piece| &piece.page().runs).filter(|run| run.link.as_deref() == Some(link)).collect();
        let units: u32 = runs.iter().map(|run| run.end - run.start).sum();
        // The worker has the text; what it needs to know is that it is short.
        if units <= 4 { "1".into() } else { "link".into() }
    }

    /// The wheel moves a strip by lines; a touchpad moves it with the fingers,
    /// and it rolls on for a moment when they leave.
    fn wheeled_strip(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        match event.delta {
            ScrollDelta::Lines(lines) if lines.y != 0.0 => self.roll(-lines.y * self.line() * 3.0, cx),
            ScrollDelta::Lines(_) => {}
            ScrollDelta::Pixels(delta) => {
                let by = -f32::from(delta.y);
                let passed = self.wheel_at.elapsed().as_secs_f32();
                if by != 0.0 {
                    self.stop();
                    self.move_strip(by, cx);
                    // Fingers that rested in between have no speed left.
                    let speed = by / passed.clamp(0.004, 0.1);
                    self.speed = if passed > 0.1 { speed } else { self.speed * 0.6 + speed * 0.4 };
                    self.wheel_at = Instant::now();
                }
                match event.touch_phase {
                    TouchPhase::Started | TouchPhase::Cancelled => {
                        self.stop();
                        self.speed = 0.0;
                    }
                    TouchPhase::Ended => {
                        let speed = std::mem::take(&mut self.speed).clamp(-6000.0, 6000.0);
                        if passed < 0.06 && speed.abs() > 120.0 && !cx.reduce_motion() {
                            self.stop();
                            // Begins as fast as the fingers were.
                            self.rolling = Glide::over(speed * ROLL.as_secs_f32() / 3.0, ROLL);
                        }
                    }
                    TouchPhase::Moved => {}
                }
                cx.notify();
            }
        }
    }

    fn wheeled(&mut self, event: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        if self.wheeled_pages(event, window, cx) {
            return;
        }
        if self.scrolls() {
            return self.wheeled_strip(event, cx);
        }
        let quiet = self.wheel_at.elapsed() > Duration::from_millis(220);
        self.wheel_at = Instant::now();
        if quiet || matches!(event.touch_phase, TouchPhase::Started | TouchPhase::Ended | TouchPhase::Cancelled) {
            (self.wheel, self.turned_by_wheel) = (0.0, false);
        }
        match event.delta {
            // A notch of a wheel is a page.
            ScrollDelta::Lines(lines) => {
                let by = if lines.y != 0.0 { lines.y } else { lines.x };
                if by != 0.0 {
                    self.turn(by < 0.0, cx);
                }
            }
            // One stroke on a touchpad is a page, however long it glides on.
            ScrollDelta::Pixels(delta) => {
                self.wheel += f32::from(if delta.x.abs() > delta.y.abs() { delta.x } else { delta.y });
                if self.wheel.abs() > 36.0 && !self.turned_by_wheel {
                    self.turned_by_wheel = true;
                    self.turn(self.wheel < 0.0, cx);
                }
            }
        }
    }

    // Drawing.

    fn ask_for_pictures(&mut self, scale: f32) {
        let Some(shown) = &self.shown else { return };
        let next = self.pieces(shown, true);
        let missing: Vec<_> = next.iter().flat_map(|piece| &piece.page().pictures).filter(|p| !self.pictures.contains_key(&p.path)).collect();
        for picture in missing {
            _ = self.asks.send(Ask::Picture(picture.path.clone(), (picture.width * scale).ceil() as u32, self.printed_on));
            self.pictures.insert(picture.path.clone(), None);
        }
    }

    /// Pictures far from the page are let go, so that memory does not grow.
    fn forget_pictures(&mut self, window: &mut Window) {
        const KEPT: usize = 12;
        if self.pictures.len() <= KEPT {
            return;
        }
        let near: Vec<Arc<str>> = [&self.shown, &self.leaving]
            .into_iter()
            .flatten()
            .flat_map(|spread| self.pieces(spread, true))
            .flat_map(|piece| piece.page().pictures.iter().map(|p| p.path.clone()).collect::<Vec<_>>())
            .collect();
        for (_, picture) in self.pictures.extract_if(|path, _| !near.contains(path)) {
            if let Some(picture) = picture {
                _ = window.drop_image(picture);
            }
        }
    }

    fn sheet(&self, colors: Palette, now: Instant) -> impl IntoElement + use<> {
        let part = self.turning.at(now);
        let way = if self.forward { 1.0 } else { -1.0 };
        let leaving = self.leaving.as_ref().filter(|_| part < 1.0).map(|spread| self.pieces(spread, false));
        let shown = self.shown.as_ref().map(|spread| self.pieces(spread, false));
        let tints = |pieces: &Option<Vec<Piece>>| -> Vec<Vec<Tint>> { pieces.iter().flatten().map(|piece| self.tints(piece, colors)).collect() };
        let (shown_tints, leaving_tints) = (tints(&shown), tints(&leaving));
        let pictures: Pictures = [&shown, &leaving]
            .into_iter()
            .flatten()
            .flatten()
            .flat_map(|piece| &piece.page().pictures)
            .filter_map(|p| Some((p.path.clone(), self.pictures.get(&p.path)?.clone())))
            .collect();
        let paint = move |bounds: gpui::Bounds<gpui::Pixels>, _: (), window: &mut Window, _: &mut App| {
            // The old page is gone before the new one is there, so that two
            // texts are never on top of each other.
            let mut draw = |pieces: &[Piece], tints: &[Vec<Tint>], opacity: f32, shift: f32| {
                let Some(first) = pieces.first() else { return };
                let family = FAMILIES.iter().find(|f| f.1 == first.laid.format.family).unwrap_or(&FAMILIES[0]).1;
                let paint = Paint { palette: colors, family, pictures: &pictures, opacity };
                for (piece, tints) in pieces.iter().zip(tints) {
                    let origin = bounds.origin + point(px(piece.left + shift), px(piece.top));
                    tints.iter().for_each(|tint| tint.paint(origin, opacity, window));
                    paint.page(piece.page(), origin, window);
                }
            };
            match (&leaving, &shown) {
                (Some(old), _) if part < 0.4 => draw(old, &leaving_tints, 1.0 - part / 0.4, -8.0 * way * part),
                (Some(_), Some(new)) => {
                    let there = (part - 0.4) / 0.6;
                    draw(new, &shown_tints, there, 8.0 * way * (1.0 - there));
                }
                (_, Some(new)) => draw(new, &shown_tints, 1.0, 0.0),
                _ => {}
            }
        };
        canvas(|_, _, _| (), paint).size_full()
    }

    fn footer(&self, colors: Palette) -> Option<impl IntoElement + use<>> {
        let shown = self.shown.as_ref()?;
        let count = shown.laid.pages.len();
        let title = self.book.as_ref()?.toc.get(self.entry()).map(|entry| entry.title.clone()).unwrap_or_default();
        let last = shown.at + shown.pages().len();
        let pages = if last > shown.at + 1 { format!("{}–{last} of {count}", shown.at + 1) } else { format!("{last} of {count}") };
        let percent = format!("{:.0}%", self.progress() * 100.0);
        let part = |text: String| div().flex_none().child(text);
        Some(
            div().absolute().bottom_0().left_0().right_0().px(px(24.0)).pb(px(12.0)).flex()
                .when(shown.y.is_some() || self.fixed.is_some(), |row| row.h(px(FOOT)).items_end().bg(color(colors.paper))).justify_center().gap(px(18.0))
                .text_size(px(12.0)).text_color(color(colors.muted)).font_family(FAMILIES[0].1)
                .when(!title.is_empty() && self.desk.width > 340.0, |row| {
                    row.child(div().min_w_0().max_w(px(320.0)).truncate().child(title))
                })
                .when(shown.y.is_none() || self.fixed.is_some(), |row| row.child(part(self.page_numbers().unwrap_or(pages))))
                .child(part(percent))
                .when_some(self.search.at.filter(|_| !self.search.hits.is_empty()), |row, at| {
                    row.child(part(format!("“{}” {} of {}", self.search.text, at + 1, self.search.hits.len())))
                }),
        )
    }

    /// The entry of the contents that is being read: the last one that begins
    /// before the end of the first page shown.
    fn entry(&self) -> usize {
        let Some(shown) = &self.shown else { return 0 };
        let (chapter, end) = (shown.laid.chapter, if shown.y.is_some() { self.place.1 + 1 } else { shown.pages().first().map_or(0, |page| page.end) });
        self.entry_at(chapter, end).unwrap_or(0)
    }

    /// The last entry that begins before a place.
    fn entry_at(&self, chapter: usize, end: u32) -> Option<usize> {
        let toc = &self.book.as_ref()?.toc;
        let laid = self.laid.get(&chapter).or_else(|| self.shown.as_ref().map(|shown| &shown.laid).filter(|laid| laid.chapter == chapter));
        let anchors = laid.map(|laid| &laid.anchors).or_else(|| self.anchors.get(&chapter));
        let start = |index: usize, entry: &TocEntry| {
            let anchor = entry.anchor.as_ref().filter(|_| entry.chapter == chapter);
            let offset = match (anchor, anchors) {
                (Some(name), Some(anchors)) => anchors.get(name).copied().unwrap_or(0),
                // Where it begins is not known: only the first one is certain.
                (Some(_), None) if toc[..index].iter().any(|before| before.chapter == chapter) => u32::MAX,
                _ => 0,
            };
            (entry.chapter, offset)
        };
        let begun = toc.iter().enumerate().map(|(index, entry)| (start(index, entry), index)).filter(|(start, _)| *start < (chapter, end));
        begun.max().map(|(_, index)| index)
    }

    fn contents_list(&self, colors: Palette, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        let book = self.book.as_ref()?;
        let current = self.entry();
        let mut list = scroller("toc", &self.toc_scroll).flex_1().min_h_0().px(px(12.0)).pb(px(12.0));
        for (index, entry) in book.toc.iter().enumerate() {
            let is_current = index == current;
            let (chapter, anchor) = (entry.chapter, entry.anchor.clone());
            list = list.child(
                div().id(("entry", index)).press(entry.title.clone(), colors).aria_selected(is_current).relative().flex().items_center().min_h(px(34.0)).py(px(7.0)).pr(px(10.0))
                    .pl(px(12.0 + 14.0 * entry.depth.min(4) as f32)).rounded(px(8.0)).cursor(CursorStyle::PointingHand)
                    .text_size(px(14.0)).line_height(relative(1.35))
                    .text_color(color(if is_current { colors.ink } else { colors.muted }))
                    .when(is_current, |row| row.bg(color(colors.paper)).shadow_sm())
                    .when(!is_current, |row| row.hover(|row| row.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.45))))
                    .child(div().flex_1().min_w_0().child(entry.title.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // A place within a chapter is found by the worker.
                        this.slide(Side::Contents, false, false, cx);
                        this.jump_to_entry(chapter, anchor.as_deref(), cx);
                    })),
            );
        }
        Some(list)
    }

    /// The panel on the left, around the part of it that is open.
    fn around_parts(&self, words: gpui::Div, body: gpui::AnyElement, colors: Palette, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        let book = self.book.as_ref()?;
        let head = div().flex_none().px(px(24.0)).pt(px(26.0)).pb(px(16.0))
            .child(div().font_family(FAMILIES[0].1).text_size(px(20.0)).line_height(relative(1.25)).line_clamp(3).child(book.title.clone()))
            .child(div().mt(px(6.0)).text_size(px(13.0)).text_color(color(colors.muted)).child(book.author.clone()));
        let back = match self.half {
            Half::Whole => "All books",
            Half::First => "Close the book beside",
            Half::Second => "Close this book",
        };
        let open = div().id("open").press(back, colors).flex_none().mx(px(12.0)).mt(px(6.0)).mb(px(10.0)).px(px(12.0)).h(px(34.0)).flex().items_center().justify_between()
            .rounded(px(8.0)).cursor(CursorStyle::PointingHand).text_size(px(14.0)).text_color(color(colors.muted))
            .hover(|row| row.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.45)))
            .child(back)
            .child(div().text_size(px(12.0)).child("Esc"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_all(cx);
                cx.emit(Leave);
            }));
        Some(div().id("contents").flex().flex_col().child(head).child(words).child(body).child(open))
    }

    pub fn jump_to_entry(&mut self, chapter: usize, anchor: Option<&str>, cx: &mut Context<Self>) {
        match anchor {
            Some(anchor) => _ = self.asks.send(Ask::Anchor(chapter, anchor.to_owned())),
            None => self.jump((chapter, 0), cx),
        }
    }

    fn look(&self, colors: Palette, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let settings = &self.settings;
        let heading = |text: &'static str| div().mt(px(24.0)).mb(px(10.0)).text_size(px(12.0)).text_color(color(colors.muted)).child(text);
        let disc = |name: &'static str, inside: gpui::Div| {
            let is_chosen = settings.theme == name;
            div().id(name).press(name, colors).role(Role::RadioButton).aria_toggled(is_chosen.into()).size(px(36.0)).p(px(2.0)).rounded_full().border_2().cursor(CursorStyle::PointingHand)
                .border_color(if is_chosen { color(colors.accent) } else { gpui::transparent_black() })
                .when(!is_chosen, |disc| disc.hover(|disc| disc.border_color(color(colors.muted).opacity(0.4))))
                .child(inside.size_full().rounded_full().border_1().border_color(color(colors.muted).opacity(0.35)))
                .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.theme = name.into())))
        };
        // Light ones, dark ones, and the one that is whichever the desktop is.
        let [light, dark] = [true, false].map(|is_light| {
            PALETTES.into_iter().filter(|theme| theme.dark != is_light).fold(div().flex().flex_wrap().gap(px(2.0)).ml(px(-5.0)), |row, theme| {
                row.child(disc(theme.name, div().bg(color(theme.paper)).flex().items_center().justify_center().text_size(px(12.0)).text_color(color(theme.ink)).font_family(FAMILIES[0].1).child("a")))
            })
        });
        let half = |window| color(palette("Auto", window).paper);
        let auto = div().overflow_hidden().flex()
            .child(div().w(px(15.0)).h_full().rounded_l_full().bg(half(gpui::WindowAppearance::Light)))
            .child(div().w(px(15.0)).h_full().rounded_r_full().bg(half(gpui::WindowAppearance::Dark)));
        let dark = dark.child(disc("Auto", auto));
        let button = |id: (&'static str, usize), sign: &'static str| {
            div().id(id).press(format!("{}, {}", id.0, if id.1 == 0 { "less" } else { "more" }), colors).size(px(30.0)).rounded(px(6.0)).flex().items_center().justify_center().text_size(px(16.0))
                .text_color(color(colors.muted)).cursor(CursorStyle::PointingHand).hover(|b| b.bg(color(colors.paper)).text_color(color(colors.ink))).child(sign)
        };
        let row = |label: &'static str| div().h(px(42.0)).flex().items_center().text_size(px(14.0)).child(div().flex_1().child(label));
        let steps = |value: String, wide: f32, less: Stateful<gpui::Div>, more: Stateful<gpui::Div>| {
            page::track(colors).items_center().child(less).child(div().w(px(wide)).text_center().text_size(px(13.0)).child(value)).child(more)
        };
        let stepper = |label: &'static str, value: String, step: fn(&mut Settings, i32)| {
            row(label).child(steps(
                value,
                28.0,
                button((label, 0), "−").on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| step(s, -1)))),
                button((label, 1), "+").on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| step(s, 1)))),
            ))
        };
        let switch = |label: &'static str, on: bool, flip: fn(&mut Settings)| {
            row(label).id(label).press(label, colors).role(Role::Switch).aria_toggled(on.into()).cursor(CursorStyle::PointingHand)
                .child(
                    div().w(px(34.0)).h(px(20.0)).rounded_full().p(px(3.0)).flex()
                        .bg(color(if on { colors.accent } else { colors.line })).when(on, |s| s.justify_end())
                        .child(div().size(px(14.0)).rounded_full().bg(color(if on { colors.on_accent } else { colors.paper }))),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.change(cx, flip)))
        };
        let turning = || {
            [("Pages", false), ("Scroll", true)].into_iter().fold(page::track(colors).mb(px(8.0)), |track, (name, scrolls)| {
                track.child(page::choice(name, name, settings.scroll == scrolls, colors).on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.scroll = scrolls))))
            })
        };
        let panel = scroller("look", &self.look_scroll).px(px(24.0)).pt(px(4.0)).pb(px(20.0))
            .child(heading("Theme").flex().child(div().flex_1().child(settings.theme.clone()).text_color(color(colors.ink)).text_right()))
            .child(light).child(dark);
        let hint = settings.keys.get(Command::Shortcuts).first().map(|key| shown(key));
        let shortcuts = row("Keyboard shortcuts").id("shortcuts").press("Keyboard shortcuts", colors).mt(px(18.0)).text_color(color(colors.muted)).hover(|row| row.text_color(color(colors.ink))).cursor(CursorStyle::PointingHand)
            .children(hint.map(|key| div().text_color(color(colors.muted)).child(key))).on_click(cx.listener(|_, _, _, cx| cx.emit(ShowKeys)));
        let fonts = FAMILIES.into_iter().enumerate().fold(page::track(colors).h(px(40.0)), |track, (index, (name, family))| {
            track.child(page::choice(name, name, settings.family == index, colors).font_family(family).text_size(px(15.0)).on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.family = index))))
        });
        if let Some(fixed) = &self.fixed {
            let resize = |to: f32| cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| this.zoom_to(this.zoom() * to, None, true, cx));
            let is_long = fixed.is_long;
            return panel.child(heading("Page")).when(!is_long, |look| look.child(turning()))
                .child(
                    row("Size").child(steps(format!("{:.0}%", self.zoom() * 100.0), 46.0, button(("size", 0), "−").on_click(resize(1.0 / 1.2)), button(("size", 1), "+").on_click(resize(1.2)))),
                )
                .when(!fixed.kind.is_comic, |look| look.child(switch("On the theme’s paper", settings.print, |s| s.print = !s.print)))
                .when(!self.scrolls(), |look| {
                    let (is, book) = (self.is_right_to_left(), self.book.as_ref().map_or(0, |book| book.id));
                    look.child(switch("Two pages if there is room", settings.spread, |s| s.spread = !s.spread)).child(
                        switch("Read from right to left", is, |_| {})
                            .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| _ = s.right_to_left.insert(book, !is)))),
                    )
                })
                .child(shortcuts);
        }
        panel
            .child(heading("Font")).child(fonts)
            .child(heading("Page")).child(turning())
            .child(stepper("Text size", settings.size.to_string(), |s, by| s.step_size(by)))
            .child(stepper("Line spacing", (settings.spacing + 1).to_string(), |s, by| s.step_spacing(by as isize)))
            .child(stepper("Line length", (settings.measure + 1).to_string(), |s, by| s.step_measure(by as isize)))
            .child(switch("Even right edge", settings.justify, |s| s.justify = !s.justify))
            .child(switch("The book’s own styling", settings.book_style, |s| s.book_style = !s.book_style))
            .when(!settings.scroll, |look| look.child(switch("Two pages if there is room", settings.spread, |s| s.spread = !s.spread)))
            .child(shortcuts)
    }

    /// Puts a panel over the sheet, as far in as it has come.
    fn slid(&self, side: Side, inside: Stateful<gpui::Div>, top: f32, colors: Palette, now: Instant) -> impl IntoElement + use<> {
        let part = match side {
            Side::Contents => self.contents.glide.at(now),
            Side::Look => self.look.glide.at(now),
        };
        panel(inside, side == Side::Contents, part, top, colors)
    }

    fn note(&self, note: &Note, colors: Palette, width: f32, height: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = note.page.clone();
        let text = page.runs.last().map_or(0.0, |run| run.baseline) + 12.0;
        let tall = (text + 40.0).min(height * 0.5);
        let left = (note.at.0 - NOTE / 2.0).clamp(12.0, (width - NOTE - 12.0).max(12.0));
        // Below the link, or above it where there is no room.
        let below = note.at.1 + 22.0;
        let top = if below + tall + 60.0 < height { below } else { (note.at.1 - tall - 62.0).max(12.0) };
        let family = FAMILIES[self.settings.family].1;
        let place = note.place;
        div().id("note").absolute().left(px(left)).top(px(top)).w(px(NOTE)).rounded(px(12.0)).occlude()
            .bg(color(colors.surface)).border_1().border_color(color(colors.line)).shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div().id("note-text").h(px(tall)).overflow_y_scroll().px(px(24.0)).pt(px(20.0)).child(
                    canvas(|_, _, _| (), move |bounds, _, window, _| {
                        let pictures = Pictures::new();
                        Paint { palette: colors, family, pictures: &pictures, opacity: 1.0 }.page(&page, bounds.origin, window);
                    })
                    .w_full().h(px(text)),
                ),
            )
            .child(
                div().id("note-go").press("Go to the note", colors).px(px(24.0)).h(px(40.0)).flex().items_center().text_size(px(13.0))
                    .text_color(color(colors.accent)).cursor(CursorStyle::PointingHand).child("Go to the note")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.note = None;
                        this.jump(place, cx);
                    })),
            )
    }

}

/// How much of the book lies before a point in a chapter.
fn progress(weights: &[u64], chapter: usize, within: f32) -> f32 {
    let total: u64 = weights.iter().sum();
    if total == 0 {
        return 0.0;
    }
    let before: u64 = weights[..chapter.min(weights.len())].iter().sum();
    let here = weights.get(chapter).copied().unwrap_or(0) as f64 * f64::from(within);
    ((before as f64 + here) / total as f64).clamp(0.0, 1.0) as f32
}

impl Render for Reader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(&self.settings.theme, window.appearance());
        let paper = if colors.dark { WHITE } else { colors.paper };
        if paper != self.printed_on {
            self.printed_on = paper;
            for picture in self.pictures.drain().filter_map(|(_, picture)| picture) {
                _ = window.drop_image(picture);
            }
        }
        let (frame, top) = (frame(window), top(window));
        let size = window.viewport_size();
        let room = self.room(window);
        let (width, height) = (room.width(), f32::from(size.height) - frame - top);
        let now = Instant::now();
        self.fit(width, height, now, cx);
        self.roll_on(now, cx);
        if self.fixed.is_some() {
            // What rolled or was pulled is put where it belongs.
            self.fit(width, height, now, cx);
            self.ask_for_tiles(colors, now, window);
        }
        self.ask_for_pictures(window.scale_factor());
        self.forget_pictures(window);
        if [self.turning, self.rolling, self.contents.glide, self.look.glide].iter().any(|glide| !glide.is_done(now)) || self.is_zooming(now) {
            window.request_animation_frame();
        } else {
            self.leaving = None;
        }
        if self.first_frame && self.shown.is_some() && self.fixed.as_ref().is_none_or(Fixtures::has_picture) {
            self.first_frame = false;
            window.on_next_frame(|_, _| crate::report("first page"));
        }
        let is_slid = |panel: &Panel| panel.is_open() || !panel.glide.is_done(now);
        // Beside the page, or on its way there.
        let docked = self.half != Half::Second && (is_docked() || out() > 0.0);
        if docked && self.toc_at != self.entry() {
            self.toc_at = self.entry();
            self.toc_scroll.scroll_to_top_of_item(self.toc_at.saturating_sub(5));
        }
        let contents = if docked || is_slid(&self.contents) { self.parts(colors, cx) } else { None };
        if std::mem::take(&mut self.wants_focus) {
            window.focus(&self.focus, cx);
        }
        let margin = self.margin(colors, width, height, window, cx);
        let card = self.card(colors, width, height, cx);
        // Scrolled out of sight, a note is saved rather than written blindly.
        if card.is_none() && self.card == Some(Card::Writing) && self.shown.is_some() {
            self.put_away(cx);
            window.focus(&self.focus, cx);
        }
        let look = is_slid(&self.look).then(|| self.look(colors, cx));

        div().size_full().relative().bg(color(colors.surface)).text_color(color(colors.ink)).font_family(FAMILIES[1].1)
            .pb(px(frame)).pl(px(room.left - room.from)).pr(px(room.to - room.right)).pt(px(top)).track_focus(&self.focus)
            .id("reader").role(Role::Document).aria_label(self.book.as_ref().map(|book| book.title.clone()).unwrap_or_default())
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::moved))
            .child(
                div().id("sheet").size_full().relative().overflow_hidden().bg(color(colors.paper))
                    .when(frame > 0.0, |sheet| sheet.rounded(px(10.0)).shadow_sm())
                    .when(self.over_text && !self.over_link, |sheet| sheet.cursor(CursorStyle::IBeam))
                    .when(self.over_link || self.over_ribbon, |sheet| sheet.cursor(CursorStyle::PointingHand))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::released))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
                    .on_mouse_down(MouseButton::Navigate(gpui::NavigationDirection::Back), cx.listener(|this, _, _, cx| this.go_back(cx)))
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| this.wheeled(event, window, cx)))
                    .on_pinch(cx.listener(Self::pinched))
                    .map(|sheet| if self.fixed.is_some() { sheet.child(self.plates(colors, window.scale_factor(), now)).children(self.damaged(colors)) } else { sheet.child(self.sheet(colors, now)) })
                    // A strip fades out above the footer.
                    .when(self.settings.scroll && self.fixed.is_none() && self.shown.is_some(), |sheet| {
                        let paper = color(colors.paper);
                        let fade = linear_gradient(0.0, linear_color_stop(paper, 0.0), linear_color_stop(paper.opacity(0.0), 1.0));
                        sheet.child(div().absolute().bottom(px(FOOT)).left_0().right_0().h(px(28.0)).bg(fade))
                    })
                    .children(self.spoken(window))
                    .children(margin)
                    .children(self.ribbon(colors))
                    // Which of the two the keys go to.
                    .when(self.half != Half::Whole && self.is_active, |sheet| {
                        sheet.child(div().absolute().top_0().left_0().right_0().flex().justify_center().child(div().w(px(36.0)).h(px(3.0)).rounded_b(px(2.0)).bg(color(colors.accent))))
                    })
                    .children(self.footer(colors))
                    .children(card)
                    .children(self.note.as_ref().map(|note| self.note(note, colors, width, height, cx))),
            )
            .children(contents.map(|inside| {
                if docked {
                    inside.tab_group().tab_index(-1).tab_stop(false).absolute().left(px((out() - 1.0) * RAIL - pushed(window))).top(px(top - frame)).bottom(px(frame)).w(px(RAIL)).into_any_element()
                } else {
                    self.slid(Side::Contents, inside, top, colors, now).into_any_element()
                }
            }))
            .children(look.map(|inside| self.slid(Side::Look, inside, top, colors, now)))
    }
}

#[cfg(test)]
mod tests {
    use super::progress;

    #[test]
    fn progress_counts_chapters_by_their_size() {
        assert_eq!(progress(&[10, 30, 60], 1, 0.5), 0.25);
        assert_eq!(progress(&[10, 30, 60], 2, 1.0), 1.0);
        assert_eq!(progress(&[], 0, 0.5), 0.0);
        assert_eq!(progress(&[5], 9, 0.5), 1.0);
    }
}
