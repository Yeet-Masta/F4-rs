//! What the wind does with leaves and branches.
//!
//! Shaders move the [`Leaves`], and the node of a tree has how far and how fast. The [`Branches`] of some trees are
//! bones, which turn here. How strong the wind is at a moment is a sum of a few waves.

mod branches;
mod noise;

use std::f32::consts::PI;

use f4_core::settings::settings;

pub use self::{
    branches::{Branch, Branches, Breeze, Flexibility},
    noise::Noise,
};

settings! {
    /// The waves that make up the wind in trees.
    pub struct Waves {
        /// How often the first wave goes up and down, in half turns for each second of a wind with a strength of 1.
        first: f32 = Ini("fFlutterTurbulentC0:Trees", 1.0),
        /// The same for the second wave.
        second: f32 = Ini("fFlutterTurbulentC1:Trees", 3.0),
        /// The same for the third wave.
        third: f32 = Ini("fFlutterTurbulentC2:Trees", 5.0),
        /// The same for the fourth wave.
        fourth: f32 = Ini("fFlutterTurbulentC3:Trees", 7.0),
        /// How often branches tremble beside that.
        trembling: f32 = Ini("fFlutterTurbulentSinC0:Trees", 25.0),
        /// How much they tremble.
        trembling_strength: f32 = Ini("fFlutterTurbulentSinC1:Trees", -0.1),
        /// How much each wave counts for leaves.
        leaf_strength: f32 = Ini("fFlutterTurbulentSinC3:Trees", 0.25),
    }

    /// How leaves move.
    pub struct LeafSettings {
        /// From this distance on, they move less.
        near: f32 = Preferences("fLeafAnimDampenDistStart:Display", 3600.0),
        /// From this distance on, they are still.
        far: f32 = Preferences("fLeafAnimDampenDistEnd:Display", 4600.0),
        /// How far leaves move that no record knows.
        amplitude: f32 = Ini("fDefaultLeafAmplitudeRef:Graphics", 10.0),
        /// How fast they move.
        frequency: f32 = Ini("fDefaultLeafFrequency:Graphics", 4.0),
    }
}

impl Waves {
    /// How strong the wind is for leaves at a time, from -1 to 1. The time runs faster in stronger wind: see
    /// [`strength`].
    pub fn for_leaves(&self, time: f32) -> f32 {
        let [a, b, c, d] = self.angles(time).map(|angle| angle.sin() * self.leaf_strength);
        (d + c) + (b + a)
    }

    /// How strong the wind is for branches at a time.
    pub fn for_branches(&self, time: f32) -> f32 {
        let [a, b, c, d] = self.angles(time).map(f32::cos);
        (time * (self.trembling * PI)).sin() * self.trembling_strength + (d * c) * (b * a)
    }

    fn angles(&self, time: f32) -> [f32; 4] {
        [self.first, self.second, self.third, self.fourth].map(|rate| time * (rate * PI))
    }
}

/// How fast time runs for trees in a wind of this speed. That is 3 if nobody changes it with the console.
pub fn strength(speed: f32) -> f32 {
    const MOST: f32 = 0.1;
    (speed * 0.1 * 0.1).clamp(0.0, MOST)
}

/// How the leaves of something move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaves {
    /// How far.
    pub amplitude: f32,
    /// How fast.
    pub frequency: f32,
}

impl Leaves {
    /// Leaves that no record knows.
    pub fn new(settings: &LeafSettings) -> Self {
        Self { amplitude: settings.amplitude, frequency: settings.frequency }
    }

    /// What the number for the flexibility of a tree's leaves means. 10 is the most that counts.
    pub fn with_flexibility(flexibility: f32) -> Self {
        const FARTHEST: f32 = 10.0;
        const FASTEST: f32 = 5.0;
        let flexibility = flexibility * 0.1;
        Self {
            amplitude: (flexibility * FARTHEST).clamp(0.0, FARTHEST),
            frequency: (flexibility * FASTEST).clamp(0.0, FASTEST),
        }
    }

    /// How far they are moved now. `wind` is that of [`Waves::for_leaves`], and `distance` how far away the camera is.
    ///
    /// Far away, they only stand still while the wind blows forwards. That is so in the original.
    pub fn reach(&self, wind: f32, distance: f32, settings: &LeafSettings) -> f32 {
        let amplitude = wind * self.amplitude;
        let rest = -amplitude * ((distance - settings.near) / (settings.far - settings.near)) + amplitude;
        amplitude.min(rest.max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_are_still_far_away() {
        let settings = LeafSettings::default();
        let leaves = Leaves::new(&settings);
        let reach = |wind, distance| leaves.reach(wind, distance, &settings);
        assert_eq!([0.0, 3600.0, 4100.0, 9000.0].map(|distance| reach(0.5, distance)), [5.0, 5.0, 2.5, 0.0]);
        assert_eq!(reach(-0.5, 9000.0), -5.0);
    }

    #[test]
    fn strong_wind_has_a_limit() {
        assert_eq!([-1.0, 5.0, 100.0].map(strength), [0.0, 0.05, 0.1]);
    }
}
