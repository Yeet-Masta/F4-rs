//! Objects in the sky that come and go with the weather.

use f4_core::settings::settings;
use f4_forms::{Link, furnishing::Static, weather::Weather};

use super::Sky;

settings! {
    /// From where on one sees objects in the sky.
    pub struct ObjectSettings {
        /// Closer than this, they begin to vanish.
        fade_start: f32 = Ini("fSkyStaticFadeStart:Weather", 20000.0),
        /// In this distance they have vanished.
        fade_length: f32 = Ini("fSkyStaticFadeLength:Weather", 1000.0),
    }

    /// At which hours one sees lights in the sky at night.
    pub struct AuroraSettings {
        /// When they begin to appear.
        appears: f32 = Game("fAuroraFadeInStart", 19.5),
        /// When they are there.
        is_there: f32 = Game("fAutoraFadeIn", 20.0),
        /// When they begin to vanish.
        vanishes: f32 = Game("fAuroraFadeOutStart", 5.0),
        /// When they are gone.
        is_gone: f32 = Game("fAutoraFadeOut", 5.5),
    }
}

/// Lights in the sky at night.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aurora<'a> {
    /// The path of their model.
    pub model: &'a str,
    /// How much of them there is, from 0 to 1.
    pub alpha: f32,
}

impl<'a> Sky<'a> {
    /// How much one sees of an object in the sky, from 0 to 1, at this distance on the map.
    pub fn object_alpha(&self, object: Link<Static>, distance: f32, settings: &ObjectSettings) -> f32 {
        let has = |weather: &Weather| weather.sky_objects.contains(&Some(object));
        let alpha: f32 = self.weathers().filter(|(weather, _)| has(weather)).map(|(_, part)| part).sum();
        let &ObjectSettings { fade_start, fade_length } = settings;
        if distance < fade_start {
            alpha * ((distance - (fade_start - fade_length)).max(0.0) / fade_length)
        } else {
            alpha
        }
    }

    /// The lights in the sky, if the weather has any. Of two different ones, only that of the new weather is there.
    pub fn aurora(&self, settings: &AuroraSettings) -> Option<Aurora<'a>> {
        let model = |weather: &'a Weather| weather.aurora.path.as_deref().filter(|path| !path.is_empty());
        let (new, old) = (model(self.weather), self.change.and_then(|change| model(change.from)));
        let progress = self.change.map_or(1.0, |change| change.progress);
        let (model, part) = match (new, old) {
            (Some(new), old) if old == Some(new) => (new, 1.0),
            (Some(new), _) => (new, progress),
            (None, Some(old)) => (old, 1.0 - progress),
            (None, None) => return None,
        };
        let alpha = self.visible_aurora(settings) * part;
        (alpha > 0.0).then_some(Aurora { model, alpha })
    }

    fn visible_aurora(&self, settings: &AuroraSettings) -> f32 {
        /// The flag of a weather that always has them.
        const ALWAYS: u8 = 1 << 4;
        let &AuroraSettings { appears, is_there, vanishes, is_gone } = settings;
        let hour = self.hour;
        if self.weather.numbers.flags & ALWAYS != 0 || hour > is_there || hour < vanishes {
            1.0
        } else if hour < appears && hour > is_gone {
            0.0
        } else if hour > appears && hour < is_there {
            ((hour - appears) / (is_there - appears)).clamp(0.0, 1.0)
        } else {
            ((hour - is_gone) / (vanishes - is_gone)).clamp(0.0, 1.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{form::FormId, sky::Climate};

    use super::*;
    use crate::sky::Change;

    #[test]
    fn objects_come_with_the_weather() {
        let object = Link::new(FormId(0x800));
        let (climate, mut weather, from) = (Climate::default(), Weather::default(), Weather::default());
        weather.sky_objects = vec![Some(object)];
        let sky = Sky { change: Some(Change { from: &from, progress: 0.5 }), ..Sky::new(&weather, &climate, 0.0) };
        let alphas =
            [30_000.0, 19_500.0, 100.0].map(|distance| sky.object_alpha(object, distance, &Default::default()));
        assert_eq!(alphas, [0.5, 0.25, 0.0]);
    }

    #[test]
    fn lights_are_there_at_night() {
        let (climate, mut weather) = (Climate::default(), Weather::default());
        let settings = AuroraSettings::default();
        assert_eq!(Sky::new(&weather, &climate, 0.0).aurora(&settings), None);
        weather.aurora.path = Some("lights.nif".to_owned());
        let alpha = |hour| Sky::new(&weather, &climate, hour).aurora(&settings).map_or(0.0, |aurora| aurora.alpha);
        assert_eq!([0.0, 5.25, 12.0, 19.75, 21.0].map(alpha), [1.0, 0.5, 0.0, 0.5, 1.0]);
    }
}
