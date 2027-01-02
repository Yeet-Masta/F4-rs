//! What goes on once a script that an event started is ready.

use f4_formats::Error;
use f4_forms::{FormId, Link, quest::Quest, scene::Scene};
use f4_save::{Reader, Writer};

/// What the game does when the script that belongs to an event is ready.
///
/// Some events run a piece of a script, such as that of a stage of a quest. What sent the event then waits for the
/// script, which can take many frames. This goes along with the script, and is saved with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowUp {
    /// The scene goes on from its begin or its end.
    Scene(Link<Scene>),
    /// An action of the scene is over.
    SceneAction {
        /// The scene.
        scene: Link<Scene>,
        /// The number of the action.
        action: u32,
    },
    /// The scene goes on from the begin or the end of a phase.
    ScenePhase {
        /// The scene.
        scene: Link<Scene>,
        /// The place of the phase, from 0.
        phase: u32,
    },
    /// The entry of a stage is done, which is an [event](super::Event::QuestStageDone) again.
    QuestStage {
        /// The quest.
        quest: Link<Quest>,
        /// The stage.
        stage: u16,
        /// The place of the entry in the stage.
        entry: u8,
    },
    /// The talk goes on. Nothing in the original starts a script with this, but it can read one from a save.
    Line,
    /// The terminal shows what the line of its menu leads to.
    ///
    /// Saves do not have what that is, so after loading the terminal stays as it is.
    TerminalItem,
}

/// What a save has is not a [`FollowUp`].
#[derive(Debug, thiserror::Error)]
pub enum BadFollowUp {
    /// The data ends too early, or names a form that is not there.
    #[error(transparent)]
    Data(#[from] Error),
    /// There is nothing of this name.
    #[error("nothing that is called {0:?} can follow a script")]
    Unknown(String),
}

/// What saves call them. Their case does not matter.
mod names {
    pub const SCENE: &str = "SceneResults";
    pub const SCENE_ACTION: &str = "SceneActionResults";
    pub const SCENE_PHASE: &str = "ScenePhaseResults";
    pub const QUEST_STAGE: &str = "QuestStage";
    pub const LINE: &str = "TopicInfo";
    pub const TERMINAL_ITEM: &str = "TerminalRunResults";
}

impl FollowUp {
    fn name(self) -> &'static str {
        match self {
            Self::Scene(_) => names::SCENE,
            Self::SceneAction { .. } => names::SCENE_ACTION,
            Self::ScenePhase { .. } => names::SCENE_PHASE,
            Self::QuestStage { .. } => names::QUEST_STAGE,
            Self::Line => names::LINE,
            Self::TerminalItem => names::TERMINAL_ITEM,
        }
    }

    /// Writes it for a save: its name, and then which one.
    pub fn write(self, writer: &mut Writer<'_>) {
        let name = self.name();
        // None is longer than 18 letters.
        writer.bytes((name.len() as u32).to_le_bytes());
        writer.bytes(name);
        match self {
            Self::Scene(scene) => writer.form(scene.id),
            Self::SceneAction { scene, action: number } | Self::ScenePhase { scene, phase: number } => {
                writer.form(scene.id);
                writer.bytes(number.to_le_bytes());
            }
            Self::QuestStage { quest, stage, entry } => {
                writer.form(quest.id);
                writer.bytes(stage.to_le_bytes());
                writer.bytes([entry]);
            }
            Self::Line | Self::TerminalItem => {}
        }
    }

    /// Reads what [`write`](Self::write) wrote.
    ///
    /// # Errors
    ///
    /// If nothing has the name, or the data is not complete.
    pub fn read(reader: &mut Reader<'_>) -> Result<Self, BadFollowUp> {
        let length: u32 = reader.read()?;
        // What does not fit into memory is longer than the data as well.
        let name = reader.bytes(usize::try_from(length).unwrap_or(usize::MAX))?;
        // The original takes the name for text that ends with a zero.
        let name = name.split(|&letter| letter == 0).next().unwrap_or_default();

        let is = |other: &str| name.eq_ignore_ascii_case(other.as_bytes());
        Ok(if is(names::SCENE) {
            Self::Scene(form(reader)?)
        } else if is(names::SCENE_ACTION) {
            Self::SceneAction { scene: form(reader)?, action: reader.read()? }
        } else if is(names::SCENE_PHASE) {
            Self::ScenePhase { scene: form(reader)?, phase: reader.read()? }
        } else if is(names::QUEST_STAGE) {
            let (quest, stage, [entry]) = (form(reader)?, reader.read()?, reader.read()?);
            Self::QuestStage { quest, stage, entry }
        } else if is(names::LINE) {
            Self::Line
        } else if is(names::TERMINAL_ITEM) {
            Self::TerminalItem
        } else {
            return Err(BadFollowUp::Unknown(String::from_utf8_lossy(name).into_owned()));
        })
    }
}

/// Reads which form is meant. It can be 0, as the scene or quest of a mod that is gone.
fn form<T>(reader: &mut Reader<'_>) -> Result<Link<T>, Error> {
    let id: FormId = reader.form()?;
    Ok(Link::new(id))
}
