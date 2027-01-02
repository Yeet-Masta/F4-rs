//! What all workbenches have in common, and the question before something is made there.
//!
//! - [`Host`] is what the menus need from the rest of the game.
//! - [`station`] has what the menus do: the lists of what can be made and what that takes, sounds, and how one leaves.
//! - [`parts`] has what those add that change parts of things.
//! - [`sources`] says whose things can be used.
//! - [`confirm`] is the menu with the question.

pub mod confirm;
mod host;
mod look;
pub mod parts;
pub mod sources;
pub(in crate::menus) mod station;

pub use confirm::Amount;
pub use host::{Choice, Host, Kind, Need, NeededPerk, Pace, Texts, View, WorkSound};
pub use station::Grip;
