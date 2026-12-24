//! The reader of Stage 1, drawn with GPUI.

use std::path::PathBuf;

use gpui::{
    App, Context, FocusHandle, Font, FontStyle, FontWeight, GlyphId, KeyDownEvent, MouseButton, Render, ScrollEvent,
    Window, WindowOptions, canvas, div, font, point, prelude::*, px, rgb,
};
use recto_typeset::Page;
use recto_typeset::reading::{FONTS, INK, MUTED, PAPER, Pace, Reading, since_start};

struct Reader {
    reading: Reading,
    focus: FocusHandle,
    pace: Pace,
    drawn: bool,
}

impl Reader {
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let size = window.viewport_size();
        let (w, h) = (f32::from(size.width), f32::from(size.height));
        match event.keystroke.key.as_str() {
            "space" | "right" | "down" | "j" | "pagedown" => _ = self.reading.turn(true),
            "left" | "up" | "k" | "pageup" => _ = self.reading.turn(false),
            "+" | "=" => self.reading.resize_text(1.0, w, h),
            "-" => self.reading.resize_text(-1.0, w, h),
            "q" | "escape" => cx.quit(),
            _ => return,
        }
        cx.notify();
    }
}

fn face(bold: bool, italic: bool) -> Font {
    Font {
        weight: if bold { FontWeight::BOLD } else { FontWeight::NORMAL },
        style: if italic { FontStyle::Italic } else { FontStyle::Normal },
        ..font("Literata")
    }
}

fn draw(page: &Page, left: f32, top: f32, window: &mut Window) {
    let faces = [(false, false), (true, false), (false, true), (true, true)]
        .map(|(bold, italic)| window.text_system().resolve_font(&face(bold, italic)));
    for run in page.runs.iter().filter(|r| r.own) {
        let id = faces[usize::from(run.bold) + 2 * usize::from(run.italic)];
        for glyph in &run.glyphs {
            let at = point(px(left + glyph.x), px(top + run.baseline));
            _ = window.paint_glyph(at, id, GlyphId(glyph.id), px(run.size), rgb(INK).into());
        }
    }
}

impl Render for Reader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        self.reading.fit(size.width.into(), size.height.into());
        if !self.drawn {
            self.drawn = true;
            window.on_next_frame(|_, _| eprintln!("first frame: {:.0} ms after start", since_start()));
        }
        if self.pace.left > 0 {
            if self.pace.frame() {
                cx.quit();
            }
            if !self.reading.turn(true) {
                while self.reading.turn(false) {}
            }
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
        let desk = self.reading.desk;
        let pages = self.reading.shown().to_vec();
        div()
            .size_full()
            .bg(rgb(PAPER))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                this.reading.turn(event.position.x > window.viewport_size().width / 3.0);
                cx.notify();
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let y = event.delta.pixel_delta(px(20.0)).y;
                if y.abs() > px(8.0) {
                    this.reading.turn(y < px(0.0));
                    cx.notify();
                }
            }))
            .child(
                canvas(|_, _, _| (), move |bounds, _, window, _| {
                    for (page, left) in pages.iter().zip(desk.left) {
                        draw(page, f32::from(bounds.origin.x) + left, f32::from(bounds.origin.y) + desk.top, window);
                    }
                })
                .size_full(),
            )
            .child(
                div().absolute().bottom(px(14.0)).w_full().flex().justify_center().text_size(px(12.0)).font_family("Literata")
                    .text_color(rgb(MUTED)).child(self.reading.folio()),
            )
    }
}

fn main() {
    let path = PathBuf::from(std::env::args_os().nth(1).expect("usage: spike-gpui <book>"));
    gpui_platform::application().run(move |cx: &mut App| {
        cx.text_system().add_fonts(FONTS.iter().map(|f| (*f).into()).collect()).expect("bundled fonts");
        let reading = Reading::open(&path).expect("cannot open this book");
        let options = WindowOptions { app_id: Some("recto-spike-gpui".into()), ..Default::default() };
        let opening = cx.open_window(options, |window, cx| {
            window.set_window_title(&reading.title);
            cx.new(|cx| {
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                Reader { reading, focus, pace: Pace::from_env(), drawn: false }
            })
        });
        cx.spawn(async move |cx| {
            opening.await.expect("cannot open a window");
            cx.update(|cx| cx.activate(true));
        })
        .detach();
    });
}
