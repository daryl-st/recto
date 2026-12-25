//! Everything marked in any book, and searching through all of them. Passages
//! are marked here as they are on the page, with what was written about them in
//! the margin.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use gpui::{
    Role, 
    ClipboardItem, Context, CursorStyle, Entity, EventEmitter, FocusHandle, KeyDownEvent, ListAlignment, ListState, MouseButton, Render,
    HighlightStyle, SharedString, Stateful, StyledText, Window, div, list, prelude::*, px, relative,
};
use recto_core::{Annotation, Hit, MarkedBook, ShelfBook};

use crate::field::{Field, Typed};
use crate::home::{Home, shown_title};
use crate::icons::sign;
use crate::bar::{frame, left, top};
use crate::page;
use crate::keys::{Command, Group};
use crate::librarian::Errand;
use crate::reader::{Reader, marker, snippet};
use crate::scholar::Question;
use crate::settings::FAMILIES;
use crate::shelf::plain;
use crate::press::Button;
use crate::theme::{Palette, color, palette};
use crate::worker::Place;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Subject {
    Notes,
    Search,
}

pub enum Turn {
    /// Opens a book at a place, looking for these words.
    Open { book: i64, place: Place, text: String },
    Export(String),
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    All,
    Highlights,
    Notes,
    Bookmarks,
}

impl Kind {
    const ALL: [(Kind, &'static str); 4] =
        [(Kind::All, "All"), (Kind::Highlights, "Highlights"), (Kind::Notes, "Notes"), (Kind::Bookmarks, "Bookmarks")];

    fn has(self, mark: &Annotation) -> bool {
        match self {
            Kind::All => true,
            Kind::Highlights => !mark.is_bookmark(),
            Kind::Notes => !mark.note.is_empty(),
            Kind::Bookmarks => mark.is_bookmark(),
        }
    }
}

enum Row {
    /// Which one, its title, author and how many.
    Book(i64, String, String, usize),
    /// Which book and which of its marks.
    Mark(usize, usize),
    Hit(i64, Hit),
    /// More in this book than is shown.
    More(i64, usize, Place),
}

pub struct Study {
    pub focus: FocusHandle,
    reader: Entity<Reader>,
    errands: Sender<Errand>,
    questions: Sender<Question>,
    pub subject: Subject,
    marked: Vec<MarkedBook>,
    /// Is there to be opened; others only have their notes left.
    present: HashSet<i64>,
    books: Vec<ShelfBook>,
    kind: Kind,
    /// Only of this highlighter.
    tone: Option<u32>,
    /// Other passages than the one of today were asked for.
    others: usize,
    home: Entity<Home>,
    filter: Entity<Field>,
    typing: Entity<Field>,
    /// What the hits are for, and whether that is all.
    text: String,
    number: u64,
    is_done: bool,
    rows: Vec<Row>,
    list: ListState,
    /// The mark that a second touch removes.
    sure: Option<i64>,
    copied: Option<i64>,
}

impl EventEmitter<Turn> for Study {}

impl Study {
    pub fn new(reader: Entity<Reader>, home: Entity<Home>, errands: Sender<Errand>, questions: Sender<Question>, cx: &mut Context<Self>) -> Self {
        let colors = palette("Auto", gpui::WindowAppearance::Light);
        // Covers come to the desk.
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        let filter = cx.new(|cx| Field::new("Words in your notes", colors, cx));
        let typing = cx.new(|cx| Field::new("Words in any of your books", colors, cx));
        cx.subscribe(&filter, |this, _, _: &Typed, cx| this.arrange(cx)).detach();
        cx.subscribe(&typing, |this, _, typed: &Typed, cx| this.search(matches!(typed, Typed::Done), cx)).detach();
        Self {
            focus: cx.focus_handle(),
            reader,
            errands,
            questions,
            subject: Subject::Notes,
            marked: Vec::new(),
            present: HashSet::new(),
            books: Vec::new(),
            kind: Kind::All,
            tone: None,
            others: 0,
            home,
            filter,
            typing,
            text: String::new(),
            number: 0,
            is_done: true,
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(500.0)),
            sure: None,
            copied: None,
        }
    }

    /// Comes to this page, with words to look for if there are any.
    pub fn come(&mut self, subject: Subject, text: Option<&str>, books: Vec<ShelfBook>, window: &mut Window, cx: &mut Context<Self>) {
        self.present = books.iter().map(|book| book.id).collect();
        self.books = books;
        (self.sure, self.copied) = (None, None);
        if let Some(text) = text {
            self.typing.update(cx, |field, cx| field.fill(text, cx));
        }
        self.turn_to(subject, window, cx);
        _ = self.errands.send(Errand::Marks);
    }

    fn turn_to(&mut self, subject: Subject, window: &mut Window, cx: &mut Context<Self>) {
        self.subject = subject;
        self.focus(window, cx);
        match subject {
            Subject::Notes => self.arrange(cx),
            Subject::Search => {
                // The rows were those of the notes.
                self.text.clear();
                self.search(true, cx);
            }
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = match self.subject {
            Subject::Notes => self.focus.clone(),
            Subject::Search => self.typing.read(cx).focus.clone(),
        };
        window.focus(&focus, cx);
    }

    pub fn know_marks(&mut self, marked: Vec<MarkedBook>, cx: &mut Context<Self>) {
        self.marked = marked;
        if self.subject == Subject::Notes {
            self.arrange(cx);
        }
    }

    fn lay(&mut self, rows: Vec<Row>, cx: &mut Context<Self>) {
        let top = self.list.logical_scroll_top();
        self.rows = rows;
        self.list.reset(self.rows.len());
        if top.item_ix < self.rows.len() {
            self.list.scroll_to(top);
        }
        cx.notify();
    }

    fn arrange(&mut self, cx: &mut Context<Self>) {
        if self.subject != Subject::Notes {
            return;
        }
        let typed = plain(self.filter.read(cx).text.trim());
        let fits = |book: &MarkedBook, mark: &Annotation| {
            typed.is_empty() || [&mark.quote, &mark.note, &mark.section, &book.title].iter().any(|text| plain(text).contains(&typed))
        };
        let mut rows = Vec::new();
        for (index, book) in self.marked.iter().enumerate() {
            let marks: Vec<usize> = book.annotations.iter().enumerate().filter(|(_, m)| self.kind.has(m) && self.tone.is_none_or(|tone| !m.is_bookmark() && marker(m) == tone) && fits(book, m)).map(|(i, _)| i).collect();
            if !marks.is_empty() {
                rows.push(Row::Book(book.id, book.title.clone(), book.author.clone(), marks.len()));
                rows.extend(marks.into_iter().map(|mark| Row::Mark(index, mark)));
            }
        }
        self.lay(rows, cx);
    }

    /// Asks for the words that were typed. Every letter would open many books
    /// for nothing, so that waits for a third one or Enter.
    fn search(&mut self, now: bool, cx: &mut Context<Self>) {
        let text = self.typing.read(cx).text.trim().to_owned();
        if text == self.text && !text.is_empty() {
            return;
        }
        self.number += 1;
        self.text = text;
        let asks = !self.text.is_empty() && (now || self.text.chars().count() > 2);
        self.is_done = !asks;
        self.list.scroll_to(gpui::ListOffset::default());
        self.lay(Vec::new(), cx);
        if asks {
            _ = self.questions.send(Question::Everywhere { number: self.number, text: self.text.clone() });
        } else if !self.text.is_empty() {
            // Enter looks for exactly this.
            self.text.clear();
        }
    }

    pub fn found(&mut self, number: u64, book: i64, hits: Vec<Hit>, count: usize, cx: &mut Context<Self>) {
        if number != self.number || self.subject != Subject::Search {
            return;
        }
        let Some(known) = self.books.iter().find(|known| known.id == book) else { return };
        let before = self.rows.len();
        self.rows.push(Row::Book(known.id, known.title.clone(), known.author.clone(), count));
        let more = (count > hits.len()).then(|| hits.last().map(|hit| Row::More(book, count - hits.len(), (hit.chapter as usize, hit.start)))).flatten();
        self.rows.extend(hits.into_iter().map(|hit| Row::Hit(book, hit)));
        self.rows.extend(more);
        self.list.splice(before..before, self.rows.len() - before);
        cx.notify();
    }

    /// Letters go into a field now.
    pub fn is_typing(&self, window: &Window, cx: &gpui::App) -> bool {
        [&self.filter, &self.typing].iter().any(|field| field.read(cx).focus.is_focused(window))
    }

    pub fn looked_everywhere(&mut self, number: u64, cx: &mut Context<Self>) {
        if number == self.number {
            self.is_done = true;
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let is_typing = self.is_typing(window, cx);
        let command = self.reader.read(cx).settings.keys.command(Group::Pages, &event.keystroke);
        match event.keystroke.key.as_str() {
            "escape" if self.filter.read(cx).focus.is_focused(window) => {
                self.filter.update(cx, Field::clear);
                self.arrange(cx);
                window.focus(&self.focus, cx);
            }
            "escape" => cx.emit(Turn::Leave),
            _ if is_typing => return,
            _ if command == Some(Command::Filter) && self.subject == Subject::Notes => window.focus(&self.filter.read(cx).focus.clone(), cx),
            _ if command == Some(Command::Leave) => cx.emit(Turn::Leave),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    // Drawing.

    fn head(&mut self, colors: Palette, content: f32, has_room: bool, scale: f32, cx: &mut Context<Self>) -> gpui::Div {
        let is_notes = self.subject == Subject::Notes;
        let field = if is_notes { &self.filter } else { &self.typing }.clone();
        field.update(cx, |field, _| field.colors = colors);
        let count = |n: usize, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
        let said = if is_notes {
            let marks = || self.marked.iter().flat_map(|book| &book.annotations);
            let (passages, notes) = (marks().filter(|mark| !mark.is_bookmark()).count(), marks().filter(|mark| !mark.note.is_empty()).count());
            match passages + notes {
                0 => String::new(),
                _ => format!("{} and {} in {}", count(passages, "passage"), count(notes, "note"), count(self.marked.len(), "book")),
            }
        } else {
            let books = self.rows.iter().filter(|row| matches!(row, Row::Book(..))).count();
            let places: usize = self.rows.iter().map(|row| if let Row::Book(.., count) = row { *count } else { 0 }).sum();
            match (self.text.is_empty(), self.is_done, books) {
                (true, ..) => "Every word of every book. Enter looks for short words too.".to_owned(),
                (_, true, 0) => "Not in any of your books.".into(),
                (_, false, 0) => "Looking…".into(),
                (_, is_done, _) => format!("{} in {}{}", count(places, "place"), count(books, "book"), if is_done { "" } else { " so far" }),
            }
        };
        let has_any = is_notes && self.rows.iter().any(|row| matches!(row, Row::Mark(..)));
        let top = div().flex().items_start()
            .child(div().flex_1().min_w_0().child(page::title(if is_notes { "Notes" } else { "Search" }, content)).child(div().mt(px(4.0)).h(px(20.0)).text_size(px(14.0)).text_color(color(colors.muted)).child(said)))
            .when(has_any, |top| top.child(page::choice("export", "Export", Some("folder"), false, colors).on_click(cx.listener(|this, _, _, cx| cx.emit(Turn::Export(this.markdown()))))));
        let typed = field.read(cx).text.is_empty();
        let line = div().h(px(if is_notes { 40.0 } else { 52.0 })).px(px(14.0)).flex().items_center().gap(px(10.0)).rounded(px(10.0)).bg(color(colors.paper)).text_size(px(if is_notes { 15.0 } else { 19.0 }))
            .child(sign("search", if is_notes { 17.0 } else { 20.0 }, color(colors.muted), color(colors.muted), "")).child(div().flex_1().min_w_0().child(field));
        if !is_notes {
            return div().child(top).child(line.mt(px(22.0)).max_w(px(820.0)));
        }
        let mut kinds = div().flex().flex_wrap().items_center().gap(px(2.0));
        for (kind, name) in Kind::ALL {
            if kind == self.kind || self.marked.iter().any(|book| book.annotations.iter().any(|mark| kind.has(mark))) {
                kinds = kinds.child(page::choice(format!("kind {name}"), name, None, kind == self.kind, colors).on_click(cx.listener(move |this, _, _, cx| {
                    this.kind = kind;
                    this.arrange(cx);
                })));
            }
        }
        // The highlighters that were used; one of them can be chosen.
        let mut tones: Vec<u32> = self.marked.iter().flat_map(|book| &book.annotations).filter(|mark| !mark.is_bookmark()).map(marker).collect();
        tones.sort_unstable();
        tones.dedup();
        if tones.len() > 1 {
            kinds = kinds.child(div().w(px(8.0)));
            for tone in tones {
                let is_chosen = self.tone == Some(tone);
                kinds = kinds.child(
                    div().id(("tone", tone as usize)).press("Only this highlighter", colors).aria_selected(is_chosen).size(px(28.0)).flex().items_center().justify_center().rounded_full().border_2().cursor(CursorStyle::PointingHand)
                        .border_color(if is_chosen { color(colors.ink) } else { gpui::transparent_black() })
                        .child(div().size(px(16.0)).rounded_full().bg(color(tone)).when(self.tone.is_some() && !is_chosen, |dot| dot.opacity(0.35)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.tone = if this.tone == Some(tone) { None } else { Some(tone) };
                            this.arrange(cx);
                        })),
                );
            }
        }
        let passage = if has_room && typed && self.kind == Kind::All && self.tone.is_none() { self.passage(colors, scale, cx) } else { None };
        div().child(top).children(passage.map(|passage| passage.mt(px(30.0)).mb(px(12.0))))
            .child(div().mt(px(22.0)).flex().flex_wrap().items_center().gap(px(14.0)).child(line.flex_1().min_w(px(220.0)).max_w(px(420.0))).child(kinds))
    }

    /// Something once marked, to come back to. Another one every day.
    fn passage(&mut self, colors: Palette, scale: f32, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        let found: Vec<(&MarkedBook, &Annotation)> = self.marked.iter().flat_map(|book| book.annotations.iter().map(move |mark| (book, mark)))
            .filter(|(_, mark)| !mark.is_bookmark() && (30..=320).contains(&mark.quote.chars().count())).collect();
        if found.len() < 2 {
            return None;
        }
        // Far apart, so that days in a row do not go through one book.
        let day = crate::dates::number(crate::dates::today()) as usize;
        let (book, mark) = found[(day * 7919 + self.others) % found.len()];
        let (id, place, title) = (book.id, (mark.chapter as usize, mark.start), shown_title(&book.title));
        let quote = mark.quote.replace(['\n', '\u{fffc}'], " ").trim().to_owned();
        let tone = color(marker(mark));
        let is_present = self.present.contains(&id);
        let cover = self.home.update(cx, |home, _| home.cover_of(id, &title, 78.0, colors, scale));
        Some(
            div().id("passage").press(format!("{quote}, from {title}"), colors).flex().gap(px(26.0)).max_w(px(860.0)).when(is_present, |row| row.cursor(CursorStyle::PointingHand)).child(cover)
                .child(
                    div().flex_1().min_w_0().child(div().font_family(FAMILIES[0].1).text_size(px(23.0)).line_height(relative(1.4)).line_clamp(3).child(marked(quote, tone)))
                        .child(
                            div().mt(px(8.0)).flex().items_center().text_size(px(13.0)).text_color(color(colors.muted)).child(div().min_w_0().truncate().child(title))
                                .child(page::icon("another", "again", "Another one", false, colors).ml(px(6.0)).on_click(cx.listener(|this, _, _, cx| {
                                    this.others += 1;
                                    cx.stop_propagation();
                                    cx.notify();
                                }))),
                        ),
                )
                .when(is_present, |row| row.on_click(cx.listener(move |_, _, _, cx| cx.emit(Turn::Open { book: id, place, text: String::new() })))),
        )
    }

    /// What is shown now, as Markdown.
    fn markdown(&self) -> String {
        let mut books: Vec<MarkedBook> = Vec::new();
        for row in &self.rows {
            let Row::Mark(book, mark) = row else { continue };
            let book = &self.marked[*book];
            if books.last().is_none_or(|last| last.id != book.id) {
                books.push(MarkedBook { annotations: Vec::new(), ..book.clone() });
            }
            if let Some(last) = books.last_mut() {
                last.annotations.push(book.annotations[*mark].clone());
            }
        }
        recto_core::markdown(&books)
    }

    fn row(&mut self, index: usize, colors: Palette, content: f32, scale: f32, cx: &mut Context<Self>) -> gpui::AnyElement {
        // The cover stands beside its passages, where there is room.
        let gutter = if content >= 720.0 { 136.0 } else { 0.0 };
        let follows = index > 0 && matches!(self.rows.get(index - 1), Some(Row::Book(..)));
        let book = if let Some(Row::Book(id, title, author, count)) = self.rows.get(index) { Some((*id, shown_title(title), author.clone(), *count)) } else { None };
        if let Some((id, title, author, count)) = book {
            let cover = (gutter > 0.0).then(|| self.home.update(cx, |home, _| home.cover_of(id, &title, 100.0, colors, scale)));
            let first = index == 0;
            let inside = div().relative().pl(px(gutter)).pt(px(if first { 34.0 } else { 58.0 })).pb(px(8.0))
                .children(cover.map(|cover| div().absolute().left_0().top(px(if first { 36.0 } else { 60.0 })).child(cover)))
                .child(div().flex().items_baseline().gap(px(12.0)).child(div().min_w_0().truncate().font_family(FAMILIES[0].1).text_size(px(24.0)).child(title)).child(div().flex_none().text_size(px(13.0)).text_color(color(colors.muted)).child(count.to_string())))
                .child(div().text_size(px(13.0)).text_color(color(colors.muted)).truncate().child(author));
            return page::centered(content, inside).into_any_element();
        }
        let wide = content - gutter;
        let inside = match self.rows.get(index) {
            Some(Row::Mark(book, mark)) => {
                let book = &self.marked[*book];
                self.mark(book, &book.annotations[*mark], colors, wide, cx).into_any_element()
            }
            Some(Row::Hit(book, hit)) => {
                let (book, place) = (*book, (hit.chapter as usize, hit.start));
                line(index, colors).max_w(px(700.0)).press(format!("{}{}{}", hit.before, hit.found, hit.after), colors).child(snippet(hit, colors)).on_click(cx.listener(move |this, _, _, cx| {
                    cx.emit(Turn::Open { book, place, text: this.text.clone() });
                })).into_any_element()
            }
            Some(Row::More(book, count, place)) => {
                let (book, place) = (*book, *place);
                line(index, colors).max_w(px(700.0)).press(format!("{count} more in this book"), colors).text_size(px(13.0)).text_color(color(colors.accent)).child(format!("{count} more in this book"))
                    .on_click(cx.listener(move |this, _, _, cx| cx.emit(Turn::Open { book, place, text: this.text.clone() }))).into_any_element()
            }
            _ => div().into_any_element(),
        };
        // A lone passage leaves its cover the room it needs.
        page::centered(content, div().pl(px(gutter)).when(follows && gutter > 0.0, |row| row.min_h(px(92.0))).child(inside)).into_any_element()
    }

    fn mark(&self, book: &MarkedBook, mark: &Annotation, colors: Palette, wide: f32, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let id = mark.id;
        let is_bookmark = mark.is_bookmark();
        let quote = mark.quote.replace('\u{fffc}', "").trim().to_owned();
        let tone = color(if is_bookmark { colors.accent } else { marker(mark) });
        let word = |name: &'static str, text: &'static str| {
            div().id((name, id as u64)).press(text, colors).px(px(8.0)).h(px(26.0)).flex().items_center().rounded(px(6.0)).text_size(px(12.0)).text_color(color(colors.muted))
                .cursor(CursorStyle::PointingHand).hover(|word| word.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.7))).child(text)
        };
        let when = crate::dates::of(mark.created_at);
        let when = when.strftime(if when.year() == crate::dates::today().year() { "%-d %B" } else { "%-d %B %Y" }).to_string();
        let place = [mark.section.clone(), when].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
        let copied = if mark.note.is_empty() { quote.clone() } else { format!("{quote}\n\n{}", mark.note) };
        let copied = format!("{copied}\n\n{}{}", book.title, if book.author.is_empty() { String::new() } else { format!(", {}", book.author) });
        let name = [if is_bookmark { "Bookmark" } else { "" }, quote.as_str(), mark.note.as_str(), place.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(". ");
        let is_present = self.present.contains(&book.id);
        let open = (book.id, (mark.chapter as usize, mark.start));
        let is_sure = self.sure == Some(id);
        // What was written about it stands in the margin, if there is one.
        let has_margin = wide >= 720.0;
        let note = (!mark.note.is_empty()).then(|| div().text_size(px(14.0)).line_height(relative(1.55)).child(mark.note.clone()));
        let (aside, below) = if has_margin { (note, None) } else { (None, note) };
        let shows: SharedString = format!("mark {id}").into();
        line(id as usize, colors).group(shows.clone()).max_w(px(1000.0))
            .when(!is_present, |row| row.cursor(CursorStyle::Arrow))
            .child(
                div().flex().gap(px(40.0))
                    .child(
                        div().flex_1().min_w_0().max_w(px(640.0))
                            .child(match is_bookmark {
                                true => div().flex().items_center().gap(px(10.0)).child(sign("note", 16.0, tone, tone, ""))
                                    .child(div().min_w_0().truncate().font_family(FAMILIES[0].1).text_size(px(15.0)).text_color(color(colors.muted)).child(format!("{}…", quote.replace('\n', " ")))),
                                false => div().font_family(FAMILIES[0].1).text_size(px(18.0)).line_height(relative(1.6)).child(marked(quote, tone)),
                            })
                            .children(below.map(|note| note.mt(px(8.0)).pl(px(12.0)).border_l_2().border_color(tone)))
                            .child(
                                div().mt(px(4.0)).h(px(26.0)).flex().items_center()
                                    .child(div().flex_1().min_w_0().truncate().text_size(px(12.0)).text_color(color(colors.muted)).child(place))
                                    // Quiet until one comes near.
                                    .child(div().flex().when(!is_sure, |acts| acts.opacity(0.0).group_hover(shows, |acts| acts.opacity(1.0)))
                                        .child(word("copy", if self.copied == Some(id) { "Copied" } else { "Copy" }).on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                                            this.copied = Some(id);
                                            cx.notify();
                                        })))
                                        .child(word("remove", if is_sure { "Remove?" } else { "Remove" }).when(is_sure, |word| word.text_color(color(colors.accent)))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                if this.sure == Some(id) {
                                                    this.sure = None;
                                                    _ = this.errands.send(Errand::Unmark(id));
                                                } else {
                                                    this.sure = Some(id);
                                                }
                                                cx.notify();
                                            })))),
                            ),
                    )
                    .when(has_margin, |row| row.child(div().w(px((wide * 0.3).min(280.0))).flex_none().pt(px(4.0)).children(aside.map(|note| note.pl(px(16.0)).border_l_2().border_color(tone))))),
            )
            .when(is_present, |row| {
                row.press(name, colors).on_click(cx.listener(move |_, _, _, cx| cx.emit(Turn::Open { book: open.0, place: open.1, text: String::new() })))
            })
    }
}

/// Text with the highlighter over it, as on the page.
fn marked(text: String, tone: gpui::Hsla) -> StyledText {
    let all = 0..text.len();
    StyledText::new(text).with_highlights([(all, HighlightStyle { background_color: Some(tone.opacity(0.3)), ..Default::default() })])
}

fn line(id: usize, colors: Palette) -> Stateful<gpui::Div> {
    div().id(("line", id)).mx(px(-14.0)).px(px(14.0)).py(px(9.0)).rounded(px(8.0)).cursor(CursorStyle::PointingHand)
        .hover(|row| row.bg(color(colors.line).opacity(0.35)))
}

/// Writes a file, whatever was there before; the file chooser asked about it.
pub fn write(path: PathBuf, text: &str) -> Result<(), String> {
    let path = if path.extension().is_none() { path.with_extension("md") } else { path };
    std::fs::write(&path, text).map_err(|error| format!("The notes could not be written: {error}"))
}

impl Render for Study {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(&self.reader.read(cx).settings.theme, window.appearance());
        let frame = frame(window);
        let (content, scale) = (page::content(window), window.scale_factor());
        let has_room = f32::from(window.viewport_size().height) >= 720.0 && content >= 560.0;
        let nothing = (self.subject == Subject::Notes && self.rows.is_empty()).then_some(match self.marked.is_empty() {
            true => "What you highlight, note and bookmark in your books comes together here.",
            false => "Nothing like that among your notes.",
        });
        let rows = cx.processor(move |this: &mut Self, index: usize, _, cx| this.row(index, colors, content, scale, cx));
        div().size_full().p(px(frame)).pl(px(left(window))).pt(px(top(window))).track_focus(&self.focus).id("study-page").role(Role::Group).aria_label("Notes and search").on_key_down(cx.listener(Self::key)).child(
            div().id("study").size_full().overflow_hidden().flex().flex_col()
                .on_mouse_down(MouseButton::Navigate(gpui::NavigationDirection::Back), cx.listener(|_, _, _, cx| cx.emit(Turn::Leave)))
                .child(page::centered(content, self.head(colors, content, has_room, scale, cx)).flex_none().pt(px(48.0)).pb(px(22.0)))
                .child(
                    page::sheet(colors, window).flex_1().min_h_0().overflow_hidden().flex().flex_col()
                        .children(nothing.map(|text| {
                            page::centered(content, div().max_w(px(620.0)).text_size(px(15.0)).line_height(relative(1.5)).text_color(color(colors.muted)).child(text)).pt(px(34.0))
                        }))
                        .child(list(self.list.clone(), rows).flex_1().min_h_0()),
                ),
        )
    }
}
