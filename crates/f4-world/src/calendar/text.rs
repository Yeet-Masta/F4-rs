//! The time as people read it.

use f4_core::name::Name;
use f4_forms::setting::GameSettings;

use super::{Calendar, DAY, Span, Spans, whole};

/// What a text can show of a number of days. Texts name it in tags such as `<Global.Hour12=GameDaysPassed>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The day of the month. As in the original, this is one less than [`now_as_text`](Calendar::now_as_text) says.
    Day,
    /// The month as a number.
    Month,
    /// The name of the month.
    MonthWord,
    /// The year.
    Year,
    /// The name of the day of the week.
    Weekday,
    /// The hour from 0 to 23.
    Hour,
    /// The hour from 1 to 12.
    Hour12,
    /// The minutes with two digits.
    Minutes,
    /// Whether it is before or after noon.
    Meridiem,
    /// The name of the part of the day.
    TimeSpan,
    /// The number itself as a time that is left, in hours or minutes.
    Timer,
}

impl Part {
    /// The part that a tag names, if there is one.
    pub fn named(name: Name) -> Option<Self> {
        const NAMES: [(&str, Part); 11] = [
            ("Day", Part::Day),
            ("Month", Part::Month),
            ("MonthWord", Part::MonthWord),
            ("Year", Part::Year),
            ("Weekday", Part::Weekday),
            ("Hour", Part::Hour),
            ("Hour12", Part::Hour12),
            ("Minutes", Part::Minutes),
            ("Meridiem", Part::Meridiem),
            ("TimeSpan", Part::TimeSpan),
            ("Timer", Part::Timer),
        ];
        NAMES.into_iter().find(|&(known, _)| Name::new(known) == name).map(|(_, part)| part)
    }
}

/// The words for times, in the language of the plugins.
#[derive(Clone, Debug)]
pub struct Words {
    weekdays: [String; 7],
    months: [String; 12],
    /// Before and after noon.
    halves: [String; 2],
    /// Sunrise, morning, afternoon, evening, sunset, night and midnight.
    spans: [String; 7],
    hours: String,
    minutes: String,
}

impl Words {
    /// Takes each one from the setting with a name.
    pub fn new(word: impl Fn(&str) -> String) -> Self {
        Self {
            weekdays: [
                "sDaySunday",
                "sDayMonday",
                "sDayTuesday",
                "sDayWednesday",
                "sDayThursday",
                "sDayFriday",
                "sDaySaturday",
            ]
            .map(&word),
            months: [
                "sMonthJanuary",
                "sMonthFebruary",
                "sMonthMarch",
                "sMonthApril",
                "sMonthMay",
                "sMonthJune",
                "sMonthJuly",
                "sMonthAugust",
                "sMonthSeptember",
                "sMonthOctober",
                "sMonthNovember",
                "sMonthDecember",
            ]
            .map(&word),
            halves: ["sTimeAM", "sTimePM"].map(&word),
            spans: [
                "sTimeSpanSunrise",
                "sTimeSpanMorning",
                "sTimeSpanAfternoon",
                "sTimeSpanEvening",
                "sTimeSpanSunset",
                "sTimeSpanNight",
                "sTimeSpanMidnight",
            ]
            .map(&word),
            hours: word("sTimeHours"),
            minutes: word("sTimeMinutes"),
        }
    }

    /// The words of the plugins. Those that no plugin has are empty. The original has names out of Skyrim for them.
    pub fn of_plugins(settings: &GameSettings) -> Self {
        Self::new(|name| settings.text(Name::new(name)).unwrap_or_default().to_owned())
    }

    fn half(&self, is_morning: bool) -> &str {
        let [morning, afternoon] = &self.halves;
        if is_morning { morning } else { afternoon }
    }
}

impl Calendar {
    /// The date and the time now, such as `10.23.2287    9:05AM`.
    pub fn now_as_text(&self, words: &Words) -> String {
        let hour = self.hour.floor() as i32 as u8;
        let minutes = ((self.hour - f32::from(hour)) * 60.0).floor() as i32 as u8;
        let [month, day] = [self.month, self.day].map(|number| whole(number) as i8);
        let half = words.half(self.hour < 12.0);
        format!(
            "{month}.{day:02}.2{}    {}:{minutes:02}{half}",
            whole(self.year) as u32,
            hour_of_12(i32::from(hour) % 12)
        )
    }

    /// A part of the time when so many days of the game are over, or of a time that is left.
    pub fn text(&self, part: Part, days: f32, words: &Words, spans: &Spans) -> String {
        let date = || self.date_after(days);
        let hours = days % 1.0 * DAY;
        let hour = hours as i32;
        match part {
            Part::Day => (date().day_and_month().0 - 1).to_string(),
            Part::Month => date().day_and_month().1.to_string(),
            Part::MonthWord => words.months[usize::from(date().day_and_month().1) - 1].clone(),
            Part::Year => date().year.to_string(),
            Part::Weekday => words.weekdays[usize::from(date().weekday())].clone(),
            Part::Hour => hour.to_string(),
            Part::Hour12 => hour_of_12(hour).to_string(),
            Part::Minutes => format!("{:02}", (hours % 1.0 * 60.0) as i32),
            Part::Meridiem => words.half(hour < 12).to_owned(),
            Part::TimeSpan => spans.at(hours).and_then(|span| words.span(span)).unwrap_or_default().to_owned(),
            Part::Timer if days <= 0.0 => format!("0 {}", words.minutes),
            Part::Timer if days >= 1.0 => format!("{days:.1} {}", words.hours),
            Part::Timer => format!("{:.0} {}", days * 60.0, words.minutes),
        }
    }
}

impl Words {
    /// The name of a part of the day, if it has one.
    fn span(&self, span: Span) -> Option<&str> {
        let place = Span::NAMED.iter().position(|&named| named == span)?;
        self.spans.get(place).map(String::as_str)
    }
}

/// The hour that a clock with 12 of them shows.
fn hour_of_12(hour: i32) -> i32 {
    match hour {
        0 => 12,
        13.. => hour - 12,
        _ => hour,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clocks_have_12_hours() {
        assert_eq!([0, 1, 12, 13, 23].map(hour_of_12), [12, 1, 12, 1, 11]);
    }

    #[test]
    fn now_is_a_date_and_a_time() {
        let words = Words::new(|name| name.trim_start_matches("sTime").to_owned());
        let calendar = Calendar { year: 287.0, month: 10.0, day: 3.0, hour: 21.125, ..Calendar::default() };
        assert_eq!(calendar.now_as_text(&words), "10.03.2287    9:07PM");
    }
}
