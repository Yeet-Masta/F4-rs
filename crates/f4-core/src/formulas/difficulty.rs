//! What the difficulty that the player chose changes.

use super::not_negative;
use crate::settings::{Settings, Source, Value};

/// The difficulty of the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Difficulty {
    /// Very easy.
    VeryEasy,
    /// Easy.
    Easy,
    /// Normal.
    #[default]
    Normal,
    /// Hard.
    Hard,
    /// Very hard.
    VeryHard,
    /// Survival.
    Survival,
    /// The newer kind of survival, with hunger, thirst and sleep.
    TrueSurvival,
}

/// How a difficulty changes effects on their target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectFactors {
    /// Factor for the magnitude.
    pub magnitude: f32,
    /// Factor for the duration.
    pub duration: f32,
}

macro_rules! by_difficulty {
    ($($(#[$about:meta])* $field:ident: $name:literal = $defaults:expr,)*) => {
        /// Factors for each [`Difficulty`], in its order.
        #[derive(Clone, Copy, Debug)]
        pub struct DifficultyFactors {
            $($(#[$about])* pub $field: [f32; 7],)*
        }

        impl Default for DifficultyFactors {
            fn default() -> Self {
                Self { $($field: $defaults,)* }
            }
        }

        impl Settings for DifficultyFactors {
            fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
                $(
                    let names = [
                        concat!($name, "VE"),
                        concat!($name, "E"),
                        concat!($name, "N"),
                        concat!($name, "H"),
                        concat!($name, "VH"),
                        concat!($name, "SV"),
                        concat!($name, "TSV"),
                    ];
                    for (name, value) in names.into_iter().zip(&mut self.$field) {
                        visit(Source::Game, name, value.into());
                    }
                )*
            }
        }
    };
}

by_difficulty! {
    /// For damage to the player.
    damage_to_player: "fDiffMultHPToPC" = [0.5, 0.75, 1.0, 1.5, 2.0, 2.0, 2.0],
    /// For damage that the player does.
    damage_by_player: "fDiffMultHPByPC" = [2.0, 1.5, 1.0, 0.75, 0.5, 0.5, 0.5],
    /// For experience points.
    experience: "fDiffMultXP" = [0.5, 0.75, 1.0, 1.5, 2.0, 2.0, 2.0],
    /// For the chance that an enemy is legendary.
    legendary_chance: "fDiffMultLegendaryChance_" = [0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 20.0],
    /// For the rarity of what legendary enemies carry.
    legendary_rarity: "fDiffMultLegendaryRarity_" = [10.0, 5.0, 2.0, 1.0, 0.5, 0.1, 0.1],
    /// For the magnitude of some effects.
    effect_magnitude: "fDiffMultEffectMagnitude_" = [1.0, 1.0, 1.0, 1.0, 1.0, 0.1, 0.1],
    /// For the duration of some effects.
    effect_duration: "fDiffMultEffectDuration_" = [1.0, 1.0, 1.0, 1.0, 1.0, 0.1, 0.1],
}

impl DifficultyFactors {
    /// What a reward of `points` is worth.
    pub fn experience(&self, points: f32, difficulty: Difficulty) -> f32 {
        not_negative(self.experience[difficulty as usize] * points)
    }

    /// The factor for damage to the player or by the player.
    pub fn damage(&self, difficulty: Difficulty, to_player: bool) -> f32 {
        let factors = if to_player { self.damage_to_player } else { self.damage_by_player };
        factors[difficulty as usize]
    }

    /// The factors for effects. Where helpful ones are weaker, hostile ones are stronger.
    pub fn effects(&self, difficulty: Difficulty, hostile: bool) -> EffectFactors {
        let factor = |factors: [f32; 7]| {
            let factor = factors[difficulty as usize];
            if hostile && factor != 0.0 { 1.0 / factor } else { factor }
        };
        EffectFactors { magnitude: factor(self.effect_magnitude), duration: factor(self.effect_duration) }
    }
}

#[cfg(test)]
mod tests {
    use super::{Difficulty, DifficultyFactors, EffectFactors};

    #[test]
    fn difficulty_shifts_damage() {
        let factors = DifficultyFactors::default();
        assert_eq!(factors.damage(Difficulty::VeryHard, true), 2.0);
        assert_eq!(factors.damage(Difficulty::VeryHard, false), 0.5);
        assert_eq!(factors.experience(10.0, Difficulty::Easy), 7.5);
        assert_eq!(factors.effects(Difficulty::TrueSurvival, true), EffectFactors { magnitude: 10.0, duration: 10.0 });
    }
}
