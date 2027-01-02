//! Numbers that were worked out by hand. What the game does is compared in `made_packages` of the oracle.

use f4_core::random::Random;
use f4_forms::{FormId, Link};
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::SlotMap;

use super::{
    Alarm, Arms, Bystander, Caution, CrimeMark, Door, Escape, EscortDuty, Eviction, Fighters, Interest, Spectacle,
};
use crate::packages::rules::kind::{Action, Kind};

fn keys<const COUNT: usize>() -> [ReferenceKey; COUNT] {
    let mut all = SlotMap::with_key();
    std::array::from_fn(|_| all.insert(()))
}

/// Two people who fight each other, by where they are and with what they fight.
struct Duel([(ReferenceKey, Vec3, Option<Arms>); 2]);

impl Duel {
    fn find(&self, person: ReferenceKey) -> Option<usize> {
        self.0.iter().position(|(key, ..)| *key == person)
    }
}

impl Fighters for Duel {
    fn position(&self, person: ReferenceKey) -> Option<Vec3> {
        self.find(person).map(|place| self.0[place].1)
    }
    fn opponent(&self, person: ReferenceKey) -> Option<ReferenceKey> {
        self.find(person).map(|place| self.0[1 - place].0)
    }
    fn arms(&self, person: ReferenceKey) -> Option<Arms> {
        self.0[self.find(person)?].2
    }
    fn is_beaten(&self, _: ReferenceKey) -> bool {
        false
    }
    fn notices(&mut self, _: ReferenceKey) -> bool {
        true
    }
}

#[test]
fn a_crime_that_is_added_last_comes_first() {
    let [first, second] = [3, 4].map(|number| CrimeMark { kind: 1, number });
    let mut alarm = Alarm::default();
    alarm.add(first);
    assert!(alarm.is_about(first) && !alarm.is_about(second));
    alarm.add(second);
    assert_eq!(alarm.crimes, [second, first]);
}

#[test]
fn two_people_send_somebody_away_and_no_more() {
    let mut eviction = Eviction::new(Link::new(FormId(7)), 2);
    assert_eq!((eviction.patience, eviction.crime), (2, None));
    eviction.people = 1;
    assert!(eviction.has_room());
    eviction.people = 2;
    assert!(!eviction.has_room());
}

#[test]
fn nobody_follows_an_escort_twice() {
    let [one, two] = keys();
    let mut duty = EscortDuty::default();
    [one, two, one].into_iter().for_each(|person| duty.add(person));
    assert_eq!(duty.people, [two, one]);
    // Who is gone stays, and who follows nobody any more does not.
    assert_eq!(duty.count(|person| (person == two).then_some(true), |_| true), 1);
    assert_eq!(duty.people, [two, one]);
    assert_eq!(duty.count(|person| Some(person == one), |_| true), 1);
    assert_eq!(duty.people, [one]);
}

#[test]
fn a_fight_is_in_the_middle_of_those_who_fight() {
    let caution = Caution::default();
    let [one, two] = keys();
    let mut duel = Duel([(one, Vec3::X * 100.0, Some(Arms::Melee)), (two, Vec3::X * 500.0, Some(Arms::Melee))]);
    let mut spectacle = Spectacle::default();
    assert!(spectacle.is_complete());
    spectacle.watch(one, 0, &duel, &caution);
    assert!(!spectacle.is_complete());
    assert_eq!(spectacle.center, Vec3::X * 300.0);
    // People who are as far as twice the usual distance do not watch.
    let edge = Vec3::X * (300.0 + 2.0 * caution.reach);
    assert!(!spectacle.reaches(edge, &caution) && spectacle.reaches(edge - Vec3::X, &caution));
    assert_eq!(spectacle.attraction(&duel), Some(two));
    duel.0[1].0 = ReferenceKey::default();
    assert_eq!(spectacle.attraction(&duel), None);
    spectacle.forget(one);
    assert!(spectacle.is_complete());
    let mut random = Random::new(1);
    assert_eq!(spectacle.comment(false, 1.0, &mut random, &duel, &caution), None);
}

/// A quiet person in the middle of the world.
fn bystander() -> Bystander {
    Bystander {
        position: Vec3::ZERO,
        kind: Some(Kind::Custom),
        actions: [Some(Action::Travel), None],
        may_watch: true,
        is_in_fight: false,
        is_commanded: false,
        is_restrained: false,
        is_with_player: false,
        is_changing_posture: false,
        has_own_package: false,
    }
}

#[test]
fn only_people_near_the_middle_of_the_world_watch_fights() {
    let caution = Caution::default();
    let quiet = bystander();
    assert_eq!(quiet.interest(&caution), Interest::Watches);
    let far = Bystander { position: Vec3::Y * 2.0 * caution.reach, ..quiet };
    assert_eq!(far.interest(&caution), Interest::None);
    // A package of their own needs no place.
    assert_eq!(Bystander { has_own_package: true, ..far }.interest(&caution), Interest::OwnPackage);
    assert_eq!(Bystander { actions: [None, Some(Action::Flee)], ..quiet }.interest(&caution), Interest::None);
    assert_eq!(Bystander { is_in_fight: true, has_own_package: true, ..quiet }.interest(&caution), Interest::None);
}

#[test]
fn people_flee_through_the_first_door_that_is_far_from_the_danger() {
    let [near, barred, far, farther] = keys();
    let door = |reference, distance: f32, is_barred| Door {
        reference,
        position: Vec3::X * distance,
        leads_away: true,
        is_barred,
    };
    // In a room, 128 units are far.
    let doors =
        [door(near, 100.0, false), door(barred, 200.0, true), door(far, 129.0, false), door(farther, 900.0, false)];
    let (runner, danger) = (Vec3::X * 10.0, Some((Vec3::ZERO, true)));
    let mut escape = Escape { finds_own_goal: true, ..Escape::default() };
    // The near one is farther from the danger than from the one who flees.
    assert!(escape.find_door(runner, danger, doors, |_| true));
    assert_eq!(escape.door, Some(near));
    let behind = Vec3::NEG_X * 10.0;
    assert!(escape.find_door(behind, danger, doors, |_| true));
    assert_eq!(escape.door, Some(far));
    assert!(escape.find_door(behind, danger, doors, |door| door == farther));
    assert_eq!(escape.door, Some(farther));
    assert!(!escape.find_door(behind, None, doors, |_| true));
    assert!(!escape.find_door(behind, Some((Vec3::ZERO, true)), [], |_| true));
    assert_eq!(escape.door, None);
}
