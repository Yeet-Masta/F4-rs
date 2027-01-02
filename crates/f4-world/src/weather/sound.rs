//! What one hears of the weather, and lightning.

use f4_core::{random::Random, settings::settings};
use f4_forms::{
    Any, Forms, Link,
    sound::Sound,
    weather::{Weather, WeatherSound, WeatherSpell},
};

use super::{
    Course, WetnessSettings,
    downpour::{beginning, ending},
};

settings! {
    /// How lightning looks.
    pub struct LightningSettings {
        /// How many seconds a flash takes.
        duration: f32 = Game("fWeatherFlashDuration", 0.25),
    }
}

/// The number of a [`WeatherSound`] of rain.
const RAIN: u32 = 1;
/// The number of a [`WeatherSound`] of thunder.
const THUNDER: u32 = 3;

/// How loud the sounds of the two weathers are during a change, given when those of the new one begin and those of the
/// old one end.
fn volumes(progress: f32, start: f32, end: f32) -> [f32; 2] {
    [
        if progress >= start { (progress - start) / (1.0 - start) } else { 0.0 },
        if progress < end { 1.0 - progress / end } else { 0.0 },
    ]
}

/// The sounds of a weather that go on all the time, with the numbers of their kinds.
fn lasting(weather: Option<&Weather>, settings: &WetnessSettings) -> impl Iterator<Item = (Link<Sound>, u32)> {
    let is_heard = |kind| kind != THUNDER && (kind != RAIN || settings.has_precipitation);
    let sounds = weather.into_iter().flat_map(|weather| &weather.sounds);
    sounds.filter_map(move |&WeatherSound { sound, kind }| is_heard(kind).then_some((sound?, kind)))
}

/// The sounds that go on all the time, with their volumes. Nothing else of the weather is heard, but for thunder.
pub fn heard(course: &Course, forms: &Forms, settings: &WetnessSettings) -> Vec<(Link<Sound>, f32)> {
    let weathers = course.records(forms);
    let of_rain = {
        let [weather, before] = weathers;
        let start = weather.map_or(0.0, |weather| beginning(weather.numbers.precipitation[0]));
        // Without a weather before, there is no end, and nothing of it is heard.
        let end = before.map_or(0.0, |before| ending(before.numbers.precipitation[1]));
        volumes(course.progress, start, end)
    };
    let mut heard = Vec::new();
    for (place, weather) in weathers.into_iter().enumerate() {
        let other = weathers[1 - place];
        for (sound, kind) in lasting(weather, settings) {
            let volumes = if kind == RAIN { of_rain } else { [course.progress, 1.0 - course.progress] };
            let volume = volumes[place];
            // If both weathers have a sound, only the louder one is heard.
            let is_louder = volume > volumes[1 - place] || volume == volumes[1 - place] && place == 0;
            if is_louder || !lasting(other, settings).any(|(theirs, _)| theirs == sound) {
                heard.push((sound, volume));
            }
        }
    }
    heard
}

/// A lightning with its thunder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    /// The thunder.
    pub sound: Link<Sound>,
    /// How loud it is.
    pub volume: f32,
    /// What it does to the player, if it is strong enough.
    pub spell: Option<Link<Any>>,
}

/// When it thunders.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lightning {
    thunders: Vec<Thunder>,
    /// When there was a lightning.
    last: Option<u64>,
}

/// A sound of thunder that a weather has. Two weathers can have the same one.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Thunder {
    weather: Link<Weather>,
    sound: Link<Sound>,
    /// From when on it can begin again, in milliseconds.
    next: u64,
}

impl Lightning {
    /// Looks whether it thunders now. `now` is in milliseconds since any moment. A thunder that `is_playing` ends
    /// first.
    pub fn go_on(
        &mut self,
        now: u64,
        course: &Course,
        forms: &Forms,
        is_playing: impl Fn(Link<Sound>) -> bool,
        dice: &mut Random,
    ) -> Vec<Strike> {
        /// How many milliseconds are between two tries.
        const PAUSE: u64 = 30;
        self.follow(course, forms);
        let count = self.thunders.len() as u32;
        let [weather, before] = course.records(forms);
        let start = weather.map_or(0.0, |weather| beginning(weather.numbers.thunder[0]));
        let end = before.map_or(0.0, |before| ending(before.numbers.thunder[1]));
        let volumes = volumes(course.progress, start, end);
        let mut strikes = Vec::new();
        for Thunder { weather: of, sound, next } in &mut self.thunders {
            let is_new = Some(*of) == course.weather;
            let (Some(own), volume) = (if is_new { (weather, volumes[0]) } else { (before, volumes[1]) }) else {
                continue;
            };
            // The original divides by 0 if there is no number. Then it never thunders here.
            let odds = count * u32::from(own.numbers.thunder_frequency);
            if odds == 0 || is_playing(*sound) || now <= *next {
                continue;
            }
            *next = now + PAUSE;
            if dice.below(u32::MAX).is_multiple_of(odds) && volume != 0.0 {
                strikes.push(Strike { sound: *sound, volume, spell: weather.and_then(|weather| hit(weather, volume)) });
                self.last = Some(now);
            }
        }
        strikes
    }

    /// Has the thunders of the weathers that there are now, those of the new one first.
    fn follow(&mut self, course: &Course, forms: &Forms) {
        let old = std::mem::take(&mut self.thunders);
        for weather in [course.weather, course.before].into_iter().flatten() {
            let sounds = forms.get(weather).map_or(&[][..], |form| &form.data.sounds);
            for sound in sounds.iter().filter(|sound| sound.kind == THUNDER).filter_map(|sound| sound.sound) {
                let known = old.iter().find(|thunder| (thunder.weather, thunder.sound) == (weather, sound));
                self.thunders.push(known.copied().unwrap_or(Thunder { weather, sound, next: 0 }));
            }
        }
    }

    /// How bright the flash of the last lightning still is, from 0 to 1.
    pub fn flash(&self, now: u64, settings: &LightningSettings) -> f32 {
        const MILLISECONDS: f32 = 1000.0;
        let since = self.last.map(|last| now.saturating_sub(last) as f32);
        since.map_or(0.0, |since| (1.0 - since / (settings.duration * MILLISECONDS)).clamp(0.0, 1.0))
    }
}

/// The spell of a lightning that is strong enough for it.
fn hit(weather: &Weather, strength: f32) -> Option<Link<Any>> {
    let [WeatherSpell { spell, threshold }, _] = weather.spells;
    spell.filter(|_| strength >= threshold)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_come_and_go() {
        // The new one begins after a fifth, and the old one ends after a half.
        for (progress, expected) in [(0.0, [0.0, 1.0]), (0.25, [0.0625, 0.5]), (0.6, [0.5, 0.0]), (1.0, [1.0, 0.0])] {
            let volumes = volumes(progress, 0.2, 0.5);
            assert!(
                volumes.iter().zip(expected).all(|(volume, expected)| (volume - expected).abs() < 1e-6),
                "{volumes:?}"
            );
        }
    }

    #[test]
    fn flashes_are_short() {
        let lightning = Lightning { last: Some(1000), ..Lightning::default() };
        let settings = LightningSettings::default();
        assert_eq!([1000, 1125, 1250, 9000].map(|now| lightning.flash(now, &settings)), [1.0, 0.5, 0.0, 0.0]);
        assert_eq!(Lightning::default().flash(0, &settings), 0.0);
    }
}
