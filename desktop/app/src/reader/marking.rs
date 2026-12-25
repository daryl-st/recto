//! Selecting text, and what can be done with it: highlights, notes, looking
//! words up. Also bookmarks, and the notes that stand in the margin.

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, Corners, CursorStyle, Focusable as _, Hsla, MouseButton, MouseDownEvent, MouseUpEvent, PathBuilder, Pixels, Point,
    SharedString, Stateful, TextRun, Window, canvas, div, font, point, prelude::*, px, quad, relative, size, transparent_black,
};
use recto_core::dictionary::{Entry, Part as Speech};
use recto_core::{Annotation, Hit, Mentions};

use super::{EDGE, Piece, Reader, words};
use crate::bar::top;
use crate::scholar::{Question, is_name};
use crate::quote::Quote;
use crate::reader::Share;
use crate::settings::FAMILIES;
use crate::motion::{SHORT, arrive};
use crate::press::Button;
use crate::theme::{Palette, color};
use crate::worker::{Ask, Place};

/// The phone's highlighters. On the page they are see-through.
pub const MARKERS: [u32; 4] = [0xE5B04A, 0xD97E6A, 0x93AC6B, 0x7FA3B8];
const CARD: f32 = 372.0;

pub fn marker(mark: &Annotation) -> u32 {
    MARKERS[(mark.color as usize).min(MARKERS.len() - 1)]
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Selection {
    pub chapter: usize,
    pub range: Range<u32>,
    /// The highlight that it belongs to, or 0.
    pub editing: i64,
}

/// The button is down.
pub(super) struct Press {
    at: (f32, f32),
    chapter: usize,
    /// What was selected at first, and stays selected.
    anchor: Range<u32>,
    clicks: usize,
    moved: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Card {
    Menu,
    Meaning,
    Name,
    Writing,
}

/// What was found out about the selected words.
#[derive(Default)]
pub(super) struct Known {
    pub entries: Vec<Entry>,
    pub name: Option<Mentions>,
}

/// A colored part of a page, behind its text.
pub(super) struct Tint {
    bounds: Bounds<Pixels>,
    tone: Hsla,
    under: Option<Hsla>,
}

impl Tint {
    pub fn paint(&self, origin: Point<Pixels>, opacity: f32, window: &mut Window) {
        let bounds = Bounds::new(self.bounds.origin + origin, self.bounds.size);
        window.paint_quad(quad(bounds, Corners::all(px(2.0)), self.tone.opacity(opacity), px(0.0), transparent_black(), Default::default()));
        if let Some(tone) = self.under {
            let line = Bounds::new(point(bounds.left(), bounds.bottom() - px(1.5)), size(bounds.size.width, px(1.5)));
            window.paint_quad(gpui::fill(line, tone.opacity(opacity)));
        }
    }
}

impl Reader {
    // From the pointer to the text.

    /// The place in the text nearest to a point on the sheet.
    pub(super) fn spot(&self, x: f32, y: f32) -> Option<Place> {
        let shown = self.shown.as_ref()?;
        let away = |piece: &Piece| {
            let width = piece.width(&shown.desk);
            let tall = if shown.y.is_some() || !shown.plates.is_empty() { piece.page().tall } else { shown.desk.height };
            let aside = (piece.left - x).max(x - piece.left - width).max(0.0);
            aside + (piece.top - y).max(y - piece.top - tall).max(0.0)
        };
        let mut pieces = self.pieces(shown, false);
        pieces.retain(|piece| !piece.page().runs.is_empty());
        let piece = pieces.iter().min_by(|a, b| away(a).total_cmp(&away(b)))?;
        Some((piece.laid.chapter, piece.page().offset_near(x - piece.left, y - piece.top)?))
    }

    /// The letter right under a point.
    pub(super) fn letter(&self, x: f32, y: f32) -> Option<Place> {
        let pieces = self.pieces(self.shown.as_ref()?, false);
        pieces.iter().find_map(|piece| Some((piece.laid.chapter, piece.page().letter_at(x - piece.left, y - piece.top)?)))
    }

    /// Whether a point is where the text is, rather than in a margin.
    pub(super) fn is_on_text(&self, x: f32, y: f32) -> bool {
        if self.fixed.is_some() {
            return self.letter(x, y).is_some();
        }
        let Some(shown) = &self.shown else { return false };
        let desk = &shown.desk;
        let is_tall = shown.y.is_some() || (desk.top - 6.0..desk.top + desk.height + 6.0).contains(&y);
        is_tall && desk.left[..desk.columns].iter().any(|left| (left - 12.0..left + desk.width + 12.0).contains(&x))
    }

    pub(super) fn text_of(&self, chapter: usize) -> &[u16] {
        let shown = self.shown.as_ref().filter(|shown| shown.laid.chapter == chapter).map(|shown| &shown.laid);
        shown.or_else(|| self.laid.get(&chapter)).map_or(&[], |laid| &laid.text)
    }

    pub(super) fn pressed(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let edge = self.room(window).left;
        let (x, y) = (f32::from(event.position.x) - edge, f32::from(event.position.y) - top(window));
        window.focus(&self.focus, cx);
        cx.notify();
        self.grip(x, y);
        self.stop();
        if self.is_at_foot(y) {
            self.close_all(cx);
            return self.pull_place(x, cx);
        }
        let was_selected = self.selection.clone();
        if self.close_all(cx) && event.click_count == 1 && !event.modifiers.shift {
            return;
        }
        let Some((chapter, at)) = self.spot(x, y).filter(|_| self.is_on_text(x, y)) else {
            self.press = Some(Press { at: (x, y), chapter: usize::MAX, anchor: 0..0, clicks: 1, moved: false });
            return;
        };
        let under = self.letter(x, y).map_or(at, |(_, at)| at);
        let text = self.text_of(chapter);
        let anchor = match event.click_count {
            2 => words::word(text, under),
            n if n > 2 => words::paragraph(text, under),
            _ => at..at,
        };
        // Shift goes on from what is selected, also after turning the page.
        let old = was_selected.filter(|old| event.modifiers.shift && old.chapter == chapter);
        let (anchor, range) = match old {
            Some(old) if at < old.range.start => (old.range.end..old.range.end, at..old.range.end),
            Some(old) => (old.range.start..old.range.start, old.range.start..at),
            None => (anchor.clone(), anchor),
        };
        if !range.is_empty() {
            self.selection = Some(Selection { chapter, range, editing: 0 });
        }
        self.press = Some(Press { at: (x, y), chapter, anchor, clicks: event.click_count, moved: false });
    }

    /// Selects as far as the pointer is. Coordinates are those of the sheet.
    pub(super) fn dragged(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let spot = self.spot(x, y);
        let Some(press) = &mut self.press else { return };
        press.moved |= (x - press.at.0).abs().max((y - press.at.1).abs()) > 4.0;
        if press.chapter == usize::MAX {
            if press.moved {
                self.pull(x, y, cx);
            }
            return;
        }
        if !press.moved {
            return;
        }
        let (chapter, clicks, anchor) = (press.chapter, press.clicks, press.anchor.clone());
        let Some((_, at)) = spot.filter(|spot| spot.0 == chapter) else { return };
        let text = self.text_of(chapter);
        let reach = match clicks {
            1 => at..at,
            2 => words::word(text, at),
            _ => words::paragraph(text, at),
        };
        let range = anchor.start.min(reach.start)..anchor.end.max(reach.end);
        self.selection = (!range.is_empty()).then_some(Selection { chapter, range, editing: 0 });
        cx.notify();
    }

    pub(super) fn released(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.pulled.is_some() {
            return self.drop_place(cx);
        }
        let Some(press) = self.press.take() else { return };
        cx.notify();
        if let Some(selection) = &mut self.selection {
            let laid = self.shown.as_ref().filter(|s| s.laid.chapter == selection.chapter).map(|s| &s.laid).or_else(|| self.laid.get(&selection.chapter));
            selection.range = words::trimmed(laid.map_or(&[], |laid| &laid.text), selection.range.clone());
            if selection.range.is_empty() {
                self.selection = None;
            } else {
                self.settle_selection();
            }
            return;
        }
        if press.moved || event.click_count > 1 {
            return;
        }
        let (x, y) = press.at;
        let width = self.room(window).width();
        if self.is_on_ribbon(x, y, width) {
            return self.toggle_bookmark(cx);
        }
        if let Some(link) = self.link_at(x, y) {
            return self.follow(link, (x, y), cx);
        }
        if self.enlarge(x, y, window, cx) {
            return;
        }
        let under = self.letter(x, y);
        if let Some(mark) = under.and_then(|(chapter, at)| self.marks.iter().rfind(|m| m.chapter as usize == chapter && (m.start..m.end).contains(&at))) {
            return self.edit(mark.clone());
        }
        if self.auto.is_some() {
            return self.pause_auto(cx);
        }
        // A click in the text has it read from there.
        if let Some(place) = self.spot(x, y).filter(|_| self.aloud.is_some() && self.is_on_text(x, y)) {
            return self.read_from(place, cx);
        }
        // Text is for selecting; the margins turn the page.
        if !self.scrolls() && !self.is_on_text(x, y) {
            let forward = if self.is_right_to_left() { x < width * 0.65 } else { x > width * 0.35 };
            self.step(forward, cx);
        }
    }

    /// Opens the card of a highlight.
    fn edit(&mut self, mark: Annotation) {
        self.selection = Some(Selection { chapter: mark.chapter as usize, range: mark.start..mark.end, editing: mark.id });
        self.settle_selection();
    }

    /// The selection is made: shows what can be done with it.
    fn settle_selection(&mut self) {
        let (Some(selection), Some(book)) = (&self.selection, &self.book) else { return };
        self.card = Some(Card::Menu);
        self.known = Known::default();
        self.asked += 1;
        let text = self.selected_text();
        if text.chars().count() <= 60 && !text.contains('\n') {
            let before = (selection.chapter, selection.range.start);
            _ = self.questions.send(Question::Word { number: self.asked, path: book.path.clone(), text, before });
        }
    }

    pub(super) fn selected_text(&self) -> String {
        self.selection.as_ref().map(|s| words::slice(self.text_of(s.chapter), s.range.clone())).unwrap_or_default()
    }

    pub(super) fn learn(&mut self, number: u64, entries: Option<Vec<Entry>>, name: Option<Mentions>) {
        if number == self.asked && self.selection.is_some() {
            if let Some(entries) = entries {
                self.known.entries = entries;
            }
            self.known.name = name.filter(|name| is_name(name, &self.known.entries));
        }
    }

    pub(super) fn copy(&mut self, cx: &mut Context<Self>) {
        let text = self.selected_text();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        self.put_away(cx);
    }

    /// Has the passage made into a picture.
    pub(super) fn show_card(&mut self, cx: &mut Context<Self>) {
        let (text, note) = (self.selected_text(), self.edited().map(|mark| mark.note.clone()).unwrap_or_default());
        if let Some(book) = self.book.as_ref().filter(|_| !text.trim().is_empty()) {
            cx.emit(Share(Quote { text, title: book.title.clone(), author: book.author.clone(), note }));
        }
        self.put_away(cx);
        cx.notify();
    }

    /// Closes the card. A note being written is saved, not lost.
    pub(super) fn put_away(&mut self, cx: &mut Context<Self>) -> bool {
        let any = self.card.is_some() || self.selection.is_some();
        if self.card == Some(Card::Writing) {
            let text = self.writing.read(cx).text.trim().to_owned();
            let before = self.edited().map(|mark| mark.note.trim().to_owned()).unwrap_or_default();
            if text != before {
                self.save_mark(None, Some(text));
            }
        }
        (self.card, self.selection, self.press) = (None, None, None);
        any
    }

    pub(super) fn write(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.edited().map(|mark| mark.note.clone()).unwrap_or_default();
        self.writing.update(cx, |field, cx| field.fill(&note, cx));
        window.focus(&self.writing.focus_handle(cx), cx);
        self.card = Some(Card::Writing);
        cx.notify();
    }

    // Marks.

    fn edited(&self) -> Option<&Annotation> {
        let editing = self.selection.as_ref()?.editing;
        self.marks.iter().find(|mark| mark.id == editing && editing != 0)
    }

    /// Highlights the selection, or changes the highlight it came from.
    fn save_mark(&mut self, tone: Option<u32>, note: Option<String>) {
        let Some(selection) = &self.selection else { return };
        let (chapter, range) = (selection.chapter, selection.range.clone());
        self.marker = tone.unwrap_or(self.marker);
        let fresh = Annotation { color: self.marker, ..self.annotation(chapter, range.start, range.end) };
        let mut mark = self.edited().cloned().unwrap_or(fresh);
        mark.color = tone.unwrap_or(mark.color);
        mark.note = note.unwrap_or(mark.note);
        _ = self.asks.send(Ask::Mark(mark));
    }

    pub(super) fn highlight(&mut self, tone: u32, cx: &mut Context<Self>) {
        self.save_mark(Some(tone), None);
        self.put_away(cx);
        cx.notify();
    }

    fn annotation(&self, chapter: usize, start: u32, end: u32) -> Annotation {
        let weights = self.book.as_ref().map_or(&[][..], |book| &book.weights);
        let length = self.laid.get(&chapter).map_or(1, |laid| laid.length.max(1));
        let section = self.entry_at(chapter, start + 1).and_then(|index| Some(self.toc().get(index)?.title.clone()));
        Annotation {
            chapter: chapter as u32,
            start,
            end,
            section: section.unwrap_or_default(),
            progress: super::progress(weights, chapter, start as f32 / length as f32),
            ..Annotation::default()
        }
    }

    /// The text on the sheet, for bookmarks. On a strip, that of its first chapter.
    pub(super) fn visible(&self) -> Option<(usize, Range<u32>)> {
        let shown = self.shown.as_ref()?;
        if !shown.plates.is_empty() {
            return Some((self.place.0, 0..u32::MAX));
        }
        let pages = &shown.laid.pages;
        let range = match shown.y {
            Some(y) => self.place.1..crate::strip::offset_at(pages, y + shown.desk.height).max(self.place.1 + 1),
            None => shown.pages().first()?.start..shown.pages().last()?.end,
        };
        Some((shown.laid.chapter, range))
    }

    fn bookmarks(&self) -> Vec<i64> {
        let plates = self.shown.as_ref().map_or(&[][..], |shown| &shown.plates);
        if !plates.is_empty() {
            let is_shown = |m: &&Annotation| m.is_bookmark() && plates.iter().any(|piece| piece.laid.chapter == m.chapter as usize);
            return self.marks.iter().filter(is_shown).map(|m| m.id).collect();
        }
        let Some((chapter, range)) = self.visible() else { return Vec::new() };
        self.marks.iter().filter(|m| m.is_bookmark() && m.chapter as usize == chapter && range.contains(&m.start)).map(|m| m.id).collect()
    }

    pub(super) fn toggle_bookmark(&mut self, cx: &mut Context<Self>) {
        let there = self.bookmarks();
        if there.is_empty() {
            let Some((chapter, range)) = self.visible() else { return };
            let at = self.place.1.clamp(range.start, range.end - 1);
            _ = self.asks.send(Ask::Mark(self.annotation(chapter, at, at)));
        }
        for id in there {
            _ = self.asks.send(Ask::Unmark(id));
        }
        cx.notify();
    }

    /// The upper right corner of the sheet.
    pub(super) fn is_on_ribbon(&self, x: f32, y: f32, width: f32) -> bool {
        self.shown.is_some() && y < 50.0 && (width - 74.0..width - EDGE).contains(&x)
    }

    // Drawing.

    /// What is colored behind the text of a page.
    pub(super) fn tints(&self, piece: &Piece, colors: Palette) -> Vec<Tint> {
        let page = piece.page();
        let chapter = piece.laid.chapter;
        let mut tints = Vec::new();
        let mut add = |start: u32, end: u32, tone: Hsla, under: Option<Hsla>| {
            if start < page.end && end > page.start {
                tints.extend(page.areas(start, end).into_iter().map(|area| Tint {
                    bounds: Bounds::new(point(px(area.x - 1.0), px(area.y)), size(px(area.width + 2.0), px(area.height))),
                    tone,
                    under,
                }));
            }
        };
        let strength = if colors.dark { 0.36 } else { 0.42 };
        for mark in self.marks.iter().filter(|mark| mark.chapter as usize == chapter && !mark.is_bookmark()) {
            let tone = color(marker(mark));
            add(mark.start, mark.end, tone.opacity(strength), (!mark.note.is_empty()).then_some(tone));
        }
        for (index, hit) in self.search.hits.iter().enumerate().filter(|(_, hit)| hit.chapter as usize == chapter) {
            let strength = if self.search.at == Some(index) { 0.45 } else { 0.18 };
            add(hit.start, hit.end, color(colors.accent).opacity(strength), None);
        }
        if let Some((_, said)) = self.said_now().filter(|(said, _)| *said == chapter) {
            add(said.start, said.end, color(colors.accent).opacity(if colors.dark { 0.2 } else { 0.15 }), None);
        }
        if let Some(selection) = self.selection.as_ref().filter(|s| s.chapter == chapter && s.editing == 0) {
            add(selection.range.start, selection.range.end, color(colors.accent).opacity(0.26), None);
        }
        tints
    }

    /// Notes beside the lines they belong to, or a dot where the margin is
    /// too narrow for them.
    pub(super) fn margin(&self, colors: Palette, width: f32, height: f32, window: &Window, cx: &mut Context<Self>) -> Vec<Stateful<gpui::Div>> {
        const TEXT: f32 = 13.0;
        const PITCH: f32 = 18.0;
        const LINES: usize = 7;
        let Some(shown) = &self.shown else { return Vec::new() };
        let mut all = Vec::new();
        // Where the margin on each side is free again.
        let mut free = [0.0_f32; 2];
        let middle = shown.plates.iter().map(|piece| piece.left).fold(0.0, f32::max);
        for piece in self.pieces(shown, false) {
            let page = piece.page();
            // The left page has its notes on the left.
            let is_left = shown.desk.columns == 2 && piece.left == shown.desk.left[0] || shown.plates.len() == 2 && piece.left < middle;
            let end = piece.left + piece.width(&shown.desk);
            let room = (if is_left { piece.left } else { width - end }) - 44.0;
            let notes = self.marks.iter().filter(|m| m.chapter as usize == piece.laid.chapter && !m.note.is_empty() && (page.start..page.end).contains(&m.start));
            for mark in notes {
                let Some(area) = page.areas(mark.start, mark.end).into_iter().next() else { continue };
                let line = piece.top + area.y;
                if line < 0.0 || line > height - 60.0 {
                    continue;
                }
                let tone = color(marker(mark));
                let open = cx.listener({
                    let mark = mark.clone();
                    move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                        this.edit(mark.clone());
                        cx.notify();
                    }
                });
                let slot = div().id(("margin", mark.id as u64)).press(format!("Note: {}", mark.note), colors).absolute().cursor(CursorStyle::PointingHand)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.close_all(cx);
                    }))
                    .on_click(open);
                if room < 120.0 {
                    let left = if is_left { piece.left - 18.0 } else { end + 10.0 };
                    all.push(slot.left(px(left - 5.0)).top(px(line)).size(px(18.0)).flex().items_center().justify_center()
                        .child(div().size(px(7.0)).rounded_full().bg(tone)));
                    continue;
                }
                let wide = room.min(230.0);
                let text: SharedString = mark.note.clone().into();
                let run = TextRun { len: text.len(), font: font(FAMILIES[1].1), color: tone, background_color: None, underline: None, strikethrough: None };
                let lines = window.text_system().shape_text(text.clone(), px(TEXT), &[run], Some(px(wide - 13.0)), None);
                let rows: usize = lines.map_or(1, |lines| lines.iter().map(|line| line.wrap_boundaries().len() + 1).sum());
                // Below the note before, if both want the same place.
                let side = usize::from(!is_left);
                let top = line.max(free[side]);
                let tall = rows.min(LINES) as f32 * PITCH;
                if top + tall > height - 30.0 {
                    continue;
                }
                free[side] = top + tall + 14.0;
                let left = if is_left { piece.left - 24.0 - wide } else { end + 24.0 };
                all.push(slot.left(px(left)).top(px(top)).w(px(wide)).h(px(tall)).overflow_hidden().pl(px(11.0)).border_l_2().border_color(tone)
                    .text_size(px(TEXT)).line_height(px(PITCH)).text_color(color(colors.muted)).hover(|note| note.text_color(color(colors.ink)))
                    .child(div().line_clamp(LINES).child(text)));
            }
        }
        all
    }

    /// A ribbon at the top of the sheet, or the idea of one under the pointer.
    pub(super) fn ribbon(&self, colors: Palette) -> Option<impl IntoElement + use<>> {
        let is_there = !self.bookmarks().is_empty();
        let tone = color(colors.accent).opacity(if is_there { 1.0 } else { 0.28 });
        (is_there || self.over_ribbon).then(|| {
            canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, _, window, _| {
                let mut path = PathBuilder::fill();
                path.move_to(bounds.origin);
                path.line_to(bounds.top_right());
                path.line_to(bounds.bottom_right());
                path.line_to(point(bounds.center().x, bounds.bottom() - px(6.0)));
                path.line_to(bounds.bottom_left());
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, tone);
                }
            })
            .absolute().top_0().right(px(42.0)).w(px(14.0)).h(px(32.0))
        })
    }

    /// What can be done with the selected text, next to it.
    pub(super) fn card(&self, colors: Palette, width: f32, height: f32, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        let (card, selection) = (self.card?, self.selection.as_ref()?);
        let pieces = self.pieces(self.shown.as_ref()?, false);
        let mut covered = pieces.iter().filter(|piece| piece.laid.chapter == selection.chapter).flat_map(|piece| {
            let areas = piece.page().areas(selection.range.start, selection.range.end).into_iter();
            areas.map(|area| (piece.left + area.x + area.width / 2.0, piece.top + area.y, piece.top + area.y + area.height)).collect::<Vec<_>>()
        });
        let first = covered.next()?;
        let last = covered.last().unwrap_or(first);
        let left = (last.0 - CARD / 2.0).clamp(12.0, (width - CARD - 12.0).max(12.0));
        let (above, below) = (first.1, height - last.2);
        let most = above.max(below).max(height * 0.45) - 24.0;
        // It comes from the text it is about.
        let seen = arrive(("card", selection.range.start as usize), SHORT, window, cx);
        let rise = 8.0 * (1.0 - seen);
        let frame = div().id("card").absolute().opacity(seen).left(px(left)).w(px(CARD)).max_w(px(width - 24.0)).max_h(px(most)).rounded(px(12.0)).occlude().overflow_y_scroll()
            .map(|card| match () {
                () if below > 300.0 || below >= above && below > 200.0 => card.top(px(last.2 + 8.0 - rise)),
                () if above > 200.0 => card.bottom(px(height - first.1 + 8.0 - rise)),
                // It is about most of the page, so the card lies on it.
                () => card.bottom(px(20.0)),
            })
            .bg(color(colors.surface)).border_1().border_color(color(colors.line)).shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        Some(match card {
            Card::Menu => frame.child(self.menu(colors, cx)),
            Card::Meaning => frame.child(self.meaning(colors)),
            Card::Name => frame.children(self.known.name.as_ref().map(|name| self.name(name, colors, cx))),
            Card::Writing => {
                self.writing.update(cx, |field, _| field.colors = colors);
                frame.child(
                    div().px(px(18.0)).pt(px(16.0)).pb(px(12.0)).text_size(px(15.0)).child(self.writing.clone())
                        .child(div().mt(px(12.0)).text_size(px(12.0)).text_color(color(colors.muted)).child("Enter saves · Shift Enter for a new line")),
                )
            }
        })
    }

    fn menu(&self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let old = self.edited();
        let word = |id: &'static str, text: &'static str| {
            div().id(id).press(text, colors).h(px(34.0)).px(px(9.0)).flex().items_center().rounded(px(8.0)).text_size(px(13.0)).text_color(color(colors.muted)).cursor(CursorStyle::PointingHand)
                .hover(|word| word.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.45))).child(text)
        };
        let known = self.about(colors, cx);
        let note = old.filter(|mark| !mark.note.is_empty()).map(|mark| {
            div().id("note").press(format!("Edit note: {}", mark.note), colors).px(px(18.0)).pt(px(14.0)).pb(px(4.0)).text_size(px(14.0)).line_height(relative(1.45)).cursor(CursorStyle::PointingHand)
                .child(mark.note.clone()).on_click(cx.listener(|this, _, window, cx| this.write(window, cx)))
        });
        let mut dots = div().p(px(6.0)).flex().items_center();
        for (index, tone) in MARKERS.into_iter().enumerate() {
            let is_chosen = old.is_some_and(|mark| mark.color as usize == index);
            dots = dots.child(
                div().id(("marker", index)).press(format!("Highlight, color {}", index + 1), colors).aria_selected(is_chosen).size(px(32.0)).flex().items_center().justify_center().rounded(px(8.0)).cursor(CursorStyle::PointingHand)
                    .hover(|dot| dot.bg(color(colors.line).opacity(0.45)))
                    .child(div().size(px(18.0)).rounded_full().bg(color(tone)).when(is_chosen, |dot| dot.border_2().border_color(color(colors.ink))))
                    .on_click(cx.listener(move |this, _, _, cx| this.highlight(index as u32, cx))),
            );
        }
        let dots = dots.child(div().flex_1().min_w(px(4.0)))
            .child(word("write", "Note").on_click(cx.listener(|this, _, window, cx| this.write(window, cx))))
            .child(word("copy", "Copy").on_click(cx.listener(|this, _, _, cx| {
                this.copy(cx);
                cx.notify();
            })))
            .child(word("picture", "Card").on_click(cx.listener(|this, _, _, cx| this.show_card(cx))))
            .map(|dots| match old.map(|mark| mark.id) {
                Some(id) => dots.child(word("remove", "Remove").on_click(cx.listener(move |this, _, _, cx| {
                    _ = this.asks.send(Ask::Unmark(id));
                    this.put_away(cx);
                    cx.notify();
                }))),
                None => dots.child(word("search", "Search").on_click(cx.listener(|this, _, window, cx| {
                    let text = this.selected_text();
                    this.put_away(cx);
                    this.look_for(&text, window, cx);
                }))),
            });
        div().children(known).children(note).child(dots)
    }

    /// Who is named, or what the word means. Touching it tells more.
    fn about(&self, colors: Palette, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        let (title, text, card) = if let Some(name) = &self.known.name {
            let place = name.first.as_ref().map(|hit| self.section(hit)).filter(|place| !place.is_empty());
            let text = match (name.count, place) {
                (0, _) => "The first time it appears".to_owned(),
                (count, Some(place)) => format!("First met in {place} · {} so far", times(count)),
                (count, None) => format!("Met {} so far", times(count)),
            };
            (self.selected_text(), text, Card::Name)
        } else {
            let entry = self.known.entries.first()?;
            let meaning = &entry.senses.first()?.meaning;
            // "Although" has no part of speech worth telling.
            let text = if entry.part == Speech::Other { meaning.clone() } else { format!("{} · {meaning}", speech(entry.part)) };
            (entry.word.clone(), text, Card::Meaning)
        };
        Some(
            div().id("about").press(format!("{title}, {text}"), colors).mx(px(8.0)).mt(px(8.0)).px(px(10.0)).py(px(8.0)).rounded(px(8.0)).cursor(CursorStyle::PointingHand)
                .hover(|about| about.bg(color(colors.line).opacity(0.55)))
                .child(div().font_family(FAMILIES[0].1).text_size(px(17.0)).truncate().child(title))
                .child(div().mt(px(3.0)).text_size(px(13.0)).line_height(relative(1.4)).text_color(color(colors.muted)).line_clamp(2).child(text))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.card = Some(card);
                    cx.notify();
                })),
        )
    }

    fn meaning(&self, colors: Palette) -> gpui::Div {
        let mut all = div().px(px(18.0)).pt(px(16.0)).pb(px(18.0));
        let mut word = "";
        for entry in &self.known.entries {
            if entry.word != word {
                all = all.child(div().font_family(FAMILIES[0].1).text_size(px(20.0)).when(!word.is_empty(), |w| w.mt(px(16.0))).child(entry.word.clone()));
                word = &entry.word;
            }
            all = all.when(entry.part != Speech::Other, |all| all.child(div().mt(px(8.0)).text_size(px(12.0)).text_color(color(colors.accent)).child(speech(entry.part))));
            for (index, sense) in entry.senses.iter().enumerate() {
                all = all.child(
                    div().mt(px(6.0)).flex().gap(px(8.0)).text_size(px(14.0)).line_height(relative(1.45))
                        .child(div().flex_none().w(px(16.0)).text_color(color(colors.muted)).child((index + 1).to_string()))
                        .child(div().flex_1().min_w_0().child(sense.meaning.clone()).children(sense.examples.first().map(|example| {
                            div().text_color(color(colors.muted)).font_family(FAMILIES[0].1).italic().child(example.clone())
                        }))),
                );
            }
        }
        all
    }

    fn name(&self, name: &Mentions, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let small = |text: String| div().mt(px(14.0)).text_size(px(12.0)).text_color(color(colors.muted)).child(text);
        let row = |id: usize, hit: &Hit, cx: &mut Context<Self>| {
            let place = (hit.chapter as usize, hit.start);
            div().id(("mention", id)).press(format!("{}{}{}", hit.before, hit.found, hit.after), colors).mx(px(-8.0)).px(px(8.0)).py(px(7.0)).rounded(px(8.0)).cursor(CursorStyle::PointingHand)
                .hover(|row| row.bg(color(colors.line).opacity(0.55)))
                .child(super::finding::snippet(hit, colors))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.put_away(cx);
                    this.jump(place, cx);
                }))
        };
        let count = if name.count == 0 { "This is the first time it appears.".into() } else { format!("Met {} before here.", times(name.count)) };
        let mut all = div().px(px(18.0)).pt(px(16.0)).pb(px(18.0))
            .child(div().font_family(FAMILIES[0].1).text_size(px(20.0)).child(self.selected_text()))
            .child(div().mt(px(4.0)).text_size(px(13.0)).text_color(color(colors.muted)).child(count));
        if let Some(first) = &name.first {
            let place = self.section(first);
            all = all.child(small(if place.is_empty() { "First met".into() } else { format!("First met in {place}") })).child(row(0, first, cx));
        }
        if !name.recent.is_empty() {
            all = all.child(small("Lately".into()));
            for (index, hit) in name.recent.iter().rev().enumerate() {
                all = all.child(row(index + 1, hit, cx));
            }
        }
        all.child(small("Only the pages up to here are looked through, so nothing ahead is given away.".into()))
    }

    pub(super) fn section(&self, hit: &Hit) -> String {
        self.entry_at(hit.chapter as usize, hit.start + 1).and_then(|index| Some(self.toc().get(index)?.title.clone())).unwrap_or_default()
    }
}

fn times(count: usize) -> String {
    if count == 1 { "once".into() } else { format!("{count} times") }
}

fn speech(part: Speech) -> &'static str {
    match part {
        Speech::Noun => "noun",
        Speech::Verb => "verb",
        Speech::Adjective => "adjective",
        Speech::Adverb => "adverb",
        Speech::Other => "other",
    }
}
