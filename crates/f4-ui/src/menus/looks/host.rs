//! What the menu for looks needs from the rest of the game.

use f4_forms::{
    Link,
    person::{Looks, Person},
};
use f4_platform::input::layers::Layers;
use glam::Vec3;

use super::{
    Editor, Mode, Redraw,
    gaze::{HeadPlace, Turning},
    repeat::Repeating,
};
use crate::{menu::Action, menus::lock::BarHost, stack::Surroundings};

/// Whom the menu is opened for.
#[derive(Clone, Debug, Default)]
pub struct Opening {
    /// What the player can change.
    pub mode: Mode,
    /// Who it is about. At the beginning of the game, that is a man and a woman, of whom the player becomes one.
    pub people: [Option<Editor>; 2],
    /// Whether the first of them is a woman.
    pub is_female: bool,
}

/// What lies under the cursor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    /// Nothing that can be changed.
    #[default]
    Nothing,
    /// The hair.
    Hair,
    /// The face. The shade is that of the picture with its regions (`sFaceRegionMaskMale` and `sFaceRegionMaskFemale`)
    /// at this point.
    Face(u32),
    /// The eyes.
    Eyes,
}

/// What people do on the screen while the menu is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pose {
    /// They look into the mirror, or sit at the surgeon's.
    Face,
    /// They step back, so that one sees their body.
    Body,
}

/// What others say or do, by the numbers of the movie.
///
/// `LooksMenuEvent` of scripts has the same numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Remark(pub i32);

impl Remark {
    /// The player begins to change the body.
    pub const BODY: Self = Self(10);
    /// The player is done with the body.
    pub const BODY_DONE: Self = Self(11);
    /// The person looks at the camera again.
    pub const LOOKS_BACK: Self = Self(12);
}

/// Something that the menu does to the game. `person` is a place in [`Opening::people`].
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// Somebody looks like this now.
    Show {
        /// Who it is.
        person: usize,
        /// All of their looks.
        looks: Box<Looks>,
        /// What has to be made anew for them.
        redraws: Vec<Redraw>,
    },
    /// The player becomes the other one, who steps to the mirror and follows the point to look at. The one before looks
    /// into the mirror. Textures of finished people are needed for this one now.
    Choose {
        /// Who it is now.
        person: usize,
    },
    /// The husband gets the looks of the first person, as the player becomes the wife. How he stands follows from it: see
    /// [`posture`](super::body::posture).
    Marry(Box<Looks>),
    /// A region of the face shines, or none does.
    LightRegion {
        /// Who it is.
        person: usize,
        /// The number of the region.
        region: Option<u32>,
    },
    /// The hair shines, or stops. Hair that is made anew meanwhile shines as well.
    LightHair {
        /// Who it is.
        person: usize,
        /// Whether it shines.
        is_on: bool,
    },
    /// Somebody looks at this point, if their head follows something.
    LookAt(Vec3),
    /// The head follows the point again, or nothing any more.
    Follow {
        /// Who it is.
        person: usize,
        /// Whether it does.
        is_on: bool,
    },
    /// The eyes look into the camera, or not any more.
    MeetCamera(bool),
    /// The camera goes around the body, from 0 to 1 (`BodyCameraRotation`).
    TurnCamera(f32),
    /// How somebody stands, by how they are built (`BodyMorphOffset`).
    Stand {
        /// Who it is.
        person: usize,
        /// From 0 to 1.
        posture: f32,
    },
    /// The player takes another pose.
    Pose(Pose),
    /// Others can say something about it.
    Remark(Remark),
    /// The game has to find out what is at this point of the screen, and give it to [`Host::take_pick`].
    PickAt {
        /// The point in pixels.
        place: [f32; 2],
        /// Whether the hair counts, too. At a surgeon's, one points through it.
        with_hair: bool,
    },
    /// A tutorial is shown.
    Teach(&'static str),
    /// The menu is over.
    ///
    /// The game dresses the first person again, lets all heads look where they want, and brings back how fast they do.
    /// Who sat at a barber's or surgeon's stands up. If the player is the second person now, they become a woman with her
    /// looks, and the husband gets those of the first one. In the modes with everything, the one of `PlayerSpouseMale` and
    /// `PlayerSpouseFemale` that the player is looks like them, too.
    ///
    /// The collision filters of whom the player is now are set anew, for the controller and for each body of the model:
    /// the lower 16 bits stay, and the group above them becomes 8.
    Finish {
        /// Who the player is now. If it is the second one, the player becomes a woman with their looks, and the husband
        /// has those of the first.
        person: usize,
        /// How both look in the end.
        looks: [Option<Box<Looks>>; 2],
    },
}

/// What the player is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Question {
    /// Is the person as they should be?
    Done,
    /// Take over the looks of the finished person with this number, although the player has changed something?
    Preset(u32),
}

impl Question {
    /// What is asked. The translations have the text.
    pub fn text(self) -> &'static str {
        match self {
            Self::Done => "$Confirm character",
            Self::Preset(_) => "$Confirm change preset",
        }
    }

    /// What the buttons say, from the first one. The translations have the texts. What was pressed becomes a message with
    /// [`answered`](super::answered).
    pub fn buttons(self) -> [&'static str; 2] {
        ["$OK", "$CANCEL"]
    }
}

/// A stick of a gamepad at the moment, each way from -1 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stick {
    /// It changes the face, or moves the cursor.
    Left([f32; 2]),
    /// It turns the head or the camera.
    Right([f32; 2]),
}

/// What the menu needs from the rest of the game.
pub trait Host: Surroundings + BarHost {
    /// Whom the menu is opened for.
    fn opening(&mut self) -> Opening;

    /// How somebody looks whom the player can take over.
    fn looks_of(&self, preset: Link<Person>) -> Option<Looks>;

    /// Whether the picture with the regions of faces is loaded. The menu is not seen before.
    fn is_ready(&self) -> bool;

    /// Whether the head of a person is being made at the moment, so that other changes have to wait.
    fn is_loading(&self, person: usize) -> bool;

    /// Whether the head of a person has bones that can be moved as it is.
    fn can_move_bones(&self, person: usize) -> bool;

    /// Whether the player is in a movement that must not be interrupted (`bDoNotInterrupt`).
    fn is_moving(&self) -> bool;

    /// Where the head of a person is, if one sees them.
    fn head(&self, person: usize) -> Option<HeadPlace>;

    /// Where the camera is on its way around the body, from 0 to 1.
    fn camera(&self) -> f32;

    /// What lies at the point that was asked for last, once it is known.
    fn take_pick(&mut self) -> Option<Pick>;

    /// The size of the picture on the screen.
    fn screen(&self) -> [u32; 2];

    /// The settings for turning.
    fn turning(&self) -> Turning;

    /// The settings for keys that count again.
    fn repeating(&self) -> Repeating;

    /// What the sticks did since this was last asked.
    fn take_sticks(&mut self) -> Vec<Stick>;

    /// The keys that were down before and still are, each time that the devices were asked since this was last asked.
    ///
    /// Movies do not hear of them, and [`Menu::act`](crate::Menu::act) only gets what goes down or up.
    fn take_held(&mut self) -> Vec<Action>;

    /// What the player is allowed to do. While the menu is open, favorites and the other point of view are not.
    fn layers(&mut self) -> &mut Layers;

    /// Asks the player something.
    fn ask(&mut self, question: Question);

    /// Does something to the game.
    fn change(&mut self, change: Change);
}
