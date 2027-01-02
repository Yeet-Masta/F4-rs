//! What is wrong with the player: crippled limbs, drugs, addictions and radiation.

use f4_forms::{FormId, Link};

use super::{Person, effects::Cause, value};

/// What the figure shows of the player's state: one flag for each thing that is wrong.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ailments {
    /// Limbs that are crippled: the left arm, the right arm, the left leg and the right leg, from the lowest bit on.
    pub body: u32,
    /// What one sees at the face, from the lowest bit on: a limb is crippled, a drug works on which one can depend, an
    /// addiction, much radiation, the head is crippled.
    pub head: u32,
}

impl Ailments {
    /// Looks at the player. `lethal_rads` is the setting `fLethalRads`.
    pub fn of(person: &impl Person, lethal_rads: f32) -> Self {
        /// The part of the lethal radiation from which on one sees it.
        const VISIBLE_RADS: f32 = 0.6;
        const LIMBS: [FormId; 4] = [value::LEFT_ARM, value::RIGHT_ARM, value::LEFT_LEG, value::RIGHT_LEG];

        let now = |value| person.value(Link::new(value));
        let body = (0..).zip(LIMBS).fold(0, |flags, (bit, limb)| flags | u32::from(is_crippled(now(limb))) << bit);
        let effects = person.effects();
        let has =
            |cause| effects.iter().any(|effect| effect.cause == Some(cause) && effect.is_active && !effect.is_hidden());
        let head = [
            body != 0,
            has(Cause::AddictiveDrug),
            has(Cause::Addiction),
            now(value::RADIATION) >= lethal_rads * VISIBLE_RADS,
            is_crippled(now(value::HEAD)),
        ];
        let head = (0..).zip(head).fold(0, |flags, (bit, is_so)| flags | u32::from(is_so) << bit);
        Self { body, head }
    }
}

/// How much of the radiation that kills the player has, from 0 to 1. Meters show it.
pub fn radiation_share(person: &impl Person, lethal_rads: f32) -> f32 {
    (person.value(Link::new(value::RADIATION)) / lethal_rads).clamp(0.0, 1.0)
}

/// Whether nothing is left of the condition of a limb. What is no number (NaN) counts as nothing.
fn is_crippled(condition: f32) -> bool {
    const NEXT_TO_NOTHING: f32 = 0.0001;
    condition.is_nan() || condition.abs() <= NEXT_TO_NOTHING
}

#[cfg(test)]
mod tests {
    use super::is_crippled;

    #[test]
    fn limbs_are_crippled_when_next_to_nothing_is_left() {
        assert_eq!([0.0, -0.0, 0.0001, f32::NAN].map(is_crippled), [true; 4]);
        assert_eq!([0.000_101, 100.0, -5.0].map(is_crippled), [false; 3]);
    }
}
