//! Fights that are so far from the player that nobody sees them: blows are not done, but only counted.

use f4_core::settings::settings;

use super::{Combatant, Turn, is_on_way};
use crate::combat::{controller::PathKey, tree::Next};

settings! {
    /// How people fight who are far from the player.
    pub struct FarFightSettings {
        /// How likely somebody hits their target in each frame in which they are updated.
        chance: f32 = Game("fCombatLowTargetHitPercent", 0.5),
        /// The same if the target flees.
        chance_if_fleeing: f32 = Game("fCombatLowFleeingTargetHitPercent", 0.25),
    }
}

/// Hurts the target now and then, for as long as it is near.
pub(super) fn attack(turn: &mut Turn<'_, impl Combatant>) -> Next {
    let damage = turn.who.damage_per_second();
    let settings = &turn.rules.far_fights;
    let chance = if turn.who.is_target_fleeing() { settings.chance_if_fleeing } else { settings.chance };
    if turn.random.unit() <= chance {
        turn.who.hurt_target(damage);
    }
    Next::Stay
}

/// Goes on with the way to the target.
pub(super) fn pursue(path: PathKey, turn: &mut Turn<'_, impl Combatant>) -> Next {
    turn.who.update_path(path);
    if is_on_way(turn.who.path_state(path).0) { Next::Stay } else { Next::Ascend }
}
