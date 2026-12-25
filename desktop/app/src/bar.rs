//! The window's own bar and edges, for desktops such as GNOME that leave
//! them to the app. Everywhere else the desktop draws them, or, where windows
//! are tiled, nobody does.

use std::sync::LazyLock;

use gpui::{Role, App, CursorStyle, Decorations, Div, MouseButton, ResizeEdge, Stateful, Tiling, Window, WindowButton, WindowButtonLayout, div, prelude::*, px};

use crate::reader::FRAME;
use crate::theme::{Palette, color};

/// How high it is, in place of the frame above the sheet.
const BAR: f32 = 34.0;
/// This close to the edge, the pointer resizes the window.
const GRIP: f32 = 5.0;
const CORNER: f32 = 14.0;
pub const ROUND: f32 = 12.0;
/// How wide the rail is.
pub const RAIL: f32 = 292.0;
/// How wide the look of the text is, at the other side.
pub const LOOK: f32 = 324.0;

/// These leave it to the app too, but their windows are moved and closed with
/// keys, and a bar would only take room.
const TILING: [&str; 6] = ["niri", "hyprland", "sway", "river", "i3", "qtile"];

fn tiles(desktop: &str) -> bool {
    desktop.split(':').any(|name| TILING.iter().any(|tiling| name.eq_ignore_ascii_case(tiling)))
}

/// Which sides of the window touch something, if the window needs a bar.
pub fn needed(window: &Window) -> Option<Tiling> {
    static TILES: LazyLock<bool> = LazyLock::new(|| tiles(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()));
    match window.window_decorations() {
        Decorations::Client { tiling } if !*TILES && !window.is_fullscreen() => Some(tiling),
        _ => None,
    }
}

/// Around the sheet, at its sides and below.
pub fn frame(window: &Window) -> f32 {
    if window.is_fullscreen() { 0.0 } else { FRAME }
}

thread_local! {
    static DOCKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LOOKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FLOWS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static OUT: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// Whether the rail stands beside the sheet, rather than over it.
pub fn is_docked() -> bool {
    DOCKED.get()
}

/// `out` is how much of the rail is to be seen, from 0 to 1. While it slides,
/// a page of a book keeps its full width and is only pushed aside, so that its
/// text is not laid out again for every frame. All else `flows` to its new width.
pub fn dock(is_docked: bool, out: f32, flows: bool) {
    FLOWS.set(flows);
    DOCKED.set(is_docked);
    OUT.set(out);
}

pub fn out() -> f32 {
    OUT.get()
}

/// How far the sheet is pushed aside.
pub fn pushed(window: &Window) -> f32 {
    if is_docked() || FLOWS.get() { 0.0 } else { out() * (RAIL - frame(window)) }
}

/// Where the sheet begins.
pub fn left(window: &Window) -> f32 {
    match is_docked() {
        true => RAIL,
        false if FLOWS.get() => frame(window) + out() * (RAIL - frame(window)),
        false => frame(window),
    }
}

/// Whether the look of the text stands at the right of the sheet.
pub fn looks() -> bool {
    LOOKS.get()
}

pub fn keep_look(is_docked: bool) {
    LOOKS.set(is_docked);
}

/// What is taken from the sheet at its right.
pub fn right(window: &Window) -> f32 {
    if looks() { LOOK } else { frame(window) }
}

/// Above the sheet.
pub fn top(window: &Window) -> f32 {
    if needed(window).is_some() { BAR } else { frame(window) }
}

fn button(button: WindowButton, colors: Palette) -> Stateful<Div> {
    let sign = match button {
        WindowButton::Minimize => div().w(px(10.0)).h(px(1.0)).bg(color(colors.muted)),
        WindowButton::Maximize => div().size(px(9.0)).rounded(px(2.0)).border_1().border_color(color(colors.muted)),
        WindowButton::Close => div().text_size(px(17.0)).line_height(px(17.0)).text_color(color(colors.muted)).child("×"),
    };
    div().id(button.id()).role(Role::Button).aria_label(match button { WindowButton::Minimize => "Minimize", WindowButton::Maximize => "Maximize", WindowButton::Close => "Close" }).size(px(26.0)).rounded_full().flex().items_center().justify_center().hover(|button| button.bg(color(colors.line)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, _| match button {
            WindowButton::Minimize => window.minimize_window(),
            WindowButton::Maximize => window.zoom_window(),
            WindowButton::Close => window.remove_window(),
        })
        .child(sign)
}

pub fn bar(colors: Palette, window: &Window, cx: &App) -> Stateful<Div> {
    let layout = cx.button_layout().unwrap_or_else(WindowButtonLayout::linux_default);
    let can = window.window_controls();
    let side = |buttons: &[Option<WindowButton>]| {
        div().flex().gap(px(4.0)).children(buttons.iter().flatten().filter(|button| match button {
            WindowButton::Minimize => can.minimize,
            WindowButton::Maximize => can.maximize,
            WindowButton::Close => true,
        }).map(|&which| button(which, colors)))
    };
    div().id("bar").absolute().top_0().left_0().right_0().h(px(BAR)).px(px(FRAME)).flex().items_center().justify_between()
        .on_mouse_move(|event, window, _| {
            if event.pressed_button == Some(MouseButton::Left) {
                window.start_window_move();
            }
        })
        .on_click(|event, window, _| {
            if event.click_count() == 2 {
                window.zoom_window();
            }
        })
        .on_mouse_down(MouseButton::Right, |event, window, _| window.show_window_menu(event.position))
        .child(side(&layout.left)).child(side(&layout.right))
}

/// The edges and corners that resize the window.
pub fn edges(tiling: Tiling) -> Vec<Stateful<Div>> {
    let (top, left, right, bottom) = (!tiling.top, !tiling.left, !tiling.right, !tiling.bottom);
    let (long, short) = (px(GRIP), px(CORNER));
    let edge = |name: &'static str, edge: ResizeEdge, cursor: CursorStyle| {
        div().id(name).absolute().cursor(cursor).on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.start_window_resize(edge);
            cx.stop_propagation();
        })
    };
    let corner = |name, which, cursor| edge(name, which, cursor).size(short);
    [
        top.then(|| edge("top", ResizeEdge::Top, CursorStyle::ResizeUpDown).top_0().left_0().right_0().h(long)),
        bottom.then(|| edge("bottom", ResizeEdge::Bottom, CursorStyle::ResizeUpDown).bottom_0().left_0().right_0().h(long)),
        left.then(|| edge("left", ResizeEdge::Left, CursorStyle::ResizeLeftRight).top_0().bottom_0().left_0().w(long)),
        right.then(|| edge("right", ResizeEdge::Right, CursorStyle::ResizeLeftRight).top_0().bottom_0().right_0().w(long)),
        (top && left).then(|| corner("top left", ResizeEdge::TopLeft, CursorStyle::ResizeUpLeftDownRight).top_0().left_0().size(long * 2.0)),
        (top && right).then(|| corner("top right", ResizeEdge::TopRight, CursorStyle::ResizeUpRightDownLeft).top_0().right_0().size(long * 2.0)),
        (bottom && left).then(|| corner("bottom left", ResizeEdge::BottomLeft, CursorStyle::ResizeUpRightDownLeft).bottom_0().left_0()),
        (bottom && right).then(|| corner("bottom right", ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight).bottom_0().right_0()),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::tiles;

    #[test]
    fn tiling_desktops_are_known_by_name() {
        assert!(tiles("niri") && tiles("Hyprland") && tiles("sway:wlroots"));
        assert!(!tiles("GNOME") && !tiles("ubuntu:GNOME") && !tiles("KDE") && !tiles(""));
    }
}
