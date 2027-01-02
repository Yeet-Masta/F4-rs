//! The weapon that somebody has out: drawing it, loading it, holding it, aiming and shooting.
//!
//! Each part keeps a small type of its own, so that whoever owns people can keep it beside them:
//!
//! - [`drawing`]: taking a weapon out and putting it away, and when one [does not see](Hidden) it.
//! - [`loading`]: the rounds in a weapon, loading it, and what a shot takes.
//! - [`holding`]: lowering a gun near a wall, and relaxing after a while.
//! - [`sights`]: aiming down the sights, and looking out from behind a corner for it. Steadying the weapon.
//! - [`shooting`]: what one shot sets off, in order, and how strong a weapon is that was [charged](shooting::Charging).
//! - [`muzzle`]: from where a shot comes, and in which direction it leaves.
//! - [`sounds`]: the sounds of shots, and of a weapon that only hums.
//! - [`torch`]: when somebody takes a light into their other hand.
//! - [`shouts`]: shouts, which the game itself does not use.
//!
//! What others have to do goes to [`Others`] as [`Deed`]s, in the order of the original.

mod deeds;
pub mod drawing;
mod hidden;
pub mod holding;
pub mod loading;
pub mod muzzle;
pub mod shooting;
pub mod shouts;
pub mod sights;
pub mod sounds;
pub mod torch;

pub use self::{
    deeds::{Action, Deed, Others},
    hidden::{Hidden, Reason},
};

use f4_forms::equipment::{WeaponKind, WeaponStats};

/// What weapons can do, as bits of [`WeaponStats::flags`], as far as [`Weapon`](f4_forms::equipment::Weapon) does not
/// name them.
pub mod traits {
    /// One loads one round more each time, as by turning a crank.
    pub const LOADS_ROUND_BY_ROUND: u32 = 1 << 3;
    /// The longer the player holds the trigger, the stronger the shot.
    pub const CHARGES_BEFORE_SHOT: u32 = 1 << 9;
    /// No empty cases fall out of it.
    pub const DROPS_NO_CASES: u32 = 1 << 24;
}

/// Whether a weapon has any of these flags.
fn has(weapon: &WeaponStats, flag: u32) -> bool {
    weapon.flags & flag != 0
}

/// Whether one throws or lays it, and has none of it left afterwards.
fn is_thrown(weapon: &WeaponStats) -> bool {
    matches!(weapon.kind, Some(WeaponKind::Grenade | WeaponKind::Mine))
}
