//! Magic: what spells, enchantments, food and drugs do, how strong that is and what it costs.
//!
//! The game calls all of it magic, also a meal. The records in [`f4_forms::magic`] say what there is. A [`MagicItem`]
//! joins one of them with its effects, and answers what the rules of the game ask about it. Nothing here knows whom the
//! magic works on: what depends on people comes in as numbers, or through [`Caster`].

pub mod active;
mod archetype;
pub mod cast;
mod cost;
mod description;
mod effect;
pub mod effects;
pub mod extra;
mod item;
pub mod made;
pub(crate) mod resistance;
mod strength;

pub use archetype::{Associated, Nature, Traits};
pub use cost::{Caster, Costs, SkillUse};
pub use effect::{Effect, EffectFlags};
pub use item::{Enchantable, MagicItem, Source, abilities};
pub use strength::Strength;

/// `value` without what comes after the point. What does not fit, and no number at all, becomes the lowest number, as
/// processors do it.
fn truncated(value: f32) -> i32 {
    /// The lowest number that is too high, which is exact here.
    const TOO_HIGH: f32 = 2_147_483_648.0;
    if (-TOO_HIGH..TOO_HIGH).contains(&value) { value as i32 } else { i32::MIN }
}

/// `value`, but 0 if it is not above it.
fn positive(value: f32) -> f32 {
    if value > 0.0 { value } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::{positive, truncated};

    #[test]
    fn numbers_that_do_not_fit_become_the_lowest() {
        let numbers = [2.9, -2.9, 2_147_483_648.0, f32::NEG_INFINITY, f32::NAN];
        assert_eq!(numbers.map(truncated), [2, -2, i32::MIN, i32::MIN, i32::MIN]);
    }

    #[test]
    fn costs_are_never_below_nothing() {
        assert_eq!([1.5, 0.0, -1.5, f32::NAN].map(positive), [1.5, 0.0, 0.0, 0.0]);
    }
}
