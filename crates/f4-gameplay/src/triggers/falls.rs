//! Ragdolls, falling and getting up, and who dies of an animation.

use f4_ai::{
    life::{Interacting, KnockedDown},
    movement::body::fall::Support,
};
use f4_save::actor::Attention;

use super::{Animated, Animation, Change, Deed, Mover, Others, Rising, Walker};

impl<O: Others> Animated<'_, O> {
    pub(super) fn move_by(&mut self, after: Mover) {
        let Some(before) = self.body.mover else {
            return;
        };
        if self.body.is_in_combat && before != after {
            self.act(Deed::AnnounceMover { before, after });
        }
        self.act(Deed::MoveBy(after));
    }

    pub(super) fn add_ragdoll(&mut self) {
        if !self.body.has_physics || !self.body.has_model {
            return;
        }
        self.act_if_thinking(Deed::AllowDeathPush(false));
        if self.body.is_ragdoll_in_physics {
            return;
        }
        for deed in [Deed::ResetRagdoll, Deed::AddRagdoll, Deed::AddBodies] {
            self.act(deed);
        }
        if !self.body.has_ragdoll && !self.body.graph_runs {
            self.act(Deed::FreeAttachments);
        }
    }

    pub(super) fn remove_ragdoll(&mut self) {
        if self.body.has_physics && self.body.has_model {
            self.act(Deed::RemoveBodies);
        }
    }

    pub(super) fn turn_limp(&mut self) {
        /// How long the joints take to become firm.
        const EASING_SECONDS: f32 = 3.0;

        if !self.body.has_ragdoll {
            for deed in [Deed::StopGraph, Deed::FreeAttachments, Deed::FallApart] {
                self.act(deed);
            }
            return;
        }
        self.act_if_thinking(Deed::AllowDeathPush(true));
        if !self.body.knows_physics {
            self.act(Deed::EnterPhysics);
        }
        for deed in [Deed::EaseJoints(EASING_SECONDS), Deed::BeginRagdoll, Deed::EndForcedGraph] {
            self.act(deed);
        }
        if self.posture.interacting == Interacting::Yes && self.body.stays_in_furniture {
            self.act(Deed::LeaveFurniture);
        }
        self.act(Deed::AddWalker(false));
    }

    pub(super) fn begin_to_get_up(&mut self) {
        if self.body.has_walker {
            self.act(Deed::PlaceWalker);
            if self.body.has_physics && self.body.is_supported {
                self.act(Deed::EndJump);
            }
            self.act(Deed::UpdateTilt);
            let walker = if self.body.wears_power_armor {
                Walker::InAir
            } else if self.body.only_swims {
                Walker::OnlySwims
            } else if self.body.rising == Rising::FromWater {
                if self.body.is_player {
                    self.act(Deed::TellSwims);
                }
                Walker::Swims
            } else {
                Walker::InAir
            };
            self.act(Deed::SetWalker(walker));
            self.act(Deed::AddWalker(self.body.has_physics));
        }
        match self.body.rising {
            Rising::FromDeath => self.posture.is_reanimating = true,
            Rising::FromGround | Rising::FromWater => self.posture.knocked = KnockedDown::GettingUp,
            Rising::Unknown => {}
        }
    }

    pub(super) fn finish_getting_up(&mut self) {
        if self.body.is_loading {
            return;
        }
        // Some animations leave out the beginning.
        if self.posture.knocked != KnockedDown::GettingUp && !self.posture.is_reanimating {
            self.begin_to_get_up();
        }
        if self.body.floats && self.body.has_walker {
            self.act(Deed::MoveWalker);
        }
        self.act(Deed::RemoveBodies);
        match self.body.rising {
            Rising::FromDeath => {
                self.act(Deed::FinishReanimating);
                self.act(Deed::FollowAnimations);
            }
            Rising::FromGround | Rising::FromWater => self.act(Deed::ClearKnocked),
            Rising::Unknown => {}
        }
    }

    pub(super) fn get_up_after_ragdoll(&mut self, payload: &str) {
        if Change::of(payload) == Some(Change::Exit) {
            self.finish_getting_up();
        }
    }

    pub(super) fn be_knocked_down(&mut self) {
        if self.body.can_fall {
            if self.body.attention == Some(Attention::High) {
                self.act(Deed::Throw { whom: None, force: 0.0 });
                self.act(Deed::Desynchronize(None));
            }
        } else if self.body.is_dead_for_good {
            self.others.animate(Animation::Base);
        }
    }

    pub(super) fn knock_down_opponent(&mut self) {
        if let Some(opponent) = self.body.opponent
            && opponent.can_fall
            && opponent.attention == Some(Attention::High)
        {
            self.act(Deed::Throw { whom: Some(opponent.key), force: self.rules.knockdown.force });
            self.act(Deed::Desynchronize(Some(opponent.key)));
        }
    }

    pub(super) fn be_killed(&mut self) {
        if self.body.is_death_held {
            self.act_if_thinking(Deed::ForgetHeldDeath);
        }
        self.act(Deed::Die { killer: self.body.partner });
    }

    pub(super) fn hold_death(&mut self, payload: &str) {
        if let Some(change) = Change::of(payload) {
            self.act(Deed::HoldDeath(change.begins()));
        }
    }

    pub(super) fn allow_pitch(&mut self, allows: bool) {
        if self.body.has_walker {
            self.act(Deed::AllowPitch(allows));
        }
    }

    pub(super) fn jump(&mut self) {
        if self.body.has_walker && self.body.is_walker_in_physics && !self.body.is_on_mount {
            // What one can ride gets no help out of water.
            let from_water = self.body.is_swimming && !self.body.is_mount;
            let support = if from_water { Support::Water } else { Support::Ground };
            let height = self.rules.jumps.height(0.0, self.body.scale, support, 0.0);
            self.act(Deed::Jump { height });
        }
    }
}
