//! When the player has no control over themselves.

use bitflags::bitflags;

bitflags! {
    /// What keeps the player from doing anything. One of them is enough.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Hindrances: u16 {
        /// A menu stops the game.
        const PAUSE = 1;
        /// The game leads them away from where they are.
        const LED_AWAY = 1 << 1;
        /// The game leads them to a place.
        const LED = 1 << 2;
        /// They build, and do not see it with the free camera.
        const BUILDING = 1 << 3;
        /// They are dead, unconscious, or otherwise not simply alive.
        const NOT_ALIVE = 1 << 4;
        /// They die in this frame.
        const DYING = 1 << 5;
        /// A video plays.
        const VIDEO = 1 << 6;
        /// They put a robot together.
        const ROBOT = 1 << 7;
        /// The Pip-Boy opens.
        const PIP_BOY_OPENS = 1 << 8;
        /// The Pip-Boy closes.
        const PIP_BOY_CLOSES = 1 << 9;
        /// They put the Pip-Boy down for something, such as a holotape.
        const PIP_BOY_LOWERED = 1 << 10;
    }
}
