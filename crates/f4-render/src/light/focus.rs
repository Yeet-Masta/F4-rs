//! Sharper shadows of the sun for a few people: each has an image of its own.

use f4_core::maths::{Frustum, Sphere, Transform};
use glam::{Mat3, Vec3};

use super::LampShape;
use crate::View;

/// The most things that have such shadows, as in the game's `iMaxFocusShadows`. It is the player, if they can be seen.
pub const MOST: usize = 1;
/// The same while the camera shows a talk, as in `iMaxFocusShadowsDialogue`: first the player, then who speaks and who
/// listens, and then the others by how far away they are.
pub const MOST_IN_TALKS: usize = 4;

/// The things with sharper shadows of a frame, in the order in which they were added.
#[derive(Clone, Debug, PartialEq)]
pub struct Focused<K> {
    things: Vec<K>,
    most: usize,
}

impl<K: PartialEq> Focused<K> {
    /// None yet. `most` is [`MOST`] or [`MOST_IN_TALKS`].
    pub fn new(most: usize) -> Self {
        Self { things: Vec::new(), most }
    }

    /// Adds a thing if there is room and it is not there yet.
    pub fn add(&mut self, thing: K) {
        if self.has_room() && !self.things.contains(&thing) {
            self.things.push(thing);
        }
    }

    /// Whether there can be another one.
    pub fn has_room(&self) -> bool {
        self.things.len() < self.most
    }

    /// The things that were added.
    pub fn things(&self) -> &[K] {
        &self.things
    }
}

/// The image for the shadows of one thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focus {
    /// Sees the whole thing from the sun.
    pub camera: View,
    /// How many pixels of the image it uses on each side.
    pub size: u32,
    /// Where the image says what is in the shadow: around the thing, and far behind it.
    pub area: LampShape,
}

impl Focus {
    /// The image for a thing at `place` with a sphere around it. `sun` is how the camera of the sun is turned, which looks
    /// along its x axis. `from` is where one sees all this from, and `most` how many pixels the image has on each side.
    pub fn new(sun: Mat3, thing: Sphere, place: Vec3, from: Vec3, most: u32) -> Self {
        /// As in the game's `focusShadowMapDoubleEveryXUnit`.
        const DOUBLE_EVERY: f32 = 450.0;
        /// From here on, the image has its least size.
        const STEPS: f32 = 4.0;
        const LEAST: f32 = 128.0;
        const LENGTH: f32 = 2000.0;

        let Sphere { center, radius } = thing;
        let (forward, up) = (sun.x_axis, sun.y_axis);
        let rotation = Mat3::from_cols(forward, up, forward.cross(up));
        let frustum = Frustum {
            left: -radius,
            right: radius,
            top: radius,
            bottom: -radius,
            near: radius * 0.1,
            far: radius * 2.2,
            orthographic: true,
        };
        let place_of_camera = Transform { rotation, translation: center - radius * forward, scale: 1.0 };
        let doublings = ((STEPS * DOUBLE_EVERY - place.distance(from)) / DOUBLE_EVERY).max(0.0);
        Self {
            camera: View::new(&place_of_camera, &frustum),
            size: ((LEAST * 2_f32.powf(doublings)) as u32).min(most),
            area: LampShape::Box {
                middle: center + forward * LENGTH,
                half_size: Vec3::new(radius + LENGTH, radius, radius),
                rotation,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_is_added_twice_or_beyond_the_limit() {
        let mut focused = Focused::new(2);
        for thing in [7, 7, 5, 3] {
            focused.add(thing);
        }
        assert_eq!(focused.things(), [7, 5]);
        assert!(!focused.has_room());
    }

    #[test]
    fn near_things_have_larger_images() {
        let thing = Sphere { center: Vec3::ZERO, radius: 50.0 };
        let size = |distance| Focus::new(Mat3::IDENTITY, thing, Vec3::ZERO, Vec3::Y * distance, 2048).size;
        assert_eq!([0.0, 450.0, 1350.0, 1800.0, 9000.0].map(size), [2048, 1024, 256, 128, 128]);
    }

    #[test]
    fn the_sun_sees_the_whole_thing() {
        let thing = Sphere { center: Vec3::new(10.0, 0.0, 0.0), radius: 50.0 };
        let focus = Focus::new(Mat3::IDENTITY, thing, Vec3::ZERO, Vec3::ZERO, 2048);
        assert_eq!(focus.camera.position, Vec3::new(-40.0, 0.0, 0.0));
        let see = |point: Vec3| focus.camera.combined().project_point3(point - focus.camera.position);
        // It sees from a tenth of the radius on, and a little farther than to the other side.
        assert!(see(Vec3::new(-35.0, 50.0, 0.0)).abs_diff_eq(Vec3::Y, 1e-5));
        assert!(see(Vec3::new(70.0, 0.0, 50.0)).abs_diff_eq(Vec3::new(1.0, 0.0, 1.0), 1e-5));
    }
}
