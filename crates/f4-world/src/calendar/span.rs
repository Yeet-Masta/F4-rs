//! Parts of a day that have a name.

use f4_core::settings::settings;

/// A part of a day. Some of them overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say all that is known")]
pub enum Span {
    Sunrise,
    Morning,
    Afternoon,
    Evening,
    Sunset,
    Night,
    Midnight,
    /// From the beginning of the sunrise to the end of the afternoon, and not to that of the sunset.
    AnyDay,
    /// The rest of the day.
    AnyNight,
}

settings! {
    /// When each part of a day begins and ends, in hours since midnight.
    pub struct Spans {
        /// Sunrise.
        sunrise_start: f32 = Game("fTimeSpanSunriseStart", 6.0),
        /// Sunrise.
        sunrise_end: f32 = Game("fTimeSpanSunriseEnd", 9.0),
        /// Morning.
        morning_start: f32 = Game("fTimeSpanMorningStart", 9.0),
        /// Morning.
        morning_end: f32 = Game("fTimeSpanMorningEnd", 12.0),
        /// Afternoon.
        afternoon_start: f32 = Game("fTimeSpanAfternoonStart", 12.0),
        /// Afternoon.
        afternoon_end: f32 = Game("fTimeSpanAfternoonEnd", 16.0),
        /// Evening.
        evening_start: f32 = Game("fTimeSpanEveningStart", 16.0),
        /// Evening.
        evening_end: f32 = Game("fTimeSpanEveningEnd", 18.5),
        /// Sunset.
        sunset_start: f32 = Game("fTimeSpanSunsetStart", 18.0),
        /// Sunset.
        sunset_end: f32 = Game("fTimeSpanSunsetEnd", 21.0),
        /// Night.
        night_start: f32 = Game("fTimeSpanNightStart", 21.0),
        /// Night.
        night_end: f32 = Game("fTimeSpanNightEnd", 0.0),
        /// Midnight.
        midnight_start: f32 = Game("fTimeSpanMidnightStart", 0.0),
        /// Midnight.
        midnight_end: f32 = Game("fTimeSpanMidnightEnd", 6.0),
    }
}

impl Span {
    /// Those that have a name of their own, in their order.
    pub(super) const NAMED: [Self; 7] =
        [Self::Sunrise, Self::Morning, Self::Afternoon, Self::Evening, Self::Sunset, Self::Night, Self::Midnight];
}

impl Spans {
    /// When a part of the day begins and ends.
    pub fn hours(&self, span: Span) -> [f32; 2] {
        match span {
            Span::Sunrise => [self.sunrise_start, self.sunrise_end],
            Span::Morning => [self.morning_start, self.morning_end],
            Span::Afternoon => [self.afternoon_start, self.afternoon_end],
            Span::Evening => [self.evening_start, self.evening_end],
            Span::Sunset => [self.sunset_start, self.sunset_end],
            Span::Night => [self.night_start, self.night_end],
            Span::Midnight => [self.midnight_start, self.midnight_end],
            Span::AnyDay => [self.sunrise_start, self.afternoon_end],
            Span::AnyNight => [self.afternoon_end, self.sunrise_start],
        }
    }

    /// Whether an hour is in a part of the day. It can begin before midnight and end after it.
    pub fn contains(&self, span: Span, hour: f32) -> bool {
        let [start, end] = self.hours(span);
        if end > start { hour >= start && hour < end } else { hour >= start || hour < end }
    }

    /// The first part of the day that an hour is in.
    pub fn at(&self, hour: f32) -> Option<Span> {
        Span::NAMED.into_iter().find(|&span| self.contains(span, hour))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_has_parts() {
        let spans = Spans::default();
        let parts = [3.0, 6.0, 18.2, 19.0, 23.0].map(|hour| spans.at(hour));
        assert_eq!(parts, [Span::Midnight, Span::Sunrise, Span::Evening, Span::Sunset, Span::Night].map(Some));
        assert!(spans.contains(Span::AnyNight, 2.0) && !spans.contains(Span::AnyNight, 12.0));
        // The evening counts as night.
        assert!(spans.contains(Span::AnyNight, 17.0) && !spans.contains(Span::AnyDay, 17.0));
    }
}
