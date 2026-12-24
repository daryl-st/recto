//! Pages of PDF files and comics, drawn in tiles at the size they are shown.
//! Only the tiles on the sheet are made, so a page can be enlarged a lot
//! without the memory for all of it.

use std::sync::{Arc, Mutex};

use gpui::RenderImage;
use image::{RgbaImage, imageops};
use recto_core::{Book, PageContent, Stopper, Viewport};

use crate::worker::{decode, on_screen};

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

/// A picture of a comic, kept for its other tiles.
pub type Kept = Option<(usize, u32, RgbaImage)>;

pub enum Drawn {
    Tile(Option<Arc<RenderImage>>),
    /// Nobody wants it any more.
    Stopped,
}

pub fn draw(book: &mut Book, tile: Tile, print: Option<Print>, drawing: &Drawing, kept: &mut Kept) -> Drawn {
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
            let view = Viewport {
                scale: tile.whole as f32 / size.width,
                left: tile.left as i32,
                top: tile.top as i32,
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
    if let Some(print) = print {
        print.on(&mut pixels);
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
