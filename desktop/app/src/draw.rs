//! Puts laid out pages on the screen, glyph by glyph.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use gpui::{
    Bounds, Corners, Font, FontId, FontStyle, FontWeight, GlyphId, Hsla, PathBuilder, Pixels, Point, RenderImage, Window, fill,
    font, point, px, size,
};
use recto_typeset::{Page, Run};
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};

use crate::theme::{Palette, color};

pub type Pictures = HashMap<Arc<str>, Option<Arc<RenderImage>>>;

/// How strong the text is where nothing else is said, and in some places.
pub type Lights = (f32, Vec<(Range<u32>, f32)>);

pub struct Paint<'a> {
    pub palette: Palette,
    pub family: &'static str,
    pub pictures: &'a Pictures,
    /// From 0 to 1, for pages that come and go.
    pub opacity: f32,
    /// Nothing if all of the text is as strong.
    pub lights: Option<&'a Lights>,
}

impl Paint<'_> {
    pub fn page(&self, page: &Page, origin: Point<Pixels>, window: &mut Window) {
        let full = self.fade(self.palette.ink);
        let faces = [(false, false), (true, false), (false, true), (true, true)].map(|(bold, italic)| face(self.family, bold, italic, window));
        for (index, run) in page.runs.iter().enumerate() {
            let y = origin.y + px(run.baseline);
            let strength = self.lights.map_or(1.0, |(dim, lights)| lights.iter().filter(|(range, _)| range.contains(&run.start)).map(|(_, light)| *light).fold(*dim, f32::max));
            let ink = full.opacity(strength);
            if run.own {
                let id = faces[usize::from(run.bold) + 2 * usize::from(run.italic)];
                for glyph in &run.glyphs {
                    let at = point(origin.x + px(glyph.x), origin.y + px(glyph.y));
                    _ = window.paint_glyph(at, id, GlyphId(glyph.id), px(run.size), ink);
                }
            } else {
                outlines(run, origin, ink, window);
            }
            let thin = px((run.size * 0.06).max(1.0));
            // Lines go on across the space to the next word.
            let next = page.runs.get(index + 1).filter(|next| {
                next.baseline == run.baseline && next.x > run.x && next.link == run.link && next.underline == run.underline && next.strike == run.strike
            });
            let width = next.map_or(run.width, |next| next.x - run.x);
            let mut line = |y: Pixels, tone: Hsla| {
                let bounds = Bounds::new(point(origin.x + px(run.x), y), size(px(width), thin));
                window.paint_quad(fill(bounds, tone));
            };
            if run.link.is_some() {
                line(y + px(run.size * 0.16), self.fade(self.palette.accent).opacity(0.55 * strength));
            } else if run.underline {
                line(y + px(run.size * 0.12), ink);
            }
            if run.strike {
                line(y - px(run.size * 0.28), ink);
            }
        }
        for rule in &page.rules {
            let bounds = Bounds::new(origin + point(px(rule.x), px(rule.y)), size(px(rule.width), px(1.0)));
            window.paint_quad(fill(bounds, self.fade(self.palette.muted).opacity(0.6)));
        }
        for picture in &page.pictures {
            let bounds = Bounds::new(origin + point(px(picture.x), px(picture.y)), size(px(picture.width), px(picture.height)));
            // Until it is read, its place is marked very lightly.
            if let Some(Some(image)) = self.pictures.get(&picture.path) {
                // Pictures cannot fade; they change halfway.
                if self.opacity > 0.5 {
                    _ = window.paint_image(bounds, bounds, Corners::all(px(2.0)), image.clone(), 0, false);
                }
            } else {
                window.paint_quad(fill(bounds, self.fade(self.palette.surface)));
            }
        }
    }

    fn fade(&self, tone: u32) -> Hsla {
        color(tone).opacity(self.opacity)
    }
}

fn face(family: &'static str, bold: bool, italic: bool, window: &Window) -> FontId {
    window.text_system().resolve_font(&Font {
        weight: if bold { FontWeight::BOLD } else { FontWeight::NORMAL },
        style: if italic { FontStyle::Italic } else { FontStyle::Normal },
        ..font(family)
    })
}

/// Draws glyphs as shapes. GPUI chooses fonts by name, which is not certain to
/// find the very file that a stand-in came from, and turns some down.
fn outlines(run: &Run, origin: Point<Pixels>, ink: Hsla, window: &mut Window) {
    let Ok(font) = FontRef::from_index(run.font.data.as_ref(), run.font.index) else { return };
    let coords: Vec<NormalizedCoord> = run.coords.iter().map(|&c| NormalizedCoord::from_bits(c)).collect();
    let glyphs = font.outline_glyphs();
    // One shape for the whole word is much less work than one for each glyph.
    let mut pen = Pen { path: PathBuilder::fill(), at: origin, is_empty: true };
    for glyph in &run.glyphs {
        let Some(outline) = glyphs.get(skrifa::GlyphId::new(glyph.id)) else { continue };
        pen.at = origin + point(px(glyph.x), px(glyph.y));
        _ = outline.draw(DrawSettings::unhinted(Size::new(run.size), LocationRef::new(&coords)), &mut pen);
    }
    if !pen.is_empty
        && let Ok(path) = pen.path.build()
    {
        window.paint_path(path, ink);
    }
}

struct Pen {
    path: PathBuilder,
    at: Point<Pixels>,
    is_empty: bool,
}

impl Pen {
    fn to(&self, x: f32, y: f32) -> Point<Pixels> {
        self.at + point(px(x), px(-y))
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.is_empty = false;
        self.path.move_to(self.to(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.to(x, y));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.path.curve_to(self.to(x, y), self.to(cx, cy));
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.path.cubic_bezier_to(self.to(x, y), self.to(ax, ay), self.to(bx, by));
    }

    fn close(&mut self) {
        self.path.close();
    }
}
