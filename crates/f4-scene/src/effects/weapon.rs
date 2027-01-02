//! Magic and blood on weapons.

use f4_core::maths::Sphere;
use f4_forms::shader::EffectShader;
use glam::Vec3;

use crate::temporary::blood::{Blood, BloodSettings};

/// The bone of somebody that a weapon hangs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// That of torches and of what the left hand casts.
    Left,
    /// That of weapons.
    Right,
}

impl Hand {
    /// Where to look for the weapon that magic is on. Bows are in the left hand.
    pub fn of(is_bow: bool, casts_left: bool) -> Self {
        if is_bow || casts_left { Self::Left } else { Self::Right }
    }
}

/// What of a weapon magic hangs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Root {
    /// The shape for the blood on it, or the bone if the weapon has none.
    Blood,
    /// What hangs on the bone first, which is the weapon.
    Weapon,
}

impl Root {
    /// What a shader needs.
    pub fn of(shader: Option<&EffectShader>) -> Self {
        if shader.is_some_and(|shader| shader.flags & EffectShader::USES_BLOOD != 0) {
            Self::Blood
        } else {
            Self::Weapon
        }
    }
}

/// How far particles on a weapon are from its root at most, from the sphere around the weapon.
pub fn extent(root: Vec3, bound: &Sphere) -> f32 {
    bound.center.distance(root) + bound.radius
}

/// The blood on all weapons. `K` names the model of one.
#[derive(Clone, Debug, PartialEq)]
pub struct Weapons<K> {
    /// In the order in which they got some first.
    weapons: Vec<(K, Blood)>,
}

impl<K> Default for Weapons<K> {
    fn default() -> Self {
        Self { weapons: Vec::new() }
    }
}

impl<K: Copy + PartialEq> Weapons<K> {
    /// The blood on a weapon, which is none at first.
    pub fn blood(&mut self, weapon: K, settings: &BloodSettings) -> &mut Blood {
        let place = self.weapons.iter().position(|(other, _)| *other == weapon).unwrap_or(self.weapons.len());
        if place == self.weapons.len() {
            self.weapons.push((weapon, Blood::new(settings)));
        }
        &mut self.weapons[place].1
    }

    /// Lets time go on, and gives the weapons that are clean now.
    pub fn update(&mut self, seconds: f32, settings: &BloodSettings) -> Vec<K> {
        let clean = self.weapons.extract_if(.., |(_, blood)| !blood.update(seconds, settings));
        clean.map(|(weapon, _)| weapon).collect()
    }

    /// Takes all blood off a weapon, as when it is put away.
    pub fn clean(&mut self, weapon: K) {
        self.weapons.retain(|(other, _)| *other != weapon);
    }

    /// Takes all blood off all weapons, as before a save is loaded.
    pub fn clean_all(&mut self) {
        self.weapons.clear();
    }

    /// All weapons with blood, and how much there is on each.
    pub fn iter(&self) -> impl Iterator<Item = (K, f32)> {
        self.weapons.iter().map(|(weapon, blood)| (*weapon, blood.amount()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clean_weapon_is_forgotten() {
        let settings = BloodSettings::default();
        let mut weapons = Weapons::default();
        weapons.blood('a', &settings).add(0.5, &settings);
        weapons.blood('b', &settings).add(0.25, &settings);
        weapons.blood('a', &settings).add(0.25, &settings);
        assert_eq!(weapons.iter().collect::<Vec<_>>(), [('a', 0.75), ('b', 0.25)]);
        weapons.clean('a');
        assert_eq!(weapons.update(10.0, &settings), []);
        assert_eq!(weapons.update(2.5, &settings), ['b']);
    }

    #[test]
    fn bows_are_in_the_left_hand() {
        assert_eq!(
            [(true, false), (false, true), (false, false)].map(|(bow, left)| Hand::of(bow, left)),
            [Hand::Left, Hand::Left, Hand::Right]
        );
        assert_eq!(extent(Vec3::ZERO, &Sphere { center: Vec3::new(3.0, 4.0, 0.0), radius: 2.0 }), 7.0);
    }
}
