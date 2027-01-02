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
//! - [`stances`]: how high somebody is in each pose, which their animations say for what they hold.
//! - [`torch`]: when somebody takes a light into their other hand.
//! - [`shouts`]: shouts, which the game itself does not use.
//!
//! [`Armed`] has all of it for one person.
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
pub mod stances;
pub mod torch;

pub use self::{
    deeds::{Action, Deed, Others},
    hidden::{Hidden, Reason},
};

use f4_ai::combat::{aim::Spread, attacks::EquipIndex};
use f4_forms::{
    Link,
    equipment::{WeaponKind, WeaponStats},
    instance::MadeWeapon,
    sound::SoundMapping,
};
use glam::Vec3;

use self::{
    holding::Hold,
    loading::Magazine,
    shouts::Shout,
    sounds::{Firing, Hum},
    torch::TorchTime,
};

/// What is kept about the weapons of somebody near the player. `V` is how whoever plays sounds names one.
#[derive(Clone, Debug, PartialEq)]
pub struct Armed<V> {
    /// The weapons in their hands, in the order in which they were taken.
    weapons: Vec<(EquipIndex, InHand<V>)>,
    /// Whether one sees the weapons.
    pub hidden: Hidden,
    /// How they hold a gun.
    pub hold: Hold,
    /// When they think about a light again.
    pub torch: TorchTime,
    /// Their shout.
    pub shout: Shout,
    /// How many shots they fired since the last one with a trace. See
    /// [`next_tracer`](crate::projectile::launch::next_tracer).
    pub shots_since_trace: u8,
    /// Whether a mine of theirs lies somewhere.
    pub has_planted_explosive: bool,
    /// Where a weapon was when they began to strike, in the right hand and in any other, so that one knows how it moves.
    pub places: [Vec3; 2],
}

impl<V> Default for Armed<V> {
    fn default() -> Self {
        Self {
            weapons: Vec::new(),
            hidden: Hidden::default(),
            hold: Hold::default(),
            torch: TorchTime::default(),
            shout: Shout::default(),
            shots_since_trace: 0,
            has_planted_explosive: false,
            places: [Vec3::ZERO; 2],
        }
    }
}

/// What is kept about a weapon while it is in a hand.
#[derive(Clone, Debug, PartialEq)]
pub struct InHand<V> {
    /// What is loaded.
    pub magazine: Magazine,
    /// How far its shots go astray at the moment. Nothing for a weapon that always hits where one aims.
    pub spread: Option<Spread>,
    /// The sounds of its shots.
    pub sounds: Option<Link<SoundMapping>>,
    /// Those sounds while they are heard.
    pub firing: Firing<V>,
    /// Its sound while nothing happens.
    pub hum: Hum<V>,
}

impl<V> InHand<V> {
    /// A weapon that was just taken. It is empty until somebody loads it.
    ///
    /// Its labels choose the sounds, for the player together with the label for the player.
    pub fn new(weapon: &MadeWeapon<'_>, sounds: Option<Link<SoundMapping>>) -> Self {
        Self {
            magazine: Magazine::default(),
            spread: weapon.aim.as_deref().map(|aim| Spread::new(*aim)),
            sounds,
            firing: Firing::default(),
            hum: Hum::default(),
        }
    }
}

impl<V> Armed<V> {
    /// The weapons, in the order in which they were taken.
    pub fn weapons(&self) -> impl Iterator<Item = (EquipIndex, &InHand<V>)> {
        self.weapons.iter().map(|(index, weapon)| (*index, weapon))
    }

    /// The same, to change them.
    pub fn weapons_mut(&mut self) -> impl Iterator<Item = (EquipIndex, &mut InHand<V>)> {
        self.weapons.iter_mut().map(|(index, weapon)| (*index, weapon))
    }

    /// The weapon that is held somewhere.
    pub fn get(&self, index: EquipIndex) -> Option<&InHand<V>> {
        self.weapons().find(|(other, _)| *other == index).map(|(_, weapon)| weapon)
    }

    /// The same, to change it.
    pub fn get_mut(&mut self, index: EquipIndex) -> Option<&mut InHand<V>> {
        self.weapons_mut().find(|(other, _)| *other == index).map(|(_, weapon)| weapon)
    }

    /// Takes a weapon into a hand.
    pub fn take(&mut self, index: EquipIndex, weapon: InHand<V>) {
        self.weapons.push((index, weapon));
    }

    /// Lays down what is held somewhere. Gives it, as its sounds have to end.
    pub fn lay_down(&mut self, index: EquipIndex) -> Option<InHand<V>> {
        let place = self.weapons.iter().position(|(other, _)| *other == index)?;
        Some(self.weapons.remove(place).1)
    }
}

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

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::*;

    fn loaded_with(rounds: u32) -> InHand<u32> {
        InHand {
            magazine: Magazine { ammo: Some(FormId(7)), rounds },
            spread: None,
            sounds: None,
            firing: Firing::default(),
            hum: Hum::default(),
        }
    }

    #[test]
    fn each_hand_keeps_a_weapon_of_its_own() {
        let [right, left] = [EquipIndex(0), EquipIndex(2)];
        let mut armed = Armed::default();
        armed.take(left, loaded_with(1));
        armed.take(right, loaded_with(6));
        assert_eq!(armed.weapons().map(|(index, _)| index).collect::<Vec<_>>(), [left, right]);

        if let Some(weapon) = armed.get_mut(right) {
            weapon.magazine.rounds -= 1;
        }
        assert_eq!(armed.get(right), Some(&loaded_with(5)));
        assert_eq!(armed.get(left), Some(&loaded_with(1)));

        assert_eq!(armed.lay_down(left), Some(loaded_with(1)));
        assert_eq!(armed.lay_down(left), None);
        assert_eq!(armed.weapons().count(), 1);
    }
}
