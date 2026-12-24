//! Pages that come as they are, such as those of a PDF. Their letters are not
//! drawn from here, only known, so that they can be selected and marked.

use std::sync::{Arc, LazyLock};

use parley::FontData;
use parley::fontique::Blob;

use crate::{Letter, Page, Run};

static NONE: LazyLock<FontData> = LazyLock::new(|| FontData::new(Blob::new(Arc::new([0u8; 0])), 0));

/// A line of letters in the making.
struct Trace {
    letters: Vec<Letter>,
    top: f32,
    bottom: f32,
}

impl Trace {
    /// Whether a letter goes on in this line, in either direction.
    fn goes_on(&self, [left, top, right, bottom]: [f32; 4]) -> bool {
        let Some(last) = self.letters.last() else { return true };
        let shared = self.bottom.min(bottom) - self.top.max(top);
        let height = (self.bottom - self.top).min(bottom - top).max(0.1);
        let gap = (left - last.x - last.width).max(last.x - right);
        shared > height * 0.5 && gap < (self.bottom - self.top) * 3.0
    }

    fn end(self, runs: &mut Vec<Run>) {
        let (Some(first), Some(last)) = (self.letters.first(), self.letters.last()) else { return };
        let left = self.letters.iter().map(|l| l.x).fold(f32::MAX, f32::min);
        let right = self.letters.iter().map(|l| l.x + l.width).fold(f32::MIN, f32::max);
        // What a run covers is counted from its baseline.
        let size = (self.bottom - self.top) / 1.25;
        runs.push(Run {
            font: NONE.clone(),
            coords: Vec::new(),
            bold: false,
            italic: false,
            own: true,
            size,
            x: left,
            width: right - left,
            baseline: self.top + size * 0.95,
            glyphs: Vec::new(),
            start: first.start,
            end: last.start + last.units,
            letters: self.letters,
            underline: false,
            strike: false,
            link: None,
            marker: false,
            hyphenated: false,
        });
    }
}

impl Page {
    /// A page of this height with letters in these boxes: left, top, right and
    /// bottom of each UTF-16 unit of the text.
    pub fn traced(text: &[u16], boxes: &[[f32; 4]], tall: f32) -> Self {
        let mut runs = Vec::new();
        let new = || Trace { letters: Vec::new(), top: f32::MAX, bottom: f32::MIN };
        let mut line = new();
        for (index, (&unit, &area)) in text.iter().zip(boxes).enumerate() {
            let [left, top, right, bottom] = area;
            if unit == u16::from(b'\n') || !area.iter().all(|part| part.is_finite()) {
                std::mem::replace(&mut line, new()).end(&mut runs);
                continue;
            }
            // The second half of a pair.
            if (0xdc00..0xe000).contains(&unit)
                && let Some(last) = line.letters.last_mut()
            {
                last.units += 1;
                continue;
            }
            if !line.goes_on(area) {
                std::mem::replace(&mut line, new()).end(&mut runs);
            }
            line.letters.push(Letter { start: index as u32, units: 1, x: left, width: (right - left).max(0.0) });
            (line.top, line.bottom) = (line.top.min(top), line.bottom.max(bottom));
        }
        line.end(&mut runs);
        Self { start: 0, end: (text.len() as u32).max(1), runs, tall, ..Self::default() }
    }

    /// The same page, larger or smaller. Only for pages without glyphs.
    pub fn scaled(&self, by: f32) -> Self {
        let mut page = self.clone();
        page.tall *= by;
        for run in &mut page.runs {
            (run.size, run.x, run.width, run.baseline) = (run.size * by, run.x * by, run.width * by, run.baseline * by);
            for letter in &mut run.letters {
                (letter.x, letter.width) = (letter.x * by, letter.width * by);
            }
        }
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two lines of ten wide letters each, and one in a second column.
    fn page() -> (Vec<u16>, Page) {
        let text: Vec<u16> = "ab cd\nx".encode_utf16().collect();
        let at = |x: f32, y: f32| [x, y, x + 10.0, y + 12.5];
        let boxes = [at(0.0, 0.0), at(10.0, 0.0), at(20.0, 0.0), at(0.0, 20.0), at(10.0, 20.0), at(20.0, 20.0), at(200.0, 0.0)];
        let page = Page::traced(&text, &boxes, 100.0);
        (text, page)
    }

    #[test]
    fn letters_become_lines() {
        let (text, page) = page();
        let lines: Vec<(u32, u32)> = page.runs.iter().map(|run| (run.start, run.end)).collect();
        assert_eq!(lines, [(0, 3), (3, 5), (6, 7)]);
        assert_eq!((page.start, page.end), (0, text.len() as u32));
        assert_eq!(page.letter_at(15.0, 26.0), Some(4));
        assert_eq!(page.letter_at(205.0, 5.0), Some(6));
        assert_eq!(page.letter_at(100.0, 60.0), None);
        let areas = page.areas(1, 5);
        assert_eq!(areas.len(), 2);
        assert!((areas[0].x, areas[0].width) == (10.0, 20.0) && areas[0].y.abs() < 0.01 && (areas[0].height - 12.5).abs() < 0.01);
    }

    #[test]
    fn larger_pages_keep_their_places() {
        let (_, page) = page();
        let large = page.scaled(3.0);
        assert_eq!(large.letter_at(45.0, 78.0), Some(4));
        assert_eq!(large.tall, 300.0);
        let empty = Page::traced(&[], &[], 50.0);
        assert!(empty.runs.is_empty() && empty.end == 1);
    }

    #[test]
    fn pairs_are_one_letter() {
        let text: Vec<u16> = "𝄞a".encode_utf16().collect();
        let page = Page::traced(&text, &[[0.0, 0.0, 9.0, 9.0], [0.0, 0.0, 9.0, 9.0], [9.0, 0.0, 18.0, 9.0]], 10.0);
        assert_eq!(page.runs[0].letters.iter().map(|l| (l.start, l.units)).collect::<Vec<_>>(), [(0, 2), (2, 1)]);
    }
}
