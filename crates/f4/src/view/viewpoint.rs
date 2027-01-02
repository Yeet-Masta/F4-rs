//! The place from which one sees a cell.

use std::fmt;

use f4_core::maths::{Frustum, Transform};
use f4_gameplay::controls::{Facing, Settings};
use f4_render::View;
use glam::{Mat3, Vec2, Vec3};

/// A place and the direction in which one looks from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewpoint {
    pub place: Vec3,
    /// The angle from north, clockwise.
    pub heading: f32,
    /// How far down one looks.
    pub pitch: f32,
}

impl Viewpoint {
    /// What one sees from there in a picture of a size. It shows 80 degrees from side to side if it is not wider than usual.
    pub fn camera(&self, [width, height]: [u32; 2]) -> View {
        /// Half the width of the picture at a distance of 1.
        const HALF: f32 = 0.839_1;
        const NEAR: f32 = 5.0;
        /// Everything of a world that there are blocks for.
        const FAR: f32 = 353_840.0;
        let [forward, right] = self.ways();
        let rotation = Mat3::from_cols(forward, right.cross(forward), right);
        let top = HALF * height as f32 / width as f32;
        View::new(
            &Transform { rotation, translation: self.place, scale: 1.0 },
            &Frustum { left: -HALF, right: HALF, top, bottom: -top, near: NEAR, far: FAR, orthographic: false },
        )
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

    /// What is ahead and what is to the right.
    fn ways(&self) -> [Vec3; 2] {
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
    fn camera_looks_where_it_should() {
        let seen = |heading, pitch, direction: Vec3| {
            let view = viewpoint(heading, pitch).camera([1280, 720]);
            let point = view.combined() * (direction * 50.0).extend(1.0);
            assert!(point.w > 0.0, "it is behind the camera");
            [point.x / point.w, point.y / point.w].map(|value| (value * 1000.0).round() / 1000.0 + 0.0)
        };
        assert_eq!(seen(0.0, 0.0, Vec3::Y), [0.0; 2]);
        assert_eq!(seen(90.0, 0.0, Vec3::X), [0.0; 2]);
        assert_eq!(seen(0.0, 90.0, -Vec3::Z), [0.0; 2]);
        // What is east is on the right when one looks north, and what is above is above.
        let [x, y] = seen(0.0, 0.0, Vec3::new(0.2, 1.0, 0.1));
        assert!(x > 0.0 && y > 0.0, "{x} {y}");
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
