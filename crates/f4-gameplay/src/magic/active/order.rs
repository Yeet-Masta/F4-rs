//! In which order effects stand in the list.

use std::cmp::Ordering;

use super::{ActiveEffect, ActiveEffects, EffectKey, Rules};
use crate::magic::{Effect, EffectFlags, truncated};

impl ActiveEffects {
    /// Puts an effect into its place in the list, unless it is there already.
    pub(super) fn sort_in(&mut self, key: EffectKey, rules: &Rules<'_>) {
        if self.order.contains(&key) {
            return;
        }
        // The order is not the same in both directions for effects of which only the strongest counts, so which ones
        // are compared matters. This is a search by halving as the original does it.
        let (mut from, mut to) = (0, self.order.len());
        while from < to {
            let middle = from + (to - from - 1) / 2;
            match self.compare(key, self.order[middle], rules) {
                Ordering::Greater => from = middle + 1,
                Ordering::Less => to = middle,
                Ordering::Equal => {
                    from = middle;
                    break;
                }
            }
        }
        self.order.insert(from, key);
    }

    fn compare(&self, one: EffectKey, other: EffectKey, rules: &Rules<'_>) -> Ordering {
        let compete = self.compete(one, other, rules);
        let find = |key| {
            let active = self.effects.get(key)?;
            Some((active, rules.parts(active)?.1))
        };
        let (Some(one), Some(other)) = (find(one), find(other)) else { return Ordering::Equal };
        if compete {
            // The stronger one comes first, where only whole numbers count.
            return truncated(other.0.strength(other.1) - one.0.strength(one.1)).cmp(&0);
        }
        sorting_text(one.0, one.1).cmp(&sorting_text(other.0, other.1))
    }
}

/// The text by which effects are sorted: first the name, then how strong they are, then how long they last.
///
/// Numbers are compared as text, so 10 comes before 9.
fn sorting_text(active: &ActiveEffect, effect: &Effect<'_>) -> Vec<u8> {
    /// What a number counts as if the effect has none.
    const NO_NUMBER: f32 = 1000.0;
    const LONGEST_NAME: usize = 30;

    let flags = effect.flags();
    let magnitude = if flags.contains(EffectFlags::NO_MAGNITUDE) { NO_NUMBER } else { active.strength(effect) };
    let duration = if flags.contains(EffectFlags::NO_DURATION) { NO_NUMBER } else { active.duration };
    let name = effect.base.data.title.as_deref().unwrap_or_default().as_bytes();
    let mut text = name[..name.len().min(LONGEST_NAME)].to_vec();
    text.extend([magnitude, duration].into_iter().flat_map(|number| {
        // A number that is undefined has a sign as well here, and Rust leaves it out.
        let sign = if number.is_nan() && number.is_sign_negative() { "-" } else { "" };
        format!("{sign}{number:.1}").into_bytes()
    }));
    text.make_ascii_lowercase();
    text
}
