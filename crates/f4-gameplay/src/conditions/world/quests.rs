//! Questions about stages of quests, and about the event that began one.

use f4_ai::conditions::{
    ParameterKind::{Form, Number},
    Question, Scope, halves,
};
use f4_forms::{Any, Link, quest::Quest};

use super::{Function, Player, form, number, one, two};

/// What these questions have to know.
pub trait Quests: Player {
    /// The last stage that a quest got to.
    fn stage(&self, quest: Link<Quest>) -> u16;

    /// Whether a stage of a quest was reached.
    fn is_stage_done(&self, quest: Link<Quest>, stage: u16) -> bool;

    /// Whether a quest was completed.
    fn is_completed(&self, quest: Link<Quest>) -> bool;

    /// What the event says for which the conditions are asked. It is 0 if there is none, or if it has no such part.
    fn event_says(&self, scope: &Scope<'_>, asked: AskedOfEvent) -> u32;
}

/// What a condition wants to know of an event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AskedOfEvent {
    /// What is asked.
    pub what: EventQuestion,
    /// About which part of the event, such as who was killed: the two letters of its name.
    pub member: u16,
    /// What the part is compared with.
    pub form: Option<Link<Any>>,
}

/// What one can ask about a part of an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventQuestion {
    /// Whether it is a form.
    IsForm,
    /// Whether it is in a list of forms.
    IsInList,
    /// Which number it has.
    Value,
    /// Whether it has a keyword.
    HasKeyword,
}

impl EventQuestion {
    /// The one with the number that conditions have.
    fn from_number(number: u16) -> Option<Self> {
        [Self::IsForm, Self::IsInList, Self::Value, Self::HasKeyword].get(usize::from(number)).copied()
    }
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Quests>(id: u16) -> Option<Function<W>> {
    Some(match id {
        58 => Function::<W>::asked("GetStage", |world, question| {
            form(question, 0).map_or(0.0, |quest| world.stage(quest).into())
        })
        .with(one(Form))
        .without_subject(),
        // Only the lower half of the number counts.
        59 => Function::<W>::whether_asked("GetStageDone", |world, question| {
            form(question, 0).is_some_and(|quest| world.is_stage_done(quest, number(question, 1) as u16))
        })
        .with(two(Form, Number))
        .without_subject(),
        543 => Function::<W>::whether_asked("GetQuestCompleted", |world, question| {
            form(question, 0).is_some_and(|quest| world.is_completed(quest))
        })
        .with(one(Form))
        .without_subject(),
        576 => Function::<W>::asked("GetEventData", event_says).with(two(Number, Form)).without_subject(),
        _ => return None,
    })
}

fn event_says(world: &impl Quests, question: &Question<'_>) -> f32 {
    let [what, member] = halves(number(question, 0));
    let Some(what) = EventQuestion::from_number(what) else { return 0.0 };
    world.event_says(question.scope, AskedOfEvent { what, member, form: form(question, 1) }) as f32
}
