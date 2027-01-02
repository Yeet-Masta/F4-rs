//! What it means for the game that things hit each other: sounds, damage, and grenades that explode.

use f4_core::settings::settings;
use f4_physics::{BodyKey, Engine, Filter, Layers, Motion, Physics, event::Impact};
use glam::Vec3;

use crate::ReferenceKey;

settings! {
    /// How much damage things do that fly against something.
    #[derive(PartialEq)]
    pub struct ImpactDamage {
        /// From this mass on it does some damage, in kilograms.
        light: f32 = Game("fPhysicsDamage1Mass", 10.0),
        /// From this mass on it does more.
        heavy: f32 = Game("fPhysicsDamage2Mass", 50.0),
        /// From this mass on it does the most.
        heaviest: f32 = Game("fPhysicsDamage3Mass", 100.0),
        /// By what the damage of something light is multiplied.
        by_light: f32 = Game("fPhysicsDamage1Damage", 1.0),
        /// By what that of something heavy is.
        by_heavy: f32 = Game("fPhysicsDamage2Damage", 5.0),
        /// By what that of the heaviest is.
        by_heaviest: f32 = Game("fPhysicsDamage3Damage", 10.0),
        /// The damage before it is multiplied, if nothing was faster than it has to be.
        base: f32 = Game("fPhysicsDamageSpeedBase", 1.0),
        /// How much more that is for each unit of speed.
        by_speed: f32 = Game("fPhysicsDamageSpeedMult", 0.0001),
        /// How fast something has to be to do damage.
        least_speed: f32 = Game("fPhysicsDamageSpeedMin", 500.0),
    }
}

/// Something of the game that is hit or hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Struck {
    /// The thing.
    pub thing: ReferenceKey,
    /// Whether it can be broken, and is not yet.
    pub can_break: bool,
    /// Whether something keeps damage away from it. It does no damage to others either.
    pub is_shielded: bool,
    /// Whether it is a grenade or the like, which wants to know what it hits.
    pub is_grenade: bool,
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

/// Damage that something takes because it was hit by a thing or has hit one. The game deals it once in each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wear {
    /// What is damaged.
    pub thing: ReferenceKey,
    /// What it was hit by. Whoever caused that one is to blame.
    pub by: Option<ReferenceKey>,
    /// How much.
    pub damage: f32,
}

/// What follows from an impact.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Aftermath {
    /// What is heard.
    pub sound: Option<Bump>,
    /// What is damaged.
    pub wear: Vec<Wear>,
    /// The grenades among both things, which have touched something.
    pub grenades: Vec<ReferenceKey>,
}

impl ImpactDamage {
    /// How much damage something does that weighs so many kilograms and is so fast.
    pub fn damage(&self, kilograms: f32, speed: f32) -> f32 {
        let factor = if kilograms < self.light {
            0.0
        } else if kilograms < self.heavy {
            self.by_light
        } else if kilograms < self.heaviest {
            self.by_heavy
        } else {
            self.by_heaviest
        };
        if speed > self.least_speed { (self.by_speed * speed + self.base) * factor } else { 0.0 }
    }

    /// What follows from an [impact](f4_physics::Event::Hit). `thing_of` says what a body belongs to.
    pub fn aftermath(
        &self,
        engine: &Engine,
        impact: &Impact,
        thing_of: impl Fn(BodyKey) -> Option<Struck>,
    ) -> Aftermath {
        /// Slower ones are not heard.
        const AUDIBLE: f32 = 30.0;
        /// Slower ones do no damage, whatever the settings say.
        const HARMFUL: f32 = 500.0;
        /// What the building counts for, and all that only the game moves, in kilograms.
        const IMMOVABLE: f32 = 10_000.0;

        let masses = impact.bodies.map(|body| mass(engine, body));
        let speeds = masses.map(|mass| mass.map_or(0.0, |mass| impact.impulse / mass));
        let speed = speeds[0].max(speeds[1]);
        let mut after = Aftermath::default();
        if speed >= AUDIBLE {
            if is_silent(impact.bodies.map(|body| engine.world().filter(body).unwrap_or_default())) {
                return after;
            }
            after.sound = Some(Bump { surfaces: impact.surfaces, point: impact.point, speed });
        }
        let things = impact.bodies.map(thing_of);
        if speed >= HARMFUL {
            for [own, other] in [[0, 1], [1, 0]] {
                let Some(hit) = things[own].filter(|thing| thing.can_break && !thing.is_shielded) else { continue };
                if things[other].is_some_and(|thing| thing.is_shielded) {
                    continue;
                }
                let damage = self.damage(masses[other].unwrap_or(IMMOVABLE), speed);
                if damage > 0.0 {
                    after.wear.push(Wear { thing: hit.thing, by: things[other].map(|thing| thing.thing), damage });
                }
            }
        }
        after.grenades =
            things.into_iter().flatten().filter(|thing| thing.is_grenade).map(|thing| thing.thing).collect();
        after
    }
}

/// What a body weighs, if anything but the game can move it.
fn mass(engine: &Engine, body: BodyKey) -> Option<f32> {
    let state = engine.body(body).filter(|state| state.motion == Motion::Dynamic);
    state.map(|state| state.kilograms).filter(|&kilograms| kilograms > 0.0)
}

/// Whether nothing follows from an impact that could be heard: limbs of somebody that hit each other, and tails that hit
/// anything.
fn is_silent([one, other]: [Filter; 2]) -> bool {
    /// The [part](Filter::part) of a tail.
    const TAIL: u8 = 17;

    let is_limb = |filter: Filter| matches!(filter.layer, Layers::BIPED | Layers::DEAD_BIPED | Layers::BIPED_ALONE);
    if one.group == other.group {
        return is_limb(one);
    }
    // Only the first of two limbs counts.
    [one, other].into_iter().find(|&filter| is_limb(filter)).is_some_and(|limb| limb.part == TAIL)
}
