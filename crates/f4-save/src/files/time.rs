//! Times as saves and their names have them.

use std::time::{Duration, SystemTime};

/// A moment as the header of a save has it: in units of 100 ns since the year 1601 began, in UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Moment(pub u64);

const SECONDS_PER_DAY: u64 = 24 * 60 * 60;

impl Moment {
    const PER_SECOND: u64 = 10_000_000;
    const NANOSECONDS: u32 = 100;
    /// Days from the beginning of 1601 to that of 1970.
    const DAYS_TO_UNIX: u64 = 134_774;

    /// The date and the time of day without anything between, such as `20281023094700`.
    pub fn digits(self) -> String {
        let seconds = self.0 / Self::PER_SECOND;
        let (year, month, day) = date(seconds / SECONDS_PER_DAY);
        let second = seconds % SECONDS_PER_DAY;
        let (hour, minute, second) = (second / 3600, second / 60 % 60, second % 60);
        format!("{year}{month:02}{day:02}{hour:02}{minute:02}{second:02}")
    }
}

impl From<SystemTime> for Moment {
    /// What is before the year 1601 becomes its beginning.
    fn from(time: SystemTime) -> Self {
        let units = |time: Duration| {
            time.as_secs().saturating_mul(Self::PER_SECOND) + u64::from(time.subsec_nanos() / Self::NANOSECONDS)
        };
        let unix = Self::DAYS_TO_UNIX * SECONDS_PER_DAY * Self::PER_SECOND;
        Self(match time.duration_since(SystemTime::UNIX_EPOCH) {
            Ok(after) => unix.saturating_add(units(after)),
            Err(before) => unix.saturating_sub(units(before.duration())),
        })
    }
}

/// The year, month and day, by the number of days since the beginning of 1601.
fn date(days: u64) -> (u64, u64, u64) {
    const PER_400_YEARS: u64 = 146_097;
    const PER_100_YEARS: u64 = 36_524;
    const PER_4_YEARS: u64 = 1_461;
    const PER_YEAR: u64 = 365;

    // 1601 is the first of 400 years after which the calendar repeats. The last day of a leap year would begin a fifth
    // year, or a fifth century, so it is held back.
    let (cycles, day) = (days / PER_400_YEARS, days % PER_400_YEARS);
    let centuries = (day / PER_100_YEARS).min(3);
    let day = day - centuries * PER_100_YEARS;
    let (fours, day) = (day / PER_4_YEARS, day % PER_4_YEARS);
    let years = (day / PER_YEAR).min(3);
    let mut day = day - years * PER_YEAR;

    let is_leap_year = years == 3 && (fours != 24 || centuries == 3);
    let february = if is_leap_year { 29 } else { 28 };
    let mut month = 1;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30] {
        if day < length {
            break;
        }
        day -= length;
        month += 1;
    }
    (1601 + cycles * 400 + centuries * 100 + fours * 4 + years, month, day + 1)
}

/// How long a character was played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayTime(pub Duration);

/// What stands behind the numbers of a [`PlayTime`], from the game settings of these names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayTimeWords {
    /// `sMenuDispalyDayAbbreviation`, `sMenuDispalyHourAbbreviation` and `sMenuDispalyMinuteAbbreviation`.
    pub short: [String; 3],
    /// `sMenuDispalyDays`, `sMenuDispalyHours` and `sMenuDispalyMinutes`, which begin with a space.
    pub long: [String; 3],
}

impl PlayTime {
    /// Full days, hours and minutes.
    fn parts(self) -> [u64; 3] {
        let minutes = self.0.as_secs() / 60;
        [minutes / 60 / 24, minutes / 60 % 24, minutes % 60]
    }

    /// Days, hours and minutes with two digits each, for the name of a file. From 100 days on there are more digits.
    pub fn digits(self) -> String {
        let [days, hours, minutes] = self.parts();
        format!("{days:02}{hours:02}{minutes:02}")
    }

    /// The text for the header of a save, from which menus take the short or the long half. In English it is like
    /// `0d.1h.23m.0 days.1 hours.23 minutes`.
    pub fn text(self, words: &PlayTimeWords) -> String {
        let halves = [&words.short, &words.long];
        let parts = halves.into_iter().flat_map(|half| self.parts().into_iter().zip(half));
        parts.map(|(number, word)| format!("{number}{word}")).collect::<Vec<_>>().join(".")
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::{Moment, PlayTime, PlayTimeWords};

    fn at(unix_seconds: u64) -> String {
        Moment::from(SystemTime::UNIX_EPOCH + Duration::from_secs(unix_seconds)).digits()
    }

    #[test]
    fn dates_are_those_of_the_calendar() {
        assert_eq!(Moment(0).digits(), "16010101000000");
        assert_eq!(at(0), "19700101000000");
        // Days around the ends of months, of leap years, and of the century that has a leap year at its end.
        assert_eq!(at(951_782_399), "20000228235959");
        assert_eq!(at(951_782_400), "20000229000000");
        assert_eq!(at(951_868_800), "20000301000000");
        assert_eq!(at(978_220_800), "20001231000000");
        assert_eq!(at(978_307_200), "20010101000000");
        assert_eq!(at(1_735_603_200), "20241231000000");
        assert_eq!(at(1_798_848_230), "20270102000350");
        // 2100 has no leap day.
        assert_eq!(at(4_107_542_400), "21000301000000");
    }

    #[test]
    fn moments_before_the_first_are_the_first() {
        let long_ago = SystemTime::UNIX_EPOCH.checked_sub(Duration::from_secs(20_000_000_000));
        assert_eq!(long_ago.map(Moment::from), Some(Moment(0)));
    }

    #[test]
    fn play_time_has_days_hours_and_minutes() {
        let words = PlayTimeWords {
            short: ["d", "h", "m"].map(String::from),
            long: [" days", " hours", " minutes"].map(String::from),
        };
        let time = PlayTime(Duration::from_secs(2 * 86_400 + 3 * 3_600 + 4 * 60 + 59));
        assert_eq!(time.digits(), "020304");
        assert_eq!(time.text(&words), "2d.3h.4m.2 days.3 hours.4 minutes");
        assert_eq!(PlayTime(Duration::from_hours(100 * 24)).digits(), "1000000");
    }
}
