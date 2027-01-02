//! Taking damage, and getting everything back.

use f4_forms::{Link, actor_value::ActorValue};
use f4_world::ActorKey;

use super::{ActorLife, Deed, LifeState, Others};

/// Some damage to somebody's health.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Harm {
    /// How much, before the difficulty changes it.
    pub damage: f32,
    /// Who does it.
    pub attacker: Option<ActorKey>,
    /// What the difficulty makes of damage that the player does or takes. It is not asked for any other.
    pub player_factor: f32,
    /// Whether nothing can harm them.
    pub is_invulnerable: bool,
    /// Whether they are in somebody's deadly move, which decides itself what happens to them.
    pub is_in_kill_move: bool,
}

impl<O: Others> ActorLife<'_, O> {
    /// Takes from their health. Returns whether they are dead after it.
    ///
    /// Whoever is down and can be killed after all gets hurt as if they stood.
    pub fn harm(&mut self, harm: &Harm) -> bool {
        if harm.is_invulnerable || harm.is_in_kill_move {
            return false;
        }
        let player = Some(self.who.player);
        if self.life.state == LifeState::EssentialDown && self.can_be_killed_by(harm.attacker) {
            self.life.state = LifeState::Alive;
        }
        let involves_player = self.who.is_player() || harm.attacker == player;
        let damage = if involves_player { harm.player_factor * harm.damage } else { harm.damage };
        if damage > 0.0 {
            if self.who.is_fighting {
                self.act(Deed::TellFighter { attacker: harm.attacker, damage });
            }
            let counts = !self.who.is_player()
                && self.who.thinks()
                && !self.life.protection.is_essential
                && self.can_be_killed_by(harm.attacker);
            if counts && harm.attacker == player {
                self.life.damage_by_player += damage;
            }
            self.act(Deed::ChangeHealth { by: -damage, cause: harm.attacker });
            self.act(Deed::TellScriptsOfDamage(harm.damage));
        }
        self.life.state.is_dead()
    }
}

/// What gives somebody all their health and limbs back: each value, and how much to restore of it.
///
/// `damage` says what damage has done to a value: below 0 if it took from it, and above 0 for radiation, which it adds.
/// The player keeps their radiation. One more than necessary is restored each time, so that rounding leaves nothing.
pub fn full_recovery(
    damage: impl Fn(Link<ActorValue>) -> f32,
    health: Link<ActorValue>,
    radiation: Link<ActorValue>,
    conditions: impl IntoIterator<Item = Link<ActorValue>>,
    is_player: bool,
) -> Vec<(Link<ActorValue>, f32)> {
    let lost = |value| {
        let damage = damage(value);
        (damage < 0.0).then_some((value, 1.0 - damage))
    };
    let gained = (damage(radiation) > 0.0 && !is_player).then(|| (radiation, damage(radiation) + 1.0));
    lost(health).into_iter().chain(gained).chain(conditions.into_iter().filter_map(lost)).collect()
}
