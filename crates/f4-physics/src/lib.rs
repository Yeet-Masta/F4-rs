//! Physics: collisions, the solver, how characters move through the world, and cloth.
//!
//! [`Physics`] is what the rest of the game asks for. A port of the original's engine or another one can stand
//! behind it, and nothing outside this crate knows which. All lengths are in the game's units, all times in
//! seconds and all masses in kilograms; an engine that wants meters converts inside.
//!
//! A body does not know what it belongs to. Whoever adds one keeps its [`BodyKey`] and what it stands for.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod body;
mod cast;
pub mod character;
pub mod cloth;
pub mod debris;
pub mod debug;
pub mod describe;
mod distance;
pub mod engine;
pub mod event;
mod form;
mod hull;
mod layers;
mod mass;
pub mod profile;
pub mod query;
mod question;
pub mod shape;
mod size;
mod tree;
mod world;

use f4_core::maths::Transform;
use glam::Quat;

pub use self::{
    body::{Body, BodyState, Change, Filter, Joint, Motion, Pose, System, Velocity},
    character::{Character, CharacterState, Stance, Steering},
    engine::Engine,
    event::{Broken, Event},
    hull::Polyhedron,
    layers::Layers,
    query::{Hit, Near, Ray, Sought, Sweep},
    shape::{Bounds, Material, Shape},
    world::World,
};

/// How many of the game's units a meter has, which is what the original's physics engine counts in.
pub const METER: f32 = 69.99125;

slotmap::new_key_type! {
    /// A body in a world of [`Physics`].
    pub struct BodyKey;
    /// Bodies that were added together as one [`System`], with their joints.
    pub struct SystemKey;
    /// A character that walks in a world of [`Physics`].
    pub struct CharacterKey;
}

/// One world of things that move and collide, such as a room, or everything outside.
///
/// Questions take `&self` and can be asked by many threads at once. Everything else takes `&mut self`, so jobs
/// that run side by side collect their [`Change`]s, and one thread makes them in a fixed order. That keeps results
/// the same in each run, and is what the original's queue of deferred commands is for.
///
/// Keys of what is gone are no error: a question finds nothing, and a change does nothing.
pub trait Physics: Send + Sync {
    /// Adds bodies with their joints, such as what a mesh has, a wall that a script made, or a dead person.
    ///
    /// `place` moves, turns and scales all of them. They get one [group](Filter::group), which is new unless the first of
    /// them has one or is in a layer that shares one.
    fn add(&mut self, system: &System, place: &Transform) -> SystemKey;

    /// Takes a system with all its bodies out of the world.
    fn remove(&mut self, system: SystemKey);

    /// The bodies of a system, in the order of [`System::bodies`].
    ///
    /// A mesh names its bodies by their place in this list.
    fn bodies(&self, system: SystemKey) -> &[BodyKey];

    /// Where a body is and what it does.
    fn body(&self, body: BodyKey) -> Option<BodyState>;

    /// Changes one thing about a body.
    fn change(&mut self, body: BodyKey, change: Change);

    /// Takes the joints away that hold a body to its system, as for a limb that comes off.
    fn sever(&mut self, body: BodyKey);

    /// Lets the joints of a ragdoll pull its bodies towards a pose, or lets go of it with nothing.
    ///
    /// This is how somebody is hit and goes on walking. Bodies that should follow a pose exactly are
    /// [moved there](Change::MoveTo) instead.
    fn drive(&mut self, system: SystemKey, drive: Option<&Drive>);

    /// The first thing that a ray meets.
    fn ray(&self, ray: &Ray) -> Option<Hit>;

    /// Adds everything that a ray meets to `hits`, the nearest first.
    fn ray_all(&self, ray: &Ray, hits: &mut Vec<Hit>);

    /// The first thing that a moving shape meets.
    fn sweep(&self, sweep: &Sweep<'_>) -> Option<Hit>;

    /// Adds everything that a moving shape meets to `hits`, the nearest first.
    fn sweep_all(&self, sweep: &Sweep<'_>, hits: &mut Vec<Hit>);

    /// Adds the closest points of everything near a shape to `hits`, the nearest first.
    ///
    /// What the shape is inside of has a negative distance.
    fn closest(&self, near: &Near<'_>, hits: &mut Vec<Hit>);

    /// Adds the bodies whose bounds touch `bounds` to `bodies`, in an order that is the same in each run.
    fn bodies_in(&self, bounds: Bounds, sought: Sought, bodies: &mut Vec<BodyKey>);

    /// Adds somebody who walks.
    fn add_character(&mut self, character: &Character, pose: Pose) -> CharacterKey;

    /// Takes a character out of the world.
    fn remove_character(&mut self, character: CharacterKey);

    /// Where a character is and what it stands on.
    fn character(&self, character: CharacterKey) -> Option<CharacterState>;

    /// Says how a character wants to move from now on.
    ///
    /// The next [steps](Self::step) do it, and stop it where something is in its way.
    fn steer(&mut self, character: CharacterKey, steering: &Steering);

    /// Puts a character somewhere else at once, or makes it another size.
    fn replace_character(&mut self, character: CharacterKey, settings: &Character, pose: Pose);

    /// Lets one step of time pass, and adds what happened to `events`, in an order that is the same in each run.
    ///
    /// The caller divides the time of a frame into steps, and can move bodies and read poses between two of them.
    fn step(&mut self, seconds: f32, events: &mut Vec<Event>);
}

/// A pose that the joints of a ragdoll pull towards.
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// How each body should be turned in the world, in the order of [`System::bodies`].
    pub rotations: Vec<Quat>,
    /// How hard the joints pull, from 0 for not at all to 1 for as hard as they can.
    pub strength: f32,
}
