//! How much damage a weapon does and how much armor stops, kind by kind, as menus show it.

use f4_forms::{
    FormId, Forms, Link,
    actor_value::ActorValue,
    combat::DamageType,
    instance::{MadeArmor, MadeWeapon},
    magic::{Archetype, Enchantment, MagicEffect},
};

use super::{Judge, Thing};

/// Kinds of damage, each with the picture that a card has for it. Some share one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Bullets, blades and blows.
    Physical = 1,
    /// Poison.
    Poison,
    /// Fire.
    Fire,
    /// Lasers, plasma and electricity.
    Energy,
    /// Cold.
    Cold,
    /// Radiation.
    Radiation,
}

impl Kind {
    /// All of them, in the order in which cards show them.
    pub const ALL: [Self; 6] = [Self::Physical, Self::Poison, Self::Fire, Self::Energy, Self::Cold, Self::Radiation];

    /// The kind of damage that an actor value protects from, if it has a picture.
    pub fn of_resistance(value: FormId) -> Option<Self> {
        Some(match value.0 {
            // The values for electricity, magic and energy, and the two for radiation from food and from outside.
            0x2e3 => Self::Physical,
            0x2e4 => Self::Poison,
            0x2e5 => Self::Fire,
            0x2e6 | 0x2e8 | 0x2eb => Self::Energy,
            0x2e7 => Self::Cold,
            0x2e9 | 0x2ea => Self::Radiation,
            _ => return None,
        })
    }

    fn of_damage(link: Link<DamageType>, forms: &Forms) -> Option<Self> {
        Self::of_resistance(forms.get(forms.get(link)?.data.resistance?)?.id)
    }
}

/// So much of each [`Kind`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Figures([f32; Kind::ALL.len()]);

impl Figures {
    /// How much damage a weapon does. Anything else does none.
    pub fn damage(thing: &Thing<'_>, judge: &(impl Judge + ?Sized), forms: &Forms) -> Self {
        let mut figures = Self::default();
        if let Some(weapon) = thing.weapon(forms) {
            figures.add_damage(thing, &weapon, judge, forms);
        }
        figures
    }

    fn add_damage(&mut self, thing: &Thing<'_>, weapon: &MadeWeapon<'_>, judge: &(impl Judge + ?Sized), forms: &Forms) {
        let usual = judge.damage(weapon, thing.item.health());
        self.add_if_any(usual);

        let factor = judge.added_damage_factor(weapon);
        for &(link, amount) in weapon.damage_types.iter() {
            let Some(kind) = Kind::of_damage(link, forms) else { continue };
            let added = amount as i32 as f32 * factor * judge.damage_type_factor(weapon, link);
            // The original adds the usual damage once more to what a part adds of the same kind.
            self.add(kind, if kind == Kind::Physical { added + usual } else { added });
        }

        let own = weapon.form.data.equipment.enchantment;
        let own = own.or_else(|| thing.item.enchantment.map(|(enchantment, _)| enchantment));
        let projectile = weapon.shooting.and_then(|shooting| forms.get(shooting.projectile?));
        let explosion = projectile.and_then(|projectile| forms.get(projectile.data.explosion?));
        let of_explosion = explosion.and_then(|explosion| Some(Link::new(explosion.data.enchantment?.id)));
        for enchantment in weapon.additions.enchantments.iter().copied().chain(own).chain(of_explosion) {
            self.add_enchantment(enchantment, judge, forms);
        }
    }

    fn add_enchantment(&mut self, link: Link<Enchantment>, judge: &(impl Judge + ?Sized), forms: &Forms) {
        let Some(enchantment) = forms.get(link) else { return };
        for applied in &enchantment.data.magic.effects {
            let Some(effect) = forms.get(applied.effect).filter(|effect| !is_hidden(&effect.data)) else { continue };
            let magnitude =
                if effect.data.flags & MagicEffect::HAS_NO_MAGNITUDE == 0 { applied.magnitude } else { 0.0 };
            let magnitude = judge.enchantment_strength(link, magnitude);
            let kind = resistance_to(&effect.data, forms).and_then(|value| Kind::of_resistance(value.id));
            if let Some(kind) = kind.filter(|_| magnitude > 0.0) {
                self.add(kind, magnitude);
            }
        }
    }

    /// How much armor stops. Anything else stops nothing.
    pub fn resistance(thing: &Thing<'_>, judge: &(impl Judge + ?Sized), forms: &Forms) -> Self {
        let mut figures = Self::default();
        figures.add_resistance(thing, judge, forms);
        figures
    }

    /// Adds what some more armor stops.
    pub fn add_resistance(&mut self, thing: &Thing<'_>, judge: &(impl Judge + ?Sized), forms: &Forms) {
        let Some(armor) = thing.armor(forms) else { return };
        let usual = armor_rating(thing, &armor, judge);
        self.add_if_any(usual);
        for &(link, amount) in armor.damage_types.iter() {
            let Some(kind) = Kind::of_damage(link, forms) else { continue };
            let added = amount as i32 as f32;
            // As for weapons, the usual resistance counts twice then.
            self.add(kind, if kind == Kind::Physical { added + usual } else { added });
        }
    }

    /// How much of each kind there is, in the order of the pictures, also where that is nothing.
    pub fn iter(&self) -> impl Iterator<Item = (Kind, f32)> {
        Kind::ALL.into_iter().zip(self.0)
    }

    /// How much there is of a kind.
    pub fn of(&self, kind: Kind) -> f32 {
        self.iter().find_map(|(other, amount)| (other == kind).then_some(amount)).unwrap_or(0.0)
    }

    /// All kinds together.
    pub fn total(&self) -> f32 {
        self.0.iter().fold(0.0, |sum, amount| sum + amount)
    }

    /// This and other figures together.
    pub(super) fn and(self, other: Self) -> Self {
        Self(std::array::from_fn(|place| self.0[place] + other.0[place]))
    }

    fn add(&mut self, kind: Kind, amount: f32) {
        if let Some((_, sum)) = Kind::ALL.into_iter().zip(&mut self.0).find(|(other, _)| *other == kind) {
            *sum += amount;
        }
    }

    /// Adds usual damage, or what protects from it, unless it is next to nothing.
    fn add_if_any(&mut self, amount: f32) {
        const NEXT_TO_NOTHING: f32 = 0.0001;
        if amount.abs() > NEXT_TO_NOTHING {
            self.add(Kind::Physical, amount);
        }
    }
}

/// How much of usual damage armor stops, in whole points.
pub(super) fn armor_rating(thing: &Thing<'_>, armor: &MadeArmor<'_>, judge: &(impl Judge + ?Sized)) -> f32 {
    let factor = match judge.armor_factor() {
        0.0 => 1.0,
        factor => factor,
    };
    let health = thing.item.health().filter(|health| *health > 1.0).unwrap_or(1.0);
    let rating = (f32::from(armor.rating) + judge.armor_bonus(armor, health)) * factor;
    // Without the sum, what is a little below 0 would become -0.
    judge.armor_rating(armor, rating.ceil() + 0.0)
}

/// Whether menus do not show an effect.
pub(super) fn is_hidden(effect: &MagicEffect) -> bool {
    const IS_HIDDEN: u32 = 1 << 15;
    effect.flags & IS_HIDDEN != 0
}

/// The actor value that protects from an effect. That of a kind of damage counts, and not what the effect says.
fn resistance_to(effect: &MagicEffect, forms: &Forms) -> Option<Link<ActorValue>> {
    if effect.archetype == Some(Archetype::Damage) {
        forms.get(Link::<DamageType>::new(effect.associated?.id))?.data.resistance
    } else {
        effect.resistance
    }
}
