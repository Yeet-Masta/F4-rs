//! What the game has promised to scripts: results that somebody waits for, and deeds that are done between two frames.

use f4_forms::FormId;

use super::waiting::LongText;
use crate::{
    Reader, Writer,
    fields::{Field, Result, Text, fields},
};

/// Who wants to know what comes out of a stack.
#[derive(Clone, Debug, PartialEq)]
pub struct Callback {
    /// Who it is.
    pub kind: GameCallback,
    /// How many calls of the stack have to end until then.
    pub waiting_calls: u32,
}

/// Somebody who wants to know a result.
#[derive(Clone, Debug, PartialEq)]
pub enum GameCallback {
    /// The game.
    Event(EventCallback),
    /// Another stack, which waits for it.
    Latent(LatentCallback),
}

fields! {
    /// A stack that waits for the result of another one.
    pub struct LatentCallback {
        /// The stack.
        pub stack: u32,
        /// Whether it gets the result, and not just the news that the other one is finished.
        pub wants_result: bool,
    }
}

impl Callback {
    /// The numbers of the kinds. 0 is nobody.
    const EVENT: u8 = 1;
    const LATENT: u8 = 2;

    /// Nobody is a kind of its own, so this is not an ordinary part that may be missing.
    pub(super) fn read_optional(reader: &mut Reader<'_>) -> Result<Option<Self>> {
        let kind = match reader.read::<u8>()? {
            0 => return Ok(None),
            Self::EVENT => GameCallback::Event(Field::read(reader)?),
            Self::LATENT => GameCallback::Latent(Field::read(reader)?),
            kind => return Err(reader.invalid(format!("a result for somebody of kind {kind}")).into()),
        };
        Ok(Some(Self { kind, waiting_calls: Field::read(reader)? }))
    }

    pub(super) fn write_optional(callback: Option<&Self>, writer: &mut Writer<'_>) {
        let Some(callback) = callback else { return 0_u8.write(writer) };
        match &callback.kind {
            GameCallback::Event(event) => {
                Self::EVENT.write(writer);
                event.write(writer);
            }
            GameCallback::Latent(latent) => {
                Self::LATENT.write(writer);
                latent.write(writer);
            }
        }
        callback.waiting_calls.write(writer);
    }
}

/// What the game does once a script has ended that it has started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventCallback {
    /// A scene has begun or ended.
    Scene(FormId),
    /// An action of a scene is done.
    SceneAction {
        /// The scene.
        scene: FormId,
        /// The number of the action.
        action: u32,
    },
    /// A phase of a scene has begun or ended.
    ScenePhase {
        /// The scene.
        scene: FormId,
        /// The number of the phase.
        phase: u32,
    },
    /// An item of a stage of a quest is done.
    QuestStage {
        /// The quest.
        quest: FormId,
        /// The stage.
        stage: u16,
        /// The number of the item in it.
        item: u8,
    },
    /// Something was said.
    Topic,
    /// A line of a terminal was chosen.
    Terminal,
}

impl EventCallback {
    const SCENE: &[u8] = b"SceneResults";
    const SCENE_ACTION: &[u8] = b"SceneActionResults";
    const SCENE_PHASE: &[u8] = b"ScenePhaseResults";
    const QUEST_STAGE: &[u8] = b"QuestStage";
    const TOPIC: &[u8] = b"TopicInfo";
    const TERMINAL: &[u8] = b"TerminalRunResults";
}

impl Field for EventCallback {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let LongText(name) = Field::read(reader)?;
        Ok(match &*name.0 {
            Self::SCENE => Self::Scene(Field::read(reader)?),
            Self::SCENE_ACTION => Self::SceneAction { scene: Field::read(reader)?, action: Field::read(reader)? },
            Self::SCENE_PHASE => Self::ScenePhase { scene: Field::read(reader)?, phase: Field::read(reader)? },
            Self::QUEST_STAGE => Self::QuestStage {
                quest: Field::read(reader)?,
                stage: Field::read(reader)?,
                item: Field::read(reader)?,
            },
            Self::TOPIC => Self::Topic,
            Self::TERMINAL => Self::Terminal,
            _ => return Err(reader.invalid(format!("a result for {name:?}")).into()),
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let name = match self {
            Self::Scene(_) => Self::SCENE,
            Self::SceneAction { .. } => Self::SCENE_ACTION,
            Self::ScenePhase { .. } => Self::SCENE_PHASE,
            Self::QuestStage { .. } => Self::QUEST_STAGE,
            Self::Topic => Self::TOPIC,
            Self::Terminal => Self::TERMINAL,
        };
        LongText(Text(name.into())).write(writer);
        match *self {
            Self::Scene(scene) => scene.write(writer),
            Self::SceneAction { scene, action: number } | Self::ScenePhase { scene, phase: number } => {
                scene.write(writer);
                number.write(writer);
            }
            Self::QuestStage { quest, stage, item } => {
                quest.write(writer);
                stage.write(writer);
                item.write(writer);
            }
            Self::Topic | Self::Terminal => {}
        }
    }
}

fields! {
    /// What is to be moved: a reference, or something that somebody carries.
    pub struct Movable {
        /// The reference, or who carries it.
        pub reference: FormId,
        /// The number that the item has there, or 0.
        pub item: u16,
    }

    /// Where something is moved to.
    pub struct Destination {
        /// The reference to which it goes.
        pub target: FormId,
        /// How far from it, in game units.
        pub offset: [f32; 3],
        /// How it is turned compared to the target, in radians.
        pub rotation: [f32; 3],
        /// Whether it turns as the target is turned.
        pub matches_rotation: bool,
        /// Whether it goes exactly there, also if it then is in something else.
        pub is_exact: bool,
    }
}

/// Something that a script asked for and that the game does between two frames, when nothing else runs.
#[derive(Clone, Debug, PartialEq)]
pub struct DelayedDeed {
    /// The stack that waits for it.
    pub stack: u32,
    /// What it is.
    pub deed: Deed,
}

impl Field for DelayedDeed {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let number = reader.read()?;
        Ok(Self { stack: Field::read(reader)?, deed: Deed::read_fields(number, reader)? })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.deed.number().write(writer);
        self.stack.write(writer);
        self.deed.write_fields(writer);
    }
}

/// Declares the deeds with their numbers. Fields are stored in the order in which they are written here.
macro_rules! deeds {
    ($($(#[$about:meta])* $name:ident = $number:literal { $($(#[$field_about:meta])* $field:ident: $type:ty,)* })*) => {
        /// What a script asked the game to do.
        #[derive(Clone, Debug, PartialEq)]
        pub enum Deed {
            $($(#[$about])* $name { $($(#[$field_about])* $field: $type,)* },)*
        }

        impl Deed {
            const fn number(&self) -> u8 {
                match self { $(Self::$name { .. } => $number,)* }
            }

            fn read_fields(number: u8, reader: &mut Reader<'_>) -> Result<Self> {
                Ok(match number {
                    $($number => Self::$name { $($field: Field::read(reader)?,)* },)*
                    _ => return Err(reader.invalid(format!("a deed with the number {number}")).into()),
                })
            }

            fn write_fields(&self, writer: &mut Writer<'_>) {
                match self {
                    $(Self::$name { $($field,)* } => { $($field.write(writer);)* })*
                }
            }
        }
    };
}

deeds! {
    /// Moves something to a reference.
    MoveTo = 0 {
        /// What is moved.
        what: Movable,
        /// Where it goes.
        to: Destination,
    }
    /// Moves something to where its plugin has it.
    MoveHome = 1 {
        /// What is moved.
        what: Movable,
    }
    /// Damages an object.
    Damage = 2 {
        /// The object.
        object: FormId,
        /// How much.
        damage: f32,
    }
    /// Lets a reference appear.
    Enable = 3 {
        /// The reference.
        object: FormId,
        /// 1 while it fades in, 2 if the script waits, and 4 while its model is loaded.
        flags: u8,
    }
    /// Lets a reference disappear.
    Disable = 4 {
        /// The reference.
        object: FormId,
        /// 1 while it fades out, 2 if the script waits, and 4 until it is gone.
        flags: u8,
    }
    /// Deletes a reference.
    Delete = 5 {
        /// The reference.
        object: FormId,
    }
    /// Puts something somewhere in its cell.
    SetPosition = 6 {
        /// What is moved.
        what: Movable,
        /// Where it goes, in game units.
        position: [f32; 3],
    }
    /// Turns something.
    SetAngle = 7 {
        /// What is turned.
        what: Movable,
        /// How it stands then, in degrees.
        angles: [f32; 3],
    }
    /// Says how physics moves something.
    SetMotion = 8 {
        /// The reference.
        object: FormId,
        /// The number of the kind of motion.
        motion: u8,
        /// Whether it may begin to move at once.
        may_wake: bool,
    }
    /// Deletes a reference, for a script that does not wait for it.
    DeleteLater = 9 {
        /// The reference.
        object: FormId,
    }
    /// Moves an actor to where its package is done.
    MoveToPackage = 10 {
        /// The actor.
        actor: FormId,
    }
    /// Changes how large something is.
    SetScale = 11 {
        /// The reference.
        object: FormId,
        /// How large it is, compared to its model.
        scale: f32,
    }
    /// Lets somebody drop items.
    DropItem = 12 {
        /// Who drops them.
        owner: FormId,
        /// What is dropped.
        item: FormId,
        /// How many.
        count: u32,
        /// Whether nobody can see it at first.
        is_disabled: bool,
    }
    /// Puts a pile of ash in the place of a body.
    AttachAshPile = 13 {
        /// Whose body it is.
        actor: FormId,
        /// The pile, or 0 for the usual one.
        pile: FormId,
    }
    /// Turns an actor into a ragdoll, or back.
    SetRagdoll = 15 {
        /// The actor.
        actor: FormId,
        /// Whether it becomes one.
        is_added: bool,
    }
    /// Pushes something.
    Push = 16 {
        /// The reference.
        object: FormId,
        /// Where to.
        direction: [f32; 3],
        /// How strongly.
        strength: f32,
    }
    /// Brings a reference back to how its plugin has it.
    Reset = 17 {
        /// The reference.
        object: FormId,
        /// Where it goes, or 0.
        target: FormId,
    }
    /// Sends the player to jail.
    Jail = 18 {
        /// Whose jail it is.
        faction: FormId,
        /// What is done with the player's things and whether time goes by. The bits are not known yet.
        flags: u8,
    }
    /// Gives somebody items.
    AddItem = 19 {
        /// Who gets them.
        container: FormId,
        /// What they are, or who carries them now.
        item: FormId,
        /// The number that the item has there, or 0.
        number: u16,
        /// How many.
        count: u32,
        /// Whether the player is not told.
        is_silent: bool,
    }
    /// Brings an actor back to life.
    Resurrect = 20 {
        /// The actor.
        actor: FormId,
    }
    /// Casts a spell.
    Cast = 21 {
        /// The spell.
        spell: FormId,
        /// Who or what casts it.
        caster: FormId,
        /// At what, or 0.
        target: FormId,
        /// Who is to blame, or 0.
        culprit: FormId,
    }
    /// Reads a scroll.
    CastScroll = 22 {
        /// The scroll.
        scroll: FormId,
        /// Who or what casts it.
        caster: FormId,
        /// At what, or 0.
        target: FormId,
    }
    /// Takes items from somebody.
    RemoveItem = 23 {
        /// Who loses them.
        container: FormId,
        /// Who gets them, or 0.
        receiver: FormId,
        /// What they are.
        item: FormId,
        /// The number that the item has there, or 0.
        number: u16,
        /// How many.
        count: u32,
        /// Whether the player is not told.
        is_silent: bool,
    }
    /// Waits until a reference has its model.
    WaitForModel = 24 {
        /// The reference.
        object: FormId,
        /// Whether it has it.
        is_done: bool,
    }
    /// Shows a video.
    PlayVideo = 25 {
        /// The name of the file.
        name: LongText,
        /// Whether the player can stop it, and what is silent meanwhile. The bits are not known yet.
        flags: u32,
    }
    /// Moves something to the nearest place where one can walk.
    MoveToGround = 26 {
        /// What is moved.
        what: Movable,
    }
    /// Makes something whole again.
    Repair = 27 {
        /// The reference.
        object: FormId,
    }
    /// Waits until a workshop has counted its resources.
    WaitForResources = 28 {
        /// The workshop.
        workshop: FormId,
        /// Whether it has.
        is_done: bool,
    }
    /// Takes components from somebody, also out of scrap.
    RemoveComponent = 29 {
        /// Who loses them.
        container: FormId,
        /// What they are.
        component: FormId,
        /// How many.
        count: u32,
        /// Whether the player is not told.
        is_silent: bool,
    }
    /// Lets somebody drop a certain thing.
    DropReference = 30 {
        /// The reference, or who carries it.
        reference: FormId,
        /// The number that the item has there, or 0.
        number: u16,
        /// Whether the player is not told.
        is_silent: bool,
    }
}
