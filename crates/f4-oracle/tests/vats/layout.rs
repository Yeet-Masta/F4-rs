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

/// The counter for shots for show.
pub const FAKE_SHOTS: usize = 0x68;
/// The first and the last projectile, the target, and who acts.
pub const FLYING: usize = 0x58;
pub const TARGET: usize = 0x90;
pub const ATTACKER: usize = 0x98;
/// The commands for loading and for the sights.
pub const RELOAD: usize = 0xb0;
pub const SIGHT: usize = 0xb8;
/// How long it has been on, and the command that is done.
pub const SECONDS: usize = 0xc0;
/// Bytes: near the target, asks for a critical hit, has begun, has hit, ends, waits for the Stranger.
pub const FLAGS: usize = 0xc8;
/// Where its parts are that hear of something: shots, projectiles with a model, hits and deaths.
pub const SINKS: [usize; 4] = [0, 8, 0x10, 0x18];

/// Parts of a command.
pub mod command {
    pub const SIZE: usize = 0x130;
    pub const ACTION: usize = 4;
    pub const TARGET: usize = 8;
    pub const AIM: usize = 0x10;
    pub const HIT: usize = 0xe4;
    pub const EFFECT: usize = 0x100;
    pub const COST: usize = 0x108;
    pub const LEAST_SECONDS: usize = 0x10c;
    pub const DELAY: usize = 0x110;
    pub const FAKE_PART: usize = 0x114;
    pub const DAMAGE: usize = 0x118;
    pub const LOADED: usize = 0x11c;
    pub const SHOTS: usize = 0x120;
    pub const STATE: usize = 0x121;
}

/// Parts of what the camera remembers.
pub mod context {
    pub const LIST: usize = 0x10;
    pub const PICTURE: usize = 0x20;
    pub const COMMAND: usize = 0x38;
    /// How long the shot is shown at most and at least.
    pub const LEFT: usize = 0x48;
}
