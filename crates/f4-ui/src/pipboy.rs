//! The Pip-Boy.
//!
//! - [`data`]: what it shows, as a tree of named values.
//! - [`arm`]: the arm that carries it, which opens and closes it.
//! - [`items`]: the player's things.
//! - [`log`]: what the player did, in numbers.
//! - [`map`]: both maps.
//! - [`menu`]: its menu, and what the movie of the menu can call.
//! - [`pages`]: which page is shown.
//! - [`perks`]: the player's perks.
//! - [`person`]: the player's health, effects, attributes and what they wear.
//! - [`quests`]: quests with their objectives.
//! - [`radio`]: stations, and the dial that goes from one to the next.
//! - [`screen`]: how the picture flickers.
//! - [`status`]: whether there is anything to show.
//! - [`workshops`]: settlements with what they have.
//!
//! In a frame, [`Arm::update`](arm::Arm::update) and [`Arm::move_on`](arm::Arm::move_on) let the arm move, each
//! [`Source`](data::Source) takes over what changed in the game, and the menu hands that to its movie.
//! [`Tuner::update`](radio::Tuner::update) moves the dial of the radio.

pub mod arm;
pub mod data;
pub mod extra;
pub mod items;
pub mod log;
pub mod map;
pub mod menu;
pub mod pages;
pub mod perks;
pub mod person;
pub mod quests;
pub mod radio;
mod rows;
pub mod screen;
pub mod status;
pub mod workshops;

/// What the game keeps of the Pip-Boy, whether it is open or not.
#[derive(Debug, Default)]
pub struct Pipboy {
    /// What it shows.
    pub tree: data::Tree,
    /// The arm with it.
    pub arm: arm::Arm,
    /// Which page is shown, and which tab of each page.
    pub pages: pages::Pages,
    /// How its picture is disturbed.
    pub screen: screen::Settings,
    /// What was chosen last among the player's things.
    pub items: items::Choices,
    /// The dial of its radio.
    pub tuner: radio::Tuner,
}

impl Pipboy {
    /// Shows what a game has that begins or was loaded, from the first page on.
    pub fn begin_game<E>(&mut self, sources: &mut [Box<dyn data::Source<E>>], engine: &E, is_new_game: bool) {
        data::refill(sources, &mut self.tree, engine, is_new_game);
        self.pages = pages::Pages::default();
        self.items.begin_game();
    }
}

/// What the original and movies call things. All of them have to stay as they are.
mod names {
    use std::sync::LazyLock;

    use f4_core::name::Name;

    macro_rules! names {
        ($($(#[$about:meta])* $constant:ident = $name:literal;)*) => {$(
            $(#[$about])*
            pub static $constant: LazyLock<Name> = LazyLock::new(|| Name::new($name));
        )*};
    }
    names! {
        PIPBOY = "PipboyMenu";
        TERMINAL = "TerminalMenu";
        /// Shows programs on holotapes.
        PROGRAM = "PipboyHolotapeMenu";
        /// No menu, but what is opened for a holotape on which somebody speaks.
        VOICE = "VoiceHolotape";
        BOOK = "BookMenu";
        PERKS = "LevelUpMenu";
        /// Says how to stand up while one sits, and hides while the Pip-Boy is in use.
        WAITING = "SitWaitMenu";

        /// Events of the player's animation, for an arm that is up, down, away for another menu, and back.
        UP = "pipboyOpened";
        DOWN = "pipboyClosed";
        LOWERED = "pipboyLowered";
        BACK = "pipboyExamineStop";
        /// The same, for a holotape that is in.
        LOADED = "holotapeLoaded";
    }

    /// What `PipboyMenu` is told when the arm is up.
    pub const OPENING: &str = "OnPipboyOpening";
    /// What `PipboyMenu` is told when a terminal begins or ends to draw on the screen.
    pub const TERMINAL_DRAWS: &str = "TerminalRenderOverride";
    /// Menus that take all keys while they are in front of `PipboyMenu`.
    pub const IN_FRONT: [&str; 6] =
        ["BookMenu", "Console", "ExamineMenu", "LevelUpMenu", "PipboyHolotapeMenu", "TerminalMenu"];
}
