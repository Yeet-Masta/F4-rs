//! What a motion does by itself.

use crate::{
    METER,
    body::{Damping, TopSpeed},
};

/// What a motion does by itself, whatever touches it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Properties {
    /// Which part of gravity it feels.
    pub gravity: f32,
    /// How fast it can be, in meters and radians a second.
    pub top_speed: TopSpeed,
    /// Which part of its speed it loses each second.
    pub damping: Damping,
    /// Below which speed it is calmed, in meters a second.
    pub calm_speed: f32,
    /// How much of its speed it loses each second then.
    pub calming: f32,
}

impl Properties {
    /// What moves and has nothing else of its own. Bodies get it that the game has held and lets go again.
    pub const MOVING: Self = Self {
        gravity: 1.0,
        top_speed: TopSpeed { linear: 200.0, angular: 100.0 },
        damping: Damping { linear: 0.0, angular: 0.0 },
        calm_speed: 0.0,
        calming: 0.0,
    };
    /// What only the game moves.
    pub const KEYFRAMED: Self = Self { gravity: 0.0, ..Self::MOVING };
    /// What has left the world.
    pub const FROZEN: Self = Self {
        gravity: 0.0,
        top_speed: TopSpeed { linear: 0.0, angular: 0.0 },
        damping: Damping { linear: 30.0, angular: 30.0 },
        ..Self::MOVING
    };

    /// Those of a body that a file describes, whose lengths are in units of the game.
    ///
    /// All files calm their bodies in the same way.
    pub fn of(damping: Damping, top_speed: TopSpeed) -> Self {
        let top_speed = TopSpeed { linear: top_speed.linear / METER, ..top_speed };
        Self { damping, top_speed, calm_speed: 0.17, calming: 0.490_500_03, ..Self::MOVING }
    }
}
