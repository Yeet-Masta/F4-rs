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
//! | [`land`] | The answers to both of these questions, and more, from the meshes that are loaded |
//! | [`line`] | Who waits for a path, and for whom it is |
//! | [`ahead`] | Looking for the next path while somebody is still on the last one |
//! | [`exits`] | Where somebody can begin who gets up from furniture |
//! | [`landing`] | Markers in a world at which those who fly come down |
//! | [`papers`] | Requests and paths in saves |
//! | [`on_mesh`] | Walking without the physics, far away |
//! | [`facing`] | Whether somebody looks at another one |
//! | [`jail`] | Followers of a player who goes to jail |

pub mod ahead;
pub mod crash;
pub mod doors;
pub mod exits;
pub mod facing;
pub mod flight;
pub mod goer;
pub mod jail;
pub mod land;
pub mod landing;
pub mod leap;
pub mod line;
pub mod news;
pub mod on_mesh;
pub mod papers;
pub mod safe_place;
pub mod spot;
#[cfg(test)]
mod tests;
