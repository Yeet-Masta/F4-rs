//! What changed about quests, and how the game chooses which one starts.

use bitflags::bitflags;
use f4_forms::FormId;

use crate::{
    Reader, Writer,
    fields::{Field, LongList, Result, fields, read_part, write_part},
    form::changed,
    reference::FormFlags,
};

bitflags! {
    /// What can change about a quest.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct QuestChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// Its own flags.
        const FLAGS = 1 << 1;
        /// How long its scripts wait.
        const DELAY = 1 << 2;
        /// Whether it ran before.
        const RAN = 1 << 26;
        /// What stands for the placeholders in its texts.
        const TEXTS = 1 << 27;
        /// What fills its aliases.
        const ALIASES = 1 << 28;
        /// Its objectives.
        const OBJECTIVES = 1 << 29;
        /// Its script. Nothing is saved for it, as scripts are saved together.
        const SCRIPT = 1 << 30;
        /// Its stages.
        const STAGES = 1 << 31;

        const _ = !0;
    }

    /// What can change about quests of which one is started when something happens. All is saved each time.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct QuestNodeChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// When its quests ran last.
        const RUNS = 1 << 31;

        const _ = !0;
    }
}

changed! {
    /// What a save says about a quest. Each part is there if its bit is, see [`QuestChanges`].
    pub struct ChangedQuest if QuestChanges {
        /// The flags of the form.
        pub form_flags: FormFlags => FORM_FLAGS,
        /// Its own flags: those of its record, and some that only the running game has, such as whether it runs.
        pub flags: u16 => FLAGS,
        /// How long its scripts wait, in seconds.
        pub delay: f32 => DELAY,
        /// Stages that it was in. The highest one that is done is the current one.
        pub stages: Vec<Stage> => STAGES,
        /// Its objectives, without those that are still hidden.
        pub objectives: Vec<Objective> => OBJECTIVES,
        /// What fills its aliases.
        pub aliases: Aliases => ALIASES,
        /// What stands for the placeholders in its texts.
        pub texts: Texts => TEXTS,
        /// Whether it ran before.
        pub ran: bool => RAN,
    }
}

fields! {
    /// A stage of a quest.
    pub struct Stage {
        /// Its number in the quest.
        pub number: u16,
        /// Whether it is done.
        pub is_done: bool,
    }

    /// An objective of a quest.
    pub struct Objective {
        /// Its number in the quest.
        pub number: u32,
        /// How the player is doing. Its numbers are those of [`ObjectiveState`].
        pub state: ObjectiveState,
    }

    /// What fills the aliases of a quest.
    pub struct Aliases {
        /// Whether the quest still had to start when the game was saved.
        pub is_starting: bool,
        /// References. An alias for many has one entry for each.
        pub references: LongList<FilledAlias>,
        /// Locations.
        pub locations: LongList<LocationAlias>,
        /// What happened that started the quest.
        pub event: Option<StoryEvent>,
    }

    /// An alias with a reference in it.
    pub struct FilledAlias {
        /// The number of the alias in the quest.
        pub alias: u32,
        /// What is in it.
        pub reference: AliasReference,
    }

    /// A reference that the game made for an alias, and that is not in the world yet.
    pub struct CreatedForAlias {
        /// Its number.
        pub reference: FormId,
        /// What it is a reference of.
        pub base: FormId,
        /// The location that it belongs to.
        pub location: FormId,
        /// The location in which it began.
        pub original_location: FormId,
        /// What kind of reference it is in the location.
        pub location_type: FormId,
    }

    /// An alias with a location in it.
    pub struct LocationAlias {
        /// The number of the alias in the quest.
        pub alias: u32,
        /// The location.
        pub location: FormId,
    }

    /// What stands for the placeholders in the texts of a quest. They stay the same for texts that were shown, so there
    /// can be more than one set.
    pub struct Texts {
        /// The number of the newest set.
        pub newest: u32,
        /// All sets.
        pub sets: Vec<TextSet>,
    }

    /// What stands for the placeholders at some time.
    pub struct TextSet {
        /// Its number.
        pub number: u32,
        /// The names for aliases.
        pub names: Vec<AliasName>,
        /// The values of globals.
        pub values: Vec<GlobalValue>,
        /// The stage of the quest whose text the journal shows.
        pub journal_stage: u16,
        /// Which of its texts it is.
        pub journal_text: u8,
    }

    /// What an alias is called in texts.
    pub struct AliasName {
        /// The number of the alias in the quest.
        pub alias: u32,
        /// The form that has the name.
        pub named_after: FormId,
    }

    /// The value of a global.
    pub struct GlobalValue {
        /// The global.
        pub global: FormId,
        /// Its value.
        pub value: f32,
    }

    /// Something that happened, and can start a quest.
    pub struct StoryEvent {
        /// Its number.
        pub number: u32,
        /// What kind of event it is: the four letters that its node has in plugins.
        pub kind: [u8; 4],
        /// More about it. What each one means depends on the kind.
        pub details: LongList<StoryDetail>,
    }

    /// Which quests start when something happens ([`Part::StoryTeller`](crate::Part::StoryTeller)).
    pub struct StoryTeller {
        /// What happened and has to be looked at right now.
        pub urgent: LongList<StoryEvent>,
        /// What happened and can wait.
        pub waiting: LongList<StoryEvent>,
        /// Quests that are about to start.
        pub starting: LongList<FormId>,
        /// Quests that run.
        pub running: LongList<FormId>,
        /// Quests that are about to stop.
        pub stopping: LongList<FormId>,
        /// Stages that have to wait until their quest has started.
        pub stages: Vec<WaitingStages>,
        /// Whether the quests that run from the start were started.
        pub is_begun: bool,
    }

    /// Stages that wait until their quest has started.
    pub struct WaitingStages {
        /// The quest.
        pub quest: FormId,
        /// The stages.
        pub stages: Vec<WaitingStage>,
    }

    /// A stage that waits.
    pub struct WaitingStage {
        /// Its number in the quest.
        pub stage: u32,
        /// Which of its texts and scripts it is.
        pub item: u32,
    }

    /// What happened and waits for the story teller ([`Part::StoryEvents`](crate::Part::StoryEvents)).
    pub struct StoryEvents {
        /// The number of the next one.
        pub next: u32,
        /// What happened.
        pub events: Vec<StoryEvent>,
    }

    /// What all quests share ([`Part::Quests`](crate::Part::Quests)).
    pub struct SharedQuests {
        /// What quests reserve, so that no other one takes it.
        pub reserved: Vec<Reserved>,
        /// Whether a scene plays that was chosen at random.
        pub is_random_scene_playing: bool,
        /// Until another one may be chosen, in seconds.
        pub random_scene_timer: f32,
    }

    /// Something that quests reserve.
    pub struct Reserved {
        /// What it is.
        pub form: FormId,
        /// How many quests do.
        pub count: u32,
    }
}

/// How the player is doing with an objective.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ObjectiveState {
    /// It is still hidden.
    Hidden = 0,
    /// It is shown.
    Shown = 1,
    /// It is completed, and was never shown.
    Completed = 2,
    /// It is completed, and was shown.
    ShownCompleted = 3,
    /// The player failed, and it was never shown.
    Failed = 4,
    /// The player failed, and it was shown.
    ShownFailed = 5,
}

impl ObjectiveState {
    const ALL: [Self; 6] =
        [Self::Hidden, Self::Shown, Self::Completed, Self::ShownCompleted, Self::Failed, Self::ShownFailed];
}

impl Field for ObjectiveState {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let number: u32 = Field::read(reader)?;
        let state = Self::ALL.into_iter().find(|&state| state as u32 == number);
        state.ok_or_else(|| reader.invalid(format!("an objective in state {number}")).into())
    }

    fn write(&self, writer: &mut Writer<'_>) {
        (*self as u32).write(writer);
    }
}

/// What is in an alias.
#[derive(Clone, Debug, PartialEq)]
pub enum AliasReference {
    /// A reference of the world.
    InWorld(FormId),
    /// One that is not in the world yet.
    Created(CreatedForAlias),
}

impl Field for AliasReference {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        if Field::read(reader)? {
            Field::read(reader).map(Self::Created)
        } else {
            Field::read(reader).map(Self::InWorld)
        }
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::InWorld(reference) => {
                false.write(writer);
                reference.write(writer);
            }
            Self::Created(created) => {
                true.write(writer);
                created.write(writer);
            }
        }
    }
}

/// More about something that happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StoryDetail {
    /// A reference, such as who did it.
    Reference(FormId),
    /// Any other form.
    Form(FormId),
    /// A location.
    Location(FormId),
    /// A number.
    Value(u32),
    /// A keyword.
    Keyword(FormId),
    /// Nothing.
    None,
}

impl Field for StoryDetail {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        match reader.read::<u32>()? {
            0 => Field::read(reader).map(Self::Reference),
            1 => Field::read(reader).map(Self::Form),
            2 => Field::read(reader).map(Self::Location),
            3 => Field::read(reader).map(Self::Value),
            4 => Field::read(reader).map(Self::Keyword),
            5 => Ok(Self::None),
            kind => Err(reader.invalid(format!("a detail of the kind {kind} about an event")).into()),
        }
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let (kind, form) = match *self {
            Self::Reference(form) => (0, form),
            Self::Form(form) => (1, form),
            Self::Location(form) => (2, form),
            Self::Value(value) => {
                3u32.write(writer);
                return value.write(writer);
            }
            Self::Keyword(form) => (4, form),
            Self::None => return 5u32.write(writer),
        };
        u32::write(&kind, writer);
        form.write(writer);
    }
}

/// What a save says about quests of which one is started when something happens.
#[derive(Clone, Debug, PartialEq)]
pub struct QuestNode {
    /// The flags of the form, if [`QuestNodeChanges::FORM_FLAGS`] is set.
    pub form_flags: Option<FormFlags>,
    /// For each of its quests in their order, when it ran last, in days of the game. It is always there.
    pub last_runs: LongList<f32>,
}

impl QuestNode {
    pub(crate) fn read(changes: QuestNodeChanges, reader: &mut Reader<'_>) -> Result<Self> {
        let form_flags = read_part(reader, changes.contains(QuestNodeChanges::FORM_FLAGS))?;
        Ok(Self { form_flags, last_runs: Field::read(reader)? })
    }

    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        write_part(&self.form_flags, writer);
        self.last_runs.write(writer);
    }
}
