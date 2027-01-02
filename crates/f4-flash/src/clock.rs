//! The time that movies see.
//!
//! Timers and `getTimer` go by what [`Movie::advance`](f4_ui::Movie::advance) lets pass. `Date` is the time of the
//! computer, as in the game, unless somebody sets another one.

use std::{cell::Cell, rc::Rc, time::Duration};

use chrono::{DateTime, FixedOffset, TimeDelta, Utc};
use ruffle_core::backend::locale::{DefaultLocaleBackend, LocaleBackend};

/// Gives a movie the date. All clones have the same time.
#[derive(Clone, Debug, Default)]
pub struct Clock {
    /// The time since 1970 that somebody has set, in UTC.
    set: Rc<Cell<Option<Duration>>>,
}

impl Clock {
    /// Goes by this time since 1970 from now on, in UTC.
    pub fn set(&self, time: Duration) {
        self.set.set(Some(time));
    }

    /// Lets so many seconds pass.
    pub fn advance(&self, seconds: f32) {
        let passed = Duration::try_from_secs_f32(seconds).unwrap_or_default();
        self.set.update(|time| time.map(|time| time.saturating_add(passed)));
    }
}

impl LocaleBackend for Clock {
    fn get_current_date_time(&self) -> DateTime<Utc> {
        let set = self.set.get().and_then(|time| {
            let time = TimeDelta::from_std(time).ok()?;
            DateTime::UNIX_EPOCH.checked_add_signed(time)
        });
        set.unwrap_or_else(|| DefaultLocaleBackend::new().get_current_date_time())
    }

    fn get_timezone(&self) -> FixedOffset {
        match self.set.get() {
            Some(_) => DateTime::UNIX_EPOCH.fixed_offset().timezone(),
            None => DefaultLocaleBackend::new().get_timezone(),
        }
    }
}
