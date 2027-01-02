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
    /// The direction up, as it stands.
    pub up: Vec3,
    /// Its front, its back, its left and its right.
    pub feelers: [Feeler; 4],
    /// How much room it leaves below its feet.
    pub gap: f32,
    /// Whether it swims.
    pub swims: bool,
    /// What it collides with.
    pub filter: Filter,
    /// What is lighter moves away under its feet, in kilograms.
    pub heaviest: f32,
}

/// Where an animal looks for ground under one of its ends, in meters.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Feeler {
    /// Seen from the origin of its shape.
    pub end: Vec3,
    /// Where it was in the world when the step began, and so much higher that steps are below it.
    pub start: Vec3,
}

impl Feeler {
    /// One for each end of an animal at a place, which goes up steps of some height.
    pub fn of(place: &Transform, ends: [Vec3; 4], step_height: f32) -> [Self; 4] {
        let up = Vec3::Z * step_height;
        // The original adds the height of a step twice.
        ends.map(|end| Self { end, start: place.point(end + up) + up })
    }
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

        let [front, back, left, right] = stand.feelers;
        let angle = |[low, high]: [Feeler; 2], most: f32| stand.slope(engine, [low, high]).clamp(-most, most);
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
    fn slope(&self, engine: &Engine, feelers: [Feeler; 2]) -> f32 {
        let [Some(first), Some(second)] = feelers.map(|feeler| self.height_under(engine, feeler.start)) else {
            return 0.0;
        };
        let (rise, distance) = (second - first, feelers[0].end.xy().distance(feelers[1].end.xy()));
        if rise == 0.0 || distance == 0.0 { 0.0 } else { (rise / distance).atan() }
    }

    /// How high the ground under a place is.
    fn height_under(&self, engine: &Engine, start: Vec3) -> Option<f32> {
        /// How far down it looks.
        const DEPTH: f32 = 2.5;
        const DEPTH_IN_WATER: f32 = 0.3;

        let to = start - self.up * if self.swims { DEPTH_IN_WATER } else { DEPTH };
        let sought = Sought { filter: self.filter, layers: None };
        let mut hits = Vec::new();
        engine.world.ray_all(&Ray { from: start * METER, to: to * METER, sought }, &mut hits);
        let hit = hits.iter().find(|hit| self.can_stand_on(engine, hit))?;
        Some(hit.point.z / METER + self.up.z * self.gap)
    }

    fn can_stand_on(&self, engine: &Engine, hit: &Hit) -> bool {
        /// Clutter, weapons, projectiles and large clutter.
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
