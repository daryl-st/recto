//! One line of text to type in. Input methods work, as for Chinese or
//! Japanese, and so do dead keys.

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, EventEmitter, FocusHandle, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, Render, ShapedLine, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, canvas, div, fill, point,
    prelude::*, px, size,
};

use crate::theme::{Palette, color};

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
    line: Option<(ShapedLine, Bounds<Pixels>)>,
}

impl EventEmitter<Typed> for Field {}

impl Field {
    pub fn new(hint: &'static str, colors: Palette, cx: &mut Context<Self>) -> Self {
        Self { focus: cx.focus_handle(), text: String::new(), hint, colors, selected: 0..0, marked: None, line: None }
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
        // One line only, whatever is pasted.
        let text = text.replace(['\n', '\r', '\t'], " ");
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
            "c" | "x" if keys.control && !selected.is_empty() => {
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
        if let Some((line, bounds)) = &self.line {
            let at = if self.text.is_empty() { 0 } else { line.closest_index_for_x(event.position.x - bounds.left()).min(self.text.len()) };
            self.selected = at..at;
        }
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

    fn bounds_for_range(&mut self, range: Range<usize>, bounds: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let range = self.bytes(&range);
        let (line, _) = self.line.as_ref()?;
        let at = |byte| bounds.left() + line.x_for_index(byte);
        Some(Bounds::from_corners(point(at(range.start), bounds.top()), point(at(range.end), bounds.bottom())))
    }

    fn character_index_for_point(&mut self, at: gpui::Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let (line, bounds) = self.line.as_ref()?;
        let byte = line.closest_index_for_x(at.x - bounds.left()).min(self.text.len());
        Some(self.units(&(byte..byte)).start)
    }
}

impl Render for Field {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let colors = self.colors;
        let (text, tone) = if self.text.is_empty() { (self.hint.to_owned(), colors.muted) } else { (self.text.clone(), colors.ink) };
        let (selected, marked) = (self.selected.clone(), self.marked.clone().filter(|_| !self.text.is_empty()));
        let shape = move |_: Bounds<Pixels>, window: &mut Window, _: &mut gpui::App| {
            let style = window.text_style();
            let run = |len: usize, underline| TextRun { len, font: style.font(), color: color(tone), background_color: None, underline, strikethrough: None };
            let under = UnderlineStyle { color: Some(color(colors.accent)), thickness: px(1.0), wavy: false };
            let marked = marked.unwrap_or(0..0);
            let runs: Vec<TextRun> = [(marked.start, None), (marked.len(), Some(under)), (text.len() - marked.end, None)]
                .into_iter().filter(|part| part.0 > 0).map(|(len, under)| run(len, under)).collect();
            window.text_system().shape_line(text.into(), style.font_size.to_pixels(window.rem_size()), &runs, None)
        };
        let paint = move |bounds: Bounds<Pixels>, line: ShapedLine, window: &mut Window, cx: &mut gpui::App| {
            let focus = this.read(cx).focus.clone();
            window.handle_input(&focus, ElementInputHandler::new(bounds, this.clone()), cx);
            let at = |byte: usize| if tone == colors.muted { px(0.0) } else { line.x_for_index(byte) };
            let (from, to) = (at(selected.start.min(selected.end)), at(selected.start.max(selected.end)));
            if from != to {
                let mark = Bounds::new(bounds.origin + point(from, px(0.0)), size(to - from, bounds.size.height));
                window.paint_quad(fill(mark, color(colors.accent).opacity(0.25)));
            }
            _ = line.paint(bounds.origin, bounds.size.height, TextAlign::Left, None, window, cx);
            if focus.is_focused(window) {
                let caret = Bounds::new(bounds.origin + point(at(selected.end), px(2.0)), size(px(1.5), bounds.size.height - px(4.0)));
                window.paint_quad(fill(caret, color(colors.accent)));
            }
            this.update(cx, |field, _| field.line = Some((line, bounds)));
        };
        div().id("field").w_full().h(px(26.0)).overflow_hidden().cursor(gpui::CursorStyle::IBeam).track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .child(canvas(shape, paint).size_full())
    }
}
