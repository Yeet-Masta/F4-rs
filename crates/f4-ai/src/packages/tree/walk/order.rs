//! What a procedure asks for when somebody is to go somewhere, and who carries it out.

use f4_navigation::{Destination, Facing, follow::Task};
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::new_key_type;

use crate::{life::Movement, packages::places::Space};

new_key_type! {
    /// A way that somebody was asked to go. Each new one has another key, also if it leads to the same place.
    pub struct WayKey;
}

/// A position in a room or a world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Where {
    /// The position.
    pub position: Vec3,
    /// What it is in, if that is known.
    pub space: Option<Space>,
}

impl Where {
    /// How long a cell of a world is on each side.
    const CELL_SIZE: f32 = 4096.0;

    /// Whether another position is in the same space, and at most so far away.
    pub fn is_close(&self, other: &Self, distance: f32) -> bool {
        self.space.is_some()
            && self.space == other.space
            && self.position.distance_squared(other.position) <= distance * distance
    }

    /// The square of the distance to another position. In another space, everything is at the greatest distance.
    pub fn distance_squared(&self, other: &Self) -> f32 {
        if self.space == other.space { self.position.distance_squared(other.position) } else { f32::MAX }
    }

    /// Whether another position is in the same cell.
    pub fn is_same_cell(&self, other: &Self) -> bool {
        let cell = |it: &Self| (it.position.truncate() / Self::CELL_SIZE).floor();
        self.space == other.space && (!matches!(self.space, Some(Space::World(_))) || cell(self) == cell(other))
    }
}

/// What somebody asks for who wants to go somewhere.
///
/// It only says what procedures decide. How fast somebody usually is, how wide, and what they can pass, is up to who
/// carries it out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Order {
    /// Where they go.
    pub goal: Where,
    /// How close to it is close enough.
    pub radius: f32,
    /// Whether they go on inside of that radius. Otherwise, they stop at its edge.
    pub is_soft: bool,
    /// Where they look when they are there.
    pub aim: Option<Aim>,
    /// How fast they are at the goal, as a pace, where 1 is walking and 2 is running.
    pub end_pace: f32,
    /// Whether they go on moving at the goal, and do not end with an animation.
    pub goes_on: bool,
    /// Where the way begins, if not where they are.
    pub start: Option<Where>,
    /// In which direction it begins, if that matters.
    pub start_heading: Option<f32>,
    /// Whether they are already moving when it begins.
    pub starts_moving: bool,
    /// Whom they do not avoid on the way.
    pub ignores: Option<ReferenceKey>,
    /// Whether they stay on roads and paths where they can.
    pub prefers_roads: bool,
    /// Whether they wait on the way if the player does.
    pub waits_for_player: bool,
    /// Whether they can be put somewhere else if they get stuck again and again.
    pub may_warp: bool,
    /// The curves in which they go, if they do not go straight.
    pub curves: Option<Curves>,
    /// Whether the way leads through the air, for those who fly.
    pub flies: bool,
    /// Whether the goal floats in the water or the air, as they do. Then its height counts.
    pub floats: bool,
}

/// How somebody goes in curves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curves {
    /// How wide the curves are, at least and at most.
    pub width: [f32; 2],
    /// How long they are, at least and at most.
    pub length: [f32; 2],
}

/// Where somebody looks at the end of a way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    /// The direction, or the point.
    pub at: Facing,
    /// How exactly, in radians. Without it, it is as usual.
    pub tolerance: Option<f32>,
}

impl Order {
    /// Asks for a way that ends when somebody is so close to a goal.
    pub fn new(goal: Where, radius: f32) -> Self {
        Self {
            goal,
            radius,
            is_soft: false,
            aim: None,
            end_pace: 0.0,
            goes_on: false,
            start: None,
            start_heading: None,
            starts_moving: false,
            ignores: None,
            prefers_roads: true,
            waits_for_player: false,
            may_warp: true,
            curves: None,
            flies: false,
            floats: false,
        }
    }

    /// What [`f4_navigation::follow`] is to do for somebody who has this task if they just go to a place.
    #[must_use]
    pub fn task(&self, usual: &Task) -> Task {
        let goal = Destination {
            position: self.goal.position,
            radius: self.radius,
            facing: self.aim.map(|aim| aim.at),
            is_halt: self.end_pace == 0.0,
            ..usual.goal
        };
        let mut task = Task { goal, is_soft: self.is_soft, end_pace: self.end_pace, ..*usual };
        task.start = self.start.map_or(usual.start, |start| start.position);
        task.manner.skips_end |= self.goes_on;
        if let Some(tolerance) = self.aim.and_then(|aim| aim.tolerance) {
            task.facing_tolerance = tolerance;
        }
        task
    }
}

/// How far somebody is with the way that they have now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OnWay {
    /// Whether they wait for an answer to their request.
    pub waits: bool,
    /// Whether they are on a way.
    pub walks: bool,
    /// Whether they have arrived, or have no way at all.
    pub is_done: bool,
    /// Whether no way was found.
    pub has_failed: bool,
}

impl OnWay {
    /// Whether they are on a way that was found, and not only wait for it.
    pub const fn is_found(self) -> bool {
        self.walks && !self.waits
    }
}

/// Somebody who carries out what procedures decide.
pub trait Walker {
    /// The way that they go now, or wait for, whoever has asked for it.
    fn way(&self) -> Option<WayKey>;

    /// How far they are with it.
    fn on_way(&self) -> OnWay;

    /// Whether there may be another search for a way in this frame. If so, it counts as done.
    fn may_search(&mut self) -> bool;

    /// Asks for a way, and sets out for it. Nothing if that cannot be.
    fn go(&mut self, order: &Order) -> Option<WayKey>;

    /// Stands still.
    fn stop(&mut self);

    /// Gets up from furniture, which also ends flying.
    fn get_up(&mut self);

    /// Begins to get on a horse, or down from it, if they do not ride as the package says. Says whether they are busy
    /// with that.
    fn mount(&mut self, rides: bool) -> bool;

    /// Moves like this from now on. With `as_package_says`, the speed of the package counts, if it has one.
    fn set_movement(&mut self, movement: Movement, as_package_says: bool);
}
