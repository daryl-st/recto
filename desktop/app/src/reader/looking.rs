//! One picture of a book, as large as the sheet. The wheel enlarges it
//! further, and a click puts it back on its page.

use gpui::{Bounds, Pixels, RenderImage, canvas, size};

use crate::motion::LONG;
use crate::plates::{self, Room as Part};

use super::*;

const MOST: f32 = 8.0;

pub(super) struct Large {
    path: Arc<str>,
    alt: String,
    /// Where it is on the page, from the corner of the sheet.
    from: [f32; 4],
    /// The one on the page, until a sharper one is there.
    picture: Option<Arc<RenderImage>>,
    is_sharp: bool,
    seen: Glide,
    zoom: f32,
    corner: (f32, f32),
}

impl Large {
    fn room(width: f32, height: f32) -> Part {
        [24.0, 24.0, (width - 48.0).max(40.0), (height - 48.0).max(40.0)]
    }

    fn place(&mut self, room: Part) -> [f32; 4] {
        let shape = [(self.from[2].max(1.0), self.from[3].max(1.0))];
        let plate = plates::arrange(0, &shape, 0.0, room, self.zoom, &mut self.corner, false)[0];
        [plate.left, plate.top, plate.width, plate.height]
    }
}

impl Reader {
    /// The picture at a point of the sheet: which one, and where it is.
    fn picture_at(&self, x: f32, y: f32) -> Option<(recto_typeset::Picture, [f32; 4])> {
        let shown = self.shown.as_ref().filter(|_| self.fixed.is_none())?;
        self.pieces(shown, false).iter().find_map(|piece| {
            piece.page().pictures.iter().find_map(|picture| {
                let (left, top) = (piece.left + picture.x, piece.top + picture.y);
                let is_in = (left..left + picture.width).contains(&x) && (top..top + picture.height).contains(&y);
                // An ornament between two parts is not worth a look.
                (is_in && picture.width.max(picture.height) > 48.0).then(|| (picture.clone(), [left, top, picture.width, picture.height]))
            })
        })
    }

    pub(super) fn is_on_picture(&self, x: f32, y: f32) -> bool {
        self.picture_at(x, y).is_some()
    }

    pub(super) fn enlarge(&mut self, x: f32, y: f32, window: &Window, cx: &mut Context<Self>) -> bool {
        let Some((picture, from)) = self.picture_at(x, y) else { return false };
        let wide = (f32::from(window.viewport_size().width) * window.scale_factor() * 2.0).min(4096.0);
        _ = self.asks.send(Ask::Enlarge(picture.path.clone(), wide as u32, self.printed_on));
        let known = self.pictures.get(&picture.path).cloned().flatten();
        let mut seen = Glide::still(0.0);
        seen.glide(1.0, LONG, !cx.reduce_motion());
        self.large = Some(Large { path: picture.path, alt: picture.alt, from, picture: known, is_sharp: false, seen, zoom: 1.0, corner: (0.0, 0.0) });
        cx.notify();
        true
    }

    pub(super) fn large_came(&mut self, path: &str, picture: Option<Arc<RenderImage>>, window: &mut Window) {
        let Some(picture) = picture else { return };
        match &mut self.large {
            Some(large) if &*large.path == path => {
                if large.is_sharp && let Some(old) = large.picture.replace(picture.clone()) {
                    _ = window.drop_image(old);
                }
                (large.picture, large.is_sharp) = (Some(picture), true);
            }
            _ => _ = window.drop_image(picture),
        }
    }

    /// Back onto its page.
    pub(super) fn lessen(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(large) = self.large.as_mut().filter(|large| large.seen.target() > 0.0) else { return false };
        large.seen.glide(0.0, LONG, !cx.reduce_motion());
        cx.notify();
        true
    }

    /// Makes it larger or smaller around a point of the sheet.
    pub(super) fn zoom_large(&mut self, by: f32, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        let room = Large::room(self.sheet_width, self.sheet_height);
        let Some(large) = &mut self.large else { return };
        let zoom = (large.zoom * by).clamp(1.0, MOST);
        let by = zoom / large.zoom;
        let at = at.unwrap_or((room[0] + room[2] / 2.0, room[1] + room[3] / 2.0));
        // From where it is seen, not from where it might be.
        _ = large.place(room);
        large.corner = (at.0 - (at.0 - large.corner.0) * by, at.1 - (at.1 - large.corner.1) * by);
        large.zoom = zoom;
        cx.notify();
    }

    pub(super) fn large(&mut self, colors: Palette, now: Instant, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        let room = Large::room(self.sheet_width, self.sheet_height);
        let large = self.large.as_mut()?;
        let seen = large.seen.at(now);
        if large.seen.is_done(now) {
            if seen == 0.0 {
                // The one on the page stays.
                if let Some(large) = self.large.take().filter(|large| large.is_sharp)
                    && let Some(picture) = large.picture
                {
                    _ = window.drop_image(picture);
                }
                return None;
            }
        } else {
            window.request_animation_frame();
        }
        let (to, from, picture, alt) = (large.place(room), large.from, large.picture.clone(), large.alt.clone());
        let at: [f32; 4] = std::array::from_fn(|side| from[side] + (to[side] - from[side]) * seen);
        let drawing = canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, _, window, _| {
            if let Some(picture) = picture {
                let area = Bounds::new(bounds.origin + point(px(at[0]), px(at[1])), size(px(at[2]), px(at[3])));
                _ = window.paint_image(area, area, gpui::Corners::all(px(3.0)), picture, 0, false);
            }
        });
        Some(
            div().id("large").role(Role::Image).aria_label(if alt.is_empty() { "Picture".to_owned() } else { alt }).absolute().inset_0().occlude().bg(color(colors.paper).opacity(seen)).cursor(CursorStyle::PointingHand)
                .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    this.gripped = (f32::from(event.position.x), f32::from(event.position.y));
                    cx.stop_propagation();
                }))
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    cx.stop_propagation();
                    if event.pressed_button != Some(MouseButton::Left) {
                        return;
                    }
                    let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
                    let from = std::mem::replace(&mut this.gripped, (x, y));
                    if let Some(large) = this.large.as_mut().filter(|large| large.zoom > 1.0) {
                        large.corner = (large.corner.0 + x - from.0, large.corner.1 + y - from.1);
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    // Pulling an enlarged picture around does not close it.
                    let moved = match event {
                        gpui::ClickEvent::Mouse(click) => f32::from((click.up.position.x - click.down.position.x).abs()).max(f32::from((click.up.position.y - click.down.position.y).abs())) > 4.0,
                        _ => false,
                    };
                    if !moved {
                        this.lessen(cx);
                    }
                }))
                .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                    let y = match event.delta {
                        ScrollDelta::Lines(by) => 1.18_f32.powf(by.y.clamp(-3.0, 3.0)),
                        ScrollDelta::Pixels(by) => (f32::from(by.y) * 0.006).clamp(-0.5, 0.5).exp(),
                    };
                    let at = (f32::from(event.position.x) - this.room(window).left, f32::from(event.position.y) - top(window));
                    this.zoom_large(y, Some(at), cx);
                    cx.stop_propagation();
                }))
                .child(drawing.size_full()),
        )
    }
}
