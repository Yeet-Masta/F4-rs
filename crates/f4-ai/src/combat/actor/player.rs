//! The player's part in fights: whom they fight without a fighter of their own, and whether they are in combat.

use f4_core::settings::settings;
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp},
};

use super::enmity::{Cause, Society, should_attack};
use crate::combat::controller::GroupId;

settings! {
    /// Who counts as somebody who attacks the player at the moment.
    pub struct ActiveEnemies {
        /// For how many seconds after they saw the player last.
        memory: f32 = Game("fCombatActiveCombatantLastSeenTime", 5.0),
        /// How much farther than their weapon reaches, in game units.
        distance: f32 = Game("fCombatActiveCombatantAttackRangeDistance", 512.0),
    }

    /// How near enemies have to be to keep the player from resting and traveling, in game units.
    pub struct EnemiesNear {
        /// Inside.
        inside: f32 = Game("fHostileActorInteriorDistance", 2_000.0),
        /// Outside.
        outside: f32 = Game("fHostileActorExteriorDistance", 3_000.0),
        /// For those who fly.
        flying: f32 = Game("fHostileFlyingActorExteriorDistance", 15_000.0),
    }
}

/// A group that fights the player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pursuers {
    /// Everybody in it, in their order.
    pub members: Vec<ActorKey>,
    /// Whether they have lost the player and search.
    pub is_searching: bool,
}

/// Somebody who fights in such a group.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pursuer {
    /// Whether they know of the fight.
    pub is_in_combat: bool,
    /// Whether the player is their target at the moment.
    pub is_after_player: bool,
    /// When they saw their target last.
    pub saw_target_at: TimeStamp,
}

/// What others have to know of the player's fights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// The player fights somebody now.
    FightBegins,
    /// The player fights nobody any more.
    FightEnds,
    /// The player is in combat, or somebody fights them. What they look at may look otherwise now.
    CombatBegins,
    /// The player stands here, which others keep free.
    TakePlace,
    /// Nobody has to keep a place free any more.
    LeavePlace,
    /// The health of the player waits before it comes back.
    DelayHealing,
    /// No guard is about to arrest the player.
    ForgetArrests,
}

/// What the player's part in fights needs from the rest of the game.
pub trait Company {
    /// Makes a group with only the player in it.
    fn begin_group(&mut self) -> GroupId;
    /// Lets the player leave their group.
    fn leave_group(&mut self, group: GroupId);
    /// Gives a group one more target.
    fn add_target(&mut self, group: GroupId, target: ActorKey);
    /// How many targets a group has.
    fn count_targets(&self, group: GroupId) -> usize;
    /// All groups that fight the player, in their order.
    fn pursuers(&self) -> Vec<Pursuers>;
    /// Somebody of them, if they are still there.
    fn pursuer(&self, who: ActorKey) -> Option<Pursuer>;
    /// Whether somebody is so near the player that they could attack with what they hold. They may be this much farther
    /// away.
    fn can_reach_player(&self, who: ActorKey, more: f32) -> bool;
    /// Whether the player notices somebody.
    fn is_noticed(&mut self, who: ActorKey) -> bool;
    /// Lets others know.
    fn tell(&mut self, news: News);
}

/// The fights of the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayersFights {
    /// The group of the player. Everybody in it whom the player commands has a fighter, and the player has none.
    group: Option<GroupId>,
    /// For how many seconds the player has fought.
    pub seconds: f32,
    /// How many attack the player at the moment: they know where the player is, and are near enough.
    pub attackers: usize,
    /// Whether the player fights or is fought.
    is_in_combat: bool,
}

impl PlayersFights {
    /// The group of the player, if they fight somebody.
    pub fn group(&self) -> Option<GroupId> {
        self.group
    }

    /// Puts the player into another group, as when two become one.
    pub fn change_group(&mut self, group: Option<GroupId>) {
        self.group = group;
    }

    /// Whether the player fights or is fought.
    pub fn is_in_combat(&self) -> bool {
        self.is_in_combat
    }

    /// Lets the player fight somebody.
    pub fn fight(&mut self, enemy: ActorKey, company: &mut impl Company) {
        let old = self.group;
        let group = old.unwrap_or_else(|| company.begin_group());
        self.group = Some(group);
        company.add_target(group, enemy);
        if old.is_none() {
            company.tell(News::FightBegins);
        }
    }

    /// Lets the player fight nobody any more.
    pub fn stop(&mut self, company: &mut impl Company) {
        if let Some(group) = self.group.take() {
            company.leave_group(group);
            company.tell(News::FightEnds);
        }
    }

    /// Brings all of it up to date. `thinks` is whether the player has what people have who are moved by the game.
    pub fn update(
        &mut self,
        seconds: f32,
        clock: Clock,
        thinks: bool,
        company: &mut impl Company,
        settings: &ActiveEnemies,
    ) {
        if self.group.is_some_and(|group| company.count_targets(group) == 0) {
            self.stop(company);
        }
        self.seconds = if self.group.is_some() { self.seconds + seconds } else { 0.0 };
        let is_fought = self.meet_pursuers(clock, company, settings);
        let was_in_combat = self.is_in_combat;
        self.is_in_combat = is_fought || self.group.is_some_and(|group| company.count_targets(group) > 0);
        if self.is_in_combat {
            if !was_in_combat {
                company.tell(News::CombatBegins);
            }
            company.tell(News::TakePlace);
            return;
        }
        if was_in_combat && thinks {
            company.tell(News::LeavePlace);
            company.tell(News::DelayHealing);
        }
        if thinks {
            company.tell(News::ForgetArrests);
        }
    }

    /// Looks who attacks the player, and lets the player fight those whom they notice. Says whether anybody fights the
    /// player, even if they search.
    fn meet_pursuers(&mut self, clock: Clock, company: &mut impl Company, settings: &ActiveEnemies) -> bool {
        self.attackers = 0;
        let mut count = 0;
        for Pursuers { members, is_searching } in company.pursuers() {
            count += members.len();
            for member in members.into_iter().filter(|_| !is_searching) {
                let Some(pursuer) = company.pursuer(member) else { continue };
                if !(pursuer.is_in_combat && pursuer.is_after_player) {
                    continue;
                }
                let knows_place = pursuer.saw_target_at.elapsed(clock) < settings.memory;
                self.attackers += usize::from(knows_place && company.can_reach_player(member, settings.distance));
                if company.is_noticed(member) {
                    self.fight(member, company);
                }
            }
        }
        count > 0
    }
}

/// Somebody near the player, who may be an enemy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Neighbor {
    /// Who it is, or who commands them.
    pub key: ActorKey,
    /// The square of the distance from the player.
    pub distance_squared: f32,
    /// Whether they fly, and do not only hover or land.
    pub is_flying: bool,
}

impl EnemiesNear {
    /// Whether somebody is near enough to the player, and would fight them.
    pub fn is_enemy(&self, neighbor: &Neighbor, is_inside: bool, society: &impl Society) -> bool {
        let distance = if is_inside { self.inside } else { self.outside };
        let is_near = neighbor.distance_squared <= distance * distance
            || neighbor.is_flying && neighbor.distance_squared <= self.flying * self.flying;
        let player = society.player();
        is_near
            && (society.is_fighting(neighbor.key, player) || should_attack(neighbor.key, player, Cause::Sight, society))
    }
}
