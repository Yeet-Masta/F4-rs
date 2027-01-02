//! What merchants offer, what it costs, and what a deal does.
//!
//! [`factions::vendors`](crate::factions::vendors) says who sells when, and what. Here are their things:
//!
//! - [`offer`] puts all that a merchant sells into one list: what they carry, what is in their containers, and what
//!   lies in their shop.
//! - [`prices`] says what each thing costs the player, or brings them.
//! - [`deals`] moves things and caps when both have agreed.
//! - [`opening`] says with whom the player trades when a script or the console wants it.

pub mod deals;
pub mod offer;
pub mod opening;
pub mod prices;
#[cfg(test)]
mod tests;

pub use deals::{Shop, Taken};
pub use offer::{Lying, Offer};
pub use prices::Prices;
