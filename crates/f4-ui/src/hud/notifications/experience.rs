//! Experience that the player gets, counted up bit by bit.

use std::collections::VecDeque;

use f4_core::{formulas::experience::Levels, settings::settings};

use super::{Countdown, Moment};
use crate::hud::values::Fact;

settings! {
    /// How experience is counted.
    pub struct Counting {
        /// Which share of a level is added in each frame.
        speed: f32 = Ini("fXPAnimSpeed:Interface", 0.0025),
        /// For how many milliseconds one sees what was counted.
        stays: u32 = Ini("uXPNormalDelay:Interface", 1000),
        /// The same if the player has reached a level.
        stays_with_level: u32 = Ini("uXPLevelUpDelay:Interface", 5250),
        /// Milliseconds before the next experience is counted.
        pause: u32 = Ini("uXPCooldownTimer:Interface", 250),
        /// Milliseconds before one hears it.
        sound_delay: u32 = Ini("uDelayBeforePlayingXPSoundMS:Interface", 317),
        /// For how many milliseconds one does not hear it again, if more is added to what is counted.
        sound_pause: u32 = Ini("uXPSoundCooldownTimer:Interface", 1000),
        /// Whether one hears it again at all in that case.
        repeats_sound: bool = Ini("bCanPlayAnotherSoundIfAlreadyDisplaying:Interface", false),
    }
}

/// Experience that the player got.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gain {
    /// The player's level before.
    pub level: u32,
    /// All points before.
    pub before: f32,
    /// How many came.
    pub points: f32,
    /// Whether it is for a quest or a place, and is counted together with that [news](super::Notice).
    pub comes_with_news: bool,
}

/// What the meter of experience shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Counted {
    /// Points that were counted until now.
    pub points: u32,
    /// The part of the level that the player has, from 0 to 1. It is higher if they reach the next one.
    pub progress: f32,
    /// Whether the player has reached the next level in just this frame.
    pub reaches_level: bool,
    /// See [`Gain::comes_with_news`].
    pub comes_with_news: bool,
}

/// A [`Gain`] as parts of a level.
#[derive(Clone, Copy, Debug)]
struct Rise {
    gain: Gain,
    /// All points at the beginning of the level.
    level_begins: f32,
    /// From there to the next level.
    level_takes: f32,
    from: f32,
    to: f32,
}

impl Rise {
    fn new(gain: Gain, levels: &Levels) -> Self {
        let level_begins = levels.points(gain.level);
        let level_takes = levels.points(gain.level.wrapping_add(1)) - level_begins;
        let share = 1.0 / level_takes;
        let part_of_level = |points: f32| (points - level_begins) * share;
        let (from, to) = (part_of_level(gain.before), part_of_level(gain.points + gain.before));
        Self { gain, level_begins, level_takes, from, to }
    }

    /// The next part of the level after `progress`.
    fn after(&self, progress: f32, speed: f32) -> f32 {
        let next = progress + speed;
        if next > self.to {
            self.to
        } else if next >= self.from {
            next
        } else {
            self.from
        }
    }

    /// The points that were counted when the player has this part of the level.
    fn points_at(&self, progress: f32) -> u32 {
        rounded(progress * self.level_takes + self.level_begins - self.gain.before)
    }
}

/// The nearest whole number, as the original finds it. Half a point counts as one.
///
/// What an `i32` cannot hold becomes the lowest number that there is, and negative ones are very high ones.
fn rounded(points: f32) -> u32 {
    const TOO_HIGH: f32 = 2_147_483_648.0;
    let whole = if (-TOO_HIGH..TOO_HIGH).contains(&points) { points as i32 } else { i32::MIN };
    let is_half = points - whole as f32 >= 0.5;
    // It passes through a float once more, which has no room for all high numbers.
    (whole.wrapping_add(i32::from(is_half)) as f32) as i64 as u32
}

/// Counts up what the player gets, one [`Gain`] after the other.
#[derive(Debug, Default)]
pub struct Counter {
    waiting: VecDeque<Rise>,
    shown: Fact<Counted>,
    /// What belongs to the news that are shown now.
    announced: Option<Gain>,
    /// For how long one still sees what was counted.
    stays: Option<Countdown>,
    /// For how long nothing is counted.
    pause: Option<Countdown>,
    /// How long it takes until one hears something.
    sound_delay: Option<Countdown>,
    /// Since when one may hear it again, in milliseconds.
    sound_rests_until: Option<u64>,
}

impl Counter {
    /// What the meter shows, while something is counted.
    pub fn shown(&self) -> &Fact<Counted> {
        &self.shown
    }

    /// Whether something is counted, or was just now.
    pub fn is_busy(&self) -> bool {
        self.shown.get().is_some() || self.pause.is_some_and(|pause| !pause.is_over())
    }

    pub(super) fn add(&mut self, gain: Gain, levels: &Levels) {
        self.waiting.push_back(Rise::new(gain, levels));
    }

    /// Whether this is the next to be counted, and nothing else is now.
    pub(super) fn is_ready_for(&self, gain: &Gain) -> bool {
        !self.is_busy() && self.is_next(gain)
    }

    /// Whether this was counted, and one has seen it for long enough.
    pub(super) fn has_finished(&self, gain: &Gain) -> bool {
        self.stays.is_some_and(|stays| stays.is_over()) && !self.is_next(gain)
    }

    fn is_next(&self, gain: &Gain) -> bool {
        self.waiting.front().is_some_and(|rise| rise.gain == *gain)
    }

    /// The news that this belongs to are shown now, and it is counted after so many milliseconds.
    pub(super) fn announce(&mut self, gain: Gain, delay: u32) {
        self.announced = Some(gain);
        self.pause = Some(Countdown::new(delay));
    }

    /// The news are gone, and with them what was counted for them.
    pub(super) fn end_announced(&mut self, pause: u32) {
        self.shown.forget();
        self.announced = None;
        self.stays = None;
        self.pause = Some(Countdown::new(pause));
    }

    /// Goes on for a frame in which one can see the meter, and says whether one hears something.
    pub(super) fn update(&mut self, now: &Moment, counting: &Counting) -> bool {
        if let Some(stays) = &mut self.stays {
            stays.go_on(now.seconds);
            // What belongs to news stays until they go.
            if stays.is_over() && self.announced.is_none() {
                self.stays = None;
                self.shown.forget();
                self.pause = Some(Countdown::new(counting.pause));
            }
        } else if let Some(pause) = &mut self.pause {
            pause.go_on(now.seconds);
            if pause.is_over() {
                self.pause = None;
            }
        } else if let Some(rise) = self.waiting.front().copied().filter(|rise| self.may_count(&rise.gain)) {
            self.count(&rise, now, counting);
        }
        self.can_be_heard(now, counting)
    }

    /// What belongs to news has to wait for them.
    fn may_count(&self, gain: &Gain) -> bool {
        !gain.comes_with_news || self.announced == Some(*gain)
    }

    fn count(&mut self, rise: &Rise, now: &Moment, counting: &Counting) {
        let comes_with_news = rise.gain.comes_with_news;
        let Some(before) = self.shown.get().map(|counted| counted.progress) else {
            self.begin_sound(counting);
            self.shown.tell(Counted { points: 0, progress: rise.from, reaches_level: false, comes_with_news });
            return;
        };
        let progress = rise.after(before, counting.speed);
        let counted = Counted {
            points: rise.points_at(progress),
            progress,
            reaches_level: before < 1.0 && progress >= 1.0,
            comes_with_news,
        };
        self.shown.update(counted);
        if progress == rise.to {
            self.finish_rise(progress, now, counting);
        }
    }

    /// Goes on with the next gain at once if it is for the same level, and otherwise shows for a while what was counted.
    fn finish_rise(&mut self, progress: f32, now: &Moment, counting: &Counting) {
        let Some(done) = self.waiting.pop_front() else { return };
        let may_count_next = self.waiting.front().is_some_and(|next| self.may_count(&next.gain));
        let reached_level = progress >= 1.0;
        let stays = match self.waiting.front_mut() {
            None if reached_level => counting.stays_with_level,
            None => counting.stays,
            Some(next) if reached_level || next.gain.level != done.gain.level => counting.stays_with_level,
            Some(next) if !done.gain.comes_with_news && may_count_next => {
                next.gain.before = done.gain.before;
                next.gain.points += done.gain.points;
                next.from = done.from;
                let may_repeat = self.sound_rests_until.is_none_or(|end| now.milliseconds >= end);
                if counting.repeats_sound && may_repeat {
                    self.begin_sound(counting);
                }
                return;
            }
            Some(_) => counting.stays,
        };
        self.stays = Some(Countdown::new(stays));
    }

    fn begin_sound(&mut self, counting: &Counting) {
        if self.sound_delay.is_none_or(|delay| delay.is_over()) {
            self.sound_delay = Some(Countdown::new(counting.sound_delay));
        }
    }

    fn can_be_heard(&mut self, now: &Moment, counting: &Counting) -> bool {
        // A delay of 0 never ends, as in the original.
        let Some(delay) = self.sound_delay.as_mut().filter(|delay| self.shown.get().is_some() && !delay.is_over())
        else {
            return false;
        };
        delay.go_on(now.seconds);
        let is_heard = delay.is_over();
        if is_heard {
            self.sound_delay = None;
            self.sound_rests_until = Some(now.milliseconds + u64::from(counting.sound_pause));
        }
        is_heard
    }
}

#[cfg(test)]
mod tests {
    use f4_core::formulas::experience::Levels;

    use super::{Counter, Counting, Gain, Moment, rounded};

    #[test]
    fn points_are_rounded() {
        assert_eq!([0.49, 0.5, 1.5, 2.49].map(rounded), [0, 1, 2, 2]);
        assert_eq!(rounded(-1.0), u32::MAX);
        assert_eq!(rounded(3e9), 0x8000_0000);
        // 2^24 + 1 has no float of its own.
        assert_eq!(rounded(16_777_215.0), 16_777_215);
    }

    /// How often one hears two gains, of which the second is added to the first after so many milliseconds.
    fn sounds(repeats_sound: bool, milliseconds: u64) -> usize {
        let counting = Counting { speed: 1.0, sound_delay: 1, sound_pause: 100, repeats_sound, ..Counting::default() };
        let mut counter = Counter::default();
        for before in [0.0, 1.0] {
            counter.add(Gain { level: 1, before, points: 1.0, comes_with_news: false }, &Levels::default());
        }
        let times = [0, milliseconds, milliseconds + 50];
        times
            .into_iter()
            .filter(|time| {
                counter.update(&Moment { milliseconds: *time, seconds: 0.05, ..Moment::default() }, &counting)
            })
            .count()
    }

    #[test]
    fn a_sound_rests_before_it_comes_again() {
        assert_eq!([99, 100].map(|time| sounds(true, time)), [1, 2]);
        assert_eq!(sounds(false, 100), 1);
    }

    #[test]
    fn more_experience_is_added_to_what_is_counted() {
        let levels = Levels { first: 200, growth: 75 };
        let counting = Counting { speed: 0.25, ..Counting::default() };
        let mut counter = Counter::default();
        for (before, points) in [(0.0, 100.0), (100.0, 50.0)] {
            counter.add(Gain { level: 1, before, points, comes_with_news: false }, &levels);
        }
        let now = Moment { seconds: 0.1, ..Moment::default() };
        let mut counted = Vec::new();
        for _ in 0..5 {
            counter.update(&now, &counting);
            counted.extend(counter.shown.get().map(|counted| (counted.points, counted.progress)));
        }
        assert_eq!(counted, [(0, 0.0), (50, 0.25), (100, 0.5), (150, 0.75), (150, 0.75)]);
        assert!(counter.waiting.is_empty());
    }
}
