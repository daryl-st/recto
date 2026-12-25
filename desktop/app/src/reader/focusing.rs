//! One paragraph at a time: the others step back, and the light goes from one
//! to the next with the keys, the pointer or the text itself.

use std::ops::Range;

use crate::motion::MEDIUM;

use super::*;

/// How much is left of the text around.
const DIM: f32 = 0.24;
/// How far down on a strip reading is thought to be.
const EYES: f32 = 0.36;

pub(super) struct Focus {
    at: Option<(usize, Range<u32>)>,
    before: Option<(usize, Range<u32>)>,
    goes: Glide,
    /// After turning back, it begins at the bottom.
    from_end: bool,
}

impl Focus {
    /// How strong the text of a chapter is, by where it is. The rest is dim.
    fn strengths(&self, chapter: usize, now: Instant) -> Vec<(Range<u32>, f32)> {
        let part = self.goes.at(now);
        let of = |spot: &Option<(usize, Range<u32>)>, part: f32| {
            spot.as_ref().filter(|(of, _)| *of == chapter).map(|(_, range)| (range.clone(), DIM + (1.0 - DIM) * part))
        };
        [of(&self.at, part), of(&self.before, 1.0 - part)].into_iter().flatten().collect()
    }
}

impl Reader {
    pub(super) fn toggle_focus(&mut self, cx: &mut Context<Self>) {
        self.lit = match self.lit {
            Some(_) => None,
            None => (self.fixed.is_none()).then(|| Focus { at: None, before: None, goes: Glide::still(1.0), from_end: false }),
        };
        cx.notify();
    }

    fn light(&mut self, chapter: usize, range: Range<u32>, cx: &mut Context<Self>) {
        let Some(focus) = &mut self.lit else { return };
        if focus.at.as_ref() != Some(&(chapter, range.clone())) {
            focus.before = focus.at.replace((chapter, range));
            focus.goes = Glide::still(0.0);
            focus.goes.glide(1.0, MEDIUM, !cx.reduce_motion());
            cx.notify();
        }
    }

    /// A paragraph that has something in it, from one place in the direction given.
    fn paragraph_from(&self, chapter: usize, at: u32, forward: bool) -> Option<Range<u32>> {
        let text = self.text_of(chapter);
        let mut at = at;
        loop {
            let range = words::paragraph(text, at);
            if !words::trimmed(text, range.clone()).is_empty() {
                return Some(range);
            }
            at = if forward { Some(range.end + 1).filter(|&next| (next as usize) < text.len())? } else { range.start.checked_sub(1)? };
        }
    }

    /// Called with every frame: the paragraph that is read is one on the sheet.
    pub(super) fn keep_lit(&mut self, now: Instant, window: &mut Window, cx: &mut Context<Self>) {
        let Some(focus) = &self.lit else { return };
        if !focus.goes.is_done(now) {
            window.request_animation_frame();
        }
        if self.fixed.is_some() {
            self.lit = None;
            return;
        }
        let (at, from_end) = (focus.at.clone(), focus.from_end);
        let Some(shown) = &self.shown else { return };
        let desk = shown.desk;
        if shown.y.is_some() {
            if let Some((chapter, at)) = self.spot(desk.left[0] + 2.0, desk.top + desk.height * EYES)
                && let Some(range) = self.paragraph_from(chapter, at, true)
            {
                self.light(chapter, range, cx);
            }
            return;
        }
        let (chapter, pages) = (shown.laid.chapter, shown.pages());
        let (Some(start), Some(end)) = (pages.first().map(|page| page.start), pages.last().map(|page| page.end)) else { return };
        if at.is_some_and(|(of, range)| of == chapter && range.start < end && range.end > start) {
            return;
        }
        let range = if from_end { self.paragraph_from(chapter, end.saturating_sub(1), false) } else { self.paragraph_from(chapter, start, true) };
        if let Some(focus) = &mut self.lit {
            focus.from_end = false;
        }
        if let Some(range) = range {
            self.light(chapter, range, cx);
        }
    }

    /// The next paragraph or the one before, turning the page where it ends.
    pub(super) fn step_focus(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        let Some((chapter, at)) = self.lit.as_ref().and_then(|focus| focus.at.clone()) else { return false };
        let Some(shown) = self.shown.as_ref().filter(|shown| shown.y.is_none() && shown.laid.chapter == chapter) else { return false };
        let pages = shown.pages();
        let (Some(start), Some(end)) = (pages.first().map(|page| page.start), pages.last().map(|page| page.end)) else { return false };
        let next = if forward {
            Some(at.end + 1).filter(|&next| next < end).and_then(|next| self.paragraph_from(chapter, next, true)).filter(|range| range.start < end)
        } else {
            at.start.checked_sub(1).filter(|&before| before >= start).and_then(|before| self.paragraph_from(chapter, before, false)).filter(|range| range.end > start)
        };
        if let Some(range) = next {
            self.light(chapter, range, cx);
        } else {
            if let Some(focus) = &mut self.lit {
                focus.from_end = !forward;
                // One that goes on over the page is read on there.
                if !(forward && at.end > end || !forward && at.start < start) {
                    (focus.before, focus.at) = (focus.at.take(), None);
                }
            }
            self.turn(forward, cx);
        }
        true
    }

    /// The pointer lights what it is on, where pages are turned.
    pub(super) fn point_light(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        if self.lit.is_none() || self.shown.as_ref().is_none_or(|shown| shown.y.is_some()) || !self.is_on_text(x, y) {
            return;
        }
        if let Some((chapter, at)) = self.letter(x, y)
            && let Some(range) = self.paragraph_from(chapter, at, true)
        {
            self.light(chapter, range, cx);
        }
    }

    pub(super) fn strengths(&self, chapter: usize, now: Instant) -> Option<Lights> {
        self.lit.as_ref().map(|focus| (DIM, focus.strengths(chapter, now)))
    }
}
