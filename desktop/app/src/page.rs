//! What the pages beside the desk have in common. Each begins in the color of
//! the room, and what it holds lies below on a sheet, as the shelf does.

use gpui::{CursorStyle, Div, SharedString, Stateful, Window, div, prelude::*, px, relative};

use crate::bar::{frame, left};
use crate::press::Button;
use crate::settings::FAMILIES;
use crate::theme::{Palette, color};

/// Lines longer than this are hard to follow.
pub const LINE: f32 = 760.0;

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
    div().id(id.into()).press(name, colors).aria_selected(is_chosen).px(px(6.0)).mx(px(-6.0)).h(px(36.0)).flex().items_center().text_size(px(14.0)).cursor(CursorStyle::PointingHand)
        .text_color(color(if is_chosen { colors.ink } else { colors.muted })).hover(|word| word.text_color(color(colors.ink)))
        .child(div().pb(px(3.0)).border_b_1().border_color(if is_chosen { color(colors.accent) } else { gpui::transparent_black() }).child(name))
}

/// What several choices lie on, of which one is made.
pub fn track(colors: Palette) -> Div {
    div().h(px(36.0)).p(px(3.0)).flex().rounded(px(8.0)).bg(color(colors.line).opacity(0.5))
}

/// One of them. The chosen one is a piece of paper, as in the rail.
pub fn choice(id: impl Into<SharedString>, name: &'static str, is_chosen: bool, colors: Palette) -> Stateful<Div> {
    div().id(id.into()).press(name, colors).aria_selected(is_chosen).flex_1().h_full().px(px(8.0)).flex().items_center().justify_center().rounded(px(6.0)).text_size(px(13.0))
        .cursor(CursorStyle::PointingHand).text_color(color(if is_chosen { colors.ink } else { colors.muted })).hover(|choice| choice.text_color(color(colors.ink)))
        .when(is_chosen, |choice| choice.bg(color(colors.paper)).shadow_sm()).child(name)
}

/// Where something can be typed.
pub fn field(colors: Palette, inside: impl IntoElement) -> Div {
    div().h(px(36.0)).px(px(12.0)).flex().items_center().rounded(px(8.0)).bg(color(colors.paper)).text_size(px(14.0)).child(div().flex_1().min_w_0().child(inside))
}
