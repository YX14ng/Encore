//! A number that glides to a new value: the synced lyrics scroll from line to line with it.
//! It starts from where it is, so a new target in the middle of a glide does not jump.

use std::time::{Duration, Instant};

/// How long a glide lasts.
const DURATION: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    from: f32,
    to: f32,
    started: Option<Instant>,
}

impl Glide {
    /// Resting at `value`.
    pub fn at_rest(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            started: None,
        }
    }

    /// Where the glide goes (or rests).
    pub fn value(&self) -> f32 {
        self.to
    }

    /// Starts gliding to `to` from where it is at `now`.
    pub fn go_to(&mut self, to: f32, now: Instant) {
        self.from = self.at(now);
        self.to = to;
        self.started = Some(now);
    }

    /// Where it is at `now`: ease-out cubic from the start to the target.
    pub fn at(&self, now: Instant) -> f32 {
        let Some(started) = self.started else {
            return self.to;
        };
        let progress = (now.saturating_duration_since(started).as_secs_f32()
            / DURATION.as_secs_f32())
        .min(1.0);
        let eased = 1.0 - (1.0 - progress).powi(3);
        self.from + (self.to - self.from) * eased
    }

    /// Whether it is still on its way at `now`.
    pub fn is_moving(&self, now: Instant) -> bool {
        self.started
            .is_some_and(|started| self.from != self.to && now < started + DURATION)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glides_to_the_target() {
        let start = Instant::now();
        let mut glide = Glide::at_rest(2.0);
        assert!(!glide.is_moving(start));
        glide.go_to(4.0, start);
        assert_eq!(glide.value(), 4.0);
        assert_eq!(glide.at(start), 2.0);
        let halfway = glide.at(start + DURATION / 2);
        assert!(halfway > 3.0 && halfway < 4.0, "eased out: {halfway}");
        assert!(glide.is_moving(start + DURATION / 2));
        assert_eq!(glide.at(start + DURATION), 4.0);
        assert!(!glide.is_moving(start + DURATION));
    }

    #[test]
    fn a_new_target_starts_from_where_it_is() {
        let start = Instant::now();
        let mut glide = Glide::at_rest(0.0);
        glide.go_to(10.0, start);
        let middle = start + DURATION / 2;
        let there = glide.at(middle);
        glide.go_to(0.0, middle);
        assert_eq!(glide.at(middle), there);
    }
}
