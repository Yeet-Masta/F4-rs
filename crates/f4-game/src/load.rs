//! When the game is saved and loaded, and in which order that goes.
//!
//! [`Requests`] has what was asked for, until the frame in which it can be done. [`Obstacles`] say when one may not
//! save. [`question`] says what the player is asked before a save is loaded, and [`LoadStep`] and [`SaveStep`] what
//! happens then, one step after another. [`Made`] says what is deleted in one of them. The files themselves are in [`f4_save::files`].

pub mod leftover;
pub mod question;
pub mod requests;
pub mod step;

use bitflags::bitflags;

pub use self::{
    leftover::{Fate, Made},
    question::Question,
    requests::{Action, Notice, Request, Requests},
    step::{LoadStep, SaveStep},
};

bitflags! {
    /// What is in the way of saving or loading at this moment.
    ///
    /// Each part of the game adds what it knows about. Saving needs that there is none at all, and loading that there
    /// is none of [`AGAINST_LOADING`](Self::AGAINST_LOADING).
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Obstacles: u32 {
        /// There is no player, or they are in no cell.
        const NOWHERE = 1 << 0;
        /// The player is outside of the region that the world is bordered by.
        const OUTSIDE_OF_BORDERS = 1 << 1;
        /// The player is dying or dead.
        const DEAD = 1 << 2;
        /// A script forbids it with `Game.SetInChargen`, as during the beginning of the game.
        const FORBIDDEN_BY_SCRIPT = 1 << 3;
        /// V.A.T.S. is on.
        const VATS = 1 << 4;
        /// The player gets on or off something to ride on.
        const MOUNTING = 1 << 5;
        /// The player takes part in an animation of several people.
        const PAIRED_ANIMATION = 1 << 6;
        /// The Pip-Boy opens or closes, or the arm with it is lowered.
        const PIPBOY_MOVING = 1 << 7;
        /// The player goes through a door that leads somewhere else.
        const TELEPORTING = 1 << 8;
        /// The player's character is moved by the game.
        const LED_BY_GAME = 1 << 9;
        /// The player begins or ends to use furniture or the like.
        const INTERACTING = 1 << 10;
        /// The player gets into a power armor or out of it.
        const POWER_ARMOR_MOVING = 1 << 11;
        /// The player is in the cell that stands between two others while the game changes between them.
        const BETWEEN_CELLS = 1 << 12;
        /// A menu is open that forbids it.
        const MENU = 1 << 13;
        /// A message is about to be shown that waits for an answer.
        const MESSAGE = 1 << 14;
        /// Another save is still being written.
        const SAVING = 1 << 15;
        /// Scripts or menus have turned off the controls for menus.
        const CONTROLS_OFF = 1 << 16;
        /// A save is about to be made, see [`Requests::waits`].
        const ABOUT_TO_SAVE = 1 << 17;

        /// What the key for loading the last quicksave respects.
        const AGAINST_LOADING =
            Self::PIPBOY_MOVING.bits() | Self::CONTROLS_OFF.bits() | Self::ABOUT_TO_SAVE.bits();
    }
}

impl Obstacles {
    /// Whether the game can be saved.
    ///
    /// Controls that are off only matter for loading, and a request that waits does not stop itself.
    pub fn allow_saving(self) -> bool {
        self.difference(Self::CONTROLS_OFF | Self::ABOUT_TO_SAVE).is_empty()
    }

    /// Whether the key for loading the last quicksave works. Menus do not ask.
    pub fn allow_loading(self) -> bool {
        !self.intersects(Self::AGAINST_LOADING)
    }
}

#[cfg(test)]
mod tests {
    use super::Obstacles;

    #[test]
    fn saving_and_loading_have_obstacles_of_their_own() {
        assert!(Obstacles::empty().allow_saving() && Obstacles::empty().allow_loading());
        assert!(!Obstacles::VATS.allow_saving() && Obstacles::VATS.allow_loading());
        assert!(!Obstacles::PIPBOY_MOVING.allow_saving() && !Obstacles::PIPBOY_MOVING.allow_loading());
        assert!(Obstacles::CONTROLS_OFF.allow_saving() && !Obstacles::CONTROLS_OFF.allow_loading());
    }
}
