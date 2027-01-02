//! Drugs make people addicted.

use f4_forms::{FormId, magic::SpellKind};

use super::{Affected, EffectKey, PerkQuestion, World};
use crate::magic::{Effect, MagicItem, Source};

impl<W: World> Affected<'_, W> {
    /// Finds out whether somebody gets addicted to a drug that they took, and lets the addiction begin.
    ///
    /// Gives whether the player is addicted now and was not before, who has to be told so. A drug that
    /// [counts its uses](Effect::is_usage_monitor) is the more dangerous the more often one took it lately, and starts
    /// to count anew. All others have a chance in their record.
    pub fn risk_addiction(&mut self, drug: FormId) -> bool {
        /// Where perks change the chance.
        const CHANCE: f4_ai::perks::Place = f4_ai::perks::Place(11);

        let rules = self.rules;
        let Some(item) = rules.item(drug) else { return false };
        let Source::Ingestible(ingestible) = item.source else { return false };
        let (Some(person), Some(addiction)) = (self.world.actor(self.whose), ingestible.addiction) else {
            return false;
        };
        if ingestible.addiction_chance == 0.0 {
            return false;
        }
        let monitor = item.effects.iter().position(Effect::is_usage_monitor);
        let mut chance = ingestible.addiction_chance;
        if monitor.is_some() {
            let uses = self.effects.uses_of(drug, rules);
            let safe = rules.tuning.limits.safe_uses;
            if uses.is_nan() || uses <= safe {
                return false;
            }
            chance = (uses - safe) * 0.01;
        }
        let question = PerkQuestion { place: CHANCE, magic: Some(drug), other: None, damage: None };
        let chance = self.world.ask_perks(person, question, chance) * 100.0;
        if chance.is_nan() || chance <= f32::from(self.world.percent()) {
            self.ask_all_conditions();
            return false;
        }
        let is_new = self.world.player() == Some(person) && !self.is_addicted_to(drug);
        if let Some(monitor) = monitor {
            self.dispel_place(drug, monitor, None, false);
        }
        let is_addiction = |item: &MagicItem<'_>| item.is_permanent() && item.kind() == Some(SpellKind::Addiction);
        if rules.item(addiction.id).is_some_and(is_addiction) {
            self.give(addiction.id, None, false);
        }
        self.displace(addiction.id, drug);
        is_new
    }

    /// From now on, some magic does not work on them while `by` does, as with an addiction and the drug for it.
    pub fn displace(&mut self, magic: FormId, by: FormId) {
        for key in self.effects.keys() {
            if let Some(active) = self.effects.get_mut(key)
                && active.magic == magic
            {
                active.displaced_by = Some(by);
                self.ask_conditions_now(key);
            }
        }
    }

    pub(super) fn ask_conditions_now(&mut self, key: EffectKey) {
        self.ask_conditions(key, 0.0, true);
        self.turn_by_conditions(key);
    }
}
