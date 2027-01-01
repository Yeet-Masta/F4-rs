//! What a save has that belongs to no form.

use f4_formats::Result;

use crate::{Reader, Writer};

/// A part of the game's state that has a place of its own in a save.
///
/// The values are the numbers that files have. A save has all of these parts, in this order. The original also knows
/// 104, 107, 108 (which was for animations) and 112, but never writes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u32)]
pub enum Part {
    /// What the player did so far, in numbers.
    Statistics = 0,
    /// Where the player is.
    PlayerLocation = 1,
    /// Which cells are loaded.
    Cells = 2,
    /// The values of globals.
    Globals = 3,
    /// Forms that the game made, such as weapons with mods.
    CreatedObjects = 4,
    /// Changes of the whole picture that are going on.
    ScreenEffects = 5,
    /// The sky and the weather.
    Weather = 6,
    /// What sounds.
    Audio = 7,
    /// The cells for what is in the sky of each world.
    SkyCells = 8,
    /// What scripts forbid the player to do.
    InputLayers = 9,
    /// Which quests start when something happens.
    StoryTeller = 10,
    /// Changes of forms that are not loaded.
    UnloadedForms = 11,
    /// What actors do, by how closely the game looks at them.
    Processes = 100,
    /// Who fights whom.
    Combat = 101,
    /// What menus remember.
    Interface = 102,
    /// Who is to blame for what.
    ActorCauses = 103,
    /// What all locations share.
    Locations = 105,
    /// What all quests share.
    Quests = 106,
    /// What the player's hands and feet do.
    PlayerControls = 109,
    /// What happened and waits for the [story teller](Self::StoryTeller).
    StoryEvents = 110,
    /// What the player knows about ingredients.
    Ingredients = 111,
    /// The conversation with the player.
    Dialogue = 113,
    /// Who takes the empty places of scenes.
    SceneFillers = 114,
    /// Where groups of people stand.
    Formations = 115,
    /// What people hold during an animation.
    AnimationObjects = 116,
    /// What is on the radio.
    Radio = 117,
    /// Effects that end by themselves.
    TemporaryEffects = 1000,
    /// The script machine with everything that runs in it.
    Scripts = 1001,
    /// How [objects of animations](Self::AnimationObjects) are moving.
    AnimationObjectPoses = 1002,
    /// V.A.T.S.
    Vats = 1003,
    /// Animations of several people that belong together.
    PairedAnimations = 1004,
    /// What the main loop itself remembers.
    MainLoop = 1005,
    /// Which lines were spoken.
    SpokenLines = 1006,
    /// Explosions that go on.
    Explosions = 1007,
}

/// When a [`Part`] is loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// Before forms.
    First,
    /// After forms went back to their records, and before their changes are loaded.
    Second,
    /// After everything else.
    Third,
}

impl Part {
    /// All parts, in the order of their numbers, which is that of the file.
    pub const ALL: [Self; 34] = [
        Self::Statistics,
        Self::PlayerLocation,
        Self::Cells,
        Self::Globals,
        Self::CreatedObjects,
        Self::ScreenEffects,
        Self::Weather,
        Self::Audio,
        Self::SkyCells,
        Self::InputLayers,
        Self::StoryTeller,
        Self::UnloadedForms,
        Self::Processes,
        Self::Combat,
        Self::Interface,
        Self::ActorCauses,
        Self::Locations,
        Self::Quests,
        Self::PlayerControls,
        Self::StoryEvents,
        Self::Ingredients,
        Self::Dialogue,
        Self::SceneFillers,
        Self::Formations,
        Self::AnimationObjects,
        Self::Radio,
        Self::TemporaryEffects,
        Self::Scripts,
        Self::AnimationObjectPoses,
        Self::Vats,
        Self::PairedAnimations,
        Self::MainLoop,
        Self::SpokenLines,
        Self::Explosions,
    ];

    /// The number that files have for it.
    pub const fn number(self) -> u32 {
        self as u32
    }

    /// The part with a number, if the game knows it.
    pub fn from_number(number: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.number() == number)
    }

    /// When it is loaded.
    pub const fn group(self) -> Group {
        match self.number() {
            0..100 => Group::First,
            100..1000 => Group::Second,
            _ => Group::Third,
        }
    }
}

/// Something that gives one or more [parts](Part) to a save.
///
/// A new kind of thing in a save needs a variant of [`Part`]. What mods save stands in a file of its own.
pub trait Saved {
    /// The parts that it writes.
    fn parts(&self) -> &'static [Part];

    /// Writes one of its [parts](Self::parts).
    fn save(&self, part: Part, writer: &mut Writer<'_>);

    /// Takes over one of its [parts](Self::parts), after it was [reverted](Self::revert).
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load(&mut self, part: Part, reader: &mut Reader<'_>) -> Result<()>;

    /// Goes back to how a new game begins.
    fn revert(&mut self);
}

#[cfg(test)]
mod tests {
    use super::{Group, Part};

    #[test]
    fn numbers_lead_back_to_their_parts() {
        for part in Part::ALL {
            assert_eq!(Part::from_number(part.number()), Some(part));
        }
        assert!(Part::ALL.is_sorted());
        // What the original knows but never writes.
        assert_eq!([104, 107, 108, 112].map(Part::from_number), [None; 4]);
    }

    #[test]
    fn scripts_load_last() {
        assert_eq!(Part::CreatedObjects.group(), Group::First);
        assert_eq!(Part::Processes.group(), Group::Second);
        assert_eq!(Part::Scripts.group(), Group::Third);
    }
}
