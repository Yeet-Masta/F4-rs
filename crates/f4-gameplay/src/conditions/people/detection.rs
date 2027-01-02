//! Questions about who sees and hears whom.

use f4_ai::conditions::{ParameterKind::Reference, Question};
use f4_world::ActorKey;

use super::{Function, Player, both, one, truth};

/// What these questions have to know.
pub trait Detection: Player {
    /// How much somebody notices of somebody else. If that was found out too long ago, they look again soon.
    ///
    /// Nothing if one of them does nothing now, as they are too far from the player.
    fn look_at(&mut self, observer: ActorKey, target: ActorKey) -> Option<Noticed>;

    /// How much somebody noticed of somebody else when they looked last, if they ever did.
    fn noticed(&self, observer: ActorKey, target: ActorKey) -> Option<Noticed>;

    /// How much light is on somebody, from 0 to 1.
    fn light_on(&self, actor: ActorKey) -> f32;

    /// How many actors are so near that they do everything that they can.
    fn busy_actors(&self) -> BusyActors;
}

/// How much somebody notices of somebody else. Above 0 they know where the other one is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Noticed {
    /// By what they see.
    pub sight: i16,
    /// By what they hear.
    pub sound: i16,
}

/// How many actors are near the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BusyActors {
    /// All of them.
    pub all: u32,
    /// Those who are there with everything that belongs to them.
    pub fully_there: u32,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Detection>(id: u16) -> Option<Function<W>> {
    Some(match id {
        45 => Function::<W>::special("GetDetected", is_detected).with(one(Reference)),
        434 => Function::<W>::how_much("PlayerVisualDetection", |world, actor| {
            level(world, actor, Some(world.player()), |noticed| noticed.sight)
        }),
        435 => Function::<W>::how_much("PlayerAudioDetection", |world, actor| {
            level(world, actor, Some(world.player()), |noticed| noticed.sound)
        }),
        485 => Function::<W>::asked("GetFullyEnabledActorsInHigh", |world, _| world.busy_actors().fully_there as f32)
            .without_subject(),
        554 => Function::<W>::asked("GetActorsInHigh", |world, _| world.busy_actors().all as f32).without_subject(),
        630 => Function::<W>::how_much("GetCombatAudioDetection", |world, actor| {
            level(world, actor, enemy(world, actor), |noticed| noticed.sound)
        }),
        631 => Function::<W>::how_much("GetCombatVisualDetection", |world, actor| {
            level(world, actor, enemy(world, actor), |noticed| noticed.sight)
        }),
        711 => Function::<W>::how_much("GetLightLevel", W::light_on),
        _ => return None,
    })
}

fn is_detected(world: &mut impl Detection, question: &Question<'_>) -> Option<f32> {
    let noticed = both(world, question).and_then(|(observer, target)| world.look_at(observer, target));
    Some(truth(noticed.is_some_and(|noticed| noticed.sight > 0 || noticed.sound > 0)))
}

/// Whom somebody fights.
fn enemy(world: &impl Detection, actor: ActorKey) -> Option<ActorKey> {
    world.actor(world.combat_target(actor)?)
}

/// What one sense of somebody knows of somebody else, or 0.
fn level(world: &impl Detection, observer: ActorKey, target: Option<ActorKey>, sense: impl Fn(Noticed) -> i16) -> f32 {
    target.and_then(|target| world.noticed(observer, target)).map_or(0.0, |noticed| sense(noticed).into())
}
