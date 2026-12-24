//! Where fixed pages are on the sheet: alone or in pairs, fitted into it or
//! larger than it.

use std::ops::Range;

/// Part of the sheet, as left, top, width and height.
pub type Room = [f32; 4];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plate {
    pub page: usize,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

/// The pages that are seen together with this one. The cover is alone, and so
/// is a page that is wider than tall, as it often is a pair already.
pub fn spread_of(page: usize, count: usize, is_wide: impl Fn(usize) -> bool) -> Range<usize> {
    if page == 0 {
        return 0..1;
    }
    let first = page - (page - 1) % 2;
    if first + 1 < count && !is_wide(first) && !is_wide(first + 1) { first..first + 2 } else { page..page + 1 }
}

/// How large pages of the same height can be side by side.
pub fn fitted(sizes: &[(f32, f32)], gap: f32, [_, _, width, height]: Room) -> (f32, f32) {
    let shape: f32 = sizes.iter().map(|(width, height)| width / height).sum();
    let gaps = gap * sizes.len().saturating_sub(1) as f32;
    let height = height.min((width - gaps) / shape.max(0.001)).max(1.0);
    (height * shape + gaps, height)
}

/// Keeps a side within the room, or in its middle if it is shorter.
fn held(at: f32, length: f32, start: f32, room: f32) -> f32 {
    if length <= room { start + (room - length) / 2.0 } else { at.clamp(start + room - length, start) }
}

/// Puts pages side by side. The upper left corner they should have is changed
/// if that would leave a part of the sheet empty.
pub fn arrange(first: usize, sizes: &[(f32, f32)], gap: f32, room: Room, zoom: f32, corner: &mut (f32, f32), right_to_left: bool) -> Vec<Plate> {
    let (width, height) = fitted(sizes, gap, room);
    let (width, height) = (width * zoom, height * zoom);
    corner.0 = held(corner.0, width, room[0], room[2]);
    corner.1 = held(corner.1, height, room[1], room[3]);
    let mut left = corner.0;
    let mut plates = Vec::new();
    for at in 0..sizes.len() {
        let at = if right_to_left { sizes.len() - 1 - at } else { at };
        let wide = height * sizes[at].0 / sizes[at].1;
        plates.push(Plate { page: first + at, left, top: corner.1, width: wide, height });
        left += wide + gap * zoom;
    }
    plates.sort_by_key(|plate| plate.page);
    plates
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Room = [20.0, 16.0, 1000.0, 800.0];

    #[test]
    fn pages_come_in_pairs_after_the_cover() {
        let narrow = |_| false;
        let all: Vec<_> = (0..6).map(|page| spread_of(page, 6, narrow)).collect();
        assert_eq!(all, [0..1, 1..3, 1..3, 3..5, 3..5, 5..6]);
        // Page 3 is a pair of its own; its neighbor stays alone.
        assert_eq!([3, 4, 5].map(|page| spread_of(page, 9, |p| p == 3)), [3..4, 4..5, 5..7]);
    }

    #[test]
    fn pages_fit_the_sheet() {
        for sizes in [vec![(600.0, 800.0)], vec![(600.0, 800.0), (500.0, 900.0)], vec![(4000.0, 300.0)], vec![(20.0, 9000.0)]] {
            let mut corner = (0.0, 0.0);
            let plates = arrange(4, &sizes, 10.0, ROOM, 1.0, &mut corner, false);
            let last = plates.last().unwrap();
            assert!(plates[0].left >= 19.9 && plates[0].top >= 15.9, "{plates:?}");
            assert!(last.left + last.width <= 1020.1 && last.top + last.height <= 816.1, "{plates:?}");
            assert!(plates.windows(2).all(|two| two[1].left > two[0].left + two[0].width));
        }
    }

    #[test]
    fn enlarged_pages_never_leave_a_gap() {
        let sizes = [(600.0, 800.0)];
        for corner in [(1e9, 1e9), (-1e9, -1e9), (-300.0, -700.0)] {
            let mut corner = corner;
            let plate = arrange(0, &sizes, 0.0, ROOM, 3.0, &mut corner, false)[0];
            assert!(plate.left <= 20.0 && plate.left + plate.width >= 1019.9);
            assert!(plate.top <= 16.0 && plate.top + plate.height >= 815.9);
        }
    }

    #[test]
    fn manga_begins_on_the_right() {
        let plates = arrange(1, &[(600.0, 800.0); 2], 0.0, ROOM, 1.0, &mut (0.0, 0.0), true);
        assert_eq!((plates[0].page, plates[1].page), (1, 2));
        assert!(plates[0].left > plates[1].left);
    }
}
