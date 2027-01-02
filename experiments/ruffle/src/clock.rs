//! The time in both players. It goes on with the frames of a movie, and not with the computer's clock.

use std::{
    cell::Cell,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

use chrono::{DateTime, FixedOffset, TimeDelta, Utc};
use ruffle_core::backend::locale::LocaleBackend;

/// When the first movie is opened, in seconds since 1970.
const START: i64 = 1_000_000_000;

const NANOSECONDS_IN_MILLISECOND: u64 = 1_000_000;

/// Nanoseconds since then. `getTimer` of scripts goes on with them too, so that it is as much as in a game that runs.
static PASSED: AtomicU64 = AtomicU64::new(0);

/// Lets a movie begin. Both players count whole milliseconds from there, the game's by the clock and Ruffle by what it
/// was told that has passed. So the clock has to be at a whole one, or they would change at other times.
pub fn begin_movie() {
    PASSED.store(PASSED.load(Ordering::Relaxed).next_multiple_of(NANOSECONDS_IN_MILLISECOND), Ordering::Relaxed);
}

/// Lets so many seconds pass.
pub fn advance(seconds: f32) {
    PASSED.fetch_add((f64::from(seconds) * 1e9) as u64, Ordering::Relaxed);
}

/// Microseconds since the first movie was opened.
pub fn passed() -> u64 {
    PASSED.load(Ordering::Relaxed) / 1000
}

/// Milliseconds since 1970.
pub fn now() -> i64 {
    START * 1000 + passed() as i64 / 1000
}

/// Gives Ruffle the time.
pub struct Clock {
    /// The time stands still before this, as Ruffle begins its random numbers with it when it makes a player. They have
    /// to be the same each time.
    pub is_started: Rc<Cell<bool>>,
}

impl LocaleBackend for Clock {
    fn get_current_date_time(&self) -> DateTime<Utc> {
        let now = if self.is_started.get() { now() } else { START * 1000 };
        DateTime::UNIX_EPOCH + TimeDelta::milliseconds(now)
    }

    fn get_timezone(&self) -> FixedOffset {
        DateTime::UNIX_EPOCH.fixed_offset().timezone()
    }
}
