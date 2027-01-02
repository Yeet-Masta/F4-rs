//! Which effects of some magic decide how far it reaches.

use f4_forms::{
    Forms, Link,
    explosion::Explosion,
    magic::{Archetype, Delivery},
    person::Person,
};

use crate::magic::{Effect, MagicItem, Source, active::Rules, truncated};

/// The effects of some magic that decide where and how far it hits.
#[derive(Clone, Debug, Default)]
pub struct Choice {
    /// The most expensive one, if its cost has any meaning.
    pub main: Option<usize>,
    /// The one with the largest area, which says what explodes.
    pub widest: Option<usize>,
    /// Those that put something on a place, such as a mine.
    pub placed: Vec<usize>,
    /// Whether somebody very large appears.
    pub summons_giant: bool,
}

impl Choice {
    /// Looks at all effects, or only at the first one of an ingredient, whose others are not known yet.
    pub fn of(item: &MagicItem<'_>, rules: &Rules<'_>) -> Self {
        /// The size of a race, from 0 for small on.
        const VERY_LARGE: u32 = 3;

        let (costs, forms) = (&rules.tuning.costs, rules.forms);
        let mut choice = Self::default();
        let (mut highest_cost, mut largest_area) = (-1, 0);
        for (place, effect) in effects_that_count(item).iter().enumerate() {
            let data = &effect.base.data;
            let cost = truncated(effect.cost(costs, None));
            if !effect.is_disabled() && cost > highest_cost {
                (choice.main, highest_cost) = (Some(place), cost);
            }
            if data.delivery == Some(Delivery::TargetLocation) && data.projectile.is_some() {
                choice.placed.push(place);
            }
            if data.archetype == Some(Archetype::SummonCreature) {
                let person = data.associated.and_then(|person| forms.get(Link::<Person>::new(person.id)));
                let race = person.and_then(|person| forms.get(person.data.race?));
                choice.summons_giant |= race.is_some_and(|race| race.data.numbers.size == VERY_LARGE);
            }
            // The area of a wall is that of what flies.
            if !rules.lasts_like_a_wall(effect) && effect.area() > largest_area {
                (choice.widest, largest_area) = (Some(place), effect.area());
            }
        }
        choice
    }
}

/// The effects that hit somebody: only the first one of an ingredient.
pub(super) fn effects_that_count<'e, 'a>(item: &'e MagicItem<'a>) -> &'e [Effect<'a>] {
    let count = if matches!(item.source, Source::Ingredient(_)) { 1 } else { usize::MAX };
    &item.effects[..count.min(item.effects.len())]
}

/// Whether the explosion of an effect finds whom the magic hits. Otherwise the caster does.
pub(super) fn explosion_hits(effect: &Effect<'_>, forms: &Forms) -> bool {
    let explosion = effect.base.data.explosion.and_then(|explosion| forms.get(explosion));
    explosion.is_some_and(|explosion| explosion.data.flags & Explosion::CHAIN != 0)
}
