//! The one kind of movement in the app: a spring without a bounce. It begins
//! softly, keeps its speed when it is sent elsewhere halfway, and never makes
//! anyone wait.

use std::time::{Duration, Instant};

use gpui::{App, ElementId, Window};

/// For what is small or was only pressed.
pub const SHORT: Duration = Duration::from_millis(200);
/// For marks that go from one thing to another, and for pages.
pub const MEDIUM: Duration = Duration::from_millis(300);
/// For what is large: sidebars, and a cover that becomes a page.
pub const LONG: Duration = Duration::from_millis(420);
/// How long what was pushed rolls on.
pub const ROLL: Duration = Duration::from_millis(900);

/// A spring has arrived, for the eye, after this many of its own times.
const SETTLED: f32 = 8.0;

/// A value on its way from one number to another.
#[derive(Debug, Clone, Copy)]
pub struct Glide {
    from: f32,
    to: f32,
    /// How fast it was at the start, by the second.
    speed: f32,
    start: Instant,
    length: Duration,
    /// Was pushed, and only slows down.
    rolls: bool,
}

impl Glide {
    pub fn still(at: f32) -> Self {
        Self { from: at, to: at, speed: 0.0, start: Instant::now(), length: Duration::ZERO, rolls: false }
    }

    /// Goes on from wherever it is now. Without motion it is there at once.
    pub fn toward(&mut self, to: f32, moves: bool) {
        self.glide(to, SHORT, moves);
    }

    pub fn glide(&mut self, to: f32, length: Duration, moves: bool) {
        if self.to != to {
            let now = Instant::now();
            let (from, speed) = self.state(now);
            *self = Self { from, to, speed, start: now, length: if moves { slowed(length) } else { Duration::ZERO }, rolls: false };
        }
    }

    /// Further by this much. Turning around does not wait for the old way to end.
    pub fn push(&mut self, by: f32, length: Duration, moves: bool) {
        let at = self.at(Instant::now());
        let to = if (self.to - at) * by < 0.0 { at + by } else { self.to + by };
        self.glide(to, length, moves);
    }

    /// Goes on by itself from here, as fast as it was pushed.
    pub fn roll(&mut self, speed: f32) {
        let from = self.at(Instant::now());
        *self = Self { from, to: from + speed * ROLL.as_secs_f32() / 4.0, speed, start: Instant::now(), length: ROLL, rolls: true };
    }

    /// Where it is, and how fast.
    fn state(&self, now: Instant) -> (f32, f32) {
        if self.is_done(now) {
            return (self.to, 0.0);
        }
        let (passed, length) = (now.saturating_duration_since(self.start).as_secs_f32(), self.length.as_secs_f32());
        let away = self.from - self.to;
        if self.rolls {
            let left = 1.0 - passed / length;
            return (self.to + away * left.powi(4), -4.0 * away / length * left.powi(3));
        }
        let pull = SETTLED / length;
        let (gain, fades) = (self.speed + pull * away, (-pull * passed).exp());
        let left = (away + gain * passed) * fades;
        if left * away < 0.0 {
            // It came in fast, and still does not go past.
            return (self.to, 0.0);
        }
        (self.to + left, (self.speed - pull * gain * passed) * fades)
    }

    pub fn at(&self, now: Instant) -> f32 {
        self.state(now).0
    }

    pub fn is_done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= self.length
    }

    pub fn target(&self) -> f32 {
        self.to
    }
}

/// While trying it out, everything can be slowed down to be looked at.
fn slowed(length: Duration) -> Duration {
    #[cfg(feature = "drive")]
    {
        static SLOWER: std::sync::LazyLock<u32> = std::sync::LazyLock::new(|| std::env::var("RECTO_SLOW").ok().and_then(|by| by.parse().ok()).unwrap_or(1));
        length * *SLOWER
    }
    #[cfg(not(feature = "drive"))]
    length
}

/// A value that follows its goal for as long as what it belongs to is drawn.
/// Only while drawing.
pub fn follow(key: impl Into<ElementId>, goal: f32, length: Duration, window: &mut Window, cx: &App) -> f32 {
    keep(key.into(), goal, goal, length, window, cx)
}

/// From 0 to 1 when something new comes into view.
pub fn arrive(key: impl Into<ElementId>, length: Duration, window: &mut Window, cx: &App) -> f32 {
    keep(key.into(), 0.0, 1.0, length, window, cx)
}

fn keep(key: ElementId, first: f32, goal: f32, length: Duration, window: &mut Window, cx: &App) -> f32 {
    let moves = !cx.reduce_motion();
    window.with_global_id(key, |id, window| {
        window.with_element_state(id, |kept: Option<Glide>, window| {
            let mut glide = kept.unwrap_or_else(|| Glide::still(first));
            glide.glide(goal, length, moves);
            let now = Instant::now();
            if !glide.is_done(now) {
                window.request_animation_frame();
            }
            (glide.at(now), glide)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrives_and_turns_around_without_a_jump() {
        let mut glide = Glide::still(0.0);
        glide.toward(1.0, true);
        let half = glide.start + SHORT / 2;
        let there = glide.at(half);
        assert!(there > 0.5 && there < 1.0);
        assert_eq!(glide.at(glide.start + SHORT), 1.0);
        glide.toward(0.0, true);
        assert!(glide.at(glide.start) <= 1.0 && glide.target() == 0.0);
        glide.toward(1.0, false);
        assert_eq!(glide.at(Instant::now()), 1.0);
    }

    #[test]
    fn begins_softly_and_keeps_its_speed() {
        let start = Instant::now();
        let first = Glide { from: 0.0, to: 1.0, speed: 0.0, start, length: LONG, rolls: false };
        let step = Duration::from_millis(4);
        // Slower at first than a moment later.
        assert!(first.at(start + step) < first.at(start + step * 6) - first.at(start + step * 5));
        let turn = start + LONG / 6;
        let (from, speed) = first.state(turn);
        assert!(speed > 0.0);
        // Sent back, it still goes on a little before it turns.
        let back = Glide { from, to: 0.0, speed, start: turn, length: LONG, rolls: false };
        assert!(back.at(turn + step) > from && back.at(turn + LONG / 2) < from);
    }

    #[test]
    fn does_not_go_past_its_goal_however_fast() {
        let start = Instant::now();
        let fast = Glide { from: 0.0, to: 10.0, speed: 9000.0, start, length: SHORT, rolls: false };
        assert!((0..60).all(|part| fast.at(start + SHORT * part / 60) <= 10.0));
    }

    #[test]
    fn rolls_on_as_fast_as_it_was_pushed() {
        let mut glide = Glide::still(0.0);
        glide.roll(1000.0);
        let passed = glide.at(glide.start + Duration::from_millis(10));
        assert!((9.0..10.0).contains(&passed));
        assert!((glide.at(glide.start + ROLL) - 225.0).abs() < 0.01);
    }
}
