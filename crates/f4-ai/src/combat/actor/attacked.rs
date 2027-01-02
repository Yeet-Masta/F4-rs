//! What somebody does who was attacked: they forgive friends a few hits, call for help, or begin to fight.

use f4_core::settings::settings;
use f4_world::ActorKey;

use super::{
    enmity::can_attack,
    entry::{Arena, Deed, EntrySettings, Newcomer, enter},
};
use crate::{detection::FightReaction, life::LifeState};

settings! {
    /// How many hits people forgive the player and the player's companions.
    pub struct Forgiveness {
        /// Friends who fight.
        friend_in_fight: i32 = Game("iFriendHitCombatAllowed", 3),
        /// Friends who do not fight.
        friend: i32 = Game("iFriendHitNonCombatAllowed", 0),
        /// Allies who fight.
        ally_in_fight: i32 = Game("iAllyHitCombatAllowed", 1000),
        /// Allies who do not fight.
        ally: i32 = Game("iAllyHitNonCombatAllowed", 3),
    }
}

/// From how many hits on that somebody forgives all of them.
const FORGIVES_ALL: i32 = 1000;

/// How somebody is who was attacked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is a fact of its own")]
pub struct Victim {
    /// Whether nothing can hurt them.
    pub is_ghost: bool,
    /// Whether they forgive all hits of friends, as a flag of their reference says.
    pub ignores_friendly_hits: bool,
    /// Whether only the first hit is forgiven, and that even if they are no friend. That is so for some while the menu
    /// for conversations asks for it.
    pub forgives_once: bool,
    /// Whether a fallout of the player and a companion keeps them from saying something about it.
    pub is_silent: bool,
    /// Whether they belong to somebody, as animals do.
    pub has_owner: bool,
    /// Whether that owner, or somebody of the faction that owns them, is near the player.
    pub is_owner_near: bool,
    /// Whether they sit or lie in something from which they cannot fight, and can get up.
    pub has_to_get_up: bool,
    /// Whether they are in the middle of a kill that the camera follows.
    pub is_in_kill_move: bool,
}

/// What somebody is attacked with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Means {
    /// Whether nobody minds the weapon.
    pub is_harmless: bool,
    /// Whether attacking with the weapon is only a minor crime.
    pub is_minor: bool,
}

/// What an attack needs to know and do beyond the beginning of a fight.
pub trait Assault: Arena {
    /// How somebody is who was attacked.
    fn victim(&self, who: ActorKey) -> Victim;
    /// Whether the game lets somebody think at all.
    fn thinks(&self, who: ActorKey) -> bool;
    /// Whether the player is about to give somebody an order.
    fn waits_for_orders(&self, who: ActorKey) -> bool;
    /// Counts one more hit by a friend, and gives how many there are now.
    fn count_friendly_hit(&mut self, who: ActorKey) -> i32;
}

/// Everything that has a say in how people answer to attacks.
#[derive(Clone, Copy, Debug, Default)]
pub struct AssaultSettings {
    /// How many hits people forgive.
    pub forgiveness: Forgiveness,
    /// How fights begin.
    pub entry: EntrySettings,
}

/// Lets somebody answer to an attack.
pub fn be_attacked(
    who: ActorKey,
    attacker: ActorKey,
    means: Means,
    arena: &mut impl Assault,
    settings: &AssaultSettings,
) {
    let (player, victim, newcomer) = (arena.player(), arena.victim(who), arena.newcomer(who));
    let are_companions = arena.person(who).is_companion && arena.person(attacker).is_companion;
    let is_out = arena.person(who).is_dead || newcomer.life == LifeState::EssentialDown || victim.is_ghost;
    if is_out || attacker == who || !arena.thinks(attacker) || are_companions || means.is_harmless {
        return;
    }
    arena.act(who, Deed::LoseCalm);
    // Who strikes back at somebody who began the fight does not attack them.
    let is_answer = !arena.person(attacker).is_aggressor && arena.is_fighting(who, attacker);
    let mut attack = Attack { who, attacker, is_minor: means.is_minor, is_attack: !is_answer, is_reported: false };
    if !(newcomer.is_fighting && arena.is_fighting(who, attacker)) {
        let is_players_doing = attacker == player || who != player && attack.comes_from_companion(arena);
        if is_players_doing {
            if attack.is_forgiven(&victim, newcomer.is_fighting, arena, &settings.forgiveness) {
                return;
            }
            if victim.has_owner {
                if victim.is_owner_near {
                    arena.act(who, Deed::ReportTrespass(attacker));
                    attack.is_attack = true;
                }
            } else if attack.is_attack {
                attack.report(arena);
                attack.is_reported = true;
            }
        }
        if victim.has_to_get_up {
            arena.act(who, Deed::GetUpAtOnce);
        }
        if attack.is_attack {
            if attacker != player && arena.person(who).is_guard && !newcomer.is_fighting {
                if !attack.is_reported {
                    attack.report(arena);
                }
                return;
            }
            attack.strike_back(&victim, &newcomer, arena, &settings.entry);
        }
        if who != player || arena.person(attacker).is_in_combat {
            arena.act(who, Deed::EnterCombat);
        }
        if attacker == player {
            arena.act(who, Deed::RememberPlayer);
        }
    }
    if !attack.is_reported && attack.is_attack && attacker != player && !arena.person(who).is_in_combat {
        attack.report(arena);
    }
    if !victim.is_in_kill_move && arena.newcomer(who).is_fighting {
        arena.act(who, Deed::TakeHit(attacker));
    }
}

/// An attack that somebody answers to.
struct Attack {
    who: ActorKey,
    attacker: ActorKey,
    is_minor: bool,
    /// Whether it is one, and not an answer to what its victim did.
    is_attack: bool,
    /// Whether others know of it already.
    is_reported: bool,
}

impl Attack {
    /// Whether a companion of the player attacks, who still listens to the player.
    fn comes_from_companion(&self, arena: &impl Assault) -> bool {
        let attacker = arena.person(self.attacker);
        attacker.is_companion && !attacker.is_angry
    }

    /// Lets others know of it, as it may be a crime.
    fn report(&self, arena: &mut impl Assault) {
        arena.act(self.who, Deed::ReportAttack { attacker: self.attacker, is_minor: self.is_minor });
    }

    /// Whether the victim likes the player so much that they only complain.
    fn is_forgiven(
        &self,
        victim: &Victim,
        is_fighting: bool,
        arena: &mut impl Assault,
        forgiveness: &Forgiveness,
    ) -> bool {
        let Self { who, attacker, .. } = *self;
        let (player, reaction) = (arena.player(), arena.reaction(who, arena.player()));
        if !(reaction.is_friendly() || arena.commander(who) == Some(player) || victim.forgives_once) {
            return false;
        }
        let most = match (victim.ignores_friendly_hits, reaction, is_fighting) {
            (true, ..) => FORGIVES_ALL,
            (false, FightReaction::Friend, true) => forgiveness.friend_in_fight,
            (false, FightReaction::Friend, false) => forgiveness.friend,
            (false, _, true) => forgiveness.ally_in_fight,
            (false, _, false) => forgiveness.ally,
        };
        if most <= 0 {
            return false;
        }
        if most >= FORGIVES_ALL {
            arena.act(who, Deed::ForgetFriendlyHits);
        }
        let count = arena.count_friendly_hit(who);
        let is_forgiven = count <= most && (!victim.forgives_once || count <= 1);
        if is_forgiven && !victim.is_silent {
            arena.act(who, Deed::BreakOffLine);
            arena.act(who, Deed::Complain(attacker));
        }
        is_forgiven
    }

    /// Fights the attacker, if the victim may do so.
    fn strike_back(&self, victim: &Victim, newcomer: &Newcomer, arena: &mut impl Assault, settings: &EntrySettings) {
        let Self { who, attacker, .. } = *self;
        let player = arena.player();
        let may_attack = can_attack(who, attacker, arena) || arena.waits_for_orders(attacker);
        if !may_attack || who == player {
            return;
        }
        let person = arena.person(who);
        let is_by_guard = arena.person(attacker).is_guard;
        if !newcomer.is_fighting && !is_by_guard {
            let minds_it = !person.is_in_combat && !person.is_fleeing;
            if minds_it && !self.is_reported {
                self.report(arena);
            }
        }
        if victim.is_in_kill_move {
            return;
        }
        enter(who, Some(attacker), None, arena, settings);
        let person = arena.person(who);
        if attacker == player && newcomer.is_peaceful && !person.is_in_combat && person.is_fleeing {
            arena.act(who, Deed::FightWithPlayer);
        }
    }
}
