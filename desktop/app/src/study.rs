//! Everything marked in any book, and searching through all of them. As on
//! the phone, a book at a time: the ones with the newest notes first, passages on
//! cards tinted like their highlighter, and books that fold away.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Instant;

use gpui::{
    Role, 
    ClipboardItem, Context, CursorStyle, Entity, EventEmitter, FocusHandle, KeyDownEvent, ListAlignment, ListState, MouseButton, Render,
    SharedString, Stateful, Window, div, list, prelude::*, px, relative,
};
use recto_core::{Annotation, Hit, MarkedBook, ShelfBook};

use crate::field::{Field, Typed};
use crate::home::{Home, shown_title};
use crate::icons::{sign, turned};
use crate::motion::{Glide, MEDIUM, SHORT, follow};
use crate::bar::{frame, left, top};
use crate::mark::{Shape, Track};
use crate::page;
use crate::keys::{Command, Group};
use crate::librarian::Errand;
use crate::reader::{Reader, marker, snippet};
use crate::scholar::Question;
use crate::quote::Quote;
use crate::settings::FAMILIES;
use crate::shelf::plain;
use crate::press::{Button, rolls};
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
    Share(Quote),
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
    /// The rest of a book, by how many there are, and whether they are shown.
    Rest(i64, usize, bool),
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
    /// What the kind and the words leave, for writing it to a file.
    chosen: Vec<(usize, usize)>,
    /// Books folded away, and books opened past their first few.
    folded: HashSet<i64>,
    /// The book whose notes just came out, and how far.
    unfolds: Option<(i64, Glide)>,
    opened: HashSet<i64>,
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
            chosen: Vec::new(),
            folded: HashSet::new(),
            unfolds: None,
            opened: HashSet::new(),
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
        let mut books: Vec<(usize, Vec<usize>)> = self.marked.iter().enumerate()
            .map(|(index, book)| (index, book.annotations.iter().enumerate().filter(|(_, m)| self.kind.has(m) && fits(book, m)).map(|(mark, _)| mark).collect::<Vec<_>>()))
            .filter(|(_, marks)| !marks.is_empty()).collect();
        // The books with the newest notes first.
        books.sort_by_key(|(book, marks)| std::cmp::Reverse(marks.iter().map(|mark| self.marked[*book].annotations[*mark].created_at).max()));
        let mut rows = Vec::new();
        for (index, marks) in &books {
            let book = &self.marked[*index];
            rows.push(Row::Book(book.id, book.title.clone(), book.author.clone(), marks.len()));
            if self.folded.contains(&book.id) {
                continue;
            }
            // While searching, everything found shows.
            let all = !typed.is_empty() || self.opened.contains(&book.id);
            rows.extend(marks.iter().take(if all { marks.len() } else { FIRST }).map(|mark| Row::Mark(*index, *mark)));
            if marks.len() > FIRST && typed.is_empty() {
                rows.push(Row::Rest(book.id, marks.len(), all));
            }
        }
        self.chosen = books.into_iter().flat_map(|(book, marks)| marks.into_iter().map(move |mark| (book, mark))).collect();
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
        if before == 0 {
            // The list keeps its place, which would now be below what came.
            self.list.scroll_to(gpui::ListOffset::default());
        }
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

    fn head(&mut self, colors: Palette, content: f32, cx: &mut Context<Self>) -> gpui::Div {
        let is_notes = self.subject == Subject::Notes;
        let field = if is_notes { &self.filter } else { &self.typing }.clone();
        field.update(cx, |field, _| field.colors = colors);
        let count = |n: usize, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
        let said = if is_notes {
            let marks = || self.marked.iter().flat_map(|book| &book.annotations);
            let (bookmarks, notes) = (marks().filter(|mark| mark.is_bookmark()).count(), marks().filter(|mark| !mark.note.is_empty()).count());
            let mut parts: Vec<String> = [(marks().count() - bookmarks, "highlight"), (notes, "note"), (bookmarks, "bookmark")].into_iter().filter(|(n, _)| *n > 0).map(|(n, one)| count(n, one)).collect();
            match (parts.pop(), parts.is_empty()) {
                (None, _) => String::new(),
                (Some(only), true) => format!("{only} in {}", count(self.marked.len(), "book")),
                (Some(last), false) => format!("{} and {last} in {}", parts.join(", "), count(self.marked.len(), "book")),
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
        let has_any = is_notes && !self.chosen.is_empty();
        let top = div().flex().items_start()
            .child(div().flex_1().min_w_0().child(page::title(if is_notes { "Notes" } else { "Search" }, content)).child(div().mt(px(4.0)).h(px(20.0)).text_size(px(14.0)).text_color(color(colors.muted)).child(said)))
            .when(has_any, |top| top.child(page::choice("export", "Export", None, false, colors).on_click(cx.listener(|this, _, _, cx| cx.emit(Turn::Export(this.markdown()))))));
        let line = div().h(px(if is_notes { 40.0 } else { 52.0 })).px(px(14.0)).flex().items_center().gap(px(10.0)).rounded(px(10.0)).bg(color(colors.paper)).text_size(px(if is_notes { 15.0 } else { 19.0 }))
            .child(sign("search", if is_notes { 17.0 } else { 20.0 }, color(colors.muted), color(colors.muted), "")).child(div().flex_1().min_w_0().child(field));
        if !is_notes {
            return div().child(top).child(line.mt(px(22.0)).max_w(px(820.0)));
        }
        let track = Track::default();
        let mut kinds = div().relative().child(track.mark("kinds of notes", Shape::Plate, color(colors.paper))).flex().flex_wrap().items_center().gap(px(4.0));
        for (kind, name) in Kind::ALL {
            if kind == self.kind || self.marked.iter().any(|book| book.annotations.iter().any(|mark| kind.has(mark))) {
                kinds = kinds.child(page::marked_choice(format!("kind {name}"), name, None, kind == self.kind, &track, colors).on_click(cx.listener(move |this, _, _, cx| {
                    this.kind = kind;
                    this.arrange(cx);
                })));
            }
        }
        div().child(top).child(div().mt(px(22.0)).flex().flex_wrap().items_center().gap_x(px(16.0)).gap_y(px(8.0)).child(line.flex_1().min_w(px(220.0)).max_w(px(360.0))).child(kinds))
    }

    /// What is shown now, as Markdown.
    fn markdown(&self) -> String {
        let mut books: Vec<MarkedBook> = Vec::new();
        for (book, mark) in &self.chosen {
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

    /// The notes of a book come into view a little softer than at once.
    fn unfold(&mut self, book: i64, cx: &Context<Self>) {
        let mut comes = Glide::still(0.0);
        comes.glide(1.0, MEDIUM, !cx.reduce_motion());
        self.unfolds = Some((book, comes));
    }

    fn row(&mut self, index: usize, colors: Palette, content: f32, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let is_notes = self.subject == Subject::Notes;
        let book = if let Some(Row::Book(id, title, author, count)) = self.rows.get(index) { Some((*id, shown_title(title), author.clone(), *count)) } else { None };
        if let Some((id, title, author, count)) = book {
            let is_folded = is_notes && self.folded.contains(&id);
            let cover = self.home.update(cx, |home, _| home.cover_of(id, &title, 46.0, colors, window.scale_factor()));
            let turn = follow(("fold", id as u64), if is_folded { -90.0 } else { 0.0 }, SHORT, window, cx);
            let said = if author.is_empty() { count.to_string() } else { format!("{author}  ·  {count}") };
            let name = format!("{title}, {said}");
            let shows: SharedString = format!("book {id}").into();
            let heading = div().id(("book", id as u64)).group(shows.clone()).mx(px(-10.0)).px(px(10.0)).py(px(8.0)).rounded(px(12.0)).flex().items_center().gap(px(16.0)).child(cover)
                .child(div().flex_1().min_w_0().child(div().truncate().font_family(FAMILIES[0].1).text_size(px(20.0)).child(title)).child(div().mt(px(2.0)).truncate().text_size(px(13.0)).text_color(color(colors.muted)).child(said)))
                .when(is_notes, |heading| {
                    heading.child(turned("down", 18.0, color(colors.muted), color(colors.ink), shows, turn)).press(name, colors).cursor(CursorStyle::PointingHand).hover(|heading| heading.bg(color(colors.line).opacity(0.35)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.folded.remove(&id) {
                                this.unfold(id, cx);
                            } else {
                                this.folded.insert(id);
                            }
                            this.arrange(cx);
                        }))
                });
            return page::centered(content, heading).pt(px(26.0)).pb(px(6.0)).into_any_element();
        }
        let inside = match self.rows.get(index) {
            Some(Row::Mark(book, mark)) => {
                let book = &self.marked[*book];
                let comes = self.unfolds.filter(|(id, _)| *id == book.id).map_or(1.0, |(_, glide)| {
                    if !glide.is_done(Instant::now()) {
                        window.request_animation_frame();
                    }
                    glide.at(Instant::now())
                });
                div().relative().top(px(-10.0 * (1.0 - comes))).opacity(comes).child(self.mark(book, &book.annotations[*mark], colors, cx)).into_any_element()
            }
            Some(Row::Rest(book, count, all)) => {
                let (book, all) = (*book, *all);
                let name = if all { "Show fewer".to_owned() } else { format!("Show all {count}") };
                div().flex().ml(px(-10.0)).pt(px(4.0)).child(
                    div().id(("rest", book as u64)).press(name.clone(), colors).h(px(36.0)).px(px(10.0)).flex().items_center().rounded(px(8.0)).text_size(px(14.0)).text_color(color(colors.accent)).cursor(CursorStyle::PointingHand).hover(|word| word.bg(color(colors.line).opacity(0.45))).child(name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.opened.remove(&book) {
                                this.opened.insert(book);
                            }
                            this.arrange(cx);
                        })),
                ).into_any_element()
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
            _ => div().into_any_element(),
        };
        page::centered(content, inside).when(index + 1 == self.rows.len(), |row| row.pb(px(56.0))).into_any_element()
    }

    fn mark(&self, book: &MarkedBook, mark: &Annotation, colors: Palette, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let id = mark.id;
        let is_bookmark = mark.is_bookmark();
        let quote = mark.quote.replace('\u{fffc}', "").trim().to_owned();
        let word = |name: &'static str, text: &'static str| {
            div().id((name, id as u64)).press(text, colors).px(px(8.0)).h(px(26.0)).flex().items_center().rounded(px(6.0)).text_size(px(12.0)).text_color(color(colors.muted))
                .cursor(CursorStyle::PointingHand).hover(|word| word.text_color(color(colors.ink)).bg(color(colors.ink).opacity(0.07))).child(text)
        };
        let when = crate::dates::of(mark.created_at);
        let when = when.strftime(if when.year() == crate::dates::today().year() { "%-d %B" } else { "%-d %B %Y" }).to_string();
        let place = [mark.section.clone(), format!("{:.0}%", mark.progress * 100.0), when].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("  ·  ");
        let copied = if mark.note.is_empty() { quote.clone() } else { format!("{quote}\n\n{}", mark.note) };
        let copied = format!("{copied}\n\n{}{}", book.title, if book.author.is_empty() { String::new() } else { format!(", {}", book.author) });
        let passage = Quote { text: quote.clone(), title: book.title.clone(), author: book.author.clone(), note: mark.note.clone() };
        let name = [if is_bookmark { "Bookmark" } else { "" }, quote.as_str(), mark.note.as_str(), place.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(". ");
        let is_present = self.present.contains(&book.id);
        let open = (book.id, (mark.chapter as usize, mark.start));
        let is_sure = self.sure == Some(id);
        let shows: SharedString = format!("mark {id}").into();
        let tone = color(marker(mark));
        let quote_of = |text: String, lines: usize| div().font_family(FAMILIES[0].1).text_size(px(17.0)).line_height(relative(1.5)).line_clamp(lines).child(text);
        let where_it_is = div().h(px(20.0)).text_size(px(13.0)).text_color(color(colors.muted)).truncate().child(place);
        div().id(("card", id as u64)).group(shows.clone()).relative().my(px(5.0)).rounded(px(14.0))
            .map(|card| match is_bookmark {
                // A ribbon, the first words after it, and where it is.
                true => card.px(px(4.0)).py(px(9.0)).flex().gap(px(14.0)).child(div().pt(px(3.0)).child(sign("note", 18.0, color(colors.accent), color(colors.accent), "")))
                    .child(div().flex_1().min_w_0().when(!quote.is_empty(), |words| words.child(quote_of(if quote.ends_with(['.', '!', '?', '…']) { quote.replace('\n', " ") } else { format!("{}…", quote.replace('\n', " ")) }, 2))).child(where_it_is.mt(px(4.0)))),
                false => card.px(px(20.0)).py(px(16.0)).bg(tone.opacity(if colors.dark { 0.16 } else { 0.22 })).child(quote_of(quote.replace('\n', " "), 8))
                    .when(!mark.note.is_empty(), |card| card.child(div().my(px(12.0)).h(px(1.0)).bg(tone.opacity(0.5))).child(div().text_size(px(15.0)).line_height(relative(1.5)).child(mark.note.clone())))
                    .child(where_it_is.mt(px(11.0))),
            })
            // Quiet until one comes near.
            .child(
                div().absolute().right(px(12.0)).bottom(px(if is_bookmark { 6.0 } else { 13.0 })).flex().when(!is_sure, |acts| acts.opacity(0.0).group_hover(shows, |acts| acts.opacity(1.0)))
                    .child(word("copy", if self.copied == Some(id) { "Copied" } else { "Copy" }).on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                        this.copied = Some(id);
                        cx.notify();
                    })))
                    .when(!is_bookmark, |acts| acts.child(word("picture", "Card").on_click(cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        cx.emit(Turn::Share(passage.clone()));
                    }))))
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
            )
            .when(is_present, |card| {
                card.press(name, colors).cursor(CursorStyle::PointingHand).when(is_bookmark, |card| card.hover(|card| card.bg(color(colors.line).opacity(0.35)))).on_click(cx.listener(move |_, _, _, cx| cx.emit(Turn::Open { book: open.0, place: open.1, text: String::new() })))
            })
    }
}

/// Notes shown of each book before the rest is asked for, as on the phone.
const FIRST: usize = 3;
/// As wide as lines are easy to follow.
const WIDE: f32 = 760.0;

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
        let content = page::content(window).min(WIDE);
        let nothing = (self.subject == Subject::Notes && self.rows.is_empty()).then_some(match self.marked.is_empty() {
            true => "What you highlight, note and bookmark in your books comes together here.",
            false => "Nothing like that among your notes.",
        });
        let rows = cx.processor(move |this: &mut Self, index: usize, window, cx| this.row(index, colors, content, window, cx));
        div().size_full().p(px(frame)).pl(px(left(window))).pt(px(top(window))).track_focus(&self.focus).id("study-page").role(Role::Group).aria_label("Notes and search").on_key_down(cx.listener(Self::key)).child(
            div().id("study").size_full().overflow_hidden().flex().flex_col()
                .on_mouse_down(MouseButton::Navigate(gpui::NavigationDirection::Back), cx.listener(|_, _, _, cx| cx.emit(Turn::Leave)))
                .child(page::centered(content, self.head(colors, content, cx)).flex_none().pt(px(48.0)).pb(px(22.0)))
                .child(
                    page::sheet(colors, window).flex_1().min_h_0().overflow_hidden().flex().flex_col()
                        .children(nothing.map(|text| {
                            page::centered(content, div().max_w(px(620.0)).text_size(px(15.0)).line_height(relative(1.5)).text_color(color(colors.muted)).child(text)).pt(px(34.0))
                        }))
                        .child(div().relative().flex_1().min_h_0().child(list(self.list.clone(), rows).size_full()).child(rolls("study", &self.list))),
                ),
        )
    }
}
