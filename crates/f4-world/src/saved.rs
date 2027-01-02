//! What a save says goes into the world, and comes out of it again.
//!
//! [`f4_save`] knows how saves are laid out, as plain data. Here that data and the running world are made out of each
//! other, each part by itself:
//!
//! - [`PlayerPlace`]: where the player is, and which cells are around them.
//! - [`SavedCells`]: what changed about cells, and who died.
//! - [`SavedZones`]: when the player was in which area with enemies.
//! - [`SavedReferences`]: objects and people, with what makes them special.
//! - [`SkyRest`]: the weather, as a [`Course`](crate::weather::Course).
//!
//! **Nothing that a save says about the world gets lost.** What it does not know yet, such as what people think, is kept
//! beside it as the save had it, and is in the next save again. The same goes for what belongs to a cell that was not
//! loaded since, or to a plugin that is gone. But a value that the world does know is never kept a second time. So
//! whatever the world does with it is in the next save.
//!
//! Some of what is kept names forms by their place in the save's list ([`f4_save::FormNumbers`]), so the next save has
//! to begin with that list.

mod cells;
mod extra;
mod order;
mod player;
mod reference;
mod references;
mod sky;
#[cfg(test)]
mod tests;
mod zones;

pub use self::{
    cells::{SavedCell, SavedCells},
    extra::{assembly, saved_mods},
    order::Order,
    player::PlayerPlace,
    references::{Loading, SavedForms, SavedReference, SavedReferences},
    sky::SkyRest,
    zones::{SavedZone, SavedZones},
};
