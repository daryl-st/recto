//! A chapter as one long strip, for scrolling: its pages without the space
//! that is left over at their ends.

use recto_typeset::Page;

pub fn tall(pages: &[Page]) -> f32 {
    pages.iter().map(|page| page.tall).sum()
}

/// The page at a height of the strip, and where that page begins.
pub fn page_at(pages: &[Page], y: f32) -> (usize, f32) {
    let mut top = 0.0;
    for (index, page) in pages.iter().enumerate() {
        if y < top + page.tall || index + 1 == pages.len() {
            return (index, top);
        }
        top += page.tall;
    }
    (0, 0.0)
}

/// How far down the line with a place in the text begins.
pub fn height_of(pages: &[Page], offset: u32) -> f32 {
    let index = pages.iter().rposition(|page| page.start <= offset).unwrap_or(0);
    let Some(page) = pages.get(index) else { return 0.0 };
    let top = tall(&pages[..index]);
    let line = page.runs.iter().filter(|run| !run.marker && run.start <= offset).max_by_key(|run| run.start);
    // The first line of a page begins where the page does.
    let first = page.runs.first().map_or(0.0, |run| run.baseline);
    top + line.map_or(0.0, |run| if run.baseline <= first { 0.0 } else { run.baseline - run.size * 1.1 })
}

/// The first text at or below a height.
pub fn offset_at(pages: &[Page], y: f32) -> u32 {
    let (index, top) = page_at(pages, y);
    let after = pages.get(index + 1).map(|page| page.start);
    let Some(page) = pages.get(index) else { return 0 };
    let below = page.runs.iter().filter(|run| !run.marker && top + run.baseline - run.size * 0.5 > y).map(|run| run.start).min();
    let is_top = y - top < 1.0;
    if is_top { page.start } else { below.or(after).unwrap_or(page.end.saturating_sub(1)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_core::{Block, BlockKind, BlockStyle, Chapter};
    use recto_typeset::{Format, Typesetter};

    fn pages() -> Vec<Page> {
        let mut chapter = Chapter::default();
        for index in 0..30 {
            let text = format!("Paragraph {index} goes on for a while, so that it needs more than one line of the narrow page it is on.");
            let start = chapter.length;
            chapter.length += text.len() as u32 + 1;
            chapter.blocks.push(Block { kind: BlockKind::Paragraph, text, start, spans: Vec::new(), style: BlockStyle::default() });
        }
        let format = Format { width: 300.0, height: 400.0, size: 18.0, line: 1.5, justify: true, book_style: true, family: "Literata".into(), language: "en".into() };
        Typesetter::new([include_bytes!("../fonts/literata.ttf").as_slice()]).pages(&chapter, &format, |_| None)
    }

    #[test]
    fn places_and_heights_agree() {
        let pages = pages();
        assert!(pages.len() > 3);
        for page in &pages {
            assert!(page.tall > 0.0 && page.tall <= 401.0 + 27.0, "{}", page.tall);
            for run in &page.runs {
                let y = height_of(&pages, run.start);
                let again = offset_at(&pages, y);
                assert!(again <= run.start, "{} came back as {again}", run.start);
                // Going there again does not creep.
                assert_eq!(height_of(&pages, again), y);
            }
        }
        assert_eq!((height_of(&pages, 0), offset_at(&pages, 0.0)), (0.0, 0));
        assert_eq!(page_at(&pages, tall(&pages) + 50.0).0, pages.len() - 1);
        assert_eq!((page_at(&[], 5.0), offset_at(&[], 5.0), height_of(&[], 5)), ((0, 0.0), 0, 0.0));
    }
}
