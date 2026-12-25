//! The rail at the left: the books being read, one touch away, and under them
//! where one can go. In a book that is its contents, elsewhere the shelves.

use gpui::{Context, CursorStyle, Div, ScrollHandle, SharedString, Stateful, div, prelude::*, px};

use crate::home::{Home, Wish};
use crate::keys::{Command, shown};
use crate::press::{Button, scroller};
use crate::shelf::Show;
use crate::study::Subject;
use crate::theme::{Palette, color};

/// As many as fit in two rows.
const MOST: usize = 8;
const COVER: f32 = 46.0;

/// Which page the window shows, as far as the rail marks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Desk,
    Notes,
    Search,
    Reading,
    Elsewhere,
}

fn entry(id: SharedString, name: SharedString, count: Option<usize>, is_here: bool, colors: Palette) -> Stateful<Div> {
    div().id(id).press(name.clone(), colors).aria_selected(is_here).h(px(34.0)).px(px(12.0)).flex().items_center().gap(px(8.0)).rounded(px(8.0)).text_size(px(14.0))
        .cursor(CursorStyle::PointingHand).text_color(color(if is_here { colors.ink } else { colors.muted }))
        .when(is_here, |row| row.bg(color(colors.paper)).shadow_sm())
        .when(!is_here, |row| row.hover(|row| row.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.5))))
        .child(div().flex_1().min_w_0().truncate().child(name))
        .children(count.map(|count| div().flex_none().text_size(px(12.0)).text_color(color(colors.muted)).child(count.to_string())))
}

fn heading(text: &'static str, colors: Palette) -> Div {
    div().px(px(12.0)).pt(px(22.0)).pb(px(6.0)).text_size(px(12.0)).text_color(color(colors.muted)).child(text)
}

impl Home {
    /// The books that were begun. They keep their order, so that each is
    /// always found in the same place.
    pub fn strip(&mut self, open: Option<i64>, colors: Palette, scale: f32, cx: &mut Context<Self>) -> Option<Div> {
        let begun = self.library.books.iter().filter(|book| Some(book.id) == open || book.opened_at > 0 && !book.finished);
        let mut books: Vec<_> = begun.take(MOST).cloned().collect();
        books.sort_by_key(|book| (book.added_at, book.id));
        if books.is_empty() {
            return None;
        }
        let mut row = div().flex().flex_wrap().gap(px(8.0));
        for book in books {
            let is_open = Some(book.id) == open;
            let cover = self.cover_of(book.id, &book.title, COVER, colors, scale);
            row = row.child(
                div().id(("begun", book.id as u64)).press(format!("{}, {:.0}% read", book.title, book.progress * 100.0), colors).aria_selected(is_open)
                    .p(px(1.0)).rounded(px(6.0)).border_2().cursor(CursorStyle::PointingHand)
                    .border_color(if is_open { color(colors.accent) } else { gpui::transparent_black() })
                    .when(!is_open, |ring| ring.hover(|ring| ring.border_color(color(colors.muted).opacity(0.5))))
                    .child(cover)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Wish::Open(book.clone())))),
            );
        }
        Some(row)
    }

    /// The rail outside a book.
    pub fn places(&mut self, spot: Spot, open: Option<i64>, scroll: &ScrollHandle, colors: Palette, scale: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let keys = self.keys(cx);
        let hint = |command: Command| div().flex_none().text_size(px(12.0)).text_color(color(colors.muted)).children(keys.get(command).first().map(|key| shown(key)));
        let find = div().id("rail find").press("Go to", colors).h(px(36.0)).px(px(12.0)).mb(px(16.0)).flex().items_center().rounded(px(8.0)).text_size(px(14.0))
            .cursor(CursorStyle::PointingHand).bg(color(colors.paper).opacity(0.55)).text_color(color(colors.muted)).hover(|field| field.bg(color(colors.paper)))
            .child(div().flex_1().child("Go to…")).child(hint(Command::Find))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Find)));
        let mut inside = scroller("rail", scroll).flex_1().min_h_0().px(px(12.0)).pb(px(12.0)).child(find)
            .children(self.strip(open, colors, scale, cx)).child(heading("Shelves", colors));
        let books = &self.library.books;
        let own = self.library.collections.iter().map(|c| (Show::Collection(c.id), c.name.clone()));
        let mut shelves = Vec::new();
        for (show, name) in Show::FIXED.into_iter().map(|(show, name)| (show, name.to_owned())).chain(own) {
            let count = books.iter().filter(|book| show.has(book, &self.library.collections)).count();
            if count > 0 || show == self.show || show == Show::All {
                shelves.push((show, name, count));
            }
        }
        for (show, name, count) in shelves {
            let is_here = spot == Spot::Desk && show == self.show;
            inside = inside.child(entry(format!("shelf {show:?}").into(), name.into(), Some(count), is_here, colors).on_click(cx.listener(move |this, _, _, cx| {
                this.show_shelf(show, cx);
                cx.emit(Wish::Desk);
            })));
        }
        let page = |name: &'static str, is_here: bool| entry(format!("page {name}").into(), name.into(), None, is_here, colors);
        inside = inside.child(heading("Yours", colors))
            .child(page("Notes", spot == Spot::Notes).on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Study(Subject::Notes)))))
            .child(page("Search all books", spot == Spot::Search).on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Study(Subject::Search)))))
            .child(page("Reading time", spot == Spot::Reading).on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Reading))));
        let foot = div().flex_none().px(px(12.0)).pt(px(6.0))
            .child(entry("rail folders".into(), "Folders and syncing".into(), None, false, colors).child(hint(Command::Folders)).on_click(cx.listener(|this, _, _, cx| {
                cx.emit(Wish::Desk);
                this.open_folders(cx);
            })))
            .child(entry("rail keys".into(), "Keyboard shortcuts".into(), None, false, colors).child(hint(Command::Shortcuts)).on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Shortcuts))));
        div().id("rail-column").flex().flex_col().child(inside).child(foot)
    }
}
