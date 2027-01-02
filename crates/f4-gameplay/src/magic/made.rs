//! Magic that was made while the game ran: what somebody brewed, and what they enchanted.
//!
//! Each has a number that begins with `FF`, as all forms do that no plugin has. What was brewed is there as long as
//! something uses it. This game has no way left to brew or to enchant, and no save of the owner has any of it. But
//! saves have a place for it, and mods may use that.

use std::collections::BTreeMap;

use f4_forms::{
    FormId, Forms, Link,
    condition::Conditions,
    magic::{AppliedEffect, Casting, Delivery, Enchantment, Ingestible, Magic, SpellKind},
};
use f4_save::item::{CreatedMagic, CreatedMagicItem, MagicEffect};

use super::{Costs, Effect, Source};

/// The flag of something to drink that is poison.
const POISON: u32 = 1 << 17;

/// What comes before the name of the first effect in the name of something brewed.
#[derive(Clone, Copy, Debug)]
pub struct Prefixes<'a> {
    /// `sCreatedPotionNamePrefix`, for what one drinks.
    pub potion: &'a str,
    /// `sCreatedPoisonNamePrefix`, for poison.
    pub poison: &'a str,
}

impl Default for Prefixes<'_> {
    fn default() -> Self {
        Self { potion: "Potion of ", poison: "Poison of " }
    }
}

/// All magic that was made while the game ran.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MadeMagic {
    weapon_enchantments: BTreeMap<FormId, Made<Enchantment>>,
    armor_enchantments: BTreeMap<FormId, Made<Enchantment>>,
    potions: BTreeMap<FormId, Made<Ingestible>>,
    poisons: BTreeMap<FormId, Made<Ingestible>>,
}

/// Something that was made.
#[derive(Clone, Debug, PartialEq)]
struct Made<T> {
    record: T,
    /// How many things use it.
    uses: u32,
}

/// What an enchantment is for.
#[derive(Clone, Copy, PartialEq)]
enum Use {
    Weapon,
    Armor,
}

impl MadeMagic {
    /// The magic with its numbers.
    pub fn iter(&self) -> impl Iterator<Item = (FormId, Source<'_>)> {
        let enchantments = self.weapon_enchantments.iter().chain(&self.armor_enchantments);
        let brewed = self.potions.iter().chain(&self.poisons);
        enchantments
            .map(|(&id, made)| (id, Source::from(&made.record)))
            .chain(brewed.map(|(&id, made)| (id, Source::from(&made.record))))
    }

    /// The magic with this number.
    pub fn get(&self, id: FormId) -> Option<Source<'_>> {
        let enchantment = self.weapon_enchantments.get(&id).or_else(|| self.armor_enchantments.get(&id));
        let brewed = || self.potions.get(&id).or_else(|| self.poisons.get(&id));
        enchantment.map(|made| (&made.record).into()).or_else(|| Some((&brewed()?.record).into()))
    }

    /// One more thing uses something that was brewed.
    pub fn use_brewed(&mut self, id: FormId) {
        for brewed in [&mut self.potions, &mut self.poisons] {
            if let Some(made) = brewed.get_mut(&id) {
                made.uses = made.uses.saturating_add(1);
            }
        }
    }

    /// One thing less uses something that was brewed. If it was the last one, it is gone.
    pub fn release_brewed(&mut self, id: FormId) {
        for brewed in [&mut self.potions, &mut self.poisons] {
            if let Some(made) = brewed.get_mut(&id) {
                made.uses = made.uses.saturating_sub(1);
                if made.uses == 0 {
                    brewed.remove(&id);
                }
            }
        }
    }

    /// What a save has of it. Effects that do not exist any more are left out.
    pub fn from_saved(saved: &CreatedMagic, forms: &Forms, prefixes: Prefixes<'_>) -> Self {
        let enchantments = |saved: &[CreatedMagicItem], what| {
            saved.iter().map(|saved| (saved.form, enchantment(saved, what, forms))).collect()
        };
        let brewed = |saved: &[CreatedMagicItem], flags, prefix: &str| {
            saved.iter().map(|saved| (saved.form, brewed(saved, flags, prefix, forms))).collect()
        };
        Self {
            weapon_enchantments: enchantments(&saved.weapon_enchantments, Use::Weapon),
            armor_enchantments: enchantments(&saved.armor_enchantments, Use::Armor),
            potions: brewed(&saved.potions, 0, prefixes.potion),
            poisons: brewed(&saved.poisons, POISON, prefixes.poison),
        }
    }

    /// What a save has of it.
    pub fn saved(&self, forms: &Forms, costs: &Costs) -> CreatedMagic {
        let save = |(&form, uses, magic): (&FormId, u32, &Magic)| {
            let effects = magic.effects.iter().map(|effect| MagicEffect {
                effect: effect.effect.id,
                magnitude: effect.magnitude,
                duration: effect.duration,
                area: effect.area,
                cost: Effect::new(effect, forms).map_or(0.0, |effect| effect.cost(costs, None)),
            });
            CreatedMagicItem { form, uses, effects: effects.collect() }
        };
        let enchantments = |made: &BTreeMap<FormId, Made<Enchantment>>| {
            made.iter().map(|(id, made)| save((id, made.uses, &made.record.magic))).collect()
        };
        let brewed = |made: &BTreeMap<FormId, Made<Ingestible>>| {
            made.iter().map(|(id, made)| save((id, made.uses, &made.record.magic))).collect()
        };
        CreatedMagic {
            weapon_enchantments: enchantments(&self.weapon_enchantments),
            armor_enchantments: enchantments(&self.armor_enchantments),
            potions: brewed(&self.potions),
            poisons: brewed(&self.poisons),
        }
    }
}

/// The effects that exist. What does not count for an effect is 0 from then on.
fn effects(saved: &CreatedMagicItem, forms: &Forms) -> Vec<AppliedEffect> {
    let applied = saved.effects.iter().map(|effect| AppliedEffect {
        effect: Link::new(effect.effect),
        magnitude: effect.magnitude,
        area: effect.area,
        duration: effect.duration,
        conditions: Conditions::default(),
    });
    let existing = applied.filter_map(|applied| {
        let effect = Effect::new(&applied, forms)?;
        let (magnitude, area, duration) = (effect.magnitude(), effect.area(), effect.duration());
        // Both were whole numbers without a sign before.
        Some(AppliedEffect { magnitude, area: area.cast_unsigned(), duration: duration.cast_unsigned(), ..applied })
    });
    existing.collect()
}

/// Magic that does this.
fn magic(title: Option<String>, effects: Vec<AppliedEffect>) -> Magic {
    let mut magic = Magic::default();
    magic.title = title;
    magic.effects = effects;
    magic
}

/// The name of the first effect.
fn first_title<'f>(effects: &[AppliedEffect], forms: &'f Forms) -> Option<&'f str> {
    forms.get(effects.first()?.effect)?.data.title.as_deref()
}

fn enchantment(saved: &CreatedMagicItem, what: Use, forms: &Forms) -> Made<Enchantment> {
    let effects = effects(saved, forms);
    let title = first_title(&effects, forms).map(str::to_owned);
    let (casting, delivery) = match what {
        Use::Weapon => (Casting::OnceStarted, Delivery::Touched),
        Use::Armor => (Casting::AsLongAsWorn, Delivery::Caster),
    };
    let record = Enchantment {
        magic: magic(title, effects),
        kind: Some(SpellKind::Enchantment),
        casting: Some(casting),
        delivery: Some(delivery),
        ..Enchantment::default()
    };
    Made { record, uses: saved.uses }
}

fn brewed(saved: &CreatedMagicItem, flags: u32, prefix: &str, forms: &Forms) -> Made<Ingestible> {
    let effects = effects(saved, forms);
    let title = first_title(&effects, forms).map(|title| format!("{prefix}{title}"));
    let record = Ingestible { magic: magic(title, effects), flags, ..Ingestible::default() };
    Made { record, uses: saved.uses }
}

#[cfg(test)]
mod tests {
    use f4_forms::{Form, FormId, Forms, magic::MagicEffect as Record};
    use f4_save::item::{CreatedMagic, CreatedMagicItem, MagicEffect};

    use super::{MadeMagic, Prefixes};
    use crate::magic::{Costs, MagicItem};

    const HEALING: FormId = FormId(0x800);

    fn forms() -> Forms {
        let mut forms = Forms::default();
        let data = Record { title: Some("Healing".into()), ..Record::default() };
        forms.magic_effects.insert(Form { id: HEALING, data, ..Form::default() });
        forms
    }

    fn item(form: u32, uses: u32, effects: &[FormId]) -> CreatedMagicItem {
        let effect = |&effect| MagicEffect { effect, magnitude: 5.0, duration: 10, area: 0, cost: 0.0 };
        CreatedMagicItem { form: FormId(form), uses, effects: effects.iter().map(effect).collect() }
    }

    #[test]
    fn what_was_brewed_is_there_as_long_as_it_is_used() {
        let forms = forms();
        let (potion, poison, gone) = (0xff00_0001, 0xff00_0002, FormId(0x801));
        let saved = CreatedMagic {
            weapon_enchantments: Vec::new(),
            armor_enchantments: Vec::new(),
            potions: vec![item(potion, 1, &[gone, HEALING])],
            poisons: vec![item(poison, 2, &[HEALING])],
        };
        let mut made = MadeMagic::from_saved(&saved, &forms, Prefixes::default());
        let names = |made: &MadeMagic| {
            let item = |(id, source)| (id, MagicItem::new(source, &forms).is_poison());
            made.iter().map(item).collect::<Vec<_>>()
        };
        assert_eq!(names(&made), [(FormId(potion), false), (FormId(poison), true)]);
        let again = made.saved(&forms, &Costs::default());
        assert_eq!((again.potions[0].effects.len(), again.potions[0].effects[0].duration), (1, 10));

        made.use_brewed(FormId(potion));
        for _ in 0..2 {
            made.release_brewed(FormId(potion));
            made.release_brewed(FormId(poison));
        }
        assert!(made.iter().next().is_none());
    }

    #[test]
    fn names_say_what_it_does() {
        let forms = forms();
        let saved = CreatedMagic {
            weapon_enchantments: vec![item(1, 1, &[HEALING])],
            armor_enchantments: Vec::new(),
            potions: vec![item(2, 1, &[HEALING])],
            poisons: vec![item(3, 1, &[])],
        };
        let made = MadeMagic::from_saved(&saved, &forms, Prefixes::default());
        let title = |id| match made.get(FormId(id)) {
            Some(crate::magic::Source::Enchantment(enchantment)) => enchantment.magic.title.clone(),
            Some(crate::magic::Source::Ingestible(ingestible)) => ingestible.magic.title.clone(),
            _ => None,
        };
        assert_eq!([1, 2, 3].map(title), [Some("Healing".into()), Some("Potion of Healing".into()), None]);
    }
}
