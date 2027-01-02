//! Questions about scenes, talk and persuasion.

use f4_ai::conditions::{
    ParameterKind::{Form, Number},
    Question,
};
use f4_forms::{Link, quest::Quest, scene::Scene};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, behavior::Behavior, form, number, one, people::dialogue::Dialogue, subject, two};

/// What these questions have to know.
pub trait Scenes: Dialogue + Behavior {
    /// Whether a scene goes on.
    fn is_playing(&self, scene: Link<Scene>) -> bool;

    /// Whether an action of a scene is over.
    fn is_action_over(&self, scene: Link<Scene>, action: u32) -> bool;

    /// How much of an action of a scene is over.
    fn part_of_action(&self, scene: Link<Scene>, action: u32) -> f32;

    /// Whether somebody says something.
    fn is_talking(&self, actor: ActorKey) -> bool;

    /// How long the line is that somebody says, in seconds.
    fn line_seconds(&self, actor: ActorKey) -> f32;

    /// How well the player did when they last tried to persuade somebody, if they have.
    fn persuasion(&self) -> Option<Persuasion>;

    /// The rumor that somebody or something would tell the player now, if there is one.
    fn rumor(&self, teller: ReferenceKey) -> Option<Rumor>;
}

/// How well the player persuaded somebody: 0 if they did not, -1 if that is not known, and more if they did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Persuasion {
    /// Of all lines in the topic.
    pub topic: i32,
    /// Of the line itself.
    pub line: i32,
}

/// A rumor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rumor {
    /// The quest that it belongs to.
    pub quest: Option<Link<Quest>>,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Scenes>(id: u16) -> Option<Function<W>> {
    Some(match id {
        131 => Function::<W>::asked("GetSceneActionPercent", |world, question| {
            form(question, 0).map_or(0.0, |scene| world.part_of_action(scene, number(question, 1)))
        })
        .with(two(Form, Number))
        .without_subject(),
        141 => Function::<W>::whether("IsTalking", W::is_talking),
        248 => Function::<W>::whether_asked("IsScenePlaying", |world, question| {
            form(question, 0).is_some_and(|scene| world.is_playing(scene))
        })
        .with(one(Form))
        .without_subject(),
        544 => Function::<W>::asked("GetSpeechChallengeSuccessLevel", |world, _| {
            world.persuasion().map_or(0.0, |persuasion| persuasion.topic as f32)
        })
        .without_subject(),
        550 => Function::<W>::whether_asked("IsSceneActionComplete", |world, question| {
            form(question, 0).is_some_and(|scene| world.is_action_over(scene, number(question, 1)))
        })
        .with(two(Form, Number))
        .without_subject(),
        590 => Function::<W>::whether("IsInScene", |world, actor| world.conversation(actor.into()).is_some()),
        644 => Function::<W>::asked("GetInfoChallangeSuccess", |world, _| {
            world.persuasion().map_or(0.0, |persuasion| persuasion.line as f32)
        })
        .without_subject(),
        664 => Function::<W>::whether_asked("HasValidRumorTopic", has_rumor).with(one(Form)),
        739 => Function::<W>::how_much("GetVoiceLineLength", W::line_seconds),
        _ => return None,
    })
}

/// Whether the subject can tell a rumor, which has to belong to the quest in the parameter if there is one.
fn has_rumor(world: &impl Scenes, question: &Question<'_>) -> bool {
    if subject(world, question).is_some_and(|actor| world.has_no_rumors(actor)) {
        return false;
    }
    let quest = form(question, 0);
    let rumor = question.subject.and_then(|teller| world.rumor(teller));
    rumor.is_some_and(|rumor| quest.is_none() || rumor.quest == quest)
}
