//! Shapes in which it is dangerous or good to be: how far apart two of them are, and whether they overlap.
//!
//! A [`Solid`] stands still. A [`Shape`] is a solid that may be [swept](Sweep) along a line, and what it covers on the
//! way belongs to it. So a shot is a ball swept along its flight, and the area that a turning gun can hit is a cone
//! swept twice.
//!
//! Lengths are in game units.

mod body;
mod boxes;
mod clusters;
mod groups;
mod lines;
mod pairs;
mod saved;
mod search;
mod solids;

pub use self::{
    body::{Body, CapsuleSizes},
    clusters::{Clusters, Place, clusters},
    groups::{Group, Member},
    lines::{Line, Part, Segment},
    pairs::{Shape, Sweep, first_touch},
    solids::{AlignedBox, Capsule, Cone, HalfSpace, OrientedBox, Solid},
};
