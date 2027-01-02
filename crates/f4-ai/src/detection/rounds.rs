//! How often each observer looks around for people who matter to them.

use f4_core::{random::Random, settings};
use f4_world::time::{Clock, Timer};

settings! {
    /// Seconds from one look around to the next, for everybody but the player.
    pub struct Rounds {
        /// The shortest time.
        shortest: f32 = Game("fDetectionUpdateTimeMin", 1.0),
        /// The longest time.
        longest: f32 = Game("fDetectionUpdateTimeMax", 2.0),
        /// The shortest time while there is much going on.
        shortest_if_busy: f32 = Game("fDetectionUpdateTimeMinComplex", 2.5),
        /// The longest time while there is much going on.
        longest_if_busy: f32 = Game("fDetectionUpdateTimeMaxComplex", 5.0),
        /// How many observers can look around in one frame.
        most: i32 = Ini("iUpdateDetectionsAllowedPerFrame:General", 100),
    }
}

impl Rounds {
    /// Whether an observer looks around now, if `count` others did so in this frame. They do it by
    /// [`Detection::look_around`](super::Detection::look_around).
    ///
    /// A timer that is [stopped](Timer::STOPPED) makes them look around as soon as they can.
    pub fn is_due(&self, timer: Timer, count: u32, clock: Clock) -> bool {
        timer.is_over(clock) && i64::from(count) < i64::from(self.most)
    }

    /// Starts to wait for the next time.
    pub fn next(&self, is_busy: bool, random: &mut Random, clock: Clock) -> Timer {
        let seconds = if is_busy {
            random.between(self.shortest_if_busy, self.longest_if_busy)
        } else {
            random.between(self.shortest, self.longest)
        };
        Timer::start(seconds, clock)
    }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use f4_world::time::{Clock, Timer};

    use super::Rounds;

    #[test]
    fn a_round_takes_one_or_two_seconds() {
        let (rounds, mut random, start) = (Rounds::default(), Random::new(1), Clock::default());
        let after = |seconds| {
            let mut clock = start;
            clock.advance(seconds);
            clock
        };
        for _ in 0..100 {
            let timer = rounds.next(false, &mut random, start);
            assert!(!rounds.is_due(timer, 0, after(0.99)) && rounds.is_due(timer, 0, after(2.0)));
            let timer = rounds.next(true, &mut random, start);
            assert!(!rounds.is_due(timer, 0, after(2.49)) && rounds.is_due(timer, 0, after(5.0)));
        }
        assert!(rounds.is_due(Timer::STOPPED, 99, start) && !rounds.is_due(Timer::STOPPED, 100, start));
    }
}
