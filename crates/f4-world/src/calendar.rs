//! The time of the game: hours, days, months, and how fast they go by.

mod date;
mod rest;
mod span;
mod text;

use f4_forms::{Forms, form::FormId};

pub use date::Date;
pub use rest::{Rest, RestPace};
pub use span::{Span, Spans};
pub use text::{Part, Words};

/// How many hours a day has.
pub const DAY: f32 = 24.0;
/// What the original multiplies hours with to get days.
const DAYS_PER_HOUR: f32 = 1.0 / DAY;

/// What time it is in the game.
///
/// The numbers are those of six global variables. Scripts and the console set them as they like, so they are not
/// checked. Whoever reads or changes one of these variables has to do it [here](Self::global_mut).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Calendar {
    /// The year, `GameYear`. The game puts a 2 in front of it where it shows it: 287 is 2287.
    pub year: f32,
    /// The month from 1 to 12, `GameMonth`.
    pub month: f32,
    /// The day of the month from 1, `GameDay`.
    pub day: f32,
    /// The hours since midnight, `GameHour`.
    pub hour: f32,
    /// The days since the game began, with the part of today that is over, `GameDaysPassed`.
    pub days_passed: f32,
    /// How many times faster time goes by than outside of the game, `TimeScale`.
    pub time_scale: f32,
    /// How many midnights there were since the program started.
    pub midnights: u32,
    /// The whole days since the game began.
    whole_days: f32,
}

/// The time without any plugin.
impl Default for Calendar {
    fn default() -> Self {
        Self {
            year: 77.0,
            month: 8.0,
            day: 17.0,
            hour: 12.0,
            days_passed: 1.0,
            time_scale: 20.0,
            midnights: 0,
            whole_days: 0.0,
        }
    }
}

impl Calendar {
    /// The numbers of the variables that it is made of.
    const GLOBALS: [FormId; 6] = [FormId(0x35), FormId(0x36), FormId(0x37), FormId(0x38), FormId(0x39), FormId(0x3a)];

    /// The time at which a new game starts.
    pub fn new(forms: &Forms) -> Self {
        let mut calendar = Self::default();
        for id in Self::GLOBALS {
            if let Some((number, global)) = calendar.global_mut(id).zip(forms.globals.get(id)) {
                *number = global.data.value;
            }
        }
        calendar.days_passed += calendar.hour * DAYS_PER_HOUR;
        calendar
    }

    /// The value of a global variable, if it is one of those that the time is made of.
    pub fn global_mut(&mut self, id: FormId) -> Option<&mut f32> {
        let place = Self::GLOBALS.iter().position(|&global| global == id)?;
        let Self { year, month, day, hour, days_passed, time_scale, .. } = self;
        [year, month, day, hour, days_passed, time_scale].into_iter().nth(place)
    }

    /// Goes on counting days from the variables, after a save has set them.
    pub fn continue_from_save(&mut self) {
        self.whole_days = self.days_passed.floor();
    }

    /// Lets time go on by so many seconds outside of the game. Says whether another day has begun.
    ///
    /// As in the original, more than a day at once counts as one in [`days_passed`](Self::days_passed), and as one
    /// month at most.
    pub fn go_on(&mut self, seconds: f32) -> bool {
        const HOURS_PER_SECOND: f32 = 1.0 / 3600.0;
        const MONTHS: f32 = 12.0;
        let mut hour = seconds * self.time_scale * HOURS_PER_SECOND + self.hour;
        let is_new_day = hour > DAY;
        if is_new_day {
            let month_length = f32::from(date::days_in_month(whole(self.month) as i8));
            while hour > DAY {
                let earlier = hour - DAY;
                if earlier == hour {
                    // No number this large gets any smaller. The original would never stop.
                    hour = 0.0;
                    break;
                }
                hour = earlier;
                self.day += 1.0;
            }
            if self.day > month_length {
                self.day -= month_length;
                self.month += 1.0;
                if self.month >= MONTHS + 1.0 {
                    self.month -= MONTHS;
                    self.year += 1.0;
                }
            }
            self.midnights = self.midnights.wrapping_add(1);
            self.whole_days += 1.0;
        }
        self.days_passed = hour * DAYS_PER_HOUR + self.whole_days;
        self.hour = hour;
        is_new_day
    }

    /// Today.
    pub fn today(&self) -> Date {
        Date::new(whole(self.day) as i8 as u16, whole(self.month) as u16, whole(self.year) as u16)
    }

    /// The day on which so many days of the game are over.
    pub fn date_after(&self, days_passed: f32) -> Date {
        self.today().after(whole(days_passed - self.days_passed) as u16)
    }

    /// How many whole days are over.
    pub fn whole_days_passed(&self) -> u32 {
        whole(self.days_passed) as u32
    }

    /// How many whole hours are over.
    pub fn whole_hours_passed(&self) -> u32 {
        whole((self.days_passed * DAY).floor()) as u32
    }

    /// The day of the week, from 0 to 6, by the days that are over. Conditions use it.
    pub fn weekday(&self) -> u32 {
        self.whole_days_passed() % 7
    }
}

/// The whole part of a number. Outside of the range, it is what a processor gives the original.
fn whole(number: f32) -> i64 {
    const LIMIT: f32 = (1_u64 << 63) as f32;
    if number.abs() < LIMIT { number as i64 } else { i64::MIN }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// New year's eve, half an hour before midnight.
    const LATE: Calendar = Calendar {
        year: 77.0,
        month: 12.0,
        day: 31.0,
        hour: 23.5,
        days_passed: 10.0,
        time_scale: 20.0,
        midnights: 0,
        whole_days: 9.0,
    };

    #[test]
    fn a_year_ends() {
        let mut calendar = LATE;
        // An hour of the game is 3 minutes.
        assert!(!calendar.go_on(60.0));
        assert!(calendar.go_on(120.0));
        assert_eq!([calendar.year, calendar.month, calendar.day], [78.0, 1.0, 1.0]);
        assert!((calendar.hour - 0.5).abs() < 1e-4, "{calendar:?}");
        assert!((calendar.days_passed - 10.0 - 0.5 / 24.0).abs() < 1e-5, "{calendar:?}");
        assert_eq!(calendar.midnights, 1);
    }

    #[test]
    fn an_endless_time_ends() {
        // The original would take away days for ever.
        for hour in [f32::MAX, f32::INFINITY] {
            let mut calendar = Calendar { hour, ..LATE };
            calendar.go_on(0.0);
            assert_eq!(calendar.hour, 0.0);
        }
    }

    #[test]
    fn variables_are_the_time() {
        let mut calendar = LATE;
        *calendar.global_mut(FormId(0x38)).unwrap() = 8.0;
        *calendar.global_mut(FormId(0x3a)).unwrap() = 1.0;
        assert_eq!((calendar.hour, calendar.time_scale), (8.0, 1.0));
        assert_eq!(calendar.global_mut(FormId(0x3b)), None);
    }
}
