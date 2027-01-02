//! Who is an enemy of whom now, and who helps whom.
//!
//! What two people think of each other is only the beginning: how aggressive somebody is decides what they make of it.
//! Companions of the player and everybody who is commanded do what is right for whom they follow.

use f4_world::ActorKey;

use crate::detection::FightReaction;

/// How many commanders of commanders are looked for. Nobody in the game has that many, but a mod could let two people
/// command each other.
const MOST_COMMANDERS: usize = 16;

/// What enmity depends on.
pub trait Society {
    /// The player.
    fn player(&self) -> ActorKey;
    /// How somebody is.
    fn person(&self, who: ActorKey) -> Person;
    /// What somebody thinks of somebody else when it comes to a fight.
    fn reaction(&self, who: ActorKey, whom: ActorKey) -> FightReaction;
    /// Who commands somebody, such as after a spell.
    fn commander(&self, who: ActorKey) -> Option<ActorKey>;
    /// Whether the group of somebody fights somebody else.
    fn is_fighting(&self, who: ActorKey, whom: ActorKey) -> bool;
    /// Whom the group of somebody fights.
    fn targets(&self, who: ActorKey) -> Vec<ActorKey>;
    /// Whether the crime of an arrest that the player resists is known to the faction of somebody.
    fn is_resisted_by_player(&self, who: ActorKey) -> bool;
    /// Whether the player escapes from a prison.
    fn is_player_escaping(&self) -> bool;
    /// Whether everybody has to stop being alarmed because of the player.
    fn is_alarm_over(&self) -> bool;
    /// What the perks of somebody make of their decision to attack somebody else.
    fn with_perks(&self, who: ActorKey, whom: ActorKey, attacks: bool) -> bool;
}

/// How somebody is, as far as others want to attack or help them, and they others.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is a fact of its own")]
pub struct Person {
    /// The value of their aggression.
    pub aggression: f32,
    /// The value of how much they help others.
    pub assistance: f32,
    /// The value of their morality.
    pub morality: f32,
    /// The value that keeps them from attacking the player and companions while they are frenzied.
    pub spares_player: f32,
    /// Whether they follow the player.
    pub is_companion: bool,
    /// Whether they are a guard.
    pub is_guard: bool,
    /// Whether they are a child.
    pub is_child: bool,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether they fight.
    pub is_in_combat: bool,
    /// Whether they flee.
    pub is_fleeing: bool,
    /// Whether they began their fight themselves.
    pub is_aggressor: bool,
    /// Whether they belong to a faction whose members may fight each other, or follow somebody who does.
    pub is_combatant: bool,
    /// Whether others attack them as soon as they see them.
    pub is_attacked_on_sight: bool,
    /// Whether they were made angry at the player, also if no crime is the reason.
    pub was_angered: bool,
    /// Whether they are angry at the player, for any reason.
    pub is_angry: bool,
    /// Whether guards are about to arrest them.
    pub is_being_arrested: bool,
    /// Who killed them.
    pub killer: Option<ActorKey>,
    /// Whether something else than their thoughts made them an enemy of the player.
    pub is_set_against_player: bool,
    /// What they do about people who come near.
    pub territory: Territory,
}

/// What somebody does about people who come near.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Territory {
    /// The radii of their base for somebody who is attacked at the end, if these count: in the first one people are
    /// warned at first, and in the second they are attacked at once.
    pub attack_radii: Option<[u16; 2]>,
    /// Whether they do not care for now, whatever their base says.
    pub is_open: bool,
    /// Whether their package keeps them from caring.
    pub is_ignored_by_package: bool,
}

/// How aggressive somebody is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aggression {
    /// They do not even begin a fight with enemies.
    None,
    /// They attack enemies.
    Aggressive,
    /// They also attack people who are nothing to them.
    VeryAggressive,
    /// They attack everybody.
    Frenzied,
    /// A number that stands for nothing.
    Unknown,
    /// They attack nobody at all, whatever happened.
    Never,
}

/// Why somebody might attack somebody else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// They only see each other, or one of them fights already.
    Sight,
    /// The other one gave them a reason: an attack, a crime, or a fight that has begun.
    Provoked,
    /// Something else, for which it does not count who fights already.
    Other,
}

impl Person {
    /// Whether they are aggressive enough to begin a fight with an enemy.
    pub(super) fn begins_fights(&self) -> bool {
        truncated(self.aggression) > 0
    }
}

impl Aggression {
    /// What a value means.
    pub fn from_value(value: f32) -> Self {
        match truncated(value) {
            -1 => Self::Never,
            0 => Self::None,
            1 => Self::Aggressive,
            2 => Self::VeryAggressive,
            3 => Self::Frenzied,
            _ => Self::Unknown,
        }
    }

    /// Whether somebody attacks another one who gave them no reason. Who attacks everybody does not come here.
    fn attacks(self, reaction: FightReaction, is_attacked_on_sight: bool) -> bool {
        match self {
            Self::None => reaction == FightReaction::Enemy && is_attacked_on_sight,
            Self::Aggressive => reaction == FightReaction::Enemy,
            Self::VeryAggressive => !reaction.is_friendly(),
            Self::Frenzied | Self::Unknown | Self::Never => false,
        }
    }
}

impl Territory {
    /// Whether they attack people who come near.
    fn is_defended(self) -> bool {
        let has_radius = self.attack_radii.is_some_and(|radii| radii != [0; 2]);
        has_radius && !self.is_open && !self.is_ignored_by_package
    }
}

/// Whether somebody attacks somebody else if they see them, or have a [cause](Cause) for it.
pub fn should_attack(who: ActorKey, whom: ActorKey, cause: Cause, society: &impl Society) -> bool {
    let person = society.person(who);
    let aggression = Aggression::from_value(person.aggression);
    if aggression == Aggression::Never || whom == who {
        return false;
    }
    if let Some(leader) = leader(who, &person, society) {
        return attacks_for(leader, who, &person, whom, society);
    }
    // Attacking a companion or somebody who is commanded is attacking whom they follow.
    let mut target = whom;
    for _ in 0..MOST_COMMANDERS {
        let Some(leader) = leader(target, &society.person(target), society) else { break };
        target = leader;
    }
    target != who && decides_to_attack(who, &person, target, cause, society)
}

/// Whom somebody follows: the player, if they are a companion and not angry at them, or who commands them.
fn leader(who: ActorKey, person: &Person, society: &impl Society) -> Option<ActorKey> {
    if person.is_companion && !person.is_angry { Some(society.player()) } else { society.commander(who) }
}

/// Whether somebody attacks somebody else for whom they follow. They only join fights that have begun already.
fn attacks_for(leader: ActorKey, who: ActorKey, person: &Person, whom: ActorKey, society: &impl Society) -> bool {
    let turns_on_player = person.was_angered && (person.is_companion || society.commander(who).is_some())
        || person.is_companion && person.is_angry && person.begins_fights();
    if whom == society.player() && !society.is_alarm_over() && turns_on_player {
        return true;
    }
    let other = society.person(whom);
    other.is_in_combat && !other.is_child && (society.is_fighting(whom, leader) || society.is_fighting(whom, who))
}

/// Whether somebody who follows nobody attacks somebody else who does not either.
fn decides_to_attack(who: ActorKey, person: &Person, whom: ActorKey, cause: Cause, society: &impl Society) -> bool {
    let player = society.player();
    let other = society.person(whom);
    let aggression = Aggression::from_value(person.aggression);
    if aggression == Aggression::Frenzied {
        let is_spared = (whom == player || other.is_companion) && person.spares_player != 0.0;
        return !is_spared;
    }
    let reaction = society.reaction(who, whom);
    // Whoever is attacked by somebody has a reason to attack them.
    let fights_back = cause == Cause::Sight && whom != player && society.is_fighting(whom, who) && !other.is_fleeing;
    let is_hunted_player = whom == player && !other.is_attacked_on_sight;
    let is_wanted = || person.is_guard && (society.is_player_escaping() || society.is_resisted_by_player(who));
    let attacks = if is_hunted_player && (is_wanted() || person.was_angered && !society.is_alarm_over()) {
        true
    } else if cause == Cause::Provoked || fights_back {
        Aggression::from_value(other.aggression) == Aggression::Frenzied || !reaction.is_friendly()
    } else {
        aggression.attacks(reaction, other.is_attacked_on_sight)
    };
    society.with_perks(who, whom, attacks)
}

/// Whether somebody may attack somebody else, now that there is a reason for it.
pub fn can_attack(who: ActorKey, whom: ActorKey, society: &impl Society) -> bool {
    if who == whom {
        return false;
    }
    let (person, other) = (society.person(who), society.person(whom));
    if person.is_combatant && other.is_combatant || other.is_companion {
        return true;
    }
    let player = society.player();
    // Who attacks the player or a companion is fair game for all of them.
    let is_on_players_side = who == player || person.is_companion;
    let attacks_players_side = || {
        let is_companion = |target| society.person(target).is_companion;
        society.targets(whom).into_iter().any(|target| target == player || is_companion(target))
            || should_attack(whom, player, Cause::Sight, society)
    };
    whom != player && is_on_players_side && attacks_players_side() || should_attack(who, whom, Cause::Provoked, society)
}

/// Whether somebody is an enemy of somebody else now: they fight them, would do so, or attack whoever comes near.
pub fn is_hostile(who: ActorKey, whom: ActorKey, society: &impl Society) -> bool {
    if society.is_fighting(who, whom) || should_attack(who, whom, Cause::Sight, society) {
        return true;
    }
    let person = society.person(who);
    whom == society.player() && person.is_set_against_player
        || person.territory.is_defended()
            && Aggression::from_value(person.aggression) != Aggression::Never
            && !society.reaction(who, whom).is_friendly()
}

/// Whether somebody helps somebody else in a fight.
pub fn should_help(who: ActorKey, whom: ActorKey, society: &impl Society) -> bool {
    let (mut who, mut whom) = (who, whom);
    // Helping somebody who is commanded is helping who commands them, and who commands somebody decides for them.
    for _ in 0..MOST_COMMANDERS {
        if who == whom {
            return true;
        }
        if let Some(commander) = society.commander(whom) {
            whom = commander;
        } else if let Some(commander) = society.commander(who) {
            who = commander;
        } else {
            break;
        }
    }
    let player = society.player();
    let (person, other) = (society.person(who), society.person(whom));
    let is_at_fault = is_at_fault(who, &person, whom, &other, society);
    if !is_at_fault && person.is_companion {
        if whom == player {
            return !person.is_angry;
        }
        let fights_us = || society.is_fighting(whom, player) || society.is_fighting(whom, who);
        return !(other.is_in_combat && fights_us()) && should_help(player, whom, society);
    }
    if other.is_companion {
        return should_help(who, player, society);
    }
    if is_at_fault || Aggression::from_value(other.aggression) == Aggression::Frenzied {
        return false;
    }
    match truncated(person.assistance) {
        1 => society.reaction(who, whom) == FightReaction::Ally,
        2 => society.reaction(who, whom).is_friendly(),
        _ => false,
    }
}

/// Whether somebody with morals does not help another one, as that one broke the law or began the fight.
fn is_at_fault(who: ActorKey, person: &Person, whom: ActorKey, other: &Person, society: &impl Society) -> bool {
    let is_hostile = |target| is_hostile(who, target, society);
    let is_wanted = whom == society.player() && society.is_resisted_by_player(who) || other.is_being_arrested;
    let began_fight = || other.is_aggressor && other.is_in_combat && !society.targets(whom).into_iter().any(is_hostile);
    let is_at_fault = if is_wanted || began_fight() {
        true
    } else {
        // Nobody mourns an aggressor, unless an enemy killed them.
        other.is_aggressor && other.is_dead && other.killer.is_some_and(|killer| !is_hostile(killer))
    };
    is_at_fault && person.morality > 0.0
}

/// A number without what comes after the point. What does not fit, and no number at all, becomes the lowest one, as
/// processors do it.
fn truncated(value: f32) -> i32 {
    /// The lowest number that is too high, which is exact here.
    const TOO_HIGH: f32 = 2_147_483_648.0;
    if (-TOO_HIGH..TOO_HIGH).contains(&value) { value as i32 } else { i32::MIN }
}

#[cfg(test)]
mod tests {
    use super::{Aggression, Cause, Person, Society, should_attack, should_help};
    use crate::detection::FightReaction;
    use f4_world::ActorKey;
    use slotmap::KeyData;

    fn key(number: u64) -> ActorKey {
        KeyData::from_ffi(1 << 32 | number).into()
    }

    /// People with the same aggression, who all think the same of each other. Two of them command each other.
    struct Circle(f32, FightReaction);

    impl Society for Circle {
        fn player(&self) -> ActorKey {
            key(9)
        }
        fn person(&self, _: ActorKey) -> Person {
            Person { aggression: self.0, is_attacked_on_sight: true, ..Person::default() }
        }
        fn reaction(&self, _: ActorKey, _: ActorKey) -> FightReaction {
            self.1
        }
        fn commander(&self, who: ActorKey) -> Option<ActorKey> {
            [(key(1), key(2)), (key(2), key(1))].into_iter().find(|(one, _)| *one == who).map(|(_, other)| other)
        }
        fn is_fighting(&self, _: ActorKey, _: ActorKey) -> bool {
            false
        }
        fn targets(&self, _: ActorKey) -> Vec<ActorKey> {
            Vec::new()
        }
        fn is_resisted_by_player(&self, _: ActorKey) -> bool {
            false
        }
        fn is_player_escaping(&self) -> bool {
            false
        }
        fn is_alarm_over(&self) -> bool {
            false
        }
        fn with_perks(&self, _: ActorKey, _: ActorKey, attacks: bool) -> bool {
            attacks
        }
    }

    #[test]
    fn two_who_command_each_other_can_be_asked() {
        let circle = Circle(1.0, FightReaction::Enemy);
        // What comes of it does not matter, only that something does.
        let _ = should_attack(key(1), key(3), Cause::Sight, &circle);
        assert!(!should_help(key(1), key(3), &circle));
    }

    #[test]
    fn aggression_decides_who_is_attacked() {
        let attacks = |aggression, reaction| should_attack(key(3), key(4), Cause::Sight, &Circle(aggression, reaction));
        assert!(attacks(1.0, FightReaction::Enemy) && attacks(2.0, FightReaction::Neutral));
        assert!(!attacks(1.0, FightReaction::Neutral) && !attacks(-1.0, FightReaction::Enemy));
        assert_eq!(Aggression::from_value(3.9), Aggression::Frenzied);
    }
}
