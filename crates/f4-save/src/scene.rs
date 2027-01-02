//! What changed about scenes, in which several people do something together.

use bitflags::bitflags;
use f4_forms::FormId;

use crate::{
    Reader, Writer,
    fields::{Field, LongList, Result, fields, read_part, write_part},
    reference::FormFlags,
};

bitflags! {
    /// What can change about a scene. All is saved each time.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct SceneChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// It plays.
        const PLAYS = 1 << 31;

        const _ = !0;
    }
}

/// What a save says about a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct ChangedScene {
    /// The flags of the form, if [`SceneChanges::FORM_FLAGS`] is set.
    pub form_flags: Option<FormFlags>,
    /// The rest, which is always there.
    pub progress: SceneProgress,
}

impl ChangedScene {
    pub(crate) fn read(changes: SceneChanges, reader: &mut Reader<'_>) -> Result<Self> {
        let form_flags = read_part(reader, changes.contains(SceneChanges::FORM_FLAGS))?;
        Ok(Self { form_flags, progress: Field::read(reader)? })
    }

    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        write_part(&self.form_flags, writer);
        self.progress.write(writer);
    }
}

fields! {
    /// How far a scene is.
    pub struct SceneProgress {
        /// The phase that it is in, or `FFFFFFFF`.
        pub phase: u32,
        /// What its people do, in the order of its record.
        pub actions: LongList<Action>,
        /// Its phases, in the order of its record.
        pub phases: LongList<Phase>,
        /// What the running game notes about it. The bits are not known yet.
        pub flags: u32,
        /// The number of the alias of who speaks.
        pub speaker: u32,
        /// What it is about.
        pub target: FormId,
        /// Whether people do not turn to what they look at.
        pub stays_turned: bool,
    }

    /// A phase of a scene.
    pub struct Phase {
        /// Whether its end was reached.
        pub is_end_reached: bool,
        /// Whether the script at its end ran.
        pub is_script_done: bool,
        /// Whether the scene is in it.
        pub is_active: bool,
    }

    /// Somebody says something.
    pub struct Dialogue {
        /// How long it is until they say it again, in seconds.
        pub loop_timer: f32,
        /// The number of what it forbids the player to do, in [`Part::InputLayers`](crate::Part::InputLayers), or
        /// `FFFFFFFF`.
        pub input_layer: u32,
    }

    /// Another scene is started.
    pub struct StartScene {
        /// The other one.
        pub scene: FormId,
        /// The phase with which it begins.
        pub phase: u16,
        /// Whether it ends with a greeting.
        pub ends_with_greeting: bool,
    }

    /// Something on the radio.
    pub struct RadioAction {
        /// What is heard.
        pub sound: FormId,
        /// How long it takes, in seconds.
        pub length: f32,
        /// Whether it ended.
        pub is_done: bool,
        /// The number of the running sound.
        pub playing: u32,
        /// What is being said.
        pub topic: FormId,
    }
}

/// An action of a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    /// What it is, and how far.
    pub kind: ActionKind,
    /// Whether it goes on.
    pub is_active: bool,
    /// Whether it ended.
    pub is_done: bool,
}

/// What kind of action it is, with what a save has of it.
#[derive(Clone, Debug, PartialEq)]
pub enum ActionKind {
    /// Somebody says something.
    Dialogue(Dialogue),
    /// Somebody follows packages. The number says which one of them.
    Packages(u32),
    /// A timer.
    Timer(Timer),
    /// The player can choose what to say, in the topic.
    PlayerDialogue(FormId),
    /// Another scene is started.
    StartScene(StartScene),
    /// Somebody answers the player.
    Answer,
    /// Something on the radio.
    Radio(RadioAction),
}

/// A timer in a scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timer {
    /// How long it went on, in seconds.
    pub elapsed: f32,
    /// Whether its end was reached.
    pub is_end_reached: bool,
    /// Whether the script at its end ran.
    pub is_script_done: bool,
    /// How long it goes on, in seconds. The game chooses it when the action begins.
    pub length: f32,
}

impl Field for Action {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let kind = match reader.read::<u32>()? {
            0 => ActionKind::Dialogue(Field::read(reader)?),
            1 => ActionKind::Packages(Field::read(reader)?),
            2 => ActionKind::Timer(Timer {
                elapsed: Field::read(reader)?,
                is_end_reached: Field::read(reader)?,
                is_script_done: Field::read(reader)?,
                // It stands at the end of the action.
                length: 0.0,
            }),
            3 => ActionKind::PlayerDialogue(Field::read(reader)?),
            4 => ActionKind::StartScene(Field::read(reader)?),
            5 => ActionKind::Answer,
            6 => ActionKind::Radio(Field::read(reader)?),
            kind => return Err(reader.invalid(format!("an action of the kind {kind} in a scene")).into()),
        };
        let mut this = Self { kind, is_active: Field::read(reader)?, is_done: Field::read(reader)? };
        if let ActionKind::Timer(timer) = &mut this.kind {
            timer.length = Field::read(reader)?;
        }
        Ok(this)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let number: u32 = match self.kind {
            ActionKind::Dialogue(_) => 0,
            ActionKind::Packages(_) => 1,
            ActionKind::Timer(_) => 2,
            ActionKind::PlayerDialogue(_) => 3,
            ActionKind::StartScene(_) => 4,
            ActionKind::Answer => 5,
            ActionKind::Radio(_) => 6,
        };
        number.write(writer);
        match &self.kind {
            ActionKind::Dialogue(dialogue) => dialogue.write(writer),
            ActionKind::Packages(package) => package.write(writer),
            ActionKind::Timer(timer) => {
                timer.elapsed.write(writer);
                timer.is_end_reached.write(writer);
                timer.is_script_done.write(writer);
            }
            ActionKind::PlayerDialogue(topic) => topic.write(writer),
            ActionKind::StartScene(scene) => scene.write(writer),
            ActionKind::Answer => {}
            ActionKind::Radio(radio) => radio.write(writer),
        }
        self.is_active.write(writer);
        self.is_done.write(writer);
        if let ActionKind::Timer(timer) = &self.kind {
            timer.length.write(writer);
        }
    }
}
