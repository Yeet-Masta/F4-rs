//! What casting and using a weapon have in common: to go where it is done, to turn to the target, and to see that
//! nobody is in the way.

use std::f32::consts::FRAC_PI_2;

use f4_core::{maths, settings};
use f4_formats::Result;
use f4_forms::{Any, Link};
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{User, apart};
use crate::{
    detection::BodyPart,
    life::Weapon,
    packages::{places::Area, rules::objects::ObjectKind, tree::Outcome},
};

settings! {
    /// How exactly people aim for a package, and who is in their way.
    pub struct Aim {
        /// How exactly they turn to the target before they cast, in degrees.
        casting: f32 = Game("fAIUseMagicToleranceDegrees", 5.0),
        /// The same before they use a weapon.
        weapon: f32 = Game("fAIUseWeaponToleranceDegrees", 20.0),
        /// How exactly the body follows the target, in degrees.
        body: f32 = Game("fCombatAngleTolerance", 1.0),
        /// Who is so near to the direction in which they look is in the way, in degrees.
        blocked: f32 = Game("fAIAimBlockedToleranceDegrees", 10.0),
        /// Whoever is in front of them and nearer than this is in the way of a weapon as well.
        half_circle: f32 = Game("fAIAimBlockedHalfCircleRadius", 250.0),
    }
}

/// Somebody who aims at a target.
pub trait Aimer: User {
    /// What is remembered of the way to an area. It belongs to the procedure that lets people travel.
    type Travel;

    /// Goes on to an area for a frame, or begins with it if there is nothing yet.
    fn travel(&mut self, area: &Area, travel: &mut Option<Self::Travel>) -> Outcome;
    /// Where they look, as an angle from north in radians.
    fn heading(&self) -> f32;
    /// Who is near enough for the game to have them loaded, if they live and are not disabled.
    fn people_around(&self) -> Vec<ReferenceKey>;
    /// The first object of a kind that they have with them.
    fn carried(&self, kind: ObjectKind) -> Option<Link<Any>>;
    /// Where their weapon is, or their hands if they have none.
    fn weapon(&self) -> Weapon;

    /// Turns to a part of a target with what they have in their hands. Returns whether they would hit it, if they have to
    /// be as exact as `tolerance`, in radians.
    fn aim_at(&mut self, target: ReferenceKey, part: Option<BodyPart>, tolerance: f32) -> bool;
    /// Does one thing that needs no answer.
    fn prepare(&mut self, step: Step);
}

/// Something that somebody does who aims, without an answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// No other idle begins by itself.
    KeepIdle,
    /// They are on guard, or not any more.
    BeAlert(bool),
    /// Only the package says what they have in their hands, or that ends.
    ChooseEquipment(bool),
    /// They draw their weapon, or put it away.
    DrawWeapon(bool),
    /// Their body turns to a position.
    Face {
        /// The position.
        position: Vec3,
        /// How exactly, in radians.
        tolerance: f32,
    },
    /// Their body does not turn to anything.
    FaceNothing,
    /// Their head turns to somebody, or to nobody.
    Watch(Option<ReferenceKey>),
    /// They look neither up nor down.
    LookLevel,
    /// Each hit counts, or that ends.
    AlwaysHit(bool),
    /// Hits do not hurt, or that ends.
    DoNoDamage(bool),
}

/// What keeps the way to an area in saves.
pub trait TravelKeeper {
    /// What is remembered of the way.
    type Travel;

    /// Writes it.
    fn save_travel(&self, travel: &Self::Travel, writer: &mut Writer<'_>);

    /// Reads it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_travel(&self, reader: &mut Reader<'_>) -> Result<Self::Travel>;
}

/// Who is in the way of somebody who wants to hit a target. With `half_circle`, that is also who is nearer than this,
/// wherever in front.
pub(super) fn in_the_way(
    target: ReferenceKey,
    aim: &Aim,
    half_circle: Option<f32>,
    person: &impl Aimer,
) -> Option<ReferenceKey> {
    let me = person.presence(person.me())?;
    let goal = person.presence(target).filter(|goal| !goal.is_absent && goal.space == me.space);
    let distance = goal.map_or(f32::MAX, |goal| (goal.position - me.position).length_squared());
    let is_in_the_way = |&other: &ReferenceKey| {
        if other == person.me() || other == target {
            return false;
        }
        let Some(presence) = person.presence(other) else { return false };
        let offset = presence.position - me.position;
        let other_distance = offset.length_squared();
        if other_distance >= distance {
            return false;
        }
        // Whoever is exactly above or below is never in the way.
        let Some(heading) = maths::heading(offset) else { return false };
        let angle = apart(heading - person.heading());
        angle < aim.blocked.to_radians()
            || angle < FRAC_PI_2 && half_circle.is_some_and(|radius| other_distance < radius * radius)
    };
    person.people_around().into_iter().find(is_in_the_way)
}
