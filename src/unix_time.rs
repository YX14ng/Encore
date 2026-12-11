//! The wall clock, as time since 1970.

use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds since 1970, or 0 on a clock set before it.
pub fn seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Milliseconds since 1970, or 0 on a clock set before it.
pub fn millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        })
}
