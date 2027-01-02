//! Effects that throw decals, such as blood from a wound: for as long as the effect is there, drops fly along its z axis
//! and leave marks where they land.

use f4_core::{
    maths::{self, Transform},
    random::Random,
    settings::settings,
};
use f4_forms::material;
use glam::{Mat3, Vec3};

use super::{Decal, Hit, Quarter, facing};

settings! {
    /// How far drops fly.
    pub struct SprayReach {
        /// How far they fly along the axis of the effect.
        distance: f32 = Game("fSprayDecalsDistance", 64.0),
        /// How far they have fallen there when the effect ends. At its start, they do not fall.
        drop: f32 = Game("fSprayDecalsGravity", 128.0),
    }
}

/// An effect that throws decals.
#[derive(Clone, Debug)]
pub struct Spray {
    /// How many are left.
    left: u32,
}

/// A drop that flies. Whoever knows what is in its way says where it lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Droplet {
    /// Where it starts.
    pub start: Vec3,
    /// How far it can come.
    pub end: Vec3,
    /// How wide and high its mark will be.
    pub size: f32,
}

impl Spray {
    /// A spray of this many decals.
    pub fn new(count: u32) -> Self {
        Self { left: count }
    }

    /// Whether all are thrown.
    pub fn is_over(&self) -> bool {
        self.left == 0
    }

    /// The drop of this frame. `source` is the effect, and `age` which part of its time is over.
    ///
    /// If it hits nothing that takes decals, it does not count, and there is another one in the next frame.
    pub fn throw(
        &self,
        source: &Transform,
        age: f32,
        look: &material::Decal,
        reach: &SprayReach,
        random: &mut Random,
    ) -> Option<Droplet> {
        const SPREAD: f32 = 20.0;
        if self.is_over() || age > 1.0 {
            return None;
        }
        let size = random.between(look.width[0], look.width[1]);
        let spread = Vec3::from_array([(); 3].map(|()| random.between(-SPREAD, SPREAD)));
        let start = source.translation;
        let ahead = start + maths::direction(source.rotation.z_axis) * reach.distance;
        Some(Droplet { start, end: ahead + spread - Vec3::Z * (age * reach.drop), size })
    }

    /// The mark of a drop that has hit something, which counts.
    pub fn land(&mut self, drop: Droplet, hit: Hit, look: &material::Decal, random: &mut Random) -> Decal {
        const DEPTH: f32 = 48.0;
        self.left = self.left.saturating_sub(1);
        let turn = -random.angle();
        let quarter = Quarter::any(random);
        Decal {
            place: hit.place,
            rotation: facing(-hit.normal) * Mat3::from_rotation_z(turn),
            size: Vec3::new(drop.size, drop.size, DEPTH),
            quarter: (look.flags & material::Decal::IS_WHOLE == 0).then_some(quarter),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_lie_flat_on_walls() {
        let look = material::Decal::default();
        let mut random = Random::new(1);
        let mut spray = Spray::new(2);
        for normal in [Vec3::X, Vec3::Z] {
            let drop = spray.throw(&Transform::IDENTITY, 0.0, &look, &SprayReach::default(), &mut random).unwrap();
            let decal = spray.land(drop, Hit { place: Vec3::ONE, normal }, &look, &mut random);
            assert!(decal.rotation.z_axis.distance(-normal) < 1e-6);
        }
        assert!(spray.is_over());
        assert_eq!(spray.throw(&Transform::IDENTITY, 0.0, &look, &SprayReach::default(), &mut random), None);
    }
}
