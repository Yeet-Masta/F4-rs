//! How long scripts may run in a frame.

use std::{fmt, time::Duration};

use f4_core::settings::settings;

settings! {
    /// How much time and memory scripts get.
    pub struct Limits {
        /// Milliseconds in each frame for what scripts ask of the game, and for all else but the scripts themselves.
        update_budget: f32 = Ini("fUpdateBudgetMS:Papyrus", 1.2),
        /// Milliseconds in each frame for the scripts themselves.
        script_budget: f32 = Ini("fExtraTaskletBudgetMS:Papyrus", 1.2),
        /// A stack gets at least this many bytes at a time.
        smallest_page: i32 = Ini("iMinMemoryPageSize:Papyrus", 128),
        /// A stack gets at most this many bytes at a time once memory runs out.
        largest_page: i32 = Ini("iMaxMemoryPageSize:Papyrus", 512),
        /// This many bytes are there for all stacks.
        memory: i32 = Ini("iMaxAllocatedMemoryBytes:Papyrus", 153_600),
        /// How deep functions can call each other.
        depth: i32 = Ini("iMaxStackDepth:Papyrus", 100),
    }
}

impl Limits {
    /// How long [`Machine::update`](crate::Machine::update) may take, if the game has already spent some of the time on
    /// timers and what else belongs to scripts.
    pub fn for_update(&self, spent: Duration) -> Duration {
        /// Leaves some time for what is not measured.
        const SHARE: f32 = 0.9;
        /// In milliseconds. Less would mean that nothing ever gets done.
        const LEAST: f32 = 0.1;

        let left = self.update_budget * SHARE - spent.as_secs_f32() * 1000.0;
        milliseconds((left * SHARE).max(LEAST))
    }

    /// How long [`Machine::run_scripts`](crate::Machine::run_scripts) may take.
    pub fn for_scripts(&self) -> Duration {
        milliseconds(self.script_budget)
    }
}

/// A time that is never negative, whatever a file says.
fn milliseconds(number: f32) -> Duration {
    Duration::try_from_secs_f32(number / 1000.0).unwrap_or_default()
}

/// The time that there is for something, and the clock that tells how much of it is gone.
///
/// The machine has no clock of its own. So the same scripts do the same in a test each time.
pub struct Time<'a> {
    budget: Duration,
    clock: &'a mut dyn FnMut() -> Duration,
}

impl<'a> Time<'a> {
    /// `clock` tells the time since any moment that stays the same.
    pub fn new(budget: Duration, clock: &'a mut dyn FnMut() -> Duration) -> Self {
        Self { budget, clock }
    }

    /// Begins to use a part of the time.
    pub(crate) fn begin(&mut self, share: f32) -> Span {
        Span { start: (self.clock)(), length: self.budget.mul_f32(share) }
    }

    /// Whether a part of the time is not over.
    pub(crate) fn is_left(&mut self, span: Span) -> bool {
        (self.clock)().saturating_sub(span.start) <= span.length
    }
}

impl fmt::Debug for Time<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Time").field("budget", &self.budget).finish_non_exhaustive()
    }
}

/// A part of the time that there is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Span {
    start: Duration,
    length: Duration,
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Limits, Time};

    #[test]
    fn what_was_spent_is_missing() {
        let limits = Limits { update_budget: 10.0, script_budget: -1.0, ..Limits::default() };
        let update = |spent| limits.for_update(Duration::from_millis(spent)).as_secs_f32() * 1000.0;
        assert!((update(0) - 8.1).abs() < 1e-3);
        assert!((update(4) - 4.5).abs() < 1e-3);
        assert!((update(50) - 0.1).abs() < 1e-6, "some time is always left");
        assert_eq!(limits.for_scripts(), Duration::ZERO);
    }

    #[test]
    fn time_ends_after_the_budget() {
        let mut now = 5;
        let mut clock = || {
            now += 1;
            Duration::from_secs(now)
        };
        let mut time = Time::new(Duration::from_secs(4), &mut clock);
        let half = time.begin(0.5);
        assert_eq!([(); 3].map(|()| time.is_left(half)), [true, true, false]);
    }
}
