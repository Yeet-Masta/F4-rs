//! The world of physics that a cell has, and how it goes on with the game.
//!
//! Outside, all cells share one [`CellPhysics`], whose middle moves along with the player. Each room has one of its own. Only
//! that of the cell where the player is goes on.
//!
//! # A frame
//!
//! 1. [`Pace::begin_frame`] says how many [`Steps`] there are, once time is known.
//! 2. While many things are worked on side by side, changes of bodies are written into [`Commands`].
//! 3. [`Springs`](f4_physics::engine::carry) get their targets from the eyes of the player.
//! 4. [`Commands::run`], then [`CellPhysics::update`] with everybody who [listens](Listener).
//! 5. [`visits`], [`impacts`] and [`edge`] hear of what happened, and [`rest`] says what it means for things that their
//!    bodies [woke or rest](CellPhysics::stirs).
//!
//! What happens in a step, in this order: listeners hear of it, springs pull, motors turn, bodies are touched, listeners
//! hear of that, bodies are pushed apart and go on, and listeners hear of its end.

mod belts;
mod center;
mod commands;
#[cfg(test)]
mod device_tests;
pub mod edge;
mod flight;
pub mod impacts;
mod pace;
pub mod rest;
#[cfg(test)]
mod tests;
mod things;
pub mod visits;
mod winds;

use f4_physics::{
    BodyKey, Engine, Event, Layers, METER, Physics,
    engine::{Space, carry::Spring},
};
use glam::Vec3;
use slotmap::SecondaryMap;

pub use self::{
    belts::{Belt, Motor},
    commands::{Command, Commands},
    flight::Flight,
    pace::{ClothSteps, Pace, Steps},
    winds::{PhysicsWindSettings, Winds},
};

use self::{belts::Turning, center::Roaming};

/// The bodies of a room, or those outside around the player.
#[derive(Debug)]
pub struct CellPhysics {
    /// The bodies.
    pub engine: Engine,
    /// Whether it goes on. A room that the player has left stands still, and a command of the console stops everything.
    pub is_on: bool,
    /// What the player and magic hold, in the order in which they took it. [`hold`](Self::hold) adds to it.
    pub springs: Vec<Spring>,
    /// How its middle follows the player, if it does.
    roaming: Option<Roaming>,
    flights: SecondaryMap<BodyKey, Flight>,
    /// What turns bodies, in the order in which it began.
    motors: Vec<Turning>,
    stirs: Vec<(BodyKey, Stir)>,
}

/// What a body did in the last frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stir {
    /// It rested, and moves now.
    Woke,
    /// It came to rest.
    Rested,
}

/// When a step is in its frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// Which part of the time of the frame is over when the step ends. What an animation moves has to be that far on its way.
    pub part: f32,
    /// How long the step is, in seconds.
    pub seconds: f32,
}

/// Somebody who does something before and after steps, such as characters and limp bodies.
///
/// All listeners hear of one thing before any hears of the next.
pub trait Listener {
    /// A frame with its steps begins. There may be none.
    fn before_all(&mut self, _: &mut Engine) {}

    /// A step begins.
    fn before_step(&mut self, _: &mut Engine, _: Moment) {}

    /// All contacts of a step are known, and nothing has moved yet.
    fn between(&mut self, _: &mut Engine, _: Moment) {}

    /// Everything has moved.
    fn after_step(&mut self, _: &mut Engine, _: Moment) {}

    /// All steps of the frame are over.
    fn after_all(&mut self, _: &mut Engine) {}
}

impl CellPhysics {
    /// How long the sides of the world of a room are, in units of the game. No room is as large.
    pub const SIZE_OF_ROOM: f32 = 3250.0 * METER;

    /// The world of a room, around the middle of everything in it.
    pub fn of_room(layers: Layers, center: Vec3) -> Self {
        Self::new(layers, Space { size: Self::SIZE_OF_ROOM, ..Space::EXTERIOR }, center, None)
    }

    /// The world outside, around a point. How high that is does not count.
    pub fn outside(layers: Layers, center: Vec3) -> Self {
        Self::new(layers, Space::EXTERIOR, center.with_z(0.0), Some(Roaming::default()))
    }

    fn new(layers: Layers, space: Space, center: Vec3, roaming: Option<Roaming>) -> Self {
        let mut engine = Engine::new(layers, space);
        // The middle is always one of a cell of the grid, which begins in the middle of the world.
        engine.recenter(center);
        let (springs, motors, stirs) = (Vec::new(), Vec::new(), Vec::new());
        Self { engine, is_on: true, springs, roaming, flights: SecondaryMap::new(), motors, stirs }
    }

    /// Whether it belongs to a room, and not to all that is outside.
    pub fn is_room(&self) -> bool {
        self.roaming.is_none()
    }

    /// Moves the middle of the world outside along, if somebody has gone so far from it that it is worth it. Returns the
    /// bodies that are outside of it then, which nothing can touch any more. Of these, the [edge](edge::Edge::update) brings
    /// back what moves, and the original forgets about the others until their cell goes.
    ///
    /// The game asks for this whenever other cells are loaded, with the middle of them.
    pub fn follow(&mut self, center: Vec3) -> Vec<BodyKey> {
        let new = self.roaming.as_ref().and_then(|roaming| roaming.follow(self.engine.center(), center));
        new.map(|new| self.engine.recenter(new)).unwrap_or_default()
    }

    /// Lets go of everything that springs hold. It wakes, so that it falls.
    pub fn drop_all(&mut self) {
        for spring in self.springs.drain(..) {
            self.engine.change(spring.body, f4_physics::Change::Wake);
            self.engine.set_gentle(spring.body, false);
        }
    }

    /// Takes a body with a spring. What is carried does not push heavy things.
    pub fn hold(&mut self, spring: Spring) {
        self.engine.set_gentle(spring.body, true);
        self.springs.push(spring);
    }

    /// Does all steps of a frame. Tells `pace` whether there was anything to go on.
    pub fn update(
        &mut self,
        pace: &mut Pace,
        steps: &Steps,
        listeners: &mut [&mut dyn Listener],
        events: &mut Vec<Event>,
    ) {
        self.stirs.clear();
        if !self.is_on || steps.seconds <= 0.0 {
            return;
        }
        pace.went_on(steps);
        let Self { engine, springs, flights, motors, stirs, .. } = self;
        springs.retain(|spring| engine.details(spring.body).is_some());
        flights.retain(|body, _| engine.details(body).is_some());
        motors.retain(|motor| motor.is_there(engine));
        // The next step should find what is carried where the player looks now.
        if steps.count == 0 {
            springs.iter().for_each(|spring| spring.pull_between(engine, steps.time));
        }
        listeners.iter_mut().for_each(|listener| listener.before_all(engine));
        for moment in steps.moments() {
            listeners.iter_mut().for_each(|listener| listener.before_step(engine, moment));
            springs.iter_mut().for_each(|spring| spring.pull(engine, steps.seconds));
            motors.iter().for_each(|motor| motor.turn(engine, steps.seconds));
            engine.begin_step(steps.seconds, events);
            listeners.iter_mut().for_each(|listener| listener.between(engine, moment));
            engine.end_step(events);
            stirs.extend(engine.roused().iter().map(|&body| (body, Stir::Woke)));
            stirs.extend(engine.rested().iter().map(|&body| (body, Stir::Rested)));
            listeners.iter_mut().for_each(|listener| listener.after_step(engine, moment));
        }
        listeners.iter_mut().for_each(|listener| listener.after_all(engine));
    }

    /// Which bodies woke and came to rest in the last frame, in this order. One can be there more than once.
    pub fn stirs(&self) -> &[(BodyKey, Stir)] {
        &self.stirs
    }
}
