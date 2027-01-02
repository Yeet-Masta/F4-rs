//! What somebody asks for when they want to go somewhere.

use bitflags::bitflags;
use f4_core::maths::is_position;
use f4_forms::FormId;
use f4_navigation::{
    Allowance,
    avoid::{others, progress::Drive},
    controller::{planning::Vigor, trip::Asked},
    follow::{Course, Task},
};
use glam::Vec3;

use crate::movement::agents::warp::Search;

bitflags! {
    /// What is to become of a path when something happens on the way.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Terms: u8 {
        /// The path is given. It is followed as it is, and nobody looks after it.
        const IS_GIVEN = 1;
        /// The first trouble on the way ends it, instead of another search.
        const GIVES_UP_AT_ONCE = 1 << 1;
        /// Nobody may add to what is asked for, such as places to go around.
        const STAYS_AS_IT_IS = 1 << 2;
        /// They only stop where they are.
        const IS_HALT = 1 << 3;
        /// They can be put to another place if they do not get through.
        const MAY_WARP = 1 << 4;
    }
}

/// What somebody asks for when they want to go somewhere: the path, and how to go along it.
#[derive(Clone, Debug, PartialEq)]
pub struct Errand {
    /// The path to look for, and for whom.
    pub search: Search,
    /// What they do with it.
    pub task: Task,
    /// For whom they make way.
    pub others: others::Errand<FormId>,
    /// How fast they turn around each axis on the way, in parts of their fastest turn.
    pub turn: Vec3,
    /// How much faster they turn in each second, in parts of their fastest turn.
    pub turn_acceleration: f32,
    /// What is to become of the path when something happens.
    pub terms: Terms,
}

impl Errand {
    /// How quickly they change how they move on the way.
    pub fn vigor(&self) -> Vigor {
        let Self { ref task, turn, turn_acceleration, .. } = *self;
        let (acceleration, deceleration) = (task.usual.acceleration, task.deceleration);
        Vigor { acceleration, deceleration, turn, turn_acceleration }
    }

    /// How fast they want to go, and how quickly they get there.
    pub fn drive(&self) -> Drive {
        let Task { usual, deceleration, .. } = self.task;
        Drive { pace: usual.pace, acceleration: usual.acceleration, deceleration }
    }
}

impl Asked for Errand {
    fn is_valid(&self) -> bool {
        is_position(self.search.request.start.position) && is_position(self.search.request.goal.position)
    }

    fn takes_part_of_way(&self) -> bool {
        self.search.request.allowance.contains(Allowance::INCOMPLETE)
    }

    fn is_fixed(&self) -> bool {
        self.terms.contains(Terms::IS_GIVEN)
    }

    fn gives_up_at_once(&self) -> bool {
        self.terms.contains(Terms::GIVES_UP_AT_ONCE)
    }

    fn takes_advice(&self) -> bool {
        !self.terms.contains(Terms::STAYS_AS_IT_IS)
    }
}

/// A part that looks after a path, with the path that it was told of last.
///
/// Parts that do not run hear of no path. So somebody can have parts that know different ones, and saves have them all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keeper<T> {
    /// The part itself.
    pub part: T,
    /// What was asked for.
    pub errand: Option<Errand>,
    /// What was found.
    pub course: Option<Course>,
}

impl<T> Keeper<T> {
    /// A part that knows no path yet.
    pub fn new(part: T) -> Self {
        Self { part, errand: None, course: None }
    }

    /// Tells it about a path.
    pub(super) fn begin(&mut self, errand: &Errand, course: &Course) {
        (self.errand, self.course) = (Some(errand.clone()), Some(course.clone()));
    }

    /// Tells it that there is none any more.
    pub(super) fn end(&mut self) {
        (self.errand, self.course) = (None, None);
    }
}
