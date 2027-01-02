//! Taking things out of a container and putting them in.
//!
//! The same menu is for pockets, companions, power armor, and for loading what shoots things.

mod access;
pub mod colors;
mod host;
mod line;
mod menu;
#[cfg(test)]
mod tests;
mod transfer;
mod view;

pub use access::{Access, Companion, Mode, Side, is_explosive};
pub use host::{Ending, EquipCheck, Host, Opening, Purse, TakingAll};
pub use line::{Line, Load};
pub use menu::{ContainerMenu, kind};
pub(super) use menu::{EXAMINE, Inspecting, ROOT, SortedList, VIGNETTE, kind_with_lists, message, tab};
pub use transfer::{Acquired, Container, Deed, Exchange, Move, Outcome, Reason, Refusal, Transfer, Visit, Wish};
pub use view::View;
