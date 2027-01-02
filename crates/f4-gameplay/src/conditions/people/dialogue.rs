//! Questions about who talks with whom.

use f4_ai::conditions::{ParameterKind::Reference, Question};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, actor, one, reference, subject};

/// What these questions have to know.
pub trait Dialogue: Player {
    /// The scene that somebody or something takes part in.
    fn conversation(&self, whose: ReferenceKey) -> Option<Conversation>;

    /// Whether somebody has ever talked to the player.
    fn has_talked_to_player(&self, actor: ActorKey) -> bool;

    /// Whether somebody talks with the player now.
    fn talks_to_player(&self, actor: ActorKey) -> bool;

    /// Who or what speaks in the menu in which the player chooses what to say.
    fn speaker_in_menu(&self) -> Option<ReferenceKey>;

    /// Whether something is an activator that talks, such as an intercom.
    fn is_talking_activator(&self, reference: ReferenceKey) -> bool;

    /// Who speaks out of an activator that talks.
    fn voice_of_activator(&self, reference: ReferenceKey) -> Option<ReferenceKey>;

    /// Whether somebody greets somebody.
    fn is_greeting(&self, actor: ActorKey) -> bool;

    /// To whom somebody speaks.
    fn speaks_to(&self, actor: ActorKey) -> Option<ReferenceKey>;

    /// Which of the four answers the player chose last, as a number of the game.
    fn players_answer(&self) -> i32;

    /// How far two references are from each other, in game units.
    fn distance(&self, one: ReferenceKey, other: ReferenceKey) -> f32;
}

/// What goes on in a scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Conversation {
    /// Who spoke last.
    pub speaker: Option<ReferenceKey>,
    /// To whom they spoke.
    pub listener: Option<ReferenceKey>,
    /// Whether the player walked away from it.
    pub has_player_left: bool,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Dialogue>(id: u16) -> Option<Function<W>> {
    Some(match id {
        50 => Function::<W>::whether_asked("GetTalkedToPC", has_talked_to_player),
        123 => Function::<W>::whether("IsGreetingPlayer", |world, actor| {
            world.is_greeting(actor) && world.speaks_to(actor) == Some(world.player().into())
        }),
        172 => Function::<W>::whether_asked("GetTalkedToPCParam", has_talked_to_player)
            .with(one(Reference))
            .without_subject(),
        231 => {
            Function::<W>::asked("GetPlayerDialogueInput", |world, _| world.players_answer() as f32).without_subject()
        }
        249 => Function::<W>::whether_asked("IsInDialogueWithPlayer", is_in_dialogue_with_player),
        370 => Function::<W>::whether_asked("IsTalkingActivatorActor", is_voice_of_activator).with(one(Reference)),
        728 => Function::<W>::whether_asked("GetPlayerWalkAwayFromDialogueScene", |world, _| {
            world.conversation(world.player().into()).is_some_and(|conversation| conversation.has_player_left)
        })
        .without_subject(),
        778 => Function::<W>::whether_asked("IsPlayerInConversation", is_player_in_conversation),
        780 => Function::<W>::whether_asked("IsMyDialogueTargetPlayer", |world, question| {
            listener(world, question) == Some(world.player().into())
        }),
        781 => Function::<W>::whether_asked("IsMyDialogueTargetActor", |world, question| {
            listener(world, question).is_some_and(|listener| world.actor(listener).is_some())
        }),
        782 => Function::<W>::asked("GetMyDialogueTargetDistance", |world, question| {
            question
                .subject
                .zip(listener(world, question))
                .map_or(0.0, |(whose, listener)| world.distance(whose, listener))
        }),
        _ => return None,
    })
}

/// The one in the parameter only counts if the question is about nobody.
fn has_talked_to_player(world: &impl Dialogue, question: &Question<'_>) -> bool {
    let actor = if question.subject.is_some() { subject(world, question) } else { actor(world, question, 0) };
    actor.is_some_and(|actor| world.has_talked_to_player(actor))
}

fn is_in_dialogue_with_player(world: &impl Dialogue, question: &Question<'_>) -> bool {
    let Some(whose) = question.subject else { return false };
    match world.actor(whose) {
        Some(actor) => world.talks_to_player(actor),
        None => world.is_talking_activator(whose) && world.speaker_in_menu() == Some(whose),
    }
}

/// Also true if nobody speaks out of it, and the condition names nobody.
fn is_voice_of_activator(world: &impl Dialogue, question: &Question<'_>) -> bool {
    question.subject.is_some_and(|activator| {
        world.is_talking_activator(activator) && world.voice_of_activator(activator) == reference(question, 0)
    })
}

/// To whom somebody spoke last in the scene that the question is about.
fn listener(world: &impl Dialogue, question: &Question<'_>) -> Option<ReferenceKey> {
    world.conversation(question.subject?)?.listener
}

fn is_player_in_conversation(world: &impl Dialogue, question: &Question<'_>) -> bool {
    let player = world.player().into();
    question
        .subject
        .and_then(|whose| world.conversation(whose))
        .and_then(|conversation| conversation.speaker.zip(conversation.listener))
        .is_some_and(|(speaker, listener)| speaker == player || listener == player)
}
