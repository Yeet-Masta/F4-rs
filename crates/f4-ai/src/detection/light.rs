//! How much light is on somebody, as far as others see them by it.

use f4_core::settings;
use f4_world::time::{Clock, TimeStamp};

use super::ramp;

settings! {
    /// How the light on somebody is worked out.
    pub struct Lighting {
        /// Seconds after which the light on the player is worked out again.
        player_interval: f32 = Game("fLightRecalcTimerPlayer", 0.5),
        /// Seconds after which the light on others is.
        interval: f32 = Game("fLightRecalcTimer", 2.0),
        /// What outdoors does not count of it.
        exterior_offset: i32 = Game("iLightLevelExteriorMod", 0),
        /// The most of the ambient light that does not count indoors.
        interior_offset: i32 = Game("iLightLevelInteriorMod", 50),
        /// Light from which on more does not matter.
        full: i32 = Game("iLightLevelMax", 300),
        /// Factor outdoors for the light that conditions and scripts ask for.
        exterior_factor: f32 = Game("fSneakLightExteriorMult", 0.5),
        /// The same indoors.
        interior_factor: f32 = Game("fSneakLightMult", 0.33),
    }
}

settings! {
    /// How the flash of a shot lights whoever fired it.
    pub struct Flashes {
        /// Seconds for which the flash still counts when it is over.
        afterglow: f32 = Game("fLightLevelMuzzleFlashTimeThreshold", 1.5),
        /// The radius of flashes that count least.
        small: f32 = Game("fLightLevelMuzzleFlashRadiusMin", 0.0),
        /// The radius of flashes that count most.
        large: f32 = Game("fLightLevelMuzzleFlashRadiusMax", 512.0),
        /// Factor for small ones.
        small_factor: f32 = Game("fLightLevelMuzzleFlashRadiusMultMin", 0.0),
        /// Factor for large ones.
        large_factor: f32 = Game("fLightLevelMuzzleFlashRadiusMultMax", 1.0),
    }
}

settings! {
    /// When it is so dark that people take out a torch.
    pub struct Torches {
        /// The color of the sky, with its three parts added, below which it is dark from 6 to 20 o'clock.
        day: f32 = Game("fTorchLightLevelMorning", 0.6),
        /// The same for the night.
        night: f32 = Game("fTorchLightLevelNight", 1.2),
        /// The light below which it is dark indoors.
        interior: f32 = Game("fTorchLightLevelInterior", 40.0),
        /// Seconds until they look again.
        interval: f32 = Game("fTorchEvaluationTimer", 5.0),
        /// What those who see in the dark take off the light.
        night_eyes: f32 = Game("fDetectionNightEyeBonus", 3.0),
    }
}

/// The light on somebody, as it was last worked out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Exposure {
    /// How much it is. 100 is as bright as white.
    pub level: f32,
    /// When it was worked out.
    pub known_at: TimeStamp,
    /// Whether somebody asked for a look at them since then. See
    /// [`Detection::take_unlit`](super::Detection::take_unlit).
    pub is_wanted: bool,
}

/// The light at one place, in the units of the renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// What comes from everywhere.
    pub ambient: f32,
    /// What comes from the sun, or the light that stands for it indoors.
    pub directional: f32,
    /// What lamps and fires give, only those that [reach](super::sight::Light::reaches) the player if it is about them.
    pub points: f32,
    /// What the flashes of their own weapons give. See [`Flashes::light`].
    pub flashes: f32,
    /// How bright the image space makes directional light.
    pub directional_scale: f32,
}

/// What kind of place somebody is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surrounding {
    /// Whether the cell is an interior.
    pub is_interior: bool,
    /// Whether others notice somebody there as outdoors. Walled cities, which have a world of their own, count neither
    /// as this nor as an interior.
    pub is_exterior: bool,
    /// Whether the sun shines on them.
    pub is_in_sun: bool,
}

impl Lighting {
    /// Works the light on somebody out again if it is time for that. `level` does it, mostly by [`level`](Self::level).
    /// It gives 0 for somebody who is not drawn.
    ///
    /// Outdoors this happens only if somebody [wants](Exposure::is_wanted) it.
    pub fn update(
        &self,
        exposure: &mut Exposure,
        is_player: bool,
        is_interior: bool,
        clock: Clock,
        level: impl FnOnce() -> f32,
    ) {
        let interval = if is_player { self.player_interval } else { self.interval };
        if (exposure.is_wanted || is_interior) && exposure.known_at.elapsed(clock) > interval {
            *exposure = Exposure { level: level(), known_at: TimeStamp::now(clock), is_wanted: false };
        }
    }

    /// The light on somebody. 100 is as bright as white.
    pub fn level(&self, sample: Sample, place: Surrounding) -> f32 {
        const WHITE: f32 = 100.0;

        let everywhere = if place.is_interior || place.is_in_sun {
            sample.directional * sample.directional_scale + sample.ambient
        } else {
            sample.ambient
        };
        let light = (everywhere + (sample.points + sample.flashes)) * WHITE;
        let offset = if place.is_exterior {
            self.exterior_offset as f32
        } else {
            let most = self.interior_offset as f32;
            let ambient = sample.ambient * WHITE;
            if ambient < most { ambient } else { most }
        };
        let level = light - offset;
        if level > 0.0 { level } else { 0.0 }
    }

    /// The light on somebody as conditions and scripts get it.
    pub fn for_scripts(&self, level: f32, is_exterior: bool) -> f32 {
        let full = self.full as f32;
        let level = if level >= full { full } else { level };
        level * if is_exterior { self.exterior_factor } else { self.interior_factor }
    }
}

/// The flash of a weapon that somebody holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flash {
    /// Whether it shines now.
    pub is_on: bool,
    /// Seconds until it ends. Negative if it has ended.
    pub seconds_left: f32,
    /// Its color.
    pub color: [f32; 3],
    /// How far it shines.
    pub radius: f32,
}

impl Flashes {
    /// What the flashes of all weapons that somebody holds add to the light on them.
    pub fn light(&self, flashes: impl IntoIterator<Item = Flash>) -> f32 {
        const AVERAGE: f32 = 0.33;

        flashes
            .into_iter()
            .filter(|flash| flash.is_on || flash.seconds_left > -self.afterglow)
            .map(|Flash { color: [red, green, blue], radius, .. }| {
                let size = ramp(radius, [self.small, self.large], [self.small_factor, self.large_factor]);
                size * ((green + red + blue) * AVERAGE)
            })
            .fold(0.0, |sum, light| sum + light)
    }
}

/// Where somebody may want a torch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TorchPlace {
    /// Inside, where people who live or work there have light enough.
    Inhabited,
    /// Inside, in a cell that is not public and belongs to nobody.
    Abandoned {
        /// The light on them.
        light: f32,
        /// Whether they hold a torch now.
        has_torch: bool,
    },
    /// Outside.
    Outside {
        /// The hour of the day.
        hour: f32,
        /// The ambient color of the sky.
        sky: [f32; 3],
    },
}

/// Whether somebody wants a torch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TorchWish {
    /// Whether it is dark.
    pub is_dark: bool,
    /// Seconds until they look again.
    pub seconds: f32,
}

impl Torches {
    /// Whether somebody wants a torch.
    ///
    /// Who has one indoors keeps it until it is three times as bright, and longer until they look again: otherwise its
    /// own light would be a reason to put it away.
    pub fn wish(&self, place: TorchPlace, has_night_eyes: bool) -> TorchWish {
        const BRIGHTEST: f32 = 100.0;
        const DAY: std::ops::RangeInclusive<f32> = 6.0..=20.0;
        const KEEP: f32 = 5.0;

        let bonus = if has_night_eyes { self.night_eyes } else { 0.0 };
        let wish = |is_dark| TorchWish { is_dark, seconds: self.interval };
        match place {
            TorchPlace::Inhabited => wish(false),
            TorchPlace::Abandoned { light, has_torch } => {
                let light = if light > BRIGHTEST { BRIGHTEST } else { light } - bonus;
                if light < self.interior {
                    wish(true)
                } else if has_torch && f64::from(light) < f64::from(self.interior) * 3.0 {
                    TorchWish { is_dark: true, seconds: self.interval * KEEP }
                } else {
                    wish(false)
                }
            }
            TorchPlace::Outside { hour, sky: [red, green, blue] } => {
                let least = if DAY.contains(&hour) { self.day } else { self.night };
                wish(green + red + blue - bonus < least)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Flash, Flashes, Lighting, Sample, Surrounding, TorchPlace, Torches};

    const SAMPLE: Sample =
        Sample { ambient: 0.2, directional: 0.5, points: 0.25, flashes: 0.0, directional_scale: 2.0 };

    #[test]
    fn ambient_light_hides_nobody_indoors() {
        let lighting = Lighting::default();
        let inside = Surrounding { is_interior: true, is_exterior: false, is_in_sun: false };
        // 20 + 100 + 25, without the 20.
        assert!((lighting.level(SAMPLE, inside) - 125.0).abs() < 1e-3);
        let shade = Surrounding { is_interior: false, is_exterior: true, is_in_sun: false };
        assert!((lighting.level(SAMPLE, shade) - 45.0).abs() < 1e-3);
        assert_eq!(lighting.for_scripts(1000.0, true), 150.0);
    }

    #[test]
    fn flashes_glow_for_a_while() {
        let flash = Flash { is_on: false, seconds_left: -1.0, color: [1.0, 1.0, 1.0], radius: 256.0 };
        let flashes = Flashes::default();
        assert!((flashes.light([flash, flash]) - 0.99).abs() < 1e-6);
        assert_eq!(flashes.light([Flash { seconds_left: -2.0, ..flash }]), 0.0);
    }

    #[test]
    fn a_torch_is_kept_in_its_own_light() {
        let torches = Torches::default();
        let wish = |light, has_torch| {
            let wish = torches.wish(TorchPlace::Abandoned { light, has_torch }, false);
            (wish.is_dark, wish.seconds)
        };
        assert_eq!([wish(30.0, false), wish(60.0, false), wish(60.0, true)], [(true, 5.0), (false, 5.0), (true, 25.0)]);
        let at = |hour| torches.wish(TorchPlace::Outside { hour, sky: [0.3; 3] }, false).is_dark;
        assert_eq!([5.9, 6.0, 20.0, 20.1].map(at), [true, false, false, true]);
    }
}
