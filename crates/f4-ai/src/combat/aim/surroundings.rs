//! What aiming needs from the rest of the program.

use f4_core::{name::Name, random::Random};
use f4_forms::{Link, projectile::Projectile};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::{Vec2, Vec3};

use super::{AimSettings, GroupTraces};
use crate::{
    combat::{controller::Fighter, state::TargetSight},
    detection::{Awareness, BodyPart},
};

/// The fighter who aims, as far as their aims look at them.
#[derive(Clone, Copy, Debug)]
pub struct Aimer<'a> {
    /// Who it is.
    pub actor: ActorKey,
    /// Whom they fight.
    pub target: Option<ActorKey>,
    /// What they know of that target.
    pub sight: &'a TargetSight,
}

impl<'a> From<&'a Fighter> for Aimer<'a> {
    fn from(fighter: &'a Fighter) -> Self {
        Self { actor: fighter.actor, target: fighter.target(), sight: &fighter.state.target }
    }
}

/// Everything that an aim looks at while it is brought up to date.
#[derive(Debug)]
pub struct Moment<'a, W> {
    /// Who aims.
    pub aimer: Aimer<'a>,
    /// What is around them.
    pub world: &'a mut W,
    /// How they aim.
    pub settings: &'a AimSettings,
    /// Chance.
    pub random: &'a mut Random,
    /// Now.
    pub clock: Clock,
    /// How long the last frame took, in seconds.
    pub seconds: f32,
}

/// How somebody stands and aims at some time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stand {
    /// Where they stand.
    pub place: Vec3,
    /// How their body is turned about each axis.
    pub rotation: Vec3,
    /// Where they aim beyond that: to the right and down, in radians.
    pub aim: Vec2,
}

/// What a shot would meet on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    /// What it is, if it is not just a part of the world.
    pub reference: Option<ReferenceKey>,
    /// Where it would be hit.
    pub place: Vec3,
    /// The part of the way until there, from 0 to 1.
    pub part: f32,
}

/// What somebody who aims asks the world. "The fighter" is always the one who aims.
///
/// The methods stand in the order of the topics, and each topic belongs to a module of its own.
pub trait Surroundings {
    /// How somebody can stand, such as crouched behind cover on the left side.
    type Stance: Copy;

    /// The person that a reference is, if it is one.
    fn person(&self, reference: ReferenceKey) -> Option<ActorKey>;
    /// Where somebody or something stands. Nothing if it is gone.
    fn place(&self, reference: ReferenceKey) -> Option<Vec3>;
    /// The square of the distance between the fighter and somebody or something. It is `f32::MAX` between two worlds.
    fn distance_squared(&self, reference: ReferenceKey) -> f32;
    /// Whether somebody is the player.
    fn is_player(&self, person: ActorKey) -> bool;
    /// Whether somebody fights the fighter, or the fighter them.
    fn is_opponent(&self, person: ActorKey) -> bool;

    /// Whether nothing is between the fighter and somebody, wherever they look. Asking for it lets them look again soon,
    /// with [`Priority::High`](crate::detection::Priority::High).
    fn is_unobstructed(&mut self, person: ActorKey) -> bool;
    /// What the fighter noticed of somebody, with the same priority.
    fn look(&mut self, person: ActorKey) -> Option<Awareness>;
    /// The same without another look.
    fn noticed(&self, person: ActorKey) -> Option<Awareness>;
    /// Where the fighter's group had somebody last. Nothing if they are not a target of the group.
    fn traces(&self, person: ActorKey) -> Option<GroupTraces>;

    /// Where to hit somebody or something, as seen from where it stands. For a person that is a part of the body, or the
    /// torso if none is named, and for anything else its middle.
    fn spot(&self, reference: ReferenceKey, part: Option<BodyPart>) -> Vec3;
    /// How wide somebody is.
    fn width(&self, person: ActorKey) -> f32;
    /// How high somebody is.
    fn height(&self, person: ActorKey) -> f32;
    /// How high the eyes of somebody are at this moment.
    fn eye_level(&self, person: ActorKey) -> f32;
    /// Where somebody aims: their compass heading and how far down, in radians.
    fn direction(&self, person: ActorKey) -> Vec2;
    /// The compass heading of the fighter's body, in radians.
    fn heading(&self) -> f32;
    /// What somebody looks at, if it is something in particular.
    fn looks_at(&self, person: ActorKey) -> Option<Vec3>;
    /// Where somebody else looks who looks at them: their face, mostly.
    fn face(&self, reference: ReferenceKey) -> Option<Vec3>;
    /// Where somebody or something will be after some seconds if it goes on as it does.
    fn anticipate(&self, reference: ReferenceKey, seconds: f32) -> Vec3;

    /// The sizes of the fighter and their target, which are added to distances between both.
    fn extents(&self) -> f32;
    /// How the fighter stands now.
    fn stance(&self) -> Self::Stance;
    /// How high the fighter's eyes are in a stance.
    fn eye_level_in(&self, stance: Self::Stance) -> f32;
    /// Where the head is in a stance, for somebody who stands at a place, if the animations say so.
    fn head_in(&self, stance: Self::Stance, place: Vec3) -> Option<Vec3>;
    /// How the fighter will stand after some seconds.
    fn anticipate_stand(&self, seconds: f32) -> Stand;
    /// Whether the fighter can walk.
    fn is_mobile(&self) -> bool;
    /// Whether the fighter is allowed to attack.
    fn may_attack(&self) -> bool;
    /// Allows the fighter to attack, or forbids it.
    fn allow_attacks(&mut self, are_allowed: bool);
    /// Whether the fighter is in the middle of an attack.
    fn is_attacking(&self) -> bool;
    /// Where the eyes would go on the way that the fighter walks. Nothing if it is not far or not straight enough.
    /// The distances are the least and the greatest, and `seconds` is how far ahead they look.
    fn place_ahead(&self, distances: [f32; 2], seconds: f32) -> Option<Vec3>;

    /// Where the node of the fighter's model is that shots come from, while they hold a weapon ready. With a weapon, it
    /// is looked for below the bone that the weapon in this slot hangs on.
    fn node(&self, name: Name, slot: u8) -> Option<Vec3>;
    /// Where shots would come from, as the animations of the weapon in a slot say: as seen from the fighter, before
    /// their body is turned.
    fn muzzle_in(&self, stance: Self::Stance, slot: u8, aim: Vec2) -> Option<Vec3>;
    /// How far the fighter's body reaches to the front.
    fn depth(&self) -> f32;
    /// How fast a projectile falls: speed gained in each second. 0 if it flies straight.
    fn fall(&self, projectile: Link<Projectile>) -> f32;

    /// The first thing that a shot of the fighter would meet on its way.
    fn obstacle(&self, projectile: Option<Link<Projectile>>, speed: f32, way: [Vec3; 2]) -> Option<Obstacle>;
    /// Whether an explosion at a place would reach somebody.
    fn blast_reaches(&self, place: Vec3, person: ActorKey) -> bool;
    /// How much damage something does to what is so far away from it if it is shot and explodes. What is below `least`
    /// counts as 0. Nothing if it cannot break or is broken.
    fn breaking_damage(&self, reference: ReferenceKey, distance: f32, least: f32) -> Option<f32>;
    /// Whether the fighter can walk straight from one place to another.
    fn can_walk(&self, way: [Vec3; 2]) -> bool;
    /// Whether nothing but the fighter's target is on a line.
    fn is_clear(&self, way: [Vec3; 2]) -> bool;
}
