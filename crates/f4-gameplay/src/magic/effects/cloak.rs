//! Spells that somebody carries around, and that hit everybody who comes near.

use f4_forms::{FormId, Link, magic::Spell};
use f4_world::ActorKey;

use super::{Deed, Step};
use crate::{
    conditions::people::magic::Hand,
    magic::{
        MagicItem,
        active::{Affected, Cast, Cloaked, Death, Hit, World},
    },
};

/// How far a cloak reaches for each point of its strength, in game units.
const REACH: f32 = 64.0 / 3.0;

impl<W: World> Affected<'_, W> {
    /// Lets the spell of a cloak hit everybody who is near. This happens again each time that its
    /// [interval](super::Limits::cloak_interval) is over.
    pub(super) fn go_on_cloaking(&mut self, step: &Step<'_>, seconds: f32) {
        let Some(&mut Deed::Cloak(next)) = self.deed(step.key) else { return };
        let has_time = seconds > 0.0;
        if self.world.milliseconds() < next || !has_time {
            return;
        }
        let rules = self.rules;
        let spell =
            step.effect.base.data.associated.filter(|form| rules.forms.get(Link::<Spell>::new(form.id)).is_some());
        let lives = step.target.is_none_or(|target| !self.world.is_dead(target, Death::Real));
        let next = match spell.and_then(|spell| Some((spell.id, rules.item(spell.id)?))) {
            Some((id, item)) if lives => {
                let radius = self.strength_of(step.key) * REACH;
                for person in self.world.people_within(step.whom, radius) {
                    if Some(person) != step.target {
                        self.cloak(step, (id, item), person, seconds);
                    }
                }
                let interval = rules.tuning.effects.limits.cloak_interval;
                self.world.milliseconds().wrapping_add((interval as u64).wrapping_mul(1000))
            }
            // It never looks again.
            _ => u64::MAX,
        };
        if let Some(Deed::Cloak(time)) = self.deed(step.key) {
            *time = next;
        }
    }

    fn cloak(&mut self, step: &Step<'_>, (magic, item): (FormId, &MagicItem<'_>), target: ActorKey, seconds: f32) {
        let costs = &self.rules.tuning.costs;
        let costliest = item.costliest(costs, None, false).map(std::ptr::from_ref);
        let magnitude = self.strength_of(step.key);
        for (place, effect) in item.effects.iter().enumerate() {
            let hit = Hit {
                magic,
                place,
                caster: step.target,
                hand: Some(Hand::Instant),
                object: self.effects.get(step.key).and_then(|active| active.object),
                cast: Cast {
                    // One sees and hears only the one that matters most.
                    cloak: Some(Cloaked { magnitude, is_main: costliest == Some(std::ptr::from_ref(effect)) }),
                    ..Cast::default()
                },
                is_from_afar: false,
                room: None,
            };
            if self.world.pass_on(target, &hit)
                && let Some(wearer) = step.target
                && let Some(lesson) = item.skill_use(costs, Some(effect))
            {
                self.world.learn(wearer, lesson.skill, lesson.amount * seconds, Some(magic));
            }
        }
    }
}
