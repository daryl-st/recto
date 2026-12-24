//! Where the pages are on the sheet, whatever its size.

use crate::settings::Settings;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Desk {
    pub columns: usize,
    /// Of one page.
    pub width: f32,
    pub height: f32,
    /// Left edge of each page.
    pub left: [f32; 2],
    pub top: f32,
}

impl Desk {
    pub fn new(width: f32, height: f32, settings: &Settings) -> Self {
        let size = settings.size as f32;
        let gutter = (size * 4.5).round();
        let margin = (width * 0.07).clamp(20.0, 110.0);
        // Two narrow pages are worse than one good one.
        let columns = if settings.spread && width >= 2.0 * size * 22.0 + gutter + 2.0 * margin { 2 } else { 1 };
        let gaps = 2.0 * margin + if columns == 2 { gutter } else { 0.0 };
        let page = ((width - gaps) / columns as f32).min(size * settings.em()).max(60.0).floor();
        let all = page * columns as f32 + if columns == 2 { gutter } else { 0.0 };
        let first = ((width - all) / 2.0).round();
        let grid = (size * settings.line()).round();
        let edge = (height * 0.085).clamp(34.0, 92.0);
        // Whole lines only, with what is left over shared by top and bottom.
        let page_height = ((height - 2.0 * edge) / grid).floor().max(2.0) * grid;
        let top = ((height - page_height) / 2.0 - 4.0).max(0.0).round();
        Self { columns, width: page, height: page_height, left: [first, first + page + gutter], top }
    }

    /// The page at a point of the sheet, and the point on that page.
    pub fn page_at(&self, x: f32, y: f32) -> Option<(usize, f32, f32)> {
        (0..self.columns)
            .map(|column| (column, x - self.left[column], y - self.top))
            .find(|(_, x, y)| (-8.0..self.width + 8.0).contains(x) && (-8.0..self.height + 8.0).contains(y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_sheet_gets_two_pages() {
        let settings = Settings::default();
        assert_eq!(Desk::new(1900.0, 1100.0, &settings).columns, 2);
        assert_eq!(Desk::new(950.0, 1100.0, &settings).columns, 1);
        assert_eq!(Desk::new(1900.0, 1100.0, &Settings { spread: false, ..settings }).columns, 1);
    }

    #[test]
    fn pages_stay_on_the_sheet() {
        for size in [13, 19, 36] {
            for measure in 0..4 {
                let settings = Settings { size, measure, ..Settings::default() };
                for width in (300..2600).step_by(77) {
                    for height in (200..1500).step_by(190) {
                        let desk = Desk::new(width as f32, height as f32, &settings);
                        let right = desk.left[desk.columns - 1] + desk.width;
                        assert!(desk.left[0] >= 0.0 && right <= width as f32, "{width} {desk:?}");
                        assert!(desk.top + desk.height <= height as f32 + 1.0, "{height} {desk:?}");
                    }
                }
            }
        }
    }
}
