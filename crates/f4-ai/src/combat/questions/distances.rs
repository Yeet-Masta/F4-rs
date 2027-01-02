//! How far two people are apart for those who walk or strike, and how far two things are.

use f4_core::{
    maths::{AngleOrder, rotation},
    settings::settings,
};
use glam::Vec3;

use crate::{
    combat::shapes::{OrientedBox, Shape, Solid},
    detection::BodyPart,
};

/// Somebody at a place, or only the place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    /// Where their feet are, or the head of who hangs from the ceiling.
    pub place: Vec3,
    /// How high they are. 0 for a place.
    pub height: f32,
    /// How they are there.
    pub posture: Posture,
}

/// How somebody is at a place, as far as distances matter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Posture {
    /// On the ground.
    #[default]
    Standing,
    /// Above the ground, as some robots.
    Floating,
    /// Hanging from a ceiling.
    OnCeiling,
}

settings! {
    /// How heights count for distances.
    pub struct HeightSettings {
        /// Gaps in height count so many times as much as those on the level, as one has to climb.
        factor: f32 = Game("fCombatPathingHeightOffsetMult", 3.0),
        /// So far above the ground are those who float.
        float_height: f32 = Game("fCombatPathingFloatHeightOffset", 64.0),
    }
}

impl Standing {
    /// A place without a height.
    pub fn at(place: Vec3) -> Self {
        Self { place, height: 0.0, posture: Posture::Standing }
    }

    /// The same as somebody who stands below.
    fn lowered(self, settings: &HeightSettings) -> Self {
        let down = match self.posture {
            Posture::Standing => 0.0,
            Posture::Floating => settings.float_height,
            Posture::OnCeiling => self.height,
        };
        Self { place: self.place - Vec3::Z * down, ..self }
    }
}

impl HeightSettings {
    /// How much the gap in height between two counts: nothing if one could touch the other on the level.
    pub fn gap(&self, one: &Standing, other: &Standing) -> f32 {
        let (one_z, other_z) = (one.place.z, other.place.z);
        self.factor
            * if one_z + one.height < other_z {
                other_z - one_z - one.height
            } else if other_z + other.height < one_z {
                one_z - other_z - other.height
            } else {
                0.0
            }
    }

    /// The square of the distance between two for somebody who walks, whatever their posture.
    pub fn walking_distance_squared(&self, one: &Standing, other: &Standing) -> f32 {
        let offset = one.place - other.place;
        offset.with_z(self.gap(one, other)).length_squared()
    }

    /// The square of the distance that a blow has to reach. Those who do not stand on the ground count as if they did.
    pub fn melee_distance_squared(&self, attacker: &Standing, target: &Standing) -> f32 {
        self.walking_distance_squared(&attacker.lowered(self), &target.lowered(self))
    }
}

/// The box around the model of something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// Where the thing is.
    pub place: Vec3,
    /// How it is turned about each axis.
    pub rotation: Vec3,
    /// The lowest corner of its box as seen from there.
    pub min: Vec3,
    /// The highest corner.
    pub max: Vec3,
}

impl Bounds {
    fn solid(&self) -> OrientedBox {
        let (min, max) = (self.min + self.place, self.max + self.place);
        let to_world = rotation::from_angles(AngleOrder::Zyx, self.rotation);
        OrientedBox {
            axes: to_world.to_cols_array_2d().map(Vec3::from_array),
            center: (max + min) * 0.5,
            half_size: (max - min) * 0.5,
        }
    }

    /// The middle of the box. As in the original, this is as if the thing were not turned.
    pub fn middle(&self) -> Vec3 {
        (self.max + self.min) * 0.5 + self.place
    }

    /// The square of the distance between two things.
    pub fn distance_squared(&self, other: &Self) -> f32 {
        let distance = Shape::from(Solid::Box(self.solid())).distance(&Solid::Box(other.solid()).into());
        distance * distance
    }

    /// The square of the distance to a place, which is 0 inside.
    pub fn distance_squared_to(&self, place: Vec3) -> f32 {
        self.solid().distance_squared_to(place)
    }
}

/// Something that one can aim at.
#[derive(Clone, Copy, Debug)]
pub enum Goal<F> {
    /// Somebody, with where each part of their body is.
    Person(F),
    /// Anything else.
    Thing(Bounds),
}

impl<F: Fn(BodyPart) -> Vec3> Goal<F> {
    /// Where to hit it: the torso of a person if no other part is named, and the middle of a thing.
    pub fn spot(&self, part: Option<BodyPart>) -> Vec3 {
        match self {
            Self::Person(place) => place(part.unwrap_or(BodyPart::Torso)),
            Self::Thing(bounds) => bounds.middle(),
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{Bounds, HeightSettings, Posture, Standing};

    #[test]
    fn heights_count_more_but_only_the_gap() {
        let settings = HeightSettings::default();
        let person = Standing { height: 100.0, ..Standing::at(Vec3::ZERO) };
        let above = |z| settings.walking_distance_squared(&person, &Standing::at(Vec3::new(40.0, 0.0, z)));
        assert_eq!([above(0.0), above(90.0), above(110.0)], [1600.0, 1600.0, 2500.0]);
    }

    #[test]
    fn blows_reach_those_who_hang_from_the_ceiling() {
        let settings = HeightSettings::default();
        let attacker = Standing { height: 100.0, ..Standing::at(Vec3::ZERO) };
        let target = Standing { place: Vec3::new(30.0, 0.0, 180.0), height: 90.0, posture: Posture::OnCeiling };
        assert_eq!(settings.melee_distance_squared(&attacker, &target), 900.0);
        assert!(settings.walking_distance_squared(&attacker, &target) > 50_000.0);
    }

    #[test]
    fn turned_boxes() {
        let size = Vec3::new(10.0, 50.0, 10.0);
        let thing = Bounds { place: Vec3::ZERO, rotation: Vec3::ZERO, min: -size, max: size };
        let turned = Bounds { rotation: Vec3::Z * std::f32::consts::FRAC_PI_2, ..thing };
        let place = Vec3::X * 70.0;
        assert_eq!(thing.distance_squared_to(place), 3600.0);
        assert!((turned.distance_squared_to(place) - 400.0).abs() < 1e-2);
        let other = Bounds { place: Vec3::X * 100.0, ..thing };
        assert!((thing.distance_squared(&other) - 6400.0).abs() < 1.0);
    }
}
