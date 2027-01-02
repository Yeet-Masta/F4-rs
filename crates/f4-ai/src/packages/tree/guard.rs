//! Procedures with which people keep away from somebody or keep watch, and what flying creatures do.
//!
//! [`Flee`](flee::Flee) and [`StayAway`](stay_away::StayAway) are about somebody dangerous. [`Guard`](watch::Guard)
//! watches over a thing or an area, and [`KeepAnEyeOn`](watch::KeepAnEyeOn) over people. [`Hover`](flight::Hover),
//! [`Orbit`](flight::Orbit) and [`Grab`](grab::Grab) are for those who fly.
//!
//! What a procedure is told comes as [`Given`]. What somebody does besides goes out as [`Deed`]s and [`Route`]s, in the
//! order of the original.

mod avoided;
pub mod flee;
pub mod flight;
pub mod grab;
pub mod saves;
pub mod stay_away;
pub mod suspicion;
#[cfg(test)]
mod tests;
pub mod watch;

use f4_core::random::Random;
use f4_forms::{Link, cell::Cell, package::Procedure, world::World};
use f4_navigation::{ClosedDoors, Hazard};
use f4_world::ReferenceKey;
use glam::{Vec3, Vec3Swizzles};

pub use self::avoided::Avoided;
use self::watch::Warning;
use crate::{
    life::Flight,
    packages::{
        inputs::{Inputs, Value, made},
        places::{Area, Finder, Presence, Space, Surroundings},
    },
};

/// What a procedure is told: its inputs, by their places, and what they stand for.
pub struct Given<'a, W> {
    /// The procedure.
    pub procedure: &'a Procedure,
    /// The inputs of the package.
    pub inputs: &'a mut Inputs,
    /// Finds what they stand for.
    pub finder: &'a Finder<'a, W>,
}

impl<W: Surroundings> Given<'_, W> {
    fn number(&self, place: usize) -> Option<u8> {
        self.procedure.inputs.get(place).copied().flatten()
    }

    fn float(&self, place: usize) -> Option<f32> {
        self.inputs.float(self.number(place)?)
    }

    /// Whether a switch is on. One that is missing is off.
    fn is_on(&self, place: usize) -> bool {
        self.number(place).and_then(|number| self.inputs.bool(number)).unwrap_or(false)
    }

    fn area(&self, place: usize) -> Option<Area> {
        self.inputs.area(self.number(place)?, self.finder)
    }

    fn value(&self, place: usize) -> Option<&Value> {
        self.inputs.get(self.number(place)?)
    }

    /// Everybody whom an input is about. The key that no reference has stands for somebody who is gone.
    fn everybody(&self, place: usize) -> Vec<ReferenceKey> {
        match self.value(place) {
            Some(Value::Reference(target)) => vec![self.finder.target(target).unwrap_or_default()],
            Some(Value::Objects(objects)) => objects.objects().iter().map(|object| object.reference).collect(),
            _ => Vec::new(),
        }
    }

    fn person(&self) -> Option<Presence> {
        self.finder.world.presence(self.finder.person)
    }
}

/// What these procedures have to know of others, besides where those are.
pub trait Others: Surroundings {
    /// The player.
    fn player(&self) -> ReferenceKey;

    /// Whether somebody [counts as dead](crate::life::LifeState::is_dead), or a thing is destroyed.
    fn is_dead(&self, reference: ReferenceKey) -> bool;
}

/// Somebody who does one of these procedures.
pub trait Doer {
    /// The way that they go now, if any.
    fn way(&self) -> Option<Way>;

    /// Asks for another way, and lets them go it. This counts as one of the searches that the game allows in a frame.
    fn set_out(&mut self, route: Route) -> Asked;

    /// Does something besides.
    fn act(&mut self, deed: Deed);

    /// Chooses how far and how long.
    fn random(&mut self) -> &mut Random;
}

/// The number of a way that somebody asked for. No other way has the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WayId(pub u32);

/// A way that somebody goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// Its number.
    pub id: WayId,
    /// How far they are with it.
    pub stage: Stage,
    /// How far it is to where they stop, in game units. 0 if that is not known.
    pub distance_left: f32,
    /// Whether it ends with [`Maneuver::Grab`].
    pub is_grab: bool,
}

/// How far somebody is with a [`Way`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stage {
    /// There is no such way, or they did not get to its end.
    Failed,
    /// It waits for its turn to be searched.
    Queued,
    /// They go it.
    Going,
    /// They are there.
    Arrived,
}

/// What came of asking for a way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The number of the way.
    pub id: WayId,
    /// Whether they go it. Who has no body in the world does not.
    pub is_accepted: bool,
}

/// Where somebody wants to go.
#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    /// On the ground.
    Walk(Walk),
    /// Through the air.
    Fly(Fly),
}

/// A way on the ground. It begins in the direction in which somebody looks, and leads around everybody. If there is no
/// better one, it may end before the goal.
#[derive(Clone, Debug, PartialEq)]
pub struct Walk {
    /// Where it leads.
    pub goal: Goal,
    /// How near is near enough, in game units.
    pub radius: f32,
    /// What it keeps away from.
    pub hazards: Vec<Hazard>,
    /// How they deal with doors.
    pub closed_doors: ClosedDoors,
    /// Whether they do not slow down at the goal.
    pub passes_goal: bool,
    /// Whether they go it as fast as they move now, whatever is usual for ways.
    pub keeps_speed: bool,
}

/// Where a [`Walk`] leads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// To a position in the same space.
    Near(Vec3),
    /// To an area.
    Place {
        /// The position.
        position: Vec3,
        /// Its cell, if that is known.
        cell: Option<Link<Cell>>,
        /// Its world. Rooms are in none.
        world: Option<Link<World>>,
        /// Where somebody has to look there, as an angle from north, and how exactly, both in radians.
        heading: Option<[f32; 2]>,
    },
    /// To the other side of a door.
    Behind(ReferenceKey),
    /// Anywhere, if it is so far away from all [hazards](Walk::hazards).
    Away(f32),
}

/// A way through the air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fly {
    /// Where it leads.
    pub position: Vec3,
    /// The cell of that, if it is known.
    pub cell: Option<Link<Cell>>,
    /// The world of that. Rooms are in none.
    pub world: Option<Link<World>>,
    /// How near is near enough, in game units. Below zero, that is up to who finds the way.
    pub radius: f32,
    /// What they do there.
    pub maneuver: Maneuver,
}

/// What somebody does at the end of a [`Fly`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Maneuver {
    /// They come to a halt.
    Halt,
    /// They fly to this distance, and do not say what comes then.
    Arrive,
    /// They hover.
    Hover {
        /// Where they look, as an angle from north in radians.
        heading: f32,
    },
    /// They circle around the position, as far away as the radius says.
    Orbit {
        /// Which way, if it matters.
        direction: Option<Turning>,
    },
    /// They grab somebody.
    Grab {
        /// Whom.
        target: ReferenceKey,
        /// Whether they fly through what is in their way.
        ignores_collisions: bool,
    },
}

/// Which way somebody circles, as the package says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Turning {
    /// Clockwise.
    Clockwise,
    /// Counterclockwise.
    Counterclockwise,
}

/// What somebody does besides going somewhere.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// Get up from furniture, or from where they perch. The game gives them a package for it.
    GetUp,
    /// Stand around: the action `ActionIdle`.
    StandAround,
    /// Stop the animation that they play.
    StopIdle,
    /// End the movement that they are in.
    EndMovement,
    /// Move as fast as the package says from now on.
    TakeSpeed,
    /// Let their animations know how fast they fly.
    AnimateSpeed,
    /// Look at a position.
    LookAt(Vec3),
    /// Shout that they flee.
    ShoutInFlight,
    /// Count as fleeing from now on, or not.
    CountAsFleeing(bool),
    /// Count as a guard who suspects the player from now on, or not.
    SuspectPlayer(bool),
    /// End what the game has made them do in between.
    EndInterruption,
    /// Begin to flee: a package for that interrupts theirs.
    Flee(made::Flight),
    /// Follow somebody and watch them: a package for that interrupts theirs.
    Watch {
        /// Whom.
        target: ReferenceKey,
        /// As long as they are here.
        while_in: Option<Value>,
        /// Until they are here.
        until_in: Option<Value>,
    },
    /// Warn somebody to leave: a package for that interrupts theirs.
    Warn(Warning),
    /// Count as who guards a thing, from this moment on. It has to be saved with the thing.
    GuardThing(ReferenceKey),
    /// Have this as the target of the package.
    TakeTarget(ReferenceKey),
    /// Begin to fly in this way, with its animation.
    BeginFlight(Flight),
    /// Fly in this way, without an animation.
    SetFlight(Flight),
    /// Kill somebody.
    Kill(ReferenceKey),
    /// Be somewhere else at once.
    Appear {
        /// Where.
        position: Vec3,
        /// The cell, if that is known.
        cell: Option<Link<Cell>>,
        /// The world. Rooms are in none.
        world: Option<Link<World>>,
        /// Where they look, as an angle from north in radians. Nothing if that stays as it is.
        heading: Option<f32>,
    },
}

/// Where somebody is put who comes near again in the middle of a package.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arrival {
    /// Anywhere that suits the procedure.
    Anywhere,
    /// Only where they can stand safely. That is never so in the air.
    Safe,
}

/// How far it is from one reference to another, squared.
///
/// There is no distance to what is absent, or somewhere else. Worlds that share their land count as one.
pub(in crate::packages) fn distance_squared(from: &Presence, to: &Presence, world: &impl Surroundings) -> Option<f32> {
    let share_land = || match (from.space, to.space) {
        (Some(Space::World(from)), Some(Space::World(to))) => from == to || world.land(from) == world.land(to),
        (from, to) => from == to,
    };
    (!to.is_absent && share_land()).then(|| (to.position - from.position).length_squared())
}

/// How far it is from one position to another. The squares are added up in the order of the original, so that the last
/// bit is the same.
fn distance(from: Vec3, to: Vec3) -> f32 {
    (to - from).xzy().length()
}

/// The reference, if it is still there.
pub(in crate::packages) fn there(
    reference: Option<ReferenceKey>,
    world: &impl Surroundings,
) -> Option<(ReferenceKey, Presence)> {
    let reference = reference?;
    Some((reference, world.presence(reference)?))
}

/// Whether somebody is in the same room or world as an area.
fn is_in_same_space(area: &Area, person: ReferenceKey, world: &impl Surroundings) -> bool {
    area.spot(world).is_some_and(|spot| world.presence(person).is_some_and(|person| person.space == spot.space))
}
