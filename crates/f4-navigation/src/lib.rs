//! How actors find their way: the navmesh and the search for paths in it.
//!
//! [`Meshes`] has the meshes that are loaded. [`Meshes::triangle_below`] says where somebody stands on one of them,
//! [`Search::triangles`] which triangles lead to a goal, and [`Search::line`] how to walk through these.

#![forbid(unsafe_code)]

mod angle;
mod circle;
mod line;
mod locate;
mod meshes;
mod open;
mod plane;
mod queue;
mod ray;
mod search;
#[cfg(test)]
mod test_floor;
pub mod walk;
mod walker;

pub use self::{
    line::{Goal, Line, PathPoint},
    locate::{Closest, Reach},
    meshes::{BrokenMesh, EdgeAt, Location, MeshKey, Meshes, TriangleAt},
    search::{Route, Search},
    walker::{ClosedDoors, Moves, PathSettings, Preference, Surface, Walker},
};
