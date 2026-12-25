//! `Ctrl+K`: any book, chapter or command, by typing a little of its name.

use gpui::{Role, Context, CursorStyle, Entity, EventEmitter, KeyDownEvent, MouseButton, Render, Window, div, prelude::*, px, relative};
use recto_core::{ShelfBook, TocEntry};

use crate::field::{Field, Typed};
use crate::motion::{SHORT, follow};
use crate::keys::{Command, Keys, name_of, shown};
use crate::settings::FAMILIES;
use crate::shelf::matches;
use crate::theme::{PALETTES, Palette, color};

const SHOWN: usize = 9;

#[derive(Clone)]
pub enum Action {
    Close,
    Book(i64, String),
    /// The same, next to the one that is open.
    Beside(i64, String),
    Chapter(usize, Option<String>),
    Desk,
    Notes,
    Reading,
    Sync,
    Backup,
    Restore,
    /// These words, in every book.
    Search(String),
    PickFile,
    PickFolder,
    Look,
    Theme(&'static str),
    Scroll,
    /// What a key does in a book.
    Run(Command),
    Fullscreen,
    Shortcuts,
    Settings,
    Quit,
}

struct Entry {
    name: String,
    /// What it is, or who wrote it.
    note: String,
    action: Action,
}

pub struct Finder {
    pub field: Entity<Field>,
    colors: Palette,
    entries: Vec<Entry>,
    /// How many of them are there whatever is typed.
    known: usize,
    found: Vec<usize>,
    at: usize,
    /// A book can be put next to the one that is open.
    pairs: bool,
    /// How far it has come into view, or is still there.
    pub seen: f32,
}

impl EventEmitter<Action> for Finder {}

impl Finder {
    pub fn new(books: Vec<ShelfBook>, toc: Vec<TocEntry>, keys: &Keys, pairs: bool, colors: Palette, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| Field::new("A book, a chapter, something to do", colors, cx));
        cx.subscribe(&field, |this, _, typed: &Typed, cx| match typed {
            Typed::Changed => this.search(cx),
            Typed::Done => cx.emit(this.found.get(this.at).map_or(Action::Close, |&index| this.entries[index].action.clone())),
        })
        .detach();
        let hint = |command: Command| keys.get(command).first().map_or_else(|| "Go".to_owned(), |key| shown(key));
        let entry = |name: &str, note: &str, action| Entry { name: name.into(), note: note.into(), action };
        let mut entries: Vec<Entry> = books.into_iter().map(|book| entry(&book.title, &book.author, Action::Book(book.id, book.uri))).collect();
        entries.extend(toc.into_iter().map(|part| entry(&part.title, "In this book", Action::Chapter(part.chapter, part.anchor))));
        entries.extend([
            entry("All books", "Go", Action::Desk),
            entry("Notes", "Go", Action::Notes),
            entry("Reading", "Go", Action::Reading),
            entry("Search all books", "Go", Action::Search(String::new())),
            entry("Open a file", &hint(Command::OpenFile), Action::PickFile),
            entry("Add a folder", "Library", Action::PickFolder),
            entry("Look for new books", "Library", Action::Look),
            entry("Sync with your phone", "Library", Action::Sync),
            entry("Back up everything", "Library", Action::Backup),
            entry("Restore a backup", "Library", Action::Restore),
            entry("Scroll or turn pages", "Reading", Action::Scroll),
            entry("Full screen", &hint(Command::Fullscreen), Action::Fullscreen),
            entry("Settings", &hint(Command::Preferences), Action::Settings),
            entry("Keyboard shortcuts", &hint(Command::Shortcuts), Action::Shortcuts),
            entry("Quit", &hint(Command::Quit), Action::Quit),
        ]);
        if pairs {
            entries.extend([Command::Auto, Command::Aloud, Command::Focus, Command::Bookmark, Command::Look].map(|command| entry(name_of(command), &hint(command), Action::Run(command))));
        }
        let themes = std::iter::once("Auto").chain(PALETTES.iter().map(|palette| palette.name));
        entries.extend(themes.map(|name| entry(name, "Theme", Action::Theme(name))));
        let mut this = Self { field, colors, known: entries.len(), entries, found: Vec::new(), at: 0, pairs, seen: 1.0 };
        this.search(cx);
        this
    }

    /// Asks only for a book to put next to the one that is open.
    pub fn beside(books: Vec<ShelfBook>, colors: Palette, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| Field::new("A book to read beside this one", colors, cx));
        cx.subscribe(&field, |this, _, typed: &Typed, cx| match typed {
            Typed::Changed => this.search(cx),
            Typed::Done => cx.emit(this.found.get(this.at).map_or(Action::Close, |&index| this.entries[index].action.clone())),
        })
        .detach();
        let entries: Vec<Entry> = books.into_iter().map(|book| Entry { name: book.title, note: book.author, action: Action::Beside(book.id, book.uri) }).collect();
        let mut this = Self { field, colors, known: entries.len(), entries, found: Vec::new(), at: 0, pairs: false, seen: 1.0 };
        this.search(cx);
        this
    }

    /// Shift and Enter, before the field takes it for Enter alone.
    fn early(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.pairs && event.keystroke.key == "enter" && event.keystroke.modifiers.shift
            && let Some(Action::Book(id, uri)) = self.found.get(self.at).map(|&index| &self.entries[index].action)
        {
            cx.emit(Action::Beside(*id, uri.clone()));
            cx.stop_propagation();
        }
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let typed = self.field.read(cx).text.clone();
        let mut found: Vec<(u32, usize)> = (self.entries.iter().enumerate()).take(self.known)
            // A name that fits is better than an author or a kind that does.
            .filter_map(|(index, entry)| {
                let by_name = matches(&typed, &entry.name).map(|score| score * 2 + 1);
                by_name.or_else(|| matches(&typed, &format!("{} {}", entry.name, entry.note))).map(|score| (score, index))
            })
            .collect();
        // Equal ones stay in order, which has the books read last first.
        found.sort_by_key(|&(score, index)| (std::cmp::Reverse(score), index));
        self.found = found.into_iter().take(SHOWN).map(|(_, index)| index).collect();
        // Last, so that it is never in the way.
        self.entries.truncate(self.known);
        let typed = typed.trim();
        let only_books = self.entries.first().is_some_and(|entry| matches!(entry.action, Action::Beside(..)));
        if typed.chars().count() > 1 && !only_books {
            self.entries.push(Entry { name: format!("“{typed}”"), note: "Search all books".into(), action: Action::Search(typed.to_owned()) });
            self.found.push(self.known);
        }
        self.at = 0;
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let last = self.found.len().saturating_sub(1);
        match event.keystroke.key.as_str() {
            "escape" => cx.emit(Action::Close),
            "down" | "tab" => self.at = if self.at >= last { 0 } else { self.at + 1 },
            "up" => self.at = if self.at == 0 { last } else { self.at - 1 },
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

const ROW: f32 = 38.0;

impl Render for Finder {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.colors;
        let at = follow("found mark", self.at as f32, SHORT, window, cx);
        let mark = (!self.found.is_empty()).then(|| div().absolute().left(px(10.0)).right(px(10.0)).top(px(at * ROW)).h(px(ROW)).rounded(px(8.0)).bg(color(colors.paper)).shadow_sm());
        let mut rows = div().relative().px(px(10.0)).pb(px(10.0)).children(mark);
        for (row, &index) in self.found.iter().enumerate() {
            let entry = &self.entries[index];
            let action = entry.action.clone();
            rows = rows.child(
                div().id(("found", row)).role(Role::Button).aria_label(format!("{}, {}", entry.name, entry.note)).aria_selected(row == self.at).h(px(ROW)).px(px(12.0)).flex().items_center().gap(px(16.0)).rounded(px(8.0)).cursor(CursorStyle::PointingHand)
                    .text_color(color(if row == self.at { colors.ink } else { colors.muted }))
                    .when(row != self.at, |line| line.hover(|line| line.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.45))))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(15.0)).when(matches!(entry.action, Action::Book(..) | Action::Beside(..)), |name| name.font_family(FAMILIES[0].1)).child(entry.name.clone()))
                    .child(div().flex_none().max_w(relative(0.4)).truncate().text_size(px(12.0)).text_color(color(colors.muted)).child(entry.note.clone()))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(action.clone()))),
            );
        }
        let nothing = self.found.is_empty().then(|| div().px(px(12.0)).py(px(10.0)).text_size(px(14.0)).text_color(color(colors.muted)).child("Nothing by that name."));
        div().absolute().inset_0().opacity(self.seen).occlude().bg(color(colors.surface).opacity(0.45)).flex().justify_center().items_start().pt(relative(0.14)).px(px(16.0))
            .capture_key_down(cx.listener(Self::early))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(Action::Close)))
            .child(
                div().id("finder").relative().top(px(-14.0 * (1.0 - self.seen))).w(px(560.0)).max_w_full().rounded(px(14.0)).bg(color(colors.surface)).border_1().border_color(color(colors.line)).shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(div().px(px(22.0)).pt(px(20.0)).pb(px(16.0)).text_size(px(18.0)).child(self.field.clone()))
                    .child(rows.children(nothing))
                    .when(self.pairs, |all| all.child(div().px(px(22.0)).pb(px(14.0)).text_size(px(12.0)).text_color(color(colors.muted)).child("Shift Enter opens a book beside this one"))),
            )
    }
}
