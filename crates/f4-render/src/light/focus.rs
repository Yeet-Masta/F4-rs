//! Sharper shadows of the sun for a few people: each has an image of its own.
//!
//! The images for the whole scene leave these people out. So their shadows come after the light of the sun, one by one:
//! each takes away the light in a long box that begins at the person and goes the way of the sun.

use f4_core::maths::{Frustum, Sphere, Transform};
use glam::{Mat3, Vec3};

use super::{LampShape, SunPart};
use crate::shadow_pass::Caster;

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
    /// Shows the whole thing from the sun.
    pub image: SunPart,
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
        let size = ((LEAST * 2_f32.powf(doublings)) as u32).min(most);
        Self {
            image: SunPart { place: place_of_camera, frustum, size: [size; 2] },
            area: LampShape::Box {
                middle: center + forward * LENGTH,
                half_size: Vec3::new(radius + LENGTH, radius, radius),
                rotation,
            },
        }
    }
}

/// Somebody, or a thing, with a sharper shadow of the sun.
#[derive(Clone, Copy)]
pub struct Subject<'a> {
    /// Where it stands.
    pub place: Vec3,
    /// The sphere around all of it.
    pub bound: Sphere,
    /// Its parts that throw shadows.
    pub casters: &'a [Caster],
}

impl<'a> Subject<'a> {
    /// Who stands at a place and consists of this, if that is anything.
    pub fn new(place: Vec3, casters: &'a [Caster]) -> Option<Self> {
        let bound = casters.iter().map(|caster| caster.bound).reduce(Sphere::merge)?;
        Some(Self { place, bound, casters })
    }
}

/// Everything that throws shadows in a picture.
#[derive(Clone, Default)]
pub struct Casters<'a> {
    /// What only has the usual shadows.
    pub usual: Vec<&'a Caster>,
    /// Who has sharper ones of the sun, as [`Focused`] chooses them. Nothing of them belongs into `usual`.
    pub sharper: Vec<Subject<'a>>,
}

impl<'a, I: IntoIterator<Item = &'a Caster>> From<I> for Casters<'a> {
    /// All of them have the usual shadows.
    fn from(usual: I) -> Self {
        Self { usual: usual.into_iter().collect(), sharper: Vec::new() }
    }
}

impl<'a> Casters<'a> {
    /// What throws shadows of lamps, for which nobody is special.
    pub(crate) fn of_lamps(&self) -> Vec<&'a Caster> {
        let sharper = self.sharper.iter().flat_map(|subject| subject.casters);
        self.usual.iter().copied().chain(sharper).collect()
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
        let size = |distance| Focus::new(Mat3::IDENTITY, thing, Vec3::ZERO, Vec3::Y * distance, 2048).image.size[0];
        assert_eq!([0.0, 450.0, 1350.0, 1800.0, 9000.0].map(size), [2048, 1024, 256, 128, 128]);
    }

    #[test]
    fn the_sun_sees_the_whole_thing() {
        let thing = Sphere { center: Vec3::new(10.0, 0.0, 0.0), radius: 50.0 };
        let focus = Focus::new(Mat3::IDENTITY, thing, Vec3::ZERO, Vec3::ZERO, 2048);
        let camera = focus.image.camera();
        assert_eq!(camera.position, Vec3::new(-40.0, 0.0, 0.0));
        let see = |point: Vec3| camera.combined().project_point3(point - camera.position);
        // It sees from a tenth of the radius on, and a little farther than to the other side.
        assert!(see(Vec3::new(-35.0, 50.0, 0.0)).abs_diff_eq(Vec3::Y, 1e-5));
        assert!(see(Vec3::new(70.0, 0.0, 50.0)).abs_diff_eq(Vec3::new(1.0, 0.0, 1.0), 1e-5));
    }
}
