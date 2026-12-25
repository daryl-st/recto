//! A book that is opened grows out of its cover, and goes back into it when
//! it is left. This is what is seen between the two.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{Bounds, BoxShadow, ContentMask, IntoElement, ParentElement, Pixels, RenderImage, Styled, black, canvas, div, fill, point, px, size};

use crate::theme::{Palette, color};

/// Where each cover stands on the desk, as it was last drawn.
pub type Spots = Rc<RefCell<HashMap<i64, Bounds<Pixels>>>>;

pub struct Bloom {
    pub book: i64,
    pub picture: Option<Arc<RenderImage>>,
    pub spots: Spots,
    /// The desk is gone once the book opens, but not where the cover was.
    pub from: Option<Bounds<Pixels>>,
}

fn between(from: Bounds<Pixels>, to: Bounds<Pixels>, part: f32) -> Bounds<Pixels> {
    let mix = |from: Pixels, to: Pixels| from + (to - from) * part;
    Bounds::new(
        point(mix(from.left(), to.left()), mix(from.top(), to.top())),
        size(mix(from.size.width, to.size.width), mix(from.size.height, to.size.height)),
    )
}

/// As large as it has to be to leave nothing of the frame empty.
fn filling(frame: Bounds<Pixels>, wide: f32, high: f32) -> Bounds<Pixels> {
    let by = (f32::from(frame.size.width) / wide.max(1.0)).max(f32::from(frame.size.height) / high.max(1.0));
    Bounds::centered_at(frame.center(), size(px(wide * by), px(high * by)))
}

/// From 0 to 1 between two moments of a movement.
pub fn during(part: f32, from: f32, to: f32) -> f32 {
    ((part - from) / (to - from)).clamp(0.0, 1.0)
}

impl Bloom {
    /// `part` is how much of the way is done, and `sheet` where the page lies.
    pub fn show(&self, part: f32, sheet: Bounds<Pixels>, colors: Palette) -> impl IntoElement + use<> {
        // 0 is the cover, 1 the page.
        let opens = self.from.is_some();
        // It lies exactly on its cover a moment before that takes its place.
        let open = if opens { part } else { 1.0 - during(part, 0.0, 0.985) };
        let (book, spots, from) = (self.book, self.spots.clone(), self.from);
        let at = move || from.or_else(|| spots.borrow().get(&book).copied()).map(|cover| between(cover, sheet, open));
        let whole = if opens { 1.0 - during(part, 0.55, 1.0) } else { 1.0 };
        let round = px(4.0 + 6.0 * open);
        let paper = {
            let at = at.clone();
            canvas(|_, _, _| (), move |_, _, window, _| {
                let Some(at) = at() else { return };
                window.paint_drop_shadows(at, round.into(), &[BoxShadow::new(px(0.0), px(12.0), black().opacity(0.22 * (1.0 - open))).blur_radius(px(36.0))]);
                window.paint_quad(fill(at, color(colors.paper)).corner_radii(round));
            })
        };
        let picture = self.picture.clone().map(|picture| {
            let shown = if opens { 1.0 - during(part, 0.1, 0.65) } else { during(part, 0.2, 0.75) };
            let image = canvas(|_, _, _| (), move |_, _, window, _| {
                let Some(at) = at() else { return };
                let real = picture.size(0);
                let all = filling(at, real.width.0 as f32, real.height.0 as f32);
                window.with_content_mask(Some(ContentMask { bounds: at }), |window| {
                    _ = window.paint_image(all, all, Default::default(), picture.clone(), 0, false);
                });
                if colors.dark {
                    window.paint_quad(fill(at, black().opacity(0.18)));
                }
            });
            div().absolute().inset_0().opacity(shown).child(image.size_full())
        });
        div().absolute().inset_0().opacity(whole).child(paper.absolute().inset_0()).children(picture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_from_the_cover_to_the_page() {
        let cover = Bounds::new(point(px(10.0), px(20.0)), size(px(100.0), px(150.0)));
        let page = Bounds::new(point(px(0.0), px(0.0)), size(px(1000.0), px(700.0)));
        assert_eq!(between(cover, page, 0.0), cover);
        assert_eq!(between(cover, page, 1.0), page);
        assert_eq!(between(cover, page, 0.5).size.width, px(550.0));
    }

    #[test]
    fn a_picture_fills_its_frame_and_keeps_its_shape() {
        let frame = Bounds::new(point(px(0.0), px(0.0)), size(px(300.0), px(100.0)));
        let all = filling(frame, 100.0, 200.0);
        assert_eq!((all.size.width, all.size.height), (px(300.0), px(600.0)));
        assert_eq!(all.center(), frame.center());
    }

    #[test]
    fn parts_of_a_movement_begin_and_end() {
        assert_eq!((during(0.1, 0.25, 0.75), during(0.5, 0.25, 0.75), during(0.9, 0.25, 0.75)), (0.0, 0.5, 1.0));
    }
}
