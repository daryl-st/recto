//! The reader: one sheet with the book on it. Everything else waits at the
//! edges of the window until it is asked for.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, CursorStyle, ExternalPaths, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    PathPromptOptions, Render, ScrollDelta, ScrollEvent, ScrollHandle, Stateful, TouchPhase, Window, canvas, div, linear_color_stop, linear_gradient, point,
    prelude::*, px, relative,
};
use recto_core::TocEntry;
use recto_typeset::{Format, Page, Run};

use crate::desk::Desk;
use crate::draw::{Paint, Pictures};
use crate::motion::Glide;
use crate::settings::{FAMILIES, Settings};
use crate::strip;
use crate::theme::{PALETTES, Palette, color, palette};
use crate::worker::{Answer, Ask, Laid, Opened, Place, WHITE};

/// Around the sheet.
const FRAME: f32 = 8.0;
/// The pointer this close to a side brings in its panel.
const EDGE: f32 = 14.0;
const PANEL: f32 = 320.0;
const NOTE: f32 = 380.0;
/// Kept free for the footer below a strip.
const FOOT: f32 = 40.0;
/// How long a push on the touchpad rolls on.
const ROLL: Duration = Duration::from_millis(650);

struct Shelf {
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
}

/// What is on the sheet: the pages from this one on.
#[derive(Clone)]
struct Spread {
    laid: Arc<Laid>,
    at: usize,
    desk: Desk,
    /// When scrolling, how far down in the chapter the top of the text is.
    y: Option<f32>,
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

struct Panel {
    glide: Glide,
    /// Came because the pointer touched the edge, so it leaves with it.
    by_edge: bool,
}

impl Panel {
    fn is_open(&self) -> bool {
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
    pub settings: Settings,
    settings_path: PathBuf,
    focus: FocusHandle,
    book: Option<Shelf>,
    /// Said where the book would be, or below it.
    message: Option<String>,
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
    contents: Panel,
    look: Panel,
    toc_scroll: ScrollHandle,
    note: Option<Note>,
    clicked: (f32, f32),
    over_link: bool,
    wheel: f32,
    wheel_at: Instant,
    turned_by_wheel: bool,
    /// Scrolling under way, and how much of it is done.
    rolling: Glide,
    rolled: f32,
    /// Pixels a second on the touchpad.
    speed: f32,
    /// The place moved, and is saved in a moment.
    saving: bool,
    pub first_frame: bool,
}

impl Reader {
    pub fn new(asks: Sender<Ask>, settings: Settings, settings_path: PathBuf, cx: &mut Context<Self>) -> Self {
        let panel = || Panel { glide: Glide::still(0.0), by_edge: false };
        Self {
            desk: Desk::new(1000.0, 700.0, &settings),
            asks,
            settings,
            settings_path,
            focus: cx.focus_handle(),
            book: None,
            message: None,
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
            contents: panel(),
            look: panel(),
            toc_scroll: ScrollHandle::new(),
            note: None,
            clicked: (0.0, 0.0),
            over_link: false,
            wheel: 0.0,
            wheel_at: Instant::now(),
            turned_by_wheel: false,
            rolling: Glide::still(0.0),
            rolled: 0.0,
            speed: 0.0,
            saving: false,
            first_frame: true,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    pub fn open(&mut self, path: PathBuf) {
        self.save();
        _ = self.asks.send(Ask::Open(path));
    }

    // What the worker says.

    pub fn hear(&mut self, answer: Answer, window: &mut Window, cx: &mut Context<Self>) {
        match answer {
            Answer::Opened(book) => self.opened(book, window),
            Answer::Failed(message) => self.message = Some(message),
            Answer::Laid(laid) => {
                if Some(&laid.format) == self.format.as_ref() {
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

    fn opened(&mut self, book: Opened, window: &mut Window) {
        window.set_window_title(&format!("{} · Recto", book.title));
        for picture in self.pictures.drain().filter_map(|(_, picture)| picture) {
            _ = window.drop_image(picture);
        }
        self.place = book.place;
        self.going = Some(Going::To(book.place));
        self.book = Some(Shelf { title: book.title, author: book.author, language: book.language, toc: book.toc, weights: book.weights });
        self.laid.clear();
        self.wanted.clear();
        self.back.clear();
        (self.shown, self.leaving, self.format, self.note, self.message) = (None, None, None, None, None);
    }

    /// Shows the chapter that was waited for, if it is there now.
    fn arrive(&mut self, cx: &mut Context<Self>) {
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
        self.show(Spread { laid, at, desk: self.desk, y }, place, turns, cx);
    }

    fn show(&mut self, spread: Spread, place: Place, turns: bool, cx: &mut Context<Self>) {
        self.leaving = if turns { self.shown.take() } else { None };
        self.turning = Glide::still(if turns { 0.0 } else { 1.0 });
        self.turning.toward(1.0, !cx.reduce_motion());
        self.shown = Some(spread);
        self.note = None;
        self.over_link = false;
        if self.place != place {
            self.place = place;
            self.save();
        }
        self.prepare();
    }

    fn save(&self) {
        if self.book.is_some() {
            _ = self.asks.send(Ask::Save(self.place, self.progress()));
        }
    }

    pub fn finish(&self) {
        self.save();
        let (done, wait) = std::sync::mpsc::channel();
        if self.asks.send(Ask::Finish(done)).is_ok() {
            _ = wait.recv_timeout(Duration::from_secs(2));
        }
    }

    /// Share of the book that was read, up to the end of what is shown.
    fn progress(&self) -> f32 {
        let (Some(book), Some(shown)) = (&self.book, &self.shown) else { return 0.0 };
        let laid = &shown.laid;
        let is_last = laid.chapter + 1 == book.weights.len() && match shown.y {
                Some(y) => y + shown.desk.height >= strip::tall(&laid.pages) - 1.0,
                None => shown.at + shown.desk.columns >= laid.pages.len(),
            };
        let within = if is_last { 1.0 } else { self.place.1 as f32 / laid.length.max(1) as f32 };
        progress(&book.weights, laid.chapter, within)
    }

    /// Has the chapter being read and the ones around it laid out in time.
    fn prepare(&mut self) {
        let (Some(book), Some(format)) = (&self.book, &self.format) else { return };
        let chapter = self.going.map_or(self.place.0, Going::chapter);
        // Short chapters may follow each other on one strip.
        let after = if self.settings.scroll { 4 } else { 1 };
        let near = [Some(chapter), Some(chapter + 1), chapter.checked_sub(1)].into_iter().chain((2..=after).map(|by| Some(chapter + by)));
        let near: Vec<usize> = near.flatten().filter(|&c| c < book.weights.len()).collect();
        self.laid.retain(|index, _| near.contains(index));
        let missing: Vec<usize> = near.into_iter().filter(|index| !self.laid.contains_key(index)).collect();
        if missing != self.wanted && !missing.is_empty() {
            _ = self.asks.send(Ask::Want(format.clone(), missing.clone()));
        }
        self.wanted = missing;
    }

    /// Called with every frame: a new size or look means new pages.
    fn fit(&mut self, width: f32, height: f32) {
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
        self.settings.size as f32 * self.settings.line()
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
        let gap = self.line() * 4.0;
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
        let laid = &spread.laid;
        let Some(y) = spread.y else {
            let count = spread.desk.columns * if beyond { 2 } else { 1 };
            let shown = (spread.at..laid.pages.len()).take(count).enumerate();
            return shown.map(|(n, index)| Piece { laid: laid.clone(), index, left: spread.desk.left[n % spread.desk.columns], top: spread.desk.top }).collect();
        };
        let height = spread.desk.height + 2.0 * spread.desk.top;
        let (above, below) = if beyond { (-height, 2.0 * height) } else { (0.0, height) };
        let gap = self.line() * 4.0;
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
                    pieces.push(Piece { laid: chapter.clone(), index, left: spread.desk.left[0], top });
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

    fn change(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings);
        if let Err(error) = self.settings.save(&self.settings_path) {
            eprintln!("recto: the settings could not be saved: {error}");
        }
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

    fn close_all(&mut self, cx: &mut Context<Self>) -> bool {
        let any = self.contents.is_open() || self.look.is_open() || self.note.is_some() || self.message.is_some();
        self.slide(Side::Contents, false, false, cx);
        self.slide(Side::Look, false, false, cx);
        (self.note, self.message) = (None, None);
        any
    }

    fn choose_file(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Open".into()) };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let answer = chosen.await;
            _ = this.update(cx, |this, cx| {
                match answer {
                    Ok(Ok(Some(paths))) => paths.into_iter().next().into_iter().for_each(|path| this.open(path)),
                    Ok(Err(error)) => this.message = Some(format!("The file chooser did not open: {error}")),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    // Keys and the pointer.

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keys = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if keys.control || keys.alt || keys.platform {
            match key {
                "o" if keys.control => self.choose_file(cx),
                "q" | "w" if keys.control => window.remove_window(),
                "=" | "+" if keys.control => self.change(cx, |s| s.step_size(1)),
                "-" if keys.control => self.change(cx, |s| s.step_size(-1)),
                "0" if keys.control => self.change(cx, |s| s.size = Settings::default().size),
                "left" if keys.alt => self.go_back(cx),
                "right" if keys.control => self.go_chapter(1, cx),
                "left" if keys.control => self.go_chapter(-1, cx),
                _ => return,
            }
        } else {
            match key {
                "space" if keys.shift => self.turn(false, cx),
                "down" | "j" if self.settings.scroll => self.roll(self.line() * 3.0, cx),
                "up" | "k" if self.settings.scroll => self.roll(self.line() * -3.0, cx),
                "s" => self.change(cx, |s| s.scroll = !s.scroll),
                "space" | "right" | "down" | "j" | "l" | "pagedown" => self.turn(true, cx),
                "left" | "up" | "k" | "h" | "pageup" => self.turn(false, cx),
                "home" => self.go((self.place.0, 0), cx),
                "end" => {
                    self.going = Some(Going::End(self.place.0));
                    self.arrive(cx);
                }
                "backspace" => self.go_back(cx),
                "c" | "tab" => self.slide(Side::Contents, !self.contents.is_open(), false, cx),
                "a" => self.slide(Side::Look, !self.look.is_open(), false, cx),
                "+" | "=" => self.change(cx, |s| s.step_size(1)),
                "-" => self.change(cx, |s| s.step_size(-1)),
                "f" | "f11" => window.toggle_fullscreen(),
                "escape" => {
                    if !self.close_all(cx) && window.is_fullscreen() {
                        window.toggle_fullscreen();
                    }
                }
                _ => return,
            }
        }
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
        let near = pieces.iter().flat_map(|piece| piece.page().runs.iter().filter_map(|run| Some((away(run, x - piece.left, y - piece.top)?, run.link.as_ref()?))));
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, link)| link.clone())
    }

    fn moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
        let width = f32::from(window.viewport_size().width);
        if event.pressed_button.is_none() && self.book.is_some() {
            if x < EDGE {
                self.slide(Side::Contents, true, true, cx);
            } else if x > width - EDGE {
                self.slide(Side::Look, true, true, cx);
            }
        }
        if self.contents.by_edge && x > PANEL + 60.0 {
            self.slide(Side::Contents, false, false, cx);
        }
        if self.look.by_edge && x < width - PANEL - 60.0 {
            self.slide(Side::Look, false, false, cx);
        }
        let frame = frame(window);
        let over = self.link_at(x - frame, y - frame).is_some();
        if over != self.over_link {
            self.over_link = over;
            cx.notify();
        }
    }

    fn pressed(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let frame = frame(window);
        let (x, y) = (f32::from(event.position.x) - frame, f32::from(event.position.y) - frame);
        if self.close_all(cx) {
            cx.notify();
            return;
        }
        if let Some(link) = self.link_at(x, y) {
            if link.starts_with("http://") || link.starts_with("https://") || link.starts_with("mailto:") {
                cx.open_url(&link);
                return;
            }
            let label = self.label(&link);
            self.clicked = (x, y);
            if let Some(format) = &self.format {
                let format = Format { width: NOTE - 48.0, height: 100_000.0, size: format.size * 0.88, ..format.clone() };
                _ = self.asks.send(Ask::Follow { link, label, format });
            }
            return;
        }
        if self.settings.scroll {
            return;
        }
        let width = f32::from(window.viewport_size().width) - 2.0 * frame;
        self.turn(x > width * 0.35, cx);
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

    fn wheeled(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        if self.settings.scroll {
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
            let mut draw = |pieces: &[Piece], opacity: f32, shift: f32| {
                let Some(first) = pieces.first() else { return };
                let family = FAMILIES.iter().find(|f| f.1 == first.laid.format.family).unwrap_or(&FAMILIES[0]).1;
                let paint = Paint { palette: colors, family, pictures: &pictures, opacity };
                for piece in pieces {
                    paint.page(piece.page(), bounds.origin + point(px(piece.left + shift), px(piece.top)), window);
                }
            };
            match (&leaving, &shown) {
                (Some(old), _) if part < 0.4 => draw(old, 1.0 - part / 0.4, -8.0 * way * part),
                (Some(_), Some(new)) => {
                    let there = (part - 0.4) / 0.6;
                    draw(new, there, 8.0 * way * (1.0 - there));
                }
                (_, Some(new)) => draw(new, 1.0, 0.0),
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
                .when(shown.y.is_some(), |row| row.h(px(FOOT)).items_end().bg(color(colors.paper))).justify_center().gap(px(18.0))
                .text_size(px(12.0)).text_color(color(colors.muted)).font_family(FAMILIES[0].1)
                .when(!title.is_empty() && self.desk.width > 340.0, |row| {
                    row.child(div().min_w_0().max_w(px(320.0)).truncate().child(title))
                })
                .when(shown.y.is_none(), |row| row.child(part(pages)))
                .child(part(percent)),
        )
    }

    /// The entry of the contents that is being read: the last one that begins
    /// before the end of the first page shown.
    fn entry(&self) -> usize {
        let (Some(book), Some(shown)) = (&self.book, &self.shown) else { return 0 };
        let (chapter, end) = (shown.laid.chapter, if shown.y.is_some() { self.place.1 + 1 } else { shown.pages().first().map_or(0, |page| page.end) });
        let start = |entry: &TocEntry| {
            let anchor = entry.anchor.as_ref().filter(|_| entry.chapter == chapter);
            (entry.chapter, anchor.and_then(|name| shown.laid.anchors.get(name)).copied().unwrap_or(0))
        };
        let begun = book.toc.iter().enumerate().filter(|(_, entry)| start(entry) < (chapter, end));
        begun.max_by_key(|(index, entry)| (start(entry), *index)).map_or(0, |(index, _)| index)
    }

    fn contents(&self, colors: Palette, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        let book = self.book.as_ref()?;
        let current = self.entry();
        let mut list = div().id("toc").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.toc_scroll).px(px(12.0)).pb(px(12.0));
        for (index, entry) in book.toc.iter().enumerate() {
            let is_current = index == current;
            let (chapter, anchor) = (entry.chapter, entry.anchor.clone());
            list = list.child(
                div().id(("entry", index)).flex().items_center().min_h(px(36.0)).py(px(7.0)).pr(px(10.0))
                    .pl(px(12.0 + 14.0 * entry.depth.min(4) as f32)).rounded(px(8.0)).cursor(CursorStyle::PointingHand)
                    .text_size(px(14.0)).line_height(relative(1.35))
                    .text_color(color(if is_current { colors.accent } else { colors.ink }))
                    .hover(|row| row.bg(color(colors.line).opacity(0.55)))
                    .child(div().flex_1().min_w_0().child(entry.title.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // A place within a chapter is found by the worker.
                        this.slide(Side::Contents, false, false, cx);
                        this.jump_to_entry(chapter, anchor.as_deref(), cx);
                    })),
            );
        }
        let head = div().px(px(24.0)).pt(px(26.0)).pb(px(18.0))
            .child(div().font_family(FAMILIES[0].1).text_size(px(20.0)).line_height(relative(1.25)).child(book.title.clone()))
            .child(div().mt(px(6.0)).text_size(px(13.0)).text_color(color(colors.muted)).child(book.author.clone()));
        let open = div().id("open").mx(px(12.0)).mb(px(12.0)).px(px(12.0)).h(px(40.0)).flex().items_center().justify_between()
            .rounded(px(8.0)).cursor(CursorStyle::PointingHand).text_size(px(14.0)).text_color(color(colors.muted))
            .hover(|row| row.bg(color(colors.line).opacity(0.55)))
            .child("Open another book")
            .child(div().text_size(px(12.0)).child("Ctrl O"))
            .on_click(cx.listener(|this, _, _, cx| this.choose_file(cx)));
        Some(div().id("contents").flex().flex_col().child(head).child(list).child(open))
    }

    fn jump_to_entry(&mut self, chapter: usize, anchor: Option<&str>, cx: &mut Context<Self>) {
        match anchor {
            Some(anchor) => _ = self.asks.send(Ask::Anchor(chapter, anchor.to_owned())),
            None => self.jump((chapter, 0), cx),
        }
    }

    fn look(&self, colors: Palette, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let settings = &self.settings;
        let heading = |text: &'static str| div().mt(px(22.0)).mb(px(8.0)).text_size(px(12.0)).text_color(color(colors.muted)).child(text);
        let mut themes = div().flex().flex_wrap().gap(px(8.0));
        let auto = palette("Auto", gpui::WindowAppearance::Light);
        for theme in std::iter::once(Palette { name: "Auto", ..auto }).chain(PALETTES) {
            let is_chosen = settings.theme == theme.name;
            themes = themes.child(
                div().id(theme.name).w(px(62.0)).h(px(48.0)).rounded(px(8.0)).border_1().cursor(CursorStyle::PointingHand)
                    .border_color(color(if is_chosen { colors.accent } else { colors.line }))
                    .when(is_chosen, |swatch| swatch.border_2())
                    .bg(color(theme.paper)).text_color(color(theme.ink)).text_size(px(12.0))
                    .flex().items_center().justify_center().child(theme.name)
                    .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.theme = theme.name.into()))),
            );
        }
        let mut fonts = div().flex().gap(px(8.0));
        for (index, (name, family)) in FAMILIES.into_iter().enumerate() {
            let is_chosen = settings.family == index;
            fonts = fonts.child(
                div().id(name).flex_1().h(px(44.0)).rounded(px(8.0)).border_1().cursor(CursorStyle::PointingHand)
                    .border_color(color(if is_chosen { colors.accent } else { colors.line }))
                    .flex().items_center().justify_center().font_family(family).text_size(px(15.0)).child(name)
                    .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.family = index))),
            );
        }
        let button = |id: (&'static str, usize), sign: &'static str| {
            div().id(id).size(px(40.0)).rounded(px(8.0)).flex().items_center().justify_center().text_size(px(18.0))
                .cursor(CursorStyle::PointingHand).hover(|b| b.bg(color(colors.line).opacity(0.55))).child(sign)
        };
        let row = |label: &'static str| div().h(px(44.0)).flex().items_center().text_size(px(14.0)).child(div().flex_1().child(label));
        let stepper = |label: &'static str, value: String, step: fn(&mut Settings, i32)| {
            row(label)
                .child(button((label, 0), "−").on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| step(s, -1)))))
                .child(div().w(px(30.0)).text_center().text_color(color(colors.muted)).child(value))
                .child(button((label, 1), "+").on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| step(s, 1)))))
        };
        let switch = |label: &'static str, on: bool, flip: fn(&mut Settings)| {
            row(label).id(label).cursor(CursorStyle::PointingHand)
                .child(
                    div().w(px(38.0)).h(px(22.0)).rounded_full().p(px(3.0)).flex()
                        .bg(color(if on { colors.accent } else { colors.line })).when(on, |s| s.justify_end())
                        .child(div().size(px(16.0)).rounded_full().bg(color(if on { colors.on_accent } else { colors.paper }))),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.change(cx, flip)))
        };
        div().id("look").overflow_y_scroll().px(px(22.0)).pb(px(20.0))
            .child(heading("Theme")).child(themes)
            .child(heading("Font")).child(fonts)
            .child(heading("Page"))
            .child(stepper("Text size", settings.size.to_string(), |s, by| s.step_size(by)))
            .child(stepper("Line spacing", (settings.spacing + 1).to_string(), |s, by| s.step_spacing(by as isize)))
            .child(stepper("Line length", (settings.measure + 1).to_string(), |s, by| s.step_measure(by as isize)))
            .child(switch("Even right edge", settings.justify, |s| s.justify = !s.justify))
            .child(switch("The book’s own styling", settings.book_style, |s| s.book_style = !s.book_style))
            .child(switch("Scroll instead of pages", settings.scroll, |s| s.scroll = !s.scroll))
            .when(!settings.scroll, |look| look.child(switch("Two pages if there is room", settings.spread, |s| s.spread = !s.spread)))
    }

    /// Puts a panel over the sheet, as far in as it has come.
    fn slid(&self, side: Side, inside: Stateful<gpui::Div>, colors: Palette, now: Instant) -> impl IntoElement + use<> {
        let part = match side {
            Side::Contents => self.contents.glide.at(now),
            Side::Look => self.look.glide.at(now),
        };
        let away = px(FRAME - (PANEL + 2.0 * FRAME) * (1.0 - part));
        inside.absolute().top(px(FRAME)).bottom(px(FRAME)).w(px(PANEL)).max_w(relative(0.92)).rounded(px(12.0)).occlude()
            .bg(color(colors.surface)).border_1().border_color(color(colors.line)).shadow_lg()
            .map(|panel| if side == Side::Contents { panel.left(away) } else { panel.right(away) })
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
                div().id("note-go").px(px(24.0)).h(px(40.0)).flex().items_center().text_size(px(13.0))
                    .text_color(color(colors.accent)).cursor(CursorStyle::PointingHand).child("Go to the note")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.note = None;
                        this.jump(place, cx);
                    })),
            )
    }

    fn welcome(&self, colors: Palette, cx: &mut Context<Self>) -> AnyElement {
        div().absolute().inset_0().flex().flex_col().items_center().justify_center().gap(px(14.0))
            .child(div().font_family(FAMILIES[0].1).text_size(px(34.0)).child("Recto"))
            .child(div().max_w(px(420.0)).text_center().text_size(px(15.0)).text_color(color(colors.muted))
                .child(self.message.clone().unwrap_or_else(|| "Drop a book here, or choose one.".into())))
            .child(
                div().id("choose").mt(px(10.0)).px(px(22.0)).h(px(44.0)).rounded(px(8.0)).flex().items_center()
                    .bg(color(colors.accent)).text_color(color(colors.on_accent)).text_size(px(15.0))
                    .cursor(CursorStyle::PointingHand).child("Open a book")
                    .on_click(cx.listener(|this, _, _, cx| this.choose_file(cx))),
            )
            .into_any_element()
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

/// The frame leaves in full screen, where the sheet is all there is.
fn frame(window: &Window) -> f32 {
    if window.is_fullscreen() { 0.0 } else { FRAME }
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
        let frame = frame(window);
        let size = window.viewport_size();
        let (width, height) = (f32::from(size.width) - 2.0 * frame, f32::from(size.height) - 2.0 * frame);
        self.fit(width, height);
        let now = Instant::now();
        self.roll_on(now, cx);
        self.ask_for_pictures(window.scale_factor());
        self.forget_pictures(window);
        if [self.turning, self.rolling, self.contents.glide, self.look.glide].iter().any(|glide| !glide.is_done(now)) {
            window.request_animation_frame();
        } else {
            self.leaving = None;
        }
        if self.first_frame && self.shown.is_some() {
            self.first_frame = false;
            window.on_next_frame(|_, _| crate::report_start());
        }
        let is_slid = |panel: &Panel| panel.is_open() || !panel.glide.is_done(now);
        let contents = if is_slid(&self.contents) { self.contents(colors, cx) } else { None };
        let look = is_slid(&self.look).then(|| self.look(colors, cx));
        let message = self.message.clone().filter(|_| self.book.is_some());

        div().size_full().relative().bg(color(colors.surface)).text_color(color(colors.ink)).font_family(FAMILIES[1].1)
            .p(px(frame)).track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::moved))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                paths.paths().first().cloned().into_iter().for_each(|path| this.open(path));
                cx.notify();
            }))
            .child(
                div().id("sheet").size_full().relative().overflow_hidden().bg(color(colors.paper))
                    .when(frame > 0.0, |sheet| sheet.rounded(px(10.0)).shadow_sm())
                    .when(self.over_link, |sheet| sheet.cursor(CursorStyle::PointingHand))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
                    .on_mouse_down(MouseButton::Navigate(gpui::NavigationDirection::Back), cx.listener(|this, _, _, cx| this.go_back(cx)))
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| this.wheeled(event, cx)))
                    .child(self.sheet(colors, now))
                    // A strip fades out above the footer.
                    .when(self.settings.scroll && self.shown.is_some(), |sheet| {
                        let paper = color(colors.paper);
                        let fade = linear_gradient(0.0, linear_color_stop(paper, 0.0), linear_color_stop(paper.opacity(0.0), 1.0));
                        sheet.child(div().absolute().bottom(px(FOOT)).left_0().right_0().h(px(28.0)).bg(fade))
                    })
                    .children(self.footer(colors))
                    .when(self.book.is_none(), |sheet| sheet.child(self.welcome(colors, cx)))
                    .children(self.note.as_ref().map(|note| self.note(note, colors, width, height, cx)))
                    .children(message.map(|text| {
                        div().absolute().bottom(px(40.0)).left_0().right_0().flex().justify_center().child(
                            div().max_w(px(520.0)).px(px(18.0)).py(px(12.0)).rounded(px(8.0)).bg(color(colors.ink))
                                .text_color(color(colors.paper)).text_size(px(14.0)).child(text),
                        )
                    })),
            )
            .children(contents.map(|inside| self.slid(Side::Contents, inside, colors, now)))
            .children(look.map(|inside| self.slid(Side::Look, inside, colors, now)))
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
