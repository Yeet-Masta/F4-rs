//! Belts that carry along what lies on them, and motors that turn things such as fans.
//!
//! Scripts give them to a thing, and meshes can have a belt of their own. Both stay with the thing when its cell goes, so
//! whoever brings a thing into the world again has to start them again.

use f4_core::name::Name;
use f4_physics::{
    BodyKey, Change, Engine, METER, Physics, Velocity,
    engine::rules::{self, Rules},
};
use glam::Vec3;

use super::CellPhysics;
use crate::body::Bodies;

/// A belt, which moves what lies on it although it stays where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Belt {
    /// The object of the mesh whose bodies are the belt, with all that is below it.
    pub target: Name,
    /// How far it goes in a second, in meters. It is seen from its bodies, and turns with them.
    pub velocity: Vec3,
    /// Whether it runs.
    pub is_on: bool,
    /// Whether it runs the other way.
    pub is_reversed: bool,
}

/// A motor, which turns a body around the axes of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motor {
    /// The object of the mesh whose body it turns.
    pub target: Name,
    /// How fast it turns the body at most around each axis, in radians a second. Around an axis with a number below 0 it
    /// does not turn at all.
    pub speed: Vec3,
    /// How strongly it turns: how much of that speed it gives to something with an inertia of 1 in each second. Below 0, it
    /// turns the other way.
    pub strength: f32,
    /// Whether it runs.
    pub is_on: bool,
}

/// A motor that runs in a world.
#[derive(Clone, Copy, Debug)]
pub(super) struct Turning {
    body: BodyKey,
    motor: Motor,
}

impl Belt {
    /// The object of a mesh that is a belt.
    const BELT: &str = "ConveyorBeltsNode";
    /// The object of a mesh that says how fast its belt is: as far as it is from its parent, in units of the game.
    const VELOCITY: &str = "ConveyorBeltVelocityNode";

    /// The belt that a mesh has by itself. It is there as soon as the thing is, unless a script has given it another one.
    pub fn of_mesh(thing: &Bodies) -> Option<Self> {
        let target = Name::new(Self::BELT);
        thing.find(target)?;
        let velocity = thing.find(Name::new(Self::VELOCITY)).and_then(|part| thing.parts().get(part));
        let velocity = velocity.map_or(Vec3::ZERO, |part| part.place().translation / METER);
        Some(Self { target, velocity, is_on: true, is_reversed: false })
    }

    /// How its surface moves now.
    fn surface(&self) -> Option<rules::Belt> {
        let velocity = if self.is_reversed { -self.velocity } else { self.velocity };
        self.is_on.then_some(rules::Belt::Straight { velocity })
    }
}

impl Motor {
    /// Turns a body for a step of so many seconds. [`CellPhysics::update`] does this for all motors that
    /// [run](CellPhysics::run_motor).
    pub fn turn(&self, engine: &mut Engine, body: BodyKey, seconds: f32) {
        /// Weaker ones do nothing.
        const WEAKEST: f32 = 0.0001;
        /// How fast something turns at once that rested, in radians a second. Otherwise it would go on resting.
        const START: Vec3 = Vec3::new(0.0, 0.0, 0.219_911_48);

        let is_there = engine.details(body).is_some_and(|body| body.is_added);
        if !self.is_on || !is_there || self.strength.is_nan() || self.strength.abs() <= WEAKEST {
            return;
        }
        let Some(state) = engine.body(body) else { return };
        let mut spin = state.velocity.angular;
        if !state.is_awake {
            spin = if self.strength < 0.0 { -START } else { START };
            engine.change(body, Change::Velocity(Velocity { angular: spin, ..state.velocity }));
            engine.change(body, Change::Wake);
        }
        let is_slower = spin.abs().cmplt(self.speed);
        let torque = Vec3::select(is_slower, self.speed, Vec3::ZERO) * self.strength;
        engine.change(body, Change::Turn(torque * seconds * METER * METER));
    }
}

impl CellPhysics {
    /// Lets the surfaces of a thing in the world move as a belt says, or stand still if it is off. This is to be called
    /// again whenever something about the belt has changed.
    ///
    /// Nothing happens if the thing does not have the object.
    pub fn run_belt(&mut self, thing: &Bodies, belt: &Belt) {
        self.set_surface(thing, belt, belt.surface());
    }

    /// Takes a belt away from a thing.
    pub fn stop_belt(&mut self, thing: &Bodies, belt: &Belt) {
        self.set_surface(thing, belt, None);
    }

    fn set_surface(&mut self, thing: &Bodies, belt: &Belt, surface: Option<rules::Belt>) {
        /// Most surfaces of a body have its first material. The original knows no others here.
        const MATERIAL: u16 = 0;

        let Some(part) = thing.find(belt.target) else { return };
        for body in thing.bodies_below(&self.engine, part) {
            let rules = Rules { belt: surface, ..self.engine.rules(body, MATERIAL) };
            self.engine.set_rules(body, MATERIAL, rules);
        }
    }

    /// Lets a motor turn a body of a thing in the world from the next step on, in place of any other motor that it has.
    ///
    /// Nothing happens if the thing does not have the object, or that has no body.
    pub fn run_motor(&mut self, thing: &Bodies, motor: &Motor) {
        let Some(body) = self.driven(thing, motor) else { return };
        let motor = *motor;
        match self.motors.iter_mut().find(|known| known.body == body) {
            Some(known) => known.motor = motor,
            None => self.motors.push(Turning { body, motor }),
        }
    }

    /// Takes a motor away from a thing.
    pub fn stop_motor(&mut self, thing: &Bodies, motor: &Motor) {
        let body = self.driven(thing, motor);
        self.motors.retain(|known| Some(known.body) != body);
    }

    fn driven(&self, thing: &Bodies, motor: &Motor) -> Option<BodyKey> {
        thing.body(&self.engine, thing.find(motor.target)?)
    }
}

impl Turning {
    /// Turns the body for a step.
    pub(super) fn turn(&self, engine: &mut Engine, seconds: f32) {
        self.motor.turn(engine, self.body, seconds);
    }

    /// Whether its body still exists.
    pub(super) fn is_there(&self, engine: &Engine) -> bool {
        engine.details(self.body).is_some()
    }
}
