//! Pages of PDF files and comics, drawn in tiles at the size they are shown.
//! Only the tiles on the sheet are made, so a page can be enlarged a lot
//! without the memory for all of it.

use std::sync::{Arc, Mutex};

use gpui::RenderImage;
use image::{RgbaImage, imageops};
use recto_core::{Book, PageContent, Stopper, Viewport};

use crate::worker::{WHITE, decode, on_screen, print_on};

/// Longest side of a tile, in pixels.
const SIDE: u32 = 2048;

/// A part of a page. All numbers are pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tile {
    pub page: usize,
    /// How wide the whole page is.
    pub whole: u32,
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

/// The tiles of a page that reach into an area: left, top, right and bottom.
pub fn cut(page: usize, (width, height): (u32, u32), [left, top, right, bottom]: [f32; 4]) -> Vec<Tile> {
    let mut tiles = Vec::new();
    for y in (0..height).step_by(SIDE as usize) {
        for x in (0..width).step_by(SIDE as usize) {
            let tile = Tile { page, whole: width, left: x, top: y, width: SIDE.min(width - x), height: SIDE.min(height - y) };
            let is_seen = (x as f32) < right && (x + tile.width) as f32 > left && (y as f32) < bottom && (y + tile.height) as f32 > top;
            if is_seen {
                tiles.push(tile);
            }
        }
    }
    tiles
}

/// The theme's colors for white and black, so that a page looks printed on
/// the sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Print {
    pub ink: u32,
    pub paper: u32,
    pub dark: bool,
}

impl Print {
    fn on(self, pixels: &mut RgbaImage) {
        let [_, ink @ ..] = self.ink.to_be_bytes();
        let [_, paper @ ..] = self.paper.to_be_bytes();
        let tones: [[u8; 256]; 3] = std::array::from_fn(|part| {
            let (from, to) = (f32::from(ink[part]), f32::from(paper[part]));
            std::array::from_fn(|light| (from + (to - from) * light as f32 / 255.0).round() as u8)
        });
        for pixel in pixels.pixels_mut() {
            let [r, g, b, _] = pixel.0;
            // On dark paper only the brightness counts, as colors would turn
            // into those of a negative.
            let light = if self.dark { [((u32::from(r) * 54 + u32::from(g) * 183 + u32::from(b) * 19) >> 8) as u8; 3] } else { [r, g, b] };
            for part in 0..3 {
                pixel.0[part] = tones[part][usize::from(light[part])];
            }
        }
    }
}

/// Everything that decides how a page is drawn, besides its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finish {
    pub print: Option<Print>,
    /// What white becomes on pages that are not printed anew.
    pub white: u32,
    /// The white around a page is left out.
    pub crop: bool,
}

impl Default for Finish {
    fn default() -> Self {
        Self { print: None, white: WHITE, crop: false }
    }
}

type UnderWay = Option<(Tile, Arc<Stopper>)>;

/// What is being drawn, so that it can be stopped from the window.
#[derive(Clone, Default)]
pub struct Drawing(Arc<Mutex<UnderWay>>);

impl Drawing {
    /// Stops unless the tile is still wanted. Some pages take many seconds.
    pub fn stop_unless(&self, wanted: &[Tile]) {
        if let Ok(now) = self.0.lock()
            && let Some((tile, stopper)) = &*now
            && !wanted.contains(tile)
        {
            stopper.stop();
        }
    }

    fn set(&self, now: UnderWay) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = now;
        }
    }
}

/// A part of a page, as left, top, right and bottom from 0 to 1.
pub type Area = [f32; 4];
pub const WHOLE: Area = [0.0, 0.0, 1.0, 1.0];
/// Wide enough to see where a page has something on it.
const SAMPLE: f32 = 200.0;

/// The part of a page that has something on it.
pub fn filled(book: &mut Book, page: usize) -> Area {
    let Some(pages) = book.pages().filter(|pages| matches!(pages.content(page), PageContent::Drawn)) else { return WHOLE };
    let Ok(size) = pages.size(page) else { return WHOLE };
    let scale = SAMPLE / size.width.max(1.0);
    let (width, height) = (SAMPLE as u32, (size.height * scale).round().clamp(1.0, 2000.0) as u32);
    let mut pixels = RgbaImage::new(width, height);
    let view = Viewport { scale, left: 0, top: 0, width, height };
    pages.render(page, view, &mut pixels, &Stopper::default()).map_or(WHOLE, |()| edges(&pixels))
}

/// Where something is on a page, with a little room around. The color of the
/// corners counts as paper. A page with hardly any white edge is kept whole.
fn edges(pixels: &RgbaImage) -> Area {
    let (width, height) = pixels.dimensions();
    if width < 8 || height < 8 {
        return WHOLE;
    }
    // Just inside the corners, as a line may run along the very edge.
    let corners = [(2, 2), (width - 3, 2), (2, height - 3), (width - 3, height - 3)].map(|(x, y)| pixels.get_pixel(x, y).0);
    let paper = corners.into_iter().max_by_key(|corner| corners.iter().filter(|other| *other == corner).count()).unwrap_or([255; 4]);
    let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
    for (x, y, pixel) in pixels.enumerate_pixels() {
        // The outermost pixels often carry a scanner's or a printer's line.
        let is_inside = (1..width - 1).contains(&x) && (1..height - 1).contains(&y);
        if is_inside && (0..3).any(|part| pixel.0[part].abs_diff(paper[part]) > 40) {
            (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1));
        }
    }
    if right == 0 {
        return WHOLE;
    }
    const ROOM: f32 = 0.025;
    let (wide, high) = (width as f32, height as f32);
    let above = ROOM * wide / high;
    let area = [(left as f32 / wide - ROOM).max(0.0), (top as f32 / high - above).max(0.0), (right as f32 / wide + ROOM).min(1.0), (bottom as f32 / high + above).min(1.0)];
    let (across, down) = (area[2] - area[0], area[3] - area[1]);
    // Cutting a little is not worth a page of another size, and a lone speck
    // must not fill the sheet.
    if across > 0.92 && down > 0.92 || across < 0.25 || down < 0.1 { WHOLE } else { area }
}

/// A picture of a comic, kept for its other tiles.
pub type Kept = Option<(usize, u32, RgbaImage)>;

pub enum Drawn {
    Tile(Option<Arc<RenderImage>>),
    /// Nobody wants it any more.
    Stopped,
}

pub fn draw(book: &mut Book, tile: Tile, finish: Finish, area: Area, drawing: &Drawing, kept: &mut Kept) -> Drawn {
    let content = book.pages().map(|pages| pages.content(tile.page));
    let mut pixels = match content {
        None => return Drawn::Tile(None),
        Some(PageContent::Image(path)) => {
            if !kept.as_ref().is_some_and(|(page, whole, _)| (*page, *whole) == (tile.page, tile.whole)) {
                let picture = book.resource(&path).ok().and_then(|data| decode(data, tile.whole));
                *kept = picture.map(|picture| (tile.page, tile.whole, picture));
            }
            let Some((_, _, picture)) = kept else { return Drawn::Tile(None) };
            let (left, top) = (tile.left.min(picture.width()), tile.top.min(picture.height()));
            let (width, height) = (tile.width.min(picture.width() - left), tile.height.min(picture.height() - top));
            if width == 0 || height == 0 {
                return Drawn::Tile(None);
            }
            imageops::crop_imm(picture, left, top, width, height).to_image()
        }
        Some(PageContent::Drawn) => {
            let Some(pages) = book.pages() else { return Drawn::Tile(None) };
            let Ok(size) = pages.size(tile.page) else { return Drawn::Tile(None) };
            let mut pixels = RgbaImage::new(tile.width, tile.height);
            // The tile counts from the corner of the part that is shown.
            let [left, top, right, _] = area;
            let scale = tile.whole as f32 / ((right - left) * size.width).max(1.0);
            let view = Viewport {
                scale,
                left: tile.left as i32 + (left * size.width * scale).round() as i32,
                top: tile.top as i32 + (top * size.height * scale).round() as i32,
                width: tile.width,
                height: tile.height,
            };
            let stopper = Arc::new(Stopper::default());
            drawing.set(Some((tile, stopper.clone())));
            let result = pages.render(tile.page, view, &mut pixels, &stopper);
            drawing.set(None);
            match result {
                Ok(()) => pixels,
                Err(recto_core::Error::Stopped) => return Drawn::Stopped,
                Err(_) => return Drawn::Tile(None),
            }
        }
    };
    match finish.print {
        Some(print) => print.on(&mut pixels),
        None if finish.white != WHITE => print_on(&mut pixels, finish.white),
        None => {}
    }
    Drawn::Tile(Some(on_screen(pixels)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_a_page_once() {
        let whole = [0.0, 0.0, f32::MAX, f32::MAX];
        let tiles = cut(3, (5000, 2100), whole);
        assert_eq!(tiles.len(), 6);
        assert_eq!(tiles.iter().map(|t| u64::from(t.width) * u64::from(t.height)).sum::<u64>(), 5000 * 2100);
        assert_eq!(cut(3, (900, 1200), whole).len(), 1);
        let part = cut(3, (5000, 2100), [2100.0, 100.0, 3000.0, 300.0]);
        assert_eq!(part.iter().map(|t| (t.left, t.top)).collect::<Vec<_>>(), [(2048, 0)]);
    }

    #[test]
    fn only_the_white_around_a_page_is_cut_off() {
        let mut page = RgbaImage::from_pixel(200, 280, image::Rgba([255; 4]));
        assert_eq!(edges(&page), WHOLE);
        for (x, y) in (50..150).flat_map(|x| (60..220).map(move |y| (x, y))) {
            page.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
        }
        // A line of a scanner along the edge does not count.
        (0..280).for_each(|y| page.put_pixel(0, y, image::Rgba([0, 0, 0, 255])));
        let [left, top, right, bottom] = edges(&page);
        assert!((left - 0.225).abs() < 0.001 && (right - 0.775).abs() < 0.001, "{left} {right}");
        assert!(top > 0.19 && top < 0.215 && bottom > 0.785 && bottom < 0.81, "{top} {bottom}");
        let speck = RgbaImage::from_fn(200, 280, |x, y| image::Rgba([if (100..104).contains(&x) && (100..104).contains(&y) { 0 } else { 255 }; 4]));
        assert_eq!(edges(&speck), WHOLE);
    }

    #[test]
    fn white_becomes_paper_and_black_ink() {
        let mut pixels = RgbaImage::from_pixel(2, 1, image::Rgba([255; 4]));
        pixels.put_pixel(1, 0, image::Rgba([0, 0, 0, 255]));
        for dark in [false, true] {
            let mut pixels = pixels.clone();
            Print { ink: 0x10_2030, paper: 0xf0_e0d0, dark }.on(&mut pixels);
            assert_eq!((pixels.get_pixel(0, 0).0, pixels.get_pixel(1, 0).0), ([0xf0, 0xe0, 0xd0, 255], [0x10, 0x20, 0x30, 255]));
        }
    }
}
