//! Being knocked over, and getting up.
//!
//! An explosion [asks](Hurt::ask_to_throw) for somebody to be thrown, and they are [thrown](Hurt::throw) a moment
//! later. Paralysis lets them [fall where they stand](Hurt::paralyze). Each frame, [`update_fall`](Hurt::update_fall)
//! looks whether the animation has let go of them, and whether they lie still or have lain for long enough. Then they
//! [stand up](Hurt::stand_up), unless they are dead by now.

use f4_ai::life::{Interacting, KnockedDown, LifeState, Weapon};
use f4_core::{maths, settings::settings};
use f4_world::ActorKey;
use glam::Vec3;

use super::{Animation, Deed, Hurt, Others, Stumble};

settings! {
    /// How somebody falls over.
    pub struct FallRules {
        /// How long they lie at most, in seconds.
        down_seconds: f32 = Game("fExplosionKnockStateExplodeDownTime", 15.0),
        /// The force of an explosion that counts as a whole one for those without a ragdoll.
        whole_force: f32 = Game("fMagicExplosionPowerMax", 100.0),
        /// How fast a whole one pushes them, in game units per second.
        walker_speed: f32 = Game("fMagicExplosionIncorporealMult", 600.0),
        /// For how many seconds.
        walker_seconds: f32 = Game("fMagicExplosionIncorporealTime", 1.25),
        /// How long it takes to die, in seconds.
        dying_seconds: f32 = Game("fDyingTimer", 3.0),
    }
}

/// How many crippled legs keep somebody on the ground.
const LEGS: u8 = 2;

/// What [`Hurt::update_fall`] has to know for one frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// How many seconds it takes.
    pub seconds: f32,
    /// Whether they [lie still](super::fall::Motion::is_rest).
    pub is_at_rest: bool,
    /// Whether the player holds them.
    pub is_held_by_player: bool,
    /// Whether the model has the bone of the trunk.
    pub has_trunk: bool,
    /// Whether they have a face that moves.
    pub has_living_face: bool,
    /// How they lie, if the model has the bones for it.
    pub lying: Option<Lying>,
}

/// How somebody lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lying {
    /// The way from the root of the skeleton to the head.
    pub to_head: Vec3,
    /// Whether they are on their back.
    pub is_on_back: bool,
}

impl<O: Others> Hurt<'_, O> {
    /// Whether something can knock them over. Dead bodies count if `dead_count`, or if they are in furniture.
    pub fn can_fall(&self, dead_count: bool) -> bool {
        let Self { body, .. } = *self;
        let may_by_life = dead_count || !body.life.is_dead() || self.posture.interacting == Interacting::Yes;
        may_by_life
            && !body.is_immobile
            && body.life != LifeState::Restrained
            && !body.is_never_knocked_down
            && body.crippled_legs != LEGS
    }

    /// Whether they are a ragdoll, or have to become one.
    pub fn is_limp(&self) -> bool {
        let Self { body, .. } = *self;
        let is_corpse = body.life.is_dead_for_good() && !self.posture.is_reanimating;
        let falls = !matches!(self.posture.knocked, KnockedDown::No | KnockedDown::Down | KnockedDown::GettingUp);
        body.is_paralyzed || is_corpse || falls || body.graph_wants_ragdoll
    }

    /// Whether they are on the ground, or about to be. Lying with crippled legs does not count.
    pub fn is_knocked_out(&self) -> bool {
        !matches!(self.posture.knocked, KnockedDown::No | KnockedDown::Down)
    }

    /// Whether they stay on the ground, as both their legs are crippled.
    pub fn lies_crippled(&self) -> bool {
        self.posture.knocked == KnockedDown::Down
    }

    /// Whether the animation of their bones moves them, and not their own steps.
    ///
    /// `dies_in_animation` says whether an animation shows how they die, and `is_held` whether the graph holds that
    /// animation in its place.
    pub fn moves_with_bones(&self, dies_in_animation: bool, is_held: bool) -> bool {
        let gets_up = self.posture.knocked == KnockedDown::GettingUp && !self.body.floats;
        self.body.thinks
            && (self.is_limp() || self.posture.is_reanimating || gets_up)
            && !(dies_in_animation && is_held)
    }

    /// Asks for [`throw`](Self::throw) at a safe moment.
    pub fn ask_to_throw(&mut self, from: Vec3, force: f32) {
        if self.wounds.near.is_some() {
            self.others.act(Deed::QueueThrow { from, force });
        }
    }

    /// An explosion at `from` throws them over. Those without a ragdoll are only pushed, and those whom nothing knocks
    /// over stagger.
    ///
    /// `position` is where their capsule is, and `keeps_out_of_walls` says whether something looks after the ragdoll.
    pub fn throw(&mut self, from: Vec3, force: f32, position: Vec3, keeps_out_of_walls: bool) {
        if self.wounds.near.is_none() {
            return;
        }
        let Self { body, rules, .. } = *self;
        if !self.can_fall(false) {
            if body.is_never_knocked_down && !body.life.is_dead_for_good() && !body.is_immobile {
                let strength = self.others.stagger_strength(force as i32);
                self.stagger(strength, Stumble::Blow, None);
            }
            return;
        }
        self.others.act(Deed::EndMuzzleFlashes);
        if !body.has_ragdoll {
            if body.has_walker {
                let part = force / rules.falls.whole_force;
                let away = maths::direction((position - from).with_z(0.0));
                let velocity = away * (rules.falls.walker_speed * part);
                self.others.act(Deed::PushWalker { velocity, seconds: rules.falls.walker_seconds * part });
            }
            return;
        }

        self.posture.knocked = KnockedDown::AboutToBeThrown;
        if body.uses_furniture {
            self.others.act(Deed::LeaveFurniture { always: true });
        }
        self.others.act(Deed::NoteTime);
        if !body.has_model {
            return;
        }
        if keeps_out_of_walls {
            self.others.act(Deed::PrepareRagdoll);
        }
        for deed in
            [Deed::TouchAsDead, Deed::EnterPhysics, Deed::RemoveAttachments, Deed::BeginRagdoll, Deed::SetGetUpType]
        {
            self.others.act(deed);
        }
        self.show_fall();
        self.others.act(Deed::UpdateModel);
        if force > 0.0 {
            self.others.act(Deed::PushAway { from, force });
        }
    }

    /// Lets them fall where they stand, as they cannot move any more.
    pub fn paralyze(&mut self) {
        let may_fall = matches!(self.posture.knocked, KnockedDown::No | KnockedDown::GettingUp);
        if self.wounds.near.is_none() || !self.body.is_paralyzed || !may_fall {
            return;
        }
        if self.body.uses_furniture {
            self.others.act(Deed::LeaveFurniture { always: false });
        }
        for deed in [Deed::StopCasting, Deed::EndMuzzleFlashes, Deed::SaveBody, Deed::EnterPhysics] {
            self.others.act(deed);
        }
        self.posture.knocked = KnockedDown::Out;
        for deed in [
            Deed::TouchAsDead,
            Deed::BeginRagdoll,
            Deed::UpdateJoints,
            Deed::RemoveAttachments,
            Deed::RestoreMass,
            Deed::JoinParts,
            Deed::SetGetUpType,
        ] {
            self.others.act(deed);
        }
        self.show_fall();
    }

    fn show_fall(&mut self) {
        if self.body.is_player {
            self.others.act(Deed::WatchDown(true));
        }
        // They fall as ragdolls in any case.
        let _ = self.others.animate(Animation::KnockOver);
    }

    /// Goes on with falling, lying and getting up for a frame.
    pub fn update_fall(&mut self, scene: &Scene) {
        let Some(near) = &mut self.wounds.near else { return };
        let Self { body, rules, .. } = *self;
        match self.posture.knocked {
            KnockedDown::Waiting => {
                if !body.has_ragdoll {
                    if let Some(heading) = scene.lying.and_then(|lying| lying.heading()) {
                        self.others.act(Deed::SetHeading(heading));
                    }
                    self.others.act(Deed::UpdateJoints);
                    self.posture.knocked = KnockedDown::GettingUp;
                }
                self.others.act(Deed::SaveBodyNoMore);
                self.others.act(Deed::ForgetRagdoll);
            }
            KnockedDown::Out if body.life == LifeState::EssentialDown => {}
            KnockedDown::Out | KnockedDown::Thrown => {
                let must_lie = body.life.is_dead_for_good() || body.is_paralyzed || scene.is_held_by_player;
                if !must_lie && (scene.is_at_rest || near.down_seconds <= 0.0) {
                    near.down_seconds = 0.0;
                    self.posture.knocked = KnockedDown::WaitingForGame;
                    self.others.act(Deed::QueueStandUp);
                } else {
                    near.down_seconds -= scene.seconds;
                }
            }
            // The ragdoll has to take over from the animation first.
            KnockedDown::AboutToBeThrown | KnockedDown::AboutToBeOut if !body.has_ragdoll && scene.has_trunk => {}
            about_to @ (KnockedDown::AboutToBeThrown | KnockedDown::AboutToBeOut) => {
                self.others.act(Deed::StopTalking);
                near.down_seconds = rules.falls.down_seconds;
                self.posture.knocked =
                    if about_to == KnockedDown::AboutToBeOut { KnockedDown::Out } else { KnockedDown::Thrown };
                if scene.has_living_face {
                    self.others.act(Deed::StillFace);
                }
                self.others.act(Deed::LowerWalker);
            }
            KnockedDown::No | KnockedDown::GettingUp | KnockedDown::Down | KnockedDown::WaitingForGame => {}
        }
    }

    /// Lets them stand again. If `legs_count`, somebody with two crippled legs stays on the ground.
    ///
    /// `is_ragdoll` says whether their ragdoll is in physics now, and `has_still_face` whether it
    /// [went still](Deed::StillFace).
    pub fn stand_up(&mut self, legs_count: bool, is_ragdoll: bool, has_still_face: bool) {
        let Self { body, .. } = *self;
        if self.wounds.near.is_none() || self.posture.knocked == KnockedDown::No || body.is_paralyzed {
            return;
        }
        if body.life.is_dead_for_good() {
            self.posture.knocked = KnockedDown::No;
            return;
        }
        if body.is_in_physics {
            if is_ragdoll {
                self.others.act(Deed::EndRagdoll);
                self.others.act(Deed::FollowAnimations);
            } else {
                self.others.act(Deed::UpdateJoints);
            }
        }
        for deed in [Deed::ForgetDroppedWeapons, Deed::ForgetRagdoll, Deed::SaveBodyNoMore] {
            self.others.act(deed);
        }
        if has_still_face {
            self.others.act(Deed::WakeFace);
        }
        let stays = legs_count && !body.is_player && body.crippled_legs == LEGS;
        self.posture.knocked = if stays { KnockedDown::Down } else { KnockedDown::No };
        if body.is_player {
            self.others.act(Deed::WatchDown(false));
        }
        // What they began to do with their weapon begins anew.
        self.posture.weapon = match self.posture.weapon {
            Weapon::Drawing => Weapon::WantsToDraw,
            Weapon::PuttingAway => Weapon::WantsToPutAway,
            other => other,
        };
        self.others.act(Deed::UpdateWeapon);
    }

    /// Turns them into a limp ragdoll at once, away from somebody.
    ///
    /// `frees_attachments` lets what hangs on them move too, and `unlocks_bones` ends what holds single bones.
    pub fn fall_limp(&mut self, from: Option<ActorKey>, frees_attachments: bool, unlocks_bones: bool) {
        /// So little that nothing moves, but the graph takes over what it has to do.
        const NO_TIME: f32 = 0.0001;

        if frees_attachments {
            self.others.act(Deed::FreeAttachments);
        }
        if unlocks_bones {
            self.others.act(Deed::UnlockBones);
        }
        if self.others.animate(Animation::FallLimp(from)) {
            self.others.act(Deed::UpdateGraph(NO_TIME));
        } else {
            self.others.act(Deed::BeginRagdoll);
        }
    }

    /// Lets somebody fall who died while nobody could see it. `who` is that person, and `died_unseen` is cleared. The
    /// player never needs it.
    pub fn fall_late(&mut self, who: ActorKey, died_unseen: &mut bool, keeps_out_of_walls: bool) {
        let Self { body, rules, .. } = *self;
        if body.is_player || !*died_unseen || !body.thinks || !body.has_model {
            return;
        }
        if keeps_out_of_walls {
            self.others.act(Deed::PrepareRagdoll);
        }
        self.others.act(Deed::BeginDying);
        if body.has_walker {
            self.others.act(Deed::RemoveWalker);
        }
        self.others.act(Deed::SaveBody);
        self.others.act(Deed::NoteTime);
        self.fall_limp(Some(who), false, false);
        self.others.act(Deed::WaitForDeath(rules.falls.dying_seconds));
        *died_unseen = false;
    }

    /// Ends aiming, as they look at nothing any more.
    pub fn stop_aiming(&mut self) {
        self.others.act(Deed::ForgetLookTarget);
        if let Some(near) = &mut self.wounds.near {
            near.is_aiming = false;
        }
    }
}
