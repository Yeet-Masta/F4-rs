//! Which topic an action of a scene is about.

use f4_forms::{
    Link,
    answer::Answer,
    dialogue::Topic,
    scene::{Action, ActionKind, Conversation, Line, Scene},
};

use crate::dialogue::{Chooser, Circumstances, Labels, Occasion, Quests, Talk};

/// What the player chooses to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Choice {
    /// Yes, or something friendly.
    Yes,
    /// No, or something unfriendly.
    No,
    /// Neither of both.
    Neither,
    /// A question.
    Question,
}

impl Choice {
    /// All choices, in the order of the records.
    pub const ALL: [Self; 4] = [Self::Yes, Self::No, Self::Neither, Self::Question];
}

/// Whether a scene has an action about a topic.
pub fn speaks_about(scene: &Scene, topic: Link<Topic>) -> bool {
    scene.actions.iter().flat_map(|action| lines(&action.kind)).any(|line| line.topic == Some(topic))
}

/// All that can be said in an action.
fn lines(kind: &ActionKind) -> Vec<Line> {
    match kind {
        ActionKind::Speech(speech) => vec![speech.line],
        ActionKind::Radio(radio) => vec![radio.line],
        ActionKind::PlayerChoice { player, replies, .. } => [player.lines, *replies].concat(),
        ActionKind::Replies(conversation) => conversation.lines.to_vec(),
        ActionKind::Packages(_) | ActionKind::Timer(_) | ActionKind::StartScenes { .. } => Vec::new(),
    }
}

/// What somebody says in an action.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speaks {
    /// The topic and the label of the occasion.
    line: Line,
    /// Whether all quests are asked for something on the occasion, instead of taking the topic.
    asks_quests: bool,
    /// Whether rumors can be told again when there is no new one.
    repeats_rumors: bool,
}

impl Speaks {
    /// What the actor says, without regard to the player. Other actions have nothing of the kind.
    pub fn alone(action: &Action) -> Option<Self> {
        const ASKS_QUESTS: u32 = 0x400;

        let line = match &action.kind {
            ActionKind::Speech(speech) => speech.line,
            ActionKind::Radio(radio) => radio.line,
            ActionKind::PlayerChoice { .. }
            | ActionKind::Replies(_)
            | ActionKind::Packages(_)
            | ActionKind::Timer(_)
            | ActionKind::StartScenes { .. } => return None,
        };
        Some(Self { line, asks_quests: action.flags & ASKS_QUESTS != 0, repeats_rumors: false })
    }

    /// What the player says if they choose this.
    pub fn player(action: &Action, choice: Choice) -> Option<Self> {
        let ActionKind::PlayerChoice { player, .. } = &action.kind else { return None };
        Some(Self::choice(action, player, choice, true))
    }

    /// What the actor says after the player has chosen this.
    pub fn reply(action: &Action, choice: Choice) -> Option<Self> {
        const ASKS_QUESTS: [u32; 4] = [0x800_0000, 0x1000_0000, 0x2000_0000, 0x4000_0000];

        match &action.kind {
            ActionKind::PlayerChoice { replies, .. } => Some(Self {
                line: replies[choice as usize],
                asks_quests: action.flags & ASKS_QUESTS[choice as usize] != 0,
                repeats_rumors: true,
            }),
            ActionKind::Replies(conversation) => Some(Self::choice(action, conversation, choice, false)),
            ActionKind::Speech(_)
            | ActionKind::Radio(_)
            | ActionKind::Packages(_)
            | ActionKind::Timer(_)
            | ActionKind::StartScenes { .. } => None,
        }
    }

    fn choice(action: &Action, conversation: &Conversation, choice: Choice, repeats_rumors: bool) -> Self {
        const ASKS_QUESTS: [u32; 4] = [0x80, 0x100, 0x200, 0x800];

        let asks_quests = action.flags & ASKS_QUESTS[choice as usize] != 0;
        Self { line: conversation.lines[choice as usize], asks_quests, repeats_rumors }
    }

    /// Whether all quests are asked for something on an occasion.
    pub(super) fn asks_quests(&self) -> bool {
        self.asks_quests
    }

    /// The topic, unless the occasion decides over that.
    pub(super) fn topic(&self) -> Option<Link<Topic>> {
        self.line.topic.filter(|_| !self.asks_quests)
    }

    /// Chooses the answer.
    pub fn answer<C: Circumstances>(
        &self,
        chooser: &mut Chooser<'_, C>,
        labels: &Labels,
        quests: Quests<'_>,
        talk: Talk,
    ) -> Option<Link<Answer>> {
        if !self.asks_quests {
            return chooser.answer(self.line.topic?, talk);
        }
        let occasion = self.line.occasion.map_or(Occasion::RUMOR, |label| labels.occasion(label));
        let answer = chooser.answer_on(occasion, quests, talk);
        if answer.is_none() && self.repeats_rumors && self.line.occasion.is_none() {
            chooser.memory.forget_rumors();
            return chooser.answer_on(occasion, quests, talk);
        }
        answer
    }
}
