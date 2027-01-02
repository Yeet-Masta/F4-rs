//! Questions about who somebody is: their race, sex and class.

use f4_ai::conditions::{
    ParameterKind::{Form, Number, Reference},
    Question,
};
use f4_forms::{Link, class::Class, race::Race};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, form, number, one, reference};

/// What these questions have to know. What is no person has no race, sex or class.
pub trait Identity: Player {
    /// The race of somebody. Every person has one.
    fn race(&self, whose: ReferenceKey) -> Option<Link<Race>>;

    /// The sex of somebody.
    fn sex(&self, whose: ReferenceKey) -> Option<Sex>;

    /// The class of somebody.
    fn class(&self, whose: ReferenceKey) -> Option<Link<Class>>;

    /// Whether the player can be of a race.
    fn is_playable(&self, race: Link<Race>) -> bool;

    /// Whether somebody is a child.
    fn is_child(&self, whose: ReferenceKey) -> bool;

    /// The class that the game thinks fits the player, from how they were made.
    fn suggested_class(&self) -> Option<Link<Class>>;

    /// Whether somebody is a guard.
    fn is_guard(&self, actor: ActorKey) -> bool;
}

/// The sex of a person. The game knows only these two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Sex {
    Male,
    Female,
}

impl Sex {
    /// The one with the number that conditions have.
    fn from_number(number: u32) -> Option<Self> {
        match number {
            0 => Some(Self::Male),
            1 => Some(Self::Female),
            _ => None,
        }
    }
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Identity>(id: u16) -> Option<Function<W>> {
    Some(match id {
        43 => Function::<W>::whether_asked("SameRace", |world, question| {
            are_alike(question.subject, reference(question, 0), |whose| world.race(whose))
        })
        .with(one(Reference)),
        44 => Function::<W>::whether_asked("SameSex", |world, question| {
            are_alike(question.subject, reference(question, 0), |whose| world.sex(whose))
        })
        .with(one(Reference)),
        68 => Function::<W>::whether_asked("GetIsClass", is_of_class).with(one(Form)),
        69 => Function::<W>::whether_asked("GetIsRace", is_of_race).with(one(Form)),
        70 => Function::<W>::whether_asked("GetIsSex", is_of_sex).with(one(Number)),
        125 => Function::<W>::whether("IsGuard", W::is_guard),
        134 => Function::<W>::whether_asked("SameRaceAsPC", |world, question| {
            are_alike(question.subject, Some(world.player().into()), |whose| world.race(whose))
        }),
        135 => Function::<W>::whether_asked("SameSexAsPC", |world, question| {
            are_alike(question.subject, Some(world.player().into()), |whose| world.sex(whose))
        }),
        228 => Function::<W>::whether_asked("GetIsClassDefault", is_suggested_class).with(one(Form)).without_subject(),
        // The original has no answer but this one.
        229 => Function::<W>::whether_asked("GetClassDefaultMatch", |_, _| false).without_subject(),
        254 => Function::<W>::whether_asked("GetIsPlayableRace", has_playable_race),
        353 => Function::<W>::whether("IsActor", |_, _| true),
        365 => Function::<W>::whether_asked("IsChild", |world, question| {
            question.subject.is_some_and(|whose| world.is_child(whose))
        }),
        _ => return None,
    })
}

/// Whether two have the same of something, if both have it at all.
fn are_alike<T: PartialEq>(
    one: Option<ReferenceKey>,
    other: Option<ReferenceKey>,
    what: impl Fn(ReferenceKey) -> Option<T>,
) -> bool {
    one.and_then(&what).zip(other.and_then(&what)).is_some_and(|(one, other)| one == other)
}

fn is_of_class(world: &impl Identity, question: &Question<'_>) -> bool {
    question.subject.and_then(|whose| world.class(whose)).is_some_and(|class| form(question, 0) == Some(class))
}

fn is_of_race(world: &impl Identity, question: &Question<'_>) -> bool {
    question.subject.and_then(|whose| world.race(whose)).is_some_and(|race| form(question, 0) == Some(race))
}

fn is_of_sex(world: &impl Identity, question: &Question<'_>) -> bool {
    question
        .subject
        .and_then(|whose| world.sex(whose))
        .is_some_and(|sex| Sex::from_number(number(question, 0)) == Some(sex))
}

/// As in the original, this is true if there is neither a suggestion nor a class to compare with.
fn is_suggested_class(world: &impl Identity, question: &Question<'_>) -> bool {
    world.suggested_class() == form(question, 0)
}

fn has_playable_race(world: &impl Identity, question: &Question<'_>) -> bool {
    question.subject.and_then(|whose| world.race(whose)).is_some_and(|race| world.is_playable(race))
}
