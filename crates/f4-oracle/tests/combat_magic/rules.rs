//! The same settings for both sides.

use f4_ai::combat::{aim::AimSettings, magic::Rules, weapons::magic::Durations};
use f4_oracle::game::Game;

use super::stage::Shared;

/// Settings by chance, or those of the game if `seed` is 0.
pub fn rules(game: &Game, seed: u32) -> (Rules, Durations, AimSettings) {
    let mut shared = Shared::default();
    let mut rules = Rules::default();
    let (mut durations, mut aims): (Durations, AimSettings);
    macro_rules! each {
        ($action:ident, $($group:expr),*) => {$($action!($group);)*};
    }
    macro_rules! vary {
        ($group:expr) => {
            $group = shared.vary(game, seed)
        };
    }
    macro_rules! adjust {
        ($group:expr) => {
            shared.adjust(&mut $group)
        };
    }
    macro_rules! all {
        ($action:ident) => {
            each! {
                $action, rules.casting, rules.spans, rules.least_times, rules.ward, rules.pauses, rules.distances,
                rules.restoring, rules.healing, rules.immediate, rules.held, rules.engagement, durations, aims
            }
        };
    }
    all!(vary);
    all!(adjust);
    (rules, durations, aims)
}
