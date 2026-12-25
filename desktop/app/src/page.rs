//! What the pages beside the desk have in common. Each begins in the color of
//! the room, and what it holds lies below on a sheet, as the shelf does.

use gpui::{Context, CursorStyle, Div, Render, SharedString, Stateful, Window, div, prelude::*, px, relative};

use crate::bar::{frame, left};
use crate::icons::sign;
use crate::mark::Track;
use crate::press::Button;
use crate::settings::FAMILIES;
use crate::theme::{Palette, color};

/// How wide what is on a page may be. The same everywhere, so that the left
/// edge stays where it is from page to page.
pub fn content(window: &Window) -> f32 {
    let width = f32::from(window.viewport_size().width) - frame(window) - left(window);
    (width - 2.0 * (width * 0.07).clamp(20.0, 96.0)).clamp(200.0, 1180.0).floor()
}

/// In the middle of the page.
pub fn centered(content: f32, inside: impl IntoElement) -> Div {
    div().w_full().flex().justify_center().child(div().w(px(content)).child(inside))
}

pub fn title(text: impl Into<SharedString>, content: f32) -> Div {
    div().font_family(FAMILIES[0].1).text_size(px(if content < 560.0 { 27.0 } else { 38.0 })).line_height(relative(1.2)).child(text.into())
}

/// The sheet that lies on the page.
pub fn sheet(colors: Palette, window: &Window) -> Div {
    div().w_full().bg(color(colors.paper)).rounded_t(px(16.0)).when(frame(window) > 0.0, |sheet| sheet.rounded_b(px(10.0)))
}

/// A word that can be clicked, underlined while it is chosen.
pub fn word(id: impl Into<SharedString>, name: &'static str, is_chosen: bool, colors: Palette) -> Stateful<Div> {
    let line = if is_chosen { color(colors.accent) } else { gpui::transparent_black() };
    bare_word(id, name, is_chosen, colors, div().border_b_1().border_color(line))
}

/// The same where one line glides under whichever is chosen.
pub fn marked_word(id: impl Into<SharedString>, name: &'static str, is_chosen: bool, track: &Track, colors: Palette) -> Stateful<Div> {
    bare_word(id, name, is_chosen, colors, div().relative().when(is_chosen, |word| word.child(track.here())))
}

fn bare_word(id: impl Into<SharedString>, name: &'static str, is_chosen: bool, colors: Palette, inside: Div) -> Stateful<Div> {
    div().id(id.into()).press(name, colors).aria_selected(is_chosen).px(px(6.0)).mx(px(-6.0)).h(px(36.0)).flex().items_center().text_size(px(14.0)).cursor(CursorStyle::PointingHand)
        .text_color(color(if is_chosen { colors.ink } else { colors.muted })).hover(|word| word.text_color(color(colors.ink)))
        .child(inside.pb(px(4.0)).child(name))
}

/// One of a few choices beside each other.
pub fn choice(id: impl Into<SharedString>, name: impl Into<SharedString>, icon: Option<&'static str>, is_chosen: bool, colors: Palette) -> Stateful<Div> {
    bare_choice(id, name, icon, is_chosen, colors).when(is_chosen, |choice| choice.bg(color(colors.paper)).shadow_sm())
}

/// The same where one plate glides behind whichever is chosen.
pub fn marked_choice(id: impl Into<SharedString>, name: impl Into<SharedString>, icon: Option<&'static str>, is_chosen: bool, track: &Track, colors: Palette) -> Stateful<Div> {
    bare_choice(id, name, icon, is_chosen, colors).when(is_chosen, |choice| choice.child(track.here()))
}

fn bare_choice(id: impl Into<SharedString>, name: impl Into<SharedString>, icon: Option<&'static str>, is_chosen: bool, colors: Palette) -> Stateful<Div> {
    let (id, name): (SharedString, SharedString) = (id.into(), name.into());
    let (ink, muted) = (color(colors.ink), color(colors.muted));
    div().id(id.clone()).press(name.clone(), colors).aria_selected(is_chosen).group(id.clone()).h(px(36.0)).px(px(12.0)).flex().items_center().justify_center().gap(px(8.0)).rounded(px(8.0)).text_size(px(13.0))
        .cursor(CursorStyle::PointingHand).text_color(if is_chosen { ink } else { muted })
        .when(!is_chosen, |choice| choice.hover(|choice| choice.text_color(ink).bg(color(colors.line).opacity(0.45))))
        .children(icon.map(|icon| sign(icon, 17.0, if is_chosen { color(colors.accent) } else { muted }, if is_chosen { color(colors.accent) } else { ink }, id)))
        .child(name)
}

struct Tip(SharedString, Palette);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().mt(px(6.0)).px(px(9.0)).py(px(5.0)).rounded(px(6.0)).bg(color(self.1.ink)).text_color(color(self.1.paper)).font_family(FAMILIES[1].1).text_size(px(12.0)).child(self.0.clone())
    }
}

/// Says something beside the pointer.
pub fn tip(says: impl Into<SharedString>, colors: Palette) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView + 'static {
    let says: SharedString = says.into();
    move |_, cx| cx.new(|_| Tip(says.clone(), colors)).into()
}

/// A sign that can be clicked, and says what it is for.
pub fn icon(id: impl Into<SharedString>, icon: &'static str, says: impl Into<SharedString>, is_chosen: bool, colors: Palette) -> Stateful<Div> {
    let (id, says): (SharedString, SharedString) = (id.into(), says.into());
    let (ink, muted) = (color(colors.ink), color(colors.muted));
    div().id(id.clone()).press(says.clone(), colors).aria_selected(is_chosen).group(id.clone()).size(px(34.0)).flex_none().flex().items_center().justify_center().rounded(px(8.0)).cursor(CursorStyle::PointingHand)
        .hover(|button| button.bg(color(colors.line).opacity(0.5))).when(is_chosen, |button| button.bg(color(colors.line).opacity(0.5)))
        .tooltip(tip(says, colors))
        .child(sign(icon, 18.0, if is_chosen { ink } else { muted }, ink, id))
}

/// Where something can be typed.
pub fn field(colors: Palette, inside: impl IntoElement) -> Div {
    div().h(px(36.0)).px(px(12.0)).flex().items_center().rounded(px(8.0)).bg(color(colors.paper)).text_size(px(14.0)).child(div().flex_1().min_w_0().child(inside))
}
