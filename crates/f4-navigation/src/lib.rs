//! How actors find their way: the navmesh and the search for paths in it.
//!
//! [`PathBuilder::build`] makes a [`Path`] for a [`Request`]. It puts these together, which also work alone:
//!
//! - [`Map`] knows all meshes, also those that are not loaded. [`Map::stand`] says on which one somebody is, and
//!   [`MapSearch::route`] over which meshes and through which doors a way leads.
//! - [`Meshes`] has the meshes that are loaded. [`Meshes::triangle_below`] says where somebody stands on one of them,
//!   [`Search::triangles`] which triangles lead to a goal, and [`Search::line`] how to walk through these.
//!
//! What the meshes do not say, such as who can open which door, comes from [`Surroundings`].

#![forbid(unsafe_code)]

mod angle;
pub mod avoid;
mod border;
mod circle;
pub mod controller;
mod curves;
mod doors;
pub mod follow;
mod line;
mod locate;
mod map;
mod meshes;
mod open;
mod path;
mod plane;
mod queue;
mod ray;
pub mod requests;
mod search;
mod spline;
mod surroundings;
#[cfg(test)]
mod test_floor;
#[cfg(test)]
mod test_world;
pub mod walk;
mod walker;

pub use f4_forms::navmesh::EdgeKind;

pub use self::{
    avoid::{Hazard, HazardKind},
    line::{Action, Footing, Goal, Line, PathPoint},
    locate::{Closest, Reach},
    map::{Map, MapRoute, MapSearch, Stand, place_around},
    meshes::{BrokenMesh, EdgeAt, Location, MeshKey, Meshes, TriangleAt},
    path::{Allowance, Destination, Facing, Outcome, Path, PathBuilder, Remark, Request, Severity, Start, Stop},
    queue::Queue,
    ray::Crossing,
    search::{Route, Search},
    spline::Spline,
    surroundings::{Gateway, Passage, Presence, Surroundings},
    walker::{ClosedDoors, Moves, PathSettings, Preference, Surface, Walker},
};
