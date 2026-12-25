//! The look back at a month or a year, a page at a time like a story. Pages go
//! on by themselves; holding one keeps it. The last is a picture to keep.
//! This is the one place in Recto that is allowed to celebrate.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Bounds, ClickEvent, Context, CursorStyle, Div, Entity, EventEmitter, FocusHandle, FontWeight, Hsla, KeyDownEvent, MouseButton, PathBuilder, Pixels, Render, RenderImage, SharedString,
    Stateful, Task, Window, canvas, div, fill, img, linear_color_stop, linear_gradient, point, prelude::*, px, relative, size,
};
use image::{Rgba, RgbaImage};

use crate::dates::{date, duration, of};
use crate::diary::Speed;
use crate::facts::{Facts, NOVEL_WORDS, short_time};
use crate::home::{Home, cloth, shown_title};
use crate::page;
use crate::picture::{Letters, Picture, turned};
use crate::press::Button;
use crate::quote::shortened;
use crate::settings::FAMILIES;
use crate::theme::{Palette, color};
use crate::worker::on_screen;

const INK: u32 = 0xFFF4E6;
const GOLD: u32 = 0xF0BE6A;
const RUST: u32 = 0x8A3B22;
const TEAL: u32 = 0x2E4F4B;
const PLUM: u32 = 0x5A3049;
const OLIVE: u32 = 0x4B5530;
const NAVY: u32 = 0x33405A;
const UMBER: u32 = 0x6E4527;
const ESPRESSO: u32 = 0x2A211C;
/// The looks the picture can have besides the reader's own theme.
const LOOKS: [u32; 6] = [RUST, ESPRESSO, TEAL, PLUM, NAVY, OLIVE];
const PAPERS: [u32; 6] = [GOLD, INK, 0xE59A8C, 0xA9C08A, 0x9CC1D6, 0xE07A4F];

/// Seconds a page stays, unless it is held.
const STAYS: f32 = 7.0;
const FALLS: f32 = 3.4;
/// As the phone draws it, for stories.
const WIDTH: u32 = 1080;
const HEIGHT: u32 = 1920;
const COVER: (f32, f32) = (250.0, 370.0);

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Leaf {
    Opening,
    Time,
    Rhythm,
    Books,
    Finished,
    Pace,
    Kept,
    Summary,
}

impl Leaf {
    fn color(self) -> u32 {
        match self {
            Leaf::Opening | Leaf::Summary => ESPRESSO,
            Leaf::Time => RUST,
            Leaf::Rhythm => TEAL,
            Leaf::Books => UMBER,
            Leaf::Finished => PLUM,
            Leaf::Pace => NAVY,
            Leaf::Kept => OLIVE,
        }
    }

    fn all(facts: &Facts) -> Vec<Self> {
        let has = [true, true, facts.days.len() >= 2, !facts.books.is_empty(), !facts.finished.is_empty(), facts.speed.is_some(), facts.highlights > 0, true];
        let all = [Leaf::Opening, Leaf::Time, Leaf::Rhythm, Leaf::Books, Leaf::Finished, Leaf::Pace, Leaf::Kept, Leaf::Summary];
        all.into_iter().zip(has).filter(|(_, has)| *has).map(|(leaf, _)| leaf).collect()
    }
}

pub fn mix(from: u32, to: u32, part: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |all, shift| {
        let (from, to) = ((from >> shift & 255) as f32, (to >> shift & 255) as f32);
        (all << 8) | (from + (to - from) * part.clamp(0.0, 1.0)).round() as u32
    })
}

fn deeper(tone: u32) -> u32 {
    mix(tone, 0, 0.38)
}

/// Cream and gold on a deep, warm color, like book cloth.
fn story(paper: u32) -> Palette {
    Palette { name: "Story", paper, surface: mix(paper, INK, 0.08), ink: INK, muted: mix(paper, INK, 0.74), line: mix(paper, INK, 0.18), accent: GOLD, on_accent: 0x2A1A10, dark: true }
}

/// From 0 to 1, beginning and ending softly.
fn ease(time: f32, delay: f32, length: f32) -> f32 {
    let part = ((time - delay) / length).clamp(0.0, 1.0);
    if part < 0.5 { 4.0 * part.powi(3) } else { 1.0 - (2.0 - 2.0 * part).powi(3) / 2.0 }
}

fn many(count: i64, one: &str, more: &str) -> String {
    if count == 1 { format!("1 {one}") } else { format!("{count} {more}") }
}

fn day(number: i64) -> String {
    date(number).strftime("%-d %B").to_string()
}

/// Where a speed lies between slow and fast reading.
fn on_dial(speed: Speed) -> f32 {
    let (slow, fast) = if speed.is_words { (100.0, 400.0) } else { (150.0, 900.0) };
    ((speed.a_minute as f32 - slow) / (fast - slow)).clamp(0.03, 0.97)
}

pub enum Back {
    Close,
    Save(Arc<RgbaImage>, String),
}

/// Covers turned by some degrees, as only pictures of them can be.
type Sprites = HashMap<(i64, bool), Arc<RenderImage>>;

pub struct Review {
    pub focus: FocusHandle,
    home: Entity<Home>,
    facts: Arc<Facts>,
    leaves: Vec<Leaf>,
    at: usize,
    /// The color of the page before.
    before: u32,
    shown_at: Instant,
    held_at: Option<Instant>,
    /// Kept by a key rather than by the pointer.
    is_kept: bool,
    /// Every cover for the pictures, once all are known.
    covers: Option<Arc<HashMap<i64, RgbaImage>>>,
    sprites: Sprites,
    looks: Vec<Palette>,
    look: usize,
    picture: Option<(Arc<RgbaImage>, Arc<RenderImage>)>,
    _draws: Task<()>,
    _turns: Task<()>,
    /// One size for everything, by the window.
    unit: f32,
}

impl EventEmitter<Back> for Review {}

/// A cover as pixels, or cloth with the title where a book has none.
fn cover(title: &str, known: Option<&RenderImage>) -> RgbaImage {
    if let Some(picture) = known {
        let size = picture.size(0);
        let copy = picture.as_bytes(0).and_then(|bytes| RgbaImage::from_raw(size.width.0.max(0) as u32, size.height.0.max(0) as u32, bytes.to_vec()));
        if let Some(mut copy) = copy.filter(|copy| copy.width() > 0 && copy.height() > 0) {
            // The screen has blue first.
            copy.pixels_mut().for_each(|Rgba(pixel)| pixel.swap(0, 2));
            return copy;
        }
    }
    let tone = cloth(title);
    let mut made = Picture::new(250, 370, tone, tone);
    let letters = Letters::new(FAMILIES[0].1, 27.0, 0xFFF6E9);
    let page = made.set(&shown_title(title), letters, 200.0, 1.35);
    made.page(&page, 26.0, 26.0, letters);
    made.done()
}

impl Review {
    pub fn new(facts: Box<Facts>, home: Entity<Home>, own: Palette, cx: &mut Context<Self>) -> Self {
        // Covers come to the desk.
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        let leaves = Leaf::all(&facts);
        let looks = LOOKS.into_iter().map(story).chain([own]).collect();
        Self {
            focus: cx.focus_handle(), home, facts: facts.into(), leaves, at: 0, before: ESPRESSO, shown_at: Instant::now(), held_at: None, is_kept: false, covers: None, sprites: HashMap::new(),
            looks, look: 0, picture: None, _draws: Task::ready(()), _turns: Task::ready(()), unit: 1.0,
        }
    }

    fn turn(&mut self, to: usize, cx: &mut Context<Self>) {
        if to != self.at && to < self.leaves.len() {
            self.before = self.leaves[self.at].color();
            (self.at, self.shown_at, self.held_at, self.is_kept) = (to, Instant::now(), None, false);
        }
        cx.notify();
    }

    fn hold(&mut self, cx: &mut Context<Self>) {
        self.held_at.get_or_insert_with(Instant::now);
        cx.notify();
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        if let Some(held) = self.held_at.take() {
            self.shown_at += held.elapsed();
        }
        cx.notify();
    }

    pub fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => cx.emit(Back::Close),
            "right" | "down" | "enter" | "pagedown" => self.turn(self.at + 1, cx),
            "left" | "up" | "backspace" | "pageup" if self.at > 0 => self.turn(self.at - 1, cx),
            "home" => self.turn(0, cx),
            "space" => {
                self.is_kept = !self.is_kept;
                if self.is_kept { self.hold(cx) } else { self.let_go(cx) }
            }
            _ => {}
        }
    }

    /// Makes the pictures once every cover is there.
    fn gather(&mut self, cx: &mut Context<Self>) {
        if self.covers.is_some() {
            return;
        }
        let shelf: Vec<(i64, String)> = self.facts.shelf().into_iter().take(12).map(|book| (book.id, book.title.clone())).chain(self.facts.finished.iter().rev().take(7).map(|book| (book.id, book.title.clone()))).collect();
        let known: Vec<_> = self.home.update(cx, |home, _| shelf.iter().map(|(id, _)| home.large_cover(*id)).collect());
        if known.iter().any(Option::is_none) {
            return;
        }
        let covers: HashMap<i64, RgbaImage> = shelf.iter().zip(known).map(|((id, title), known)| (*id, cover(title, known.flatten().as_deref()))).collect();
        let covers = Arc::new(covers);
        self.covers = Some(covers.clone());
        self.draw(cx);
        // The hand of cards, and the book that was read the most.
        let hand = hand(self.facts.finished.iter().rev().take(7).map(|book| book.id).collect());
        let first = self.facts.books.first().map(|book| book.id);
        let work = cx.background_executor().spawn(async move {
            let turned = |id: i64, degrees: f32| Some(on_screen(turned(covers.get(&id)?, COVER, degrees)));
            let mut all: Vec<_> = hand.into_iter().filter_map(|(id, off)| Some(((id, false), turned(id, off * 7.0)?))).collect();
            all.extend(first.and_then(|id| Some(((id, true), turned(id, -4.0)?))));
            all
        });
        self._turns = cx.spawn(async move |this, cx| {
            let all = work.await;
            _ = this.update(cx, |this, cx| {
                this.sprites = all.into_iter().collect();
                cx.notify();
            });
        });
    }

    fn draw(&mut self, cx: &mut Context<Self>) {
        let (Some(covers), facts, colors) = (self.covers.clone(), self.facts.clone(), self.looks[self.look]) else { return };
        let work = cx.background_executor().spawn(async move {
            let picture = draw(&facts, colors, &covers);
            (Arc::new(picture.clone()), on_screen(picture))
        });
        self._draws = cx.spawn(async move |this, cx| {
            let picture = work.await;
            _ = this.update(cx, |this, cx| {
                this.picture = Some(picture);
                cx.notify();
            });
        });
    }

    /// Lets go of what only this needed.
    pub fn leave(&mut self, window: &mut Window) {
        for picture in self.sprites.drain().map(|(_, picture)| picture).chain(self.picture.take().map(|(_, picture)| picture)) {
            _ = window.drop_image(picture);
        }
    }

    // Drawing.

    fn px(&self, size: f32) -> Pixels {
        px((size * self.unit).round())
    }

    fn big(&self, text: impl Into<SharedString>) -> Div {
        div().font_family(FAMILIES[0].1).text_size(self.px(92.0)).line_height(relative(1.08)).child(text.into())
    }

    fn label(&self, text: &str) -> Div {
        div().text_size(self.px(14.0)).font_weight(FontWeight::BOLD).text_color(color(GOLD)).child(text.to_owned())
    }

    fn say(&self, text: impl Into<SharedString>, muted: Hsla) -> Div {
        div().mt(self.px(10.0)).text_size(self.px(21.0)).line_height(relative(1.4)).text_color(muted).child(text.into())
    }

    /// Rises into place.
    fn rise(&self, what: Div, seen: f32) -> Div {
        div().relative().top(self.px(22.0 * (1.0 - seen))).opacity(seen).child(what)
    }

    fn leaf(&mut self, leaf: Leaf, time: f32, colors: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        match leaf {
            Leaf::Opening => self.opening(time, colors),
            Leaf::Time => self.time(time, colors),
            Leaf::Rhythm => self.rhythm(time, colors),
            Leaf::Books => self.books(time, colors, window, cx),
            Leaf::Finished => self.finished(time, colors),
            Leaf::Pace => self.pace(time, colors),
            Leaf::Kept => self.kept(time, colors),
            Leaf::Summary => self.summary(time, colors, window, cx),
        }
    }

    fn opening(&self, time: f32, colors: Palette) -> Div {
        let facts = &self.facts;
        let (name, more) = (ease(time, 0.1, 0.9), ease(time, 0.6, 0.7));
        let about = [many(facts.books.len() as i64, "book", "books"), short_time(facts.seconds), many(facts.days.len() as i64, "day", "days")].join("  ·  ");
        div().size_full().flex().flex_col().justify_end().pb(self.px(40.0))
            .child(self.rise(self.label(if facts.is_year { "Your year in reading" } else { "Your month in reading" }), name))
            .child(self.rise(self.big(facts.name.clone()).text_size(self.px(if facts.is_year { 190.0 } else { 112.0 })), name))
            .child(self.rise(self.say(about, color(colors.muted)), more))
    }

    /// The covers read, drifting slowly up and down behind the first page.
    fn wall(&self, time: f32, scale: f32, window: &Window, cx: &mut Context<Self>) -> Div {
        const WIDE: f32 = 150.0;
        const GAP: f32 = 18.0;
        let shelf: Vec<(i64, String)> = self.facts.shelf().into_iter().take(40).map(|book| (book.id, book.title.clone())).collect();
        let (width, height) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
        let (columns, rows) = ((width / (WIDE + GAP)).ceil() as usize + 1, (height / (WIDE * 1.5 + GAP)).ceil() as usize + 2);
        let mut wall = div().absolute().inset_0().overflow_hidden().flex().gap(px(GAP));
        if shelf.is_empty() {
            return wall;
        }
        // How far on the next column begins, so that every book comes by.
        let shares = |step: usize| (2..=step).any(|by| step.is_multiple_of(by) && shelf.len().is_multiple_of(by));
        let step = (2..shelf.len()).find(|step| !shares(*step)).unwrap_or(1);
        for column in 0..columns {
            let drift = (time / 16.0 * std::f32::consts::PI).sin() * 110.0 * if column % 2 == 0 { 1.0 } else { -1.0 };
            let mut stack = div().relative().flex_none().w(px(WIDE)).top(px(drift - 160.0 + if column % 2 == 0 { 0.0 } else { 90.0 })).flex().flex_col().gap(px(GAP));
            for row in 0..rows {
                // So that the same book is not beside itself, if there are a few.
                let (id, title) = &shelf[(column * step + row) % shelf.len()];
                stack = stack.child(self.home.update(cx, |home, _| home.cover_of(*id, title, WIDE, story(ESPRESSO), scale)));
            }
            wall = wall.child(stack);
        }
        wall
    }

    fn time(&self, time: f32, colors: Palette) -> Div {
        let facts = &self.facts;
        let (read, later) = (facts.days.len() as i64, ease(time, 1.4, 0.7));
        let each = if read > 1 { format!(", {} on each", duration(facts.seconds / read)) } else { String::new() };
        let counted = (facts.seconds as f32 * ease(time, 0.15, 1.4)) as i64;
        let labels: Vec<String> = if facts.is_year { MONTHS.iter().map(|month| month[..3].into()).collect() } else { (1..=facts.parts.len()).map(|day| if day % 5 == 1 || self.unit > 0.9 { day.to_string() } else { String::new() }).collect() };
        let notes = [
            facts.month.map(|month| format!("{} was the busiest month.", MONTHS[month])),
            facts.busiest.filter(|_| read > 1).map(|(on, seconds)| format!("The most in one day was {}, on {}.", duration(seconds), day(on))),
            facts.amount(),
        ];
        div().child(self.label("Time spent reading")).child(self.big(if counted < 60 { "0 min".into() } else { short_time(counted) }).mt(self.px(8.0)))
            .child(self.rise(self.say(format!("on {read} of {}{each}", many(facts.passed, "day", "days")), color(colors.muted)), ease(time, 0.4, 0.7)))
            .child(self.bars(&facts.parts, &labels, ease(time, 0.3, 1.5), 190.0, colors).mt(self.px(38.0)))
            .child(self.rise(div().mt(self.px(26.0)).flex().flex_col().gap(self.px(8.0)).text_size(self.px(18.0)).children(notes.into_iter().flatten().map(|note| div().child(note))), later))
    }

    /// Bars that grow from the left, the tallest in gold.
    fn bars(&self, values: &[i64], labels: &[String], grown: f32, height: f32, colors: Palette) -> Div {
        let values = values.to_vec();
        let (count, most) = (values.len().max(1), values.iter().copied().max().unwrap_or(0).max(1));
        let wide = f32::from(self.px(30.0));
        let drawing = canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, (), window, _| {
            let (slot, high) = (f32::from(bounds.size.width) / count as f32, f32::from(bounds.size.height));
            let width = (slot * 0.62).min(wide);
            let top = values.iter().position(|value| *value == most);
            for (at, &value) in values.iter().enumerate() {
                let part = ease(grown * 1.6 - at as f32 / count as f32 * 0.6, 0.0, 1.0);
                let tall = (if value > 0 { (high * value as f32 / most as f32).max(width) } else { width }) * part;
                let tone = if Some(at) == top { color(GOLD) } else { color(colors.ink).opacity(if value > 0 { 0.6 } else { 0.14 }) };
                let origin = point(bounds.left() + px(slot * at as f32 + (slot - width) / 2.0), bounds.bottom() - px(tall));
                window.paint_quad(fill(Bounds::new(origin, size(px(width), px(tall))), tone).corner_radii(px((width / 2.0).min(tall / 2.0))));
            }
        });
        let names = labels.iter().map(|label| div().flex_1().min_w_0().flex().justify_center().child(div().flex_none().child(label.clone())));
        div().child(div().h(self.px(height)).child(drawing.size_full())).child(div().mt(self.px(8.0)).flex().text_size(self.px(13.0)).text_color(color(colors.muted)).children(names))
    }

    fn rhythm(&self, time: f32, colors: Palette) -> Div {
        let facts = &self.facts;
        let later = ease(time, 1.2, 0.7);
        let run = (facts.run.0 as f32 * ease(time, 0.15, 1.0)).round() as i64;
        let share = (facts.days.len() as i64 * 100 / facts.passed.max(1)).clamp(1, 100);
        let fact = |number: String, name: &str| {
            div().flex_1().p(self.px(16.0)).rounded(self.px(14.0)).bg(color(colors.ink).opacity(0.08))
                .child(div().font_family(FAMILIES[0].1).text_size(self.px(30.0)).line_height(relative(1.2)).child(number)).child(div().text_size(self.px(14.0)).text_color(color(colors.muted)).child(name.to_owned()))
        };
        let figures = div().flex().gap(self.px(14.0))
            .child(fact(facts.days.len().to_string(), if facts.days.len() == 1 { "day read" } else { "days read" }))
            .child(fact(format!("{share}%"), if facts.is_year { "of the year" } else { "of the month" }))
            .children(facts.busiest.map(|(on, _)| fact(day(on), "the busiest day")))
            .children(facts.weekday.map(|weekday| fact(format!("{}s", DAYS[weekday]), "are your reading days")));
        let words = div().child(self.label("Your rhythm")).child(self.big(many(run, "day", "days")).mt(self.px(8.0)))
            .child(self.rise(self.say(if facts.run.0 > 1 { "in a row, your longest run, in gold" } else { "read here and there" }, color(colors.muted)), ease(time, 0.4, 0.7)));
        let days = self.calendar(ease(time, 0.2, 1.6), colors);
        // A month is as high as it is wide, so it stands beside the words.
        let both = if facts.is_year { div().child(words).child(days.mt(self.px(34.0))) } else { div().flex().items_center().gap(self.px(60.0)).child(words.flex_1()).child(days.flex_none().w(self.px(380.0))) };
        both.map(|both| div().child(both)).child(self.rise(figures.mt(self.px(34.0)), later))
    }

    /// Every day as a square: read days lit, the longest run in gold.
    fn calendar(&self, sweep: f32, colors: Palette) -> Div {
        let facts = self.facts.clone();
        let lead = i64::from(date(facts.first).weekday().to_monday_zero_offset());
        let total = facts.end - facts.first;
        let weeks = (lead + total + 6) / 7;
        let is_year = facts.is_year;
        let (across, down) = if is_year { (weeks, 7) } else { (7, weeks) };
        let drawing = canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, (), window, _| {
            let cell = f32::from(bounds.size.width) / across as f32;
            let inner = cell * 0.84;
            let most = facts.busiest.map_or(1, |(_, seconds)| seconds).max(1) as f32;
            for index in 0..total {
                let (place, on) = (index + lead, facts.first + index);
                let (column, row) = if is_year { (place / 7, place % 7) } else { (place % 7, place / 7) };
                let shown = ((sweep * 1.3 - place as f32 / (total + lead) as f32) / 0.3).clamp(0.0, 1.0);
                let seconds = facts.days.get(&on).copied().unwrap_or(0);
                let is_run = facts.run.0 > 1 && (facts.run.1 - facts.run.0 + 1..=facts.run.1).contains(&on);
                let tone = match seconds {
                    _ if is_run => color(GOLD),
                    1.. => color(colors.ink).opacity(0.35 + 0.65 * (seconds as f32 / most).sqrt()),
                    _ => color(colors.ink).opacity(0.1),
                };
                let origin = bounds.origin + point(px(column as f32 * cell), px(row as f32 * cell));
                window.paint_quad(fill(Bounds::new(origin, size(px(inner), px(inner))), tone.opacity(shown)).corner_radii(px(inner * 0.28)));
            }
        });
        let mut shape = div().w_full();
        shape.style().aspect_ratio = Some(across as f32 / down as f32);
        div().child(shape.child(drawing.size_full()))
    }

    fn books(&self, time: f32, colors: Palette, window: &Window, cx: &mut Context<Self>) -> Div {
        let facts = &self.facts;
        let Some(top) = facts.books.first() else { return div() };
        let first = ease(time, 0.1, 0.8);
        let share = (top.seconds * 100 / facts.seconds.max(1)).min(100);
        let picture = self.sprites.get(&(top.id, true)).map(|picture| self.sprite(picture, 0.6 + 0.1 * first).opacity(first));
        let words = div().flex_1().min_w_0()
            .child(div().font_family(FAMILIES[0].1).text_size(self.px(46.0)).line_height(relative(1.15)).line_clamp(3).child(shown_title(&top.title)))
            .when(!top.author.is_empty(), |words| words.child(div().mt(self.px(6.0)).text_size(self.px(19.0)).text_color(color(colors.muted)).truncate().child(top.author.clone())))
            .child(div().mt(self.px(14.0)).text_size(self.px(24.0)).text_color(color(GOLD)).child(duration((top.seconds as f32 * ease(time, 0.4, 1.2)) as i64)))
            .when(facts.books.len() > 1, |words| words.child(div().mt(self.px(4.0)).text_size(self.px(17.0)).text_color(color(colors.muted)).child(format!("{share}% of all your reading"))));
        let rest = facts.books.iter().skip(1).take(4).enumerate().map(|(at, book)| {
            let shown = ease(time, 0.7 + at as f32 * 0.16, 0.6);
            let cover = self.home.update(cx, |home, _| home.cover_of(book.id, &book.title, f32::from(self.px(38.0)), colors, window.scale_factor()));
            div().relative().left(self.px(70.0 * (1.0 - shown))).opacity(shown).flex().items_center().gap(self.px(18.0)).py(self.px(7.0))
                .child(div().w(self.px(20.0)).font_family(FAMILIES[0].1).text_size(self.px(24.0)).text_color(color(GOLD)).child((at + 2).to_string()))
                .child(cover)
                .child(div().flex_1().min_w_0().child(div().text_size(self.px(18.0)).truncate().child(shown_title(&book.title)))
                    .child(div().mt(self.px(8.0)).h(self.px(4.0)).rounded_full().bg(color(colors.ink).opacity(0.16)).child(div().h_full().rounded_full().bg(color(GOLD)).w(relative((book.seconds as f32 / top.seconds.max(1) as f32 * shown).clamp(0.0, 1.0))))))
                .child(div().w(self.px(90.0)).flex_none().text_right().text_size(self.px(16.0)).text_color(color(colors.muted)).child(short_time(book.seconds)))
        });
        div().child(self.label("Read the most")).child(div().flex().items_center().gap(self.px(20.0)).ml(self.px(-34.0)).children(picture).child(words)).child(div().mt(self.px(8.0)).children(rest))
    }

    /// A turned cover, as large as this share of its own size.
    fn sprite(&self, picture: &Arc<RenderImage>, scale: f32) -> Div {
        let size = picture.size(0);
        div().flex_none().w(self.px(size.width.0 as f32 * scale)).h(self.px(size.height.0 as f32 * scale)).child(img(picture.clone()).size_full())
    }

    fn finished(&self, time: f32, colors: Palette) -> Div {
        let facts = &self.facts;
        let count = (facts.finished.len() as f32 * ease(time, 0.15, 0.9)).round() as i64;
        let mut cards = div().relative().h(self.px(370.0)).w_full();
        for (at, (id, off)) in hand(facts.finished.iter().rev().take(7).map(|book| book.id).collect()).into_iter().enumerate() {
            let Some(picture) = self.sprites.get(&(id, false)) else { continue };
            let shown = ease(time, 0.25 + at as f32 * 0.13, 0.75);
            let (scale, size) = (0.74, picture.size(0));
            let middle = off * 108.0 * shown;
            cards = cards.child(self.sprite(picture, scale).absolute().left(relative(0.5)).ml(self.px(middle - size.width.0 as f32 * scale / 2.0)).top(self.px((1.0 - shown) * 420.0 + off * off * 6.0 - 20.0)).opacity(shown));
        }
        let last = facts.finished.last().map(|book| {
            let (title, on) = (shown_title(&book.title), of(book.finished_at).strftime("%-d %B"));
            if facts.finished.len() == 1 { format!("{title}, finished on {on}.") } else { format!("The last was {title}, on {on}.") }
        });
        div().child(self.label("Finished")).child(self.big(many(count, "book", "books")).mt(self.px(8.0)))
            .child(self.rise(self.say("from the first page to the last", color(colors.muted)), ease(time, 0.3, 0.7)))
            .child(cards.mt(self.px(20.0)))
            .children(last.map(|last| self.rise(div().text_size(self.px(18.0)).text_center().child(last), ease(time, 1.3, 0.7))))
    }

    fn pace(&self, time: f32, colors: Palette) -> Div {
        let Some(speed) = self.facts.speed else { return div() };
        let (at, thick) = (on_dial(speed) * ease(time, 0.2, 1.6), f32::from(self.px(18.0)));
        let dial = canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, (), window, _| {
            let radius = (f32::from(bounds.size.width) / 2.0).min(f32::from(bounds.size.height)) - thick;
            let middle = point(bounds.center().x, bounds.bottom() - px(thick / 2.0));
            let on = |part: f32, radius: f32| {
                let angle = std::f32::consts::PI * (1.0 - part);
                middle + point(px(angle.cos() * radius), px(-angle.sin() * radius))
            };
            let mut line = |points: Vec<gpui::Point<Pixels>>, wide: f32, tone: Hsla| {
                let mut path = PathBuilder::stroke(px(wide));
                for (index, &at) in points.iter().enumerate() {
                    if index == 0 { path.move_to(at) } else { path.line_to(at) }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, tone);
                }
            };
            let arc = |to: f32| (0..=60).map(|step| on(to * step as f32 / 60.0, radius)).collect::<Vec<_>>();
            line(arc(1.0), thick, color(colors.ink).opacity(0.14));
            line(arc(at.max(0.001)), thick, color(GOLD));
            for tick in 0..=10 {
                let (part, outer) = (tick as f32 / 10.0, radius - thick * 1.2);
                line(vec![on(part, outer), on(part, outer - thick * if tick % 5 == 0 { 0.9 } else { 0.45 })], 2.0, color(colors.ink).opacity(0.35));
            }
            line(vec![middle, on(at, radius - thick * 2.6)], thick * 0.25, color(colors.ink));
            let round = |middle, across: f32, tone| fill(Bounds::centered_at(middle, size(px(across), px(across))), tone).corner_radii(px(across / 2.0));
            window.paint_quad(round(middle, thick, color(colors.ink)));
            for (part, tone) in [(0.0, color(GOLD)), (at, color(GOLD))] {
                window.paint_quad(round(on(part, radius), thick, tone));
            }
        });
        let novel = duration(NOVEL_WORDS * if speed.is_words { 60 } else { 130 } / speed.a_minute.max(1));
        let later = ease(time, 1.5, 0.7);
        div().flex().flex_col().items_center().child(self.label("Your pace"))
            .child(div().mt(self.px(24.0)).w(self.px(560.0)).h(self.px(290.0)).child(dial.size_full()))
            .child(div().mt(self.px(8.0)).w(self.px(560.0)).flex().justify_between().text_size(self.px(14.0)).text_color(color(colors.muted)).child("slower").child("faster"))
            .child(self.big(((speed.a_minute as f32 * ease(time, 0.2, 1.6)) as i64).to_string()))
            .child(self.say(if speed.is_words { "words a minute" } else { "characters a minute" }, color(colors.muted)).mt(px(0.0)))
            .child(self.rise(self.say(format!("At this pace, a novel takes about {novel}."), color(colors.ink)).mt(self.px(24.0)), later))
    }

    fn kept(&self, time: f32, colors: Palette) -> Div {
        let (first, count) = (ease(time, 0.1, 0.9), self.facts.highlights);
        let Some((quote, title)) = &self.facts.kept else {
            return div().child(self.label("Kept")).child(self.big(((count as f32 * ease(time, 0.15, 1.4)) as i64).to_string()))
                .child(self.rise(self.say(if count == 1 { "passage highlighted" } else { "passages highlighted" }, color(colors.muted)), first));
        };
        let quote = shortened(quote).replace('\n', " ");
        let size = match quote.chars().count() { 0..=119 => 46.0, 120..=259 => 36.0, _ => 28.0 };
        div().child(self.label("A line you kept"))
            .child(self.rise(div().h(self.px(100.0)).font_family(FAMILIES[0].1).font_weight(FontWeight::BOLD).text_size(self.px(150.0)).line_height(relative(1.1)).text_color(color(GOLD)).child("“"), first))
            .child(self.rise(div().font_family(FAMILIES[0].1).text_size(self.px(size)).line_height(relative(1.38)).line_clamp(9).child(quote), first))
            .child(self.rise(self.say(shown_title(title), color(colors.muted)).mt(self.px(24.0)).font_family(FAMILIES[0].1).italic(), ease(time, 0.7, 0.7)))
            .child(self.rise(self.say(if count == 1 { "The one passage you highlighted.".to_owned() } else { format!("One of the {count} passages you highlighted.") }, color(GOLD)).mt(self.px(26.0)).text_size(self.px(17.0)), ease(time, 1.1, 0.7)))
    }

    fn summary(&self, time: f32, colors: Palette, window: &Window, cx: &mut Context<Self>) -> Div {
        let shown = ease(time, 0.0, 0.7);
        let beside = (f32::from(window.viewport_size().width) - 420.0) * HEIGHT as f32 / WIDTH as f32;
        let high = (f32::from(window.viewport_size().height) - 150.0).min(beside).clamp(200.0, 820.0) * (0.94 + 0.06 * shown);
        let look = self.looks[self.look];
        let picture = self.picture.as_ref().map(|(_, picture)| img(picture.clone()).size_full().rounded(px(14.0)));
        let card = div().flex_none().h(px(high)).w(px(high * WIDTH as f32 / HEIGHT as f32)).rounded(px(14.0)).bg(color(look.paper)).shadow_lg().children(picture);
        let swatches = self.looks.iter().enumerate().map(|(index, look)| {
            let is_chosen = index == self.look;
            div().id(("review look", index)).press("Colors of the picture", colors).aria_selected(is_chosen).size(px(40.0)).flex().items_center().justify_center().cursor(CursorStyle::PointingHand)
                .child(div().size(px(28.0)).rounded_full().bg(color(look.paper)).border(px(if is_chosen { 2.0 } else { 1.0 })).border_color(color(if is_chosen { GOLD } else { colors.line })).flex().items_center().justify_center()
                    .child(div().size(px(9.0)).rounded_full().bg(color(look.accent))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.look = index;
                    this.draw(cx);
                    cx.notify();
                }))
        });
        let quiet = |id: &'static str| div().id(id).press(id, colors).h(px(42.0)).px(px(16.0)).flex().items_center().rounded(px(8.0)).cursor(CursorStyle::PointingHand).text_size(px(15.0)).text_color(color(colors.muted))
            .hover(|word| word.text_color(color(INK)).bg(color(INK).opacity(0.1))).child(id);
        let words = div().id("beside the picture").on_click(|_, _, cx| cx.stop_propagation()).flex_none().w(px(300.0))
            .child(self.label("Your reading, on one picture"))
            .child(div().mt(px(8.0)).font_family(FAMILIES[0].1).text_size(px(38.0)).line_height(relative(1.15)).child(format!("That was {}", self.facts.name)))
            .child(div().mt(px(20.0)).ml(px(-6.0)).flex().flex_wrap().children(swatches))
            .child(div().mt(px(22.0)).flex().items_center().gap(px(6.0))
                .child(div().id("Save picture").press("Save picture", colors).h(px(42.0)).px(px(20.0)).flex().items_center().rounded(px(8.0)).cursor(CursorStyle::PointingHand).text_size(px(15.0)).bg(color(GOLD)).text_color(color(colors.on_accent)).child("Save picture")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some((picture, _)) = &this.picture {
                            cx.emit(Back::Save(picture.clone(), format!("{} in reading.png", this.facts.name)));
                        }
                    })))
                .child(quiet("Watch again").on_click(cx.listener(|this, _, _, cx| this.turn(0, cx)))))
            .child(div().mt(px(18.0)).text_size(px(13.0)).text_color(color(colors.muted)).child("It stays on this computer until you send it to someone."));
        div().size_full().flex().items_center().justify_center().gap(px(56.0)).opacity(shown).child(card).child(words)
    }
}

/// Books dealt out like a hand of cards: how far each is from the middle.
fn hand(books: Vec<i64>) -> Vec<(i64, f32)> {
    let middle = (books.len() as f32 - 1.0) / 2.0;
    books.into_iter().rev().enumerate().map(|(at, id)| (id, at as f32 - middle)).collect()
}

/// A number from 0 to 1 that looks like chance, always the same for one seed.
fn chance(seed: u32) -> f32 {
    let mut mixed = seed.wrapping_add(0x9E37_79B9);
    for by in [0x85EB_CA6B, 0xC2B2_AE35] {
        mixed = (mixed ^ (mixed >> 15)).wrapping_mul(by);
    }
    ((mixed ^ (mixed >> 16)) & 0xFFFF) as f32 / 65_535.0
}

/// Paper thrown up from both lower corners, once.
fn confetti(time: f32) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, (), window, _| {
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let fade = ((1.0 - time / FALLS) / 0.25).clamp(0.0, 1.0);
        for piece in 0..150_u32 {
            // Always the same, and yet each its own.
            let chance = |salt: u32| chance(piece * 16 + salt);
            let slows = 0.6 + chance(1) * 0.5;
            let thrown = (1.0 - (-time / slows).exp()) * slows;
            // Up fast, then slowed by the air and falling gently.
            let y = height * 1.02 - ((1.05 + chance(2) * 0.75) * thrown - 0.16 * time * time) * height;
            let across = (0.18 + chance(3) * 0.6) * thrown * height;
            let x = if piece % 2 == 0 { across } else { width - across };
            if y > height * 1.1 {
                continue;
            }
            let (wide, high) = (3.0 + chance(4) * 3.0, ((5.0 + chance(5) * 4.0) * (time * (6.0 + chance(6) * 8.0)).cos().abs()).max(0.6));
            let (sin, cos) = ((chance(7) * 720.0 - 360.0).to_radians() * time).sin_cos();
            let corner = |a: f32, b: f32| bounds.origin + point(px(x + a * wide * cos - b * high * sin), px(y + a * wide * sin + b * high * cos));
            let mut path = PathBuilder::fill();
            path.move_to(corner(-1.0, -1.0));
            [corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)].into_iter().for_each(|at| path.line_to(at));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color(PAPERS[(chance(8) * 5.99) as usize]).opacity(fade));
            }
        }
    }).absolute().inset_0()
}

/// Everything on one tall picture.
fn draw(facts: &Facts, colors: Palette, covers: &HashMap<i64, RgbaImage>) -> RgbaImage {
    const MARGIN: f32 = 96.0;
    let (serif, sans) = (FAMILIES[0].1, FAMILIES[1].1);
    let (wide, width) = (WIDTH as f32, WIDTH as f32 - 2.0 * MARGIN);
    let mut card = Picture::new(WIDTH, HEIGHT, colors.paper, mix(colors.paper, 0, if colors.dark { 0.38 } else { 0.07 }));
    let mut y = 250.0;
    let shelf: Vec<&RgbaImage> = facts.shelf().into_iter().take(5).filter_map(|book| covers.get(&book.id)).collect();
    if !shelf.is_empty() {
        let middle = (shelf.len() as f32 - 1.0) / 2.0;
        let mut order: Vec<usize> = (0..shelf.len()).collect();
        // The outer ones first, so that the middle lies on top.
        order.sort_by(|a, b| (*b as f32 - middle).abs().total_cmp(&(*a as f32 - middle).abs()));
        for at in order {
            let off = at as f32 - middle;
            card.lay(shelf[at], (wide / 2.0 + off * 160.0, 380.0 + off.abs() * 24.0), COVER, off * 8.0);
        }
        y = 720.0;
    }
    card.write(&facts.name, MARGIN, y, Letters { bold: true, ..Letters::new(sans, 40.0, colors.accent) }, width, 0.0);
    card.write("in reading", MARGIN, y + 124.0, Letters { italic: true, ..Letters::new(serif, 124.0, colors.ink) }, width, 0.0);
    let (days, finished) = (facts.days.len() as i64, facts.finished.len() as i64);
    let figures = [
        (short_time(facts.seconds), "read"),
        (days.to_string(), if days == 1 { "day with a book" } else { "days with a book" }),
        match finished {
            0 => (facts.highlights.to_string(), if facts.highlights == 1 { "passage marked" } else { "passages marked" }),
            1 => ("1".into(), "book finished"),
            _ => (finished.to_string(), "books finished"),
        },
        (facts.run.0.to_string(), if facts.run.0 == 1 { "day in a row" } else { "days in a row" }),
    ];
    for (at, (number, name)) in figures.iter().enumerate() {
        let (x, top) = (MARGIN + (at % 2) as f32 * width / 2.0, y + 300.0 + (at / 2) as f32 * 210.0);
        // "13 h 45 min" is long.
        let size = if number.chars().count() > 7 { 74.0 } else { 96.0 };
        card.write(number, x, top, Letters::new(serif, size, colors.ink), width / 2.0 - 20.0, 0.0);
        card.write(name, x, top + 54.0, Letters::new(sans, 32.0, colors.muted), width / 2.0 - 20.0, 0.0);
    }
    // The reading over the months, or the days.
    let (foot, high) = (y + 790.0, 170.0);
    let most = facts.parts.iter().copied().max().unwrap_or(0).max(1);
    let slot = width / facts.parts.len().max(1) as f32;
    let bar = (slot * 0.62).min(44.0);
    let top = facts.parts.iter().position(|seconds| *seconds == most);
    for (at, &seconds) in facts.parts.iter().enumerate() {
        let tall = if seconds > 0 { (high * seconds as f32 / most as f32).max(bar) } else { bar };
        let x = MARGIN + slot * at as f32 + (slot - bar) / 2.0;
        let (tone, opacity) = if Some(at) == top { (colors.accent, 1.0) } else { (colors.ink, if seconds > 0 { 0.55 } else { 0.13 }) };
        card.bar(Bounds::new(point(x, foot - tall), size(bar, tall)), bar / 2.0, tone, opacity);
        let label = if facts.is_year { MONTHS[at][..1].to_owned() } else if at % 7 == 0 { (at + 1).to_string() } else { continue };
        card.write(&label, x + bar / 2.0, foot + 44.0, Letters::new(sans, 26.0, colors.muted), 80.0, 0.5);
    }
    if let Some(book) = facts.books.first() {
        card.write("Read the most", MARGIN, foot + 140.0, Letters::new(sans, 30.0, colors.muted), width, 0.0);
        card.write(&shown_title(&book.title), MARGIN, foot + 202.0, Letters::new(serif, 48.0, colors.ink), width, 0.0);
    }
    card.sign(serif, colors.muted);
    card.done()
}

impl Render for Review {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.gather(cx);
        let moves = !cx.reduce_motion();
        let (width, height) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
        self.unit = (width / 1100.0).min(height / 800.0).clamp(0.45, 1.5);
        let last = self.leaves.len() - 1;
        let mut time = self.held_at.unwrap_or_else(Instant::now).saturating_duration_since(self.shown_at).as_secs_f32();
        if moves && self.at < last && self.held_at.is_none() && time >= STAYS {
            self.turn(self.at + 1, cx);
            time = 0.0;
        }
        let part = if self.at == last || !moves { 1.0 } else { time / STAYS };
        // The confetti falls on while a page is held no more than anything else.
        if moves && self.held_at.is_none() && (self.at < last || time < 5.0) {
            window.request_animation_frame();
        }
        let (leaf, time) = (self.leaves[self.at], if moves { time } else { 60.0 });
        let paper = mix(self.before, leaf.color(), ease(time, 0.0, 0.5));
        let colors = story(paper);
        let wall = (leaf == Leaf::Opening).then(|| {
            let tone = color(paper);
            div().absolute().inset_0().child(self.wall(time.min(STAYS), window.scale_factor(), window, cx))
                .child(div().absolute().inset_0().bg(tone.opacity(0.45)))
                .child(div().absolute().inset_0().bg(linear_gradient(0.0, linear_color_stop(tone, 0.12), linear_color_stop(tone.opacity(0.0), 1.0))))
        });
        let inside = self.leaf(leaf, time, colors, window, cx);
        let is_full = matches!(leaf, Leaf::Opening | Leaf::Summary);
        let wide = (width - 2.0 * f32::from(self.px(60.0)).max(20.0)).min(if is_full { 1100.0 } else { 860.0 } * self.unit.max(0.8));
        let marks = (0..self.leaves.len()).map(|at| {
            let filled = match at.cmp(&self.at) { std::cmp::Ordering::Less => 1.0, std::cmp::Ordering::Equal => part, std::cmp::Ordering::Greater => 0.0 };
            div().flex_1().h(px(3.0)).rounded_full().bg(color(INK).opacity(0.2)).child(div().h_full().rounded_full().bg(color(INK)).w(relative(filled)))
        });
        let close: Stateful<Div> = page::icon("close review", "close", "Close", false, colors).on_click(cx.listener(|_, _, _, cx| {
            cx.stop_propagation();
            cx.emit(Back::Close);
        }));
        div().id("review").track_focus(&self.focus).size_full().relative().overflow_hidden().font_family(FAMILIES[1].1).text_color(color(INK))
            .bg(linear_gradient(180.0, linear_color_stop(color(paper), 0.0), linear_color_stop(color(deeper(paper)), 1.0)))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.hold(cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| if !this.is_kept { this.let_go(cx) }))
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                let is_left = event.position().x < window.viewport_size().width / 3.0;
                match is_left {
                    true if this.at > 0 => this.turn(this.at - 1, cx),
                    false => this.turn(this.at + 1, cx),
                    true => {}
                }
            }))
            .children(wall)
            .child(div().absolute().inset_0().px(px(20.0)).pt(px(52.0)).pb(px(28.0)).flex().justify_center().items_center().child(inside.w(px(wide)).flex_none()))
            .children((matches!(leaf, Leaf::Finished | Leaf::Summary) && moves && (0.4..FALLS + 0.4).contains(&time)).then(|| confetti(time - 0.4)))
            .child(div().absolute().top(px(20.0)).left(px(28.0)).right(px(70.0)).flex().gap(px(6.0)).children(marks))
            .child(div().absolute().top(px(5.0)).right(px(20.0)).child(close))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_begins_and_ends_where_it_should() {
        assert_eq!((ease(0.0, 0.1, 1.0), ease(2.0, 0.1, 1.0), ease(0.6, 0.1, 1.0)), (0.0, 1.0, 0.5));
        assert_eq!((mix(0x000000, 0xFFFFFF, 0.5), mix(RUST, GOLD, 0.0), mix(RUST, GOLD, 2.0)), (0x808080, RUST, GOLD));
        assert_eq!(hand(vec![3, 2, 1]), [(1, -1.0), (2, 0.0), (3, 1.0)]);
        assert_eq!((many(1, "day", "days"), many(3, "day", "days")), ("1 day".into(), "3 days".into()));
    }

    #[test]
    fn chance_is_spread_evenly() {
        let all: Vec<f32> = (0..2000).map(chance).collect();
        for part in 0..10 {
            let count = all.iter().filter(|at| (**at * 10.0) as usize == part).count();
            assert!((140..260).contains(&count), "{part}: {count}");
        }
        // One after another says nothing about the next.
        let rising = all.windows(2).filter(|two| two[1] > two[0]).count();
        assert!((900..1100).contains(&rising), "{rising}");
    }

    #[test]
    fn a_book_without_a_cover_gets_cloth_with_its_title() {
        let made = cover("A Tale", None);
        let tone = cloth("A Tale");
        assert_eq!(made.get_pixel(1, 1).0, [(tone >> 16) as u8, (tone >> 8) as u8, tone as u8, 255]);
        assert!(made.pixels().any(|pixel| pixel.0[0] > 240 && pixel.0[2] > 220));
    }
}
