//! Moving through a book in other ways than by page: text that moves by
//! itself, a line to pull along at the foot of the sheet, and how long the
//! chapter still takes.

use gpui::{Bounds, Pixels, fill, size};

use crate::diary::Speed;
use crate::motion::{MEDIUM, SHORT, follow};
use crate::settings::PACES;

use super::*;

/// The controls are gone this long after the pointer moved.
const QUIET: Duration = Duration::from_millis(2200);
/// At the end of the book for this long, the text stops. The next chapter may
/// only be on its way.
const ENDED: Duration = Duration::from_secs(2);
const SIDE: f32 = 24.0;

/// The text moves by itself.
pub(super) struct Auto {
    pub is_paused: bool,
    last: Option<Instant>,
    stuck: Option<Instant>,
    /// Pages are turned otherwise, and will be again.
    was_paged: bool,
}

/// Pixels a second. Every step is a quarter faster, which feels even.
fn pace(step: usize) -> f32 {
    10.0 * 1.25_f32.powi(step as i32)
}

/// The chapter at a share of the book, and how far into it that is.
fn chapter_at(weights: &[u64], share: f32) -> (usize, f32) {
    let total: u64 = weights.iter().sum();
    let mut left = total as f64 * f64::from(share.clamp(0.0, 1.0));
    for (chapter, &weight) in weights.iter().enumerate() {
        if left < weight as f64 {
            return (chapter, (left / weight as f64) as f32);
        }
        left -= weight as f64;
    }
    (weights.len().saturating_sub(1), if total == 0 { 0.0 } else { 0.999 })
}

/// How long some words take, in whole minutes.
fn minutes(words: Words, share: f32, speed: Speed) -> Option<i64> {
    let is_words = words.unspaced * 2 <= words.all;
    if speed.is_words != is_words || speed.a_minute <= 0 || words.all == 0 {
        return None;
    }
    Some((f64::from(words.all) * f64::from(share.clamp(0.0, 1.0)) / speed.a_minute as f64).ceil() as i64)
}

impl Reader {
    // By itself.

    pub(super) fn toggle_auto(&mut self, cx: &mut Context<Self>) {
        if self.auto.is_some() {
            return self.stop_auto(cx);
        }
        self.close_all(cx);
        let was_paged = !self.scrolls();
        if was_paged {
            self.change(cx, |settings| settings.scroll = true);
        }
        self.stop();
        self.pointer_at = Instant::now();
        self.auto = Some(Auto { is_paused: false, last: None, stuck: None, was_paged });
        cx.notify();
    }

    /// Starts it, where pages or scrolling are chosen.
    pub(super) fn auto_word(&self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let (key, is_on) = (self.worn.keys.get(Command::Auto).first().map(|key| crate::keys::shown(key)), self.auto.is_some());
        div().mt(px(10.0)).ml(px(-10.0)).flex().items_center()
            .child(page::choice("auto-scroll", if is_on { "Stop auto-scroll" } else { "Start auto-scroll" }, Some("play"), false, colors).on_click(cx.listener(|this, _, _, cx| this.toggle_auto(cx))))
            .children(key.map(|key| div().ml(px(8.0)).text_size(px(12.0)).text_color(color(colors.muted)).child(key)))
    }

    pub(super) fn stop_auto(&mut self, cx: &mut Context<Self>) {
        let auto = self.auto.take();
        if auto.is_some() {
            self.sleep = None;
        }
        if auto.is_some_and(|auto| auto.was_paged) {
            self.change(cx, |settings| settings.scroll = false);
        }
        cx.notify();
    }

    pub(super) fn pause_auto(&mut self, cx: &mut Context<Self>) {
        if let Some(auto) = &mut self.auto {
            (auto.is_paused, auto.last, auto.stuck) = (!auto.is_paused, None, None);
            self.pointer_at = Instant::now();
            cx.notify();
        }
    }

    pub(super) fn hurry(&mut self, by: i32, cx: &mut Context<Self>) {
        self.pointer_at = Instant::now();
        self.change(cx, |settings| settings.pace = settings.pace.saturating_add_signed(by as isize).min(PACES - 1));
    }

    /// Whether the book goes on without anyone touching it.
    pub fn moves_itself(&self) -> bool {
        self.auto.as_ref().is_some_and(|auto| !auto.is_paused)
    }

    /// Called with every frame. What lies over the page makes the text wait.
    pub(super) fn flow(&mut self, now: Instant, window: &mut Window, cx: &mut Context<Self>) {
        if self.auto.is_some() && !self.scrolls() {
            // Pages were asked for meanwhile.
            self.auto = None;
        }
        let is_covered = self.card.is_some() || self.note.is_some() || self.large.is_some() || self.press.is_some() || self.pulled.is_some()
            || self.contents.is_open() || self.looks.is_open() || !self.is_in_view;
        let speed = pace(self.worn.pace);
        let Some(auto) = self.auto.as_mut().filter(|auto| !auto.is_paused) else { return };
        if is_covered {
            auto.last = None;
            return;
        }
        window.request_animation_frame();
        // After a delay it goes on softly, and does not jump.
        let passed = auto.last.replace(now).map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32().min(0.05));
        if passed == 0.0 || !self.rolling.is_done(now) {
            return;
        }
        let moved = self.move_strip(speed * passed, cx);
        let Some(auto) = &mut self.auto else { return };
        if moved {
            auto.stuck = None;
        } else if now.saturating_duration_since(*auto.stuck.get_or_insert(now)) > ENDED {
            self.stop_auto(cx);
        }
    }

    /// Faster, slower, wait and stop. Gone again soon, unless the text waits.
    pub(super) fn auto_bar(&self, colors: Palette, now: Instant, window: &mut Window, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let auto = self.auto.as_ref()?;
        let is_there = auto.is_paused || now.saturating_duration_since(self.pointer_at) < QUIET;
        let seen = follow("auto comes", if is_there { 1.0 } else { 0.0 }, MEDIUM, window, cx);
        if seen < 0.01 {
            return None;
        }
        let wait = if auto.is_paused { "Go on" } else { "Pause" };
        Some(
            bar_over(FOOT + 12.0).opacity(seen).child(
                bar_of("auto", colors)
                    .child(bar_word("wait", wait, colors).w(px(62.0)).text_color(color(colors.ink)).child(wait).on_click(cx.listener(|this, _, _, cx| this.pause_auto(cx))))
                    .child(bar_line(colors))
                    .child(bar_word("slower", "Slower", colors).text_size(px(17.0)).child("−").on_click(cx.listener(|this, _, _, cx| this.hurry(-1, cx))))
                    .child(div().w(px(66.0)).text_center().text_color(color(colors.ink)).child(format!("Speed {}", self.worn.pace + 1)))
                    .child(bar_word("faster", "Faster", colors).text_size(px(17.0)).child("+").on_click(cx.listener(|this, _, _, cx| this.hurry(1, cx))))
                    .child(bar_line(colors))
                    .child(bar_word("sleep", "Sleep timer", colors).child(self.sleep_word()).on_click(cx.listener(|this, _, _, cx| this.next_sleep(cx))))
                    .child(bar_word("stop", "Stop", colors).child("Stop").on_click(cx.listener(|this, _, _, cx| this.stop_auto(cx)))),
            ),
        )
    }

    // Along the whole book.

    /// Whether a height on the sheet is where the line along the book is.
    pub(super) fn is_at_foot(&self, y: f32) -> bool {
        self.shown.is_some() && y > self.sheet_height - FOOT
    }

    fn share_at(&self, x: f32) -> f32 {
        ((x - SIDE) / (self.sheet_width - 2.0 * SIDE).max(1.0)).clamp(0.0, 1.0)
    }

    pub(super) fn pull_place(&mut self, x: f32, cx: &mut Context<Self>) {
        self.pulled = Some(self.share_at(x));
        cx.notify();
    }

    /// Lets go of the line, and goes there. Backspace leads back.
    pub(super) fn drop_place(&mut self, cx: &mut Context<Self>) {
        let (Some(share), Some(book)) = (self.pulled.take(), &self.book) else { return };
        let (chapter, within) = chapter_at(&book.weights, share);
        if self.fixed.is_some() {
            self.jump((chapter, 0), cx);
        } else {
            _ = self.asks.send(Ask::Within(chapter, within));
        }
        cx.notify();
    }

    /// The line along the book, with a stroke where each part of it begins.
    pub(super) fn place_bar(&self, colors: Palette, window: &mut Window, cx: &mut Context<Self>) -> Option<(f32, gpui::Div)> {
        let is_there = self.pulled.is_some() || self.over_foot && self.press.is_none() && self.card.is_none();
        let seen = follow("place comes", if is_there { 1.0 } else { 0.0 }, SHORT, window, cx);
        let book = self.book.as_ref().filter(|_| seen > 0.01)?;
        let share = self.pulled.unwrap_or_else(|| self.progress());
        let begins = |chapter: usize| progress(&book.weights, chapter, 0.0);
        let parts: Vec<f32> = book.toc.iter().filter(|entry| entry.depth == 0).map(|entry| begins(entry.chapter)).filter(|at| *at > 0.0).collect();
        // Too many would be a comb.
        let parts = if parts.len() <= 80 { parts } else { Vec::new() };
        let (chapter, _) = chapter_at(&book.weights, share);
        let title = book.toc.iter().filter(|entry| entry.chapter <= chapter).max_by_key(|entry| entry.chapter).map(|entry| entry.title.trim().to_owned()).unwrap_or_default();
        let where_to = self.pulled.map(|share| {
            let at = SIDE + share * (self.sheet_width - 2.0 * SIDE);
            let wide = 260.0_f32.min(self.sheet_width - 24.0);
            let page = if self.fixed.is_some() { format!("Page {}", chapter + 1) } else { format!("{:.0}%", share * 100.0) };
            div().absolute().bottom(px(FOOT + 2.0)).left(px((at - wide / 2.0).clamp(12.0, (self.sheet_width - wide - 12.0).max(12.0)))).w(px(wide)).flex().justify_center().child(
                div().max_w_full().px(px(14.0)).py(px(8.0)).rounded(px(9.0)).bg(color(colors.surface)).border_1().border_color(color(colors.line)).shadow_md().text_size(px(13.0)).flex().gap(px(10.0))
                    .child(div().min_w_0().truncate().child(title)).child(div().flex_none().text_color(color(colors.muted)).child(page)),
            )
        });
        let is_held = self.pulled.is_some();
        let line = canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, _, window, _| {
            let (left, middle, wide) = (bounds.left() + px(SIDE), bounds.center().y, bounds.size.width - px(2.0 * SIDE));
            let bar = |to: f32, tone| fill(Bounds::new(point(left, middle - px(1.5)), size(wide * to, px(3.0))), tone).corner_radii(px(1.5));
            window.paint_quad(bar(1.0, color(colors.line).opacity(seen)));
            window.paint_quad(bar(share, color(colors.accent).opacity(seen)));
            for at in &parts {
                let stroke = Bounds::new(point(left + wide * *at - px(1.0), middle - px(1.5)), size(px(2.0), px(3.0)));
                window.paint_quad(fill(stroke, color(colors.paper).opacity(seen)));
            }
            let across = px(if is_held { 16.0 } else { 12.0 });
            window.paint_quad(fill(Bounds::centered_at(point(left + wide * share, middle), size(across, across)), color(colors.accent).opacity(seen)).corner_radii(across / 2.0));
        });
        Some((seen, div().absolute().bottom_0().left_0().right_0().h(px(FOOT)).child(line.size_full()).children(where_to.map(|label| label.opacity(seen)))))
    }

    // How long it takes.

    /// Until the end of the chapter, at the reader's own pace.
    pub(super) fn time_left(&mut self) -> Option<String> {
        let speed = self.speed?;
        let laid = self.shown.as_ref().filter(|_| self.fixed.is_none()).map(|shown| shown.laid.clone())?;
        // One file often holds several chapters, so it goes up to the next one.
        let at = self.place.1;
        let begins: Vec<u32> = self.toc().iter().filter(|entry| entry.chapter == laid.chapter).filter_map(|entry| laid.anchors.get(entry.anchor.as_ref()?).copied()).collect();
        let start = begins.iter().filter(|begin| **begin <= at).max().copied().unwrap_or(0);
        let end = begins.iter().filter(|begin| **begin > at).min().copied().unwrap_or(laid.length).max(start + 1);
        // Counting takes a moment, so it is done once.
        let part = (laid.chapter, start, end);
        let words = match self.counted_words {
            Some((of, all)) if of == part => all,
            _ => words(laid.text.get(start as usize..(end as usize).min(laid.text.len())).unwrap_or_default()),
        };
        self.counted_words = Some((part, words));
        let share = 1.0 - at.saturating_sub(start) as f32 / (end - start) as f32;
        minutes(words, share, speed).filter(|minutes| *minutes > 0).map(|minutes| match minutes {
            ..60 => format!("{minutes} min left in chapter"),
            _ => format!("{} h {} min left in chapter", minutes / 60, minutes % 60),
        })
    }
}

/// Where the controls of the moving text are.
fn bar_over(bottom: f32) -> gpui::Div {
    div().absolute().bottom(px(bottom)).left_0().right_0().flex().justify_center()
}

fn bar_of(id: &'static str, colors: Palette) -> Stateful<gpui::Div> {
    div().id(id).occlude().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .p(px(5.0)).flex().items_center().rounded(px(12.0)).text_size(px(13.0)).bg(color(colors.surface)).border_1().border_color(color(colors.line)).shadow_md()
}

fn bar_word(id: &'static str, name: &'static str, colors: Palette) -> Stateful<gpui::Div> {
    div().id(id).press(name, colors).h(px(34.0)).min_w(px(34.0)).px(px(10.0)).flex().items_center().justify_center().rounded(px(8.0)).cursor(CursorStyle::PointingHand)
        .text_color(color(colors.muted)).hover(|word| word.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.45)))
}

fn bar_line(colors: Palette) -> gpui::Div {
    div().w(px(1.0)).h(px(18.0)).mx(px(5.0)).bg(color(colors.line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_of_the_book_is_a_place_in_it() {
        let weights = [10, 30, 60];
        assert_eq!(chapter_at(&weights, 0.0), (0, 0.0));
        assert_eq!(chapter_at(&weights, 0.25), (1, 0.5));
        assert_eq!(chapter_at(&weights, 1.0).0, 2);
        for share in [0.03, 0.2, 0.41, 0.97] {
            let (chapter, within) = chapter_at(&weights, share);
            assert!((progress(&weights, chapter, within) - share).abs() < 0.001);
        }
        assert_eq!(chapter_at(&[], 0.5), (0, 0.0));
        assert_eq!(chapter_at(&[0, 0], 0.5).0, 1);
    }

    #[test]
    fn time_is_told_only_for_what_the_speed_is_known_for() {
        let speed = Speed { a_minute: 200, is_words: true };
        assert_eq!(minutes(Words { all: 1000, unspaced: 0 }, 0.5, speed), Some(3));
        assert_eq!(minutes(Words { all: 1000, unspaced: 900 }, 0.5, speed), None);
        assert_eq!(minutes(Words::default(), 1.0, speed), None);
    }
}
