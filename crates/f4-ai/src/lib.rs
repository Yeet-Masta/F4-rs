//! What people and creatures do: their values, what they have to do over the day, how they move, whom they notice and
//! how they fight.
//!
//! What is known about an actor is cut by topic and not kept in one large struct: each topic is a small type, by
//! `f4_world::ActorKey`, and one module alone changes it. What the AI wants from others, such as to fire a weapon or
//! to say a line, it gives to its caller as a list of requests.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod combat;
pub mod conditions;
pub mod conversation;
pub mod detection;
pub mod extra;
pub mod faces;
pub mod interaction;
pub mod levels;
pub mod life;
pub mod lists;
pub mod looking;
pub mod movement;
pub mod packages;
pub mod perks;
pub mod values;
