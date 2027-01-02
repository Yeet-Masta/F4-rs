//! Questions about locks, owners, radios, electricity, workshops and quests, and about companions.

use f4_ai::conditions::{
    ParameterKind::{Form, Number, Reference},
    Question,
};
use f4_forms::{Link, location::Location, quest::Quest};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, actor, form, number, one, reference};

/// What these questions have to know.
pub trait Things: Player {
    /// How hard the lock of something is, as [`Lock::level_at`](f4_world::lock::Lock::level_at) says, if it has one.
    fn lock_level(&self, reference: ReferenceKey) -> Option<i32>;

    /// The actor to whom something belongs, and not only to all with the same base.
    fn owner(&self, reference: ReferenceKey) -> Option<ActorKey>;

    /// Whether something belongs to one actor, also if they are not in the world now.
    fn has_owner(&self, reference: ReferenceKey) -> bool;

    /// Whether the radio of the player is on.
    fn is_radio_on(&self) -> bool;

    /// The frequency that the player has chosen on the Pip-Boy, if they have chosen one.
    fn chosen_frequency(&self) -> Option<f32>;

    /// The frequency that the radio of the player has now, or 0.
    fn current_frequency(&self) -> f32;

    /// Whether the player hears a station with this frequency.
    fn hears_frequency(&self, frequency: f32) -> bool;

    /// Whether something in a settlement has electricity.
    fn is_powered(&self, reference: ReferenceKey) -> bool;

    /// Whether two things in a settlement are connected by wires.
    fn share_power(&self, one: ReferenceKey, other: ReferenceKey) -> bool;

    /// The location that something is in.
    fn location(&self, reference: ReferenceKey) -> Option<Link<Location>>;

    /// All workshops of settlements that are in the world.
    fn workshops(&self) -> Vec<ReferenceKey>;

    /// Whether a workshop belongs to the player.
    fn is_owned_by_player(&self, workshop: ReferenceKey) -> bool;

    /// How far a quest is.
    fn quest_state(&self, quest: Link<Quest>) -> QuestState;

    /// Whether somebody is a companion of the player.
    fn is_companion(&self, actor: ActorKey) -> bool;

    /// Whether somebody waits for a command of the player.
    fn awaits_command(&self, actor: ActorKey) -> bool;

    /// Whether the player has used somebody, as one does to talk.
    fn was_used_by_player(&self, actor: ActorKey) -> bool;

    /// Whether somebody is angry with the player.
    fn is_angry_with_player(&self, actor: ActorKey) -> bool;
}

/// How far a quest is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum QuestState {
    /// It has not begun, or it is over.
    #[default]
    Stopped,
    /// It begins, but is not ready yet.
    Starting,
    /// It goes on.
    Running,
    /// It ends.
    Stopping,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Things>(id: u16) -> Option<Function<W>> {
    Some(match id {
        56 => Function::<W>::whether_asked("GetQuestRunning", |world, question| {
            form(question, 0).is_some_and(|quest| world.quest_state(quest) == QuestState::Running)
        })
        .with(one(Form))
        .without_subject(),
        65 => Function::<W>::asked("GetLockLevel", |world, question| {
            question.subject.and_then(|door| world.lock_level(door)).map_or(0.0, |level| level as f32)
        }),
        453 => Function::<W>::whether("GetPlayerTeammate", W::is_companion),
        483 => Function::<W>::whether("GetPlayerActivated", W::was_used_by_player),
        512 => Function::<W>::whether_asked("HasSharedPowerGrid", |world, question| {
            question.subject.zip(reference(question, 0)).is_some_and(|(one, other)| world.share_power(one, other))
        })
        .with(one(Reference)),
        613 => Function::<W>::whether_asked("IsPlayerRadioOn", |world, _| world.is_radio_on()).without_subject(),
        614 => Function::<W>::asked("GetPlayerRadioFrequency", |world, _| {
            world.chosen_frequency().unwrap_or_else(|| world.current_frequency())
        })
        .without_subject(),
        635 => Function::<W>::whether("IsInFavorState", W::awaits_command),
        750 => Function::<W>::whether("GetAngryWithPlayer", W::is_angry_with_player),
        753 => Function::<W>::whether_asked("IsActorRefOwner", is_owned_by).with(one(Reference)),
        754 => Function::<W>::whether_asked("HasActorRefOwner", |world, question| {
            question.subject.is_some_and(|thing| world.has_owner(thing))
        })
        .with(one(Reference)),
        788 => Function::<W>::whether_asked("LocationHasPlayerOwnedWorkshop", is_in_players_settlement),
        798 => Function::<W>::whether_asked("IsPowered", |world, question| {
            question.subject.is_some_and(|thing| world.is_powered(thing))
        }),
        811 => Function::<W>::whether_asked("IsPlayerListening", |world, question| {
            world.hears_frequency(f32::from_bits(number(question, 0)))
        })
        .with(one(Number)),
        _ => return None,
    })
}

/// Whether something belongs to the actor in the parameter, or to the player if there is none.
fn is_owned_by(world: &impl Things, question: &Question<'_>) -> bool {
    let owner = actor(world, question, 0).unwrap_or_else(|| world.player());
    question.subject.is_some_and(|thing| world.owner(thing) == Some(owner))
}

/// Whether the player has a workshop in the location that something is in.
fn is_in_players_settlement(world: &impl Things, question: &Question<'_>) -> bool {
    question.subject.and_then(|thing| world.location(thing)).is_some_and(|location| {
        world
            .workshops()
            .into_iter()
            .any(|workshop| world.location(workshop) == Some(location) && world.is_owned_by_player(workshop))
    })
}
