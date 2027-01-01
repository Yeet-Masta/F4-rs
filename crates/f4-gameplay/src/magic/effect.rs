//! One effect of some magic, with the records that it refers to.

use bitflags::bitflags;
use f4_forms::{
    Form, FormId, Forms, Link,
    actor_value::ActorValue,
    combat::DamageType,
    condition::Condition,
    keyword::Keyword,
    magic::{AppliedEffect, Archetype, MagicEffect},
};

use super::{Associated, Nature, Traits};

bitflags! {
    /// How an effect works, from [`MagicEffect::flags`]. There are others that nothing here needs.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct EffectFlags: u32 {
        /// It makes whom it hits hostile.
        const HOSTILE = MagicEffect::IS_HOSTILE;
        /// What it changes is undone when it ends.
        const RECOVERS = 1 << 1;
        /// It lowers the value that it changes.
        const DETRIMENTAL = 1 << 2;
        /// Its duration counts as 0.
        const NO_DURATION = MagicEffect::HAS_NO_DURATION;
        /// Its magnitude counts as 0.
        const NO_MAGNITUDE = MagicEffect::HAS_NO_MAGNITUDE;
        /// Its area counts as 0.
        const NO_AREA = MagicEffect::HAS_NO_AREA;
        /// Menus do not show it.
        const HIDDEN = 1 << 15;
        /// The difficulty changes its magnitude when it works on the player.
        const DIFFICULTY_CHANGES_MAGNITUDE = 1 << 19;
        /// The difficulty changes its duration when it works on the player.
        const DIFFICULTY_CHANGES_DURATION = 1 << 20;
        /// Casting it with both hands makes it stronger.
        const DUAL_CASTING_CHANGES_MAGNITUDE = 1 << 21;
        /// Casting it with both hands makes it longer.
        const DUAL_CASTING_CHANGES_DURATION = 1 << 22;
        /// It costs nothing, takes no time to charge, and is not found when somebody looks for effects.
        const DISABLED = 1 << 24;
    }
}

/// One effect of some magic.
#[derive(Clone, Copy, Debug)]
pub struct Effect<'a> {
    /// The effect, without how strong it is.
    pub base: &'a Form<MagicEffect>,
    /// How strong it is, and when it works.
    pub applied: &'a AppliedEffect,
    /// The actor value that says how well one uses it.
    pub skill: Option<&'a Form<ActorValue>>,
    /// The actor value that it changes. Some archetypes [have one](Nature::fixed_value) for effects that name none.
    pub value: Option<&'a Form<ActorValue>>,
    /// Another actor value that it changes.
    pub second_value: Option<&'a Form<ActorValue>>,
    /// The actor value that protects from it. That of a kind of damage counts, and not what the effect says.
    pub resistance: Option<&'a Form<ActorValue>>,
}

impl<'a> Effect<'a> {
    /// Looks up what an effect refers to. Gives nothing if there is no such effect.
    pub fn new(applied: &'a AppliedEffect, forms: &'a Forms) -> Option<Self> {
        let base = forms.get(applied.effect)?;
        let data = &base.data;
        let find = |link: Option<Link<ActorValue>>| link.and_then(|link| forms.get(link));
        let resistance = if data.archetype == Some(Archetype::Damage) {
            let damage = data.associated.and_then(|form| forms.get(Link::<DamageType>::new(form.id)));
            damage.and_then(|damage| damage.data.resistance)
        } else {
            data.resistance
        };
        let fixed_value = || {
            let nature = Nature::of(data.archetype?);
            forms.get(Link::new(nature.fixed_value?))
        };
        Some(Self {
            base,
            applied,
            skill: find(data.skill),
            value: find(data.value).or_else(fixed_value),
            second_value: find(data.second_value),
            resistance: find(resistance),
        })
    }

    /// Whether it only adds up how much somebody took. The game itself defines this effect.
    pub fn is_usage_monitor(&self) -> bool {
        const USAGE_MONITOR: FormId = FormId(0x14b);
        self.base.id == USAGE_MONITOR
    }

    /// How it works, as far as the flags are known.
    pub fn flags(&self) -> EffectFlags {
        EffectFlags::from_bits_truncate(self.base.data.flags)
    }

    /// Whether it is out of use.
    pub fn is_disabled(&self) -> bool {
        self.flags().contains(EffectFlags::DISABLED)
    }

    /// How strong it is. 0 if that does not count.
    pub fn magnitude(&self) -> f32 {
        if self.flags().contains(EffectFlags::NO_MAGNITUDE) { 0.0 } else { self.applied.magnitude }
    }

    /// The size of the area where it works. 0 if that does not count.
    pub fn area(&self) -> i32 {
        // Numbers of the file that are too large are negative for the game.
        if self.flags().contains(EffectFlags::NO_AREA) { 0 } else { self.applied.area as i32 }
    }

    /// How long it works, in seconds. 0 if that does not count.
    pub fn duration(&self) -> i32 {
        if self.flags().contains(EffectFlags::NO_DURATION) { 0 } else { self.applied.duration as i32 }
    }

    /// Whether it works, where `is_true` tells it of one condition. Both the effect itself and the magic that has it can
    /// have conditions, and all of them count.
    pub fn works(&self, mut is_true: impl FnMut(&Condition) -> bool) -> bool {
        self.applied.conditions.hold(&mut is_true) && self.base.data.conditions.hold(&mut is_true)
    }

    /// What its archetype needs.
    pub fn nature(&self) -> Option<Nature> {
        self.base.data.archetype.map(Nature::of)
    }

    /// Whether it changes this actor value.
    pub fn changes(&self, value: Link<ActorValue>) -> bool {
        let changes_value = self.nature().is_some_and(|nature| nature.traits.contains(Traits::CHANGES_VALUE));
        let is_changed = [self.value, self.second_value].into_iter().flatten().any(|changed| changed.id == value.id);
        changes_value && is_changed && !self.is_disabled()
    }

    /// Whether it has this label, or works with it.
    pub fn has_keyword(&self, keyword: Link<Keyword>) -> bool {
        let works_with_keywords = self.nature().is_some_and(|nature| nature.associated == Some(Associated::Keyword));
        self.base.data.keywords.0.contains(&keyword)
            || works_with_keywords && self.base.data.associated.is_some_and(|form| form.id == keyword.id)
    }

    /// Whether what it changes counts against the one that it works on, for an actor value that is better if it is high,
    /// or for one such as radiation that is better if it is low.
    pub fn subtracts(&self, value: &ActorValue) -> bool {
        /// The flag of an actor value that damage makes higher.
        const DAMAGE_RAISES_IT: u32 = 1 << 26;
        self.flags().contains(EffectFlags::DETRIMENTAL) != (value.flags & DAMAGE_RAISES_IT != 0)
    }

    /// Whether it does just what `other` does: the same effect, equally strong, under the same conditions.
    pub fn is_same_as(&self, other: &Self) -> bool {
        self.base.id == other.base.id
            && self.magnitude() == other.magnitude()
            && self.area() == other.area()
            && self.duration() == other.duration()
            && self.applied.conditions == other.applied.conditions
    }
}
