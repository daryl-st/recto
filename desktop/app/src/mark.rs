//! The mark of what is chosen among a few things. There is one for all of
//! them, and it glides from the old choice to the new one.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Bounds, BoxShadow, Hsla, IntoElement, Pixels, Styled, Window, black, canvas, fill, point, px, quad, size, transparent_black};

use crate::motion::{MEDIUM, follow};

#[derive(Clone, Copy)]
pub enum Shape {
    /// A plate behind the choice.
    Plate,
    /// The same without a shadow.
    Flat,
    /// A line under it.
    Line,
    /// A ring around it.
    Ring,
    Dot,
}

/// Put `mark` first into what holds the choices, which has to be `relative`,
/// and `here` into the one that is chosen.
#[derive(Clone, Default)]
pub struct Track(Rc<Cell<Option<Bounds<Pixels>>>>);

impl Track {
    pub fn here(&self) -> impl IntoElement + use<> {
        let spot = self.0.clone();
        canvas(move |bounds, _, _| spot.set(Some(bounds)), |_, _, _, _| ()).absolute().inset_0()
    }

    pub fn mark(&self, key: &'static str, shape: Shape, tone: Hsla) -> impl IntoElement + use<> {
        let spot = self.0.clone();
        // Where things are is known before any of them is painted.
        canvas(|_, _, _| (), move |all, _, window, cx| {
            let Some(goal) = spot.take() else { return };
            let mut at = |part: usize, goal: Pixels| px(follow((key, part), goal.into(), MEDIUM, window, cx));
            let left = at(0, goal.left() - all.left());
            let top = at(1, goal.top() - all.top());
            let (wide, high) = (at(2, goal.size.width), at(3, goal.size.height));
            paint(Bounds::new(all.origin + point(left, top), size(wide, high)), shape, tone, window);
        })
        .absolute().inset_0()
    }
}

fn paint(at: Bounds<Pixels>, shape: Shape, tone: Hsla, window: &mut Window) {
    match shape {
        Shape::Plate | Shape::Flat => {
            if matches!(shape, Shape::Plate) {
                window.paint_drop_shadows(at, px(8.0).into(), &[BoxShadow::new(px(0.0), px(1.0), black().opacity(0.08)).blur_radius(px(3.0))]);
            }
            window.paint_quad(fill(at, tone).corner_radii(px(8.0)));
        }
        Shape::Line => window.paint_quad(fill(Bounds::new(point(at.left(), at.bottom() - px(1.5)), size(at.size.width, px(1.5))), tone).corner_radii(px(0.75))),
        Shape::Ring => {
            let around = at.dilate(px(2.0));
            window.paint_quad(quad(around, around.size.height / 2.0, transparent_black(), px(2.0), tone, Default::default()));
        }
        Shape::Dot => window.paint_quad(fill(at, tone).corner_radii(at.size.height / 2.0)),
    }
}
