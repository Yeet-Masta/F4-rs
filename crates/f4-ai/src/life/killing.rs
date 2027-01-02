//! What happens when somebody is killed.

use f4_save::actor::Attention;
use f4_world::ActorKey;

use super::{ActorLife, Animation, Deed, LifeState, News, Others, Person, Protection, Push, Saved, Sources};

/// Who kills somebody, and how.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Kill {
    /// Who does it.
    pub attacker: Option<ActorKey>,
    /// How much the last blow took. Only for those who hear that the player dies.
    pub damage: f32,
    /// Whether quests hear of it, if it is no murder.
    pub is_told: bool,
    /// Whether they go limp at once, instead of dying in an animation.
    pub is_limp: bool,
}

/// How somebody is knocked about, as far as it matters for dying.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Knock {
    /// Not at all, or lies on the ground. They fall as a ragdoll, in an animation if they can.
    #[default]
    None,
    /// Is about to fall, or gets up. They go limp at once.
    Changing,
    /// Is a ragdoll already, which goes on as it is.
    Falling,
}

/// Something that the actor uses, or somebody who uses them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interaction {
    /// They use something.
    Uses(Option<ActorKey>),
    /// Others use them, such as a mount.
    IsUsed(Option<ActorKey>),
}

/// How somebody is at the moment of their death, beside what a [`Subject`](super::Subject) says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scene {
    /// What says whether nobody can kill them.
    pub essential: Sources,
    /// What says whether only the player can.
    pub protected: Sources,
    /// Whether the player cannot die. Only for the player.
    pub is_immortal: bool,
    /// Whether they fly, and are of a kind that crashes when it is shot down.
    pub falls_from_sky: bool,
    /// Whether they are in a cell that belongs to the sky.
    pub is_in_sky: bool,
    /// Whether they began the fight.
    pub is_aggressor: bool,
    /// Whether they are paralyzed.
    pub is_paralyzed: bool,
    /// What they use, or who uses them.
    pub interaction: Option<Interaction>,
    /// Whether they swim.
    pub is_swimming: bool,
    /// Whether nothing gives them health back when they are tied up or unconscious. What sets this is not known.
    pub is_not_spared: bool,
    /// Their health now.
    pub health: f32,
    /// Their health when nothing has hurt them.
    pub full_health: f32,
    /// Whether something else than an order of the player interrupts what they do.
    pub is_interrupted: bool,
    /// Whether they use, or are about to use, furniture.
    pub is_seated: bool,
    /// Whether they are in a scene.
    pub is_in_scene: bool,
    /// Whether they belong to a faction that minds crimes.
    pub has_law: bool,
    /// Whether they are a friend or an ally of the player.
    pub is_friend: bool,
    /// Whether they never mind being hit by friends.
    pub ignores_friendly_hits: bool,
    /// Whether they are in one animation with the attacker.
    pub shares_animation: bool,
    /// Whether so much goes on that the game saves effort.
    pub is_busy: bool,
    /// The square of the distance to the player.
    pub distance_squared: f32,
    /// Whether the player's body cannot be seen, as the camera is in their eyes.
    pub is_body_hidden: bool,
    /// Whether V.A.T.S. already shows the death of the player.
    pub is_death_shown: bool,
    /// Whether somebody could make them drop what they hold.
    pub can_be_disarmed: bool,
    /// Who commands them.
    pub commander: Option<ActorKey>,
    /// Whether they are angry with the player.
    pub is_angry_with_player: bool,
    /// Whether they are important for their location.
    pub matters_in_location: bool,
    /// Whether they are the boss of a location that is not cleared yet.
    pub is_boss: bool,
    /// Whether they trespass.
    pub is_trespassing: bool,
    /// Whether their model is ready for physics.
    pub is_body_ready: bool,
    /// How they are knocked about.
    pub knock: Knock,
    /// Whether they are in an animation with somebody else.
    pub is_in_paired_animation: bool,
    /// Whether the blow may push them.
    pub can_be_pushed: bool,
    /// How hard the last blow pushes them.
    pub force: f32,
    /// Whether their behavior graph wants them to keep standing in the world, as it plays death itself.
    pub keeps_walker: bool,
    /// Whether their record keeps quests from hearing of their death.
    pub is_death_untold: bool,
    /// Whether they wear power armor.
    pub is_in_power_armor: bool,
    /// The hours since the calendar began.
    pub hour: f32,
    /// Whether they are in furniture, or getting in or out.
    pub is_interacting: bool,
}

impl<O: Others> ActorLife<'_, O> {
    /// Kills them, or lets them [fall down](Self::fall_down) if the attacker cannot kill them.
    ///
    /// Nobody dies twice, and children do not die. While death is [held back](super::Deferral), others are only told.
    pub fn kill(&mut self, kill: &Kill, scene: &Scene) {
        if let Some(near) = &mut self.life.near {
            near.is_kill_queued = false;
        }
        let is_dead = self.life.state.is_dead();
        if self.who.is_player() {
            if is_dead || scene.is_immortal {
                return;
            }
            let is_deferred = self.life.near.as_ref().is_some_and(|near| near.deferral.is_held());
            if !self.life.protection.is_essential && !is_deferred {
                self.tell(News::PlayerKilled { killer: kill.attacker, damage: kill.damage });
            }
            self.act(Deed::EndVats);
            self.act(Deed::CloseWorkshop);
        }
        if self.defer_death(scene.falls_from_sky, kill.attacker) {
            return;
        }
        if is_dead || self.who.is_child && !self.who.is_player() {
            return;
        }
        let mut death = Death::new(self, *kill, scene);
        death.end_what_runs();
        let has_gone_down = self.rules.mortality.spares_essential && !self.can_be_killed_by(kill.attacker);
        let mut death = Death::new(self, *kill, scene);
        if has_gone_down {
            if !death.spare() {
                return;
            }
        } else {
            death.die();
        }
        if self.life.state != LifeState::EssentialDown {
            self.act(Deed::LeaveSharedAnimations);
        }
        self.act(Deed::ForgetReservation);
        self.act(Deed::RemoveCrippleEffects);
    }
}

/// One death, from the blow to the fall.
struct Death<'a, 'b, O> {
    actor: &'a mut ActorLife<'b, O>,
    kill: Kill,
    scene: &'a Scene,
    /// Who answers for it: the player for companions.
    culprit: Option<ActorKey>,
}

impl<'a, 'b, O: Others> Death<'a, 'b, O> {
    fn new(actor: &'a mut ActorLife<'b, O>, kill: Kill, scene: &'a Scene) -> Self {
        let player = actor.who.player;
        let culprit = kill.attacker.map(|attacker| {
            let person = actor.others.person(attacker);
            if person.is_companion || person.stands_for_player { player } else { attacker }
        });
        Self { actor, kill, scene, culprit }
    }

    fn is_by_player(&self) -> bool {
        self.culprit == Some(self.actor.who.player)
    }

    /// Ends what they were doing. That happens also to those who only go down.
    fn end_what_runs(&mut self) {
        let Self { actor, scene, .. } = self;
        if scene.is_in_sky {
            actor.act(Deed::LeaveSky);
        }
        actor.life.protection = Protection::new(actor.life.state, scene.essential, scene.protected);
        actor.act(Deed::EndKillMove);
        actor.act(Deed::StandNormally);
        actor.act(Deed::EndCommand);
        actor.act_if_thinking(Deed::EndWeaponSounds);
        actor.act(Deed::EndLivingSounds);
        actor.life.is_murder = false;
        actor.act(Deed::NoteBody);
        actor.act(Deed::StopTalking);
        actor.act(Deed::EndInterruption);
        for deed in [
            Deed::ForgetGreetings,
            Deed::ForgetCrime,
            Deed::EndMuzzleFlashes,
            Deed::ForgetQueuedItems,
            Deed::ForgetDetected,
        ] {
            actor.act_if_thinking(deed);
        }
        if scene.is_paralyzed {
            actor.act(Deed::EndParalysis);
        }
        match scene.interaction {
            Some(Interaction::IsUsed(_)) => actor.act(Deed::KillUsers),
            Some(Interaction::Uses(_)) if !actor.who.stays_in_furniture => actor.act(Deed::LeaveFurniture),
            Some(Interaction::Uses(_)) | None => {}
        }
        actor.act_if_thinking(Deed::PrepareRagdoll);
        actor.act(Deed::StopCasting);
        actor.act(Deed::ForgetChosenMagic);
    }

    /// Whom they die with: the killer, or else who shares what they do.
    fn partner(&self) -> Option<ActorKey> {
        self.culprit.or_else(|| self.sharer())
    }

    fn sharer(&self) -> Option<ActorKey> {
        match self.scene.interaction {
            Some(Interaction::IsUsed(other) | Interaction::Uses(other)) => other,
            None => None,
        }
    }

    /// Lets them go down, as nobody can kill them. False if they only get some health back, and nothing else
    /// happens.
    fn spare(&mut self) -> bool {
        /// Seconds for which they can hold their breath then.
        const BREATH: f32 = 20.0;

        let Self { actor, scene, .. } = self;
        if actor.who.is_companion && scene.is_swimming {
            // They would drown.
            return true;
        }
        let is_helpless = matches!(actor.life.state, LifeState::Unconscious | LifeState::Restrained);
        if is_helpless && !scene.is_not_spared {
            let by = scene.full_health * actor.rules.mortality.spared_part - scene.health;
            actor.act(Deed::ChangeHealth { by, cause: None });
            return false;
        }
        actor.act(Deed::ForgetPlayerCrimes);
        if scene.is_interrupted {
            actor.act(Deed::EndInterruption);
        }
        if actor.who.thinks() {
            if let Some(close) = &mut actor.life.close {
                close.breath = BREATH;
            }
            actor.act(Deed::FreeFurniture);
            if scene.is_seated && !is_helpless && !actor.who.is_player() {
                actor.act(Deed::GetUpFromFurniture);
            }
        }
        actor.fall_down();
        true
    }

    fn die(&mut self) {
        let is_by_player = self.is_by_player();
        self.leave_others(is_by_player);
        let culprit = self.culprit.map(|culprit| self.actor.others.person(culprit));
        self.judge(culprit, is_by_player);
        self.actor.act(Deed::LeaveLiving);
        self.actor.act_if_thinking(Deed::SkipGreeting);
        // From here on, whoever gave the order counts as the killer.
        let killer = culprit.and_then(|person| person.commander).or(self.culprit);
        if self.actor.life.state != LifeState::Dying {
            self.reward(killer, is_by_player);
        }
        self.actor.act_if_thinking(Deed::FreeFurniture);
        self.actor.life.killer = killer;
        let animation = self.play_without_ragdoll();
        self.fall_silent(killer);
        let was_reanimated = self.actor.life.state == LifeState::Reanimated;
        if self.actor.who.is_player() {
            self.show_player();
        }
        self.actor.set_state(LifeState::Dying);
        self.alert(killer);
        if !was_reanimated {
            self.actor.act(Deed::AddDeathItems);
        }
        self.let_go();
        self.note_death();
        let attention = self.actor.who.attention;
        let is_near = matches!(attention, Some(Attention::High | Attention::MiddleHigh));
        if is_near && self.actor.who.has_model {
            self.fall(killer, animation);
        } else {
            self.actor.finish_death();
            self.actor.life.died_unseen = true;
        }
        self.tell_quests(killer);
    }

    /// Takes them out of what they share with others.
    fn leave_others(&mut self, is_by_player: bool) {
        let Self { actor, scene, .. } = self;
        actor.act_if_thinking(Deed::RemoveBumper);
        if is_by_player {
            actor.act(Deed::BecomeEnemy);
        }
        if scene.is_in_scene {
            actor.act(Deed::FinishSceneActions);
            actor.act(Deed::LeaveScene);
        }
        if is_by_player && !actor.who.is_player() {
            actor.act(Deed::TellPerksOfKill);
        }
    }

    /// Decides whether it is murder.
    fn judge(&mut self, culprit: Option<Person>, is_by_player: bool) {
        let Self { actor, scene, .. } = self;
        let Some(culprit) = culprit.filter(|culprit| culprit.is_known_enemy) else { return };
        if scene.is_aggressor || culprit.is_attacked_on_sight {
            actor.life.is_murder = false;
        } else if scene.has_law {
            actor.life.is_murder = true;
        }
        if is_by_player && scene.is_friend && scene.ignores_friendly_hits {
            actor.life.is_murder = false;
        }
    }

    /// Tells who killed whom, and what the player gets or answers for.
    fn reward(&mut self, killer: Option<ActorKey>, is_by_player: bool) {
        let Self { actor, scene, kill, .. } = self;
        actor.tell(News::Killed { killer });
        if is_by_player && actor.life.is_murder {
            actor.act(Deed::MarkMurderer);
        }
        if actor.who.is_player() || actor.who.is_companion && !is_by_player {
            return;
        }
        let mut damage = if actor.who.thinks() { actor.life.damage_by_player } else { 0.0 };
        if scene.shares_animation {
            damage += scene.health;
        }
        let stands_for_player = kill.attacker.is_some_and(|attacker| actor.others.person(attacker).stands_for_player);
        if stands_for_player || damage > 0.0 && actor.rules.rewards.counts_as_kill(damage, scene.full_health) {
            actor.act(Deed::GiveExperience { asks_perks: kill.attacker == Some(actor.who.player) });
        }
    }

    /// Plays how somebody without a ragdoll dies. Returns how long that takes, or nothing if they have no such
    /// animation.
    fn play_without_ragdoll(&mut self) -> Played {
        if self.actor.who.has_ragdoll {
            return Played::default();
        }
        let partner = self.sharer();
        let Self { actor, kill, .. } = self;
        if kill.is_limp {
            actor.act(Deed::FallLimp(partner));
            return Played::default();
        }
        match actor.others.animate(Animation::Die(partner)) {
            Some(seconds) => Played { seconds, is_own: true },
            None => {
                let seconds = actor.others.animate(Animation::DieSimply(partner)).unwrap_or_default();
                Played { seconds, is_own: false }
            }
        }
    }

    /// Lets them say their last words, and tells scripts.
    fn fall_silent(&mut self, killer: Option<ActorKey>) {
        let Self { actor, scene, .. } = self;
        actor.act_if_thinking(Deed::ForgetLookTargets);
        let limit = actor.rules.mortality.last_words_distance;
        let is_heard = actor.who.is_player() || !scene.is_busy || scene.distance_squared <= limit * limit;
        if actor.who.is_close() && is_heard {
            actor.act(Deed::SayLastWords);
        }
        actor.act_if_thinking(Deed::MoveEyes(false));
        actor.tell(News::Dying { killer });
    }

    fn show_player(&mut self) {
        let Self { actor, scene, .. } = self;
        actor.act(Deed::CloseMenus);
        if !actor.rules.mortality.shows_player_death {
            actor.act(Deed::WatchDown(true));
            return;
        }
        if scene.is_body_hidden {
            actor.act(Deed::ForgetBodyMotion);
        }
        if !scene.is_death_shown {
            actor.act(Deed::ShowDeath);
            if scene.is_body_hidden {
                actor.act(Deed::RestBody);
            }
        }
    }

    /// Lets others near hear of it, and ends the fight.
    fn alert(&mut self, killer: Option<ActorKey>) {
        let is_quiet = killer.is_some_and(|killer| self.actor.others.person(killer).is_sneaking);
        let seconds = self.actor.rules.mortality.noise;
        self.actor.act(Deed::MakeNoise { is_quiet, seconds });
        self.actor.act(Deed::TellGroup { killer });
        self.actor.act(Deed::StopFighting);
    }

    /// Lets go of weapons and magic.
    fn let_go(&mut self) {
        let Self { actor, scene, .. } = self;
        if actor.who.thinks() && scene.can_be_disarmed {
            let drops = !actor.who.has_ragdoll
                || actor.who.has_model
                    && actor.who.is_close()
                    && scene.commander.is_none()
                    && actor.others.random_below(100) < actor.rules.mortality.weapon_drops as u32;
            if drops {
                actor.act(Deed::DropWeapons);
            }
        }
        actor.act(Deed::ForgetMovement);
        actor.act(Deed::UnequipSpells);
        if scene.is_angry_with_player {
            actor.act(Deed::ForgetReactions);
        }
    }

    /// Writes down that they are dead, in the actor and in the world.
    fn note_death(&mut self) {
        let Self { actor, scene, .. } = self;
        actor.act_if_thinking(Deed::CloseEyes);
        actor.act_if_thinking(Deed::NoteTime);
        if actor.who.thinks() {
            actor.life.death_hour = scene.hour;
        }
        actor.act(Deed::CountDead);
        if scene.matters_in_location {
            actor.act(Deed::MarkInLocation { is_dead: true });
            if scene.is_boss {
                actor.act(Deed::CheckLocationCleared);
            }
        }
        if scene.is_trespassing {
            actor.act(Deed::ForgetTrespassing);
        }
        if actor.who.is_player() {
            actor.act_if_thinking(Deed::MarkPlayerDead);
        }
    }

    /// Lets the body fall.
    fn fall(&mut self, killer: Option<ActorKey>, played: Played) {
        let partner = self.partner();
        let Self { actor, scene, kill, .. } = self;
        if let Some(close) = &mut actor.life.close {
            let shortest = actor.rules.mortality.dying;
            close.dying_seconds = match kill.is_limp {
                true => 0.0,
                false if !actor.who.has_ragdoll && played.seconds > shortest => played.seconds,
                false => shortest,
            };
        }
        if scene.is_seated {
            actor.act(Deed::EnterPhysics);
        }
        if scene.is_body_ready {
            actor.act(Deed::TouchAsDead);
            if !played.is_own && scene.knock != Knock::Falling {
                self.collapse(partner);
                self.push(killer);
                self.actor.act(Deed::Save(Saved::Body));
            }
        }
        let Self { actor, scene, .. } = self;
        if scene.is_interacting && !actor.who.stays_in_furniture {
            actor.act(Deed::CountAsStanding);
        }
        if scene.keeps_walker && actor.who.has_ragdoll {
            actor.act(Deed::KeepWalker);
        } else {
            actor.act(Deed::RemoveWalker);
        }
    }

    /// Hands the body over to physics.
    fn collapse(&mut self, partner: Option<ActorKey>) {
        let Self { actor, scene, kill, .. } = self;
        if !actor.who.has_ragdoll {
            actor.act(Deed::NoteMotion);
            actor.act(Deed::MoveByPhysics);
            return;
        }
        actor.act(Deed::BeginRagdoll);
        if kill.is_limp || scene.knock == Knock::Changing || scene.is_in_paired_animation {
            actor.act(Deed::FallLimp(partner));
        } else {
            actor.life.dies_in_animation = actor.others.animate(Animation::Die(partner)).is_some();
        }
    }

    fn push(&mut self, killer: Option<ActorKey>) {
        let Self { actor, scene, kill, .. } = self;
        if !actor.who.is_close() || !scene.can_be_pushed {
            return;
        }
        let settings = actor.rules.mortality;
        let push = if kill.is_limp {
            Push::AtLeast
        } else if scene.force != settings.no_force {
            Push::Blow { attacker: killer, force: scene.force, magic_factor: settings.magic_push_factor }
        } else {
            Push::Onward { speed: settings.push }
        };
        actor.act(Deed::Push(push));
    }

    /// Tells quests, and cleans up.
    fn tell_quests(&mut self, killer: Option<ActorKey>) {
        let Self { actor, scene, kill, .. } = self;
        if !actor.life.is_murder && kill.is_told && !scene.is_death_untold {
            actor.tell(News::Story { killer });
        }
        actor.set_dies_from_bleedout(false);
        actor.act_if_thinking(Deed::ForgetKnock);
        if scene.is_in_power_armor {
            actor.act(Deed::LeavePowerArmor);
        }
        actor.act(Deed::UnlinkPowerArmor);
    }
}

/// An animation of somebody without a ragdoll.
#[derive(Clone, Copy, Debug, Default)]
struct Played {
    /// How long it takes.
    seconds: f32,
    /// Whether it is made for this death, so that nothing else moves the body.
    is_own: bool,
}
