//! Procedures of people who walk with others, or about: to travel, to
//! follow, to escort, to patrol, to wander and to pursue.

pub mod escort;
pub mod follow;
pub mod order;
pub mod patrol;
pub mod route;
pub mod saves;
pub mod start;
pub mod travel;
pub mod wander;
pub mod warp;

use crate::life::Movement;

/// The same movement, but running.
fn running(movement: Movement) -> Movement {
    movement.difference(Movement::WALKS) | Movement::RUNS
}

/// The same movement, but walking.
fn walking(movement: Movement) -> Movement {
    movement.difference(Movement::RUNS) | Movement::WALKS
}
