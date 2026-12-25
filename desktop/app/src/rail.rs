//! The rail at the left: the books being read, one touch away, and under them
//! where one can go. In a book its contents stand there instead.

use std::time::Instant;

use gpui::{Context, CursorStyle, Div, ScrollHandle, SharedString, Stateful, div, prelude::*, px};

use crate::bar::is_docked;
use crate::home::{Home, Wish, shown_title};
use crate::icons::sign;
use crate::keys::{Command, shown};
use crate::motion::{Glide, MEDIUM};
use crate::page;
use crate::preferences::Tab;
use crate::press::{Button, scroller};
use crate::shelf::Show;
use crate::study::Subject;
use crate::theme::{Palette, color, ribbon};

/// More books than this nobody reads at once.
const MOST: usize = 5;
/// Everything in the rail has one of these heights, so that it is known where
/// each row is.
const ROW: f32 = 34.0;
const HEADING: f32 = 48.0;
const FIND: f32 = 36.0;

/// Which page the window shows, as far as the rail marks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Desk,
    Notes,
    Search,
    Reading,
    Settings,
}

fn entry(id: SharedString, name: SharedString, is_here: bool, colors: Palette) -> Stateful<Div> {
    div().id(id.clone()).group(id).press(name.clone(), colors).aria_selected(is_here).relative().h(px(ROW)).flex_none().px(px(12.0)).flex().items_center().gap(px(10.0)).rounded(px(8.0)).text_size(px(14.0))
        .cursor(CursorStyle::PointingHand).text_color(color(if is_here { colors.ink } else { colors.muted }))
        .when(!is_here, |row| row.hover(|row| row.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.45))))
}

/// Everything stands in line behind one of these.
fn slot(inside: impl IntoElement) -> Div {
    div().w(px(18.0)).flex_none().flex().justify_center().child(inside)
}

fn name(text: SharedString) -> Div {
    div().flex_1().min_w_0().truncate().child(text)
}

fn heading(text: &'static str, colors: Palette) -> Div {
    div().h(px(HEADING)).flex_none().flex().items_end().px(px(12.0)).pb(px(7.0)).text_size(px(12.0)).text_color(color(colors.muted)).child(text)
}

impl Home {
    /// Whether the mark in the rail is still on its way.
    pub fn is_marking(&self, now: Instant) -> bool {
        self.mark.as_ref().is_some_and(|mark| !mark.is_done(now))
    }

    /// The rail outside a book.
    pub fn places(&mut self, spot: Spot, scroll: &ScrollHandle, colors: Palette, scale: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let keys = self.keys(cx);
        let small = |text: String| div().flex_none().text_size(px(12.0)).text_color(color(colors.muted)).child(text);
        let hint = |command: Command| small(keys.get(command).first().map(|key| shown(key).to_string()).unwrap_or_default());
        let signed = |icon: &'static str, group: String, is_here: bool| slot(sign(icon, 17.0, color(if is_here { colors.accent } else { colors.muted }), color(if is_here { colors.accent } else { colors.ink }), group));
        let mut rows = Vec::new();
        let mut y = FIND;
        let mut here = None;

        // They keep their order, so that each is always found in the same place.
        let mut begun: Vec<_> = self.library.books.iter().filter(|book| book.opened_at > 0 && !book.finished).take(MOST).cloned().collect();
        begun.sort_by_key(|book| (book.added_at, book.id));
        if !begun.is_empty() {
            rows.push(heading("Reading now", colors).into_any_element());
            y += HEADING + ROW * begun.len() as f32;
        }
        for book in begun {
            let ribbon = self.light(book.id, colors, scale).map_or(colors.muted, |light| ribbon(light, colors.dark));
            let title = shown_title(&book.title);
            let part = format!("{:.0}%", book.progress * 100.0);
            rows.push(
                entry(format!("begun {}", book.id).into(), format!("{title}, {part} read").into(), false, colors)
                    .child(slot(div().w(px(4.0)).h(px(17.0)).rounded(px(2.0)).bg(color(ribbon))))
                    .child(name(title.into())).child(small(part))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Wish::Open(book.clone())))).into_any_element(),
            );
        }

        rows.push(heading("Shelves", colors).into_any_element());
        y += HEADING;
        let own = self.library.collections.iter().map(|c| (Show::Collection(c.id), c.name.clone()));
        for (show, title) in Show::FIXED.into_iter().map(|(show, title)| (show, title.to_owned())).chain(own) {
            let count = self.library.books.iter().filter(|book| show.has(book, &self.library.collections)).count();
            if count == 0 && show != self.show && show != Show::All {
                continue;
            }
            let is_here = spot == Spot::Desk && show == self.show;
            if is_here {
                here = Some(y);
            }
            y += ROW;
            let title = SharedString::from(title);
            let icon = match show { Show::Collection(_) => "tag", Show::All => "books", Show::Reading => "half", Show::Unread => "circle", _ => "done" };
            rows.push(entry(format!("shelf {show:?}").into(), title.clone(), is_here, colors).child(signed(icon, format!("shelf {show:?}"), is_here)).child(name(title)).child(small(count.to_string())).on_click(cx.listener(move |this, _, _, cx| {
                this.show_shelf(show, cx);
                cx.emit(Wish::Desk);
            })).into_any_element());
        }

        rows.push(heading("Yours", colors).into_any_element());
        y += HEADING;
        for (title, icon, at) in [("Notes", "note", Spot::Notes), ("Search all books", "search", Spot::Search), ("Reading time", "clock", Spot::Reading)] {
            if spot == at {
                here = Some(y);
            }
            y += ROW;
            rows.push(entry(format!("page {title}").into(), title.into(), spot == at, colors).child(signed(icon, format!("page {title}"), spot == at)).child(name(title.into())).on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(match at {
                    Spot::Notes => Wish::Study(Subject::Notes),
                    Spot::Search => Wish::Study(Subject::Search),
                    _ => Wish::Reading,
                });
            })).into_any_element());
        }

        // One mark for all of them, which glides to where one goes.
        let moves = !cx.reduce_motion();
        match (&mut self.mark, here) {
            (Some(mark), Some(y)) => mark.glide(y, MEDIUM, moves),
            (mark, here) => *mark = here.map(Glide::still),
        }
        let mark = self.mark.as_ref().map(|mark| {
            div().absolute().left_0().right_0().top(px(mark.at(Instant::now()))).h(px(ROW)).rounded(px(8.0)).bg(color(colors.paper)).shadow_sm()
        });
        let find = div().id("rail find").press("Go to", colors).h(px(FIND)).flex_none().px(px(12.0)).flex().items_center().rounded(px(8.0)).text_size(px(14.0))
            .cursor(CursorStyle::PointingHand).bg(color(colors.paper).opacity(0.55)).text_color(color(colors.muted)).hover(|field| field.bg(color(colors.paper)))
            .child(name("Go to…".into())).child(hint(Command::Find))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Find)));
        let inside = scroller("rail", scroll).flex_1().min_h_0().px(px(12.0)).pb(px(12.0))
            .child(div().relative().flex().flex_col().children(mark).child(find).children(rows));
        let tell = |text: &str, command: Command| keys.get(command).first().map_or_else(|| text.to_owned(), |key| format!("{text}  {}", shown(key)));
        let foot = div().flex_none().mx(px(10.0)).pt(px(6.0)).flex()
            .child(page::icon("to library", "folder", "Folders, syncing and backup", false, colors).on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Settings(Tab::Library)))))
            .child(page::icon("to keys", "key", tell("Keyboard shortcuts", Command::Shortcuts), false, colors).on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Shortcuts))))
            .child(div().flex_1())
            .child(page::icon("to settings", "gear", tell("Settings", Command::Preferences), spot == Spot::Settings, colors).on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Settings(Tab::Look)))));
        let crown = div().flex_none().h(px(34.0)).mx(px(10.0)).mt(px(8.0)).mb(px(8.0)).flex().items_center()
            .child(page::icon("dock", "sidebar", if is_docked() { "Let the sidebar hide" } else { "Keep the sidebar here" }, false, colors).on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Dock))))
            .child(div().flex_1())
            .child(page::icon("add", "plus", "Open a book", false, colors).on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::PickFile))));
        div().id("rail-column").flex().flex_col().child(crown).child(inside).child(foot)
    }
}
