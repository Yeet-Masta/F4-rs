//! Somebody goes somewhere: what they ask for, what they do about what happens on the way, and what if there is no way.
//!
//! The [controller](super::controller) of somebody looks after the path and the steps. Here is who tells it where to go,
//! and who hears of what it cannot do by itself:
//!
//! | Module | What |
//! |---|---|
//! | [`goer`] | The request for a path, out of race, size, speed, keys and the kind of goal |
//! | [`flight`] | Taking off, hovering, landing and acting in the air |
//! | [`crash`] | Falling out of the sky |
//! | [`news`] | New paths, collisions, and legs that change their direction |
//! | [`doors`] | Doors on the way |
//! | [`leap`] | Being put to another place at once, alone or with everybody who belongs to somebody |
//! | [`safe_place`] | A place where one can stand, for who was put somewhere |
//! | [`spot`] | On which triangle somebody stands |
//! | [`on_mesh`] | Walking without the physics, far away |
//! | [`facing`] | Whether somebody looks at another one |
//! | [`jail`] | Followers of a player who goes to jail |

pub mod crash;
pub mod doors;
pub mod facing;
pub mod flight;
pub mod goer;
pub mod jail;
pub mod leap;
pub mod news;
pub mod on_mesh;
pub mod safe_place;
pub mod spot;
#[cfg(test)]
mod tests;
