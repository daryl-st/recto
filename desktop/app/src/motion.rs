//! The one kind of movement in the app: short, and never in the way. It can
//! change direction at any moment.

use std::time::{Duration, Instant};

pub const SHORT: Duration = Duration::from_millis(180);

/// A value on its way from one number to another.
#[derive(Debug, Clone, Copy)]
pub struct Glide {
    from: f32,
    to: f32,
    start: Instant,
    length: Duration,
}

impl Glide {
    pub fn still(at: f32) -> Self {
        Self { from: at, to: at, start: Instant::now(), length: Duration::ZERO }
    }

    /// Goes on from wherever it is now. Without motion it is there at once.
    pub fn toward(&mut self, to: f32, moves: bool) {
        if self.to != to {
            let now = Instant::now();
            *self = Self { from: self.at(now), to, start: now, length: if moves { SHORT } else { Duration::ZERO } };
        }
    }

    /// Goes some way in some time, for what was pushed and rolls on.
    pub fn over(to: f32, length: Duration) -> Self {
        Self { from: 0.0, to, start: Instant::now(), length }
    }

    pub fn at(&self, now: Instant) -> f32 {
        if self.is_done(now) {
            return self.to;
        }
        let part = (now - self.start).as_secs_f32() / self.length.as_secs_f32();
        // Quick to start, gentle to stop.
        self.from + (self.to - self.from) * (1.0 - (1.0 - part).powi(3))
    }

    pub fn is_done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= self.length
    }

    pub fn target(&self) -> f32 {
        self.to
    }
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
}
