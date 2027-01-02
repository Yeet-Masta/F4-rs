//! Where the player's eyes are and where they look.
//!
//! Until there is a body that walks, the eyes move by themselves and go through everything.

use std::fmt;

use f4_core::maths::{AngleOrder, Transform, rotation};
use f4_gameplay::{
    camera::Eye,
    controls::{Facing, Settings},
};
use glam::{Quat, Vec2, Vec3};

/// A place and the direction in which one looks from there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewpoint {
    /// Where the eyes are.
    pub place: Vec3,
    /// The angle from north, clockwise.
    pub heading: f32,
    /// How far down one looks.
    pub pitch: f32,
}

impl Viewpoint {
    /// How far the eyes of somebody who stands are above the ground, about.
    pub const HEIGHT: f32 = 120.0;

    /// The eyes of somebody who stands at a place and is turned like this, in radians around each axis.
    pub fn standing(place: Vec3, angle: Vec3) -> Self {
        Self { place: place + Vec3::Z * Self::HEIGHT, heading: angle.z, pitch: 0.0 }
    }

    /// Where the feet are of whoever looks.
    pub fn feet(&self) -> Vec3 {
        self.place - Vec3::Z * Self::HEIGHT
    }

    /// Where the body of whoever looks stands, and how it is turned.
    pub fn stand(&self) -> Transform {
        let rotation = rotation::from_angles(AngleOrder::Zxy, Vec3::Z * self.heading);
        Transform { rotation, translation: self.feet(), scale: 1.0 }
    }

    /// The place and the turn of a camera that sees what is seen from here.
    pub fn eye(&self) -> Eye {
        let angles = Vec3::new(self.pitch, 0.0, self.heading);
        Eye { position: self.place, turn: Quat::from_mat3(&rotation::from_angles(AngleOrder::Zxy, angles)) }
    }

    /// Turns it to the right and up by these angles, but not further than a person in the game can look.
    pub fn turn(&mut self, by: Vec2, settings: &Settings) {
        /// How far people can turn their heads up and down, in degrees, before settings.
        const STEEPEST: f32 = 90.0;
        let mut facing = Facing { heading: self.heading, pitch: self.pitch };
        facing.turn(by, STEEPEST, settings);
        Facing { heading: self.heading, pitch: self.pitch } = facing;
    }

    /// Moves it forward, to the right and up, at most as far as `length`. A way that is shorter than 1, as from a stick
    /// that is only moved a little, goes less far.
    pub fn walk(&mut self, [ahead, side, up]: [f32; 3], length: f32) {
        let [forward, right] = self.ways();
        let way = (forward * ahead + right * side + Vec3::Z * up).clamp_length_max(1.0);
        self.place += way * length;
    }

    /// The directions ahead and to the right, which are at a right angle and have the length 1.
    pub fn ways(&self) -> [Vec3; 2] {
        let Self { heading, pitch, .. } = self;
        let forward = Vec3::new(heading.sin() * pitch.cos(), heading.cos() * pitch.cos(), -pitch.sin());
        [forward, Vec3::new(heading.cos(), -heading.sin(), 0.0)]
    }
}

impl fmt::Display for Viewpoint {
    /// Writes the place and the angles as the program takes them.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { place: Vec3 { x, y, z }, heading, pitch } = self;
        write!(f, "{x:.0} {y:.0} {z:.0} {:.0} {:.0}", heading.to_degrees(), pitch.to_degrees())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: Vec3 = Vec3::new(100.0, 200.0, 300.0);

    fn viewpoint(heading: f32, pitch: f32) -> Viewpoint {
        Viewpoint { place: PLACE, heading: heading.to_radians(), pitch: pitch.to_radians() }
    }

    #[test]
    fn viewpoints_walk_where_they_look() {
        let after = |mut viewpoint: Viewpoint, way, expected: Vec3| {
            viewpoint.walk(way, 10.0);
            assert!((viewpoint.place - PLACE).distance(expected) < 1e-4, "{viewpoint:?}");
        };
        after(viewpoint(90.0, 0.0), [1.0, 0.0, 0.0], Vec3::X * 10.0);
        after(viewpoint(90.0, 0.0), [0.0, 1.0, 0.0], Vec3::Y * -10.0);
        after(viewpoint(0.0, 90.0), [1.0, 0.0, 0.0], Vec3::Z * -10.0);
        after(viewpoint(0.0, 30.0), [0.0, 0.0, -1.0], Vec3::Z * -10.0);
        // Two ways at once are not faster, and none goes nowhere.
        after(viewpoint(0.0, 0.0), [1.0, -1.0, 0.0], Vec3::new(-1.0, 1.0, 0.0) * 50_f32.sqrt());
        after(viewpoint(0.0, 0.0), [0.0; 3], Vec3::ZERO);
    }

    #[test]
    fn eyes_look_where_viewpoints_do() {
        for (heading, pitch) in [(0.0, 0.0), (90.0, 30.0), (200.0, -70.0)] {
            let from = viewpoint(heading, pitch);
            let Eye { position, turn } = from.eye();
            let [ahead, right] = from.ways();
            assert_eq!(position, PLACE);
            assert!((turn * Vec3::Y).abs_diff_eq(ahead, 1e-6) && (turn * Vec3::X).abs_diff_eq(right, 1e-6), "{turn}");
        }
    }

    #[test]
    fn viewpoints_turn_around_but_not_over() {
        let mut turned = viewpoint(350.0, 80.0);
        let settings = Settings::default();
        turned.turn(Vec2::new(20_f32.to_radians(), -20_f32.to_radians()), &settings);
        assert!((turned.heading - 10_f32.to_radians()).abs() < 1e-5, "{turned:?}");
        assert_eq!(turned.pitch, 80_f32.to_radians());
        turned.turn(Vec2::new(0.0, 4.0), &settings);
        assert_eq!(turned.pitch, -80_f32.to_radians());
    }
}
