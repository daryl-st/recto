//! What makes a thing that can be clicked work without a mouse: a name for
//! screen readers, a stop for Tab, a ring while it has the keys, and Enter and
//! Space to press it.

use std::cell::Cell;

use gpui::{Bounds, Div, Hsla, Pixels, Role, ScrollHandle, SharedString, Stateful, Window, canvas, div, point, prelude::*, px, quad, transparent_black};

use crate::theme::{Palette, color};

/// An element does not tell its children that it has the keys, but they do
/// inherit its text style. So this stands behind the text, and is not seen.
const HELD: Hsla = Hsla { h: 0.5, s: 0.0, l: 0.0, a: 0.0 };

thread_local! {
    /// Tab moved, and what it came to may be out of sight.
    static MOVED: Cell<bool> = const { Cell::new(false) };
    static HIDDEN: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
}

/// Brings what has the keys in the next frame into sight.
pub fn follow() {
    MOVED.set(true);
}

fn is_held(window: &Window) -> bool {
    window.text_style().background_color == Some(HELD)
}

pub trait Button {
    fn press(self, name: impl Into<SharedString>, colors: Palette) -> Self;
}

impl Button for Stateful<Div> {
    fn press(self, name: impl Into<SharedString>, colors: Palette) -> Self {
        let ring = color(colors.accent);
        let seen = |bounds: Bounds<Pixels>, window: &mut Window, _: &mut gpui::App| {
            if is_held(window) && MOVED.take() {
                // A list listens to the one, a scroller to the other.
                window.request_autoscroll(bounds.dilate(px(12.0)));
                HIDDEN.set(Some(bounds.dilate(px(12.0))));
            }
        };
        let paint = move |bounds: Bounds<Pixels>, _: (), window: &mut Window, _: &mut gpui::App| {
            if is_held(window) {
                window.paint_quad(quad(bounds.dilate(px(1.0)), px(8.0), transparent_black(), px(2.0), ring, Default::default()));
            }
        };
        self.role(Role::Button).aria_label(name).tab_index(0)
            // One inside another does not take over its style.
            .text_bg(transparent_black()).focus_visible(|style| style.text_bg(HELD))
            .on_key_down(|event, window, cx| {
                let stroke = &event.keystroke;
                if matches!(stroke.key.as_str(), "enter" | "space") && !stroke.modifiers.modified() && !window.default_prevented() {
                    // It is pressed when the key is let go; nothing else is meant.
                    cx.stop_propagation();
                }
            })
            .child(canvas(seen, paint).absolute().inset_0())
    }
}

/// Something that scrolls, and follows Tab.
pub fn scroller(id: &'static str, scroll: &ScrollHandle) -> Stateful<Div> {
    let handle = scroll.clone();
    div()
        .on_children_prepainted(move |_, window, _| {
            let Some(wanted) = HIDDEN.take() else { return };
            let view = handle.bounds();
            let by = shift(wanted.top().into(), wanted.bottom().into(), view.top().into(), view.bottom().into());
            if by != 0.0 {
                let offset = handle.offset();
                handle.set_offset(point(offset.x, (offset.y + px(by)).clamp(-handle.max_offset().y, px(0.0))));
                window.request_animation_frame();
            }
        })
        .id(id).overflow_y_scroll().track_scroll(scroll)
}

/// How far what is from `top` to `bottom` has to move to be in view.
fn shift(top: f32, bottom: f32, view_top: f32, view_bottom: f32) -> f32 {
    if top < view_top || bottom - top > view_bottom - view_top {
        view_top - top
    } else {
        (view_bottom - bottom).min(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::shift;

    #[test]
    fn only_what_is_out_of_sight_moves() {
        assert_eq!(shift(20.0, 40.0, 0.0, 100.0), 0.0);
        assert_eq!(shift(-30.0, -10.0, 0.0, 100.0), 30.0);
        assert_eq!(shift(90.0, 130.0, 0.0, 100.0), -30.0);
        // Too tall for the view: its beginning counts.
        assert_eq!(shift(10.0, 300.0, 0.0, 100.0), -10.0);
    }
}
