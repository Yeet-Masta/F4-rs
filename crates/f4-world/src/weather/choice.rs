//! One weather out of many.

use f4_core::random::Random;
use f4_forms::{Forms, Link, global::Global, sky::ClimateWeather, weather::Weather};

/// Weathers and how likely each of them is now.
#[derive(Clone, Copy)]
pub struct WeatherChances<'a> {
    /// The weathers of a climate or a region.
    pub weathers: &'a [ClimateWeather],
    /// The values that global variables have now.
    pub value: &'a dyn Fn(Link<Global>) -> Option<f32>,
}

/// What kind of weather it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say all that is known")]
pub enum Kind {
    Pleasant,
    Cloudy,
    Rainy,
    Snow,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Pleasant, Self::Cloudy, Self::Rainy, Self::Snow];

    /// The bit of this kind in the flags of a weather.
    fn bit(self) -> u8 {
        1 << self as u8
    }

    /// The kind of a weather, if it has one. Of several, the first one counts.
    pub fn of(weather: &Weather) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.is_of(weather))
    }

    fn is_of(self, weather: &Weather) -> bool {
        weather.numbers.flags & self.bit() != 0
    }
}

impl WeatherChances<'_> {
    fn chance(&self, weather: &ClimateWeather) -> u32 {
        const LIMIT: f32 = (1_u64 << 63) as f32;
        match weather.chance_from.and_then(self.value) {
            // What does not fit becomes a number whose lower half is 0.
            Some(value) if value.abs() < LIMIT => value as i64 as u32,
            Some(_) => 0,
            None => weather.chance,
        }
    }

    /// Whether a weather can come from here.
    pub fn have(&self, weather: Option<Link<Weather>>) -> bool {
        self.weathers.iter().any(|entry| Some(entry.weather) == weather && self.chance(entry) != 0)
    }

    /// Picks one of them. Uses up no random number if none is possible.
    pub fn pick(&self, dice: &mut Random) -> Option<Link<Weather>> {
        let total = self.weathers.iter().fold(0_u32, |total, entry| total.wrapping_add(self.chance(entry)));
        if total == 0 {
            return None;
        }
        // Large numbers of the game's dice are multiples of 256, so not each remainder comes up if `total` is even.
        // With the usual 100, only each fourth does.
        let mut left = dice.below(u32::MAX) % total;
        for entry in self.weathers {
            let chance = self.chance(entry);
            if left < chance {
                return Some(entry.weather);
            }
            left -= chance;
        }
        // Only chances that add up to more than fits get here.
        self.weathers.last().map(|entry| entry.weather)
    }

    /// The weather of a kind that has the smallest chance, also if that is 0.
    pub fn rarest(&self, kind: Kind, forms: &Forms) -> Option<Link<Weather>> {
        let is_right = |entry: &&ClimateWeather| forms.get(entry.weather).is_some_and(|form| kind.is_of(&form.data));
        self.weathers.iter().filter(is_right).min_by_key(|entry| self.chance(entry)).map(|entry| entry.weather)
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::form::FormId;

    use super::*;

    fn entry(id: u32, chance: u32) -> ClimateWeather {
        ClimateWeather { weather: Link::new(FormId(id)), chance, chance_from: None }
    }

    #[test]
    fn likelier_weathers_come_more_often() {
        let weathers = [entry(1, 75), entry(2, 0), entry(3, 25)];
        let chances = WeatherChances { weathers: &weathers, value: &|_| None };
        let mut dice = Random::new(7);
        let mut counts = [0; 4];
        for _ in 0..4000 {
            counts[chances.pick(&mut dice).unwrap().id.0 as usize] += 1;
        }
        assert_eq!(counts[2], 0);
        assert!((2900..3200).contains(&counts[1]), "{counts:?}");
        let [second, third] = [2, 3].map(|id| chances.have(Some(Link::new(FormId(id)))));
        assert!(!second && third && !chances.have(None));
    }

    #[test]
    fn variables_change_chances() {
        let global = Link::new(FormId(9));
        let weathers = [entry(1, 1), ClimateWeather { chance_from: Some(global), ..entry(2, 0) }];
        for (value, expected) in [(f32::NAN, 1), (0.9, 1), (1e9, 2)] {
            let chances = WeatherChances { weathers: &weathers, value: &|_| Some(value) };
            assert_eq!(chances.pick(&mut Random::new(1)).unwrap().id.0, expected, "{value}");
        }
    }
}
