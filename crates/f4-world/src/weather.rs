//! The weather: which one there is, and how it turns into the next one.

mod choice;
mod downpour;
mod region;
mod sound;
mod wind;

use f4_core::{random::Random, settings::settings};
use f4_forms::{
    Forms, Link,
    cell::Cell,
    form::FormId,
    global::Global,
    region::Region,
    sky::{Climate, ClimateWeather},
    weather::Weather,
};
use glam::Vec2;

pub use choice::{Kind, WeatherChances};
pub use downpour::{Downpour, Falling, WetnessSettings, falling};
pub use sound::{Lightning, LightningSettings, Strike, heard};
pub use wind::{Gusts, Wind, WindSettings};

use crate::calendar::DAY;

settings! {
    /// How fast the weather changes.
    pub struct Pace {
        /// How many hours a weather stays at least.
        shortest_stay: f32 = Game("fWeatherDurationMin", 1.0),
        /// How many hours a weather stays at most.
        longest_stay: f32 = Game("fWeatherDurationMax", 23.0),
        /// How many hours it takes at least until a weather has turned into another one.
        shortest_change: f32 = Game("fWeatherTransMin", 0.01),
        /// How many hours it takes at most until a weather has turned into another one.
        longest_change: f32 = Game("fWeatherTransMax", 1.0),
        /// How many times faster that gets if somebody hurries, beyond the usual pace.
        hurry: f32 = Game("fWeatherTransAccel", 4.0),
    }
}

/// A part of 255 as a number from 0 to 1.
fn part(number: u8) -> f32 {
    f32::from(number) * (1.0 / 255.0)
}

/// What the weather depends on.
#[derive(Clone, Copy)]
pub struct Surroundings<'a> {
    /// All that plugins say.
    pub forms: &'a Forms,
    /// The values that global variables have now, which some chances are taken from.
    pub value: &'a dyn Fn(Link<Global>) -> Option<f32>,
    /// Hours since midnight.
    pub hour: f32,
    /// Whether the player is outside, under a whole sky. Elsewhere, the weather changes at once.
    pub is_outside: bool,
    /// How fast the weather changes.
    pub pace: &'a Pace,
}

/// The weather over time.
///
/// All of it is in saves, so all can be set. Somebody who does that has to look after it that there is a
/// [`before`](Self::before) only while there is a [`weather`](Self::weather).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Course {
    /// The climate. Without one, nothing ever changes.
    pub climate: Option<Link<Climate>>,
    /// The weather, or the one that there will be when the change is over.
    pub weather: Option<Link<Weather>>,
    /// The weather that turns into the other one.
    pub before: Option<Link<Weather>>,
    /// How much of the change is over, from 0 to 1.
    pub progress: f32,
    /// What the climate, or a script, has chosen for places without a region.
    pub usual: Option<Link<Weather>>,
    /// The weather that a script wants, whatever the region says.
    pub forced: Option<Link<Weather>>,
    /// The region that has chosen the weather.
    pub region: Option<Link<Region>>,
    /// The hour in which the weather began.
    pub began: f32,
    /// How much of a change was over when somebody began to hurry it.
    pub hurried_from: Option<f32>,
    /// The region whose weather the player was in when they were outside.
    pub outside_region: Option<Link<Region>>,
    /// The region whose weather one sees from the room that the player is in.
    pub room_region: Option<Link<Region>>,
    /// Whether the weather that there is has to give way to another one.
    pub chooses_again: bool,
    /// Whether the next change takes no time.
    pub changes_at_once: bool,
    /// Whether the weather was set from outside since the last step.
    pub was_set: bool,
    /// Whether another weather began with the last step.
    pub is_new: bool,
}

impl Course {
    /// The climate that is there if a world has none.
    const USUAL_CLIMATE: FormId = FormId(0x15f);
    /// The weather of climates that have none.
    const USUAL_WEATHER: FormId = FormId(0x15e);

    /// Changes the climate, and begins with a new weather. Without one, the climate stays, or is the usual one if there
    /// was none.
    pub fn set_climate(&mut self, climate: Option<Link<Climate>>, forms: &Forms) {
        let usual = || Some(Link::new(Self::USUAL_CLIMATE)).filter(|&usual| forms.get(usual).is_some());
        let climate = climate.or(self.climate).or_else(usual);
        if climate != self.climate {
            self.climate = climate;
            self.reset();
        }
    }

    /// Notes which regions the weather comes from. To call whenever the player gets into another cell.
    pub fn enter(&mut self, cell: &Cell, place: Vec2, forms: &Forms) {
        if cell.is_room() {
            self.room_region = cell.sky_region;
        } else {
            self.room_region = None;
            self.outside_region = region::with_weather(cell, place, forms);
        }
    }

    /// Lets the weather be another one from now on. `is_forced` weathers stay for as long as a weather of this climate
    /// does, also if there is another region. `hurries` makes a change that goes on faster, which also is the one that
    /// has to end before this weather can begin.
    pub fn change_to(&mut self, weather: Link<Weather>, is_forced: bool, hurries: bool, hour: f32) {
        if self.weather.is_none() {
            return self.set(weather, is_forced, hour);
        }
        if is_forced {
            self.forced = Some(weather);
        } else {
            self.usual = Some(weather);
            self.outside_region = None;
            self.region = None;
        }
        if hurries {
            self.hurried_from = self.before.and(self.hurried_from.or(Some(self.progress)));
        }
    }

    /// Sets the weather at once.
    pub fn set(&mut self, weather: Link<Weather>, is_forced: bool, hour: f32) {
        self.reset();
        self.weather = Some(weather);
        *(if is_forced { &mut self.forced } else { &mut self.usual }) = Some(weather);
        self.progress = 1.0;
        self.outside_region = None;
        self.began = hour;
        self.was_set = true;
    }

    /// Lets the region or the climate choose again, if a script has forced a weather.
    pub fn release(&mut self) {
        self.chooses_again |= self.forced.take().is_some();
    }

    /// Lets the next change take no time, as after a journey.
    pub fn change_at_once(&mut self) {
        self.changes_at_once = true;
    }

    /// Without any weather, as in a new game.
    fn reset(&mut self) {
        let Self { climate, progress, began, outside_region, room_region, .. } = *self;
        *self = Self { climate, progress, began, outside_region, room_region, ..Self::default() };
    }

    /// Goes on to an hour of the day.
    pub fn go_on(&mut self, around: &Surroundings<'_>, dice: &mut Random) {
        let Some(climate) = self.climate.and_then(|climate| around.forms.get(climate)) else { return };
        let time = self.time(around.hour);
        let stay = self.stay(&climate.data, around);
        if self.forced.is_some() && time > stay {
            self.release();
        }
        let chosen = self.forced.or_else(|| self.choose(&climate.data, time / stay, time > stay, around, dice));
        let chosen = chosen.or_else(|| {
            let is_missing = self.weather.is_none();
            is_missing.then(|| self.usual_or_new(&climate.data, around, dice))
        });
        let can_change = self.before.is_none() || self.changes_at_once;
        let next = chosen.filter(|_| can_change).filter(|&next| Some(next) != self.weather);
        if let Some(next) = next {
            self.before = self.weather.filter(|_| around.is_outside && !self.changes_at_once);
            self.weather = Some(next);
            self.began = around.hour;
        }
        self.is_new = next.is_some() || self.was_set;
        self.update_progress(around);
        self.chooses_again = false;
        self.changes_at_once = false;
        self.was_set = false;
    }

    /// The hours since the weather began. It never is more than a day, as only the time of the day is known.
    fn time(&self, hour: f32) -> f32 {
        let midnight = if hour < self.began { DAY } else { 0.0 };
        hour + midnight - self.began
    }

    /// For how many hours the weather stays.
    fn stay(&self, climate: &Climate, around: &Surroundings<'_>) -> f32 {
        const LEAST: f32 = 0.1;
        const MOST_VOLATILE: f32 = 255.0;
        let Some(weather) = self.weather.and_then(|weather| around.forms.get(weather)) else { return LEAST };
        let Pace { shortest_stay, longest_stay, .. } = around.pace;
        let volatility = (f32::from(climate.volatility) * weather.data.volatility).clamp(0.0, MOST_VOLATILE);
        let stay = (longest_stay - shortest_stay) * (MOST_VOLATILE - volatility) * (1.0 / 255.0) + shortest_stay;
        stay.max(LEAST)
    }

    /// The weather that the region or the climate wants. `age` is how much of its time the weather has had.
    fn choose(
        &mut self,
        climate: &Climate,
        age: f32,
        is_over: bool,
        around: &Surroundings<'_>,
        dice: &mut Random,
    ) -> Option<Link<Weather>> {
        let region = self.room_region.or(self.outside_region);
        let chances = region.map(|region| region::chances(region, around));
        let fits = chances.as_ref().is_none_or(|chances| chances.have(self.weather));
        let old_region = std::mem::replace(&mut self.region, region);
        // The younger the weather is, the likelier it stays also in another region that has it.
        if old_region != region || !fits || self.chooses_again {
            match chances {
                Some(chances) => {
                    let next = chances.pick(dice);
                    if next != self.weather && fits && dice.unit() > age { self.weather } else { next }
                }
                None => {
                    old_region?;
                    if self.weather != self.usual
                        && around.chances(&climate.weathers).have(self.weather)
                        && dice.unit() > age
                    {
                        self.usual = self.weather;
                    }
                    Some(self.usual_or_new(climate, around, dice))
                }
            }
        } else if let Some(chances) = chances {
            if is_over { chances.pick(dice) } else { None }
        } else {
            if is_over {
                self.usual = None;
            }
            Some(self.usual_or_new(climate, around, dice))
        }
    }

    /// The weather for places without a region.
    fn usual_or_new(&mut self, climate: &Climate, around: &Surroundings<'_>, dice: &mut Random) -> Link<Weather> {
        let chances = around.chances(&climate.weathers);
        *self.usual.get_or_insert_with(|| chances.pick(dice).unwrap_or_else(|| Link::new(Self::USUAL_WEATHER)))
    }

    fn update_progress(&mut self, around: &Surroundings<'_>) {
        let Some(weather) = self.weather else {
            self.progress = 0.0;
            return;
        };
        let Pace { shortest_change, longest_change, hurry, .. } = around.pace;
        self.progress = if self.before.is_some() {
            let transition = around.forms.get(weather).map_or(0, |weather| weather.data.numbers.transition);
            self.time(around.hour) / (part(transition) * (longest_change - shortest_change) + shortest_change)
        } else {
            1.0
        };
        if let Some(from) = self.hurried_from {
            self.progress = (self.progress - from) * (hurry + 1.0) + from;
        }
        if self.progress > 1.0 {
            self.hurried_from = None;
            self.before = None;
            self.progress = 1.0;
        }
    }

    /// A weather of a kind that there can be here, such as for a script that wants rain.
    pub fn find(&self, kind: Kind, around: &Surroundings<'_>) -> Option<Link<Weather>> {
        match self.room_region.or(self.outside_region) {
            Some(region) => region::chances(region, around).rarest(kind, around.forms),
            None => {
                let climate = around.forms.get(self.climate?)?;
                around.chances(&climate.data.weathers).rarest(kind, around.forms)
            }
        }
    }

    /// The factor of the weather for how far people see outside. Clear weather comes slowly at first, and bad weather
    /// goes slowly at the end.
    pub fn visibility(&self, forms: &Forms) -> f32 {
        let [Some(weather), before] = self.records(forms) else { return 1.0 };
        let (new, old) = (weather.visibility, before.map_or(weather.visibility, |before| before.visibility));
        let square = self.progress * self.progress;
        let part = if new > old { self.progress * 2.0 - square } else { square };
        (new - old) * part + old
    }

    /// The records of the weather that there is, and of the one that turns into it.
    fn records<'a>(&self, forms: &'a Forms) -> [Option<&'a Weather>; 2] {
        [self.weather, self.before].map(|weather| forms.get(weather?).map(|form| &form.data))
    }
}

impl<'a> Surroundings<'a> {
    /// The weathers of a list with the chances that they have now.
    fn chances(&self, weathers: &'a [ClimateWeather]) -> WeatherChances<'a> {
        WeatherChances { weathers, value: self.value }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_changes_without_a_climate() {
        let forms = Forms::default();
        let around =
            Surroundings { forms: &forms, value: &|_| None, hour: 3.0, is_outside: true, pace: &Pace::default() };
        let mut course = Course::default();
        course.go_on(&around, &mut Random::new(1));
        assert_eq!(course, Course::default());
    }

    #[test]
    fn scripts_change_the_weather() {
        let [rain, sun] = [FormId(0x900), FormId(0x901)].map(Link::new);
        let mut course = Course::default();
        // The first one is there at once.
        course.change_to(rain, false, false, 5.0);
        assert_eq!((course.weather, course.usual, course.progress), (Some(rain), Some(rain), 1.0));
        course.change_to(sun, true, true, 6.0);
        assert_eq!((course.weather, course.forced, course.hurried_from), (Some(rain), Some(sun), None));
        course.release();
        assert_eq!((course.forced, course.chooses_again), (None, true));
    }

    #[test]
    fn a_day_goes_around() {
        let course = Course { began: 23.0, ..Course::default() };
        assert_eq!([23.5, 1.0].map(|hour| course.time(hour)), [0.5, 2.0]);
    }
}
