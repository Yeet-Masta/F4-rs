//! Coming back to life, and what becomes of people and bodies when their place is reset.

use f4_save::actor::Attention;

use super::{ActorLife, Animation, Deed, LifeState, Others, Saved};

/// What matters for somebody who comes back to life, beside what a [`Subject`](super::Subject) says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Return {
    /// Whether the plugin placed them as a dead body. They never live.
    pub is_placed_dead: bool,
    /// Whether the plugin placed them unconscious.
    pub is_placed_unconscious: bool,
    /// Whether they are disabled.
    pub is_disabled: bool,
    /// Whether the cell where they are is loaded.
    pub is_cell_loaded: bool,
    /// Whether they turned to ash or goo.
    pub has_lost_look: bool,
    /// Whether they are important for their location.
    pub matters_in_location: bool,
    /// Whether they are the boss of a location that is cleared.
    pub is_boss: bool,
    /// Whether there is only one of their kind.
    pub is_unique: bool,
}

/// What matters for a reset of somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reset {
    /// Whether they are to be as at the start of the game in any case.
    pub is_forced: bool,
    /// Whether their record lets them come back.
    pub respawns: bool,
    /// Whether the player has ever seen them.
    pub was_seen: bool,
    /// Whether a leveled list chose them.
    pub is_leveled: bool,
    /// Whether the place where the plugin has them is in the cell where they are.
    pub starts_here: bool,
    /// How they come back.
    pub back: Return,
    /// What becomes of their body if they do not.
    pub body: BodyUse,
}

/// Who still needs a dead body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BodyUse {
    /// Whether it is disabled, so that nobody sees it anyway.
    pub is_disabled: bool,
    /// Whether a quest needs it, or something that it carries.
    pub is_for_quest: bool,
    /// Whether the game made the person while playing, and no plugin.
    pub is_made: bool,
}

/// Whether somebody may be reset, beside the hours that have to pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResetGuard {
    /// Whether the game looks at them at least from a middle distance.
    pub is_near: bool,
    /// Whether the save says that they never are.
    pub is_kept_by_save: bool,
    /// Whether they fill a place in a quest that has begun.
    pub is_in_quest: bool,
    /// Whether a script says that they never are.
    pub is_kept_by_script: bool,
    /// Whether their encounter zone never resets.
    pub is_zone_kept: bool,
}

impl ResetGuard {
    /// Whether they may be reset, also if they are near with `even_near`. The hours since somebody saw them are a
    /// matter of [`ResetHours`](f4_world::cells::reset::ResetHours).
    pub fn allows(self, even_near: bool) -> bool {
        let is_kept = self.is_kept_by_save || self.is_in_quest || self.is_kept_by_script || self.is_zone_kept;
        (even_near || !self.is_near) && !is_kept
    }
}

impl<O: Others> ActorLife<'_, O> {
    /// Lets them live again, with new things if `resets_inventory`.
    ///
    /// The player begins to think from nothing and keeps what they have.
    pub fn resurrect(&mut self, resets_inventory: bool, back: &Return) {
        let is_player = self.who.is_player();
        if is_player {
            self.act(Deed::ThinkAnew);
            self.life.forget_thoughts();
            self.act(Deed::EnterWorld);
        }
        self.live_again(resets_inventory && !is_player, back);
        if is_player {
            self.act(Deed::ResetGraph);
        }
    }

    fn live_again(&mut self, resets_inventory: bool, back: &Return) {
        if back.is_placed_dead {
            return;
        }
        let is_player = self.who.is_player();
        self.act(Deed::Undelete);
        self.act(Deed::ForgetSavedBody);
        self.act(Deed::RestoreLimbs);
        self.act(Deed::SaveNoMore(Saved::Limbs));
        self.act(Deed::Recover);
        self.act(Deed::DispelAll);
        if back.has_lost_look {
            self.act(Deed::RestoreLook);
        }
        self.act(Deed::ForgetPosture);
        self.life.state = LifeState::Alive;
        self.life.is_settled = false;
        self.act(Deed::ForgetCrimesAgainst);
        self.act(Deed::ForgetPlayerCrimes);
        self.act(Deed::RestoreHealth);
        self.act(Deed::SaveNoMore(Saved::Body));
        self.life.died_unseen = false;
        if !is_player && self.who.has_model {
            self.act(Deed::FollowAnimations);
            self.act(Deed::Appear { at_once: true });
        }
        if resets_inventory {
            self.act(Deed::ResetInventory);
        }
        self.set_state(if back.is_placed_unconscious { LifeState::Unconscious } else { LifeState::Alive });
        let mut thinks = self.who.thinks();
        if is_player || self.who.has_model || back.is_disabled {
            self.act(Deed::RestoreBody);
            self.act_if_thinking(Deed::PlaceWalker);
        } else if back.is_cell_loaded {
            if !thinks {
                self.act(Deed::BeginThinking);
                thinks = true;
            }
            self.act(Deed::LoadModel);
        }
        if back.matters_in_location {
            self.act(Deed::MarkInLocation { is_dead: false });
            if back.is_boss {
                self.act(Deed::CheckLocationCleared);
            }
        }
        if back.is_unique {
            self.act(Deed::ForgetDeadCount);
        }
        if thinks {
            self.act(Deed::ForgetLastWords);
        }
        self.act(Deed::ForgetArmorRating);
        self.others.animate(Animation::BeginAnew);
    }

    /// Puts them back to how they were at the start, as their place is reset. Who does not come back is removed if
    /// they are dead.
    pub fn reset(&mut self, reset: &Reset) {
        self.act(Deed::EnableAfterFading);
        let resets = reset.respawns || reset.is_forced;
        let is_chosen_anew = reset.is_leveled && (resets || !reset.was_seen);
        if is_chosen_anew {
            self.act(Deed::ChooseLeveled);
        }
        self.act(Deed::UseFurnitureAtOnce);
        if !resets && !is_chosen_anew {
            self.clear_body(reset.was_seen, &reset.body);
            return;
        }
        self.act(Deed::ForgetSavedState);
        self.act(Deed::ForgetSavedBody);
        let mut who = *self.who;
        if !who.thinks() {
            self.act(Deed::BeginThinking);
            who.attention = Some(Attention::Low);
        }
        let mut actor = ActorLife { who: &who, rules: self.rules, life: self.life, others: self.others };
        actor.begin_anew(reset, is_chosen_anew);
    }

    fn begin_anew(&mut self, reset: &Reset, is_chosen_anew: bool) {
        if reset.back.is_placed_dead {
            self.act(Deed::Undelete);
            self.act(Deed::ResetInventory);
        } else {
            self.resurrect(!is_chosen_anew, &reset.back);
            if !is_chosen_anew {
                self.act(Deed::ForgetValues);
            }
            self.act(Deed::DeleteAshes { is_final: false });
        }
        self.act(Deed::HideDroppedItems);
        if reset.starts_here {
            let as_placed = self.who.is_immobile || reset.back.is_placed_dead;
            self.act(Deed::Return { as_placed });
        }
    }

    /// Removes their body, if they are dead, somebody has seen them, and nobody needs it.
    pub fn clear_body(&mut self, was_seen: bool, body: &BodyUse) {
        if !self.life.state.is_dead() || !was_seen || body.is_disabled || body.is_for_quest {
            return;
        }
        self.act(Deed::Delete { is_final: body.is_made });
        self.act(Deed::DeleteAshes { is_final: true });
        self.act(Deed::HideDroppedItems);
    }
}
