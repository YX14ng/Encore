//! How fast a guest goes from one of the host's songs to the next. Each song the host plays
//! makes the guest download it, and the host is another computer: one that changed songs
//! without rest would have the guest start a download with every message. A few changes in a
//! row are followed at once, as when the host skips through a list; after those, one every few
//! seconds, and always the host's latest song.

use std::time::{Duration, Instant};

/// How many song changes in a row are followed at once.
const AT_ONCE: u32 = 4;

/// After those, how long until another one is.
const EVERY: Duration = Duration::from_secs(8);

/// The song changes a guest may still follow.
#[derive(Debug, Clone)]
pub struct Pace {
    /// How many can be followed right now.
    left: u32,
    /// Since when the next one is being earned.
    earning_since: Instant,
    /// Whether a look at the host's song is already due, for when another change is earned.
    waiting: bool,
}

/// What to do about a song change of the host's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Follow it.
    Now,
    /// Too many in a row: look at what the host plays again after this long.
    After(Duration),
    /// Too many in a row, and that look is already due.
    Later,
}

impl Pace {
    pub fn new(now: Instant) -> Self {
        Self {
            left: AT_ONCE,
            earning_since: now,
            waiting: false,
        }
    }

    /// Counts a song change at `now`, if one may be followed.
    pub fn song_change(&mut self, now: Instant) -> Change {
        let waited = now.saturating_duration_since(self.earning_since);
        let earned = u32::try_from(waited.as_secs() / EVERY.as_secs()).unwrap_or(u32::MAX);
        if earned >= AT_ONCE - self.left {
            // All of them are back: the next one is earned from the change counted now.
            self.left = AT_ONCE;
            self.earning_since = now;
        } else {
            self.left += earned;
            self.earning_since += EVERY * earned;
        }
        if self.left > 0 {
            self.left -= 1;
            return Change::Now;
        }
        if self.waiting {
            return Change::Later;
        }
        self.waiting = true;
        let earned_at = self.earning_since + EVERY;
        Change::After(earned_at.saturating_duration_since(now))
    }

    /// The look that was due has come.
    pub fn looked(&mut self) {
        self.waiting = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_changes_in_a_row_are_followed_then_one_every_while() {
        let start = Instant::now();
        let mut pace = Pace::new(start);
        for _ in 0..AT_ONCE {
            assert_eq!(pace.song_change(start), Change::Now);
        }
        assert_eq!(pace.song_change(start), Change::After(EVERY));
        assert_eq!(pace.song_change(start), Change::Later, "the look is due");
        let soon = start + EVERY / 2;
        assert_eq!(pace.song_change(soon), Change::Later);

        pace.looked();
        let later = start + EVERY;
        assert_eq!(pace.song_change(later), Change::Now);
        assert_eq!(pace.song_change(later), Change::After(EVERY));
    }

    #[test]
    fn a_host_that_changes_songs_now_and_then_is_always_followed() {
        let start = Instant::now();
        let mut pace = Pace::new(start);
        // A song every three minutes, for a day.
        for song in 0..480 {
            let now = start + Duration::from_secs(180) * song;
            assert_eq!(pace.song_change(now), Change::Now);
        }
        // And skipping through a few of them in a row.
        let now = start + Duration::from_secs(180) * 480;
        for _ in 0..AT_ONCE {
            assert_eq!(pace.song_change(now), Change::Now);
        }
    }

    #[test]
    fn what_was_spent_comes_back_one_at_a_time() {
        let start = Instant::now();
        let mut pace = Pace::new(start);
        for _ in 0..AT_ONCE {
            assert_eq!(pace.song_change(start), Change::Now);
        }
        // Two were earned back, not all four.
        let now = start + EVERY * 2;
        assert_eq!(pace.song_change(now), Change::Now);
        assert_eq!(pace.song_change(now), Change::Now);
        assert_eq!(pace.song_change(now), Change::After(EVERY));
    }
}
