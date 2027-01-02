//! The space that an actor takes up, as fighters see it.

use f4_core::settings::settings;
use glam::Vec3;

use super::{Capsule, Segment};

settings! {
    /// How the [capsule](Body::capsule) of an actor is made.
    pub struct CapsuleSizes {
        /// How far the capsule of somebody who floats goes down below their feet.
        float_height: f32 = Game("fCombatPathingFloatHeightOffset", 64.0),
    }
}

/// The size of an actor, and where they are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// Where the feet are.
    pub feet: Vec3,
    /// Where the head is, if the actor attacks from cover. They lean out then, so the capsule is below the head.
    pub leaning_head: Option<Vec3>,
    /// The direction in which the actor looks, as a unit vector.
    pub facing: Vec3,
    /// Half the width.
    pub radius: f32,
    /// The height as they stand or sneak now.
    pub height: f32,
    /// Whether they float above the ground.
    pub is_floating: bool,
}

impl Body {
    /// The capsule around the actor. `extra` makes it wider, or narrower if negative.
    ///
    /// It stands upright. Of somebody who is longer than high, such as a dog, it lies in the direction that they face.
    pub fn capsule(&self, sizes: &CapsuleSizes, extra: f32) -> Capsule {
        const LEAST_RADIUS: f32 = 0.0001;

        let feet = self.leaning_head.map_or(self.feet, |head| head - Vec3::Z * (head.z - self.feet.z));
        let below = if self.is_floating { sizes.float_height } else { 0.0 };
        let whole_height = below + self.height;
        let (segment, radius) = if self.radius * 2.0 > whole_height {
            let half_height = whole_height * 0.5;
            let center = feet + Vec3::Z * half_height;
            let to_end = self.facing * (self.radius - half_height);
            (Segment::between(center - to_end, center + to_end), half_height)
        } else {
            let bottom = feet + Vec3::Z * (self.radius - below);
            let top = feet + Vec3::Z * (self.height - self.radius);
            (Segment::between(bottom, top), self.radius)
        };
        Capsule { segment, radius: (radius + extra).max(LEAST_RADIUS) }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{Body, CapsuleSizes};

    const PERSON: Body = Body {
        feet: Vec3::new(100.0, 0.0, 50.0),
        leaning_head: None,
        facing: Vec3::Y,
        radius: 20.0,
        height: 120.0,
        is_floating: false,
    };

    #[test]
    fn people_stand_and_dogs_lie() {
        let upright = PERSON.capsule(&CapsuleSizes::default(), 5.0);
        assert_eq!(upright.segment.start(), Vec3::new(100.0, 0.0, 70.0));
        assert_eq!(upright.segment.end(), Vec3::new(100.0, 0.0, 150.0));
        assert_eq!(upright.radius, 25.0);

        let lying = Body { radius: 50.0, height: 40.0, ..PERSON }.capsule(&CapsuleSizes::default(), 0.0);
        assert_eq!(lying.segment.start(), Vec3::new(100.0, -30.0, 70.0));
        assert_eq!(lying.segment.end(), Vec3::new(100.0, 30.0, 70.0));
        assert_eq!(lying.radius, 20.0);
    }

    #[test]
    fn who_leans_out_of_cover_is_below_their_head() {
        let leaning = Body { leaning_head: Some(Vec3::new(130.0, 10.0, 140.0)), ..PERSON };
        assert_eq!(leaning.capsule(&CapsuleSizes::default(), 0.0).segment.start(), Vec3::new(130.0, 10.0, 70.0));
    }
}
