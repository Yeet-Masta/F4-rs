//! How somebody walks: from where they want to go to a speed and a direction in each step.
//!
//! Who plans says in which direction and how fast somebody is to go, and where they are to look. Nobody can change their
//! speed or turn at once, so [`Steering`](steering::Steering) makes a [`Step`] out of it.

pub mod angles;
pub mod animated;
pub mod choice;
pub mod clips;
pub mod correction;
#[cfg(test)]
mod fixtures;
pub mod flight;
pub mod player;
pub mod saved;
pub mod smoothing;
pub mod speed;
pub mod steering;
pub mod transitions;

use f4_forms::movement::Speeds;
use glam::Vec3;

use self::{
    angles::{elevation, heading},
    smoothing::Limits,
};

/// A direction and a speed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    /// The angles in which it goes, as in [`angles`].
    pub direction: Vec3,
    /// How fast it goes, in game units per second.
    pub speed: f32,
}

impl Motion {
    /// The motion with a velocity.
    pub fn of(velocity: Vec3) -> Self {
        Self { direction: Vec3::new(-elevation(velocity), 0.0, heading(velocity)), speed: velocity.length() }
    }

    /// How far it goes in a second along each axis.
    pub fn velocity(self) -> Vec3 {
        if self.speed > 0.0 { angles::direction(self.direction) * self.speed } else { Vec3::ZERO }
    }
}

/// Somebody who moves, as others see them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    /// Where they are.
    pub position: Vec3,
    /// How they stand.
    pub angles: Vec3,
    /// How they move, seen from the body.
    pub motion: Motion,
    /// How fast they turn, in radians per second.
    pub turn: Vec3,
    /// How fast they can be.
    pub speeds: Speeds,
    /// Whether they sprint.
    pub is_sprinting: bool,
    /// How fast the animation that plays moves them.
    pub animation_speed: f32,
    /// What they move in.
    pub medium: Medium,
    /// Whether they have to look at something while they walk.
    pub must_face: bool,
    /// Whether they can turn by themselves.
    pub can_turn: bool,
    /// How far they still get if they stop now, for those who stop with an animation and do not get slower before.
    pub stops_within: Option<f32>,
}

impl Body {
    /// How fast they go at a pace, where 1 is walking and 2 is running.
    pub fn at_pace(&self, pace: f32) -> f32 {
        if self.is_sprinting {
            speed::sprinting_at_pace(&self.speeds, pace)
        } else {
            speed::at_pace(&self.speeds, pace)
        }
    }

    /// The fastest that they turn around each axis now, in radians per second.
    pub fn fastest_turn(&self) -> Vec3 {
        let speed = self.motion.speed;
        if self.is_sprinting {
            speed::fastest_sprinting_turn(&self.speeds)
        } else if speed >= speed::SLOWEST {
            speed::fastest_turn(&self.speeds, speed::pace(&self.speeds, speed))
        } else {
            speed::fastest_standing_turn(&self.speeds)
        }
    }
}

/// What somebody moves in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Medium {
    /// They stand on something.
    #[default]
    Ground,
    /// They are in water or in the air, and can go up and down.
    Open,
}

/// What somebody is to do in a frame, as who plans their way wants it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plan {
    /// How they are to go in the world.
    pub motion: Motion,
    /// Where they are to look.
    pub facing: Vec3,
    /// The end of their way.
    pub goal: Option<Ahead>,
    /// The next place on the way where they do something, such as opening a door. To get close to it is always enough.
    pub action: Option<Ahead>,
    /// How quickly they can change.
    pub limits: Limits,
    /// How long the frame takes.
    pub seconds: f32,
}

impl Plan {
    /// What comes next, the action or the end.
    fn next(&self) -> Option<Ahead> {
        self.action.map(|action| Ahead { is_soft: true, ..action }).or(self.goal)
    }
}

/// A place ahead of somebody, and how fast they have to be there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ahead {
    /// How far it is.
    pub distance: f32,
    /// How fast they have to be.
    pub speed: f32,
    /// Whether it is enough to get close.
    pub is_soft: bool,
}

/// How somebody moves in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    /// How they go, seen from the body.
    pub motion: Motion,
    /// How fast they turn around each axis, in radians per second.
    pub turn: Vec3,
}
