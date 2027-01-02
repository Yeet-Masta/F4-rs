//! The time of day, and how many hours the game has lasted.
//!
//! This is a stand-in with the few functions that a frame needs, named as those of the real calendar, which also knows
//! days, months and what scripts and sleep do to them.

use f4_core::name::Name;
use f4_forms::Forms;

const HOURS_OF_A_DAY: f32 = 24.0;

/// What time it is in the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Calendar {
    /// The hours since midnight.
    pub hour: f32,
    /// How many times faster time goes by than outside of the game, `TimeScale`.
    pub time_scale: f32,
    /// How many days are over. A game begins with one, so that no hour of it is the number 0, which means "never".
    days: u32,
}

/// Noon of the first day, without any plugin.
impl Default for Calendar {
    fn default() -> Self {
        Self { hour: HOURS_OF_A_DAY / 2.0, time_scale: 20.0, days: 1 }
    }
}

impl Calendar {
    /// Noon of the first day, with time as fast as the plugins say.
    pub fn new(forms: &Forms) -> Self {
        let scale = forms.named(Name::new("TimeScale")).and_then(|id| forms.globals.get(id));
        let usual = Self::default();
        Self { time_scale: scale.map_or(usual.time_scale, |scale| scale.data.value), ..usual }
    }

    /// Lets time go on by so many seconds outside of the game.
    pub fn go_on(&mut self, seconds: f32) {
        const SECONDS_OF_AN_HOUR: f32 = 3600.0;
        let hour = self.hour + seconds * self.time_scale / SECONDS_OF_AN_HOUR;
        // A script can set any scale. The days of a negative or endless one cannot be counted.
        self.days = self.days.saturating_add((hour / HOURS_OF_A_DAY) as u32);
        self.hour = hour.rem_euclid(HOURS_OF_A_DAY);
    }

    /// How many whole hours are over.
    pub fn whole_hours_passed(&self) -> u32 {
        self.days.saturating_mul(HOURS_OF_A_DAY as u32).saturating_add(self.hour as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::Calendar;

    #[test]
    fn days_go_by_faster_than_outside() {
        let mut calendar = Calendar { hour: 23.5, ..Calendar::default() };
        assert_eq!(calendar.whole_hours_passed(), 47);
        // An hour of the game is 3 minutes.
        calendar.go_on(180.0);
        assert!((calendar.hour - 0.5).abs() < 1e-5, "{calendar:?}");
        assert_eq!(calendar.whole_hours_passed(), 48);
        // Two days and an hour at once.
        calendar.go_on(49.0 * 180.0);
        assert!((calendar.hour - 1.5).abs() < 1e-3, "{calendar:?}");
        assert_eq!(calendar.whole_hours_passed(), 97);
    }
}
