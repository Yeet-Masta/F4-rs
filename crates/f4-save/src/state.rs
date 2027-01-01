//! What is in each part of a save that belongs to no form.

use f4_formats::Result;
use f4_forms::FormId;

use crate::{
    Part, Reader, Writer,
    cell::{LoadedCells, PlayerPlace, SkyCell},
    fields::Field,
    item::CreatedMagic,
    location::SharedLocations,
    people::{ActorCauses, AnimationObjects, Explosions, Formations, PairedAnimations, SceneFillers},
    player::{
        Conversation, Globals, InputLayers, Interface, KnownIngredients, KnownStations, PlayerControls, SlowTime,
        SpokenLines, Statistics,
    },
    quest::{SharedQuests, StoryEvents, StoryTeller},
    reference::check_layout,
    sky::{Audio, ScreenEffects, Weather},
};

/// Declares what each part has in it. Those without a type are kept as bytes.
macro_rules! parts {
    ($($(#[$about:meta])* $name:ident $(($type:ty))?,)*) => {
        /// What is in a part of a save. Each variant is that of the same [`Part`].
        ///
        /// Some are not known yet. They are kept as bytes, in which forms are named by their places in the save's
        /// [list](crate::FormNumbers).
        #[derive(Clone, Debug, PartialEq)]
        pub enum PartContents {
            $($(#[$about])* $name(parts!(@type $($type)?)),)*
        }

        impl PartContents {
            /// The part whose contents these are.
            pub const fn part(&self) -> Part {
                match self {
                    $(Self::$name(_) => Part::$name,)*
                }
            }

            /// Reads all contents of a part. Its layout has the version of the whole save.
            ///
            /// # Errors
            ///
            /// If the data is broken, or older than [`OLDEST_LAYOUT`](crate::reference::OLDEST_LAYOUT).
            pub fn read(part: Part, mut reader: Reader<'_>) -> Result<Self> {
                check_layout(&reader)?;
                let contents = match part {
                    $(Part::$name => Self::$name(parts!(@read reader $($type)?)),)*
                };
                reader.finish()?;
                Ok(contents)
            }

            /// Writes it.
            pub fn write(&self, writer: &mut Writer<'_>) {
                match self {
                    $(Self::$name(contents) => parts!(@write contents writer $($type)?),)*
                }
            }
        }
    };
    (@type) => { Vec<u8> };
    (@type $type:ty) => { $type };
    (@read $reader:ident) => { $reader.rest().to_vec() };
    (@read $reader:ident $type:ty) => { <$type as Field>::read(&mut $reader)? };
    (@write $contents:ident $writer:ident) => { $writer.bytes($contents) };
    (@write $contents:ident $writer:ident $type:ty) => { Field::write($contents, $writer) };
}

parts! {
    /// What the player did so far, in numbers.
    Statistics(Statistics),
    /// Where the player is.
    PlayerLocation(PlayerPlace),
    /// Which cells are loaded.
    Cells(LoadedCells),
    /// The values of globals.
    Globals(Globals),
    /// Magic that the game made.
    CreatedObjects(CreatedMagic),
    /// Changes of the whole picture that are going on.
    ScreenEffects(ScreenEffects),
    /// The sky and the weather.
    Weather(Box<Weather>),
    /// What sounds.
    Audio(Audio),
    /// The cells for what is in the sky of each world.
    SkyCells(Vec<SkyCell>),
    /// What scripts forbid the player to do.
    InputLayers(InputLayers),
    /// Which quests start when something happens.
    StoryTeller(Box<StoryTeller>),
    /// Forms that the game made and that are not loaded, so that nothing else gets their numbers.
    UnloadedForms(Vec<FormId>),
    /// What actors do. It belongs to what they think, and is not known yet.
    Processes,
    /// Who fights whom. It belongs to what actors think, and is not known yet.
    Combat,
    /// What menus remember.
    Interface(Box<Interface>),
    /// Who is to blame for what.
    ActorCauses(ActorCauses),
    /// What all locations share.
    Locations(SharedLocations),
    /// What all quests share.
    Quests(SharedQuests),
    /// What the player's hands and feet do.
    PlayerControls(PlayerControls),
    /// What happened and waits for the story teller.
    StoryEvents(StoryEvents),
    /// What the player knows about ingredients.
    Ingredients(KnownIngredients),
    /// The conversation with the player.
    Dialogue(Conversation),
    /// Who takes the empty places of scenes.
    SceneFillers(SceneFillers),
    /// Where groups of people stand.
    Formations(Formations),
    /// What people hold during an animation.
    AnimationObjects(AnimationObjects),
    /// What is on the radio.
    Radio(KnownStations),
    /// Effects that end by themselves, such as bullet holes. They have parts of meshes and states of animations in them,
    /// which are not known yet.
    TemporaryEffects,
    /// The script machine with everything that runs in it. It is not known yet.
    Scripts,
    /// How objects of animations are moving. It has states of animations in it, which are not known yet.
    AnimationObjectPoses,
    /// V.A.T.S.
    Vats(SlowTime),
    /// Animations of several people that belong together.
    PairedAnimations(PairedAnimations),
    /// What the main loop itself remembers, which is nothing.
    MainLoop(()),
    /// Which lines were spoken.
    SpokenLines(SpokenLines),
    /// Explosions that go on.
    Explosions(Explosions),
}
