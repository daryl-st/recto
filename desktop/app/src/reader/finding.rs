//! The panel on the left: contents, what is marked in the book, and search.

use gpui::{Context, CursorStyle, Focusable as _, HighlightStyle, ListOffset, ListState, Stateful, StyledText, Window, div, list, prelude::*, px, relative};
use recto_core::Hit;

use super::Reader;
use crate::scholar::{LIMIT, Question};
use crate::settings::FAMILIES;
use crate::icons::sign;
use crate::mark::{Shape, Track};
use crate::page;
use crate::press::{Button, rolls, scroller};
use crate::theme::{Palette, color};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    Contents,
    Marks,
    Search,
}

pub(super) struct Search {
    /// What the hits are for.
    pub text: String,
    pub hits: Vec<Hit>,
    pub at: Option<usize>,
    pub number: u64,
    pub is_done: bool,
    pub list: ListState,
}

/// A few words around what was found, which stands out.
pub fn snippet(hit: &Hit, colors: Palette) -> impl IntoElement + use<> {
    // The end of what is before matters, and the start of what is after.
    let skip = hit.before.chars().count().saturating_sub(48);
    let mut before: String = hit.before.chars().skip(skip).collect();
    if skip > 0 {
        before = format!("…{}", before.split_once(' ').map_or(before.as_str(), |(_, rest)| rest));
    }
    let range = before.len()..before.len() + hit.found.len();
    // The core cuts what is after wherever its length is reached.
    let mut after: String = hit.after.chars().take(70).collect();
    if !hit.after.ends_with(['.', '!', '?', '”', '"', '’', '…']) || after.len() < hit.after.len() {
        after = after.rsplit_once(' ').map_or(String::new(), |(whole, _)| format!("{whole}…"));
    }
    let text = format!("{before}{}{after}", hit.found).replace('\n', " ");
    let style = HighlightStyle { color: Some(color(colors.accent)), ..Default::default() };
    div().font_family(FAMILIES[0].1).text_size(px(14.0)).line_height(relative(1.45)).line_clamp(3).child(StyledText::new(text).with_highlights([(range, style)]))
}

impl Reader {
    pub(super) fn show_part(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        self.part = part;
        self.contents.by_edge = false;
        if part == Part::Search {
            window.focus(&self.typing.focus_handle(cx), cx);
        } else {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Opens the panel at a part of it, or closes it if that is there already.
    pub(super) fn toggle_part(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        self.put_away(cx);
        // Beside the page it stays.
        let closes = !self.is_docked() && self.contents.is_open() && self.part == part;
        self.show_part(part, window, cx);
        self.slide(!closes, false, cx);
        if closes {
            window.focus(&self.focus, cx);
        }
    }

    pub fn look_for(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.typing.update(cx, |field, cx| field.fill(text, cx));
        self.search_typed(cx);
        self.slide(true, false, cx);
        self.show_part(Part::Search, window, cx);
    }

    pub(super) fn search_typed(&mut self, cx: &mut Context<Self>) {
        let text = self.typing.read(cx).text.trim().to_owned();
        if text == self.search.text {
            return;
        }
        self.end_search();
        self.search.text = text;
        if let Some(book) = self.book.as_ref().filter(|_| !self.search.text.is_empty()) {
            self.search.is_done = false;
            let question = Question::InBook { number: self.search.number, path: book.path.clone(), text: self.search.text.clone() };
            _ = self.questions.send(question);
        }
        cx.notify();
    }

    /// Forgets what was found. True if there was anything.
    pub(super) fn end_search(&mut self) -> bool {
        let search = &mut self.search;
        search.number += 1;
        search.text.clear();
        search.at = None;
        search.is_done = true;
        search.list.reset(0);
        !std::mem::take(&mut search.hits).is_empty()
    }

    pub(super) fn found(&mut self, number: u64, hits: Vec<Hit>, is_last: bool) {
        if number == self.search.number {
            let before = self.search.hits.len();
            self.search.list.splice(before..before, hits.len());
            self.search.hits.extend(hits);
            self.search.is_done = is_last;
        }
    }

    /// Goes to the next place found, or the first one after this page.
    pub(super) fn next_hit(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.search.hits.len();
        if count == 0 {
            return;
        }
        let next = match self.search.at {
            Some(at) if forward => (at + 1) % count,
            Some(at) => (at + count - 1) % count,
            None => self.search.hits.iter().position(|hit| (hit.chapter as usize, hit.start) >= self.place).unwrap_or(0),
        };
        // Only the first step is one to come back from.
        let is_first = self.search.at.is_none();
        // A little of what is before it stays in sight.
        self.search.list.scroll_to(ListOffset { item_ix: next.saturating_sub(2), offset_in_item: px(0.0) });
        self.go_to_hit(next, is_first, cx);
    }

    fn go_to_hit(&mut self, index: usize, comes_back: bool, cx: &mut Context<Self>) {
        let Some(hit) = self.search.hits.get(index) else { return };
        let place = (hit.chapter as usize, hit.start);
        self.search.at = Some(index);
        if comes_back { self.jump(place, cx) } else { self.go(place, cx) }
    }

    /// Opened again, the list is where reading is.
    pub fn sidebar(&mut self, colors: Palette, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        if self.is_docked() && self.toc_at != self.entry() {
            self.toc_at = self.entry();
            self.toc_scroll.scroll_to_top_of_item(self.toc_at.saturating_sub(5));
        }
        let track = Track::default();
        let mut words = div().relative().child(track.mark("parts", Shape::Flat, color(colors.line).opacity(0.5))).flex_none().flex().gap(px(2.0)).mx(px(12.0)).mb(px(10.0));
        for (part, icon, name) in [(Part::Contents, "contents", "Contents"), (Part::Marks, "note", "Notes"), (Part::Search, "search", "Search")] {
            let is_chosen = part == self.part;
            // Only the one that is open says its name; the others keep out of the way.
            let tab = page::icon(name, icon, name, is_chosen, colors).when(is_chosen, |tab| tab.bg(gpui::transparent_black()).child(track.here()).w_auto().px(px(10.0)).gap(px(7.0)).text_size(px(13.0)).child(name));
            words = words.child(tab.on_click(cx.listener(move |this, _, window, cx| this.show_part(part, window, cx))));
        }
        // This one opens at the other side of the page.
        words = words.child(div().flex_1())
            .child(page::icon("auto", "play", if self.auto.is_some() { "Stop auto-scroll" } else { "Auto-scroll" }, self.auto.is_some(), colors).on_click(cx.listener(|this, _, _, cx| this.toggle_auto(cx))))
            .child(page::icon("open look", "type", "Look", false, colors).on_click(cx.listener(|this, _, _, cx| this.toggle_look(cx))));
        let body = match self.part {
            Part::Contents if self.toc().is_empty() => {
                div().flex_1().px(px(24.0)).pt(px(6.0)).text_size(px(14.0)).text_color(color(colors.muted)).child("This book has no contents.").into_any_element()
            }
            Part::Contents => self.contents_list(colors, cx)?.into_any_element(),
            Part::Marks => self.marks_list(colors, cx).into_any_element(),
            Part::Search => self.hits_list(colors, cx).into_any_element(),
        };
        self.around_parts(words, body, colors, cx)
    }

    fn marks_list(&self, colors: Palette, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let mut all = scroller("marks", &self.marks_scroll).flex_1().min_h_0().px(px(12.0)).pb(px(20.0));
        if self.marks.is_empty() {
            return all.child(div().px(px(12.0)).pt(px(6.0)).text_size(px(14.0)).line_height(relative(1.5)).text_color(color(colors.muted))
                .child("Select text to highlight it or write a note. B puts a bookmark on the page."));
        }
        let mut section = "";
        for mark in &self.marks {
            if mark.section != section {
                section = &mark.section;
                all = all.child(div().px(px(12.0)).pt(px(18.0)).pb(px(4.0)).text_size(px(12.0)).text_color(color(colors.muted)).truncate().child(mark.section.clone()));
            }
            let place = (mark.chapter as usize, mark.start);
            let is_bookmark = mark.is_bookmark();
            let quote = mark.quote.replace(['\n', '\u{fffc}'], " ").trim().to_owned();
            let name = [if is_bookmark { "Bookmark" } else { "" }, quote.as_str(), mark.note.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(". ");
            all = all.child(
                div().id(("mark", mark.id as u64)).press(name, colors).px(px(12.0)).py(px(9.0)).rounded(px(8.0)).cursor(CursorStyle::PointingHand)
                    .hover(|row| row.bg(color(colors.line).opacity(0.45)))
                    .map(|row| match is_bookmark {
                        true => row.flex().items_center().gap(px(9.0)).text_size(px(13.0)).text_color(color(colors.muted))
                            .child(sign("note", 14.0, color(colors.muted), color(colors.muted), "")).child(div().flex_1().min_w_0().truncate().child(quote)),
                        false => row.child(div().font_family(FAMILIES[0].1).text_size(px(15.0)).line_height(relative(1.5)).line_clamp(4).child(quote)),
                    })
                    .when(!mark.note.is_empty(), |row| row.child(div().mt(px(5.0)).text_size(px(13.0)).line_height(relative(1.45)).text_color(color(colors.muted)).line_clamp(4).child(mark.note.clone())))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.slide(false, false, cx);
                        this.jump(place, cx);
                    })),
            );
        }
        all
    }

    fn hits_list(&self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        self.typing.update(cx, |field, _| field.colors = colors);
        let search = &self.search;
        let count = search.hits.len();
        let said = match count {
            _ if search.text.is_empty() => "Enter goes to the next place, and N once this is closed.".to_owned(),
            0 if search.is_done => "Not in this book.".into(),
            0 => "Looking…".into(),
            1 if search.is_done => "1 place".into(),
            LIMIT.. => format!("The first {LIMIT} places"),
            _ => format!("{count} places{}", if search.is_done { "" } else { " so far" }),
        };
        let row = cx.processor(move |this: &mut Self, index: usize, _, cx| {
            let Some(hit) = this.search.hits.get(index) else { return div().into_any_element() };
            let section = this.section(hit);
            let is_new = index == 0 || this.search.hits.get(index - 1).is_none_or(|before| this.section(before) != section);
            let is_current = this.search.at == Some(index);
            div().px(px(12.0))
                .when(is_new && !section.is_empty(), |row| {
                    row.child(div().px(px(12.0)).pt(px(12.0)).pb(px(4.0)).text_size(px(12.0)).text_color(color(colors.muted)).truncate().child(section))
                })
                .child(
                    div().id(("hit", index)).press(format!("{}{}{}", hit.before, hit.found, hit.after), colors).px(px(12.0)).py(px(7.0)).rounded(px(8.0)).cursor(CursorStyle::PointingHand)
                        .when(is_current, |row| row.bg(color(colors.paper)).shadow_sm())
                        .when(!is_current, |row| row.hover(|row| row.bg(color(colors.line).opacity(0.45))))
                        .child(snippet(hit, colors))
                        .on_click(cx.listener(move |this, _, _, cx| this.go_to_hit(index, true, cx))),
                )
                .into_any_element()
        });
        div().flex_1().min_h_0().flex().flex_col()
            .child(page::field(colors, self.typing.clone()).flex_none().mx(px(12.0)))
            .child(div().px(px(24.0)).py(px(9.0)).text_size(px(12.0)).text_color(color(colors.muted)).child(said))
            .child(div().relative().flex_1().min_h_0().child(list(search.list.clone(), row).size_full()).child(rolls("hits", &search.list)))
    }

    /// The first row of the list again, for a new book.
    pub(super) fn reset_parts(&mut self, cx: &mut Context<Self>) {
        self.end_search();
        self.search.list.scroll_to(ListOffset::default());
        self.typing.update(cx, crate::field::Field::clear);
        self.part = Part::Contents;
    }
}
