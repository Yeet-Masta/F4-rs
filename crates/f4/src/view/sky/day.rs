//! The time and the weather while one looks at a place.

use std::collections::BTreeSet;

use anyhow::{Context, Result};
use f4_core::random::Random;
use f4_forms::{
    Forms, Link,
    cell::Cell,
    form::FormId,
    region::{Region, RegionEntryKind},
    sky::Climate,
    weather::Weather,
};
use f4_scene::sky::{Change, Drift, Exposure, Flash, FlashSettings, Moon, MoonSettings, Sky};
use f4_world::{
    calendar::Calendar,
    weather::{Course, Downpour, Lightning, LightningSettings, Pace, Surroundings, WetnessSettings, Wind},
};
use glam::{Vec3, Vec3Swizzles};

/// How time and weather go on.
pub struct Day<'a> {
    forms: &'a Forms,
    exposure: Exposure,
    calendar: Calendar,
    course: Course,
    wind: Wind,
    downpour: Downpour,
    lightning: Lightning,
    drift: Drift,
    dice: Random,
    settings: DaySettings,
    /// How long it has gone on, in seconds outside of the game.
    seconds: f32,
}

/// Everything that plugins can change about it.
#[derive(Default)]
struct DaySettings {
    pace: Pace,
    wetness: WetnessSettings,
    lightning: LightningSettings,
    flash: FlashSettings,
    moons: MoonSettings,
}

impl<'a> Day<'a> {
    /// A day in a cell that begins at an hour, in the likeliest weather of its climate.
    pub fn new(
        forms: &'a Forms,
        cell: &Cell,
        (climate, exposure): (Option<Link<Climate>>, Exposure),
        hour: f32,
        dice: Random,
    ) -> Result<Self> {
        let settings = DaySettings {
            pace: forms.settings.group(),
            lightning: forms.settings.group(),
            flash: forms.settings.group(),
            moons: forms.settings.group(),
            ..DaySettings::default()
        };
        let mut course = Course::default();
        course.set_climate(climate, forms);
        if exposure != Exposure::Hidden {
            let climate = course.climate.and_then(|climate| forms.get(climate)).context("there is no climate")?;
            let weather = climate.data.weathers.first().context("this climate has no weather")?;
            course.set(weather.weather, false, hour);
        }
        let mut calendar = Calendar::new(forms);
        calendar.hour = hour;
        let mut day = Self {
            forms,
            exposure,
            calendar,
            course,
            wind: Wind::default(),
            downpour: Downpour::default(),
            lightning: Lightning::default(),
            drift: Drift::default(),
            dice,
            settings,
            seconds: 0.0,
        };
        day.enter(cell, Vec3::ZERO);
        day.wind.go_on(&Course { is_new: true, ..day.course }, forms, &mut day.dice);
        Ok(day)
    }

    /// Gets into another cell, at a place.
    pub fn enter(&mut self, cell: &Cell, place: Vec3) {
        self.course.enter(cell, place.xy(), self.forms);
    }

    /// Goes on for so many seconds, with days that are so many times shorter than usual.
    pub fn go_on(&mut self, passed: f32, faster: f32) {
        const MILLISECONDS: f32 = 1000.0;
        /// Nothing plays thunder here. That is about how long one is.
        const THUNDER: f32 = 5.0;
        self.seconds += passed;
        self.calendar.go_on(passed * faster);
        if self.exposure == Exposure::Hidden {
            return;
        }
        let forms = self.forms;
        let around = Surroundings {
            forms,
            value: &|global| Some(forms.get(global)?.data.value),
            hour: self.calendar.hour,
            is_outside: self.exposure == Exposure::Open,
            pace: &self.settings.pace,
        };
        self.course.go_on(&around, &mut self.dice);
        if self.exposure == Exposure::Open {
            self.wind.go_on(&self.course, forms, &mut self.dice);
        }
        let is_hidden = self.exposure != Exposure::Open;
        self.downpour.go_on(passed, &self.course, is_hidden, forms, &self.settings.wetness);
        let now = (self.seconds * MILLISECONDS) as u64;
        let long_ago = LightningSettings { duration: THUNDER };
        let thunders = self.lightning.flash(now, &long_ago) > 0.0;
        self.lightning.go_on(now, &self.course, forms, |_| thunders, &mut self.dice);
        if let Some(sky) = self.sky() {
            self.drift.go_on(&sky, passed);
        }
    }

    /// All weathers that there can be in the climate and in these regions.
    pub fn weathers(&self, regions: impl Iterator<Item = Link<Region>>) -> Vec<&'a Weather> {
        let forms = self.forms;
        let of_climate = self.course.climate.and_then(|climate| forms.get(climate));
        let entries = regions.filter_map(|region| forms.get(region)).flat_map(|region| &region.data.entries);
        let of_regions = entries.filter_map(|entry| match &entry.kind {
            RegionEntryKind::Weather(weathers) => Some(weathers),
            _ => None,
        });
        let all = of_climate.map(|climate| &climate.data.weathers).into_iter().chain(of_regions).flatten();
        let all: BTreeSet<_> = all.map(|entry| entry.weather.id).collect();
        all.into_iter().filter_map(|id| forms.weathers.get(id)).map(|form| &form.data).collect()
    }

    /// The sky now, if one sees any.
    pub fn sky(&self) -> Option<Sky<'a>> {
        let weather = |link: Link<Weather>| self.forms.get(link).map(|form| &form.data);
        if self.exposure == Exposure::Hidden {
            return None;
        }
        let change = self.course.before.and_then(weather);
        Some(Sky {
            weather: weather(self.course.weather?)?,
            change: change.map(|from| Change { from, progress: self.course.progress }),
            climate: &self.forms.get(self.course.climate?)?.data,
            hour: self.calendar.hour,
            flash: self.flash(),
            exposure: self.exposure,
        })
    }

    fn flash(&self) -> Flash {
        const MILLISECONDS: f32 = 1000.0;
        let now = (self.seconds * MILLISECONDS) as u64;
        self.settings.flash.flash(self.lightning.flash(now, &self.settings.lightning))
    }

    /// How far the wind blows in a second, and where to.
    pub fn wind(&self) -> Vec3 {
        const FASTEST: f32 = 100.0;
        (self.wind.direction() * self.wind.speed * FASTEST).extend(0.0)
    }

    /// How wet everything is, and how strong the rain is.
    pub fn downpour(&self) -> Downpour {
        self.downpour
    }

    /// How far clouds have moved.
    pub fn drift(&self) -> Drift {
        self.drift
    }

    /// The moons that one sees in the sky.
    pub fn moons(&self, sky: &Sky<'_>) -> Vec<Moon> {
        sky.moons(self.days_passed(), &self.settings.moons)
    }

    /// How many whole days are over.
    pub fn days_passed(&self) -> u32 {
        self.calendar.whole_days_passed()
    }

    /// How long it has gone on, in seconds outside of the game.
    pub fn seconds(&self) -> f32 {
        self.seconds
    }

    /// The hour, and the name of the weather.
    pub fn describe(&self) -> String {
        let name = |link: Option<Link<Weather>>| -> String {
            let form = link.and_then(|link| self.forms.get(link));
            form.map_or_else(
                || "no weather".to_owned(),
                |form| form.name.map_or_else(|| id_as_text(form.id), |name| name.to_string()),
            )
        };
        format!("{:.1} hours, {}", self.calendar.hour, name(self.course.weather))
    }
}

fn id_as_text(FormId(id): FormId) -> String {
    format!("{id:08X}")
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    #[test]
    fn wind_blows_as_far_as_it_is_fast() {
        let forms = Forms::default();
        let mut day = Day::new(&forms, &Cell::default(), (None, Exposure::Hidden), 12.0, Random::new(1)).unwrap();
        assert_eq!(day.wind(), Vec3::ZERO);
        // A third of a turn, from east over north.
        (day.wind.speed, day.wind.angle) = (0.2, TAU / 3.0);
        let expected = Vec3::new(-0.5, 0.75_f32.sqrt(), 0.0) * 20.0;
        assert!(day.wind().abs_diff_eq(expected, 1e-3), "{}", day.wind());
    }

    #[test]
    fn rooms_without_a_sky_only_have_the_time() {
        let forms = Forms::default();
        let place = (None, Exposure::Hidden);
        let mut day = Day::new(&forms, &Cell::default(), place, 23.5, Random::new(1)).unwrap();
        // An hour of the game is 3 minutes.
        day.go_on(180.0, 1.0);
        assert!((day.calendar.hour - 0.5).abs() < 1e-4, "{}", day.describe());
        day.go_on(1.8, 100.0);
        assert!((day.calendar.hour - 1.5).abs() < 1e-4, "{}", day.describe());
        // What moves is not in a hurry.
        assert_eq!(day.seconds(), 181.8);
        assert!(day.sky().is_none());
    }
}
