//! What the chart of perks needs from the rest of the game.

use std::sync::Arc;

use f4_core::settings::settings;
use f4_forms::FormId;

use crate::{menus::lock::BarHost, stack::Surroundings};

/// A perk in the chart, with the rank that the chart tells about.
///
/// `f4_gameplay::progress::PerkChart` knows all of it but the texts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    /// Its first rank. The movie has a picture with this number.
    pub perk: FormId,
    /// How much of its attribute it needs, from 1. Row 0 has the perks that raise the attributes themselves.
    pub row: u32,
    /// The place of its attribute among the seven.
    pub column: u32,
    /// What it is called.
    pub name: Arc<str>,
    /// What it does and needs, as [`Host::describe`] says it.
    pub description: Arc<str>,
    /// The level that the first rank needs.
    pub level: u32,
    /// How many ranks the player has.
    pub rank: u32,
    /// How many ranks there are.
    pub ranks: u32,
    /// Whether the rank that is shown needs anything besides a level.
    pub has_requirements: bool,
    /// Whether the player could take that rank. Points do not matter here.
    pub is_available: bool,
    /// How much the player has of the attribute, without what comes and goes. Row 0 shows it in the place of the rank.
    pub attribute: u32,
}

/// The player's level.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level {
    /// Its number.
    pub number: u32,
    /// The experience since it began.
    pub experience: f32,
    /// The experience that the whole level takes.
    pub needed: f32,
}

/// One of the pictures that the chart consists of. The movie finds it by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Its name in the movie.
    pub name: &'static str,
    /// Its file.
    pub file: &'static str,
}

/// The pictures of the chart.
pub const PICTURES: [Picture; 4] = [
    Picture { name: "GridTop", file: r"Textures\Interface\PerkGrid\PerkGrid_Top_d.dds" },
    Picture { name: "GridBottom", file: r"Textures\Interface\PerkGrid\PerkGrid_Bottom_d.dds" },
    Picture { name: "OverlayTop", file: r"Textures\Interface\PerkGrid\PerkGridOverlay_Top_d.dds" },
    Picture { name: "OverlayBottom", file: r"Textures\Interface\PerkGrid\PerkGridOverlay_Bottom_d.dds" },
];

/// Something that the menu does to the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The player takes the rank that is so many after this perk, for a point. Nobody checks whether they may: the movie
    /// has done so, by [`Choice::is_available`] and the points.
    Take {
        /// A rank of the perk.
        perk: FormId,
        /// How many ranks after it.
        ranks: u32,
    },
    /// The sound of a perk is heard, in the place of the one before. A perk can have none.
    PlayPerk(FormId),
    /// The sound of a perk ends.
    StopPerk,
    /// The movie needs these [`PICTURES`] under their names.
    LoadPictures,
    /// The picture of the world is kept for the save that comes after the menu.
    KeepPicture,
    /// The Pip-Boy comes up again, if it was open.
    RaisePipboy,
    /// The player has taken perks, which is worth a save.
    Save {
        /// Whether that is for when the Pip-Boy closes.
        is_after_pipboy: bool,
    },
}

settings! {
    /// How fast the chart becomes larger and smaller.
    pub struct Zooming {
        /// How fast.
        speed: f32 = Ini("fPipboyGridZoomSpeed:Pipboy", 2.0),
        /// How many times as fast without a gamepad.
        wheel: f32 = Ini("fPipboyGridZoomWheelSpeed:Pipboy", 2.0),
    }
}

/// A stick of a gamepad at the moment, each way from -1 to 1. The keys for walking count as the left one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stick {
    /// It moves through the chart.
    Left([f32; 2]),
    /// Up and down zoom.
    Right([f32; 2]),
}

/// What the menu needs from the rest of the game.
pub trait Host: Surroundings + BarHost {
    /// The perks of the chart. Of two at the same place, the later one counts.
    fn chart(&self) -> Vec<Choice>;

    /// The description of the rank that is so many after this perk, or of its last one. There may be none.
    fn describe(&self, perk: FormId, ranks: u32) -> Option<Arc<str>>;

    /// How many points for perks the player has.
    fn perk_points(&self) -> u8;

    /// The player's level.
    fn level(&self) -> Level;

    /// Whether the game saves as soon as something happens that is worth it. It does not in survival.
    fn saves_by_itself(&self) -> bool;

    /// Whether the movie can use all [`PICTURES`] now.
    fn has_pictures(&self) -> bool;

    /// The size of the picture on the screen.
    fn screen(&self) -> [u32; 2];

    /// The settings for zooming.
    fn zooming(&self) -> Zooming;

    /// What the sticks did since this was last asked.
    fn take_sticks(&mut self) -> Vec<Stick>;

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Does something to the game.
    fn change(&mut self, change: Change);
}
