//! From one way of moving to another: which animation could play.
//!
//! Animations for starting, stopping and turning have conditions in the plugins that name a [`Transition`]: for example
//! from standing to running, with a turn to the left.

use std::f32::consts::PI;

use f4_core::maths;
use f4_forms::movement::Speeds;
use glam::Vec3;

use super::{
    angles::{length, wrapped},
    speed::SLOWEST,
};

/// How somebody moves, without the direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Gait {
    /// Not at all.
    #[default]
    Standing,
    /// Slowly.
    Walking,
    /// Fast.
    Running,
}

impl Gait {
    const ALL: [Self; 3] = [Self::Standing, Self::Walking, Self::Running];

    fn name(self) -> &'static str {
        match self {
            Self::Standing => "Standing",
            Self::Walking => "Walking",
            Self::Running => "Running",
        }
    }
}

/// A direction in which somebody moves, seen from the body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    /// Ahead.
    #[default]
    Forward,
    /// To the right.
    Right,
    /// Backward.
    Back,
    /// To the left.
    Left,
}

impl Side {
    const ALL: [Self; 4] = [Self::Forward, Self::Right, Self::Back, Self::Left];

    /// The side to which a velocity leads that is seen from the body. What does not move goes forward.
    fn of(velocity: Vec3) -> Self {
        let heading = maths::heading(velocity).map_or(0.0, wrapped);
        if heading.abs() < AHEAD {
            Self::Forward
        } else if heading.abs() >= BEHIND {
            Self::Back
        } else if heading > 0.0 {
            Self::Right
        } else {
            Self::Left
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Forward => "FacingForward",
            Self::Right => "StrafingRight",
            Self::Back => "StrafingBackward",
            Self::Left => "StrafingLeft",
        }
    }
}

/// How far from the front still counts as ahead.
pub(super) const AHEAD: f32 = 15.0 * (PI / 180.0);
/// From how far on something is behind somebody.
const BEHIND: f32 = 135.0 * (PI / 180.0);

/// A direction that somebody wants to take.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Toward {
    /// They move to a side, and look ahead.
    Side(Side),
    /// They turn to the right.
    TurnRight,
    /// They turn around.
    TurnAround,
    /// They turn to the left.
    TurnLeft,
}

impl Default for Toward {
    fn default() -> Self {
        Self::Side(Side::Forward)
    }
}

impl Toward {
    const ALL: [Self; 7] = [
        Self::Side(Side::Forward),
        Self::Side(Side::Right),
        Self::Side(Side::Back),
        Self::Side(Side::Left),
        Self::TurnRight,
        Self::TurnAround,
        Self::TurnLeft,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Side(side) => side.name(),
            Self::TurnRight => "FacingRight",
            Self::TurnAround => "FacingBackward",
            Self::TurnLeft => "FacingLeft",
        }
    }
}

/// How somebody moves now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct From {
    /// How fast.
    pub gait: Gait,
    /// In which direction. Who stands has [`Side::Forward`].
    pub side: Side,
}

impl From {
    /// All that there are.
    pub fn all() -> impl Iterator<Item = Self> {
        let moving = [Gait::Walking, Gait::Running];
        let moving = moving.into_iter().flat_map(|gait| Side::ALL.map(|side| Self { gait, side }));
        std::iter::once(Self::default()).chain(moving)
    }

    /// The one with a number, as conditions of animations have it.
    pub fn from_number(number: u32) -> Option<Self> {
        let [gait, side] = parts(number);
        Some(Self { gait: *Gait::ALL.get(gait)?, side: *Side::ALL.get(side)? })
    }

    /// The number for [`Self::from_number`].
    pub fn number(self) -> u32 {
        (self.gait as u32) << 16 | self.side as u32
    }

    /// The name that the editor shows for it.
    pub fn name(self) -> String {
        match self.gait {
            Gait::Standing => self.gait.name().to_owned(),
            Gait::Walking | Gait::Running => format!("{}_{}", self.gait.name(), self.side.name()),
        }
    }
}

/// How somebody wants to move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct To {
    /// How fast.
    pub gait: Gait,
    /// In which direction. Who stands can still turn.
    pub toward: Toward,
}

impl To {
    /// All that there are.
    pub fn all() -> impl Iterator<Item = Self> {
        let all = Gait::ALL.into_iter().flat_map(|gait| Toward::ALL.map(|toward| Self { gait, toward }));
        all.filter(|to| to.gait != Gait::Standing || !to.is_sideways())
    }

    /// The one with a number, as conditions of animations have it.
    pub fn from_number(number: u32) -> Option<Self> {
        let [gait, toward] = parts(number);
        Some(Self { gait: *Gait::ALL.get(gait)?, toward: *Toward::ALL.get(toward)? })
    }

    /// The number for [`Self::from_number`].
    pub fn number(self) -> u32 {
        let toward = match self.toward {
            Toward::Side(side) => side as u32,
            Toward::TurnRight => 4,
            Toward::TurnAround => 5,
            Toward::TurnLeft => 6,
        };
        (self.gait as u32) << 16 | toward
    }

    /// The name that the editor shows for it.
    pub fn name(self) -> String {
        if self.gait == Gait::Standing && self.is_sideways() {
            return self.gait.name().to_owned();
        }
        format!("{}_{}", self.gait.name(), self.toward.name())
    }

    fn is_sideways(self) -> bool {
        matches!(self.toward, Toward::Side(Side::Right | Side::Back | Side::Left))
    }
}

/// The gait and the direction in a number.
fn parts(number: u32) -> [usize; 2] {
    [number >> 16, number & 0xffff].map(|part| part as usize)
}

/// From one way of moving to another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Transition {
    /// What somebody does now.
    pub from: From,
    /// What they want to do.
    pub to: To,
}

impl Transition {
    /// The one that a request is for.
    pub fn of(request: &Request) -> Self {
        /// How much faster than that somebody has to want to go who counts as running.
        const MARGIN: f32 = 0.0001;
        let wanted = request.wanted.velocity;
        let [now, later] = [length(request.velocity), length(wanted)];
        let running = running_from(&request.speeds, wanted);

        let from = if now < SLOWEST {
            From::default()
        } else {
            let gait = if now < running { Gait::Walking } else { Gait::Running };
            From { gait, side: Side::of(request.velocity) }
        };
        let gait = if later < SLOWEST {
            Gait::Standing
        } else if later - running >= MARGIN {
            Gait::Running
        } else {
            Gait::Walking
        };
        let turn = wrapped(request.wanted.turned_by.z);
        let toward = if turn.abs() < AHEAD {
            Toward::Side(Side::of(wanted))
        } else if turn >= BEHIND || turn <= -BEHIND {
            Toward::TurnAround
        } else if turn > 0.0 {
            Toward::TurnRight
        } else {
            Toward::TurnLeft
        };
        Self { from, to: To { gait, toward } }
    }

    /// Whether anything is to change.
    pub fn is_change(self) -> bool {
        self.from.gait != self.to.gait || self.to.toward != Toward::Side(self.from.side)
    }
}

/// The speed from which on somebody counts as running: halfway between walking and running in the direction in which
/// they want to go.
fn running_from(speeds: &Speeds, wanted: Vec3) -> f32 {
    let [left, right, forward, back, ..] = speeds;
    let [_, walking, running, _] = if wanted.x.abs() > wanted.y.abs() {
        if wanted.x >= 0.0 { right } else { left }
    } else if wanted.y < 0.0 {
        back
    } else {
        forward
    };
    (running + walking) * 0.5
}

/// What an animation that moves somebody is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Purpose {
    /// To begin to follow a path.
    PathStart,
    /// To stop at the end of a path.
    PathEnd,
    /// To change the speed or the direction on the way.
    Transition,
}

/// Asks for an animation that moves somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    /// What it is for.
    pub purpose: Purpose,
    /// How they move now, seen from the body.
    pub velocity: Vec3,
    /// How they turn now, in radians per second.
    pub turn: Vec3,
    /// How they want to move.
    pub wanted: Wanted,
    /// How fast they can be.
    pub speeds: Speeds,
    /// Whether an animation for turning around quickly would do, if there is one.
    pub is_quick_turn: bool,
    /// Whether the animation has to leave time for correcting it, as for [`candidate`](super::clips::candidate).
    pub is_corrected: bool,
}

/// How somebody wants to move after an animation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wanted {
    /// Where they want to be, seen from the body.
    pub position: Vec3,
    /// How far they want to turn.
    pub turned_by: Vec3,
    /// How they want to move, seen from the body after it has turned.
    pub velocity: Vec3,
    /// How they want to turn, in radians per second.
    pub turn: Vec3,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_have_numbers_and_names() {
        assert!(From::all().all(|from| From::from_number(from.number()) == Some(from)));
        assert!(To::all().all(|to| To::from_number(to.number()) == Some(to)));
        assert_eq!([From::all().count(), To::all().count()], [9, 18]);
        assert_eq!(From::from_number(0x2_0001).map(From::name).as_deref(), Some("Running_StrafingRight"));
        assert_eq!(To::from_number(5).map(To::name).as_deref(), Some("Standing_FacingBackward"));
        assert_eq!([From::from_number(4), From::from_number(0x3_0000)], [None; 2]);
    }
}
