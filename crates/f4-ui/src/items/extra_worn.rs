//! All that somebody wears together, and the best of what they have.

use std::collections::BTreeMap;

use f4_forms::{
    Forms, Link,
    equipment::{Armor, WeaponKind},
    keyword::Keyword,
};

use super::{
    Judge, Object, Thing,
    figures::{Figures, armor_rating},
};
use crate::movie::{Movie, Value};

/// The parts of the body that a menu shows with what protects them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyPlace {
    /// All of the body, below other armor.
    Under,
    /// The left leg, above other clothes. So are the next four.
    LeftLeg,
    /// The right leg.
    RightLeg,
    /// The left arm.
    LeftArm,
    /// The right arm.
    RightArm,
    /// The chest.
    Chest,
    /// The top of the head.
    Head,
    /// The eyes.
    Eyes,
    /// The face below the eyes.
    Face,
}

impl BodyPlace {
    /// All of them, in the order in which the menu shows them.
    pub const ALL: [Self; 9] = [
        Self::Under,
        Self::LeftLeg,
        Self::RightLeg,
        Self::LeftArm,
        Self::RightArm,
        Self::Chest,
        Self::Head,
        Self::Eyes,
        Self::Face,
    ];

    /// Whether some armor is for this place.
    ///
    /// The frame of power armor counts as worn below the rest. `frame` is its label (`PowerArmorFrameKeyword_DO`).
    pub fn is_covered_by(self, armor: &Armor, frame: Option<Link<Keyword>>) -> bool {
        let covers = |parts: u32| armor.body_parts & parts != 0;
        match self {
            Self::Under => {
                covers(0b11111 << 6) || frame.is_some_and(|frame| armor.equipment.keywords.0.contains(&frame))
            }
            Self::LeftLeg => covers(1 << 14),
            Self::RightLeg => covers(1 << 15),
            Self::LeftArm => covers(1 << 12),
            Self::RightArm => covers(1 << 13),
            Self::Chest => covers(1 << 11),
            // Hats cover the hair or have a place of their own.
            Self::Head => covers(1 | 1 << 16),
            Self::Eyes => covers(1 << 17),
            // Only what covers both chin and mouth, and no beard.
            Self::Face => covers(1 << 18) && covers(1 << 19),
        }
    }

    /// Which places something is for. Only armor is for some.
    pub fn of(object: Object<'_>, frame: Option<Link<Keyword>>) -> [bool; Self::ALL.len()] {
        let Object::Armor(armor) = object else { return [false; Self::ALL.len()] };
        Self::ALL.map(|place| place.is_covered_by(&armor.data, frame))
    }
}

/// What rivals with what to be the best of its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rivals {
    /// Guns.
    Guns,
    /// Bows.
    Bows,
    /// Weapons for two hands that are no guns.
    TwoHanded,
    /// Ammunition.
    Ammo,
    /// Armor whose first part of the body is this one.
    Armor(u8),
}

impl Rivals {
    /// What something rivals with. Grenades, mines, and what one holds in one hand do not count, nor does armor for no
    /// part of the body.
    pub fn of(object: Object<'_>) -> Option<Self> {
        match object {
            Object::Ammo(_) => Some(Self::Ammo),
            Object::Armor(armor) => {
                Some(armor.data.body_parts.trailing_zeros() as u8).filter(|&first| first < 32).map(Self::Armor)
            }
            Object::Weapon(weapon) => match weapon.data.stats.kind? {
                WeaponKind::Gun => Some(Self::Guns),
                WeaponKind::Bow => Some(Self::Bows),
                WeaponKind::TwoHandSword | WeaponKind::TwoHandAxe => Some(Self::TwoHanded),
                WeaponKind::HandToHand
                | WeaponKind::OneHandSword
                | WeaponKind::Dagger
                | WeaponKind::OneHandAxe
                | WeaponKind::Mace
                | WeaponKind::Staff
                | WeaponKind::Grenade
                | WeaponKind::Mine => None,
            },
            _ => None,
        }
    }
}

/// The best things of each kind, by their places: what does or stops most, and of several the one that costs most. If
/// that is the same too, the first one counts.
///
/// `ammo_damage` gives the damage of ammunition without a weapon.
pub fn best_of_each(
    things: &[Thing<'_>],
    judge: &(impl Judge + ?Sized),
    ammo_damage: impl Fn(&Thing<'_>) -> f32,
    forms: &Forms,
) -> BTreeMap<Rivals, usize> {
    let worth = |thing: &Thing<'_>| {
        let amount = match thing.object {
            Object::Weapon(_) => thing.weapon(forms).map(|weapon| judge.damage(&weapon, thing.item.health())),
            Object::Armor(_) => thing.armor(forms).map(|armor| (armor_rating(thing, &armor, judge) + 0.5).floor()),
            _ => Some(ammo_damage(thing)),
        };
        (amount.unwrap_or(0.0), thing.price)
    };
    let mut best: BTreeMap<Rivals, (usize, (f32, i32))> = BTreeMap::new();
    for (place, thing) in things.iter().enumerate() {
        let Some(rivals) = Rivals::of(thing.object) else { continue };
        let new = worth(thing);
        let old = best.entry(rivals).or_insert((place, new));
        if old.1.0 < new.0 || old.1.0 == new.0 && old.1.1 < new.1 {
            *old = (place, new);
        }
    }
    best.into_iter().map(|(rivals, (place, _))| (rivals, place)).collect()
}

/// Marks the best things in a movie's list, whose entries are in the same order as the things.
pub fn show_best(best: &BTreeMap<Rivals, usize>, entries: &[Value], movie: &mut dyn Movie) {
    for entry in best.values().filter_map(|&place| entries.get(place)) {
        if let Value::Object(entry) = entry {
            movie.set_member(entry, "bestInClass", Value::Bool(true));
        }
    }
}

/// How much damage of each kind all weapons together do that somebody holds. Nothing if they hold none.
pub fn damage_of_worn(things: &[Thing<'_>], judge: &(impl Judge + ?Sized), forms: &Forms) -> Option<Figures> {
    let weapons = things.iter().filter(|thing| thing.is_worn() && matches!(thing.object, Object::Weapon(_)));
    weapons.map(|weapon| Figures::damage(weapon, judge, forms)).reduce(Figures::and)
}

/// How much all armor stops that somebody wears, and how much of it does so at each [`BodyPlace`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Protection {
    /// All together.
    pub total: Figures,
    /// At each place. Armor for several places is there several times.
    pub places: [Figures; BodyPlace::ALL.len()],
}

impl Protection {
    /// What protects somebody with these things. `frame` is as for [`BodyPlace::is_covered_by`].
    pub fn of_worn(
        things: &[Thing<'_>],
        frame: Option<Link<Keyword>>,
        judge: &(impl Judge + ?Sized),
        forms: &Forms,
    ) -> Self {
        let mut protection = Self::default();
        for thing in things.iter().filter(|thing| thing.is_worn()) {
            protection.total.add_resistance(thing, judge, forms);
            for (figures, covers) in protection.places.iter_mut().zip(BodyPlace::of(thing.object, frame)) {
                if covers {
                    figures.add_resistance(thing, judge, forms);
                }
            }
        }
        protection
    }
}
