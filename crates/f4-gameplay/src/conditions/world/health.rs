//! Questions about hits, wounds and causes of death.

use f4_ai::conditions::{
    ParameterKind::{Form, Number, Reference},
    Question,
};
use f4_forms::{Any, Link};
use f4_world::ActorKey;

use super::{
    Function, form, number,
    objects::Objects,
    one,
    people::life::{Life, LifeState},
    reference, subject,
};

/// What these questions have to know. Most of it says [`Life`].
pub trait Health: Objects + Life {
    /// The last hit on somebody. Nothing if there was none, or if they do nothing now.
    fn last_hit(&self, actor: ActorKey) -> Option<Hit>;

    /// How often a friend hit somebody a short time ago.
    fn hits_by_friends(&self, actor: ActorKey) -> u32;

    /// How somebody died, as a number of the game, if that is known.
    fn cause_of_death(&self, actor: ActorKey) -> Option<u32>;

    /// The weapon or the explosion that killed somebody. Nothing if they do nothing now.
    fn killed_with(&self, actor: ActorKey) -> Option<Link<Any>>;

    /// What the last hit made of somebody, such as ash, as a number of the game.
    fn critical_stage(&self, actor: ActorKey) -> u32;

    /// Whether somebody is dead and was eaten.
    fn was_eaten(&self, actor: ActorKey) -> bool;

    /// Whether the player eats somebody now.
    fn is_player_eating(&self) -> bool;

    /// Whether somebody is wounded so that one sees it.
    fn is_injured(&self, actor: ActorKey) -> bool;

    /// How many of their action points somebody has left, from 0 to 1.
    fn action_points_left(&self, actor: ActorKey) -> f32;

    /// Whether somebody gets up again after they were dead or limp.
    fn is_reanimating(&self, actor: ActorKey) -> bool;

    /// Whether somebody has an explosive on them that the player put there.
    fn has_planted_explosive(&self, actor: ActorKey) -> bool;

    /// Whether there is only one of somebody.
    fn is_unique(&self, actor: ActorKey) -> bool;
}

/// A hit on somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Hit {
    /// The number of the limb, or -1 for none.
    pub limb: i32,
    /// Whether it was critical.
    pub is_critical: bool,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Health>(id: u16) -> Option<Function<W>> {
    Some(match id {
        127 => Function::<W>::whether("HasBeenEaten", W::was_eaten),
        128 => Function::<W>::how_much("GetStaminaPercentage", W::action_points_left),
        227 => {
            Function::<W>::whether("GetCannibal", |world, actor| actor == world.player() && world.is_player_eating())
        }
        244 => Function::<W>::whether("GetRestrained", |world, actor| world.life(actor) == LifeState::Restrained),
        288 => Function::<W>::how_much("GetFriendHit", |world, actor| world.hits_by_friends(actor) as f32),
        390 => Function::<W>::asked("GetHitLocation", |world, question| {
            last_hit(world, question).map_or(-1.0, |hit| hit.limb as f32)
        }),
        396 => Function::<W>::asked("GetCauseofDeath", |world, question| {
            let cause = subject(world, question).and_then(|actor| world.cause_of_death(actor));
            cause.map_or(-1.0, |cause| cause as f32)
        }),
        408 => Function::<W>::whether_asked("IsKiller", |world, question| {
            let killer = reference(question, 0);
            killer.is_some()
                && subject(world, question).is_some_and(|dead| world.is_dead(dead) && world.killer(dead) == killer)
        })
        .with(one(Reference)),
        409 => Function::<W>::whether_asked("IsKillerObject", |world, question| {
            subject(world, question)
                .filter(|&dead| world.is_dead(dead))
                .and_then(|dead| world.killed_with(dead))
                .zip(form(question, 0))
                .is_some_and(|(weapon, list)| world.is_in_list(weapon, list))
        })
        .with(one(Form)),
        427 => Function::<W>::whether("GetPlantedExplosive", W::has_planted_explosive),
        // Nothing knocks somebody out any more.
        488 => Function::<W>::whether("GetConcussed", |_, _| false),
        508 => Function::<W>::whether_asked("GetLastHitCritical", |world, question| {
            last_hit(world, question).is_some_and(|hit| hit.is_critical)
        }),
        528 => Function::<W>::whether_asked("IsInCriticalStage", |world, question| {
            subject(world, question).is_some_and(|actor| world.critical_stage(actor) == number(question, 0))
        })
        .with(one(Number)),
        641 => Function::<W>::whether("IsUnique", W::is_unique),
        645 => Function::<W>::whether("GetIsInjured", W::is_injured),
        814 => Function::<W>::whether("GetReanimating", W::is_reanimating).without_subject(),
        _ => return None,
    })
}

fn last_hit(world: &impl Health, question: &Question<'_>) -> Option<Hit> {
    world.last_hit(subject(world, question)?)
}
