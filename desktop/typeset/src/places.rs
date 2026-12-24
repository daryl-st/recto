//! From a point on a page to a place in the text, and back.

use crate::{Page, Run};

/// A character, or a few that belong together, within a run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Letter {
    /// Offset in the chapter and length, in UTF-16 code units.
    pub start: u32,
    pub units: u32,
    pub x: f32,
    pub width: f32,
}

/// Part of a line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Of the line it is on.
    pub baseline: f32,
}

impl Run {
    fn is_rtl(&self) -> bool {
        self.letters.first().zip(self.letters.last()).is_some_and(|(first, last)| first.x > last.x)
    }

    /// How far a point is above or below.
    fn aside(&self, y: f32) -> f32 {
        (self.baseline - self.size * 0.95 - y).max(y - self.baseline - self.size * 0.4).max(0.0)
    }
}

/// Raised and lowered text belongs to the line it is on.
fn share_line(a: &Run, b: &Run) -> bool {
    (a.baseline - b.baseline).abs() < a.size.max(b.size) * 0.65
}

impl Page {
    fn text(&self) -> impl Iterator<Item = &Run> {
        self.runs.iter().filter(|run| !run.marker && !run.letters.is_empty())
    }

    /// What a stretch of text covers, line by line.
    pub fn areas(&self, start: u32, end: u32) -> Vec<Area> {
        let mut areas: Vec<Area> = Vec::new();
        let mut before: Option<&Run> = None;
        for run in self.text() {
            let mut covered = run.letters.iter().filter(|letter| letter.start < end && letter.start + letter.units > start).peekable();
            if covered.peek().is_none() {
                before = None;
                continue;
            }
            let (left, right) = covered.fold((f32::MAX, f32::MIN), |(l, r), letter| (l.min(letter.x), r.max(letter.x + letter.width)));
            match (areas.last_mut(), before) {
                // The space between two words is covered with them.
                (Some(area), Some(last)) if share_line(last, run) => {
                    let end = (area.x + area.width).max(right);
                    area.x = area.x.min(left);
                    area.width = end - area.x;
                    area.baseline = area.baseline.max(run.baseline);
                }
                _ => areas.push(Area {
                    x: left,
                    y: run.baseline - run.size * 0.95,
                    width: right - left,
                    height: run.size * 1.25,
                    baseline: run.baseline,
                }),
            }
            before = Some(run);
        }
        areas
    }

    /// The place between two letters that is nearest to a point.
    pub fn offset_near(&self, x: f32, y: f32) -> Option<u32> {
        let line = self.text().min_by(|a, b| a.aside(y).total_cmp(&b.aside(y)))?;
        let away = |run: &&Run| (run.x - x).max(x - run.x - run.width).max(0.0);
        let run = self.text().filter(|run| share_line(line, run)).min_by(|a, b| away(a).total_cmp(&away(b)))?;
        let gap = |letter: &&crate::Letter| (letter.x - x).max(x - letter.x - letter.width).max(0.0);
        let letter = run.letters.iter().min_by(|a, b| gap(a).total_cmp(&gap(b)))?;
        let is_after = (x > letter.x + letter.width / 2.0) != run.is_rtl();
        Some(letter.start + if is_after { letter.units } else { 0 })
    }

    /// The letter right under a point, if there is one.
    pub fn letter_at(&self, x: f32, y: f32) -> Option<u32> {
        let run = self.text().find(|run| run.aside(y) == 0.0 && (run.x - 2.0..run.x + run.width + 2.0).contains(&x))?;
        run.letters.iter().find(|letter| (letter.x - 2.0..letter.x + letter.width + 2.0).contains(&x)).map(|letter| letter.start)
    }
}
