//! What the player keeps, apart from what every actor has.
//!
//! - [`SavedPlayer`]: all of it as a save has it. Its default is what the player has before a game begins.
//! - [`resting`]: whether they may sleep or wait, and what begins and ends with it.
//! - [`TapePlayer`]: the holotape that they listen to.
//! - [`PipBoyLight`]: the light of the Pip-Boy, or the lamp that they wear.
//! - [`Lockouts`]: terminals that they cannot try again for a while.
//! - [`Radar`]: containers that glow for them, with a perk.
//! - [`Senses`]: how they see that they are badly hurt.
//! - [`travel`]: putting them somewhere else, the last safe place, and the markers of the map.
//! - [`region`]: the sounds, the music and the borders around them.
//!
//! What they know of quests is in [`quests::Journal`](crate::quests::Journal), what they heard in
//! [`dialogue::Memory`](crate::dialogue::memory::Memory), and how they get better in [`progress`](crate::progress).

pub mod holotape;
pub mod light;
pub mod lockouts;
pub mod radar;
pub mod region;
pub mod resting;
pub mod saved;
pub mod senses;
pub mod travel;

pub use self::{
    holotape::TapePlayer, light::PipBoyLight, lockouts::Lockouts, radar::Radar, resting::Resting, saved::SavedPlayer,
    senses::Senses,
};
