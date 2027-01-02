//! At which time a package runs.

use std::cmp::Ordering;

use f4_forms::package::Schedule;

/// A time in the game's calendar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// The month, from 1.
    pub month: u8,
    /// The day of the month, from 1.
    pub day: u8,
    /// The day of the week.
    pub weekday: Weekday,
    /// The hour, with its part that has passed.
    pub hour: f32,
}

/// A day of the week.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Weekday {
    Sunday,
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
}

impl Weekday {
    /// All of them, in the order of their numbers in the game.
    pub const ALL: [Self; 7] =
        [Self::Sunday, Self::Monday, Self::Tuesday, Self::Wednesday, Self::Thursday, Self::Friday, Self::Saturday];

    /// The day before.
    #[must_use]
    pub const fn before(self) -> Self {
        match self {
            Self::Sunday => Self::Saturday,
            Self::Monday => Self::Sunday,
            Self::Tuesday => Self::Monday,
            Self::Wednesday => Self::Tuesday,
            Self::Thursday => Self::Wednesday,
            Self::Friday => Self::Thursday,
            Self::Saturday => Self::Friday,
        }
    }

    /// Whether a schedule with this number in [`Schedule::day_of_week`] means this day.
    fn is_in(self, number: i8) -> bool {
        match number {
            0..=6 => Self::ALL[number as usize] == self,
            7 => !matches!(self, Self::Sunday | Self::Saturday),
            8 => matches!(self, Self::Sunday | Self::Saturday),
            9 => matches!(self, Self::Monday | Self::Wednesday | Self::Friday),
            10 => matches!(self, Self::Tuesday | Self::Thursday),
            _ => false,
        }
    }
}

/// What a schedule has if the day of the week or the hour does not matter.
const ANY: i8 = -1;
/// What it has if the month or the day of the month does not matter.
const ANY_DATE: i8 = 0;
/// The hours of a day.
const DAY: f32 = 24.0;

/// Whether a package with this schedule can run now.
///
/// If it runs past midnight, the day before counts as well. As in the original, it does so for the whole day, and not
/// only until the package ends: what begins on Monday at 22 for four hours also runs on Tuesday from 22 to 24. For the
/// same reason the month before counts on every day of a month.
pub fn is_on(schedule: &Schedule, now: &Moment) -> bool {
    let start = start_hour(schedule);
    let is_past_midnight = start + hours(schedule.minutes) > DAY;
    let month_before = if now.month > 1 { now.month - 1 } else { 12 };
    let day_before = if now.day > 1 { now.day - 1 } else { days_in(month_before) };

    let is_month = |month| schedule.month == month as i8;
    let is_day = |day| schedule.date == day as i8;
    let is_weekday = |weekday: Weekday| weekday.is_in(schedule.day_of_week);
    (schedule.month == ANY_DATE || is_month(now.month) || is_past_midnight && is_month(month_before))
        && (schedule.date == ANY_DATE || is_day(now.day) || is_past_midnight && is_day(day_before))
        && (schedule.day_of_week == ANY
            || is_weekday(now.weekday)
            || is_past_midnight && is_weekday(now.weekday.before()))
        && (schedule.hour == ANY || is_between(start, schedule.minutes, now.hour))
}

/// The hour at which a package with this schedule begins, with its minutes as a part.
pub fn start_hour(schedule: &Schedule) -> f32 {
    f32::from(schedule.hour) + hours(schedule.minute.into())
}

/// Which of two schedules begins first in a year. What begins at any time comes last.
///
/// For the day of the month, the original takes -1 for any, where it is 0 everywhere else. So packages for any day come
/// before those for a certain one. The minute does not count.
pub fn by_start(left: &Schedule, right: &Schedule) -> Ordering {
    let compare = |left: i8, right: i8, any: i8| (left == any, left).cmp(&(right == any, right));
    compare(left.month, right.month, ANY_DATE)
        .then(compare(left.date, right.date, ANY))
        .then(compare(left.day_of_week, right.day_of_week, ANY))
        .then(compare(left.hour, right.hour, ANY))
}

/// Whether it is that hour, or less than so many minutes later, also if midnight is between them.
fn is_between(start: f32, minutes: i32, hour: f32) -> bool {
    let end = start + hours(minutes);
    if hour == start {
        true
    } else if end >= DAY {
        (hour > start || hour < end - DAY) && hour < end
    } else {
        hour > start && hour < end
    }
}

fn hours(minutes: i32) -> f32 {
    minutes as f32 * (1.0 / 60.0)
}

/// How many days a month has. The game has no leap years.
pub(crate) fn days_in(month: u8) -> u8 {
    match month {
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use f4_forms::package::Schedule;

    use super::{Moment, Weekday, by_start, is_on};

    const ANY_TIME: Schedule = Schedule { month: 0, day_of_week: -1, date: 0, hour: -1, minute: 0, minutes: 0 };
    const MONDAY: Moment = Moment { month: 3, day: 1, weekday: Weekday::Monday, hour: 23.0 };

    #[test]
    fn a_night_begins_before_midnight_and_ends_after_it() {
        let night = Schedule { hour: 22, minutes: 8 * 60, ..ANY_TIME };
        for (hour, is_night) in [(21.9, false), (22.0, true), (23.9, true), (0.0, true), (5.9, true), (6.1, false)] {
            assert_eq!(is_on(&night, &Moment { hour, ..MONDAY }), is_night, "{hour}");
        }
    }

    #[test]
    fn the_day_before_counts_after_midnight() {
        let night = Schedule { day_of_week: 0, hour: 22, minutes: 8 * 60, ..ANY_TIME };
        assert!(is_on(&night, &Moment { hour: 3.0, ..MONDAY }));
        assert!(!is_on(&night, &Moment { hour: 12.0, ..MONDAY }));
        // The original does not see that this is the next night.
        assert!(is_on(&night, &MONDAY));

        let last_of_february = Schedule { day_of_week: -1, month: 2, date: 28, ..night };
        assert!(is_on(&last_of_february, &Moment { hour: 3.0, ..MONDAY }));
        assert!(!is_on(&last_of_february, &Moment { hour: 3.0, day: 2, ..MONDAY }));
    }

    #[test]
    fn what_begins_at_any_time_comes_last() {
        let morning = Schedule { hour: 8, ..ANY_TIME };
        assert_eq!(by_start(&morning, &ANY_TIME), Ordering::Less);
        assert_eq!(by_start(&Schedule { hour: 9, ..ANY_TIME }, &morning), Ordering::Greater);
        assert_eq!(by_start(&Schedule { month: 12, ..ANY_TIME }, &morning), Ordering::Less);
    }
}
