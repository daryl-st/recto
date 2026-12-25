//! Everything marked in any book, and searching through all of them. Both are
//! one column of text on the same sheet as everything else.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use gpui::{
    Role, 
    ClipboardItem, Context, CursorStyle, Entity, EventEmitter, FocusHandle, KeyDownEvent, ListAlignment, ListState, MouseButton, Render,
    SharedString, Stateful, Window, div, list, prelude::*, px, relative,
};
use recto_core::{Annotation, Hit, MarkedBook, ShelfBook};

use crate::field::{Field, Typed};
use crate::bar::{frame, left, top};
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
    /// Title, author and how many.
    Book(String, String, usize),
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
    pub fn new(reader: Entity<Reader>, errands: Sender<Errand>, questions: Sender<Question>, cx: &mut Context<Self>) -> Self {
        let colors = palette("Auto", gpui::WindowAppearance::Light);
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
            let marks: Vec<usize> = book.annotations.iter().enumerate().filter(|(_, m)| self.kind.has(m) && fits(book, m)).map(|(i, _)| i).collect();
            if !marks.is_empty() {
                rows.push(Row::Book(book.title.clone(), book.author.clone(), marks.len()));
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
        self.rows.push(Row::Book(known.title.clone(), known.author.clone(), count));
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

    fn head(&self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let word = |id: SharedString, name: &'static str, is_chosen: bool| {
            div().id(id).press(name, colors).aria_selected(is_chosen).px(px(6.0)).mx(px(-6.0)).h(px(36.0)).flex().items_center().text_size(px(14.0)).cursor(CursorStyle::PointingHand)
                .text_color(color(if is_chosen { colors.ink } else { colors.muted })).hover(|word| word.text_color(color(colors.ink)))
                .child(div().pb(px(3.0)).border_b_1().border_color(if is_chosen { color(colors.accent) } else { gpui::transparent_black() }).child(name))
        };
        let mut subjects = div().flex().items_end().gap(px(26.0)).pb(px(18.0));
        for (subject, name) in [(Subject::Notes, "Notes"), (Subject::Search, "Search")] {
            let is_chosen = subject == self.subject;
            subjects = subjects.child(
                div().id(name).press(name, colors).aria_selected(is_chosen).px(px(6.0)).mx(px(-6.0)).font_family(FAMILIES[0].1).text_size(px(28.0)).line_height(relative(1.2)).cursor(CursorStyle::PointingHand)
                    .text_color(color(if is_chosen { colors.ink } else { colors.muted })).hover(|name| name.text_color(color(colors.ink)))
                    .child(name).on_click(cx.listener(move |this, _, window, cx| this.turn_to(subject, window, cx))),
            );
        }
        let subjects = subjects.child(div().flex_1())
            .child(word("shelf".into(), "All books", false).on_click(cx.listener(|_, _, _, cx| cx.emit(Turn::Leave))));
        let field = match self.subject {
            Subject::Notes => &self.filter,
            Subject::Search => &self.typing,
        };
        field.update(cx, |field, _| field.colors = colors);
        let line = div().pb(px(6.0)).border_b_1().border_color(color(colors.line)).text_size(px(17.0)).child(field.clone());
        let below = match self.subject {
            Subject::Notes => {
                let mut kinds = div().flex_1().flex().flex_wrap().gap_x(px(22.0));
                for (kind, name) in Kind::ALL {
                    if kind == self.kind || self.marked.iter().any(|book| book.annotations.iter().any(|mark| kind.has(mark))) {
                        kinds = kinds.child(word(format!("kind {name}").into(), name, kind == self.kind).on_click(cx.listener(move |this, _, _, cx| {
                            this.kind = kind;
                            this.arrange(cx);
                        })));
                    }
                }
                let has_any = self.rows.iter().any(|row| matches!(row, Row::Mark(..)));
                div().flex().gap(px(28.0)).child(kinds).when(has_any, |row| {
                    row.child(word("export".into(), "Export", false).on_click(cx.listener(|this, _, _, cx| cx.emit(Turn::Export(this.markdown())))))
                })
            }
            Subject::Search => {
                let books = self.rows.iter().filter(|row| matches!(row, Row::Book(..))).count();
                let places: usize = self.rows.iter().map(|row| if let Row::Book(.., count) = row { *count } else { 0 }).sum();
                let count = |n: usize, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
                let said = match (self.text.is_empty(), self.is_done, books) {
                    (true, ..) => "Enter looks for short words too.".to_owned(),
                    (_, true, 0) => "Not in any of your books.".into(),
                    (_, false, 0) => "Looking…".into(),
                    (_, is_done, _) => format!("{} in {}{}", count(places, "place"), count(books, "book"), if is_done { "" } else { " so far" }),
                };
                div().h(px(36.0)).flex().items_center().text_size(px(13.0)).text_color(color(colors.muted)).child(said)
            }
        };
        div().child(subjects).child(line).child(below.mt(px(8.0)))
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

    fn row(&self, index: usize, colors: Palette, content: f32, cx: &mut Context<Self>) -> gpui::AnyElement {
        let inside = match self.rows.get(index) {
            Some(Row::Book(title, author, count)) => div().pt(px(if index == 0 { 14.0 } else { 38.0 })).pb(px(10.0)).flex().items_baseline().gap(px(12.0))
                .child(div().min_w_0().truncate().font_family(FAMILIES[0].1).text_size(px(20.0)).child(title.clone()))
                .child(div().flex_1().min_w(px(40.0)).truncate().text_size(px(13.0)).text_color(color(colors.muted)).child(author.clone()))
                .child(div().flex_none().text_size(px(13.0)).text_color(color(colors.muted)).child(count.to_string()))
                .into_any_element(),
            Some(Row::Mark(book, mark)) => {
                let book = &self.marked[*book];
                self.mark(book, &book.annotations[*mark], colors, cx).into_any_element()
            }
            Some(Row::Hit(book, hit)) => {
                let (book, place) = (*book, (hit.chapter as usize, hit.start));
                line(index, colors).press(format!("{}{}{}", hit.before, hit.found, hit.after), colors).child(snippet(hit, colors)).on_click(cx.listener(move |this, _, _, cx| {
                    cx.emit(Turn::Open { book, place, text: this.text.clone() });
                })).into_any_element()
            }
            Some(Row::More(book, count, place)) => {
                let (book, place) = (*book, *place);
                line(index, colors).press(format!("{count} more in this book"), colors).text_size(px(13.0)).text_color(color(colors.accent)).child(format!("{count} more in this book"))
                    .on_click(cx.listener(move |this, _, _, cx| cx.emit(Turn::Open { book, place, text: this.text.clone() }))).into_any_element()
            }
            None => div().into_any_element(),
        };
        div().w_full().flex().justify_center().child(div().w(px(content)).child(inside)).into_any_element()
    }

    fn mark(&self, book: &MarkedBook, mark: &Annotation, colors: Palette, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let id = mark.id;
        let is_bookmark = mark.is_bookmark();
        let quote = mark.quote.replace('\u{fffc}', "");
        let quote = quote.trim().to_owned();
        let tone = color(if is_bookmark { colors.accent } else { marker(mark) });
        let word = |name: &'static str, text: &'static str| {
            div().id((name, id as u64)).press(text, colors).px(px(8.0)).h(px(28.0)).flex().items_center().rounded(px(6.0)).text_size(px(12.0)).text_color(color(colors.muted))
                .cursor(CursorStyle::PointingHand).hover(|word| word.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.7))).child(text)
        };
        let place = [mark.section.clone(), format!("{:.0}%", mark.progress * 100.0)].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
        let copied = if mark.note.is_empty() { quote.clone() } else { format!("{quote}\n\n{}", mark.note) };
        let copied = format!("{copied}\n\n{}{}", book.title, if book.author.is_empty() { String::new() } else { format!(", {}", book.author) });
        let name = [if is_bookmark { "Bookmark" } else { "" }, quote.as_str(), mark.note.as_str(), place.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(". ");
        let is_present = self.present.contains(&book.id);
        let open = (book.id, (mark.chapter as usize, mark.start));
        let is_sure = self.sure == Some(id);
        line(id as usize, colors)
            .when(!is_present, |row| row.cursor(CursorStyle::Arrow))
            .child(
                div().pl(px(16.0)).border_l_2().border_color(tone)
                    .child(
                        div().font_family(FAMILIES[0].1).text_size(px(if is_bookmark { 14.0 } else { 16.0 })).line_height(relative(1.55))
                            .when(is_bookmark, |quote| quote.line_clamp(1).text_color(color(colors.muted)))
                            .child(if is_bookmark { format!("{}…", quote.replace('\n', " ")) } else { quote }),
                    )
                    .when(!mark.note.is_empty(), |row| row.child(div().mt(px(8.0)).text_size(px(15.0)).line_height(relative(1.5)).child(mark.note.clone())))
                    .child(
                        div().mt(px(4.0)).ml(px(-8.0)).h(px(28.0)).flex().items_center()
                            .child(div().px(px(8.0)).flex_1().min_w_0().truncate().text_size(px(12.0)).text_color(color(colors.muted)).child(place))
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
                                }))),
                    ),
            )
            .when(is_present, |row| {
                row.press(name, colors).on_click(cx.listener(move |_, _, _, cx| cx.emit(Turn::Open { book: open.0, place: open.1, text: String::new() })))
            })
    }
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
        let width = f32::from(window.viewport_size().width) - frame - left(window);
        // A column that reads well, whatever the window.
        let content = (width - 2.0 * (width * 0.07).clamp(20.0, 96.0)).clamp(200.0, 720.0).floor();
        let nothing = (self.subject == Subject::Notes && self.rows.is_empty()).then_some(match self.marked.is_empty() {
            true => "What you highlight, note and bookmark in your books comes together here.",
            false => "Nothing like that among your notes.",
        });
        let rows = cx.processor(move |this: &mut Self, index: usize, _, cx| this.row(index, colors, content, cx));
        div().size_full().p(px(frame)).pl(px(left(window))).pt(px(top(window))).track_focus(&self.focus).id("study-page").role(Role::Group).aria_label("Notes and search").on_key_down(cx.listener(Self::key)).child(
            div().id("study").size_full().overflow_hidden().flex().flex_col().bg(color(colors.paper))
                .when(frame > 0.0, |sheet| sheet.rounded(px(10.0)).shadow_sm())
                .on_mouse_down(MouseButton::Navigate(gpui::NavigationDirection::Back), cx.listener(|_, _, _, cx| cx.emit(Turn::Leave)))
                .child(div().flex_none().w_full().flex().justify_center().pt(px(48.0)).pb(px(6.0)).child(div().w(px(content)).child(self.head(colors, cx))))
                .children(nothing.map(|text| {
                    div().w_full().flex().justify_center().pt(px(24.0))
                        .child(div().w(px(content)).text_size(px(15.0)).line_height(relative(1.5)).text_color(color(colors.muted)).child(text))
                }))
                .child(list(self.list.clone(), rows).flex_1().min_h_0()),
        )
    }
}
