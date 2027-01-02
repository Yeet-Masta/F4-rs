//! Things in space that menus show: items that one turns, locks, books, and the glass on which a menu is.
//!
//! Each is on a [`Stage`] of its own in front of the picture, with a camera, lights and effects. The renderer draws
//! what [`Stages`] gives it, from the back to the front. Nothing here knows a mesh: a stage names the file that it
//! needs, and whoever loads models says how large the thing of a [`Showcase`] is.
//!
//! Places are in front of the camera: x to the right, y away from it, and z up.

pub mod lock;
pub mod showcase;
pub mod stage;
pub mod usual;
pub mod view;

pub use self::{
    showcase::Showcase,
    stage::{Stage, Stages},
};
