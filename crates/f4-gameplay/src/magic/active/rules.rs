//! What is the same for the effects of all people.

use std::collections::HashMap;

use f4_core::{
    formulas::{
        damage::Resistances,
        difficulty::{Difficulty, DifficultyFactors},
        magic::{DualCasting, Ingredients},
    },
    settings::settings,
};
use f4_forms::{
    FormId, Forms, Link,
    actor_value::{ActorValue, ActorValueKind},
    magic::{Casting, Delivery, Spell, SpellKind},
    projectile::Projectile,
};
use f4_world::ReferenceKey;

use super::{ActiveEffect, ActiveEffects, Affected, World};
use crate::magic::{Costs, Effect, MagicItem, Source, effects, made::MadeMagic};

settings! {
    /// Settings that only effects at work need.
    pub struct Limits {
        /// How many seconds lie between two times that the conditions of an effect are asked.
        condition_interval: f32 = Game("fActiveEffectConditionUpdateInterval", 1.0),
        /// How long an effect stays after the last time that held magic hit somebody, in seconds.
        seconds_after_hold: f32 = Game("fMagicConcentrationNotCasterMaintainedTimer", 1.0),
        /// How much of somebody's health a stimpak gives back to the limbs that it was not meant for.
        other_limbs: f32 = Game("fMagicVACNoPartTargetedMult", 0.1),
        /// Game units for each unit of an area.
        units_per_foot: f32 = Game("fMagicUnitsPerFoot", 22.0),
        /// From which use on one can get addicted to drugs that count their uses.
        safe_uses: f32 = Game("fAddictionUsageMonitorThreshold", 25.0),
        /// How many seconds lie between two hits of held magic.
        hit_interval: f32 = Game("fMagicCasterTargetUpdateInterval", 0.25),
        /// The highest force of an explosion that pushes somebody over.
        highest_force: f32 = Game("fMagicExplosionPowerMax", 100.0),
        /// The room that somebody needs who appears, in game units.
        room: f32 = Ini("fMagicTargetLocationNormalActorRadius:Gameplay", 32.0),
        /// The room that somebody very large needs.
        room_for_giant: f32 = Ini("fMagicTargetLocationExtraLargeActorRadius:Gameplay", 256.0),
    }
}

/// The settings for magic at work.
#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    /// What it costs.
    pub costs: Costs,
    /// How much resistances help.
    pub resistances: Resistances,
    /// What the difficulty changes for the player.
    pub difficulty_factors: DifficultyFactors,
    /// The difficulty.
    pub difficulty: Difficulty,
    /// What casting with both hands changes.
    pub dual_casting: DualCasting,
    /// How much ingredients do that somebody eats.
    pub ingredients: Ingredients,
    /// What only some kinds of effects need.
    pub effects: effects::Tuning,
    /// The rest.
    pub limits: Limits,
}

/// All magic that there is, and the settings for it.
#[derive(Clone, Debug)]
pub struct Rules<'f> {
    pub(crate) forms: &'f Forms,
    magic: HashMap<FormId, MagicItem<'f>>,
    /// The conditions of limbs.
    conditions: Vec<Link<ActorValue>>,
    /// The settings.
    pub tuning: Tuning,
}

impl<'f> Rules<'f> {
    /// The rules for the magic of `forms` and for what was made while the game ran.
    pub fn new(forms: &'f Forms, made: &'f MadeMagic, tuning: Tuning) -> Self {
        let item = |id, source| (id, MagicItem::new(source, forms));
        let spells = forms.spells.iter().map(|form| item(form.id, (&form.data).into()));
        let enchantments = forms.enchantments.iter().map(|form| item(form.id, (&form.data).into()));
        let ingestibles = forms.ingestibles.iter().map(|form| item(form.id, (&form.data).into()));
        let ingredients = forms.ingredients.iter().map(|form| item(form.id, (&form.data).into()));
        let made = made.iter().map(|(id, source)| item(id, source));
        let magic = spells.chain(enchantments).chain(ingestibles).chain(ingredients).chain(made).collect();
        let conditions = forms.actor_values.iter().filter(|value| value.data.kind == ActorValueKind::Condition);
        Self { forms, magic, conditions: conditions.map(|value| Link::new(value.id)).collect(), tuning }
    }

    /// The conditions of limbs, which a stimpak heals.
    pub(super) fn conditions(&self) -> &[Link<ActorValue>] {
        &self.conditions
    }

    /// What sort of value it is.
    pub(super) fn value_kind(&self, value: Link<ActorValue>) -> ActorValueKind {
        self.forms.get(value).map_or_else(ActorValueKind::default, |form| form.data.kind)
    }

    /// The magic with this number.
    pub fn item(&self, id: FormId) -> Option<&MagicItem<'f>> {
        self.magic.get(&id)
    }

    /// The magic that an effect is from, and which of its effects it is.
    pub fn parts(&self, effect: &ActiveEffect) -> Option<(&MagicItem<'f>, &Effect<'f>)> {
        let item = self.item(effect.magic)?;
        Some((item, item.effects.get(effect.place)?))
    }

    /// Whether a number is that of a person, as the record of a person can have an enchantment.
    pub(super) fn is_person(&self, id: FormId) -> bool {
        self.forms.people.get(id).is_some()
    }

    /// Whether an effect lasts as long as the wall that it comes from.
    pub(crate) fn lasts_like_a_wall(&self, effect: &Effect<'_>) -> bool {
        let projectile = effect.base.data.projectile.and_then(|projectile| self.forms.get(projectile));
        projectile.is_some_and(|projectile| projectile.data.flags & Projectile::BARRIER != 0)
    }

    /// The effects of `whose`, to let something happen to them.
    pub fn on<'a, W: World>(
        &'a self,
        effects: &'a mut ActiveEffects,
        whose: ReferenceKey,
        world: &'a mut W,
    ) -> Affected<'a, W> {
        Affected { rules: self, effects, whose, world }
    }
}

impl MagicItem<'_> {
    /// The addiction that a drug can cause.
    pub(crate) fn addiction(&self) -> Option<Link<Spell>> {
        if let Source::Ingestible(ingestible) = self.source { ingestible.addiction } else { None }
    }

    /// Whether the caster themselves keep it up, as they are its target, or a place is.
    pub(crate) fn is_held_by_caster(&self) -> bool {
        self.casting() == Some(Casting::WhileHeld)
            && matches!(self.delivery(), Some(Delivery::Caster | Delivery::TargetLocation))
    }

    /// Whether another hit with an enchantment only makes what is there last longer.
    pub(crate) fn extends_duration(&self) -> bool {
        const EXTENDS_DURATION: u32 = 1 << 2;
        matches!(self.source, Source::Enchantment(enchantment) if enchantment.flags & EXTENDS_DURATION != 0)
            && self.kind() == Some(SpellKind::Enchantment)
    }
}
