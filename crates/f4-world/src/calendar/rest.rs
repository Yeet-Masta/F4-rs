//! Sleeping and waiting.

use f4_core::settings::settings;

use super::Calendar;

settings! {
    /// How fast time goes by while somebody sleeps or waits.
    pub struct RestPace {
        /// How many seconds of the game go by in each step.
        seconds_per_step: i32 = Game("iSecondsToSleepPerUpdate", 900),
    }
}

/// The time that somebody still sleeps or waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rest {
    /// In seconds of the game.
    left: u32,
}

impl Rest {
    const HOUR: u32 = 3600;

    /// A rest of so many hours. There is none that takes no time.
    pub fn new(hours: i32) -> Option<Self> {
        let left = hours.wrapping_mul(Self::HOUR.cast_signed());
        u32::try_from(left).ok().filter(|&left| left > 0).map(|left| Self { left })
    }

    /// How many hours are left, with the one that has begun. Menus count down with it.
    pub fn hours_left(self) -> u32 {
        self.left.div_ceil(Self::HOUR)
    }

    /// Lets one step of time go by, and says how many seconds that are outside of the game. Everything else in the
    /// world has to go on by as much.
    ///
    /// A time that stands still also does so for who sleeps, and then no seconds go by.
    pub fn go_on(rest: &mut Option<Self>, calendar: &mut Calendar, pace: &RestPace) -> f32 {
        let Some(Self { left }) = *rest else { return 0.0 };
        let seconds = pace.seconds_per_step as f32 / calendar.time_scale;
        let seconds = if seconds.is_finite() { seconds } else { 0.0 };
        calendar.go_on(seconds);
        let step = pace.seconds_per_step.cast_unsigned();
        *rest = (left > step).then(|| Self { left: left - step });
        seconds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_night_goes_by() {
        let mut calendar = Calendar { hour: 22.0, time_scale: 20.0, ..Calendar::default() };
        let mut rest = Rest::new(8);
        let mut steps = 0;
        while let Some(left) = rest {
            assert_eq!(left.hours_left(), 8 - steps / 4);
            // A quarter of an hour of the game is 45 seconds.
            assert_eq!(Rest::go_on(&mut rest, &mut calendar, &RestPace::default()), 45.0);
            steps += 1;
        }
        assert_eq!(steps, 32);
        assert!((calendar.hour - 6.0).abs() < 1e-4, "{calendar:?}");
        assert_eq!(calendar.day, Calendar::default().day + 1.0);
    }

    #[test]
    fn nobody_rests_for_no_time() {
        assert_eq!([0, -3].map(Rest::new), [None; 2]);
        let mut calendar = Calendar { time_scale: 0.0, ..Calendar::default() };
        let mut rest = Rest::new(1);
        for _ in 0..4 {
            Rest::go_on(&mut rest, &mut calendar, &RestPace::default());
        }
        assert_eq!((rest, calendar.hour), (None, Calendar::default().hour));
    }
}
