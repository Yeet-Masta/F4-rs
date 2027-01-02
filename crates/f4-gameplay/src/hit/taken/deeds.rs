//! What others have to do for somebody who is hit, and what one has to ask them meanwhile.

use f4_ai::perks::Place;
use f4_forms::{
    Any, Link,
    actor_value::ActorValue,
    instance::MadeWeapon,
    magic::{Enchantment, Spell},
};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{super::Marks, flinch::Skeleton};

/// Everybody who has to do with a hit: what they do, and what has to be asked because the hit itself may change it. The
/// questions are about who is hit unless they say something else.
pub trait Involved {
    /// Does one thing.
    fn act(&mut self, deed: Deed<'_>);

    /// A value now.
    fn value(&self, value: Link<ActorValue>) -> f32;

    /// The health without wounds.
    fn full_health(&self) -> f32;

    /// Takes health, if anything can hurt them, with all that follows from a death. `by` is who is to blame. Returns
    /// whether they die of it.
    fn lose_health(&mut self, amount: f32, by: Option<ReferenceKey>) -> bool;

    /// Whether they are dead.
    fn is_dead(&self) -> bool;

    /// Whether their death is already decided, and only has to happen outside of what runs now.
    fn is_about_to_die(&self) -> bool;

    /// Whether `by` can kill them.
    fn can_be_killed(&self, by: Option<ReferenceKey>) -> bool;

    /// Whether they lie on the ground, as the legs gave way.
    fn lies_crippled(&self) -> bool;

    /// Whether they are unconscious.
    fn is_knocked_out(&self) -> bool;

    /// Whether they can walk.
    fn can_move(&self) -> bool;

    /// Whether they are in a conversation.
    fn is_talking(&self) -> bool;

    /// The magic on the weapon that they have at this [place](super::super::Hit::equip_index).
    fn weapon_enchantment(&self, equip_index: Option<u32>) -> Option<Link<Enchantment>>;

    /// Whether the limb with this condition has come off.
    fn has_lost_limb(&self, condition: Link<ActorValue>) -> bool;

    /// What perks make of a number.
    fn ask_perks(&mut self, question: &Question<'_>, number: f32) -> f32;

    /// Lets them answer to the attack: forgive it, call for help or begin to fight. See
    /// [`be_attacked`](f4_ai::combat::actor::attacked::be_attacked). Returns whether they fight now and did not before.
    fn be_attacked(&mut self, by: Option<ReferenceKey>) -> bool;

    /// Their bones. Nothing if they have no model that others can see.
    fn skeleton(&self) -> Option<impl Skeleton + '_>;
}

/// What perks are asked about a hit that has landed.
#[derive(Clone, Copy, Debug)]
pub struct Question<'a> {
    /// The place.
    pub place: Place,
    /// Who has the perks.
    pub whose: ReferenceKey,
    /// The other one of the two.
    pub other: Option<ReferenceKey>,
    /// The weapon, or else the fists.
    pub weapon: Option<&'a MadeWeapon<'a>>,
}

/// Why somebody staggers from a hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stagger {
    /// From the blow.
    Blow,
    /// Only a little: they stumble.
    Stumble,
    /// As a limb was crippled.
    CrippledLimb,
}

/// How a body dies, which decides what becomes of its limbs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cause {
    /// An explosion.
    Explosion,
    /// A bullet or something else that flew. The weapon broke the limb then, and not the projectile.
    Shot,
    /// A blow.
    Blow,
    /// Something burned. The original takes this for food and chems only.
    Fire,
    /// Energy. The original takes this for loose pieces only.
    Energy,
    /// A blow of somebody whose perks cut heads off.
    Beheading,
    /// Anything else.
    Other,
}

/// Something that people say because of a hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Remark {
    /// They held it off.
    Blocked,
    /// It hurts. They say it to who is to blame.
    Hit(Option<ReferenceKey>),
}

/// Which of the two rumbles the controller has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rumble {
    /// For a hit.
    Hit,
    /// For one that was held off.
    Block,
}

/// One thing that somebody has to do for a hit. It is about who is hit unless it says something else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed<'a> {
    // News.
    /// Keep the hit as the last one that they took.
    Remember,
    /// Tell all who wait for hits, such as scripts.
    Announce,
    /// Write down that the player died from a mini nuke.
    CountNukeDeath,
    /// Say something.
    Say(Remark),
    /// Tell who leads their fight, which has just begun, how much they lost to whom.
    NoteDamage {
        /// Who is to blame.
        by: Option<ReferenceKey>,
        /// How much health the hit should take.
        damage: f32,
    },

    // Values.
    /// Change how much of a value is lost: a negative amount is a loss. `by` is who is to blame.
    ChangeValue {
        /// The value.
        value: Link<ActorValue>,
        /// How much.
        amount: f32,
        /// Who did it.
        by: Option<ReferenceKey>,
    },
    /// Give back so much of the value that attacks cost.
    RestoreAttackCost(f32),
    /// Fill the weapon of the aggressor up again, as it kills.
    Recharge {
        /// The [place](super::super::Hit::equip_index) where they have it.
        equip_index: Option<u32>,
        /// The magic that tells how much it gets.
        enchantment: Link<Enchantment>,
    },

    // Magic.
    /// Let the spell of a critical hit work on them.
    CastCritical {
        /// The spell.
        spell: Link<Spell>,
        /// Who casts it: the aggressor, or else they themselves.
        caster: ReferenceKey,
    },
    /// Let the aggressor cast what the attack does besides.
    CastEffect(Link<Any>),

    // The behavior graph.
    /// Tell the graph from where the hit came.
    SetDirection {
        /// `staggerDirection`: a part of a full turn to the left from where they look.
        turn: f32,
        /// `hitReactionDir`: the same as the nearest quarter, from 0 to 3.
        quarter: u8,
    },
    /// Tell the graph which limb was hit.
    ShowHitPart,
    /// Turn limp at once when they die, or not.
    SetFallsLimp(bool),
    /// Let both legs give way.
    LetLegsGiveWay,
    /// Stagger, with a strength from 0 to 4.
    Stagger {
        /// How strongly.
        strength: u32,
        /// Why.
        why: Stagger,
    },
    /// Recoil from a blow that was held off.
    Recoil {
        /// Who: they, or the aggressor.
        who: ReferenceKey,
        /// Whether it is the long animation.
        is_large: bool,
    },
    /// Show that they hold it off.
    Block,
    /// Begin to twitch.
    Flinch,
    /// Bend a part of the body: set a variable of the graph to an angle in degrees.
    Bend {
        /// How the [name](f4_forms::body::HitReaction::variables) of the variable begins.
        variables: &'a str,
        /// How it ends.
        axis: &'static str,
        /// The angle.
        angle: f32,
    },
    /// Let no other hit make them twitch for so many seconds.
    HoldFlinches(f32),

    // The body.
    /// Let what appears that comes with a crippled limb of this [kind](f4_forms::body::BodyPartNumbers::kind).
    CrippleLimb(u8),
    /// Let limbs break as this hit says.
    BreakLimbs(Cause),
    /// Let a limb break whatever the hit says.
    BreakLimb {
        /// The [kind](f4_forms::body::BodyPartNumbers::kind).
        limb: u8,
        /// Whether it comes off or bursts.
        marks: Marks,
        /// Why.
        cause: Cause,
    },
    /// Let the deadly hit push the body.
    PushBody {
        /// Whether that waits until they are dead.
        later: bool,
    },
    /// Let something else move the walking capsule too, for a while.
    PushBack {
        /// In game units per second.
        velocity: Vec3,
        /// For how long.
        seconds: f32,
    },
    /// Throw them over, away from this place.
    Throw {
        /// The place.
        from: Vec3,
        /// How strongly.
        force: f32,
    },
    /// Bleed for the health that the hit takes.
    Bleed,
    /// Let that blood be on the weapon of the aggressor.
    StainWeapon,

    // The player.
    /// Let the picture show that the player was hit.
    ShowPain {
        /// How strongly.
        strength: f32,
        /// Who did it, if the picture shows from where.
        from: Option<ReferenceKey>,
    },
    /// Let the controller shake.
    Shake {
        /// How.
        kind: Rumble,
        /// From 0 to 1.
        strength: f32,
        /// For how long.
        seconds: f32,
    },
}
