//! Magic as a whole: a spell, an enchantment, a meal.

use std::mem;

use bitflags::bitflags;
use f4_forms::{
    Form, Forms, Link,
    actor_value::ActorValue,
    keyword::Keyword,
    magic::{Archetype, Casting, Delivery, Enchantment, Ingestible, Ingredient, Magic, MagicEffect, Spell, SpellKind},
    perk::{Perk, PerkEffect},
};

use super::{Associated, Effect, EffectFlags, resistance::value};

bitflags! {
    /// Bits of a spell that are known.
    struct SpellFlags: u32 {
        const HAS_FIXED_COST = 1;
        const IGNORES_WALLS = 1 << 19;
        const IGNORES_RESISTANCE = 1 << 20;
        const CANNOT_BE_ABSORBED = 1 << 21;
        const IGNORES_DUAL_CASTING = 1 << 23;
    }

    /// Bits of an enchantment that are known.
    struct EnchantmentFlags: u32 {
        const HAS_FIXED_COST = 1;
    }

    /// Bits of food, drugs and ingredients that are known.
    struct IngestibleFlags: u32 {
        const HAS_FIXED_COST = 1;
        const FOOD = 1 << 1;
        const MEDICINE = 1 << 16;
        const POISON = 1 << 17;
    }
}

/// The record that magic comes from.
#[derive(Clone, Copy, Debug)]
pub enum Source<'a> {
    /// A spell, which may also be an illness, an addiction or what a perk does.
    Spell(&'a Spell),
    /// What a weapon or armor does.
    Enchantment(&'a Enchantment),
    /// Food, a drink or a drug.
    Ingestible(&'a Ingestible),
    /// Something for a drug.
    Ingredient(&'a Ingredient),
}

impl<'a> From<&'a Spell> for Source<'a> {
    fn from(spell: &'a Spell) -> Self {
        Self::Spell(spell)
    }
}

impl<'a> From<&'a Enchantment> for Source<'a> {
    fn from(enchantment: &'a Enchantment) -> Self {
        Self::Enchantment(enchantment)
    }
}

impl<'a> From<&'a Ingestible> for Source<'a> {
    fn from(ingestible: &'a Ingestible) -> Self {
        Self::Ingestible(ingestible)
    }
}

impl<'a> From<&'a Ingredient> for Source<'a> {
    fn from(ingredient: &'a Ingredient) -> Self {
        Self::Ingredient(ingredient)
    }
}

impl<'a> Source<'a> {
    fn magic(self) -> &'a Magic {
        match self {
            Self::Spell(spell) => &spell.magic,
            Self::Enchantment(enchantment) => &enchantment.magic,
            Self::Ingestible(ingestible) => &ingestible.magic,
            Self::Ingredient(ingredient) => &ingredient.magic,
        }
    }

    /// Whether it is a spell with these flags.
    fn spell_has(self, flags: SpellFlags) -> bool {
        matches!(self, Self::Spell(spell) if SpellFlags::from_bits_retain(spell.flags).contains(flags))
    }

    /// Whether it is something to eat, drink or take with these flags.
    fn ingestible_has(self, flags: IngestibleFlags) -> bool {
        let bits = match self {
            Self::Ingestible(ingestible) => ingestible.flags,
            Self::Ingredient(ingredient) => ingredient.flags,
            Self::Spell(_) | Self::Enchantment(_) => 0,
        };
        IngestibleFlags::from_bits_retain(bits).contains(flags)
    }

    fn is_poison(self) -> bool {
        match self {
            Self::Spell(spell) => spell.kind == Some(SpellKind::Poison),
            Self::Enchantment(enchantment) => enchantment.kind == Some(SpellKind::Poison),
            Self::Ingestible(_) => self.ingestible_has(IngestibleFlags::POISON),
            Self::Ingredient(_) => false,
        }
    }
}

/// An object that may get an enchantment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enchantable {
    /// Armor and clothes.
    Armor,
    /// A staff, which casts its enchantment.
    Staff,
    /// Any other weapon.
    Weapon,
    /// Ammunition.
    Ammo,
    /// A person.
    Person,
    /// An explosion, for which any enchantment will do.
    Explosion,
}

/// A spell, an enchantment, food or a drug, with all of its effects.
#[derive(Clone, Debug)]
pub struct MagicItem<'a> {
    /// The record that it comes from.
    pub source: Source<'a>,
    /// What it does, in the order of the record.
    pub effects: Vec<Effect<'a>>,
    /// The actor value that protects from all of it: one for poison, and one for everything else. Effects can have
    /// [another one](Effect::resistance).
    pub resistance: Option<&'a Form<ActorValue>>,
}

impl<'a> MagicItem<'a> {
    /// Joins a record with its effects. As in the game, effects that do not exist are left out, and so is a second one
    /// that [adds up what somebody took](Effect::is_usage_monitor).
    pub fn new(source: impl Into<Source<'a>>, forms: &'a Forms) -> Self {
        let source = source.into();
        let mut has_usage_monitor = false;
        let mut is_kept =
            |effect: &Effect<'_>| !effect.is_usage_monitor() || !mem::replace(&mut has_usage_monitor, true);
        let effects = source.magic().effects.iter().filter_map(|applied| Effect::new(applied, forms));
        let effects = effects.filter(|effect| is_kept(effect)).collect();
        let resistance = if source.is_poison() { value::POISON } else { value::MAGIC };
        Self { source, effects, resistance: forms.get(Link::new(resistance)) }
    }

    /// What kind it is. Nothing if the record has a number without a meaning.
    pub fn kind(&self) -> Option<SpellKind> {
        match self.source {
            Source::Spell(spell) => spell.kind,
            Source::Enchantment(enchantment) => enchantment.kind,
            Source::Ingestible(_) => Some(SpellKind::Potion),
            Source::Ingredient(_) => Some(SpellKind::Wortcraft),
        }
    }

    /// How long it works.
    pub fn casting(&self) -> Option<Casting> {
        match self.source {
            Source::Spell(spell) => spell.casting,
            Source::Enchantment(enchantment) => enchantment.casting,
            Source::Ingestible(_) | Source::Ingredient(_) => Some(Casting::OnceStarted),
        }
    }

    /// Whom it reaches.
    pub fn delivery(&self) -> Option<Delivery> {
        match self.source {
            Source::Spell(spell) => spell.delivery,
            Source::Enchantment(enchantment) => enchantment.delivery,
            Source::Ingestible(_) | Source::Ingredient(_) => Some(Delivery::Caster),
        }
    }

    /// The cost that the record gives, if it does not follow from the effects.
    pub fn fixed_cost(&self) -> Option<i32> {
        let (is_fixed, cost) = match self.source {
            Source::Spell(spell) => (self.source.spell_has(SpellFlags::HAS_FIXED_COST), spell.cost),
            Source::Enchantment(enchantment) => {
                let flags = EnchantmentFlags::from_bits_retain(enchantment.flags);
                (flags.contains(EnchantmentFlags::HAS_FIXED_COST), enchantment.cost)
            }
            Source::Ingestible(ingestible) => {
                (self.source.ingestible_has(IngestibleFlags::HAS_FIXED_COST), ingestible.price)
            }
            Source::Ingredient(ingredient) => {
                (self.source.ingestible_has(IngestibleFlags::HAS_FIXED_COST), ingredient.cost)
            }
        };
        is_fixed.then_some(cost)
    }

    /// Whether it is poison, which one puts on weapons.
    pub fn is_poison(&self) -> bool {
        self.source.is_poison()
    }

    /// Whether it is food. Poisoned food is not.
    pub fn is_food(&self) -> bool {
        self.source.ingestible_has(IngestibleFlags::FOOD) && !self.is_poison()
    }

    /// Whether it is medicine.
    pub fn is_medicine(&self) -> bool {
        matches!(self.source, Source::Ingestible(_)) && self.source.ingestible_has(IngestibleFlags::MEDICINE)
    }

    /// Whether resistances do nothing against it.
    pub fn ignores_resistance(&self) -> bool {
        self.source.spell_has(SpellFlags::IGNORES_RESISTANCE)
    }

    /// Whether its area goes through walls.
    pub fn ignores_walls(&self) -> bool {
        self.source.spell_has(SpellFlags::IGNORES_WALLS)
    }

    /// Whether nobody can absorb it.
    pub fn cannot_be_absorbed(&self) -> bool {
        self.source.spell_has(SpellFlags::CANNOT_BE_ABSORBED)
    }

    /// Whether casting it with both hands changes nothing.
    pub fn ignores_dual_casting(&self) -> bool {
        self.source.spell_has(SpellFlags::IGNORES_DUAL_CASTING)
    }

    /// Whether it stays until something takes it away: illnesses, abilities and addictions.
    pub fn is_permanent(&self) -> bool {
        matches!(self.kind(), Some(SpellKind::Disease | SpellKind::Ability | SpellKind::Addiction))
    }

    /// Whether resistances, and how well it was cast, change how strong it is.
    pub fn strength_varies(&self) -> bool {
        let is_always_the_same =
            matches!(self.kind(), Some(SpellKind::Ability | SpellKind::Wortcraft | SpellKind::Addiction));
        let is_worn = self.kind() == Some(SpellKind::Enchantment) && self.casting() == Some(Casting::AsLongAsWorn);
        !self.ignores_resistance() && !is_always_the_same && !is_worn
    }

    /// Whether a trap can cast it: spells of which all effects need a touch.
    pub fn can_be_trap(&self) -> bool {
        self.kind() == Some(SpellKind::Spell)
            && self.effects.iter().all(|effect| effect.base.data.delivery == Some(Delivery::Touched))
    }

    /// Whether an object can have this enchantment.
    pub fn fits(&self, object: Enchantable) -> bool {
        match object {
            Enchantable::Armor => {
                self.casting() == Some(Casting::AsLongAsWorn) && self.delivery() == Some(Delivery::Caster)
            }
            Enchantable::Explosion => true,
            Enchantable::Staff => self.kind() == Some(SpellKind::StaffEnchantment),
            Enchantable::Weapon | Enchantable::Ammo | Enchantable::Person => {
                self.casting() == Some(Casting::OnceStarted) && self.delivery() == Some(Delivery::Touched)
            }
        }
    }

    /// How long the caster holds it, in seconds. 0 if the caster decides, or if it is not held.
    pub fn seconds_held(&self) -> f32 {
        match self.source {
            Source::Spell(spell) if spell.casting == Some(Casting::WhileHeld) => spell.cast_seconds,
            _ => 0.0,
        }
    }

    /// How far it reaches. 0 for what is not a spell.
    pub fn range(&self) -> f32 {
        if let Source::Spell(spell) = self.source { spell.range } else { 0.0 }
    }

    /// Whether it, or one of its effects, has this label.
    pub fn has_keyword(&self, keyword: Link<Keyword>) -> bool {
        self.source.magic().keywords.0.contains(&keyword)
            || self.effects.iter().any(|effect| effect.has_keyword(keyword))
    }

    /// Whether one of its effects is of this archetype.
    pub fn has_archetype(&self, archetype: Archetype) -> bool {
        self.effects.iter().any(|effect| effect.base.data.archetype == Some(archetype))
    }

    /// Whether it has this effect, unless that is disabled.
    pub fn has_effect(&self, effect: Link<MagicEffect>) -> bool {
        self.effects.iter().any(|other| other.base.id == effect.id && !other.is_disabled())
    }

    /// Whether one of its effects has at least one of these flags, apart from those that are disabled.
    pub fn has_any_flag(&self, flags: EffectFlags) -> bool {
        self.effects.iter().any(|effect| effect.flags().intersects(flags) && !effect.is_disabled())
    }

    /// Whether one of its effects works in an area, apart from those that are disabled.
    pub fn has_area(&self) -> bool {
        self.effects.iter().any(|effect| effect.area() > 0 && !effect.is_disabled())
    }

    /// Whether one of its effects is disabled.
    pub fn is_disabled(&self) -> bool {
        self.effects.iter().any(Effect::is_disabled)
    }

    /// Whether somebody appears through one of its effects.
    pub fn summons_somebody(&self) -> bool {
        self.effects.iter().filter_map(Effect::nature).any(|nature| nature.associated == Some(Associated::Person))
    }

    /// The longest duration of its effects, in seconds.
    pub fn longest_duration(&self) -> i32 {
        self.effects.iter().map(Effect::duration).fold(0, i32::max)
    }

    /// The largest area of its effects.
    pub fn largest_area(&self) -> i32 {
        self.effects.iter().map(Effect::area).fold(0, i32::max)
    }
}

/// The spells that a perk casts on whoever has it at this rank, counted from 1. They end with the next rank.
pub fn abilities(perk: &Perk, rank: u8) -> impl Iterator<Item = Link<Spell>> {
    perk.entries.iter().filter(move |entry| u32::from(entry.rank) + 1 == u32::from(rank)).filter_map(
        |entry| match entry.effect {
            PerkEffect::Ability(spell) => spell,
            PerkEffect::Quest(..) | PerkEffect::Change(_) => None,
        },
    )
}
