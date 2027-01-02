//! What appears when a limb is crippled, comes off or bursts: explosions, pieces that fly around, blood and flesh.

use std::f32::consts::FRAC_PI_2;

use f4_core::maths::{self, Transform};
use f4_forms::{
    Link,
    body::{BodyPart, Breaking},
    material::TextureSet,
    physics::MaterialType,
    race::{Burst, Race},
};
use glam::{Mat3, Vec3};

use super::Ability;

/// What happened to a limb.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// It is crippled.
    Crippled,
    /// It came off.
    Severed,
    /// It burst.
    Burst,
}

/// To which end of a cut blood belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// To that of the body. Blood sprays along the bone, to where the limb was.
    Body,
    /// To that of the limb. Blood sprays back along the bone, to where the body was.
    Limb,
}

/// What appears for an event. What the body part does not say is taken from the race.
///
/// The original leaves out the explosion and the pieces if a part bursts that cannot ([`Ability::Burst`]).
pub fn effects(race: &Race, part: Option<&BodyPart>, event: Event) -> Burst {
    let (usual, own) = match event {
        Event::Crippled => (race.numbers.crippled, part.map(|part| &part.numbers.crippling)),
        Event::Severed => (race.numbers.dismembered, part.map(|part| &part.numbers.tearing)),
        Event::Burst => (race.numbers.exploded, part.map(|part| &part.numbers.exploding)),
    };
    let Some(&Breaking { debris, debris_count, debris_scale, explosion, impacts, decal_count }) = own else {
        return usual;
    };
    Burst {
        explosion: explosion.or(usual.explosion),
        debris: debris.or(usual.debris),
        impacts: impacts.or(usual.impacts),
        debris_scale: if debris_scale == 0.0 { usual.debris_scale } else { debris_scale },
        debris_count: if debris_count == 0 { usual.debris_count } else { debris_count },
        decal_count: if decal_count == 0 { usual.decal_count } else { decal_count },
    }
}

/// The textures of the flesh at the end of a limb.
pub fn flesh_textures(race: &Race, part: Option<&BodyPart>) -> Option<Link<TextureSet>> {
    part.and_then(|part| part.wound_textures).or(race.meat_cap)
}

/// The textures of the torn skin around it.
pub fn cuff_textures(race: &Race, part: Option<&BodyPart>) -> Option<Link<TextureSet>> {
    part.and_then(|part| part.wound_border_textures).or(race.meat_collar)
}

/// What blood counts as where it hits something.
///
/// Parts can bleed otherwise while they are crippled. That counts as soon as their condition is not above
/// `iPartialCrippleAV` (30) if the race [`has_breakable_armor`](super::has_breakable_armor), and only at 0 for others.
pub fn blood_material(race: &Race, part: Option<&BodyPart>, is_crippled: bool) -> Option<Link<MaterialType>> {
    let crippled = part.filter(|part| is_crippled && Ability::BleedOtherwise.is_of(part));
    let crippled = crippled.and_then(|part| part.crippled_blood_material);
    crippled.or_else(|| part.and_then(|part| part.blood_material)).or(race.blood)
}

/// The place where effects are, this far along a bone.
pub fn place_on_bone(bone: &Transform, offset: f32) -> Transform {
    *bone * Transform { translation: Vec3::X * offset, ..Transform::IDENTITY }
}

/// How blood that sprays out of a cut is turned. Particles fly along their z axis.
pub fn spray_rotation(bone: Mat3, end: End) -> Mat3 {
    let angle = match end {
        End::Body => FRAC_PI_2,
        End::Limb => -FRAC_PI_2,
    };
    bone * Mat3::from_rotation_y(angle)
}

/// How a limb flies away that came off, in game units per second: away from the trunk, or else from the middle of the
/// body. `speed` is the setting `fCombatDismemberedLimbVelocity` (150).
pub fn velocity(limb: Vec3, body: Vec3, speed: f32) -> Vec3 {
    maths::direction(limb - body) * speed
}
