//! The page with every shortcut. Touching a key and pressing another one
//! changes it.

use gpui::{Role, ScrollHandle, Context, CursorStyle, Entity, EventEmitter, FocusHandle, KeyDownEvent, MouseButton, Render, SharedString, Stateful, Window, div, prelude::*, px, relative};

use crate::bar::{frame, left, top};
use crate::keys::{Command, Group, name, of, shown};
use crate::reader::Reader;
use crate::settings::FAMILIES;
use crate::press::{Button, scroller};
use crate::theme::{Palette, color, palette};

pub struct Done;

pub struct Shortcuts {
    pub focus: FocusHandle,
    reader: Entity<Reader>,
    /// The key that waits to be pressed: of which command, and which one.
    waiting: Option<(Command, usize)>,
    /// What a key meant before it was given away.
    said: Option<String>,
    scroll: ScrollHandle,
}

impl EventEmitter<Done> for Shortcuts {}

impl Shortcuts {
    pub fn new(reader: Entity<Reader>, cx: &mut Context<Self>) -> Self {
        Self { focus: cx.focus_handle(), reader, waiting: None, said: None, scroll: ScrollHandle::new() }
    }

    pub fn come(&mut self, cx: &mut Context<Self>) {
        (self.waiting, self.said) = (None, None);
        cx.notify();
    }

    /// The next key is meant for a command, whatever it does otherwise.
    pub fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let is_escape = event.keystroke.key == "escape";
        if let Some((command, at)) = self.waiting {
            // Ctrl alone is the beginning of something.
            if event.keystroke.is_modifier_key() {
                return;
            }
            self.waiting = None;
            if !is_escape {
                let key = name(&event.keystroke);
                let loser = self.reader.update(cx, |reader, cx| {
                    let mut loser = None;
                    reader.change(cx, |settings| loser = settings.keys.give(command, at, key.clone()));
                    loser
                });
                self.said = loser.map(|loser| format!("{} was “{loser}” before.", shown(&key)));
            }
        } else if is_escape || event.keystroke.key == "backspace" {
            cx.emit(Done);
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn change(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut crate::keys::Keys)) {
        (self.waiting, self.said) = (None, None);
        self.reader.update(cx, |reader, cx| reader.change(cx, |settings| change(&mut settings.keys)));
        cx.notify();
    }

    fn row(&self, command: Command, name: &'static str, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let keys = &self.reader.read(cx).settings.keys;
        let (has, is_changed) = (keys.get(command), keys.is_changed(command));
        let id = |what: &str, at: usize| SharedString::from(format!("{command:?} {what} {at}"));
        let small = |id: SharedString, sign: &'static str| -> Stateful<gpui::Div> {
            div().id(id).press(format!("{}, {name}", if sign == "+" { "Add a key" } else { sign }), colors).h(px(28.0)).min_w(px(24.0)).px(px(5.0)).rounded(px(6.0)).flex().items_center().justify_center().text_size(px(13.0)).cursor(CursorStyle::PointingHand)
                .text_color(color(colors.muted)).hover(|sign| sign.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.6))).child(sign)
        };
        let mut caps = div().flex().flex_wrap().justify_end().items_center().gap(px(6.0));
        for at in 0..=has.len() {
            let is_waiting = self.waiting == Some((command, at));
            let Some(text) = has.get(at).map(|key| shown(key)).or_else(|| is_waiting.then(String::new)) else { continue };
            caps = caps.child(
                div().id(id("key", at)).press(format!("{name}, {}", if is_waiting { "press a key" } else { &text }), colors).h(px(28.0)).min_w(px(30.0)).px(px(9.0)).rounded(px(6.0)).border_1().flex().items_center().justify_center().text_size(px(13.0))
                    .cursor(CursorStyle::PointingHand).border_color(color(if is_waiting { colors.accent } else { colors.line }))
                    .when(is_waiting, |cap| cap.text_color(color(colors.accent)))
                    .when(!is_waiting, |cap| cap.bg(color(colors.surface)).hover(|cap| cap.border_color(color(colors.muted))))
                    .child(if is_waiting { "Press a key".to_owned() } else { text })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        (this.waiting, this.said) = (if is_waiting { None } else { Some((command, at)) }, None);
                        cx.notify();
                    })),
            );
            if is_waiting && at < has.len() {
                caps = caps.child(small(id("remove", at), "Remove").on_click(cx.listener(move |this, _, _, cx| this.change(cx, |keys| keys.take(command, at)))));
            }
        }
        if self.waiting.is_none_or(|(waiting, _)| waiting != command) {
            let next = has.len();
            caps = caps
                .when(is_changed, |caps| caps.child(small(id("reset", 0), "Reset").on_click(cx.listener(move |this, _, _, cx| this.change(cx, |keys| keys.reset(command))))))
                .child(small(id("more", 0), "+").on_click(cx.listener(move |this, _, _, cx| {
                    (this.waiting, this.said) = (Some((command, next)), None);
                    cx.notify();
                })));
        }
        div().min_h(px(40.0)).py(px(5.0)).flex().items_center().gap(px(16.0)).border_b_1().border_color(color(colors.line).opacity(0.6))
            .child(div().flex_1().min_w(px(110.0)).text_size(px(14.0)).when(has.is_empty(), |name| name.text_color(color(colors.muted))).child(name))
            .child(caps.max_w(relative(0.62)))
    }

    fn group(&self, group: Group, title: &'static str, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let mut rows = div().child(div().mb(px(8.0)).font_family(FAMILIES[0].1).text_size(px(20.0)).child(title));
        for (command, name) in of(group) {
            rows = rows.child(self.row(command, name, colors, cx));
        }
        rows
    }
}

impl Render for Shortcuts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = &self.reader.read(cx).settings;
        let (colors, is_usual) = (palette(&settings.theme, window.appearance()), settings.keys.is_usual());
        let frame = frame(window);
        let width = f32::from(window.viewport_size().width) - frame - left(window);
        let content = (width - 2.0 * (width * 0.07).clamp(20.0, 96.0)).clamp(200.0, 1120.0).floor();
        let is_wide = content >= 860.0;
        let word = |id: &'static str| -> Stateful<gpui::Div> {
            div().id(id).press(id, colors).px(px(6.0)).mx(px(-6.0)).h(px(36.0)).flex().items_center().text_size(px(14.0)).cursor(CursorStyle::PointingHand).text_color(color(colors.muted))
                .hover(|word| word.text_color(color(colors.ink))).child(id)
        };
        let column = |cx: &mut Context<Self>, some: &[(Group, &'static str)]| {
            some.iter().fold(div().min_w_0().flex().flex_col().gap(px(38.0)), |column, &(group, title)| column.child(self.group(group, title, colors, cx)))
        };
        let first = column(cx, &Group::ALL[..1]);
        let second = column(cx, &Group::ALL[1..]);
        let said = self.said.clone().unwrap_or_else(|| "Click a key to change it. Esc always leads back.".into());
        let page = div().w(px(content)).pt(px(34.0)).pb(px(64.0))
            .child(
                div().flex().justify_end().gap(px(24.0))
                    .when(!is_usual, |head| head.child(word("Reset all").on_click(cx.listener(|this, _, _, cx| this.change(cx, |keys| *keys = Default::default())))))
                    .child(word("Close").on_click(cx.listener(|_, _, _, cx| cx.emit(Done)))),
            )
            .child(div().mt(px(6.0)).font_family(FAMILIES[0].1).text_size(px(34.0)).line_height(relative(1.2)).child("Keyboard"))
            .child(div().mt(px(8.0)).text_size(px(14.0)).text_color(color(if self.said.is_some() { colors.accent } else { colors.muted })).child(said))
            .child(
                div().mt(px(34.0)).flex().gap(px(if is_wide { 72.0 } else { 38.0 })).when(!is_wide, |both| both.flex_col())
                    .child(if is_wide { first.flex_1() } else { first }).child(if is_wide { second.flex_1() } else { second }),
            );
        div().size_full().p(px(frame)).pl(px(left(window))).pt(px(top(window))).track_focus(&self.focus).id("shortcuts-page").role(Role::Group).aria_label("Keyboard shortcuts").on_key_down(cx.listener(Self::key)).child(
            scroller("shortcuts", &self.scroll).size_full().bg(color(colors.paper))
                .when(frame > 0.0, |sheet| sheet.rounded(px(10.0)).shadow_sm())
                .on_mouse_down(MouseButton::Navigate(gpui::NavigationDirection::Back), cx.listener(|_, _, _, cx| cx.emit(Done)))
                .child(div().w_full().flex().justify_center().child(page)),
        )
    }
}
