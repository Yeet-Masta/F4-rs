//! What the rest of the game knows about places and doors.

use std::fmt::Debug;

use f4_core::maths::Sphere;
use f4_forms::{Any, Link, navigation::Navigation, navmesh::Place};
use glam::Vec3;

/// How much of a cell there is at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Presence {
    /// Nothing of it.
    Away,
    /// Its objects and meshes are loaded.
    Loaded,
    /// It is a part of what the player can get to, and its actors move.
    Attached,
}

/// A door that leads to another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gateway {
    /// Where somebody stands who has come out of it, or wants to go in.
    pub here: Vec3,
    /// Where one comes out on the other side.
    pub there: Vec3,
    /// The cell on the other side.
    pub place: Place,
    /// The door on the other side.
    pub other_door: Link<Any>,
    /// Whether actors go through it only if other ways are much longer.
    pub is_expensive: bool,
}

/// Whether somebody can open a door.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passage {
    /// It is not locked, or they have what it takes to open it.
    Open,
    /// They can open it, but should only do so if there is hardly another way.
    LastResort,
    /// They cannot open it.
    Locked,
}

/// Answers what the meshes do not say.
///
/// Locks, keys and owners are in here too: [`Self::passage`] is asked for the actor that wants to go.
pub trait Surroundings: Debug + Sync {
    /// How much there is of a cell.
    fn presence(&self, place: Place) -> Presence;

    /// Where a door leads, or nothing if it leads nowhere.
    fn gateway(&self, door: Link<Any>) -> Option<Gateway>;

    /// Whether the actor can open a door.
    fn passage(&self, door: Link<Any>) -> Passage;

    /// What stands on a mesh and is in the way, such as furniture that was built there. One can walk through the edge of
    /// it, if there is no better way.
    fn obstacles(&self, mesh: Link<Navigation>) -> Vec<Sphere>;

    /// How high the water is at a position in a cell.
    fn water_height(&self, position: Vec3, place: Place) -> f32;
}
