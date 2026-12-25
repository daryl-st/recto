//! Text to type in: one line, or a few for notes. Input methods work, as for Chinese or
//! Japanese, and so do dead keys.

use std::ops::Range;

use gpui::{
    Role, 
    Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, EventEmitter, FocusHandle, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, Point, Render, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, WrappedLine, canvas, div, fill,
    point, prelude::*, px, size,
};

use crate::theme::{Palette, color};

const DOT: &str = "•";

pub enum Typed {
    Changed,
    Done,
}

pub struct Field {
    pub focus: FocusHandle,
    pub text: String,
    hint: &'static str,
    pub colors: Palette,
    /// Bytes. The end is where typing goes on.
    selected: Range<usize>,
    /// What an input method has not settled on yet.
    marked: Option<Range<usize>>,
    /// Wraps and may have line breaks. Shift and Enter make one.
    many: bool,
    /// Shown as dots, and never copied.
    secret: bool,
    set: Option<Set>,
    rows: usize,
}

/// The text as it was last drawn.
struct Set {
    /// With the byte each one begins at, and the rows above it.
    lines: Vec<(usize, usize, WrappedLine)>,
    bounds: Bounds<Pixels>,
    pitch: Pixels,
}

impl Set {
    fn place(&self, byte: usize) -> Point<Pixels> {
        let Some((start, above, line)) = self.lines.iter().rev().find(|line| line.0 <= byte) else { return self.bounds.origin };
        let within = line.position_for_index((byte - start).min(line.len()), self.pitch).unwrap_or_default();
        self.bounds.origin + point(px(0.0), self.pitch * *above as f32) + within
    }

    fn byte_at(&self, at: Point<Pixels>) -> usize {
        let at = at - self.bounds.origin;
        let row = (at.y / self.pitch).max(0.0) as usize;
        let Some((start, above, line)) = self.lines.iter().rev().find(|line| line.1 <= row) else { return 0 };
        let within = point(at.x.max(px(0.0)), (at.y - self.pitch * *above as f32).max(px(0.0)));
        let (Ok(byte) | Err(byte)) = line.closest_index_for_position(within, self.pitch);
        start + byte.min(line.len())
    }
}

impl EventEmitter<Typed> for Field {}

impl gpui::Focusable for Field {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Field {
    pub fn new(hint: &'static str, colors: Palette, cx: &mut Context<Self>) -> Self {
        Self { focus: cx.focus_handle().tab_stop(true), text: String::new(), hint, colors, selected: 0..0, marked: None, many: false, secret: false, set: None, rows: 1 }
    }

    pub fn many(mut self) -> Self {
        self.many = true;
        self
    }

    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    /// Where a byte of the text is in what is drawn.
    fn drawn(&self, byte: usize) -> usize {
        if self.secret { self.text[..byte].chars().count() * DOT.len() } else { byte }
    }

    /// The byte of the text at a place in what is drawn.
    fn meant(&self, byte: usize) -> usize {
        let byte = if self.secret { self.text.char_indices().nth(byte / DOT.len()).map_or(self.text.len(), |(at, _)| at) } else { byte };
        byte.min(self.text.len())
    }

    /// Puts other text in place, with the caret at its end.
    pub fn fill(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text = text.to_owned();
        (self.selected, self.marked) = (text.len()..text.len(), None);
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.text.clear();
        (self.selected, self.marked) = (0..0, None);
        cx.notify();
    }

    fn bytes(&self, range: &Range<usize>) -> Range<usize> {
        let at = |units: usize| {
            let mut seen = 0;
            self.text.char_indices().find(|(_, c)| { let here = seen; seen += c.len_utf16(); here >= units }).map_or(self.text.len(), |(at, _)| at)
        };
        at(range.start)..at(range.end).max(at(range.start))
    }

    fn units(&self, range: &Range<usize>) -> Range<usize> {
        let at = |byte: usize| self.text[..byte].encode_utf16().count();
        at(range.start)..at(range.end)
    }

    fn put(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let text = if self.many { text.replace('\r', "") } else { text.replace(['\n', '\r', '\t'], " ") };
        self.text.replace_range(range.clone(), &text);
        let end = range.start + text.len();
        self.selected = end..end;
        self.marked = None;
        cx.emit(Typed::Changed);
        cx.notify();
    }

    /// The start of the character or word on one side of a place.
    fn step(&self, from: usize, forward: bool, word: bool) -> usize {
        let is_part = |c: char| c.is_alphanumeric();
        if forward {
            let rest = &self.text[from..];
            if word {
                let begins = rest.find(is_part).unwrap_or(rest.len());
                return from + rest[begins..].find(|c| !is_part(c)).map_or(rest.len(), |end| begins + end);
            }
            from + rest.chars().next().map_or(0, char::len_utf8)
        } else {
            let before = &self.text[..from];
            if word {
                let trimmed = before.trim_end_matches(|c| !is_part(c));
                return trimmed.trim_end_matches(is_part).len();
            }
            from - before.chars().next_back().map_or(0, char::len_utf8)
        }
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keys = event.keystroke.modifiers;
        // While an input method is at work, the keys are its own.
        if self.marked.is_some() {
            return;
        }
        let selected = self.selected.start.min(self.selected.end)..self.selected.start.max(self.selected.end);
        let mut go = |this: &mut Self, to: usize| {
            this.selected = if keys.shift { this.selected.start..to } else { to..to };
            cx.notify();
        };
        match event.keystroke.key.as_str() {
            "left" => go(self, self.step(self.selected.end, false, keys.control)),
            "right" => go(self, self.step(self.selected.end, true, keys.control)),
            "up" | "down" if self.many => {
                if let Some(set) = &self.set {
                    let by = if event.keystroke.key == "up" { set.pitch * -0.5 } else { set.pitch * 1.5 };
                    go(self, set.byte_at(set.place(self.selected.end) + point(px(0.0), by)));
                }
            }
            "enter" if self.many && keys.shift => self.put(selected, "\n", cx),
            "home" => go(self, 0),
            "end" => go(self, self.text.len()),
            "a" if keys.control => {
                self.selected = 0..self.text.len();
                cx.notify();
            }
            "backspace" if selected.is_empty() => {
                let from = self.step(selected.start, false, keys.control);
                self.put(from..selected.start, "", cx);
            }
            "delete" if selected.is_empty() => {
                let to = self.step(selected.start, true, keys.control);
                self.put(selected.start..to, "", cx);
            }
            "backspace" | "delete" => self.put(selected, "", cx),
            "c" | "x" if keys.control && !self.secret && !selected.is_empty() => {
                cx.write_to_clipboard(ClipboardItem::new_string(self.text[selected.clone()].into()));
                if event.keystroke.key == "x" {
                    self.put(selected, "", cx);
                }
            }
            "v" if keys.control => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.put(selected, &text, cx);
                }
            }
            "enter" => cx.emit(Typed::Done),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn pressed(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if let Some(set) = &self.set {
            let at = if self.text.is_empty() { 0 } else { self.meant(set.byte_at(event.position)) };
            self.selected = at..at;
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl EntityInputHandler for Field {
    fn text_for_range(&mut self, range: Range<usize>, actual: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let range = self.bytes(&range);
        actual.replace(self.units(&range));
        Some(self.text[range].to_owned())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let reversed = self.selected.end < self.selected.start;
        let range = if reversed { self.selected.end..self.selected.start } else { self.selected.clone() };
        Some(UTF16Selection { range: self.units(&range), reversed })
    }

    fn set_selected_text_range(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        self.selected = self.bytes(&range);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.units(range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        let selected = self.selected.start.min(self.selected.end)..self.selected.start.max(self.selected.end);
        let range = range.map(|range| self.bytes(&range)).or(self.marked.clone()).unwrap_or(selected);
        self.put(range, text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self, range: Option<Range<usize>>, text: &str, selected: Option<Range<usize>>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let start = self.marked.clone().map_or(self.selected.start.min(self.selected.end), |marked| marked.start);
        let start = range.as_ref().map_or(start, |range| self.bytes(range).start);
        self.replace_text_in_range(range, text, window, cx);
        self.marked = (!text.is_empty()).then(|| start..start + text.len());
        if let Some(selected) = selected.filter(|_| !text.is_empty()) {
            let first = self.text[..start].encode_utf16().count();
            self.selected = self.bytes(&(first + selected.start..first + selected.end));
        }
    }

    fn bounds_for_range(&mut self, range: Range<usize>, _: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let range = self.bytes(&range);
        let set = self.set.as_ref()?;
        let (from, to) = (set.place(self.drawn(range.start)), set.place(self.drawn(range.end)));
        let width = if from.y == to.y { to.x - from.x } else { px(1.0) };
        Some(Bounds::new(from, size(width, set.pitch)))
    }

    fn character_index_for_point(&mut self, at: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let byte = self.meant(self.set.as_ref()?.byte_at(at));
        Some(self.units(&(byte..byte)).start)
    }
}

impl Render for Field {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let colors = self.colors;
        let (text, tone) = if self.text.is_empty() { (self.hint.to_owned(), colors.muted) } else { (if self.secret { DOT.repeat(self.text.chars().count()) } else { self.text.clone() }, colors.ink) };
        let (selected, marked) = (self.drawn(self.selected.start)..self.drawn(self.selected.end), self.marked.clone().filter(|_| !self.text.is_empty()));
        let marked = marked.map(|marked| self.drawn(marked.start)..self.drawn(marked.end));
        let is_hint = self.text.is_empty();
        let (many, pitch) = (self.many, if self.many { px(23.0) } else { px(26.0) });
        let shape = move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut gpui::App| {
            let style = window.text_style();
            let run = |len: usize, underline| TextRun { len, font: style.font(), color: color(tone), background_color: None, underline, strikethrough: None };
            let under = UnderlineStyle { color: Some(color(colors.accent)), thickness: px(1.0), wavy: false };
            let marked = marked.unwrap_or(0..0);
            let runs: Vec<TextRun> = [(marked.start, None), (marked.len(), Some(under)), (text.len() - marked.end, None)]
                .into_iter().filter(|part| part.0 > 0).map(|(len, under)| run(len, under)).collect();
            let wrap = many.then_some(bounds.size.width);
            let shaped = window.text_system().shape_text(text.into(), style.font_size.to_pixels(window.rem_size()), &runs, wrap, None);
            let (mut start, mut above) = (0, 0);
            let mut lines = Vec::new();
            for line in shaped.unwrap_or_default() {
                let (length, rows) = (line.len(), line.wrap_boundaries().len() + 1);
                lines.push((start, above, line));
                // The line break counts too.
                start += length + 1;
                above += rows;
            }
            (Set { lines, bounds, pitch }, above.max(1))
        };
        let paint = move |bounds: Bounds<Pixels>, (set, rows): (Set, usize), window: &mut Window, cx: &mut gpui::App| {
            let focus = this.read(cx).focus.clone();
            window.handle_input(&focus, ElementInputHandler::new(bounds, this.clone()), cx);
            let at = |byte: usize| if is_hint { bounds.origin } else { set.place(byte) };
            let (from, to) = (at(selected.start.min(selected.end)), at(selected.start.max(selected.end)));
            let mut row = from.y;
            while from != to && row <= to.y {
                let left = if row == from.y { from.x } else { bounds.left() };
                let right = if row == to.y { to.x } else { bounds.right() };
                window.paint_quad(fill(Bounds::from_corners(point(left, row), point(right, row + pitch)), color(colors.accent).opacity(0.25)));
                row += pitch;
            }
            for (_, above, line) in &set.lines {
                let origin = bounds.origin + point(px(0.0), pitch * *above as f32);
                _ = line.paint(origin, pitch, TextAlign::Left, None, window, cx);
            }
            if focus.is_focused(window) {
                let caret = Bounds::new(at(selected.end) + point(px(0.0), px(2.0)), size(px(1.5), pitch - px(4.0)));
                window.paint_quad(fill(caret, color(colors.accent)));
            }
            this.update(cx, |field, cx| {
                field.set = Some(set);
                if field.rows != rows {
                    field.rows = rows;
                    cx.notify();
                }
            });
        };
        div().id("field").role(if self.secret { Role::PasswordInput } else { Role::TextInput }).aria_label(self.hint)
            .when(!self.secret, |field| field.aria_value(self.text.clone())).w_full().h(pitch * self.rows as f32).overflow_hidden().cursor(gpui::CursorStyle::IBeam).track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .child(canvas(shape, paint).size_full())
    }
}
