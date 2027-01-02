//! The light in front of which the model of a loading screen stands.

use f4_core::settings::settings;

settings! {
    /// The three lights.
    pub struct Lights {
        /// Where the first one is.
        x: f32 = Ini("fLoadingMenuSceneLightX:Interface", -1800.0),
        /// Where the first one is.
        y: f32 = Ini("fLoadingMenuSceneLightY:Interface", 1000.0),
        /// Where the first one is.
        z: f32 = Ini("fLoadingMenuSceneLightZ:Interface", 1500.0),
        /// How red it is.
        red: f32 = Ini("fLoadingMenuSceneLightDiffuseColorR:Interface", 1.0),
        /// How green it is.
        green: f32 = Ini("fLoadingMenuSceneLightDiffuseColorG:Interface", 1.0),
        /// How blue it is.
        blue: f32 = Ini("fLoadingMenuSceneLightDiffuseColorB:Interface", 0.9),
        /// How far all three reach. The original has such settings for the other two as well, and does not use them.
        radius: f32 = Ini("fLoadingMenuSceneLightRadius:Interface", 5000.0),
        /// How strong the first one is.
        strength: f32 = Ini("fLoadingMenuSceneLightDimmerValue:Interface", 8.5),
        /// How wide its cone is, in degrees.
        angle: f32 = Ini("fLoadingMenuSceneLightSpotFOV:Interface", 10.0),
        /// Where the second one is.
        x2: f32 = Ini("fLoadingMenuSceneLight2X:Interface", 1450.0),
        /// Where the second one is.
        y2: f32 = Ini("fLoadingMenuSceneLight2Y:Interface", 2400.0),
        /// Where the second one is.
        z2: f32 = Ini("fLoadingMenuSceneLight2Z:Interface", 1700.0),
        /// How red it is.
        red2: f32 = Ini("fLoadingMenuSceneLight2DiffuseColorR:Interface", 0.64),
        /// How green it is.
        green2: f32 = Ini("fLoadingMenuSceneLight2DiffuseColorG:Interface", 0.78),
        /// How blue it is.
        blue2: f32 = Ini("fLoadingMenuSceneLight2DiffuseColorB:Interface", 0.74),
        /// How strong it is.
        strength2: f32 = Ini("fLoadingMenuSceneLight2DimmerValue:Interface", 12.0),
        /// How wide its cone is, in degrees.
        angle2: f32 = Ini("fLoadingMenuSceneLight2SpotFOV:Interface", 10.0),
        /// Where the third one is.
        x3: f32 = Ini("fLoadingMenuSceneLight3X:Interface", 400.0),
        /// Where the third one is.
        y3: f32 = Ini("fLoadingMenuSceneLight3Y:Interface", -800.0),
        /// Where the third one is.
        z3: f32 = Ini("fLoadingMenuSceneLight3Z:Interface", 220.0),
        /// How red it is.
        red3: f32 = Ini("fLoadingMenuSceneLight3DiffuseColorR:Interface", 0.8),
        /// How green it is.
        green3: f32 = Ini("fLoadingMenuSceneLight3DiffuseColorG:Interface", 0.82),
        /// How blue it is.
        blue3: f32 = Ini("fLoadingMenuSceneLight3DiffuseColorB:Interface", 0.74),
        /// How strong it is.
        strength3: f32 = Ini("fLoadingMenuSceneLight3DimmerValue:Interface", 1.2),
        /// How wide its cone is, in degrees.
        angle3: f32 = Ini("fLoadingMenuSceneLight3SpotFOV:Interface", 10.0),
    }
}

/// A light that shines from a point to the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Where it is.
    pub place: [f32; 3],
    /// Red, green and blue.
    pub color: [f32; 3],
    /// How strong it is.
    pub strength: f32,
    /// How wide its cone is, in degrees.
    pub angle: f32,
    /// How far it reaches.
    pub radius: f32,
}

impl Lights {
    /// All three.
    pub fn all(&self) -> [Light; 3] {
        let radius = self.radius;
        [
            Light {
                place: [self.x, self.y, self.z],
                color: [self.red, self.green, self.blue],
                strength: self.strength,
                angle: self.angle,
                radius,
            },
            Light {
                place: [self.x2, self.y2, self.z2],
                color: [self.red2, self.green2, self.blue2],
                strength: self.strength2,
                angle: self.angle2,
                radius,
            },
            Light {
                place: [self.x3, self.y3, self.z3],
                color: [self.red3, self.green3, self.blue3],
                strength: self.strength3,
                angle: self.angle3,
                radius,
            },
        ]
    }
}
