//! Kinds that do one thing, and have nothing to remember for it.

use f4_forms::magic::{Archetype, Delivery, SpellKind};
use f4_world::{ActorKey, ReferenceKey, lock::Lock};

use super::Step;
use crate::magic::{
    active::{Affected, Death, EffectKey, Marks, World},
    truncated,
};

impl<W: World> Affected<'_, W> {
    /// Ends spells of others that are not too expensive for it.
    pub(super) fn start_dispel(&mut self, step: &Step<'_>) {
        let rules = self.rules;
        let caster = step.caster.filter(|_| step.effect.base.data.delivery == Some(Delivery::Caster));
        for key in self.effects.keys() {
            let Some(item) = self.effects.get(key).and_then(|active| rules.item(active.magic)) else { continue };
            if key == step.key || !matches!(item.kind(), Some(SpellKind::Spell | SpellKind::Scroll)) {
                continue;
            }
            let skills = caster.and_then(|caster| self.world.skills(caster));
            let cost = item.cost(&rules.tuning.costs, skills);
            let highest = self.strength_of(step.key) * rules.tuning.effects.limits.dispelled_cost;
            let is_too_expensive = cost > highest;
            if !is_too_expensive {
                self.end(key, false);
            }
        }
    }

    /// Ends what makes somebody ill.
    pub(super) fn start_cure(&mut self, archetype: Archetype) {
        match archetype {
            Archetype::CureDisease => self.dispel_kind(SpellKind::Disease),
            Archetype::CurePoison => self.dispel_kind(SpellKind::Poison),
            Archetype::CureAddiction => self.dispel_kind(SpellKind::Addiction),
            _ => self.dispel_archetype(Archetype::Paralyze, None),
        }
    }

    /// Lets somebody stagger who can lose their weapon. It falls as soon as they do.
    pub(super) fn start_disarm(&mut self, step: &Step<'_>) {
        /// How long it waits for them to stagger, in seconds.
        const PATIENCE: f32 = 10.0;

        self.mark(step.key, Marks::LOOKS_WAIT);
        let Some(target) = step.target.filter(|&target| self.world.can_be_disarmed(target)) else { return };
        if let Some(active) = self.effects.get_mut(step.key) {
            active.magnitude = 1.0;
        }
        self.start_stagger(step, target);
        if let Some(active) = self.effects.get_mut(step.key) {
            active.duration = PATIENCE;
        }
    }

    pub(super) fn go_on_disarming(&mut self, step: &Step<'_>) {
        if let Some(target) = step.target.filter(|&target| self.world.is_staggering(target)) {
            self.world.disarm(target, step.caster);
            self.end(step.key, false);
        }
    }

    pub(super) fn start_stagger(&mut self, step: &Step<'_>, target: ActorKey) {
        let strength = truncated(self.strength_of(step.key));
        self.world.stagger(target, step.caster, strength);
    }

    /// Ends as soon as one of the two is dead. Nothing else is left of what older games did with souls.
    pub(super) fn go_on_trapping(&mut self, step: &Step<'_>) {
        let lives = |who: Option<ActorKey>| who.is_some_and(|who| !self.world.is_dead(who, Death::OrDown));
        if !(lives(step.target) && lives(step.caster)) {
            self.end(step.key, false);
        }
    }

    /// Locks something that has no lock, or whose lock is from such magic and was opened.
    pub(super) fn start_lock(&mut self, key: EffectKey, what: ReferenceKey) {
        /// Set on locks that come from magic.
        const IS_FROM_MAGIC: u8 = 1 << 1;

        let old = self.world.lock(what);
        if old.is_some_and(|lock| lock.flags & IS_FROM_MAGIC == 0 || lock.is_locked()) {
            self.end(key, false);
            return;
        }
        let lock = Lock {
            // Only the lowest byte counts, as in the original.
            level: truncated(self.strength_of(key)) as u8,
            key: None,
            flags: IS_FROM_MAGIC | Lock::IS_LOCKED,
            failed_tries: old.map_or(0, |lock| lock.failed_tries),
        };
        self.world.set_lock(what, lock);
    }

    /// Opens a lock that is not harder than the effect is strong, as far as menus tell them apart.
    pub(super) fn start_open(&mut self, key: EffectKey, what: ReferenceKey) {
        let levels = &self.rules.tuning.effects.locks;
        let difficulty = |level| levels.difficulty(level) as u8;
        let strength = difficulty(truncated(self.strength_of(key)));
        if self.world.lock(what).is_some() && strength >= difficulty(self.world.lock_level(what)) {
            self.world.unlock(what);
        }
    }
}
