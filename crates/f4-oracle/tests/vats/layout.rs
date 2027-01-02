//! Where the game has what, in its object for V.A.T.S.

pub const COMMANDS: usize = 0x28;
pub const COMMAND_COUNT: usize = 0x38;
pub const IS_ON: usize = 0x40;
/// What the camera remembers, and its shot in there.
pub const CONTEXT: usize = 0x48;
pub const SHOT: usize = 0x18;
/// The factors for the world and for the player while magic slows time down.
pub const SLOW: usize = 0x84;
pub const STRANGER: usize = 0xa0;

/// Where a command says whether the two play an animation together.
pub const IS_PAIRED: usize = 0x122;
