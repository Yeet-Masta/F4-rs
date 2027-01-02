//! Whether somebody is at a place, and how their model follows them.

use f4_core::maths::{AngleOrder, Transform, rotation::from_angles};
use glam::{Mat3, Vec3};

use super::{angles::Poise, fall::Support};

/// Where somebody swims at the surface: not at their feet, but where three quarters of them are, or just below the
/// surface. `surface` is the height of the water, if there is any in the cell.
pub fn in_water(feet: Vec3, height: f32, surface: Option<f32>) -> Vec3 {
    /// The part of the body below that place.
    const PART: f32 = 0.75;
    /// How far below the surface it is at least.
    const BELOW: f32 = 5.0;

    let Some(surface) = surface else { return feet };
    let (place, highest) = (height * PART + feet.z, surface - BELOW);
    Vec3 { z: if place < highest { place } else { highest }, ..feet }
}

/// Somebody who wants to be at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visitor {
    /// Where their feet are.
    pub feet: Vec3,
    /// How high they are. 0 is not known.
    pub height: f32,
    /// What carries them. Nothing for those without a body in the world of physics.
    pub support: Option<Support>,
    /// The radius of that body, in game units.
    pub radius: f32,
    /// Whether they have four legs, and so a body that is longer than their radius says.
    pub is_quadruped: bool,
}

impl Visitor {
    /// Nobody is taken for narrower than this.
    const LEAST_RADIUS: f32 = 32.0;

    /// Whether they are within `radius` of a place. With `reaches`, their own radius is added to it. Heights do not
    /// count while the place is anywhere beside the body, or while nothing firm carries them, unless
    /// `height_counts`.
    pub fn is_at(&self, place: Vec3, radius: f32, reaches: bool, height_counts: bool) -> bool {
        let radius = if reaches { radius + self.reach() } else { radius };
        let mut way = self.feet - place;
        let is_carried = self.support.is_none_or(|support| support == Support::Ground);
        if !height_counts && !is_carried || self.is_beside(place.z) {
            way.z = 0.0;
        }
        // In the order of the original, as the sum is rounded.
        let distance = way.y * way.y + way.x * way.x + way.z * way.z;
        distance <= radius * radius
    }

    fn is_beside(&self, height: f32) -> bool {
        const TOLERANCE: f32 = 30.0;
        const USUAL_HEIGHT: f32 = 128.0;

        let own = if self.height == 0.0 { USUAL_HEIGHT } else { self.height };
        height > self.feet.z - TOLERANCE && height < self.feet.z + own + TOLERANCE
    }

    fn reach(&self) -> f32 {
        if self.support.is_none() {
            return Self::LEAST_RADIUS;
        }
        let radius = if self.is_quadruped { self.radius * 2.0 } else { self.radius };
        if radius < Self::LEAST_RADIUS { Self::LEAST_RADIUS } else { radius }
    }
}

/// The rotation of a body with these angles.
pub fn orientation(angles: Vec3) -> Mat3 {
    from_angles(AngleOrder::Zxy, angles)
}

/// A way in the world that somebody goes who faces `heading` and looks down by `pitch`. Only who is in the air also
/// goes where they look.
pub fn way_in_world(way: Vec3, heading: f32, pitch: f32) -> Vec3 {
    orientation(Vec3::new(pitch, 0.0, heading)) * way
}

/// Where the model of somebody stands: at their feet, bent by the ground and not by where they look. See
/// [`Poise::of_model`].
pub fn of_model(feet: Vec3, poise: &Poise, heading: f32, was_placed_dead: bool, scale: f32) -> Transform {
    Transform { rotation: orientation(poise.of_model(heading, was_placed_dead)), translation: feet, scale }
}
