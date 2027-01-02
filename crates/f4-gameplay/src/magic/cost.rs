//! What magic costs.

use f4_core::formulas::magic::{CastingCost, EffectCost, EffectSize};
use f4_forms::{
    Form, Link,
    actor_value::{ActorValue, ActorValueKind},
    magic::{Casting, Delivery, SpellKind},
};

use super::{Effect, MagicItem, Source, Traits, positive, truncated};

/// The settings for costs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Costs {
    /// What an effect costs.
    pub effects: EffectCost,
    /// How skill makes casting cheaper.
    pub casting: CastingCost,
}

/// Whoever casts magic, as far as the cost depends on them.
pub trait Caster {
    /// The value that they have now for a skill, within the limits of that skill.
    fn skill(&self, skill: Link<ActorValue>) -> f32;

    /// Whether they are the player.
    fn is_player(&self) -> bool;

    /// What their perks make of the cost of this magic.
    fn change_cost(&self, _item: &MagicItem<'_>, cost: f32) -> f32 {
        cost
    }
}

/// What somebody learns when they use magic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkillUse {
    /// The skill that gets better.
    pub skill: Link<ActorValue>,
    /// How much they learn.
    pub amount: f32,
    /// Whether the effect decides itself when they learn it.
    pub in_its_own_way: bool,
}

/// Whether it is a skill, and not some other actor value.
fn is_skill(value: &Form<ActorValue>) -> bool {
    value.data.kind == ActorValueKind::Skill
}

impl Costs {
    /// What is left of `cost` for a caster with this skill. Other actor values change nothing.
    fn with_skill(&self, cost: f32, skill: Option<&Form<ActorValue>>, caster: Option<&dyn Caster>) -> f32 {
        match (skill.filter(|skill| is_skill(skill)), caster) {
            (Some(skill), Some(caster)) => {
                let level = truncated(caster.skill(Link::new(skill.id)));
                self.casting.with_skill(cost, level, caster.is_player())
            }
            _ => cost,
        }
    }
}

impl Effect<'_> {
    /// What it costs a caster, or what it costs without any skill.
    pub fn cost(&self, costs: &Costs, caster: Option<&dyn Caster>) -> f32 {
        let data = &self.base.data;
        let cost = costs.effects.of(EffectSize {
            base_cost: data.base_cost,
            area: self.area(),
            duration: (data.casting != Some(Casting::WhileHeld)).then(|| self.duration()),
            magnitude: self.magnitude(),
            aimed: data.delivery == Some(Delivery::Aimed),
        });
        positive(costs.with_skill(cost, self.skill, caster))
    }
}

impl<'a> MagicItem<'a> {
    /// What it costs a caster, or what it costs without any skill.
    ///
    /// The skill does not count for powers. If the record has a fixed cost, it only counts for spells.
    pub fn cost(&self, costs: &Costs, caster: Option<&dyn Caster>) -> f32 {
        let skilled = caster.filter(|_| !matches!(self.kind(), Some(SpellKind::Power | SpellKind::LesserPower)));
        let cost = match self.fixed_cost() {
            Some(cost) => costs.with_skill(cost as f32, self.skill(costs), skilled),
            None => self
                .effects
                .iter()
                .filter(|effect| !effect.is_disabled())
                .fold(0.0, |sum, effect| sum + effect.cost(costs, skilled)),
        };
        positive(caster.map_or(cost, |caster| caster.change_cost(self, cost)))
    }

    /// The skill that one needs for a spell, which is that of its most expensive effect. Powers need none.
    pub fn skill(&self, costs: &Costs) -> Option<&'a Form<ActorValue>> {
        if self.needs_skill() { self.costliest(costs, None, false)?.skill } else { None }
    }

    /// Whether it is a spell, and not a power.
    fn needs_skill(&self) -> bool {
        matches!(self.source, Source::Spell(_))
            && !matches!(self.kind(), Some(SpellKind::Power | SpellKind::LesserPower | SpellKind::VoicePower))
    }

    /// The most expensive effect, the first one if there are several. Parts of a cost do not count.
    ///
    /// It can be asked for the effects with one delivery only, or for those that have an area.
    pub fn costliest(&self, costs: &Costs, delivery: Option<Delivery>, with_area: bool) -> Option<&Effect<'a>> {
        let candidates = self.effects.iter().filter(|effect| {
            !effect.is_disabled()
                && (!with_area || effect.area() > 0)
                && (delivery.is_none() || effect.base.data.delivery == delivery)
        });
        first_costliest(candidates, costs)
    }

    /// The effect that decides how the magic looks and sounds: the most expensive one. If the magic is aimed, something
    /// has to fly to the target for it.
    pub fn main_effect(&self, costs: &Costs) -> Option<&Effect<'a>> {
        let is_aimed = self.delivery() == Some(Delivery::Aimed);
        let candidates = self
            .effects
            .iter()
            .filter(|effect| !effect.is_disabled() && (!is_aimed || effect.base.data.projectile.is_some()));
        first_costliest(candidates, costs)
    }

    /// How long it takes to cast it, in seconds. Only spells and staffs take time.
    ///
    /// If the cost follows from the effects, this does as well: the slowest effect counts.
    pub fn charge_seconds(&self) -> f32 {
        let fixed = match self.source {
            Source::Spell(spell) => spell.charge_seconds,
            Source::Enchantment(enchantment) if enchantment.kind == Some(SpellKind::StaffEnchantment) => {
                enchantment.charge_seconds
            }
            Source::Enchantment(_) | Source::Ingestible(_) | Source::Ingredient(_) => return 0.0,
        };
        if self.fixed_cost().is_some() {
            return fixed;
        }
        let seconds = self.effects.iter().filter(|effect| !effect.is_disabled());
        seconds.map(|effect| effect.base.data.spellmaking_seconds).fold(0.0, f32::max)
    }

    /// What somebody learns from casting a spell. `effect` is the one that counts, or else the most expensive one.
    ///
    /// Powers and effects without a skill teach nothing.
    pub fn skill_use(&self, costs: &Costs, effect: Option<&Effect<'_>>) -> Option<SkillUse> {
        if !self.needs_skill() {
            return None;
        }
        let effect = effect.or_else(|| self.costliest(costs, None, false))?;
        let cost = effect.cost(costs, None);
        let cost = self.fixed_cost().map_or(cost, |fixed| cost.min(fixed as f32));
        let skill = effect.skill.filter(|skill| is_skill(skill))?;
        Some(SkillUse {
            skill: Link::new(skill.id),
            amount: cost * effect.base.data.skill_factor,
            in_its_own_way: effect.nature().is_some_and(|nature| nature.traits.contains(Traits::TEACHES_ITS_OWN_WAY)),
        })
    }
}

/// The first of the effects that cost the most, where only whole numbers count.
fn first_costliest<'e, 'a>(effects: impl Iterator<Item = &'e Effect<'a>>, costs: &Costs) -> Option<&'e Effect<'a>> {
    effects
        .map(|effect| (truncated(effect.cost(costs, None)), effect))
        // Costs that are too high for a whole number are the lowest one, and the game never takes those.
        .filter(|(cost, _)| *cost != i32::MIN)
        .reduce(|best, next| if next.0 > best.0 { next } else { best })
        .map(|(_, effect)| effect)
}

#[cfg(test)]
mod tests {
    use f4_forms::{
        Form, FormId, Link,
        actor_value::{ActorValue, ActorValueKind},
        condition::Conditions,
        magic::{AppliedEffect, MagicEffect, Spell, SpellKind},
    };

    use super::{Caster, Costs, Effect, MagicItem};
    use crate::magic::EffectFlags;

    /// An effect of magnitude 1 without area and duration, which costs just this much.
    fn effect(id: u32, base_cost: f32, flags: EffectFlags) -> (Form<MagicEffect>, AppliedEffect) {
        let data = MagicEffect { base_cost, flags: flags.bits(), ..MagicEffect::default() };
        let effect = Link::new(FormId(id));
        let applied = AppliedEffect { effect, magnitude: 1.0, area: 0, duration: 0, conditions: Conditions::default() };
        (Form { id: FormId(id), data, ..Form::default() }, applied)
    }

    /// Somebody whose skills are all 50, for which everything costs half.
    struct Skilled;

    impl Caster for Skilled {
        fn skill(&self, _: Link<ActorValue>) -> f32 {
            50.0
        }

        fn is_player(&self) -> bool {
            false
        }

        fn change_cost(&self, _: &MagicItem<'_>, cost: f32) -> f32 {
            cost + 1.0
        }
    }

    #[test]
    fn skill_halves_the_cost_of_spells_but_not_of_powers() {
        let skill =
            Form { data: ActorValue { kind: ActorValueKind::Skill, ..ActorValue::default() }, ..Form::default() };
        let effects = [
            effect(1, 4.0, EffectFlags::empty()),
            effect(2, 100.0, EffectFlags::DISABLED),
            effect(3, 6.0, EffectFlags::empty()),
            effect(4, 6.5, EffectFlags::empty()),
        ];
        let effects = effects.iter().map(|(base, applied)| Effect {
            base,
            applied,
            skill: Some(&skill),
            value: None,
            second_value: None,
            resistance: None,
        });
        let effects: Vec<_> = effects.collect();
        let costs = Costs::default();
        for (kind, cost) in [(SpellKind::Spell, 8.25 + 1.0), (SpellKind::Power, 16.5 + 1.0)] {
            let spell = Spell { kind: Some(kind), ..Spell::default() };
            let item = MagicItem { source: (&spell).into(), effects: effects.clone(), resistance: None };
            assert_eq!(item.cost(&costs, None), 16.5);
            assert_eq!(item.cost(&costs, Some(&Skilled)), cost);
            // Only whole numbers count, so the first of 6 and 6.5 is the one.
            assert_eq!(item.costliest(&costs, None, false).map(|effect| effect.base.id), Some(FormId(3)));
        }
    }
}
