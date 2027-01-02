//! Magic that enchants the weapons in somebody's hands for a time.

use f4_forms::{FormId, Link};
use f4_world::ActorKey;

use super::{Deeds, Step};
use crate::magic::active::{ActiveEffect, Affected, EffectKey, ValueKind, ValueWork, World};

/// The value that says how fast the weapon in the right hand is, which is in the first slot.
const RIGHT_SPEED: FormId = FormId(0x312);
/// The same for the weapon in the left hand.
const LEFT_SPEED: FormId = FormId(0x341);

/// Why somebody cannot cast magic, which only its kind knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    /// Time is slow already (`sMagicSlowTimeNoRecast`).
    TimeIsSlow,
    /// They hold something by telekinesis already (`sMagicTelekinesisNoRecast`).
    HoldsSomething,
    /// They have no weapon out (`sMagicEnhanceWeaponNoWeapon`).
    NoWeapon,
    /// All of their weapons are enchanted (`sMagicEnhanceWeaponWeaponEnchanted`).
    WeaponIsEnchanted,
}

impl Obstacle {
    /// What keeps somebody from enchanting their weapons.
    pub(super) fn for_weapons<D: Deeds + ?Sized>(world: &D, who: ActorKey) -> Option<Self> {
        let weapons = world.weapons(who);
        if weapons.is_empty() || !world.has_weapon_out(who) {
            Some(Self::NoWeapon)
        } else if weapons.iter().all(|weapon| weapon.enchantment.is_some()) {
            Some(Self::WeaponIsEnchanted)
        } else {
            None
        }
    }
}

impl<W: World> Affected<'_, W> {
    /// The enchantment that an effect gives.
    fn enchantment(&self, step: &Step<'_>) -> Option<FormId> {
        let form = step.effect.base.data.associated?;
        self.rules.forms.enchantments.get(form.id).map(|enchantment| enchantment.id)
    }

    /// Enchants the weapons that are not, and makes them faster. Gives whether it could be done.
    fn enchant_weapons(&mut self, key: EffectKey) -> bool {
        let Some(step) = self.step_of(key) else { return false };
        let (Some(enchantment), Some(target)) = (self.enchantment(&step), step.target) else { return false };
        let weapons = self.world.weapons(target);
        for weapon in weapons.iter().filter(|weapon| weapon.enchantment.is_none()) {
            self.world.enchant(target, weapon.slot, Some(enchantment));
        }
        let has = |is_right: bool| weapons.iter().any(|weapon| (weapon.slot == 0) == is_right);
        let [right, left] = [RIGHT_SPEED, LEFT_SPEED].map(Link::new);
        let (value, second) = match (has(true), has(false)) {
            (true, false) => (right, None),
            (false, true) => (left, None),
            _ => (right, Some(left)),
        };
        self.change_work(key, |work| {
            work.value = Some(value);
            if let ValueKind::Enchants { second: other, .. } = &mut work.kind {
                *other = second;
            }
        });
        true
    }

    /// Gives whether the effect goes on.
    pub(super) fn start_enchanting(&mut self, key: EffectKey) -> bool {
        let works = self.enchant_weapons(key);
        if !works {
            self.end(key, true);
        }
        works
    }

    /// Weapons get their enchantments back after loading. Gives whether the effect goes on.
    pub(super) fn finish_loading_weapons(&mut self, key: EffectKey) -> bool {
        let enchants = self.is_on_weapons(key);
        let is_active = self.effects.get(key).is_some_and(ActiveEffect::is_active);
        !(enchants && is_active) || self.start_enchanting(key)
    }

    pub(super) fn finish_enchanting(&mut self, step: &Step<'_>) {
        let Some(target) = step.target else { return };
        let enchantment = self.enchantment(step);
        for weapon in self.world.weapons(target) {
            if weapon.enchantment == enchantment {
                self.world.enchant(target, weapon.slot, None);
            }
        }
    }

    /// Somebody took another weapon, which ends what magic did to the one before.
    pub fn weapon_was_changed(&mut self) {
        for key in self.effects.keys() {
            if self.is_on_weapons(key) {
                self.end(key, true);
            }
        }
    }

    /// Somebody put their weapons away. Those that magic made faster lose their enchantment at once.
    pub fn weapon_was_put_away(&mut self) {
        for key in self.effects.keys() {
            let Some(ValueWork { value, kind: ValueKind::Enchants { second, .. }, .. }) = self.value_of(key) else {
                continue;
            };
            let target = self.effects.get(key).and_then(|active| self.world.actor(active.target));
            let left = Some(Link::new(LEFT_SPEED));
            let is_first_right = value != left && second != left;
            let hands = [Some(is_first_right), second.map(|_| !is_first_right)];
            for (target, is_right) in hands.into_iter().flatten().filter_map(|is_right| Some((target?, is_right))) {
                let weapons = self.world.weapons(target);
                let held = weapons.iter().find(|weapon| (weapon.slot == 0) == is_right);
                if let Some(held) = held {
                    self.world.enchant(target, held.slot, None);
                }
            }
            self.end(key, true);
        }
    }

    fn is_on_weapons(&self, key: EffectKey) -> bool {
        self.value_of(key).is_some_and(|work| matches!(work.kind, ValueKind::Enchants { .. }))
    }
}
