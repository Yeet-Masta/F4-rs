//! Days of a year.

/// How many days each month has. No year has 366.
const MONTHS: [u16; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
const DAYS_IN_YEAR: u16 = 365;

/// A day of a year.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    /// The year as [`Calendar`](super::Calendar) counts it.
    pub year: u16,
    /// The days of the year before this one.
    day_of_year: u16,
}

/// How many days a month has, which is counted from 1. The original says 0 for others.
pub(super) fn days_in_month(month: i8) -> u16 {
    usize::try_from(month).ok().and_then(|month| MONTHS.get(month.checked_sub(1)?)).copied().unwrap_or(0)
}

impl Date {
    /// A day and a month that both count from 1. Too late ones become the last one.
    pub fn new(day: u16, month: u16, year: u16) -> Self {
        let month = usize::from(month.clamp(1, 12)) - 1;
        let before: u16 = MONTHS[..month].iter().sum();
        // Day 0 is that before the first one.
        let day = (i32::from(day) - 1).min(i32::from(MONTHS[month]) - 1);
        Self { year, day_of_year: (day + i32::from(before)) as u16 }
    }

    /// The date after so many days. Numbers close to 65536 go back.
    ///
    /// As in the original, the day after the last one of a year is that one again, and the first one of the next year
    /// is left out.
    #[must_use]
    pub fn after(self, days: u16) -> Self {
        let mut date = Self { day_of_year: self.day_of_year.wrapping_add(days), ..self };
        while date.day_of_year > DAYS_IN_YEAR {
            date.day_of_year -= DAYS_IN_YEAR;
            date.year = date.year.wrapping_add(1);
        }
        date
    }

    /// The day of the month and the month, both from 1.
    pub fn day_and_month(self) -> (u16, u16) {
        let mut day = self.day_of_year.min(DAYS_IN_YEAR - 1);
        let mut month = 1;
        for length in MONTHS {
            if day < length {
                break;
            }
            day -= length;
            month += 1;
        }
        (day + 1, month)
    }

    /// The day of the week from 0 to 6. Each year begins with day 0.
    pub fn weekday(self) -> u16 {
        self.day_of_year % 7
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_follow_each_other() {
        let end_of_february = Date::new(28, 2, 77);
        assert_eq!(end_of_february.after(1).day_and_month(), (1, 3));
        assert_eq!(end_of_february.after(u16::MAX).day_and_month(), (27, 2));
        assert_eq!(Date::new(40, 20, 77), Date::new(31, 12, 77));
    }

    #[test]
    fn the_first_day_of_a_year_is_left_out() {
        let last = Date::new(31, 12, 77);
        assert_eq!(last.after(1).day_and_month(), (31, 12));
        let next = last.after(2);
        assert_eq!((next.day_and_month(), next.year), ((2, 1), 78));
    }
}
