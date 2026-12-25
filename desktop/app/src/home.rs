//! The desk: the passage where reading stopped, and the shelf below it.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Instant;

use gpui::{
    BoxShadow,    Role, ScrollHandle, 
    AnyElement, Bounds, Context, CursorStyle, Entity, EventEmitter, FocusHandle, KeyDownEvent, ListAlignment, ListOffset, ListState,
    MouseButton, MouseDownEvent, ObjectFit, Pixels, Render, RenderImage, SharedString, Stateful, Window, canvas, div,
    img, linear_color_stop, linear_gradient, list, prelude::*, px, relative,
};
use recto_core::{BookStats, ShelfBook};
use recto_typeset::{Format, Page};

use crate::draw::{Paint, Pictures};
use crate::field::{Field, Typed};
use crate::dates;
use crate::librarian::{Errand, Library, Synced};
use crate::bar::{frame, top};
use crate::keys::{Command, Group, Keys};
use crate::bloom::Spots;
use crate::motion::{Glide, LONG, MEDIUM, follow};
use crate::preferences::{Tab, part};
use crate::reader::{Panel, Reader, panel};
use crate::migration::App;
use crate::settings::FAMILIES;
use crate::shelf::{Show, Sort, arrange};
use crate::study::Subject;
use crate::page;
use crate::press::{Button, rolls, scroller};
use crate::theme::{Light, Palette, color, light_of, palette};
use crate::worker::Place;

/// Width over height.
const COVER: f32 = 0.68;
/// The slimmest a book on the shelf gets, which is also how high a board is.
const SLIM: f32 = 0.62;
/// Covers kept in memory, more than fit on a large screen.
const KEPT: usize = 72;
const LINES: usize = 6;

/// The shadow under a cover, deeper the higher it is lifted.
fn shade(lift: f32) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.0), px(1.0 + 9.0 * lift), gpui::black().opacity(0.10 + 0.08 * lift.min(1.0))).blur_radius(px(3.0 + 19.0 * lift))]
}

/// Book cloth for books without a cover, and the thread of their titles.
const CLOTH: [u32; 6] = [0x7C3B26, 0x5B5A34, 0x2F5350, 0x6B4A2B, 0x5E3347, 0x3D4A63];
const THREAD: u32 = 0xFFF6E9;

pub enum Wish {
    Open(ShelfBook),
    /// Next to the book that is being read.
    Beside(ShelfBook),
    /// Go on in the book that is open.
    GoOn,
    PickFile,
    PickFolder,
    Study(Subject),
    Reading,
    Shortcuts,
    Settings(Tab),
    /// The sidebar stays, or goes.
    Dock,
    SyncFolder,
    Backup,
    Restore,
    Bring(App),
    Desk,
    /// The window that goes anywhere.
    Find,
}

enum Row {
    Current(usize),
    Bar,
    Title(String),
    Books(Vec<usize>),
    /// Said instead of books.
    Nothing(&'static str),
}

/// What asks to be sure before it is removed.
#[derive(Clone, Copy, PartialEq)]
enum Remove {
    Folder(i64),
    Collection(i64),
    Sync,
}

/// A cover, if it is there, and the frame it was last seen in.
type Seen = (Option<Arc<RenderImage>>, u64);

pub struct Home {
    pub focus: FocusHandle,
    reader: Entity<Reader>,
    errands: Sender<Errand>,
    pub library: Library,
    /// The library was read at least once.
    pub is_known: bool,
    pub show: Show,
    rows: Vec<Row>,
    list: ListState,
    columns: usize,
    /// Width of a cover on the shelf.
    cell: f32,
    /// Covers by book and width, and when they were last seen.
    covers: HashMap<(i64, u32), Seen>,
    /// Where the covers are that can be seen.
    pub spots: Spots,
    hovered: Option<i64>,
    /// Another shelf, on its way into view.
    changes: Glide,
    /// The book whose cover is on its way to the page or back.
    pub away: Option<i64>,
    frames: u64,
    /// Large covers that were asked for.
    waiting: std::collections::HashSet<i64>,
    /// The color of each cover that was seen, if it has one.
    lights: HashMap<i64, Option<Light>>,
    /// Where the mark in the rail is, from its top.
    pub mark: Option<Glide>,
    passage: Option<Page>,
    passage_of: Option<(i64, Place, Format)>,
    selected: Option<i64>,
    details: Panel,
    detail: Option<i64>,
    sorting: bool,
    sure: Option<Remove>,
    field: Entity<Field>,
    pub status: Option<String>,
    pub synced: Synced,
    /// How long the book in the details was read.
    stats: Option<(i64, BookStats)>,
    first_frame: bool,
    details_scroll: ScrollHandle,
}

impl EventEmitter<Wish> for Home {}

impl Home {
    pub fn new(reader: Entity<Reader>, errands: Sender<Errand>, cx: &mut Context<Self>) -> Self {
        let still = Panel { glide: Glide::still(0.0), by_edge: false };
        let colors = palette("Auto", gpui::WindowAppearance::Light);
        let field = cx.new(|cx| Field::new("New collection", colors, cx));
        cx.subscribe(&field, |this, field, typed: &Typed, cx| {
            if matches!(typed, Typed::Done) {
                let name = field.read(cx).text.clone();
                this.ask(Errand::Collect(name, this.detail));
                field.update(cx, Field::clear);
            }
        })
        .detach();
        cx.observe(&reader, |_, _, cx| cx.notify()).detach();
        Self {
            focus: cx.focus_handle(),
            reader,
            errands,
            library: Library::default(),
            is_known: false,
            show: Show::All,
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(400.0)),
            columns: 0,
            cell: 0.0,
            covers: HashMap::new(),
            spots: Spots::default(),
            hovered: None,
            changes: Glide::still(1.0),
            away: None,
            frames: 0,
            waiting: std::collections::HashSet::new(),
            lights: HashMap::new(), mark: None,
            passage: None,
            passage_of: None,
            selected: None,
            details: still,
            detail: None,
            sorting: false,
            sure: None,
            field,
            status: None,
            synced: Synced::default(),
            stats: None,
            first_frame: true,
            details_scroll: ScrollHandle::new(),
        }
    }

    /// Letters go into a field now.
    pub fn is_typing(&self, window: &Window, cx: &gpui::App) -> bool {
        self.field.read(cx).focus.is_focused(window)
    }

    pub fn ask(&self, errand: Errand) {
        _ = self.errands.send(errand);
    }

    // What the librarian and the worker say.

    pub fn know(&mut self, library: Library, cx: &mut Context<Self>) {
        self.library = library;
        self.is_known = true;
        if let Show::Collection(id) = self.show
            && !self.library.collections.iter().any(|c| c.id == id)
        {
            self.show = Show::All;
        }
        // Covers that were missing may be there now.
        self.covers.retain(|_, (cover, _)| cover.is_some());
        self.arrange(cx);
    }

    pub fn cover_came(&mut self, book: i64, width: u32, cover: Option<Arc<RenderImage>>, window: &mut Window, cx: &mut Context<Self>) {
        self.lights.entry(book).or_insert_with(|| cover.as_ref().and_then(|cover| light_of(cover.as_bytes(0)?)));
        if width == 420 {
            self.waiting.remove(&book);
        }
        let before = self.covers.insert((book, width), (cover, self.frames));
        if let Some((Some(old), _)) = before {
            _ = window.drop_image(old);
        }
        while self.covers.len() > KEPT {
            let Some((&oldest, _)) = self.covers.iter().min_by_key(|(_, (_, seen))| *seen).filter(|(_, (_, seen))| *seen < self.frames) else { break };
            if let Some((Some(cover), _)) = self.covers.remove(&oldest) {
                _ = window.drop_image(cover);
            }
        }
        cx.notify();
    }

    pub fn stats_came(&mut self, book: i64, stats: BookStats, cx: &mut Context<Self>) {
        self.stats = Some((book, stats));
        cx.notify();
    }

    pub fn passage_came(&mut self, page: Option<Page>, cx: &mut Context<Self>) {
        self.passage = page;
        cx.notify();
    }

    pub fn keys(&self, cx: &gpui::App) -> Keys {
        self.reader.read(cx).settings.keys.clone()
    }

    pub fn show_shelf(&mut self, show: Show, cx: &mut Context<Self>) {
        if self.show != show {
            self.changes = Glide::still(0.0);
            self.changes.glide(1.0, MEDIUM, !cx.reduce_motion());
        }
        self.show = show;
        self.selected = None;
        self.arrange(cx);
    }

    /// The light that falls from the cover of a book. It is looked at if it was not yet.
    pub fn light(&mut self, book: i64, colors: Palette, scale: f32) -> Option<Light> {
        if !self.lights.contains_key(&book) {
            _ = self.cover_of(book, "", 46.0, colors, scale);
        }
        self.lights.get(&book).copied().flatten()
    }

    fn sort(&self, cx: &Context<Self>) -> usize {
        self.reader.read(cx).settings.sort.min(Sort::ALL.len() - 1)
    }

    /// The book on top: the one that is open, or else the one read last.
    pub fn current(&self, cx: &gpui::App) -> Option<usize> {
        let books = &self.library.books;
        let open = self.reader.read(cx).reading().and_then(|(id, _)| books.iter().position(|book| book.id == id));
        open.or_else(|| books.iter().position(|book| book.opened_at > 0 && !book.finished))
    }

    /// Fills the rows anew, as after a change of the library, order or width.
    fn arrange(&mut self, cx: &mut Context<Self>) {
        let current = self.current(cx);
        let groups = arrange(&self.library.books, &self.library.collections, self.show, Sort::ALL[self.sort(cx)].0);
        let mut rows: Vec<Row> = current.map(Row::Current).into_iter().collect();
        rows.push(Row::Bar);
        for group in groups {
            // It is on top already.
            let books: Vec<usize> = group.books.into_iter().filter(|&book| self.show != Show::All || Some(book) != current).collect();
            if books.is_empty() {
                continue;
            }
            rows.extend(group.title.map(Row::Title));
            rows.extend(books.chunks(self.columns.max(1)).map(|row| Row::Books(row.to_vec())));
        }
        if !rows.iter().any(|row| matches!(row, Row::Books(_))) && (self.show != Show::All || current.is_none()) {
            rows.push(Row::Nothing(if self.show == Show::All { "Books you open will stand here." } else { "No books here." }));
        }
        let top = self.list.logical_scroll_top();
        self.rows = rows;
        self.list.reset(self.rows.len());
        if top.item_ix < self.rows.len() {
            self.list.scroll_to(top);
        }
        cx.notify();
    }

    /// The desk as it is when coming to it.
    pub fn come(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        self.list.scroll_to(ListOffset::default());
        self.arrange(cx);
    }

    // Keys and the pointer.

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Letters typed into the field are not commands.
        if self.field.read(cx).focus.is_focused(window) && event.keystroke.key != "escape" {
            return;
        }
        if event.keystroke.key == "escape" {
            if !self.close_all(cx) {
                self.selected = None;
                self.list.scroll_to(ListOffset::default());
            }
            return cx.notify();
        }
        let Some(command) = self.reader.read(cx).settings.keys.command(Group::Desk, &event.keystroke) else { return };
        match command {
            Command::ShelfRight => self.select(1, cx),
            Command::ShelfLeft => self.select(-1, cx),
            Command::ShelfDown => self.select(self.columns as isize, cx),
            Command::ShelfUp => self.select(-(self.columns as isize), cx),
            Command::Read => match self.selected.and_then(|id| self.library.books.iter().find(|book| book.id == id)) {
                Some(book) => cx.emit(Wish::Open(book.clone())),
                None => cx.emit(Wish::GoOn),
            },
            Command::About => {
                let current = self.current(cx).map(|index| self.library.books[index].id);
                if let Some(book) = self.selected.or(current) {
                    self.tell_about(book, cx);
                }
            }
            Command::Folders => cx.emit(Wish::Settings(Tab::Library)),
            Command::GoNotes => cx.emit(Wish::Study(Subject::Notes)),
            Command::GoReading => cx.emit(Wish::Reading),
            Command::GoSearch => cx.emit(Wish::Study(Subject::Search)),
            _ => return,
        }
        cx.notify();
    }

    fn select(&mut self, by: isize, cx: &mut Context<Self>) {
        let order: Vec<(usize, i64)> = self.rows.iter().enumerate()
            .filter_map(|(row, what)| if let Row::Books(books) = what { Some((row, books)) } else { None })
            .flat_map(|(row, books)| books.iter().map(move |&book| (row, book)))
            .map(|(row, book)| (row, self.library.books[book].id)).collect();
        let at = self.selected.and_then(|id| order.iter().position(|(_, book)| *book == id));
        let next = match at {
            None if by > 0 => Some(0),
            None => None,
            // Up from the first row leads back to the book on top.
            Some(at) => at.checked_add_signed(by).map(|next| next.min(order.len() - 1)),
        };
        let found = next.and_then(|next| order.get(next));
        self.selected = found.map(|(_, book)| *book);
        match found {
            Some((row, _)) => self.list.scroll_to_reveal_item(*row),
            None => self.list.scroll_to(ListOffset::default()),
        }
        cx.notify();
    }

    fn slide_details(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.details.is_open() != open {
            self.details.glide.glide(if open { 1.0 } else { 0.0 }, LONG, !cx.reduce_motion());
            self.field.update(cx, Field::clear);
            cx.notify();
        }
    }

    fn tell_about(&mut self, book: i64, cx: &mut Context<Self>) {
        self.detail = Some(book);
        self.ask(Errand::Stats(book));
        self.slide_details(true, cx);
    }

    pub fn close_all(&mut self, cx: &mut Context<Self>) -> bool {
        let any = self.details.is_open() || self.sorting;
        self.slide_details(false, cx);
        self.sorting = false;
        any
    }

    // Drawing.

    /// The cover of a book this wide, or its title on cloth.
    fn cover(&mut self, index: usize, width: f32, colors: Palette, scale: f32) -> gpui::Div {
        let book = &self.library.books[index];
        let (id, uri, title) = (book.id, book.uri.clone(), book.title.clone());
        self.cover_from(id, Some(uri), &title, width, colors, scale)
    }

    /// The same as tall as the book really is.
    fn standing(&mut self, index: usize, width: f32, colors: Palette, scale: f32) -> gpui::Div {
        let id = self.library.books[index].id;
        let cover = self.cover(index, width, colors, scale);
        let size = self.covers.get(&(id, (width * scale).ceil() as u32)).and_then(|(cover, _)| Some(cover.as_ref()?.size(0)));
        let shape = size.map_or(COVER, |size| size.width.0 as f32 / size.height.0.max(1) as f32).clamp(SLIM, 1.0);
        // The one on top counts, if it is on its shelf as well.
        let spots = self.spots.clone();
        cover.h(px((width / shape).round())).when(self.away == Some(id), |cover| cover.opacity(0.0)).child(canvas(move |bounds, _, _| _ = *spots.borrow_mut().entry(id).or_insert(bounds), |_, _, _, _| ()).absolute().inset_0())
    }

    /// The largest picture there is of a cover.
    pub fn picture(&self, book: i64) -> Option<Arc<RenderImage>> {
        let all = self.covers.iter().filter(|((id, _), _)| *id == book);
        all.filter_map(|((_, width), (cover, _))| Some((*width, cover.clone()?))).max_by_key(|(width, _)| *width).map(|(_, cover)| cover)
    }

    /// A cover for a picture. Nothing until it is known whether there is one.
    pub fn large_cover(&mut self, id: i64) -> Option<Option<Arc<RenderImage>>> {
        const WIDE: u32 = 420;
        let Some(uri) = self.library.books.iter().find(|book| book.id == id).map(|book| book.uri.clone()) else { return Some(None) };
        let frames = self.frames;
        if let Some((cover, seen)) = self.covers.get_mut(&(id, WIDE)) {
            *seen = frames;
            let (cover, is_waiting) = (cover.clone(), self.waiting.contains(&id));
            return if cover.is_none() && is_waiting { None } else { Some(cover) };
        }
        self.covers.insert((id, WIDE), (None, frames));
        self.waiting.insert(id);
        _ = self.errands.send(Errand::Cover { book: id, uri, width: WIDE });
        None
    }

    /// How far a cover is lifted toward the pointer.
    fn lift(&self, id: i64, window: &mut Window, cx: &gpui::App) -> f32 {
        follow(("lift", id as u64), if self.hovered == Some(id) { 1.0 } else { 0.0 }, MEDIUM, window, cx)
    }

    fn hover(&mut self, id: i64, is_over: bool, cx: &mut Context<Self>) {
        let now = if is_over { Some(id) } else { self.hovered.filter(|over| *over != id) };
        if now != self.hovered {
            self.hovered = now;
            cx.notify();
        }
    }

    /// The same of a book that may not be on the shelf any more.
    pub fn cover_of(&mut self, id: i64, title: &str, width: f32, colors: Palette, scale: f32) -> gpui::Div {
        let uri = self.library.books.iter().find(|book| book.id == id).map(|book| book.uri.clone());
        self.cover_from(id, uri, title, width, colors, scale)
    }

    fn cover_from(&mut self, id: i64, uri: Option<String>, title: &str, width: f32, colors: Palette, scale: f32) -> gpui::Div {
        let pixels = (width * scale).ceil() as u32;
        let frames = self.frames;
        let known = self.covers.get_mut(&(id, pixels)).map(|(cover, seen)| {
            *seen = frames;
            cover.clone()
        });
        if known.is_none() && let Some(uri) = uri {
            self.covers.insert((id, pixels), (None, frames));
            _ = self.errands.send(Errand::Cover { book: id, uri, width: pixels });
        }
        // Until this size of it is there, another does.
        let shown = known.flatten().or_else(|| self.picture(id));
        let frame = div().relative().flex_none().w(px(width)).h(px((width / COVER).round())).rounded(px(4.0)).overflow_hidden().shadow_sm();
        match shown {
            Some(cover) => frame
                .child(img(cover).size_full().object_fit(ObjectFit::Cover).rounded(px(4.0)))
                // White covers glare in the dark.
                .when(colors.dark, |frame| frame.child(div().absolute().inset_0().rounded(px(4.0)).bg(gpui::black().opacity(0.18)))),
            None => {
                frame.bg(color(cloth(title))).p(px(width * 0.1)).child(
                    div().font_family(FAMILIES[0].1).text_size(px((width * 0.1).clamp(9.0, 20.0))).line_height(relative(1.4))
                        .text_color(color(THREAD)).line_clamp(6).child(shown_title(title)),
                )
            }
        }
    }

    fn row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = self.colors(window, cx);
        let content = self.content(window);
        let inside = match self.rows.get(index) {
            Some(Row::Current(book)) => self.current_row(*book, content, colors, window, cx),
            Some(Row::Bar) => self.bar(colors, cx),
            Some(Row::Title(title)) => div().pt(px(10.0)).pb(px(14.0)).text_size(px(15.0)).font_family(FAMILIES[0].1)
                .text_color(color(colors.muted)).child(title.clone()).into_any_element(),
            Some(Row::Books(books)) => {
                let books = books.clone();
                let board = div().absolute().top(px((self.cell / SLIM).round())).left(px(-16.0)).right(px(-16.0)).h(px(4.0)).rounded(px(2.0)).bg(color(colors.line)).shadow_sm();
                let mut row = div().relative().flex().gap(px(GAP)).pb(px(30.0)).child(board);
                for book in books {
                    row = row.child(self.book(book, colors, window, cx));
                }
                row.into_any_element()
            }
            Some(Row::Nothing(text)) => div().py(px(30.0)).text_size(px(15.0)).text_color(color(colors.muted)).child(*text).into_any_element(),
            None => div().into_any_element(),
        };
        let top = if index == 0 { 60.0 } else { 0.0 };
        let is_current = matches!(self.rows.get(index), Some(Row::Current(_)));
        let now = Instant::now();
        if !self.changes.is_done(now) {
            window.request_animation_frame();
        }
        let seen = if is_current { 1.0 } else { self.changes.at(now) };
        // The shelf is a sheet that lies below the book, on the same desk.
        let lies = index == 1 && matches!(self.rows.first(), Some(Row::Current(_)));
        div().w_full().when(is_current || lies, |row| row.bg(color(colors.surface))).child(div().w_full().flex().justify_center().pt(px(top))
            .when(lies, |row| row.pt(px(30.0)).bg(color(colors.paper)).rounded_t(px(16.0))).child(div().w(px(content)).opacity(seen).child(inside))).into_any_element()
    }

    /// The passage where reading stopped, set as on the page.
    fn current_row(&mut self, index: usize, content: f32, colors: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let is_narrow = content < 620.0;
        let cover_width = if is_narrow { 96.0 } else { 236.0 };
        let space = if is_narrow { 22.0 } else { 56.0 };
        let width = (content - cover_width - space).min(600.0);
        let reader = self.reader.read(cx);
        let book = self.library.books[index].clone();
        let is_open = reader.reading().is_some_and(|(id, _)| id == book.id);
        if is_open && let (Some((id, place)), Some(format)) = (reader.reading(), reader.format_of(width)) {
            let wanted = (id, place, format);
            if self.passage_of.as_ref() != Some(&wanted) {
                reader.ask_for_passage(wanted.1, wanted.2.clone(), LINES);
                self.passage_of = Some(wanted);
            }
        }
        let line = self.passage_of.as_ref().map_or(29.0, |(_, _, format)| (format.size * format.line).round());
        let family = crate::fonts::family(reader.settings.family);
        let page = self.passage.clone().filter(|_| is_open);
        let height = page.as_ref().and_then(|page| page.runs.last()).map_or(line, |run| run.baseline + 10.0);
        let passage = canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, _, window, _| {
            if let Some(page) = &page {
                let pictures = Pictures::new();
                Paint { palette: colors, family, pictures: &pictures, opacity: 1.0, lights: None }.page(page, bounds.origin, window);
            }
        });
        let paper = color(colors.surface);
        let part = reader.part_now().filter(|_| is_open);
        let state = if book.finished { "Finished".to_owned() } else { format!("{:.0}% read", book.progress * 100.0) };
        let id = book.id;
        let lift = self.lift(id, window, cx);
        let cover = self.standing(index, cover_width, colors, window.scale_factor()).top(px(-5.0 * lift)).shadow(shade(1.0 + lift));
        let name = [if book.finished { "Read again" } else { "Go on reading" }, &shown_title(&book.title), &book.author, &state].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
        div().id("current").press(name, colors).active(|book| book.opacity(1.0)).on_hover(cx.listener(move |this, over, _, cx| this.hover(id, *over, cx))).flex().gap(px(space)).pb(px(52.0)).cursor(CursorStyle::PointingHand)
            .child(cover)
            .child(
                div().flex_1().min_w_0().flex().flex_col()
                    .child(div().font_family(FAMILIES[0].1).text_size(px(if is_narrow { 22.0 } else { 42.0 })).line_height(relative(1.15)).line_clamp(2).child(shown_title(&book.title)))
                    .child(div().mt(px(6.0)).text_size(px(14.0)).text_color(color(colors.muted)).truncate().child(book.author.clone()))
                    .child(
                        div().relative().mt(px(if is_narrow { 14.0 } else { 26.0 })).w(px(width)).h(px(height)).child(passage.size_full())
                            // The text goes on, so its last line fades.
                            .child(div().absolute().bottom_0().left(px(-14.0)).right(px(-14.0)).h(px(line * 1.6)).bg(linear_gradient(
                                0.0, linear_color_stop(paper, 0.05), linear_color_stop(paper.opacity(0.0), 1.0),
                            ))),
                    )
                    .child(
                        div().mt(px(20.0)).flex().items_center().gap(px(18.0)).text_size(px(14.0))
                            .child(div().flex_none().h(px(40.0)).px(px(18.0)).rounded(px(8.0)).flex().items_center().bg(color(colors.accent)).text_color(color(colors.on_accent))
                                .child(if book.finished { "Read again" } else { "Go on reading" }))
                            .child(div().min_w_0().truncate().text_color(color(colors.muted)).child([Some(state), part].into_iter().flatten().collect::<Vec<_>>().join(" · "))),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.close_all(cx) && let Some(book) = this.library.books.iter().find(|book| book.id == id) {
                    cx.emit(Wish::Open(book.clone()));
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, _: &MouseDownEvent, _, cx| this.tell_about(id, cx)))
            .into_any_element()
    }

    /// What is shown, and in what order.
    fn bar(&self, colors: Palette, cx: &mut Context<Self>) -> AnyElement {
        let word = |id: SharedString, text: SharedString, is_chosen: bool| {
            div().id(id).press(text.clone(), colors).aria_selected(is_chosen).px(px(6.0)).mx(px(-6.0)).h(px(36.0)).flex().items_center().text_size(px(14.0)).cursor(CursorStyle::PointingHand)
                .text_color(color(if is_chosen { colors.ink } else { colors.muted })).hover(|word| word.text_color(color(colors.ink)))
                .child(div().pb(px(3.0)).border_b_1().border_color(if is_chosen { color(colors.accent) } else { gpui::transparent_black() }).child(text))
        };
        let sort = self.sort(cx);
        let order = word("sort".into(), Sort::ALL[sort].1.into(), false).on_click(cx.listener(|this, _, _, cx| {
            this.sorting = !this.sorting;
            this.list.remeasure();
            cx.notify();
        }));
        let mut orders = div().flex().flex_wrap().justify_end().gap_x(px(22.0));
        for (index, (_, name)) in Sort::ALL.into_iter().enumerate() {
            orders = orders.child(word(format!("sort {name}").into(), name.into(), index == sort).on_click(cx.listener(move |this, _, _, cx| {
                this.sorting = false;
                this.reader.update(cx, |reader, cx| reader.change(cx, |settings| settings.sort = index));
                this.arrange(cx);
            })));
        }
        let is_first = !matches!(self.rows.first(), Some(Row::Current(_)));
        // The sidebar has the rest.
        let fixed = Show::FIXED.into_iter().find(|(show, _)| *show == self.show).map(|(_, name)| name.to_owned());
        let name = fixed.or_else(|| self.library.collections.iter().find(|c| self.show == Show::Collection(c.id)).map(|c| c.name.clone())).unwrap_or_default();
        div().pb(px(26.0)).when(is_first, |bar| bar.pt(px(30.0)))
            .child(div().flex().items_center().child(div().flex_1().font_family(FAMILIES[0].1).text_size(px(22.0)).child(name)).child(order))
            .when(self.sorting, |bar| bar.child(orders))
            .into_any_element()
    }

    fn book(&mut self, index: usize, colors: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let width = self.cell;
        let id = self.library.books[index].id;
        let lift = self.lift(id, window, cx);
        let cover = self.standing(index, width, colors, window.scale_factor()).shadow(shade(lift));
        let book = &self.library.books[index];
        let is_selected = self.selected == Some(id);
        let state = match (book.finished, book.opened_at > 0) {
            (true, _) => "finished".to_owned(),
            (_, true) => format!("{:.0}% read", book.progress * 100.0),
            _ => "not started".to_owned(),
        };
        let name = [shown_title(&book.title), book.author.clone(), state].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
        let part = if book.finished { 1.0 } else { book.progress.clamp(0.02, 1.0) };
        let cover = cover.when(book.finished || book.opened_at > 0, |cover| {
            cover.child(div().absolute().bottom_0().left_0().right_0().h(px(4.0)).bg(gpui::black().opacity(0.35))
                .child(div().h_full().w(relative(part)).bg(color(colors.accent))))
        });
        div().id(("book", id as u64)).press(name, colors).active(|book| book.opacity(1.0)).on_hover(cx.listener(move |this, over, _, cx| this.hover(id, *over, cx))).when(is_selected, |book| book.aria_active_descendant()).w(px(width)).flex_none().cursor(CursorStyle::PointingHand)
            .child(
                div().h(px((width / SLIM).round())).flex().flex_col().justify_end().child(div().relative().top(px(-6.0 * lift)).rounded(px(6.0)).border_2().m(px(-4.0)).p(px(2.0))
                    .border_color(if is_selected { color(colors.accent) } else { gpui::transparent_black() })
                    .child(cover)),
            )
            .child(div().mt(px(16.0)).text_size(px(14.0)).line_height(relative(1.3)).font_family(FAMILIES[0].1).line_clamp(2).child(shown_title(&book.title)))
            .child(div().mt(px(2.0)).text_size(px(12.0)).text_color(color(colors.muted)).truncate().child(book.author.clone()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.close_all(cx) && let Some(book) = this.library.books.iter().find(|book| book.id == id) {
                    cx.emit(Wish::Open(book.clone()));
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, _: &MouseDownEvent, _, cx| this.tell_about(id, cx)))
    }

    /// Folders, collections, the phone and the backup, for the settings.
    pub fn keeping(&self, colors: Palette, content: f32, cx: &mut Context<Self>) -> gpui::Div {
        let said = |text: String| div().pb(px(8.0)).text_size(px(13.0)).line_height(relative(1.5)).text_color(color(colors.muted)).child(text);
        let wide = if content >= 760.0 { (content - 72.0) / 2.0 } else { content };
        let part = |name: &'static str| part(name, colors).w(px(wide));
        let act = |icon: &'static str, name: &'static str| page::choice(name, name, Some(icon), false, colors).justify_start().mx(px(-12.0));
        let removal = |what: Remove, name: String, note: String, cx: &mut Context<Self>| {
            let is_sure = self.sure == Some(what);
            let key = match what { Remove::Folder(id) => format!("folder {id}"), Remove::Collection(id) => format!("collection {id}"), Remove::Sync => "sync".into() };
            let label = if is_sure { format!("Remove {name}, press again to do it") } else { format!("Remove {name}") };
            line(SharedString::from(key.clone()), colors).mx(px(-12.0)).cursor(CursorStyle::Arrow).text_color(color(colors.ink))
                .child(div().flex_1().min_w_0().truncate().child(name))
                .child(div().flex_none().text_size(px(12.0)).text_color(color(colors.muted)).child(note))
                .child(
                    div().id(SharedString::from(key + " remove")).press(label, colors).flex_none().px(px(6.0)).text_size(px(12.0)).cursor(CursorStyle::PointingHand)
                        .text_color(color(if is_sure { colors.accent } else { colors.muted })).child(if is_sure { "Remove?" } else { "×" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.sure == Some(what) {
                                this.sure = None;
                                this.ask(match what { Remove::Folder(id) => Errand::RemoveFolder(id), Remove::Collection(id) => Errand::DropCollection(id), Remove::Sync => Errand::SyncFolder(None) });
                            } else {
                                this.sure = Some(what);
                            }
                            cx.notify();
                        })),
                )
        };
        let mut folders = part("Folders").child(said("Books in these folders stand on your shelf. Nothing is moved or copied.".into()));
        for folder in &self.library.folders {
            let note = if self.library.unreachable.contains(&folder.id) { "not there now".into() } else { format!("{} books", folder.books) };
            folders = folders.child(removal(Remove::Folder(folder.id), folder.name.clone(), note, cx));
        }
        let folders = folders.child(act("plus", "Add a folder").on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::PickFolder))))
            .when(!self.library.folders.is_empty(), |part| part.child(act("again", "Look for new books").on_click(cx.listener(|this, _, _, _| this.ask(Errand::Scan)))));
        let phone = part("Your phone");
        let phone = match &self.synced.folder {
            Some(folder) => {
                let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let state = self.synced.problem.clone().unwrap_or_else(|| synced_when(self.synced.at));
                phone.child(said(format!("{state}, through this folder."))).child(removal(Remove::Sync, name, String::new(), cx))
                    .child(act("again", "Sync now").on_click(cx.listener(|this, _, _, _| this.ask(Errand::Sync))))
            }
            None => phone.child(said("Places and notes go to your phone and back through a folder that Syncthing or a similar app keeps the same on both.".into()))
                .child(act("folder", "Sync through a folder").on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::SyncFolder)))),
        };
        let backup = part("Backup").child(said("Places, notes, collections, reading time and settings in one file. Your books are not in it.".into()))
            .child(act("folder", "Back up everything").on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Backup))))
            .child(act("back", "Restore a backup").on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Restore))));
        let mut others = part("Another reading app").child(said("Places, highlights and notes come over. Nothing is changed in the other app.".into()));
        for app in App::ALL {
            others = others.child(act("right", app.name()).child(div().text_size(px(12.0)).text_color(color(colors.muted)).child(app.from())).on_click(cx.listener(move |_, _, _, cx| cx.emit(Wish::Bring(app)))));
        }
        let mut collections = part("Collections");
        if self.library.collections.is_empty() {
            collections = collections.child(said("Right click a book on the shelf to put it into one.".into()));
        }
        for collection in &self.library.collections {
            collections = collections.child(removal(Remove::Collection(collection.id), collection.name.clone(), format!("{} books", collection.books.len()), cx));
        }
        div().flex().flex_wrap().gap_x(px(72.0)).gap_y(px(44.0)).child(folders).child(phone).child(collections).child(backup).child(others)
    }

    fn details_panel(&mut self, colors: Palette, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        let index = self.library.books.iter().position(|book| Some(book.id) == self.detail)?;
        let cover = self.standing(index, 104.0, colors, window.scale_factor());
        let book = self.library.books[index].clone();
        let id = book.id;
        let series = match book.series_index {
            Some(number) if !book.series.is_empty() => format!("{}, {number}", book.series),
            _ => book.series.clone(),
        };
        let state = match (book.finished, book.opened_at > 0) {
            (true, _) => "Finished".to_owned(),
            (_, true) => format!("{:.0}% read", book.progress * 100.0),
            _ => "Not started".to_owned(),
        };
        // Next to the one that is being read.
        let can_stand_beside = self.reader.read(cx).reading().is_some_and(|(open, _)| open != id);
        let big = |id: &'static str, name: &'static str, is_first: bool| {
            div().id(id).press(name, colors).flex_1().h(px(38.0)).rounded(px(8.0)).flex().items_center().justify_center().text_size(px(14.0)).cursor(CursorStyle::PointingHand)
                .map(|button| if is_first { button.bg(color(colors.accent)).text_color(color(colors.on_accent)) } else { button.bg(color(colors.line).opacity(0.5)).hover(|button| button.bg(color(colors.line))) }).child(name)
        };
        let small = |text: String| div().mt(px(5.0)).text_size(px(13.0)).text_color(color(colors.muted)).child(text);
        let mut inside = scroller("details", &self.details_scroll).px(px(12.0)).pt(px(24.0)).pb(px(16.0))
            .child(
                div().px(px(12.0)).pb(px(20.0)).flex().gap(px(16.0)).child(cover).child(
                    div().flex_1().min_w_0()
                        .child(div().font_family(FAMILIES[0].1).text_size(px(18.0)).line_height(relative(1.25)).line_clamp(5).child(shown_title(&book.title)))
                        .child(small(book.author.clone()))
                        .when(!series.is_empty(), |about| about.child(small(series)))
                        .child(small([book.format.clone(), state].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · "))),
                ),
            )
            .children(self.stats.as_ref().filter(|(of, stats)| *of == id && stats.totals.seconds >= 60).map(|(_, stats)| about(stats, book.progress, book.finished, colors)))
            .child(div().px(px(12.0)).pb(px(14.0)).flex().gap(px(8.0))
                .child(big("read", "Read", true).on_click(cx.listener({
                    let book = book.clone();
                    move |this, _, _, cx| {
                        this.close_all(cx);
                        cx.emit(Wish::Open(book.clone()));
                    }
                })))
                .when(can_stand_beside, |both| both.child(big("read beside", "Read beside", false).on_click(cx.listener({
                    let book = book.clone();
                    move |this, _, _, cx| {
                        this.close_all(cx);
                        cx.emit(Wish::Beside(book.clone()));
                    }
                })))))
            .child(line("finished", colors).press(if book.finished { "Mark as not finished" } else { "Mark as finished" }, colors).child(if book.finished { "Mark as not finished" } else { "Mark as finished" })
                .on_click(cx.listener(move |this, _, _, _| this.ask(Errand::Finished(id, !book.finished)))))
            .child(line("reveal", colors).press("Show in its folder", colors).child("Show in its folder").on_click(cx.listener({
                let uri = book.uri.clone();
                move |_, _, _, cx| cx.reveal_path(uri.as_ref())
            })))
            // Books in a folder come and go with their files.
            .when(!book.in_folder, |inside| {
                inside.child(line("forget", colors).press("Take off the shelf", colors).child("Take off the shelf").on_click(cx.listener(move |this, _, _, cx| {
                    this.ask(Errand::Forget(id));
                    this.slide_details(false, cx);
                })))
            })
            .child(div().h(px(18.0))).child(heading("Collections", colors));
        for collection in &self.library.collections {
            let (shelf, member) = (collection.id, collection.books.contains(&id));
            inside = inside.child(
                line(SharedString::from(format!("member {shelf}")), colors).press(collection.name.clone(), colors).role(Role::CheckBox).aria_toggled(member.into())
                    .child(div().flex_1().min_w_0().truncate().child(collection.name.clone()))
                    .when(member, |line| line.child(div().text_color(color(colors.accent)).child("✓")))
                    .on_click(cx.listener(move |this, _, _, _| this.ask(Errand::Member { collection: shelf, book: id, member: !member }))),
            );
        }
        self.field.update(cx, |field, _| field.colors = colors);
        Some(inside.child(crate::page::field(colors, self.field.clone()).mt(px(6.0))))
    }

    fn colors(&self, window: &Window, cx: &Context<Self>) -> Palette {
        palette(&self.reader.read(cx).settings.theme, window.appearance())
    }

    /// How wide the shelf is.
    fn content(&self, window: &Window) -> f32 {
        crate::page::content(window)
    }

    fn welcome(&self, colors: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let button = |id: &'static str, text: &'static str, is_first: bool| {
            div().id(id).press(text, colors).h(px(44.0)).px(px(22.0)).rounded(px(8.0)).border_1().flex().items_center().text_size(px(15.0)).cursor(CursorStyle::PointingHand)
                .border_color(color(if is_first { colors.accent } else { colors.line }))
                .when(is_first, |button| button.bg(color(colors.accent)).text_color(color(colors.on_accent))).child(text)
        };
        div().size_full().flex().flex_col().items_center().justify_center().gap(px(14.0)).p(px(24.0))
            .child(div().font_family(FAMILIES[0].1).text_size(px(34.0)).child("Recto"))
            .child(div().max_w(px(440.0)).text_center().text_size(px(15.0)).line_height(relative(1.5)).text_color(color(colors.muted))
                .child("Choose the folder your books are in, and they will stand here. Nothing is moved, copied or sent anywhere."))
            .child(div().mt(px(8.0)).flex().flex_wrap().justify_center().gap(px(12.0))
                .child(button("first folder", "Choose a folder", true).on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::PickFolder))))
                .child(button("first book", "Open one book", false).on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::PickFile)))))
    }
}

/// Between covers.
const GAP: f32 = 28.0;

/// A row of a panel that does something.
fn line(id: impl Into<gpui::ElementId>, colors: Palette) -> Stateful<gpui::Div> {
    div().id(id).min_h(px(34.0)).px(px(12.0)).flex().items_center().gap(px(8.0)).rounded(px(8.0)).text_size(px(14.0)).text_color(color(colors.muted))
        .cursor(CursorStyle::PointingHand).hover(|row| row.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.45)))
}

fn heading(text: &'static str, colors: Palette) -> gpui::Div {
    div().px(px(12.0)).pb(px(6.0)).text_size(px(12.0)).text_color(color(colors.muted)).child(text)
}

fn synced_when(at: i64) -> String {
    let minutes = (crate::worker::now() - at) / 60_000;
    match minutes {
        _ if at == 0 => "Not synced yet".to_owned(),
        ..1 => "Synced just now".to_owned(),
        1 => "Synced a minute ago".to_owned(),
        2..60 => format!("Synced {minutes} minutes ago"),
        _ if dates::of(at) == dates::today() => "Synced earlier today".to_owned(),
        _ => format!("Synced on {}", dates::of(at).strftime("%-d %B")),
    }
}

/// How long a book was read, and when.
fn about(stats: &BookStats, progress: f32, is_finished: bool, colors: Palette) -> gpui::Div {
    let day = |number: i64| {
        let day = dates::date(number);
        let format = if day.year() == dates::today().year() { "%-d %B" } else { "%-d %B %Y" };
        day.strftime(format).to_string()
    };
    let days = stats.totals.days;
    let when = match (stats.first_day, stats.last_day) {
        (Some(first), Some(last)) if first != last => format!("On {days} days between {} and {}", day(first), day(last)),
        (Some(first), _) => format!("On {}", day(first)),
        _ => String::new(),
    };
    let speed = crate::diary::speed(&stats.totals).map(|speed| format!("{} {} a minute", speed.a_minute, if speed.is_words { "words" } else { "characters" }));
    div().px(px(12.0)).pb(px(18.0)).text_size(px(13.0)).line_height(relative(1.6)).text_color(color(colors.muted))
        .child(div().text_size(px(15.0)).text_color(color(colors.ink)).child(format!("Read for {}", dates::duration(stats.totals.seconds))))
        .child(when).children(speed)
        .children(time_left(stats.totals.seconds, progress).filter(|_| !is_finished).map(|left| format!("About {} to go at your pace", dates::duration(left))))
}

/// Time still to read, from the time spent so far and how far along it got,
/// once there is enough of both to go on.
fn time_left(spent: i64, progress: f32) -> Option<i64> {
    let is_known = spent >= 10 * 60 && (0.03..1.0).contains(&progress);
    is_known.then(|| (spent as f64 * f64::from((1.0 - progress) / progress)) as i64)
}

/// The cloth of a book without a cover.
pub fn cloth(title: &str) -> u32 {
    CLOTH[title.bytes().fold(7usize, |sum, byte| sum.wrapping_mul(31).wrapping_add(byte.into())) % CLOTH.len()]
}

/// A title as some files give it, less what only a catalog needs.
pub fn shown_title(title: &str) -> String {
    let rest = title.strip_prefix("The Project Gutenberg eBook of ").or_else(|| title.strip_prefix("The Project Gutenberg EBook of "));
    rest.filter(|rest| !rest.trim().is_empty()).unwrap_or(title).to_owned()
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Only where they are now.
        self.spots.borrow_mut().clear();
        self.frames += 1;
        if self.is_known && std::mem::take(&mut self.first_frame) {
            window.on_next_frame(|_, _| crate::report("desk"));
        }
        let colors = self.colors(window, cx);
        let content = self.content(window);
        let columns = (((content + GAP) / (146.0 + GAP)) as usize).max(2);
        let cell = ((content - GAP * (columns - 1) as f32) / columns as f32).floor();
        if (columns, cell) != (self.columns, self.cell) {
            (self.columns, self.cell) = (columns, cell);
            self.arrange(cx);
        }
        let now = Instant::now();
        if !self.details.glide.is_done(now) {
            window.request_animation_frame();
        }
        let is_slid = |panel: &Panel| panel.is_open() || !panel.glide.is_done(now);
        let right = self.details.glide.at(now);
        let details = if is_slid(&self.details) { self.details_panel(colors, window, cx) } else { None };
        let is_empty = self.is_known && self.library.books.is_empty() && self.library.folders.is_empty();
        let (frame, top) = (frame(window), top(window));
        // The top of the desk has no edge of its own.
        let has_book = matches!(self.rows.first(), Some(Row::Current(_)));
        let shelf = list(self.list.clone(), cx.processor(|this, index, window, cx| this.row(index, window, cx))).size_full();
        div().size_full().relative().p(px(frame)).pl(px(crate::bar::left(window))).pt(px(top)).track_focus(&self.focus)
            .id("home").role(Role::Group).aria_label("Your books")
            .on_key_down(cx.listener(Self::key))
            .child(
                div().id("desk").size_full().relative().overflow_hidden().bg(color(colors.paper))
                    .when(frame > 0.0, |sheet| sheet.rounded(px(10.0)).when(!has_book, |sheet| sheet.shadow_sm()))
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        if this.details.is_open() {
                            this.close_all(cx);
                            // What is under the pointer is not meant.
                            cx.stop_propagation();
                        }
                    }))
                    .map(|sheet| if is_empty { sheet.child(self.welcome(colors, cx)) } else if self.is_known { sheet.child(shelf).child(rolls("shelf", &self.list)) } else { sheet })
                    .children(self.status.clone().map(|status| {
                        div().absolute().bottom(px(12.0)).right(px(20.0)).text_size(px(12.0)).text_color(color(colors.muted)).child(status)
                    })),
            )
            .children(details.map(|inside| panel(inside, right, top, colors)))
    }
}
