//! What a fight is for somebody in the world: whom they attack and help, how they begin to fight and stop, and what an
//! attack makes them do.
//!
//! - [`attacked`]: what somebody does who was attacked.
//! - [`enmity`]: who is an enemy of whom now, and who helps whom.
//! - [`entry`]: how somebody begins to fight, and how it ends.
//! - [`facing`]: where somebody aims, and from where they shoot and look.
//! - [`hands`]: how far somebody's attacks have come, and what they can begin now.
//! - [`player`]: whom the player fights, and whether they are in combat.
//! - [`status`]: what others see of somebody's fight, and what else it means for them.
//! - [`strength`]: how much damage somebody does, and what follows from it.
//!
//! The fight itself belongs to a [`Fighter`](super::controller::Fighter), which is only there while somebody fights.

pub mod attacked;
pub mod enmity;
pub mod entry;
pub mod facing;
pub mod hands;
pub mod player;
pub mod status;
pub mod strength;
