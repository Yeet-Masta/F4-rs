//! Time as the AI counts it: a clock that stands still while the game is paused.
//!
//! The original has two kinds of time beside the calendar, and both compare themselves with one [`Clock`]:
//!
//! - A [`Timer`] has a start and a length. It answers whether that much time has passed.
//! - A [`TimeStamp`] is a moment, such as when somebody was last seen. Others ask how long ago it was.
//!
//! **While the game is paused**, by a menu or because time is frozen, the clock gets no seconds, so timers wait and
//! stamps do not age. While time runs slower, as in V.A.T.S., the clock gets fewer seconds.
//!
//! **When hours are skipped**, by sleeping, waiting or traveling, only the calendar moves. The clock does not notice:
//! what had ten seconds left before eight hours of sleep has ten seconds left after them.
//!
//! **Saves** have neither the clock nor its time. Timers and stamps are saved by how far they are from now, so they go
//! on where they were, whatever the clock says in the game that loads them.

/// Seconds of play since the program started.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clock {
    seconds: f32,
}

impl Clock {
    /// Lets time pass: the seconds that a frame took, as the game counts them. Nobody calls this while the game is
    /// paused, nor for hours that are skipped.
    pub fn advance(&mut self, seconds: f32) {
        self.seconds += seconds;
    }
}

/// A moment on the [`Clock`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeStamp {
    seconds: f32,
}

impl TimeStamp {
    /// Longer ago than anything else.
    pub const NEVER: Self = Self { seconds: f32::MIN };

    /// This moment.
    pub fn now(clock: Clock) -> Self {
        Self { seconds: clock.seconds }
    }

    /// The moment that is this many seconds from now, or was if they are negative.
    pub fn from_now(seconds: f32, clock: Clock) -> Self {
        Self { seconds: clock.seconds + seconds }
    }

    /// How many seconds ago it was. Negative if it is yet to come.
    pub fn elapsed(self, clock: Clock) -> f32 {
        clock.seconds - self.seconds
    }

    /// The later one of two.
    #[must_use]
    pub fn later(self, other: Self) -> Self {
        if self.seconds < other.seconds { other } else { self }
    }

    /// What saves have for it: how far it is from now.
    pub fn saved(self, clock: Clock) -> f32 {
        if self.is_moment() { self.seconds - clock.seconds } else { self.seconds }
    }

    /// The moment that [`saved`](Self::saved) gave.
    pub fn from_saved(seconds: f32, clock: Clock) -> Self {
        let saved = Self { seconds };
        if saved.is_moment() { Self::from_now(seconds, clock) } else { saved }
    }

    /// Whether it is on the clock, and not [`NEVER`](Self::NEVER) or its opposite.
    fn is_moment(self) -> bool {
        self.seconds > f32::MIN && self.seconds < f32::MAX
    }
}

impl Default for TimeStamp {
    fn default() -> Self {
        Self::NEVER
    }
}

/// Says when a number of seconds on the [`Clock`] has passed.
///
/// One that was never started is over already.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timer {
    start: TimeStamp,
    length: f32,
}

impl Timer {
    /// One that was never started.
    pub const STOPPED: Self = Self { start: TimeStamp::NEVER, length: f32::MIN };

    /// Starts to count `seconds` now.
    pub fn start(seconds: f32, clock: Clock) -> Self {
        Self { start: TimeStamp::now(clock), length: seconds }
    }

    /// Whether it was started, also if it is over since.
    pub fn is_started(self) -> bool {
        self.length > f32::MIN
    }

    /// Whether its seconds have passed.
    pub fn is_over(self, clock: Clock) -> bool {
        self.start.elapsed(clock) >= self.length
    }

    /// The part of its seconds that has passed: 0 at the start, 1 when it is over, and more after that. It is 0 if
    /// it was never started.
    pub fn part(self, clock: Clock) -> f32 {
        if self.is_started() { self.start.elapsed(clock) / self.length } else { 0.0 }
    }

    /// The one of two that is over first.
    #[must_use]
    pub fn sooner(self, other: Self) -> Self {
        if self.length + self.start.seconds > other.length + other.start.seconds { other } else { self }
    }

    /// What saves have for it: how far its start is from now, and its length.
    pub fn saved(self, clock: Clock) -> [f32; 2] {
        [self.start.saved(clock), self.length]
    }

    /// The timer that [`saved`](Self::saved) gave.
    pub fn from_saved([start, length]: [f32; 2], clock: Clock) -> Self {
        Self { start: TimeStamp::from_saved(start, clock), length }
    }
}

impl Default for Timer {
    fn default() -> Self {
        Self::STOPPED
    }
}

#[cfg(test)]
mod tests {
    use super::{Clock, TimeStamp, Timer};

    fn at(seconds: f32) -> Clock {
        let mut clock = Clock::default();
        clock.advance(seconds);
        clock
    }

    #[test]
    fn a_timer_ends_with_its_last_second() {
        let timer = Timer::start(4.0, at(10.0));
        assert_eq!([10.0, 12.0, 13.5, 14.0, 20.0].map(|now| timer.is_over(at(now))), [false, false, false, true, true]);
        assert_eq!([10.0, 12.0, 14.0, 18.0].map(|now| timer.part(at(now))), [0.0, 0.5, 1.0, 2.0]);
    }

    #[test]
    fn what_never_started_is_over() {
        assert!(!Timer::STOPPED.is_started() && Timer::STOPPED.is_over(Clock::default()));
        assert_eq!(Timer::STOPPED.part(at(5.0)), 0.0);
        assert!(TimeStamp::NEVER.elapsed(at(5.0)) > 1e38);
        assert_eq!(TimeStamp::NEVER.later(TimeStamp::now(at(5.0))), TimeStamp::now(at(5.0)));
    }

    #[test]
    fn the_sooner_timer_is_not_always_the_shorter_one() {
        let (long, short) = (Timer::start(5.0, at(0.0)), Timer::start(2.0, at(4.0)));
        assert_eq!((long.sooner(short), short.sooner(long)), (long, long));
    }

    #[test]
    fn saves_count_from_now() {
        let timer = Timer::start(8.0, at(100.0)).saved(at(103.0));
        assert_eq!((timer, TimeStamp::NEVER.saved(at(103.0))), ([-3.0, 8.0], f32::MIN));

        let timer = Timer::from_saved(timer, at(50.0));
        assert!(!timer.is_over(at(54.5)) && timer.is_over(at(55.0)));
        // The smallest and the largest number are no moments.
        assert_eq!(TimeStamp::from_saved(f32::MIN, at(50.0)), TimeStamp::NEVER);
        assert_eq!(TimeStamp::from_saved(f32::MAX, at(50.0)).saved(at(1.0)), f32::MAX);
    }
}
