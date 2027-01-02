//! What others ask about the effects of somebody.

use f4_forms::{
    FormId, Link,
    keyword::Keyword,
    magic::{Archetype, MagicEffect, SpellKind},
};

use super::{ActiveEffect, ActiveEffects, Affected, EffectKey, Marks, Rules, World};
use crate::magic::Effect;

impl ActiveEffects {
    /// The first effect for which this is true.
    pub fn find(&self, mut is_meant: impl FnMut(&ActiveEffect) -> bool) -> Option<EffectKey> {
        self.iter().find(|(_, active)| is_meant(active)).map(|(key, _)| key)
    }

    fn any_of(&self, rules: &Rules<'_>, is_meant: impl Fn(&ActiveEffect, &Effect<'_>) -> bool) -> bool {
        self.find(|active| rules.parts(active).is_some_and(|(_, effect)| is_meant(active, effect))).is_some()
    }

    /// Whether some magic works on them. That they used it before does not count.
    pub fn has_magic(&self, magic: FormId, rules: &Rules<'_>) -> bool {
        self.any_of(rules, |active, effect| active.magic == magic && !effect.is_usage_monitor())
    }

    /// Whether any magic of a kind works on them, such as a disease.
    pub fn has_kind(&self, kind: SpellKind, rules: &Rules<'_>) -> bool {
        let is_meant = |active: &ActiveEffect| {
            !active.marks.contains(Marks::DISPELLED)
                && rules.item(active.magic).is_some_and(|item| item.kind() == Some(kind))
        };
        self.find(is_meant).is_some()
    }

    /// Whether this effect works on them.
    pub fn has_effect(&self, effect: Link<MagicEffect>, rules: &Rules<'_>) -> bool {
        self.any_of(rules, |_, other| other.base.id == effect.id)
    }

    /// The first magic that has an effect with this label.
    pub fn magic_with_keyword(&self, keyword: Link<Keyword>, rules: &Rules<'_>) -> Option<FormId> {
        let has_it = |active: &ActiveEffect| rules.parts(active).is_some_and(|(_, effect)| effect.has_keyword(keyword));
        self.find(has_it).and_then(|key| Some(self.get(key)?.magic))
    }

    /// The first effect of an archetype. It can be one that does not work at the moment.
    pub fn of_archetype(&self, archetype: Archetype, also_inactive: bool, rules: &Rules<'_>) -> Option<EffectKey> {
        self.find(|active| {
            (also_inactive || active.is_active())
                && rules.parts(active).is_some_and(|(_, effect)| effect.base.data.archetype == Some(archetype))
        })
    }

    /// How often they used a drug lately, as far as it counts that.
    pub fn uses_of(&self, drug: FormId, rules: &Rules<'_>) -> f32 {
        let Some(item) = rules.item(drug).filter(|_| self.has_magic(drug, rules)) else { return 0.0 };
        let Some(monitor) = item.effects.iter().position(Effect::is_usage_monitor) else { return 0.0 };
        self.iter()
            .filter(|(_, active)| active.magic == drug && active.place == monitor)
            .filter_map(|(_, active)| Some(active.strength(rules.parts(active)?.1)))
            .sum()
    }
}

impl<W: World> Affected<'_, W> {
    /// Whether they have the addiction that a drug can cause.
    pub fn is_addicted_to(&self, drug: FormId) -> bool {
        let addiction = self.rules.item(drug).and_then(|item| item.addiction());
        addiction.is_some_and(|addiction| self.effects.find(|active| active.magic == addiction.id).is_some())
    }

    /// Whether nothing else of its magic works on them any more, apart from what counts uses.
    pub(super) fn is_last_of_magic(&self, key: EffectKey) -> bool {
        let rules = self.rules;
        let counts_uses =
            |active: &ActiveEffect| rules.parts(active).is_some_and(|(_, effect)| effect.is_usage_monitor());
        let Some(last) = self.effects.get(key).filter(|active| !counts_uses(active)) else { return false };
        !self.effects.iter().any(|(other, active)| {
            other != key && active.magic == last.magic && active.is_active() && !counts_uses(active)
        })
    }
}
