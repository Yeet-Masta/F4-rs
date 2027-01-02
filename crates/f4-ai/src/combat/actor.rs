//! What a fight is for somebody in the world: whom they attack and help, how they begin to fight and stop, and what an
//! attack makes them do.
//!
//! - [`attacked`]: what somebody does who was attacked.
//! - [`enmity`]: who is an enemy of whom now, and who helps whom.
//! - [`entry`]: how somebody begins to fight, and how it ends.
//! - [`facing`]: where somebody aims, and from where they shoot and look.
//! - [`hands`]: how far somebody's attacks have come, and what they can begin now.
//!
//! The fight itself belongs to a [`Fighter`](super::controller::Fighter), which is only there while somebody fights.

pub mod attacked;
pub mod enmity;
pub mod entry;
pub mod facing;
pub mod hands;
