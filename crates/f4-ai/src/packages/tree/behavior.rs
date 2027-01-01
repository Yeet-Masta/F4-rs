//! How a step changes the way people behave.

use f4_forms::package::{ProcedureName, Step, StepKind, StepOrder};

use super::{Performer, groups::Frame};
use crate::packages::rules::flags::{Flags, Interruption, Manner};

/// The flag of a package for people who follow the player while they do it.
const FOLLOWS_PLAYER: Flags = Flags::from_bits_retain(1 << 4);

/// The person whose behavior changes.
pub trait Person {
    /// How they behave now.
    fn manner(&mut self) -> &mut Manner;

    /// Finds out anew whether they ignore fights, as [`manner`](Self::manner) may say something else now.
    fn reconsider_combat(&mut self);

    /// Whether they are in a fight that they take part in.
    fn is_fighting(&mut self) -> bool;

    /// Whether they have a weapon in their hands.
    fn has_weapon_drawn(&self) -> bool;

    /// Whether they follow the player.
    fn follows_player(&mut self) -> bool;

    /// Does what a step wants.
    fn request(&mut self, request: Request);
}

/// What a step wants people to do besides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    /// Move as fast as their [`manner`](Person::manner) says from now on.
    TakeSpeed,
    /// Put the weapon away.
    PutWeaponAway,
    /// Follow the player.
    FollowPlayer {
        /// How far behind, in game units.
        distance: f32,
    },
    /// Do not follow anybody any more.
    StopFollowing,
    /// Stand still.
    StopMoving,
}

impl<P: Performer> Frame<'_, P> {
    /// Changes how the person behaves while they do a step. They go on like this after it, until something else
    /// changes it or the package looks at conditions again.
    pub(super) fn behave(&mut self, step: &Step) {
        const DISTANCE_TO_PLAYER: f32 = 100.0;

        let changes = match &step.what {
            StepKind::Procedure(procedure) => procedure.changes.as_ref(),
            StepKind::Steps(steps) if steps.order == StepOrder::Simultaneous => steps.changes.as_ref(),
            StepKind::Steps(_) => None,
        };
        let person = &mut *self.performer;
        let manner = person.manner();
        if let Some(changes) = changes {
            manner.change(changes);
        }
        if Interruption::from_number(self.interrupt) == Some(Interruption::Combat) && ignores_combat(step) {
            manner.flags |= Flags::IGNORES_COMBAT;
        }
        let flags = manner.flags;

        person.reconsider_combat();
        if !person.is_fighting() {
            if flags.contains(Flags::HAS_SPEED) && takes_speed(step) {
                person.request(Request::TakeSpeed);
            }
            if flags.contains(Flags::WEAPON_UNEQUIPPED) && person.has_weapon_drawn() {
                person.request(Request::PutWeaponAway);
            }
        }
        let ends_following =
            || changes.is_some_and(|changes| Flags::from_bits_retain(changes.unset).contains(FOLLOWS_PLAYER));
        if flags.contains(FOLLOWS_PLAYER) {
            person.request(Request::FollowPlayer { distance: DISTANCE_TO_PLAYER });
        } else if ends_following() && person.follows_player() {
            person.request(Request::StopFollowing);
        }
    }
}

/// Whether people stay out of a fight while they do a step of a package that is for fights.
fn ignores_combat(step: &Step) -> bool {
    match &step.what {
        StepKind::Procedure(procedure) => procedure.name != Some(ProcedureName::HoldPosition),
        StepKind::Steps(steps) => steps.order == StepOrder::Simultaneous,
    }
}

/// Whether people move as fast as the package says during a step. Some procedures decide it by themselves.
fn takes_speed(step: &Step) -> bool {
    match &step.what {
        StepKind::Procedure(procedure) => {
            procedure.name.is_some_and(|name| !matches!(name, ProcedureName::Follow | ProcedureName::Range))
        }
        StepKind::Steps(_) => false,
    }
}
