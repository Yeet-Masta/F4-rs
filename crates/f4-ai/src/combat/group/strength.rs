//! How strong a group and its targets are against each other.

use f4_core::settings::settings;
use f4_world::{
    ActorKey,
    time::{Clock, Timer},
};

use super::{Scene, Squad};

settings! {
    /// How often a group compares its strength with that of its targets.
    pub struct StrengthSettings {
        /// Seconds between two times.
        interval: f32 = Game("fCombatGroupCombatStrengthUpdateTime", 2.0),
        /// After so many milliseconds the rest waits for the next frame.
        most_milliseconds: f32 = Game("fCombatGroupCombatStrengthUpdateTimeLimit", 0.05),
    }
}

/// How strong somebody is against all those on the other side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strength {
    /// The damage that they do each second, on average. Those who have more health count more.
    pub damage: f32,
    /// The same times their own health.
    pub total: f32,
    /// Whether both are old, and have to be worked out again.
    pub(super) is_old: bool,
}

impl Strength {
    /// What nobody has worked out yet.
    pub(super) const UNKNOWN: Self = Self { damage: -1.0, total: -1.0, is_old: false };

    /// The higher one of each. Whether they are old comes from the other.
    pub(super) fn merge(&mut self, other: &Self) {
        *self = Self {
            damage: if self.damage > other.damage { self.damage } else { other.damage },
            total: if self.total > other.total { self.total } else { other.total },
            is_old: other.is_old,
        };
    }
}

/// How strong everybody on one side is together. Who flees does not count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Side {
    /// Their health.
    pub health: f32,
    /// The damage that they do each second.
    pub damage: f32,
    /// The sum of what each can do, as in [`Strength::total`].
    pub strength: f32,
}

impl Side {
    const UNKNOWN: Self = Self { health: -1.0, damage: -1.0, strength: -1.0 };
    const NOTHING: Self = Self { health: 0.0, damage: 0.0, strength: 0.0 };

    fn add(&mut self, strength: &Strength) {
        self.damage += strength.damage;
        self.strength += strength.total;
    }
}

/// Both sides of a fight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Balance {
    /// The group.
    pub members: Side,
    /// Its targets.
    pub targets: Side,
    /// Runs until both are worked out again. It is stopped while some people are left from the last time.
    pub(super) timer: Timer,
}

impl Balance {
    pub(super) fn new() -> Self {
        Self { members: Side::UNKNOWN, targets: Side::UNKNOWN, timer: super::due_at_once(Timer::STOPPED) }
    }
}

/// Somebody who counts for their side.
struct Combatant {
    /// Their place in the list of their side.
    index: usize,
    actor: ActorKey,
    health: f32,
}

/// Those of one side who count.
struct Combatants {
    people: Vec<Combatant>,
    health: f32,
}

impl Combatants {
    fn new(actors: impl Iterator<Item = ActorKey>, scene: &impl Scene) -> Self {
        let people: Vec<_> = actors
            .enumerate()
            .filter(|&(_, actor)| counts(actor, scene))
            .map(|(index, actor)| Combatant { index, actor, health: scene.health(actor) })
            .collect();
        let health = people.iter().fold(0.0, |sum, person| sum + person.health);
        Self { people, health }
    }

    /// How strong somebody is against all of them.
    fn strength_against(&self, one: &Combatant, scene: &impl Scene) -> Strength {
        let damage = self
            .people
            .iter()
            .fold(0.0, |sum, other| sum + scene.damage_per_second(one.actor, other.actor) * other.health);
        let damage = damage / self.health;
        Strength { damage, total: damage * one.health, is_old: false }
    }
}

fn counts(actor: ActorKey, scene: &impl Scene) -> bool {
    scene.is_there(actor) && !scene.is_fleeing(actor)
}

impl Squad {
    /// Works out how strong both sides are, if it is time for it.
    ///
    /// Whoever is new comes first. The others only get their turn while there is time: `milliseconds` is
    /// a clock from any beginning. What is left is done in the next frames.
    pub(super) fn update_strength(
        &mut self,
        scene: &impl Scene,
        settings: &StrengthSettings,
        clock: Clock,
        milliseconds: &mut impl FnMut() -> f32,
    ) {
        if !self.balance.timer.is_over(clock) {
            return;
        }
        let members = Combatants::new(self.members.iter().map(|member| member.actor), scene);
        let targets = Combatants::new(self.targets.iter().map(|target| target.actor), scene);
        // Nobody has any strength against the dead.
        if targets.health > 0.0 {
            self.compare(&members, &targets, scene, settings, clock, milliseconds);
        } else {
            self.balance.timer = Timer::start(settings.interval, clock);
        }

        self.balance.members = Side { health: members.health, ..Side::NOTHING };
        self.balance.targets = Side { health: targets.health, ..Side::NOTHING };
        members.people.iter().for_each(|person| self.balance.members.add(&self.members[person.index].strength));
        targets.people.iter().for_each(|person| self.balance.targets.add(&self.targets[person.index].strength));
    }

    fn compare(
        &mut self,
        members: &Combatants,
        targets: &Combatants,
        scene: &impl Scene,
        settings: &StrengthSettings,
        clock: Clock,
        milliseconds: &mut impl FnMut() -> f32,
    ) {
        let begin = milliseconds();
        let mut is_late = || milliseconds() - begin > settings.most_milliseconds;
        let mut everybody: Vec<_> = (members.people.iter().map(|it| (it, targets, Camp::Own)))
            .chain(targets.people.iter().map(|it| (it, members, Camp::Other)))
            .collect();

        if self.balance.timer.is_started() {
            let mut has_old = false;
            for &(person, against, camp) in &everybody {
                let strength = self.strength_mut(camp, person.index);
                if strength.damage < 0.0 {
                    *strength = against.strength_against(person, scene);
                } else {
                    strength.is_old = true;
                    has_old = true;
                }
            }
            if !has_old {
                self.balance.timer = Timer::start(settings.interval, clock);
                return;
            }
            self.balance.timer = Timer::start(f32::MIN, clock);
            if is_late() {
                return;
            }
        }

        everybody.retain(|&(person, _, camp)| self.strength_mut(camp, person.index).is_old);
        let mut has_left = false;
        for (person, against, camp) in everybody {
            *self.strength_mut(camp, person.index) = against.strength_against(person, scene);
            has_left = is_late();
            if has_left {
                break;
            }
        }
        self.balance.timer = Timer::start(if has_left { f32::MIN } else { settings.interval }, clock);
    }

    fn strength_mut(&mut self, camp: Camp, index: usize) -> &mut Strength {
        match camp {
            Camp::Own => &mut self.members[index].strength,
            Camp::Other => &mut self.targets[index].strength,
        }
    }
}

/// On which side somebody is.
#[derive(Clone, Copy)]
enum Camp {
    Own,
    Other,
}
