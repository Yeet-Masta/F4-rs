//! Taking things out of a container and putting them in.
//!
//! The same menu is for pockets, companions, power armor, and for loading what shoots things.

mod access;
mod line;
mod menu;
#[cfg(test)]
mod tests;
mod transfer;

pub use access::{Access, Companion, Mode, Side, is_explosive};
pub use line::{Line, Load};
pub use menu::{ContainerMenu, Ending, EquipCheck, Host, Opening, Purse, TakingAll, View, kind};
pub use transfer::{Acquired, Container, Deed, Exchange, Move, Outcome, Reason, Refusal, Transfer, Visit, Wish};
