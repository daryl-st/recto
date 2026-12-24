//! An open book and where reading is in it, whatever draws the pages.

use std::fs::File;
use std::path::Path;
use std::time::Instant;

use recto_core::{Book, Chapter};

use crate::{Format, Page, Typesetter};

pub const PAPER: u32 = 0xFAF5EC;
pub const INK: u32 = 0x2B2420;
pub const MUTED: u32 = 0x766858;
pub const LINE: u32 = 0xE2D7C5;

pub static FONTS: [&[u8]; 2] = [
    include_bytes!("../../../android/app/src/main/assets/fonts/literata.ttf"),
    include_bytes!("../../../android/app/src/main/assets/fonts/literata-italic.ttf"),
];

/// Where the pages are in the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Desk {
    pub columns: usize,
    pub width: f32,
    pub height: f32,
    /// Left edge of each page.
    pub left: [f32; 2],
    pub top: f32,
}

impl Desk {
    pub fn new(width: f32, height: f32, size: f32) -> Self {
        // About 66 characters: a line that is easy to come back from.
        let ideal = size * 31.0;
        let gutter = size * 4.5;
        let margin = (width * 0.06).clamp(24.0, 96.0);
        let columns = if width >= 2.0 * size * 24.0 + gutter + 2.0 * margin { 2 } else { 1 };
        let gaps = 2.0 * margin + if columns == 2 { gutter } else { 0.0 };
        let page = ((width - gaps) / columns as f32).min(ideal).max(120.0).floor();
        let all = page * columns as f32 + if columns == 2 { gutter } else { 0.0 };
        let first = ((width - all) / 2.0).round();
        let edge = (height * 0.09).clamp(36.0, 96.0).round();
        Self {
            columns,
            width: page,
            height: (height - 2.0 * edge).max(80.0),
            left: [first, first + page + gutter],
            top: edge,
        }
    }
}

pub struct Reading {
    pub title: String,
    book: Book,
    typesetter: Typesetter,
    format: Format,
    index: usize,
    chapter: Chapter,
    pages: Vec<Page>,
    /// The first page shown.
    at: usize,
    /// Where reading is, which a new size or window must not move.
    place: u32,
    pub desk: Desk,
}

impl Reading {
    pub fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mut book = Book::open(File::open(path)?, &name)?;
        // The first chapter with a page of text in it, rather than the cover.
        let mut index = 0;
        while index + 1 < book.chapter_count() && book.chapter(index)?.length < 4000 {
            index += 1;
        }
        let chapter = book.chapter(index)?;
        let language = book.metadata().language.clone().unwrap_or_else(|| "en".into());
        Ok(Self {
            title: book.metadata().title.clone(),
            book,
            typesetter: Typesetter::new(FONTS),
            format: Format { width: 0.0, height: 0.0, size: 19.0, line: 1.5, justify: true, family: "Literata".into(), language },
            index,
            chapter,
            pages: Vec::new(),
            at: 0,
            place: 0,
            desk: Desk::new(800.0, 600.0, 19.0),
        })
    }

    pub fn fit(&mut self, width: f32, height: f32) {
        let desk = Desk::new(width, height, self.format.size);
        let format = Format { width: desk.width, height: desk.height, ..self.format.clone() };
        if desk == self.desk && format == self.format && !self.pages.is_empty() {
            return;
        }
        (self.desk, self.format) = (desk, format);
        self.lay_out();
        self.at = self.pages.iter().rposition(|p| p.start <= self.place).unwrap_or(0) / desk.columns * desk.columns;
    }

    fn lay_out(&mut self) {
        let start = Instant::now();
        self.pages = self.typesetter.pages(&self.chapter, &self.format);
        eprintln!("layout: chapter {} in {} pages, {:.1} ms", self.index, self.pages.len(), start.elapsed().as_secs_f64() * 1e3);
    }

    pub fn resize_text(&mut self, by: f32, width: f32, height: f32) {
        self.format.size = (self.format.size + by).clamp(12.0, 40.0);
        self.fit(width, height);
    }

    pub fn shown(&self) -> &[Page] {
        &self.pages[self.at.min(self.pages.len())..(self.at + self.desk.columns).min(self.pages.len())]
    }

    pub fn folio(&self) -> String {
        format!("{} of {}", self.at + 1, self.pages.len())
    }

    /// Returns whether there was a page to turn to.
    pub fn turn(&mut self, forward: bool) -> bool {
        let step = self.desk.columns;
        if forward && self.at + step < self.pages.len() {
            self.at += step;
        } else if !forward && self.at >= step {
            self.at -= step;
        } else {
            let next = if forward { self.index + 1 } else { self.index.wrapping_sub(1) };
            if next >= self.book.chapter_count() {
                return false;
            }
            let Ok(chapter) = self.book.chapter(next) else { return false };
            (self.index, self.chapter) = (next, chapter);
            self.lay_out();
            self.at = if forward { 0 } else { (self.pages.len() - 1) / step * step };
        }
        self.place = self.pages[self.at].start;
        true
    }
}

/// Collects how long frames take while pages turn by themselves.
pub struct Pace {
    pub left: usize,
    last: Option<Instant>,
    frames: Vec<f64>,
}

impl Pace {
    /// `SPIKE_TURNS=200` turns that many pages, prints the times and quits.
    pub fn from_env() -> Self {
        let left = std::env::var("SPIKE_TURNS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        Self { left, last: None, frames: Vec::new() }
    }

    /// Call once a frame. Returns true when the last one is done.
    pub fn frame(&mut self) -> bool {
        let now = Instant::now();
        if let Some(last) = self.last.replace(now) {
            self.frames.push((now - last).as_secs_f64() * 1e3);
        }
        self.left = self.left.saturating_sub(1);
        if self.left > 0 {
            return false;
        }
        self.frames.sort_by(f64::total_cmp);
        let at = |share: f64| self.frames[((self.frames.len() - 1) as f64 * share) as usize];
        eprintln!(
            "frames: {} median {:.1} ms, 95% {:.1} ms, worst {:.1} ms, over 25 ms: {}",
            self.frames.len(), at(0.5), at(0.95), at(1.0), self.frames.iter().filter(|&&f| f > 25.0).count(),
        );
        true
    }
}

/// Milliseconds since the process started, from the kernel's own clock.
pub fn since_start() -> f64 {
    let read = |path| std::fs::read_to_string(path).unwrap_or_default();
    let stat = read("/proc/self/stat");
    let ticks: f64 = stat.rsplit(')').next().and_then(|s| s.split_whitespace().nth(19)).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let uptime: f64 = read("/proc/uptime").split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    (uptime - ticks / 100.0) * 1e3
}
