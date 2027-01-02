//! What it means for the game that things hit each other: sounds, and grenades that explode.
//!
//! Things that are hit are not damaged by it. The original works out how much that would be, and then forgets it.

use f4_core::settings::settings;
use f4_physics::{BodyKey, Engine, Filter, Layers, Motion, Physics, event::Impact};
use glam::Vec3;

settings! {
    /// Which impacts are heard.
    pub struct ImpactSounds {
        /// How much speed an impact has to give to something, in units of the game.
        least_speed: f32 = Ini("fMinSoundVel:Audio", 30.0),
    }
}

/// Something that is heard when two surfaces hit each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bump {
    /// The numbers of both [materials](f4_physics::Material::surface).
    pub surfaces: [u32; 2],
    /// Where.
    pub point: Vec3,
    /// How much speed the impact gave to what it moved more, in units of the game.
    pub speed: f32,
}

/// What follows from an impact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aftermath {
    /// Nothing at all. Grenades do not hear of it either.
    Nothing,
    /// Nobody hears it, but grenades have touched something.
    Silence,
    /// It is heard, and grenades have touched something.
    Sound(Bump),
}

impl ImpactSounds {
    /// What follows from an [impact](f4_physics::Event::Hit).
    pub fn aftermath(&self, engine: &Engine, impact: &Impact) -> Aftermath {
        let speed = |body: BodyKey| mass(engine, body).map_or(0.0, |mass| impact.impulse / mass);
        let speed = speed(impact.bodies[0]).max(speed(impact.bodies[1]));
        if speed < self.least_speed {
            return Aftermath::Silence;
        }
        if is_ignored(impact.bodies.map(|body| engine.world().filter(body).unwrap_or_default())) {
            return Aftermath::Nothing;
        }
        Aftermath::Sound(Bump { surfaces: impact.surfaces, point: impact.point, speed })
    }
}

/// What a body weighs, if anything but the game can move it.
fn mass(engine: &Engine, body: BodyKey) -> Option<f32> {
    let state = engine.body(body).filter(|state| state.motion == Motion::Dynamic);
    state.map(|state| state.kilograms).filter(|&kilograms| kilograms > 0.0)
}

/// Whether limbs of somebody hit each other, or a tail hits anything.
fn is_ignored([one, other]: [Filter; 2]) -> bool {
    /// The [part](Filter::part) of a tail.
    const TAIL: u8 = 17;

    let is_limb = |filter: Filter| matches!(filter.layer, Layers::BIPED | Layers::DEAD_BIPED | Layers::BIPED_ALONE);
    if one.group == other.group {
        return is_limb(one);
    }
    // Only the first of two limbs counts.
    [one, other].into_iter().find(|&filter| is_limb(filter)).is_some_and(|limb| limb.part == TAIL)
}
