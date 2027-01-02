//! What time it is for a controller.

use f4_formats::nif::animation::Controller;

/// The first look counts as the start.
const STARTS_AT_ZERO: u16 = 1;
const CYCLE: u16 = 0b110;
const ACTIVE: u16 = 1 << 3;
const BACKWARDS: u16 = 1 << 4;
/// A sequence says what time it is.
const MANAGED: u16 = 1 << 5;

/// What happens to the time of a controller after its last key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cycle {
    /// It starts again.
    Loop,
    /// It goes back and forth.
    Reverse,
    /// It stays at the end.
    Stay,
}

/// The time of a controller, which can run faster, later and in circles.
#[derive(Clone, Debug)]
pub struct Clock {
    cycle: Cycle,
    backwards: bool,
    starts_at_zero: bool,
    is_running: bool,
    frequency: f32,
    phase: f32,
    start: f32,
    end: f32,
    /// The time of the last look at it.
    last: Option<f32>,
    /// How much of its own time has passed.
    passed: f32,
}

impl Clock {
    /// The clock of a controller, or nothing if it does not run by itself.
    pub fn new(controller: &Controller) -> Option<Self> {
        let clock = Self::of(controller);
        (clock.is_running && !is_managed(controller)).then_some(clock)
    }

    /// The clock of any controller.
    pub fn of(controller: &Controller) -> Self {
        let Controller { flags, frequency, phase, start, end, .. } = *controller;
        let cycle = match (flags & CYCLE) >> 1 {
            0 => Cycle::Loop,
            1 => Cycle::Reverse,
            _ => Cycle::Stay,
        };
        Self {
            cycle,
            backwards: flags & BACKWARDS != 0,
            starts_at_zero: flags & STARTS_AT_ZERO != 0,
            is_running: flags & ACTIVE != 0,
            frequency,
            phase,
            start,
            end,
            last: None,
            passed: 0.0,
        }
    }

    /// A clock that runs as the one that it is asked for.
    pub fn always() -> Self {
        Self {
            cycle: Cycle::Stay,
            backwards: false,
            starts_at_zero: false,
            is_running: true,
            frequency: 1.0,
            phase: 0.0,
            start: 0.0,
            end: f32::MAX,
            last: None,
            passed: 0.0,
        }
    }

    /// Whether it runs at all. Some wait for [`Self::restart`].
    pub fn is_running(&self) -> bool {
        self.is_running
    }

    /// Lets it run from its start.
    pub fn restart(&mut self) {
        self.is_running = true;
        self.last = None;
        self.passed = 0.0;
    }

    /// Whether it starts again after its end.
    pub fn repeats(&self) -> bool {
        self.cycle == Cycle::Loop
    }

    /// Leaves out the time since the last look if that is longer than this, and says whether it did.
    pub fn skip_gap(&mut self, now: f32, longest: Option<f32>) -> bool {
        let is_gap = self.last.zip(longest).is_some_and(|(last, longest)| now - last > longest);
        if is_gap {
            self.last = Some(now);
        }
        is_gap
    }

    /// Its time, between its start and its end.
    pub fn at(&mut self, now: f32) -> f32 {
        let time = self.without_end(now);
        let (start, duration) = (self.start, self.end - self.start);
        let time = match self.cycle {
            Cycle::Loop | Cycle::Reverse if duration == 0.0 => start,
            Cycle::Loop => {
                let time = start + (time - start) % duration;
                if time < start { time + duration } else { time }
            }
            Cycle::Reverse => {
                let time = time.rem_euclid(2.0 * duration);
                start + if time > duration { 2.0 * duration - time } else { time }
            }
            Cycle::Stay => time,
        };
        let time = if time > self.end { self.end } else { time.max(start) };
        if self.backwards { self.end - (time - start) } else { time }
    }

    /// Its time if it had no start and no end.
    pub fn without_end(&mut self, now: f32) -> f32 {
        let step = match self.last.replace(now) {
            Some(last) => now - last,
            None if self.starts_at_zero => 0.0,
            None => now,
        };
        self.passed += step * self.frequency;
        self.passed + self.phase
    }

    /// How long it runs until it starts again.
    pub fn duration(&self) -> f32 {
        self.end - self.start
    }
}

/// Whether a sequence says what time it is for a controller.
pub fn is_managed(controller: &Controller) -> bool {
    controller.flags & MANAGED != 0
}

#[cfg(test)]
mod tests {
    use f4_formats::nif::Link;

    use super::*;

    fn clock(flags: u16) -> Option<Clock> {
        let none = Link(None);
        Clock::new(&Controller { next: none, flags, frequency: 2.0, phase: 1.0, start: 0.0, end: 4.0, target: none })
    }

    #[test]
    fn time_starts_again_turns_or_stays() {
        let times = |cycle| {
            let mut clock = clock(cycle | ACTIVE).unwrap();
            [0.0, 1.0, 2.0, 3.0].map(|now| clock.at(now))
        };
        assert_eq!(times(0), [1.0, 3.0, 1.0, 3.0]);
        assert_eq!(times(2), [1.0, 3.0, 3.0, 1.0]);
        assert_eq!(times(4), [1.0, 3.0, 4.0, 4.0]);
    }

    #[test]
    fn some_clocks_wait() {
        assert!(clock(0).is_none() && clock(ACTIVE | MANAGED).is_none());
        let mut clock = clock(ACTIVE | STARTS_AT_ZERO).unwrap();
        // The phase is 1, and time runs twice as fast.
        assert_eq!([10.0, 11.0].map(|now| clock.at(now)), [1.0, 3.0]);
        clock.restart();
        assert_eq!([20.0, 21.0].map(|now| clock.at(now)), [1.0, 3.0]);
    }
}
