//! How somebody leans with the ground.

use f4_core::maths::Transform;
use glam::{Mat3, Vec3, Vec3Swizzles};

use super::Firmness;
use crate::{
    Layers, METER,
    body::Filter,
    character::Leaning,
    engine::Engine,
    query::{Hit, Ray, Sought},
};

/// How far somebody leans, in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lean {
    /// Forward.
    pub pitch: f32,
    /// To the right.
    pub roll: f32,
}

/// How much of the difference to the ground is made up for in a step, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Haste {
    /// How much of it.
    pub part: f32,
    /// Whether an animation or somebody else holds them in place. They do not straighten up then.
    pub is_held: bool,
}

/// What an animal leans with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    /// Where its shape is, in meters.
    pub place: Transform,
    /// Its front, its back, its left and its right, seen from there.
    pub ends: [Vec3; 4],
    /// The highest step that it goes up.
    pub step_height: f32,
    /// How much room it leaves below its feet.
    pub gap: f32,
    /// Whether it swims.
    pub swims: bool,
    /// What it collides with.
    pub filter: Filter,
    /// What is lighter moves away under its feet, in kilograms.
    pub heaviest: f32,
}

impl Lean {
    /// Lets somebody on two legs lean with the ground. `normal` is the direction away from it, and `rotation` how they are
    /// turned.
    pub fn with_ground(&mut self, leaning: Leaning, normal: Vec3, rotation: Mat3, haste: Haste) {
        /// As far as the steepest slope.
        const MOST: f32 = 47.0;

        let normal = rotation.transpose() * normal;
        let most = MOST.to_radians();
        let target = |is_wanted: bool, angle: f32| is_wanted.then(|| angle.clamp(-most, most));
        self.approach(target(leaning.pitches, normal.y), target(leaning.rolls, -normal.x), haste, haste.part);
    }

    /// Lets an animal lean with the ground under its ends. It does so more slowly while it stands.
    pub fn with_ends(&mut self, engine: &Engine, leaning: Leaning, stand: &Stand, is_moving: bool, haste: Haste) {
        const MOST_PITCH: f32 = 40.0;
        const MOST_ROLL: f32 = 12.0;
        const STANDING: f32 = 0.25;

        let [front, back, left, right] = stand.ends;
        let angle = |[low, high]: [Vec3; 2], most: f32| stand.slope(engine, [low, high]).clamp(-most, most);
        let pitch = leaning.pitches.then(|| angle([front, back], MOST_PITCH.to_radians()));
        let roll = leaning.rolls.then(|| angle([left, right], MOST_ROLL.to_radians()));
        self.approach(pitch, roll, haste, haste.part * if is_moving { 1.0 } else { STANDING });
    }

    /// Comes nearer to two angles. Without one, they straighten up.
    fn approach(&mut self, pitch: Option<f32>, roll: Option<f32>, haste: Haste, part: f32) {
        for (angle, target) in [(&mut self.pitch, pitch), (&mut self.roll, roll)] {
            match target {
                Some(target) => *angle += (target - *angle) * part,
                None if haste.is_held => {}
                None => *angle -= *angle * haste.part,
            }
        }
    }
}

impl Stand {
    /// The angle of the ground between two ends. It is level if nothing is under one of them.
    fn slope(&self, engine: &Engine, ends: [Vec3; 2]) -> f32 {
        let [Some(first), Some(second)] = ends.map(|end| self.height_under(engine, end)) else { return 0.0 };
        let (rise, distance) = (second - first, ends[0].xy().distance(ends[1].xy()));
        if rise == 0.0 || distance == 0.0 { 0.0 } else { (rise / distance).atan() }
    }

    /// How high the ground under an end is.
    fn height_under(&self, engine: &Engine, end: Vec3) -> Option<f32> {
        /// How far down it looks.
        const DEPTH: f32 = 2.5;
        const DEPTH_IN_WATER: f32 = 0.3;

        // The original adds the height of a step twice.
        let start = self.place.point(end + Vec3::Z * self.step_height) + Vec3::Z * self.step_height;
        let up = self.place.rotation * Vec3::Z;
        let to = start - up * if self.swims { DEPTH_IN_WATER } else { DEPTH };
        let sought = Sought { filter: self.filter, layers: None };
        let mut hits = Vec::new();
        engine.world.ray_all(&Ray { from: start * METER, to: to * METER, sought }, &mut hits);
        let hit = hits.iter().find(|hit| self.can_stand_on(engine, hit))?;
        Some(hit.point.z / METER + up.z * self.gap)
    }

    fn can_stand_on(&self, engine: &Engine, hit: &Hit) -> bool {
        const LOOSE: [u8; 4] = [4, 5, 6, 29];
        if engine.triggers.contains(&hit.body) {
            return false;
        }
        match engine.layer(hit.body) {
            Some(Layers::CHARACTER | Layers::BIPED_ALONE) => false,
            Some(layer) if LOOSE.contains(&layer) => {
                engine.firmness(hit.body) != Firmness::Loose || engine.mass_of(hit.body) > self.heaviest
            }
            _ => true,
        }
    }
}
