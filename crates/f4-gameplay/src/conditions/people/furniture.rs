//! Questions about sitting and sleeping, and about the furniture for it.

use f4_ai::conditions::{
    ParameterKind::{Form, Number, Reference},
    Question,
};
use f4_forms::{Any, Link, activator::Marker, keyword::Keyword};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, form, number, one, reference, subject};

/// What these questions have to know.
pub trait FurnitureUse: Player {
    /// Whether somebody sits or sleeps.
    fn rest(&self, actor: ActorKey) -> RestState;

    /// The furniture that somebody has chosen, also while they are still on their way.
    fn chosen_furniture(&self, actor: ActorKey) -> Option<ReferenceKey>;

    /// The furniture that somebody is in now.
    fn occupied_furniture(&self, actor: ActorKey) -> Option<ReferenceKey>;

    /// The place at the chosen furniture, if its base is furniture that has this place.
    fn chosen_marker(&self, actor: ActorKey) -> Option<Marker>;

    /// The place at the furniture that somebody is in, in the same way.
    fn occupied_marker(&self, actor: ActorKey) -> Option<Marker>;

    /// Whether somebody is busy with furniture: they get into it, are in it, or get out.
    fn is_interacting(&self, actor: ActorKey) -> bool;

    /// Whether something is one of these: of this base, or of one in this list of forms.
    fn is_one_of(&self, reference: ReferenceKey, furniture: Link<Any>) -> bool;

    /// Whether something in the world has a keyword.
    fn has_label(&self, reference: ReferenceKey, keyword: Link<Keyword>) -> bool;
}

/// Whether somebody sits or sleeps. Who rides counts as sitting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum RestState {
    #[default]
    Up,
    WantsToSit,
    SittingDown,
    Sitting,
    WantsToStand,
    WantsToSleep,
    LyingDown,
    Sleeping,
    WantsToWake,
}

impl RestState {
    /// How far somebody is with sitting, as conditions have it: 2 on the way, 3 there, 4 about to stop.
    fn sitting(self) -> f32 {
        match self {
            Self::WantsToSit | Self::SittingDown => 2.0,
            Self::Sitting => 3.0,
            Self::WantsToStand => 4.0,
            Self::Up | Self::WantsToSleep | Self::LyingDown | Self::Sleeping | Self::WantsToWake => 0.0,
        }
    }

    /// The same for sleeping.
    fn sleeping(self) -> f32 {
        match self {
            Self::WantsToSleep | Self::LyingDown => 2.0,
            Self::Sleeping => 3.0,
            Self::WantsToWake => 4.0,
            Self::Up | Self::WantsToSit | Self::SittingDown | Self::Sitting | Self::WantsToStand => 0.0,
        }
    }
}

/// The function with this number, if it is about these.
pub(super) fn function<W: FurnitureUse>(id: u16) -> Option<Function<W>> {
    Some(match id {
        49 => Function::<W>::how_much("GetSleeping", |world, actor| world.rest(actor).sleeping()),
        159 => Function::<W>::how_much("GetSitting", |world, actor| world.rest(actor).sitting()),
        162 => Function::<W>::whether_asked("IsCurrentFurnitureRef", is_furniture).with(one(Reference)),
        163 => Function::<W>::whether_asked("IsCurrentFurnitureObj", is_furniture_of_base).with(one(Form)),
        439 => Function::<W>::whether_asked("IsFurnitureEntryType", |world, question| {
            has_entry(question, subject(world, question).and_then(|actor| world.chosen_marker(actor)))
        })
        .with(one(Number)),
        637 => Function::<W>::whether_asked("IsFurnitureExitType", |world, question| {
            has_entry(question, subject(world, question).and_then(|actor| world.occupied_marker(actor)))
        })
        .with(one(Number)),
        766 => Function::<W>::whether_asked("CurrentFurnitureHasKeyword", has_keyword).with(one(Form)),
        _ => return None,
    })
}

/// Also true if somebody has no furniture, and the condition names none.
fn is_furniture(world: &impl FurnitureUse, question: &Question<'_>) -> bool {
    subject(world, question).is_some_and(|actor| world.chosen_furniture(actor) == reference(question, 0))
}

fn is_furniture_of_base(world: &impl FurnitureUse, question: &Question<'_>) -> bool {
    subject(world, question)
        .and_then(|actor| world.chosen_furniture(actor))
        .zip(form(question, 0))
        .is_some_and(|(furniture, base)| world.is_one_of(furniture, base))
}

/// Who is busy with furniture is asked about what they are in, and everybody else about what they have chosen.
fn has_keyword(world: &impl FurnitureUse, question: &Question<'_>) -> bool {
    let furniture = |actor| {
        if world.is_interacting(actor) { world.occupied_furniture(actor) } else { world.chosen_furniture(actor) }
    };
    subject(world, question)
        .and_then(furniture)
        .zip(form(question, 0))
        .is_some_and(|(furniture, keyword)| world.has_label(furniture, keyword))
}

/// Whether one can get to a place from any of the directions in the parameter, which has a bit for each.
fn has_entry(question: &Question<'_>, marker: Option<Marker>) -> bool {
    marker.is_some_and(|marker| marker.entries & number(question, 0) != 0)
}
