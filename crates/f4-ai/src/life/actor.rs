//! From one state of life to another.

use f4_core::{formulas::experience::Rewards, settings::settings};
use f4_save::actor::Attention;
use f4_world::ActorKey;

use super::{
    Animation, Deed, Life, LifeState, News, Others, Saved,
    deferral::{Blow, Patience},
};

settings! {
    /// How long falling and dying takes, and what it does.
    pub struct Mortality {
        /// Whether those whom nobody can kill fall down instead.
        spares_essential: bool = Ini("bEssentialTakeNoDamage:GamePlay", true),
        /// The health at which somebody falls down is divided by this to get what they recover in each second.
        bleedout_rate: f32 = Game("fBleedoutRate", 15.0),
        /// Seconds that somebody stays down if the player fights them.
        enemy_down: f32 = Game("fEssentialDeathTime", 30.0),
        /// Seconds that others stay down.
        friend_down: f32 = Game("fEssentialCompanionDeathTime", 10.0),
        /// The part of their health that is left to people who are tied up or unconscious and cannot be killed.
        spared_part: f32 = Game("fEssentialHealthPercentReGain", 0.3),
        /// Seconds from dying to being dead.
        dying: f32 = Game("fDyingTimer", 3.0),
        /// Seconds for which others can hear a death.
        noise: f32 = Game("fActorAlertSoundTimer", 2.0),
        /// How far away the player hears somebody die when much goes on.
        last_words_distance: f32 = Game("fDeathSoundMaxDistance", 1000.0),
        /// How often in 100 deaths somebody drops their weapon.
        weapon_drops: i32 = Game("iDeathDropWeaponChance", 0),
        /// How fast a body falls if nothing else pushed it.
        push: f32 = Game("fDeathForceForceMin", 35.0),
        /// What the force of a deadly blow is multiplied with if it was magic.
        magic_push_factor: f32 = Game("fDeathForceSpellImpactMult", 2.0),
        /// The force that means that there was no blow.
        no_force: f32 = Ini("fDeathForceCleared:Combat", 1.0),
        /// Whether V.A.T.S. shows how the player dies.
        shows_player_death: bool = Ini("bVATSPlayerDeath:VATS", true),
    }
}

/// The settings that the rules for life and death use.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    /// How long falling and dying takes, and what it does.
    pub mortality: Mortality,
    /// How long a death can be held back.
    pub patience: Patience,
    /// For which kills the player gets experience.
    pub rewards: Rewards,
}

/// What the rules for life and death have to know about an actor at all times.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Subject {
    /// Who it is.
    pub key: ActorKey,
    /// Who is the player.
    pub player: ActorKey,
    /// How closely the game looks at them. Nothing if they do not think.
    pub attention: Option<Attention>,
    /// Whether they are a child, whom nobody can kill.
    pub is_child: bool,
    /// Whether they follow the player.
    pub is_companion: bool,
    /// Whether they have a model.
    pub has_model: bool,
    /// Whether they fight the player, or would like to.
    pub fights_player: bool,
    /// Whether they are about to appear behind a door, or to vanish in front of one.
    pub is_at_door: bool,
    /// Whether they sleep.
    pub is_asleep: bool,
    /// The health at which they fall down. See [`Bleedout::health`](f4_core::formulas::body::Bleedout::health).
    pub bleedout_health: f32,
    /// Whether the menu with what the player can say is about them.
    pub is_in_dialogue_menu: bool,
    /// Whether they sit or lie in furniture, and neither are about to nor get up.
    pub is_using_furniture: bool,
    /// Whether they are of a kind that stays in furniture after death.
    pub stays_in_furniture: bool,
    /// Whether their race never moves, such as turrets.
    pub is_immobile: bool,
    /// Whether they have a ragdoll.
    pub has_ragdoll: bool,
    /// Whether they fight.
    pub is_fighting: bool,
}

impl Subject {
    /// What is true of somebody of whom one knows nothing else.
    pub fn new(key: ActorKey, player: ActorKey) -> Self {
        Self {
            key,
            player,
            attention: None,
            is_child: false,
            is_companion: false,
            has_model: false,
            fights_player: false,
            is_at_door: false,
            is_asleep: false,
            bleedout_health: 0.0,
            is_in_dialogue_menu: false,
            is_using_furniture: false,
            stays_in_furniture: false,
            is_immobile: false,
            has_ragdoll: false,
            is_fighting: false,
        }
    }

    /// Whether this is the player.
    pub fn is_player(&self) -> bool {
        self.key == self.player
    }

    /// Whether they think at all.
    pub fn thinks(&self) -> bool {
        self.attention.is_some()
    }

    /// Whether the game looks at them most closely.
    pub fn is_close(&self) -> bool {
        self.attention == Some(Attention::High)
    }
}

/// The life of an actor for a moment, with all that it takes to change it.
///
/// What others have to do goes to [`Others`], in the order of the original.
#[derive(Debug)]
pub struct ActorLife<'a, O> {
    /// The settings.
    pub rules: &'a Rules,
    /// Who it is about.
    pub who: &'a Subject,
    /// What changes.
    pub life: &'a mut Life,
    /// Who does what follows.
    pub others: &'a mut O,
}

impl<O: Others> ActorLife<'_, O> {
    pub(super) fn act(&mut self, deed: Deed) {
        self.others.act(deed);
    }

    /// For somebody who thinks.
    pub(super) fn act_if_thinking(&mut self, deed: Deed) {
        if self.who.thinks() {
            self.act(deed);
        }
    }

    pub(super) fn tell(&mut self, news: News) {
        self.act(Deed::Tell(news));
    }

    /// Whether `attacker` can kill them.
    pub fn can_be_killed_by(&self, attacker: Option<ActorKey>) -> bool {
        self.life.protection.allows_killing(self.life.state, self.who.is_child, attacker, self.who.player)
    }

    /// Brings them into another state. Those whom nobody can kill go [down](LifeState::EssentialDown) instead of
    /// dying.
    pub fn set_state(&mut self, state: LifeState) {
        let dies = |state| matches!(state, LifeState::Dying | LifeState::Dead);
        let state = if self.rules.mortality.spares_essential && self.life.protection.is_essential && dies(state) {
            LifeState::EssentialDown
        } else {
            state
        };
        let before = self.life.state;
        if before == LifeState::Alive && (dies(state) || state == LifeState::EssentialDown) {
            self.act(Deed::StopWalking);
        }
        if state == LifeState::Dead {
            self.act_if_thinking(Deed::CloseEyesAtOnce);
            self.act(Deed::EndAwakeSound);
            self.act(Deed::StopRadio);
            self.act(Deed::HideSubtitle);
        }
        if state != LifeState::Alive && self.who.is_close() && self.who.is_at_door {
            self.act(Deed::Appear { at_once: false });
        }
        if before != state {
            self.act(Deed::Save(Saved::Life));
        }
        self.life.state = state;
        // Somebody dead can only begin to die again. All else is for those who bring them back.
        let counts =
            before != state && (before != LifeState::Dead || state == LifeState::Dying) && state != LifeState::Dead;
        if counts {
            self.fall_or_rise(before, state);
        }
        if self.who.is_player() {
            self.tell(News::PlayerState(state));
        }
    }

    /// Goes down on the knees or gets up, if that is the difference between two states.
    fn fall_or_rise(&mut self, before: LifeState, state: LifeState) {
        let (was_down, is_down) = (before.is_down(), state.is_down());
        if state == LifeState::Dying && was_down {
            self.set_dies_from_bleedout(true);
        }
        if was_down == is_down {
            return;
        }
        if was_down && self.who.thinks() {
            /// Seconds that it takes to get up.
            const GETTING_UP: f32 = 2.0;
            self.life.down_seconds = GETTING_UP;
        }
        let animation = if is_down { Animation::FallDown } else { Animation::GetUp };
        if self.others.animate(animation).is_none() && !self.who.is_player() {
            self.set_dies_from_bleedout(false);
            return;
        }
        if is_down {
            self.tell(News::FellDown);
            if state == LifeState::EssentialDown
                && let Some(near) = &mut self.life.near
            {
                near.bleedout_rate = self.who.bleedout_health / self.rules.mortality.bleedout_rate;
            }
            if self.who.thinks() {
                self.life.down_seconds = if self.who.fights_player {
                    self.rules.mortality.enemy_down
                } else {
                    self.rules.mortality.friend_down
                };
            }
        }
        if self.who.is_player() {
            self.act(Deed::WatchDown(is_down));
            self.act(Deed::BlockControls(is_down));
        }
    }

    pub(super) fn set_dies_from_bleedout(&mut self, dies: bool) {
        if let Some(near) = &mut self.life.near {
            near.dies_from_bleedout = dies;
        }
    }

    /// Lets them fall down for as long as the settings say, because nobody can kill them.
    pub fn fall_down(&mut self) {
        self.act(Deed::FinishSceneActions);
        self.set_state(LifeState::EssentialDown);
        if self.who.is_in_dialogue_menu {
            self.act(Deed::CloseDialogueMenu);
        }
        self.act_if_thinking(Deed::MarkDown(true));
        self.tell(News::Bleedout);
    }

    /// Lets them get up again with all their health. Nothing happens if they are not
    /// [down](LifeState::EssentialDown).
    pub fn get_up(&mut self) {
        if self.life.state != LifeState::EssentialDown {
            return;
        }
        self.set_state(LifeState::Alive);
        self.act(Deed::Recover);
        self.life.is_in_bleedout_animation = false;
        self.act_if_thinking(Deed::MarkDown(false));
        self.act_if_thinking(Deed::RestoreBumper);
    }

    /// Health changed from `before` by `change`, which lets them get up if it is enough. Nothing happens if they
    /// wait for somebody to help them.
    pub fn recover(&mut self, before: f32, change: f32) {
        let enough = self.life.near.as_ref().map_or(0.0, |near| near.health_to_get_up);
        if change > 0.0 && before + change >= enough && !self.life.needs_help {
            self.get_up();
        }
    }

    /// Lets time pass for somebody who is [down](LifeState::EssentialDown), and lets them get up once it is over.
    /// Nobody gets up who [waits for help](Life::needs_help), or who fights somebody else than the player and cannot
    /// be killed.
    pub fn wait_to_get_up(&mut self, seconds: f32) {
        let must_stay = self.life.protection.is_essential && self.who.is_fighting && !self.who.fights_player;
        if self.life.state != LifeState::EssentialDown || self.life.needs_help || must_stay {
            return;
        }
        self.life.down_seconds -= seconds;
        if self.life.down_seconds <= 0.0 {
            self.act(Deed::StopFighting);
            self.get_up();
            self.act(Deed::ForgetLastWords);
        }
    }

    /// Lets them pass out, or come to.
    pub fn set_unconscious(&mut self, is_so: bool) {
        if is_so {
            self.act(Deed::StopWalking);
            self.act(Deed::ChoosePackage);
            self.act(Deed::StopFighting);
            self.act(Deed::StopTalking);
            self.set_state(LifeState::Unconscious);
            self.tell(News::Consciousness { is_lost: true });
            self.others.animate(Animation::PassOut);
            self.act_if_thinking(Deed::ForgetDetected);
        } else if self.life.state == LifeState::Unconscious {
            self.act(Deed::ChoosePackage);
            self.set_state(LifeState::Alive);
            self.tell(News::Consciousness { is_lost: false });
            self.others.animate(Animation::ComeTo);
        }
        self.act(Deed::UpdateAwakeSound);
        self.act_if_thinking(Deed::MoveEyes(!is_so && !self.who.is_asleep));
    }

    /// Ties them up, or lets them go. Who is tied up stops where they are.
    pub fn set_restrained(&mut self, is_so: bool) {
        if is_so {
            self.set_state(LifeState::Restrained);
            self.act(Deed::Halt);
        } else if self.life.state == LifeState::Restrained {
            self.set_state(LifeState::Alive);
        }
    }

    /// Makes a dead body walk, or lets somebody live as usual.
    pub fn set_reanimated(&mut self, is_so: bool) {
        self.set_state(if is_so { LifeState::Reanimated } else { LifeState::Alive });
    }

    /// Asks for them to be killed, which happens a little later. Nothing happens if that is asked already.
    pub fn ask_to_kill(&mut self, attacker: Option<ActorKey>, damage: f32, is_told: bool, is_limp: bool) {
        if self.life.near.as_ref().is_some_and(|near| near.is_kill_queued) {
            return;
        }
        self.life.killer = attacker;
        self.act(Deed::QueueKill { damage, is_told, is_limp });
        if self.who.is_in_dialogue_menu {
            self.act(Deed::CloseDialogueMenu);
        }
    }

    /// A deadly blow while death is [held back](Deferral::hold). False if it is not.
    pub(super) fn defer_death(&mut self, falls_from_sky: bool, killer: Option<ActorKey>) -> bool {
        let Some(near) = &mut self.life.near else { return false };
        let blow = near.deferral.strike();
        if blow == Blow::Kills {
            return false;
        }
        if falls_from_sky {
            self.act(Deed::CrashLand);
        }
        if blow == Blow::First {
            self.others.animate(Animation::AlmostDie);
        }
        self.tell(News::DeathDeferred { killer });
        true
    }

    /// Lets deaths happen again, and kills them if they should have died meanwhile.
    pub fn release_death(&mut self, by_script: bool) {
        let was_struck = self.life.near.as_mut().is_some_and(|near| near.deferral.release(by_script));
        if was_struck {
            self.ask_to_kill(Some(self.who.player), 0.0, true, false);
        }
    }

    /// Lets time pass for somebody whose death is held back. Once they have waited long enough, they die. Time stands
    /// still for those who fly, and for those for whom a script decides.
    pub fn wait_for_death(&mut self, seconds: f32, is_flying: bool) {
        let Some(near) = &mut self.life.near else { return };
        if !is_flying && near.deferral.wait(seconds) {
            self.release_death(false);
        }
    }

    /// Holds their death back from now on. Nothing happens if they are far away.
    pub fn hold_death(&mut self, by_script: bool) {
        if let Some(near) = &mut self.life.near {
            near.deferral.hold(by_script, &self.rules.patience);
        }
    }
}
