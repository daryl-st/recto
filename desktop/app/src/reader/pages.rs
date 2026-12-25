//! Reading books with fixed pages: PDF files and comics. A page is a chapter
//! with letters that are not drawn, on top of a picture that is.

use std::ops::Range;

use gpui::{Bounds, Pixels, PinchEvent, RenderImage, canvas, fill, size};

use crate::bar::top;

use super::*;
use crate::plates::{self, Plate, Room};
use crate::theme::warm_white;
use crate::tiles::{Finish, Print, Tile, cut};
use crate::worker::Fixed;

/// Kept free around a page.
const MARGIN: f32 = 20.0;
const TOP: f32 = 16.0;
/// Widest page on a strip, before it is enlarged.
const WIDE: f32 = 900.0;
/// A web comic has long pages without a gap between them.
const LONG: f32 = 760.0;
/// Between the pages of a strip.
const GAP: f32 = 16.0;
/// Two pages of a PDF next to each other.
const FOLD: f32 = 28.0;
/// Sharp pages are drawn once the size has settled.
const SETTLED: Duration = Duration::from_millis(120);
/// How far beyond the sheet tiles are drawn.
const REACH: f32 = 200.0;

pub struct Fixtures {
    pub kind: Fixed,
    /// Pages so long that each would be a sliver if it had to fit the sheet.
    pub is_long: bool,
    /// Pages in their own units.
    raw: HashMap<usize, Arc<Laid>>,
    room: Room,
    /// 1 is a page that fits the sheet.
    zoom: Glide,
    /// How large the pages are at the moment.
    now: f32,
    /// What stays in place while the size changes.
    anchor: (f32, f32),
    /// The upper left corner of the pages. On a strip, how far it is aside.
    corner: (f32, f32),
    /// A place in the text to bring into view.
    seek: Option<u32>,
    grip: (f32, f32),
    tiles: HashMap<Tile, Option<Arc<RenderImage>>>,
    wanted: Vec<Tile>,
    finish: Finish,
    changed: Option<Instant>,
}

impl Fixtures {
    pub fn new(kind: Fixed) -> Self {
        Self {
            kind,
            is_long: false,
            raw: HashMap::new(),
            room: [0.0; 4],
            zoom: Glide::still(1.0),
            now: 1.0,
            anchor: (0.0, 0.0),
            corner: (1e9, 1e9),
            seek: None,
            grip: (0.0, 0.0),
            tiles: HashMap::new(),
            wanted: Vec::new(),
            finish: Finish::default(),
            changed: None,
        }
    }

    pub fn learn(&mut self, laid: &Arc<Laid>) {
        if self.raw.is_empty() {
            // Decided once, so that a single odd page changes nothing.
            self.is_long = self.kind.is_comic && laid.size.1 > 3.0 * laid.size.0;
        }
        self.raw.insert(laid.chapter, laid.clone());
    }

    pub fn keep(&mut self, near: &[usize]) {
        self.raw.retain(|page, _| near.contains(page));
    }

    pub fn has_picture(&self) -> bool {
        !self.tiles.is_empty()
    }

    fn strip_width(&self) -> f32 {
        self.room[2].min(if self.is_long { LONG } else { WIDE }).max(60.0)
    }

    fn fold(&self) -> f32 {
        if self.kind.is_comic { 0.0 } else { FOLD }
    }

    fn drop_all(&mut self, window: &mut Window) {
        for picture in self.tiles.drain().filter_map(|(_, picture)| picture) {
            _ = window.drop_image(picture);
        }
        self.wanted.clear();
    }

    pub fn close(mut self, window: &mut Window) {
        self.drop_all(window);
    }
}

/// What stands for the format where nothing is set. Nothing of the book's own
/// layout is kept in it, except whether the white around the pages is.
fn no_format(crop: bool) -> Format {
    Format { width: if crop { 1.0 } else { 0.0 }, height: 0.0, size: 0.0, line: 0.0, justify: false, book_style: false, family: String::new(), language: String::new() }
}

/// Whether pages in this format are shown without the white around them.
pub fn crops(format: &Format) -> bool {
    format.width == 1.0
}

/// The pages around one, nearest first.
pub fn near(page: usize) -> Vec<usize> {
    [0, 1, -1, 2, -2, 3, -3, 4, 5].into_iter().filter_map(|by| page.checked_add_signed(by)).collect()
}

impl Reader {
    pub(super) fn scrolls(&self) -> bool {
        self.worn.scroll || self.fixed.as_ref().is_some_and(|fixed| fixed.is_long)
    }

    /// Fixed pages that are turned, not scrolled.
    pub(super) fn has_plates(&self) -> bool {
        self.fixed.is_some() && !self.scrolls()
    }

    pub(super) fn is_right_to_left(&self) -> bool {
        let (Some(book), Some(fixed)) = (&self.book, &self.fixed) else { return false };
        self.worn.right_to_left.get(&book.id).copied().unwrap_or(fixed.kind.right_to_left)
    }

    /// Between two chapters on a strip.
    pub(super) fn gap(&self) -> f32 {
        match &self.fixed {
            Some(fixed) if fixed.is_long => 0.0,
            Some(_) => GAP,
            None => self.line() * 4.0,
        }
    }

    pub(super) fn strip_left(&self, laid: &Laid, desk: &Desk) -> f32 {
        self.fixed.as_ref().map_or(desk.left[0], |fixed| ((desk.width - laid.size.0) / 2.0 + fixed.corner.0).round())
    }

    /// The pages that are shown together with one, once their sizes are known.
    fn spread_of(&self, page: usize) -> Option<Range<usize>> {
        let (fixed, count) = (self.fixed.as_ref()?, self.book.as_ref()?.weights.len());
        fixed.raw.get(&page)?;
        let [_, _, width, height] = fixed.room;
        if !self.worn.spread || width < height * 1.1 {
            return Some(page..page + 1);
        }
        let pair = plates::spread_of(page, count, |_| false);
        if !pair.clone().all(|page| fixed.raw.contains_key(&page)) {
            return None;
        }
        Some(plates::spread_of(page, count, |page| fixed.raw[&page].size.0 > fixed.raw[&page].size.1))
    }

    /// A page at the width it is shown.
    fn sized(&mut self, page: usize, width: f32) -> Option<Arc<Laid>> {
        let raw = self.fixed.as_ref()?.raw.get(&page)?;
        if let Some(laid) = self.laid.get(&page).filter(|laid| (laid.size.0 - width).abs() < 0.01) {
            return Some(laid.clone());
        }
        let laid = Arc::new(raw.scaled(width / raw.size.0.max(0.01)));
        self.laid.insert(page, laid.clone());
        Some(laid)
    }

    /// Called with every frame, as [`Self::fit`] is for flowing text.
    pub(super) fn fit_pages(&mut self, width: f32, height: f32, now: Instant, cx: &mut Context<Self>) {
        let scrolls = self.scrolls();
        let Some(fixed) = &mut self.fixed else { return };
        fixed.room = [MARGIN, TOP, (width - 2.0 * MARGIN).max(60.0), (height - TOP - FOOT).max(60.0)];
        self.desk = Desk { columns: 1, width, height: fixed.room[3], left: [0.0; 2], top: TOP };
        if self.shown.as_ref().is_some_and(|shown| shown.y.is_some() != scrolls) {
            (fixed.zoom, fixed.now) = (Glide::still(1.0), 1.0);
            fixed.corner = if scrolls { (0.0, 0.0) } else { (1e9, 1e9) };
        }
        let zoom = fixed.zoom.at(now);
        let by = zoom / fixed.now;
        if by != 1.0 {
            fixed.now = zoom;
            fixed.changed = Some(now);
        }
        let (anchor, corner) = (fixed.anchor, &mut fixed.corner);
        if scrolls {
            let middle = width / 2.0 + corner.0;
            corner.0 = anchor.0 - (anchor.0 - middle) * by - width / 2.0;
        } else if by != 1.0 {
            *corner = (anchor.0 - (anchor.0 - corner.0) * by, anchor.1 - (anchor.1 - corner.1) * by);
        }
        // On a strip, where all are equally wide, their letters would not be
        // equally large any more.
        let format = no_format(self.worn.crop && !scrolls && !fixed.kind.is_comic);
        if self.format.as_ref() != Some(&format) {
            self.format = Some(format);
            fixed.raw.clear();
            self.laid.clear();
            self.wanted.clear();
            self.prepare();
        }
        if self.shown.is_none() {
            return;
        }
        if scrolls { self.fit_strip(if by == 1.0 { TOP } else { anchor.1 }, cx) } else { self.fit_plates() }
    }

    fn fit_strip(&mut self, anchor: f32, cx: &mut Context<Self>) {
        let Some(fixed) = &mut self.fixed else { return };
        let width = fixed.strip_width() * fixed.now;
        let spare = ((width - fixed.room[2]) / 2.0).max(0.0);
        fixed.corner.0 = fixed.corner.0.clamp(-spare, spare);
        let pages: Vec<usize> = fixed.raw.keys().copied().collect();
        for page in pages {
            self.sized(page, width);
        }
        let place = self.place;
        let Some(shown) = &mut self.shown else { return };
        shown.desk = self.desk;
        shown.plates.clear();
        match shown.y {
            Some(y) => {
                let Some(laid) = self.laid.get(&shown.laid.chapter) else { return };
                let by = laid.size.1 / shown.laid.size.1.max(0.01);
                if by != 1.0 {
                    let above = anchor - TOP;
                    shown.y = Some((y + above) * by - above);
                    shown.laid = laid.clone();
                    // Finds the page that is on top now, and stays in the book.
                    self.move_strip(0.0, cx);
                }
            }
            None => {
                let Some(laid) = self.laid.get(&place.0) else { return };
                (shown.y, shown.at) = (Some(strip::height_of(&laid.pages, place.1)), 0);
                shown.laid = laid.clone();
                self.prepare();
            }
        }
    }

    fn fit_plates(&mut self) {
        let right_to_left = self.is_right_to_left();
        // Until the other page is measured, what was there stays.
        let Some(pages) = self.spread_of(self.place.0) else { return };
        let Some(fixed) = &mut self.fixed else { return };
        let sizes: Vec<(f32, f32)> = pages.clone().map(|page| fixed.raw[&page].size).collect();
        let (fold, room, now) = (fixed.fold(), fixed.room, fixed.now);
        let put = |corner: &mut (f32, f32)| plates::arrange(pages.start, &sizes, fold, room, now, corner, right_to_left);
        let mut plates = put(&mut fixed.corner);
        if let Some(offset) = fixed.seek.take()
            && let Some(plate) = plates.iter().find(|plate| plate.page == self.place.0)
        {
            let raw = &fixed.raw[&plate.page];
            let line = strip::height_of(&raw.pages, offset) * plate.height / raw.size.1;
            fixed.corner.1 -= (line - room[3] / 3.0).max(0.0);
            plates = put(&mut fixed.corner);
        }
        let pieces: Vec<Piece> = plates.iter().filter_map(|&Plate { page, left, top, width, .. }| {
            Some(Piece { laid: self.sized(page, width)?, index: 0, left: left.round(), top: top.round() })
        }).collect();
        let desk = self.desk;
        if let (Some(shown), Some(first)) = (&mut self.shown, pieces.first()) {
            (shown.laid, shown.at, shown.desk, shown.y) = (first.laid.clone(), 0, desk, None);
            shown.plates = pieces;
        }
    }

    /// Shows the page that was waited for, if it is there now.
    pub(super) fn arrive_at_page(&mut self, cx: &mut Context<Self>) {
        if self.going.is_none() && self.shown.is_some() {
            return;
        }
        let going = self.going.unwrap_or(Going::To(self.place));
        let page = going.chapter();
        let scrolls = self.scrolls();
        if !scrolls && self.fixed.as_ref().is_some_and(|fixed| fixed.room[2] > 0.0) && self.spread_of(page).is_none() {
            return;
        }
        let Some(fixed) = &mut self.fixed else { return };
        if !fixed.raw.contains_key(&page) {
            return;
        }
        let width = fixed.strip_width() * fixed.now;
        let place = match going {
            Going::To(place) => place,
            Going::End(page) => (page, 0),
        };
        if !scrolls {
            // Turned back with the text, reading goes on at the bottom.
            fixed.corner = (1e9, if matches!(going, Going::End(_)) { -1e9 } else { 1e9 });
            fixed.seek = (place.1 > 0).then_some(place.1);
        }
        let right_to_left = self.is_right_to_left();
        if let Some(fixed) = self.fixed.as_mut().filter(|_| right_to_left && !scrolls) {
            fixed.corner.0 = -1e9;
        }
        let turns = self.going.take().is_some() && self.shown.is_some();
        let laid = if scrolls { self.sized(page, width) } else { self.laid.get(&page).cloned() };
        let Some(laid) = laid else { return };
        let y = scrolls.then(|| match going {
            Going::To((_, offset)) => strip::height_of(&laid.pages, offset),
            Going::End(_) => (strip::tall(&laid.pages) - self.desk.height).max(0.0),
        });
        self.stop();
        self.show(Spread { laid, at: 0, desk: self.desk, y, plates: Vec::new() }, place, turns, cx);
        if scrolls {
            // Not past the end of the book.
            self.move_strip(0.0, cx);
        } else {
            self.fit_plates();
        }
        self.save();
    }

    // Moving around.

    /// The next or previous page or pair.
    pub(super) fn turn_pages(&mut self, forward: bool, low: bool, cx: &mut Context<Self>) {
        let count = self.book.as_ref().map_or(0, |book| book.weights.len());
        let Some(shown) = self.shown.as_ref().filter(|_| self.going.is_none()) else { return };
        let first = shown.plates.first().map_or(self.place.0, |piece| piece.laid.chapter);
        let last = shown.plates.last().map_or(self.place.0, |piece| piece.laid.chapter);
        self.forward = forward != self.is_right_to_left();
        self.going = if forward {
            Some(last + 1).filter(|&page| page < count).map(|page| Going::To((page, 0)))
        } else {
            let page = first.checked_sub(1).map(|page| self.spread_of(page).map_or(page, |pages| pages.start));
            page.map(|page| if low { Going::End(page) } else { Going::To((page, 0)) })
        };
        if self.going.is_some() {
            self.prepare();
            self.arrive(cx);
        }
        if self.going.is_some() {
            // The next page is not known yet, and must not wait until a slow
            // one is drawn.
            if let Some(fixed) = &mut self.fixed {
                fixed.wanted.clear();
                _ = self.asks.send(Ask::Tiles(Vec::new(), fixed.finish));
                self.drawing.stop_unless(&[]);
            }
        }
        cx.notify();
    }

    /// What is above and below the sheet.
    fn hidden(&self) -> (f32, f32) {
        let (Some(fixed), Some(shown)) = (&self.fixed, &self.shown) else { return (0.0, 0.0) };
        let Some(piece) = shown.plates.first() else { return (0.0, 0.0) };
        let [_, top, _, height] = fixed.room;
        ((top - piece.top).max(0.0), (piece.top + piece.laid.size.1 - top - height).max(0.0))
    }

    /// Goes on reading: down an enlarged page, and then to the next one.
    pub(super) fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        if !self.has_plates() {
            return self.turn(forward, cx);
        }
        let (above, below) = self.hidden();
        let screen = self.desk.height * 0.85;
        // Counts what is still under way.
        let under_way = self.rolling.target() - self.rolled;
        if forward && below - under_way > 2.0 {
            self.roll(screen.min(below), cx);
        } else if !forward && above + under_way > 2.0 {
            self.roll(-screen.min(above), cx);
        } else {
            self.turn_pages(forward, !forward, cx);
        }
    }

    /// Moves enlarged pages with the pointer or the fingers.
    pub(super) fn pan(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let scrolls = self.scrolls();
        let Some(fixed) = &mut self.fixed else { return };
        fixed.corner.0 += x;
        if scrolls {
            self.move_strip(-y, cx);
        } else {
            fixed.corner.1 += y;
        }
        cx.notify();
    }

    pub(super) fn grip(&mut self, x: f32, y: f32) {
        if let Some(fixed) = &mut self.fixed {
            fixed.grip = (x, y);
        }
    }

    pub(super) fn pull(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(fixed) = &mut self.fixed else { return };
        let from = std::mem::replace(&mut fixed.grip, (x, y));
        self.pan(x - from.0, y - from.1, cx);
    }

    /// The size pages are shown at, or go to.
    pub(super) fn zoom(&self) -> f32 {
        self.fixed.as_ref().map_or(1.0, |fixed| fixed.zoom.target())
    }

    /// Changes the size around a point, or around the middle of the sheet.
    pub(super) fn zoom_to(&mut self, zoom: f32, at: Option<(f32, f32)>, glides: bool, cx: &mut Context<Self>) {
        let least = if self.scrolls() { 0.3 } else { 1.0 };
        let zoom = zoom.clamp(least, 8.0);
        // Close to its own size, a page snaps to it.
        let zoom = if glides && (zoom - 1.0).abs() < 0.04 { 1.0 } else { zoom };
        let Some(fixed) = &mut self.fixed else { return };
        let [left, top, width, height] = fixed.room;
        fixed.anchor = at.unwrap_or((left + width / 2.0, top + height / 2.0));
        if glides && !cx.reduce_motion() { fixed.zoom.toward(zoom, true) } else { fixed.zoom = Glide::still(zoom) }
        self.note = None;
        cx.notify();
    }

    /// As wide as the sheet, or back to a whole page.
    pub(super) fn zoom_to_width(&mut self, cx: &mut Context<Self>) {
        let pages = self.spread_of(self.place.0);
        let Some(fixed) = &self.fixed else { return };
        let wide = if self.scrolls() {
            fixed.strip_width()
        } else {
            let Some(pages) = pages else { return };
            let sizes: Vec<_> = pages.map(|page| fixed.raw[&page].size).collect();
            plates::fitted(&sizes, fixed.fold(), fixed.room).0
        };
        let full = fixed.room[2] / wide;
        let zoom = if (self.zoom() - full).abs() < 0.02 { 1.0 } else { full };
        let top = (fixed.room[0], fixed.room[1]);
        self.zoom_to(zoom, Some(top), true, cx);
    }

    pub(super) fn pinched(&mut self, event: &PinchEvent, window: &mut Window, cx: &mut Context<Self>) {
        let edge = self.room(window).left;
        let at = (f32::from(event.position.x) - edge, f32::from(event.position.y) - top(window));
        if self.fixed.is_some() && event.delta != 0.0 {
            self.stop();
            self.zoom_to(self.zoom() * (1.0 + event.delta).clamp(0.5, 2.0), Some(at), false, cx);
        }
    }

    /// Whether the wheel did something with fixed pages, rather than turning them.
    pub(super) fn wheeled_pages(&mut self, event: &ScrollEvent, window: &Window, cx: &mut Context<Self>) -> bool {
        if self.fixed.is_none() {
            return false;
        }
        let edge = self.room(window).left;
        let at = (f32::from(event.position.x) - edge, f32::from(event.position.y) - top(window));
        let (x, y, is_wheel) = match event.delta {
            ScrollDelta::Lines(by) => (by.x, by.y, true),
            ScrollDelta::Pixels(by) => (f32::from(by.x), f32::from(by.y), false),
        };
        if event.modifiers.control {
            let by = if is_wheel { 1.18_f32.powf(y.clamp(-3.0, 3.0)) } else { (y * 0.006).clamp(-0.5, 0.5).exp() };
            if y != 0.0 {
                self.zoom_to(self.zoom() * by, Some(at), is_wheel, cx);
            }
            return true;
        }
        if self.scrolls() {
            // Up and down is the strip's own.
            if !is_wheel && x != 0.0 {
                self.pan(x, 0.0, cx);
            }
            return false;
        }
        let (above, below) = self.hidden();
        if above + below < 2.0 {
            return false;
        }
        if is_wheel {
            let under_way = self.rolling.target() - self.rolled;
            let has_more = if y < 0.0 { below - under_way > 2.0 } else { above + under_way > 2.0 };
            if has_more {
                self.roll(-y * 110.0, cx);
            } else if y != 0.0 {
                self.turn_pages(y < 0.0, y > 0.0, cx);
            }
            return true;
        }
        let starts = event.touch_phase == TouchPhase::Started || self.wheel_at.elapsed() > Duration::from_millis(220);
        let goes_beyond = y.abs() > x.abs() && if y < 0.0 { below < 2.0 } else { above < 2.0 };
        // Only a new stroke turns the page, not the rest of one that came to its end.
        if starts {
            self.turned_by_wheel = !goes_beyond && (x, y) != (0.0, 0.0);
            self.wheel = 0.0;
        }
        self.wheel_at = Instant::now();
        self.pan(x, y, cx);
        if goes_beyond && !self.turned_by_wheel {
            self.wheel += y;
            if self.wheel.abs() > 60.0 {
                self.turned_by_wheel = true;
                self.turn_pages(y < 0.0, y > 0.0, cx);
            }
        }
        true
    }

    /// The next or previous entry of the contents.
    pub(super) fn go_entry(&mut self, forward: bool, cx: &mut Context<Self>) {
        let here = self.place.0;
        let mut pages = self.toc().iter().map(|entry| entry.chapter);
        let to = if forward { pages.filter(|&page| page > here).min() } else { pages.by_ref().filter(|&page| page < here).max() };
        let last = self.book.as_ref().map_or(0, |book| book.weights.len().saturating_sub(1));
        self.go((to.unwrap_or(if forward { last } else { 0 }), 0), cx);
    }

    // Pictures of the pages.

    pub(super) fn tile_came(&mut self, tile: Tile, finish: Finish, picture: Option<Arc<RenderImage>>) {
        let Some(fixed) = self.fixed.as_mut().filter(|fixed| fixed.finish == finish) else { return };
        fixed.wanted.retain(|wanted| *wanted != tile);
        fixed.tiles.insert(tile, picture);
    }

    /// How many pixels a page has at a width. A comic has no more than its own.
    fn pixels(&self, page: usize, width: f32, scale: f32) -> Option<(u32, u32)> {
        let fixed = self.fixed.as_ref()?;
        let own = fixed.raw.get(&page)?.size;
        let wide = (width * scale).round().max(1.0);
        let wide = if fixed.kind.is_comic { wide.min(own.0) } else { wide };
        Some((wide as u32, ((wide * own.1 / own.0).round() as u32).max(1)))
    }

    /// Has the pages on the sheet drawn, then those that come next. Lets go of
    /// the ones that are far away.
    pub(super) fn ask_for_tiles(&mut self, colors: Palette, now: Instant, window: &mut Window) {
        let print = Print { ink: colors.ink, paper: colors.paper, dark: colors.dark };
        let (is_printed, white) = (self.worn.print, warm_white(self.worn.warmth));
        let crop = self.format.as_ref().is_some_and(crops);
        let Some(fixed) = &mut self.fixed else { return };
        let finish = Finish { print: (is_printed && !fixed.kind.is_comic).then_some(print), white, crop };
        if finish != fixed.finish {
            fixed.drop_all(window);
            fixed.finish = finish;
        }
        if fixed.changed.is_some_and(|at| now.saturating_duration_since(at) < SETTLED) && fixed.has_picture() {
            return window.request_animation_frame();
        }
        let (Some(fixed), Some(shown)) = (&self.fixed, &self.shown) else { return };
        let (scale, zoom) = (window.scale_factor(), fixed.now);
        let (width, height) = (self.desk.width, self.desk.height + TOP + FOOT);
        let part = |piece: &Piece, reach: f32| {
            let pixels = self.pixels(piece.laid.chapter, piece.laid.size.0, scale)?;
            let by = pixels.0 as f32 / piece.laid.size.0;
            let view = [-reach - piece.left, -reach - piece.top, width + reach - piece.left, height + reach - piece.top].map(|side| side * by);
            Some(cut(piece.laid.chapter, pixels, view))
        };
        let whole = |page: usize, width: f32| self.pixels(page, width, scale).map(|pixels| cut(page, pixels, [0.0, 0.0, f32::MAX, f32::MAX]));
        let pieces = self.pieces(shown, false);
        let seen: Vec<Tile> = pieces.iter().filter_map(|piece| part(piece, 0.0)).flatten().collect();
        let mut all = seen.clone();
        all.extend(pieces.iter().filter_map(|piece| part(piece, REACH)).flatten());
        // A small copy, for the parts that are not drawn yet while moving around.
        if zoom > 1.3 && !fixed.is_long {
            all.extend(pieces.iter().filter_map(|piece| whole(piece.laid.chapter, piece.laid.size.0 / zoom)).flatten());
        }
        let visible: Vec<usize> = pieces.iter().map(|piece| piece.laid.chapter).collect();
        let mut stays = visible.clone();
        if shown.y.is_some() {
            all.extend(self.pieces(shown, true).iter().filter_map(|piece| part(piece, height)).flatten());
        } else if let Some(pages) = visible.last().and_then(|last| self.spread_of(last + 1)) {
            let sizes: Vec<_> = pages.clone().map(|page| fixed.raw[&page].size).collect();
            let next = plates::arrange(pages.start, &sizes, fixed.fold(), fixed.room, if zoom > 1.3 { 1.0 } else { zoom }, &mut (0.0, 0.0), false);
            all.extend(next.iter().filter_map(|plate| whole(plate.page, plate.width)).flatten());
            // The ones just read may be turned back to.
            stays.extend(visible.first().into_iter().flat_map(|first| first.saturating_sub(2)..*first));
        }
        let mut missing: Vec<Tile> = Vec::new();
        for tile in &all {
            if !fixed.tiles.contains_key(tile) && !missing.contains(tile) {
                missing.push(*tile);
            }
        }
        let is_sharp = seen.iter().all(|tile| fixed.tiles.contains_key(tile));
        let leaving: Vec<usize> = self.leaving.iter().flat_map(|spread| self.pieces(spread, false)).map(|piece| piece.laid.chapter).collect();
        let is_kept = |tile: &Tile| {
            let is_near = stays.contains(&tile.page) && (!is_sharp || !visible.contains(&tile.page));
            is_near || leaving.contains(&tile.page) || all.contains(tile)
        };
        let gone: Vec<Tile> = fixed.tiles.keys().filter(|tile| !is_kept(tile)).copied().collect();
        let Some(fixed) = &mut self.fixed else { return };
        for picture in gone.iter().filter_map(|tile| fixed.tiles.remove(tile)).flatten() {
            _ = window.drop_image(picture);
        }
        if missing != fixed.wanted && self.going.is_none() {
            _ = self.asks.send(Ask::Tiles(missing.clone(), finish));
            self.drawing.stop_unless(&missing);
            fixed.wanted = missing;
        }
    }

    pub(super) fn is_zooming(&self, now: Instant) -> bool {
        self.fixed.as_ref().is_some_and(|fixed| !fixed.zoom.is_done(now))
    }

    pub(super) fn plates(&self, colors: Palette, scale: f32, now: Instant) -> impl IntoElement + use<> {
        let part = self.turning.at(now);
        let way = if self.forward { 1.0 } else { -1.0 };
        let is_leaving = part < 0.4 && self.leaving.is_some();
        let (spread, opacity, shift) = if is_leaving {
            (self.leaving.as_ref(), 1.0 - part / 0.4, -8.0 * way * part)
        } else {
            let there = if self.leaving.is_some() { (part - 0.4) / 0.6 } else { 1.0 };
            (self.shown.as_ref(), there, 8.0 * way * (1.0 - there))
        };
        let tiles = self.fixed.as_ref().map(|fixed| &fixed.tiles);
        let mut sheets = Vec::new();
        for piece in spread.map(|spread| self.pieces(spread, false)).unwrap_or_default() {
            let (width, height) = piece.laid.size;
            let mut parts: Vec<(Tile, Arc<RenderImage>)> =
                tiles.into_iter().flatten().filter(|(tile, _)| tile.page == piece.laid.chapter).filter_map(|(tile, picture)| Some((*tile, picture.clone()?))).collect();
            // Those of the right size come last, and so on top.
            let pixels = self.pixels(piece.laid.chapter, width, scale).map_or(1.0, |pixels| pixels.0 as f32);
            let away = |tile: &Tile| (tile.whole as f32 / pixels).max(pixels / tile.whole as f32);
            parts.sort_by(|a, b| away(&b.0).total_cmp(&away(&a.0)));
            sheets.push((piece.left + shift, piece.top, width, height, parts, self.tints(&piece, colors)));
        }
        let paint = move |bounds: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
            for (left, top, width, height, parts, tints) in &sheets {
                let origin = bounds.origin + point(px(*left), px(*top));
                if parts.is_empty() {
                    window.paint_quad(fill(Bounds::new(origin, size(px(*width), px(*height))), color(colors.surface).opacity(0.5)));
                }
                for (tile, picture) in parts {
                    let by = width / tile.whole as f32;
                    let at = origin + point(px(tile.left as f32 * by), px(tile.top as f32 * by));
                    let area = Bounds::new(at, size(px(tile.width as f32 * by), px(tile.height as f32 * by)));
                    _ = window.paint_image(area, area, gpui::Corners::default(), picture.clone(), 0, false);
                }
                tints.iter().for_each(|tint| tint.paint(origin, 1.0, window));
            }
            // Pictures cannot fade, but the paper can cover them.
            if opacity < 1.0 {
                window.paint_quad(fill(bounds, color(colors.paper).opacity(1.0 - opacity)));
            }
        };
        canvas(|_, _, _| (), paint).size_full()
    }

    /// Said on pages that cannot be drawn.
    pub(super) fn damaged(&self, colors: Palette) -> Vec<gpui::Div> {
        let (Some(fixed), Some(shown)) = (&self.fixed, &self.shown) else { return Vec::new() };
        let is_damaged = |piece: &Piece| fixed.tiles.iter().any(|(tile, picture)| tile.page == piece.laid.chapter && picture.is_none());
        self.pieces(shown, false).iter().filter(|piece| is_damaged(piece)).map(|piece| {
            div().absolute().left(px(piece.left)).top(px(piece.top)).w(px(piece.laid.size.0)).h(px(piece.laid.size.1)).p(px(20.0))
                .flex().items_center().justify_center().text_center().text_size(px(14.0)).text_color(color(colors.muted))
                .child(format!("Page {} is damaged and cannot be shown.", piece.laid.chapter + 1))
        }).collect()
    }

    /// Which pages are on the sheet, and how large if not whole.
    pub(super) fn page_numbers(&self) -> Option<String> {
        let shown = self.shown.as_ref().filter(|_| self.fixed.is_some())?;
        let count = self.book.as_ref()?.weights.len();
        let first = shown.plates.first().map_or(self.place.0, |piece| piece.laid.chapter) + 1;
        let last = shown.plates.last().map_or(first, |piece| piece.laid.chapter + 1);
        let pages = if last > first { format!("{first}–{last} of {count}") } else { format!("{first} of {count}") };
        let zoom = (self.zoom() * 100.0).round();
        Some(if zoom == 100.0 { pages } else { format!("{pages}    {zoom}% size") })
    }
}
