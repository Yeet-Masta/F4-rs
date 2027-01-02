//! Limbs: which one a hit belongs to, and what comes with it if one is crippled or breaks.
//!
//! Which limbs a deadly hit breaks, how they are cut, and what the mesh shows then is up to `f4_scene::limbs`.

pub mod lost;

use f4_ai::life::KnockedDown;
use f4_core::maths::Transform;
use f4_forms::{
    Forms, Link,
    body::{BodyPart, BodyParts},
    effect::{ArtObject, Debris},
    explosion::Explosion,
    impact::{Impact, ImpactSet},
    race::{Burst, Race},
};
use glam::{Mat3, Vec3};

use super::{Animation, Deed, Hurt, Others};

/// What can happen to a part, as bits of [`BodyPartNumbers::flags`](f4_forms::body::BodyPartNumbers::flags). They are
/// those of `f4_scene::limbs::Ability`, which is above this crate.
mod ability {
    pub const SEVER: u8 = 1;
    pub const BURST: u8 = 1 << 3;
    pub const SHOW_WOUND: u8 = 1 << 7;
}

/// The parts of somebody's body: those of the player, or of the race, or else the usual ones.
pub fn parts_of<'a>(forms: &'a Forms, race: Option<&Race>, is_player: bool) -> Option<&'a BodyParts> {
    let of_player = BodyParts::of_player(forms).filter(|_| is_player);
    let of_race = || race.map_or_else(|| BodyParts::usual(forms), |race| race.parts(forms));
    of_player.or_else(of_race).map(|form| &form.data)
}

/// The [kind](f4_forms::body::BodyPartNumbers::kind) of the part that was hit, for those near the player.
///
/// `way_up` are the bones from the one that was hit up to the root of the model, without the root, and `bones` has the
/// one of each part. If two parts share a bone, the lower kind counts.
pub fn hit_limb<B: PartialEq>(way_up: impl IntoIterator<Item = B>, bones: &[Option<B>]) -> Option<u8> {
    way_up.into_iter().find_map(|bone| {
        let kind = bones.iter().position(|other| other.as_ref() == Some(&bone))?;
        u8::try_from(kind).ok()
    })
}

/// The same for somebody far away whom the plugin has as a dead body. Only parts count that can come off or burst, but
/// never the trunk, and their bones are looked up by name.
pub fn hit_limb_of_corpse<B: PartialEq>(
    way_up: &[B],
    parts: &BodyParts,
    bone: impl Fn(&BodyPart) -> Option<B>,
) -> Option<u8> {
    const TRUNK: u8 = 0;
    let breaks =
        |part: &&BodyPart| part.numbers.kind != TRUNK && part.numbers.flags & (ability::SEVER | ability::BURST) != 0;
    let is_hit = |part: &&BodyPart| bone(part).is_some_and(|bone| way_up.contains(&bone));
    parts.parts.iter().filter(breaks).filter(is_hit).map(|part| part.numbers.kind).min()
}

/// Something that appears as a limb breaks. The places are in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// The mesh shows the wound of this segment.
    Wound {
        /// The [segment](f4_forms::body::BodyPartNumbers::segment).
        segment: u8,
    },
    /// A model that hangs on the body from now on.
    Attached(Link<ArtObject>),
    /// An explosion.
    Explosion {
        /// Which one.
        explosion: Link<Explosion>,
        /// Where.
        place: Vec3,
        /// How it is turned.
        rotation: Mat3,
    },
    /// Pieces that fly around.
    Pieces {
        /// Which ones.
        debris: Link<Debris>,
        /// How many.
        count: u8,
        /// How large.
        scale: f32,
        /// From where.
        place: Vec3,
    },
    /// Blood that sprays out of the wound.
    Spray {
        /// The impact with the model of the spray, and with the decals that it leaves, if it has textures for them.
        impact: Link<Impact>,
        /// From where.
        place: Vec3,
        /// How it is turned.
        rotation: Mat3,
        /// How large it is.
        scale: f32,
        /// How many decals it leaves.
        decals: u8,
    },
}

/// What appears as a part is crippled.
///
/// `burst` is from `f4_scene::limbs::wound::effects`, and `place` where that module has the effects on the bone. `bone`
/// is how the bone with the wound is turned, if the model has it: nothing sprays without. `impact` gives the impact of a
/// set with what the blood counts as, and `scale` is that of the actor.
pub fn cripple<'a>(
    part: &BodyPart,
    burst: &Burst,
    place: &Transform,
    bone: Option<Mat3>,
    scale: f32,
    impact: impl FnOnce(Link<ImpactSet>) -> Option<(Link<Impact>, &'a Impact)>,
) -> Vec<Effect> {
    let has_model = |(_, impact): &(_, &Impact)| impact.model.path.as_ref().is_some_and(|path| !path.is_empty());
    let wound = part.numbers.flags & ability::SHOW_WOUND != 0;
    let spray = burst.impacts.and_then(impact).filter(has_model).zip(bone);
    [
        wound.then_some(Effect::Wound { segment: part.numbers.segment }),
        part.numbers.crippled_art.map(Effect::Attached),
        explosion(burst, place.translation, place.rotation),
        pieces(burst, place.translation, scale),
        spray.map(|((impact, _), rotation)| Effect::Spray {
            impact,
            place: place.translation,
            rotation,
            scale,
            decals: burst.decal_count,
        }),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// What appears as a part bursts, if it can. `rotation` is that of the limb that is gone.
pub fn burst(part: &BodyPart, burst: &Burst, place: Vec3, rotation: Mat3, scale: f32) -> Vec<Effect> {
    if part.numbers.flags & ability::BURST == 0 {
        return Vec::new();
    }
    [explosion(burst, place, rotation), pieces(burst, place, scale)].into_iter().flatten().collect()
}

fn explosion(burst: &Burst, place: Vec3, rotation: Mat3) -> Option<Effect> {
    burst.explosion.map(|explosion| Effect::Explosion { explosion, place, rotation })
}

fn pieces(burst: &Burst, place: Vec3, scale: f32) -> Option<Effect> {
    let debris = burst.debris.filter(|_| burst.debris_count > 0)?;
    Some(Effect::Pieces { debris, count: burst.debris_count, scale: scale * burst.debris_scale, place })
}

/// A limb with a condition, as far as somebody who lives on reacts to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Condition {
    /// One of the legs.
    Leg,
    /// One of the arms.
    Arm(Arm),
}

/// One of the arms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arm {
    /// The left one.
    Left,
    /// The right one. What hangs on the body beside weapons, such as a torch, goes with it.
    Right,
}

impl<O: Others> Hurt<'_, O> {
    /// Lets somebody who lives on react to a limb that broke. With one leg, they fall and both count as crippled. With
    /// an arm, they let go of what it holds.
    pub fn lose_use(&mut self, limb: Condition) {
        if self.body.life.is_dead() || self.body.floats {
            return;
        }
        match limb {
            Condition::Leg if self.posture.knocked == KnockedDown::Down => {}
            Condition::Leg => {
                // Their legs count as crippled also without an animation.
                let _ = self.others.animate(Animation::LegsGiveWay);
                self.others.act(Deed::CrippleLegs);
            }
            Condition::Arm(arm) => {
                if arm == Arm::Right {
                    self.others.act(Deed::DropExtras);
                }
                self.others.act(Deed::FreeArm(arm));
            }
        }
    }
}
