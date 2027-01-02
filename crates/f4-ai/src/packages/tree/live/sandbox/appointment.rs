//! When people in a sandbox sleep and eat.

use f4_core::{
    formulas::activities::{DailyRoutine, Routine},
    random::Random,
};

/// How many hours a day has.
const DAY: f32 = 24.0;

/// What somebody does next by the clock, or does now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Appointments {
    /// What it is. Nothing if it is not planned yet.
    pub routine: Option<Routine>,
    /// The day on which it begins, by the number of midnights that have passed.
    pub day: u32,
    /// The hour at which it begins.
    pub start: f32,
    /// How many hours it takes.
    pub duration: f32,
}

/// Whether an appointment has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Ahead,
    Today,
    Earlier,
}

impl Appointments {
    /// The day and the hour at which it ends.
    fn end(&self) -> (u32, f32) {
        /// The original has no limit, and never ends if a setting is beyond all measure.
        const MOST_DAYS: u32 = 1000;

        let (mut days, mut hour) = (0, self.start + self.duration);
        while hour >= DAY && days < MOST_DAYS {
            hour -= DAY;
            days += 1;
        }
        (self.day.saturating_add(days), hour)
    }

    fn ended(&self, day: u32, hour: f32) -> End {
        let (last_day, end) = self.end();
        if self.routine.is_none() || day > last_day {
            End::Earlier
        } else if day == last_day && hour >= end {
            End::Today
        } else {
            End::Ahead
        }
    }

    /// Whether it is over, so that another one is due.
    pub fn is_over(&self, day: u32, hour: f32) -> bool {
        self.ended(day, hour) != End::Ahead
    }

    /// What somebody has to do now, if it is time for it.
    pub fn current(&self, day: u32, hour: f32) -> Option<Routine> {
        let has_begun = (day, hour) >= (self.day, self.start);
        self.routine.filter(|_| has_begun && !self.is_over(day, hour))
    }

    /// Plans the next appointment if the last one is over: the one that begins first of all.
    ///
    /// Times are different each day. What has just ended does not come again on the same day.
    pub fn plan(&mut self, day: u32, hour: f32, habits: &DailyRoutine, random: &mut Random) {
        let ended = self.ended(day, hour);
        if ended == End::Ahead {
            return;
        }
        let last = self.routine.filter(|_| ended == End::Today);
        let mut soonest = f32::MAX;
        for routine in [Routine::Sleep, Routine::Breakfast, Routine::Lunch, Routine::Dinner] {
            let time = habits.plan(routine, random);
            let has_passed = hour >= time.start + time.duration;
            if !has_passed && last == Some(routine) {
                continue;
            }
            let wait = if has_passed { time.start + DAY } else { time.start } - hour;
            if wait > 0.0 && wait >= soonest {
                continue;
            }
            soonest = wait;
            *self = Self {
                routine: Some(routine),
                day: if has_passed { day.saturating_add(1) } else { day },
                start: time.start,
                duration: time.duration,
            };
            if wait <= 0.0 {
                break;
            }
        }
    }
}
