//! What the camera sees that looks at the screen of the Pip-Boy.

use f4_core::settings;

settings! {
    /// The camera for things that are drawn in menus.
    pub struct Camera {
        /// The player's usual angle of view, in degrees.
        angle: f32 = Ini("fDefaultFOV:Display", 80.0),
        /// What is nearer than this is not drawn.
        near: f32 = Ini("fUICameraNearDistance:Interface", 15.0),
        /// What is farther away than this is not drawn.
        far: f32 = Ini("fUICameraFarDistance:Interface", 15000.0),
        /// The width of the Pip-Boy's picture, in pixels.
        width: u32 = Preferences("uPipboyTargetWidth:Display", 876),
        /// Its height, in pixels.
        height: u32 = Preferences("uPipboyTargetHeight:Display", 700),
    }
}

/// The part of space that a camera sees. It reaches as far to the left as to the right, and as far down as up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sight {
    /// How far it reaches to the right, and to the left, for each unit in front of the camera.
    pub right: f32,
    /// How far it reaches up, and down, for each unit in front of the camera.
    pub top: f32,
    /// Where it begins.
    pub near: f32,
    /// Where it ends.
    pub far: f32,
}

impl Camera {
    /// What the camera sees of things that are drawn on the Pip-Boy, such as an item that the player looks at.
    pub fn sight(&self) -> Sight {
        /// How much of the player's angle of view the camera has to each side.
        const PART_OF_ANGLE: f32 = 0.15;
        /// How much of that the picture shows.
        const SHOWN: f32 = 0.75;

        let Self { angle, near, far, width, height } = *self;
        let side = (angle.to_radians() * PART_OF_ANGLE).tan();
        Sight { right: side * SHOWN, top: side * (height as f32 / width as f32) * SHOWN, near, far }
    }
}
