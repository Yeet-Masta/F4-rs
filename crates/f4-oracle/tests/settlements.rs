//! Settlements: made-up ones have the same numbers, the same lines and the same power as in the game.
//!
//! The game makes its references, lists and grids itself, and its own functions fill them. Stand-ins answer what is
//! not part of a settlement: actor values, keywords, and what the world of physics finds.

#[path = "settlements/building.rs"]
mod building;
#[path = "settlements/original.rs"]
mod original;
#[path = "settlements/placement.rs"]
mod placement;
#[path = "settlements/power.rs"]
mod power;
#[path = "settlements/resources.rs"]
mod resources;
#[path = "settlements/snapping.rs"]
mod snapping;
