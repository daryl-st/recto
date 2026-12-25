//! Pictures to keep or to send, drawn without a window: letters set by the
//! same typesetter as the books, shapes, and covers.

use gpui::Bounds;
use image::RgbaImage;
use recto_core::{Block, BlockKind, BlockStyle, Chapter, Span, Style};
use recto_typeset::{Format, Page, Typesetter};
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};
use tiny_skia::{Color, FillRule, FilterQuality, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect, Shader, SpreadMode, Transform};

/// How letters look.
#[derive(Clone, Copy)]
pub struct Letters {
    pub family: &'static str,
    pub size: f32,
    pub tone: u32,
    pub opacity: f32,
    pub bold: bool,
    pub italic: bool,
    /// Between letters, relative to the size.
    pub spacing: f32,
}

impl Letters {
    pub fn new(family: &'static str, size: f32, tone: u32) -> Self {
        Self { family, size, tone, opacity: 1.0, bold: false, italic: false, spacing: 0.0 }
    }
}

pub struct Picture {
    pixels: Pixmap,
    typesetter: Typesetter,
}

fn tone(rgb: u32, opacity: f32) -> Color {
    let part = |shift: u32| (rgb >> shift & 255) as u8;
    let mut color = Color::from_rgba8(part(16), part(8), part(0), 255);
    color.set_alpha(opacity.clamp(0.0, 1.0));
    color
}

fn paint(rgb: u32, opacity: f32) -> Paint<'static> {
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    paint.set_color(tone(rgb, opacity));
    paint
}

/// A rectangle with round corners.
fn round(x: f32, y: f32, width: f32, height: f32, corner: f32) -> Option<tiny_skia::Path> {
    // How far the handles of a curve are, for a quarter of a circle.
    const HANDLE: f32 = 0.552_285;
    let corner = corner.min(width / 2.0).min(height / 2.0).max(0.0);
    let (right, bottom, near) = (x + width, y + height, corner * (1.0 - HANDLE));
    let mut path = PathBuilder::new();
    path.move_to(x + corner, y);
    path.line_to(right - corner, y);
    path.cubic_to(right - near, y, right, y + near, right, y + corner);
    path.line_to(right, bottom - corner);
    path.cubic_to(right, bottom - near, right - near, bottom, right - corner, bottom);
    path.line_to(x + corner, bottom);
    path.cubic_to(x + near, bottom, x, bottom - near, x, bottom - corner);
    path.line_to(x, y + corner);
    path.cubic_to(x, y + near, x + near, y, x + corner, y);
    path.close();
    path.finish()
}

impl Picture {
    /// In one color, or going over into another toward the foot.
    pub fn new(width: u32, height: u32, top: u32, foot: u32) -> Self {
        let mut pixels = Pixmap::new(width.max(1), height.max(1)).expect("pictures have a size");
        let stops = vec![GradientStop::new(0.0, tone(top, 1.0)), GradientStop::new(1.0, tone(foot, 1.0))];
        let shader = LinearGradient::new(Point::from_xy(0.0, 0.0), Point::from_xy(0.0, height as f32), stops, SpreadMode::Pad, Transform::identity());
        let paint = Paint { shader: shader.unwrap_or(Shader::SolidColor(tone(top, 1.0))), ..Paint::default() };
        if let Some(all) = Rect::from_xywh(0.0, 0.0, width as f32, height as f32) {
            pixels.fill_rect(all, &paint, Transform::identity(), None);
        }
        Self { pixels, typesetter: Typesetter::new(crate::FONTS) }
    }

    /// Sets paragraphs in lines as wide as this.
    pub fn set(&mut self, text: &str, letters: Letters, width: f32, line: f32) -> Page {
        let format = Format { width, height: 1e6, size: letters.size, line, justify: false, book_style: true, family: letters.family.into(), language: "en".into() };
        let mut start = 0;
        let mut blocks = Vec::new();
        for text in text.lines() {
            let length = text.encode_utf16().count() as u32;
            let style = Style::default().set(Style::BOLD, letters.bold).set(Style::ITALIC, letters.italic);
            let spans = vec![Span { start: 0, end: length, style, link: None }];
            blocks.push(Block { kind: BlockKind::Paragraph, style: BlockStyle::default(), text: text.into(), spans, start });
            start += length + 1;
        }
        let chapter = Chapter { blocks, anchors: Vec::new(), length: start };
        self.typesetter.pages(&chapter, &format, |_| None).into_iter().next().unwrap_or_default()
    }

    fn line(&mut self, text: &str, letters: Letters) -> (Page, f32) {
        let page = self.set(&text.replace('\n', " "), letters, 1e5, 1.2);
        let wide = page.runs.iter().map(|run| run.x + run.width).fold(0.0, f32::max);
        let count = page.runs.iter().map(|run| run.glyphs.len()).sum::<usize>();
        (page, wide + letters.spacing * letters.size * count as f32)
    }

    /// Lines that were set, with their upper left corner here.
    pub fn page(&mut self, page: &Page, x: f32, y: f32, letters: Letters) {
        let paint = paint(letters.tone, letters.opacity);
        let mut count = 0.0;
        for run in &page.runs {
            let Ok(font) = FontRef::from_index(run.font.data.as_ref(), run.font.index) else { continue };
            let coords: Vec<NormalizedCoord> = run.coords.iter().map(|&c| NormalizedCoord::from_bits(c)).collect();
            let glyphs = font.outline_glyphs();
            let mut pen = Pen { path: PathBuilder::new(), x: 0.0, y: 0.0 };
            for glyph in &run.glyphs {
                (pen.x, pen.y) = (x + glyph.x + count * letters.spacing * letters.size, y + glyph.y);
                count += 1.0;
                let Some(outline) = glyphs.get(skrifa::GlyphId::new(glyph.id)) else { continue };
                _ = outline.draw(DrawSettings::unhinted(Size::new(run.size), LocationRef::new(&coords)), &mut pen);
            }
            if let Some(path) = pen.path.finish() {
                self.pixels.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    }

    /// One line that stands on this height. `side` is 0 to begin at x, 1 to
    /// end there, and a half to have its middle there. What is too long for
    /// the width is cut.
    pub fn write(&mut self, text: &str, x: f32, y: f32, letters: Letters, width: f32, side: f32) {
        let (mut page, mut wide) = self.line(text, letters);
        if wide > width {
            let all: Vec<char> = text.chars().collect();
            let (mut fits, mut too_long) = (0, all.len());
            while fits + 1 < too_long {
                let middle = usize::midpoint(fits, too_long);
                let cut: String = all[..middle].iter().collect::<String>().trim_end().to_owned() + "…";
                let set = self.line(&cut, letters);
                if set.1 <= width {
                    (fits, page, wide) = (middle, set.0, set.1);
                } else {
                    too_long = middle;
                }
            }
        }
        if let Some(baseline) = page.runs.first().map(|run| run.baseline) {
            self.page(&page, x - wide * side, y - baseline, letters);
        }
    }

    pub fn bar(&mut self, area: Bounds<f32>, corner: f32, rgb: u32, opacity: f32) {
        if let Some(path) = round(area.origin.x, area.origin.y, area.size.width, area.size.height, corner) {
            self.pixels.fill_path(&path, &paint(rgb, opacity), FillRule::Winding, Transform::identity(), None);
        }
    }

    /// Another picture with its middle here, turned by degrees, as wide and
    /// high as this, with a soft shadow.
    pub fn lay(&mut self, picture: &RgbaImage, middle: (f32, f32), size: (f32, f32), degrees: f32) {
        let place = Transform::from_translate(-size.0 / 2.0, -size.1 / 2.0).post_concat(Transform::from_rotate(degrees)).post_translate(middle.0, middle.1);
        for step in 0..12 {
            let out = step as f32 * 3.0;
            if let Some(path) = round(-out, 12.0 - out, size.0 + 2.0 * out, size.1 + 2.0 * out, 8.0 + out) {
                self.pixels.fill_path(&path, &paint(0, 0.035), FillRule::Winding, place, None);
            }
        }
        // It covers the frame, and what stands out is left away.
        let (wide, high) = (picture.width() as f32, picture.height() as f32);
        let scale = (size.0 / wide).max(size.1 / high);
        let Some(mut source) = Pixmap::new(picture.width(), picture.height()) else { return };
        for (to, from) in source.pixels_mut().iter_mut().zip(picture.pixels()) {
            *to = tiny_skia::ColorU8::from_rgba(from.0[0], from.0[1], from.0[2], from.0[3]).premultiply();
        }
        let fit = Transform::from_scale(scale, scale).post_translate((size.0 - wide * scale) / 2.0, (size.1 - high * scale) / 2.0);
        let paint = Paint { anti_alias: true, shader: tiny_skia::Pattern::new(source.as_ref(), SpreadMode::Pad, FilterQuality::Bicubic, 1.0, fit), ..Paint::default() };
        if let Some(path) = round(0.0, 0.0, size.0, size.1, 8.0) {
            self.pixels.fill_path(&path, &paint, FillRule::Winding, place, None);
        }
    }

    /// "Read in Recto" in a corner, quietly.
    pub fn sign(&mut self, family: &'static str, rgb: u32) {
        let (x, y) = (self.pixels.width() as f32 - 112.0, self.pixels.height() as f32 - 72.0);
        self.write("Read in Recto", x, y, Letters { spacing: 0.03, ..Letters::new(family, 30.0, rgb) }, 600.0, 1.0);
    }

    pub fn done(self) -> RgbaImage {
        let (width, height) = (self.pixels.width(), self.pixels.height());
        RgbaImage::from_raw(width, height, self.pixels.take_demultiplied()).unwrap_or_default()
    }
}

/// As a file.
pub fn save(picture: &RgbaImage, path: &std::path::Path) -> std::io::Result<()> {
    let mut data = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut data, image::ImageFormat::Png).map_err(std::io::Error::other)?;
    std::fs::write(path, data.into_inner())
}

/// A piece of a picture turned by degrees, on nothing, for the screen.
pub fn turned(picture: &RgbaImage, size: (f32, f32), degrees: f32) -> RgbaImage {
    let (sin, cos) = degrees.to_radians().abs().sin_cos();
    let (wide, high) = (size.0 * cos + size.1 * sin + 96.0, size.0 * sin + size.1 * cos + 96.0);
    let mut all = Picture { pixels: Pixmap::new(wide.ceil() as u32, high.ceil() as u32).expect("covers have a size"), typesetter: Typesetter::new([]) };
    all.lay(picture, (wide / 2.0, high / 2.0), size, degrees);
    all.done()
}

struct Pen {
    path: PathBuilder,
    x: f32,
    y: f32,
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x, self.y - y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x, self.y - y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.path.quad_to(self.x + cx, self.y - cy, self.x + x, self.y - y);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.path.cubic_to(self.x + ax, self.y - ay, self.x + bx, self.y - by, self.x + x, self.y - y);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_picture_is_the_same_when_opened() {
        let path = std::env::temp_dir().join(format!("recto-picture-{}.png", std::process::id()));
        let picture = RgbaImage::from_fn(30, 20, |x, y| image::Rgba([x as u8, y as u8, 7, 255]));
        save(&picture, &path).unwrap();
        assert_eq!(image::open(&path).unwrap().to_rgba8(), picture);
        std::fs::remove_file(&path).unwrap();
        assert!(save(&picture, std::path::Path::new("/nowhere/at/all.png")).is_err());
    }
}
