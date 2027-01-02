//! Rain and snow, and how wet they make the world.

use f4_core::settings::settings;
use f4_forms::{Forms, Link, effect::Precipitation};

use super::{Course, part};

settings! {
    /// How fast the world gets wet and dry.
    pub struct WetnessSettings {
        /// Whether things get wet at all.
        is_on: bool = Preferences("bEnableWetnessMaterials:Display", true),
        /// Whether it ever rains or snows.
        has_precipitation: bool = Ini("bPrecipitation:Weather", true),
        /// How much wetter all gets in a second of rain.
        wetting: f32 = Ini("fWetSpeed:LightingShader", 0.03),
        /// How much drier all gets in a second without rain.
        drying: f32 = Ini("fDrySpeed:LightingShader", 0.02),
    }
}

/// How much it rains, and what that does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Downpour {
    /// How wet things are, from 0 to 1.
    pub wetness: f32,
    /// How strong the rain is, from 0 to 1. Snow does not count.
    pub rain: f32,
    /// How strong the rings are that drops make on water, if there are any.
    pub ripples: Option<f32>,
}

/// Rain or snow that falls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Falling {
    /// What falls.
    pub precipitation: Link<Precipitation>,
    /// How much of it: how many layers of drops or flakes there are.
    pub density: f32,
}

/// Just below 1, so that the beginning of a change is never at its end.
const NEARLY_ALL: f32 = 0.999;
/// So that the end of a change is never at its beginning.
const A_BIT: f32 = 0.001;

/// From which part of a change on something of the new weather is there.
pub(super) fn beginning(number: u8) -> f32 {
    part(number) * NEARLY_ALL
}

/// Until which part of a change something of the old weather is there.
pub(super) fn ending(number: u8) -> f32 {
    part(number) * NEARLY_ALL + A_BIT
}

/// Rain and snow of the two weathers during a change.
struct Fall {
    /// Of the weather that begins, and of the one that ends.
    kinds: [Option<(Link<Precipitation>, f32)>; 2],
    /// Whether these are rain.
    is_rain: [bool; 2],
    start: f32,
    end: f32,
}

impl Fall {
    fn new(course: &Course, forms: &Forms) -> Self {
        let [weather, before] = course.records(forms);
        let found = [weather, before].map(|weather| {
            let link = weather?.precipitation?;
            Some((link, &forms.get(link)?.data))
        });
        Self {
            kinds: found.map(|found| found.map(|(link, data)| (link, data.density))),
            is_rain: found.map(|found| found.is_some_and(|(_, data)| !data.is_snow)),
            start: weather.map_or(0.0, |weather| beginning(weather.numbers.precipitation[0])),
            end: before.map_or(A_BIT, |before| ending(before.numbers.precipitation[1])),
        }
    }
}

impl Downpour {
    /// Goes on by so many seconds outside of the game. `is_hidden` is where the sky does not reach: nothing is wet
    /// there.
    pub fn go_on(&mut self, seconds: f32, course: &Course, is_hidden: bool, forms: &Forms, settings: &WetnessSettings) {
        /// Rings on water come later than the rain.
        const RIPPLES_LATER: f32 = 0.2;
        if !settings.has_precipitation {
            return;
        }
        let fall = Fall::new(course, forms);
        let [rains, rained] = fall.is_rain;
        if rains != rained && (course.progress < 1.0 || self.ripples.is_none()) {
            let (start, progress) =
                if rains { (fall.start, course.progress) } else { (1.0 - fall.end, 1.0 - course.progress) };
            let since = |start: f32| (progress - start) / (1.0 - start);
            self.ripples = Some(since(start + RIPPLES_LATER).min(1.0)).filter(|&part| part > 0.0).or(self.ripples);
            self.rain = since(start).clamp(0.0, 1.0);
        } else if !rains && !rained && self.ripples.is_some() {
            (self.ripples, self.rain) = (None, 0.0);
        } else if rains && self.rain == 0.0 {
            (self.ripples, self.rain) = (Some(1.0), 1.0);
        }
        self.wetness = if rains && self.ripples.is_some() {
            (seconds * settings.wetting + self.wetness).min(1.0)
        } else {
            (self.wetness - settings.drying * seconds).max(0.0)
        };
        if is_hidden || !(rains || rained) || !settings.is_on {
            self.wetness = 0.0;
        }
        if is_hidden {
            self.rain = 0.0;
        }
    }
}

/// What falls during a change: that of the weather that begins, and of the one that ends.
pub fn falling(course: &Course, forms: &Forms, settings: &WetnessSettings) -> [Option<Falling>; 2] {
    const DENSEST: f32 = 40.0;
    let Fall { kinds, start, end, .. } = Fall::new(course, forms);
    let progress = course.progress;
    let parts = [
        if progress > start { (progress - start) / (1.0 - start) } else { 0.0 },
        if progress < end { 1.0 - progress / end } else { 0.0 },
    ];
    let [new, old] = [(kinds[0], parts[0]), (kinds[1], parts[1])].map(|(kind, part)| {
        let (precipitation, density) = kind?;
        // A record without a density has the usual one.
        let density = if density == 0.0 { 1.0 } else { density };
        Some(Falling { precipitation, density: (density * part).min(DENSEST) }).filter(|falling| falling.density > 0.0)
    });
    if settings.has_precipitation { [new, old] } else { [None; 2] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_rain_nothing_is_wet() {
        let (course, forms) = (Course { progress: 1.0, ..Course::default() }, Forms::default());
        let mut downpour = Downpour { wetness: 1.0, rain: 1.0, ripples: Some(1.0) };
        downpour.go_on(1.0, &course, false, &forms, &WetnessSettings::default());
        // Things only dry slowly while it still rains a bit.
        assert_eq!(downpour, Downpour::default());
    }

    #[test]
    fn a_change_has_a_beginning_and_an_end() {
        assert_eq!([beginning(0), ending(0)], [0.0, A_BIT]);
        assert!(beginning(255) < 1.0 && (ending(255) - 1.0).abs() < 1e-6);
    }
}
