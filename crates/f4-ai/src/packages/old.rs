//! What people do for packages that have no steps of their own.
//!
//! No plugin has such packages any more, but the game still [makes some](super::made) itself. What somebody does is an
//! [`Action`](super::rules::kind::Action), and that is a few [`Step`](steps::Step)s, one after the other.

pub mod along;
pub mod aside;
pub mod custom;
pub mod deeds;
pub mod flee;
pub mod follow;
pub mod followers;
pub mod going;
pub mod guard;
pub mod in_sight;
pub mod keep_away;
pub mod land;
pub mod lists;
pub mod pursue;
pub mod steps;
pub mod teammates;
#[cfg(test)]
mod tests;
pub mod trail;
pub mod travel;
pub mod warn;
pub mod watch_fight;
