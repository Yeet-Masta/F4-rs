//! Buying from a merchant and selling to them.
//!
//! Nothing changes hands while the player chooses. What they want is in a [`Basket`], and [`BarterMenu`] shows it in the
//! list of whoever would get it. When the player agrees, [`Host::perform`] gets what the deal does, one [`Deed`] after
//! the other.

mod basket;
mod host;
mod menu;
#[cfg(test)]
mod tests;
mod view;

pub use basket::{Basket, Chosen, Way};
pub use host::{Deed, Host, Investment, Question};
pub use menu::{BarterMenu, COLORED, kind};
pub use view::View;
