//! What makes a thing that can be clicked work without a mouse: a name for
//! screen readers, a stop for Tab, a ring while it has the keys, and Enter and
//! Space to press it.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use gpui::{App, Bounds, DispatchPhase, Div, EntityId, Hitbox, HitboxBehavior, Hsla, ListState, Pixels, Role, ScrollDelta, ScrollEvent, ScrollHandle, ScrollSource, SharedString, Stateful, Task, Window, canvas, div, point, prelude::*, px, quad, transparent_black};

use crate::motion::{Glide, SHORT};
use crate::theme::{Palette, color};

/// An element does not tell its children that it has the keys, but they do
/// inherit its text style. So this stands behind the text, and is not seen.
const HELD: Hsla = Hsla { h: 0.5, s: 0.0, l: 0.0, a: 0.0 };

thread_local! {
    /// Tab moved, and what it came to may be out of sight.
    static MOVED: Cell<bool> = const { Cell::new(false) };
    static HIDDEN: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
    /// What scrolls in this frame.
    static PLACES: RefCell<Vec<Place>> = const { RefCell::new(Vec::new()) };
    static ROLLING: RefCell<Option<Rolling>> = const { RefCell::new(None) };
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
            .active(|style| style.opacity(0.72))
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
            note(id, handle.bounds(), What::Page(handle.clone()), window);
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

#[derive(Clone)]
enum What {
    Page(ScrollHandle),
    List(ListState),
}

impl What {
    fn shift(&self, by: f32) {
        match self {
            What::Page(scroll) => {
                let offset = scroll.offset();
                scroll.set_offset(point(offset.x, (offset.y - px(by)).clamp(-scroll.max_offset().y, px(0.0))));
            }
            What::List(list) => list.scroll_by(px(by)),
        }
    }
}

#[derive(Clone)]
struct Place {
    id: &'static str,
    view: EntityId,
    hitbox: Hitbox,
    what: What,
}

/// What rolls after the wheel or the fingers.
struct Rolling {
    id: &'static str,
    view: EntityId,
    what: What,
    glide: Glide,
    moved: f32,
    /// A frame is asked for.
    runs: bool,
    pace: Pace,
    lets_go: Option<Task<()>>,
}

fn note(id: &'static str, bounds: Bounds<Pixels>, what: What, window: &mut Window) {
    let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
    let view = window.current_view();
    PLACES.with_borrow_mut(|places| places.push(Place { id, view, hitbox, what }));
}

/// Put over a list, which then rolls as pages do.
pub fn rolls(id: &'static str, list: &ListState) -> impl IntoElement + use<> {
    let list = list.clone();
    canvas(move |bounds, window, _| note(id, bounds, What::List(list), window), |_, _, _, _| ()).absolute().inset_0()
}

/// How fast fingers on a touchpad are. The desktop does not say when they
/// leave it, so a moment without news after a quick stroke counts as that.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    speed: f32,
    last: Instant,
}

/// No news for this long means that the fingers left.
pub const LEFT: Duration = Duration::from_millis(38);

impl Default for Pace {
    fn default() -> Self {
        Self { speed: 0.0, last: Instant::now() }
    }
}

impl Pace {
    pub fn moved(&mut self, by: f32, now: Instant) {
        let passed = now.saturating_duration_since(self.last).as_secs_f32();
        let speed = by / passed.clamp(0.004, 0.1);
        // Fingers that rested in between have no speed left.
        self.speed = if passed > 0.1 { 0.0 } else { self.speed * 0.6 + speed * 0.4 };
        self.last = now;
    }

    /// The speed to go on with, if it was a stroke and not a careful move.
    pub fn release(&mut self) -> Option<f32> {
        let speed = std::mem::take(&mut self.speed).clamp(-7000.0, 7000.0);
        (speed.abs() > 260.0).then_some(speed)
    }
}

/// Listens before all that scrolls does. A notch of the wheel is a glide
/// instead of a jump, and what fingers pushed rolls on. Once in every frame,
/// while painting.
pub fn listen(window: &mut Window) {
    let places = PLACES.take();
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || cx.reduce_motion() || event.source == ScrollSource::Touch || event.modifiers.modified() {
            return;
        }
        let Some(place) = places.iter().rev().find(|place| place.hitbox.should_handle_scroll(window)) else { return };
        match event.delta {
            ScrollDelta::Lines(lines) if lines.y != 0.0 => {
                cx.stop_propagation();
                with(place, |rolling| rolling.glide.push(-lines.y * 28.0, SHORT, true));
                run(window, cx);
            }
            ScrollDelta::Pixels(delta) if delta.y != px(0.0) => {
                let wait = window.spawn(cx, async move |cx| {
                    cx.background_executor().timer(LEFT).await;
                    _ = cx.update(|window, cx| {
                        let goes = ROLLING.with_borrow_mut(|rolling| {
                            rolling.as_mut().and_then(|rolling| rolling.pace.release().map(|speed| rolling.glide.roll(speed))).is_some()
                        });
                        if goes {
                            run(window, cx);
                        }
                    });
                });
                with(place, |rolling| {
                    // The page itself follows the fingers.
                    (rolling.glide, rolling.moved) = (Glide::still(0.0), 0.0);
                    rolling.pace.moved(-f32::from(delta.y), Instant::now());
                    rolling.lets_go = Some(wait);
                });
            }
            _ => {}
        }
    });
}

fn with(place: &Place, change: impl FnOnce(&mut Rolling)) {
    ROLLING.with_borrow_mut(|rolling| {
        let runs = rolling.as_ref().is_some_and(|rolling| rolling.runs);
        if rolling.as_ref().is_none_or(|rolling| (rolling.id, rolling.view) != (place.id, place.view)) {
            *rolling = Some(Rolling { id: place.id, view: place.view, what: place.what.clone(), glide: Glide::still(0.0), moved: 0.0, runs, pace: Pace::default(), lets_go: None });
        }
        if let Some(rolling) = rolling {
            change(rolling);
        }
    });
}

/// Whatever rolls stops, as another page comes.
pub fn rest() {
    ROLLING.with_borrow_mut(|rolling| {
        if let Some(rolling) = rolling {
            (rolling.glide, rolling.moved, rolling.lets_go) = (Glide::still(0.0), 0.0, None);
        }
    });
}

fn run(window: &mut Window, _: &mut App) {
    ROLLING.with_borrow_mut(|rolling| {
        if let Some(rolling) = rolling.as_mut().filter(|rolling| !rolling.runs) {
            rolling.runs = true;
            window.on_next_frame(step);
        }
    });
}

fn step(window: &mut Window, cx: &mut App) {
    ROLLING.with_borrow_mut(|rolling| {
        let Some(rolling) = rolling else { return };
        let now = Instant::now();
        let at = rolling.glide.at(now);
        rolling.what.shift(at - rolling.moved);
        rolling.moved = at;
        cx.notify(rolling.view);
        rolling.runs = !rolling.glide.is_done(now);
        if rolling.runs {
            window.on_next_frame(step);
        } else {
            (rolling.glide, rolling.moved) = (Glide::still(0.0), 0.0);
        }
    });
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
    use super::*;

    #[test]
    fn a_stroke_rolls_on_and_a_careful_move_does_not() {
        let start = Instant::now();
        let after = |by: f32, count: u32| {
            let mut pace = Pace { speed: 0.0, last: start };
            (1..=count).for_each(|event| pace.moved(by, start + Duration::from_millis(8) * event));
            pace
        };
        assert!(after(12.0, 8).release().is_some_and(|speed| (1000.0..1600.0).contains(&speed)));
        assert!(after(1.0, 8).release().is_none());
        // Rested before they left.
        let mut rested = after(12.0, 8);
        rested.moved(1.0, start + Duration::from_millis(400));
        assert!(rested.release().is_none());
    }

    #[test]
    fn only_what_is_out_of_sight_moves() {
        assert_eq!(shift(20.0, 40.0, 0.0, 100.0), 0.0);
        assert_eq!(shift(-30.0, -10.0, 0.0, 100.0), 30.0);
        assert_eq!(shift(90.0, 130.0, 0.0, 100.0), -30.0);
        // Too tall for the view: its beginning counts.
        assert_eq!(shift(10.0, 300.0, 0.0, 100.0), -10.0);
    }
}
