//! What a save says goes into the rules of the game, and comes out of them again. [`f4_world::saved`] does the same for
//! the world.
//!
//! - [`Globals`]: the numbers that scripts and conditions share.
//! - [`SavedInventory`]: what somebody has, as an [`Inventory`](crate::inventory::Inventory).
//! - What the player did so far: [`Statistics::saved`](crate::statistics::Statistics::saved) and
//!   [`load`](crate::statistics::Statistics::load).

mod globals;
mod inventory;
#[cfg(test)]
mod tests;

pub use self::{globals::Globals, inventory::SavedInventory};
