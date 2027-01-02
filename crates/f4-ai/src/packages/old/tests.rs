//! Numbers that were worked out by hand. What the game does is compared in `made_packages` of the oracle.

use f4_forms::package::PlaceChoice;
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::SlotMap;

use super::{
    deeds::{Deed, Post, PostGoal, Remark},
    flee::{Fright, NextSpell, Runaway},
    followers::{Companion, company, line_length, line_up},
    guard::{Guardian, Intruder, Manner, Orders, Sentinel, Strictness, Whereabouts},
    steps::{Chore, Detail, Step, chore},
    warn::{Patience, TakeBack, Victim, Warned, warn},
};
use crate::packages::{
    made::{Escape, Eviction, GuardDuty, Safety},
    rules::kind::{Action, Kind},
    tree::guard::flee::Panic,
};

fn keys<const COUNT: usize>() -> [ReferenceKey; COUNT] {
    let mut all = SlotMap::with_key();
    std::array::from_fn(|_| all.insert(()))
}

#[test]
fn steps_are_followed_by_the_next_one_until_all_are_done() {
    assert_eq!(Action::EscortPerson.step_at(0), Step::CreateFollow);
    assert_eq!(Action::EscortPerson.step_at(3), Step::Escort);
    assert_eq!(Action::EscortPerson.step_at(9), Step::Done);
    let high = f4_save::actor::Attention::High;
    assert_eq!(chore(Step::Guard, high), Chore::Do(Step::Guard, Detail::Full));
    assert_eq!(chore(Step::Escort, high), Chore::Nothing);
}

/// A guard who writes down what they do.
#[derive(Default)]
struct Guard(Vec<Deed>);

impl Sentinel for Guard {
    fn act(&mut self, deed: Deed) {
        self.0.push(deed);
    }
    fn notices(&mut self, _: ReferenceKey) -> bool {
        true
    }
    fn attacks(&mut self, person: ReferenceKey) -> bool {
        self.0.push(Deed::Fight(person));
        true
    }
    fn flees(&mut self, _: ReferenceKey) {}
}

#[test]
fn a_guard_attacks_who_stays_after_four_warnings() {
    let [me, other] = keys();
    let strictness = Strictness::default();
    let guardian = Guardian {
        person: me,
        position: Vec3::ZERO,
        heading: 0.0,
        seconds: 1.0,
        is_moving: false,
        can_move: true,
        is_on_way: false,
        is_speaking: false,
        is_armed: true,
        stays_armed: true,
        is_timid: false,
        is_own_package: true,
        manner: Manner { can_gesture: false, is_player_greeted: false, stays_put: false, has_warning_place: false },
    };
    let intruder = Intruder {
        person: other,
        position: Vec3::Y * 100.0,
        is_helpless: false,
        is_moving: false,
        is_in_warned_area: false,
        is_in_guarded_area: true,
        is_in_attacked_area: false,
    };
    let orders = Orders { post: None, most_warnings: None, strictness: &strictness };
    let mut duty = GuardDuty { is_waiting: true, warned: Some(other), since_warning: 5.0, ..GuardDuty::default() };
    let mut guard = Guard::default();
    let mut frames = 0;
    while duty.is_waiting {
        assert!(duty.watch(&guardian, Some(&intruder), &orders, &mut guard));
        frames += 1;
    }
    let warnings = guard.0.iter().filter(|deed| matches!(deed, Deed::Say(Remark::Trespass, _))).count();
    // The first one comes at once. A second later it counts, and after five more there is the next one. The guard attacks
    // as soon as the fourth one counts.
    assert_eq!((warnings, duty.warnings, frames), (4, 4, 20));
    assert_eq!(guard.0.last(), Some(&Deed::Fight(other)));
}

#[test]
fn guards_stand_half_as_far_away_as_they_may() {
    let [me, thing] = keys();
    let post = |place, target_radius| {
        Whereabouts { place, target_radius, target: Some(thing), ..Whereabouts::default() }.post(me, false)
    };
    let near = |reference, radius| Some(Post { goal: PostGoal::Reference(reference), radius });
    assert_eq!(post(None, Some(100.0)), near(thing, 50.0));
    // Never closer than 15, which is also half of what is usual.
    assert_eq!(post(None, Some(10.0)), near(thing, 15.0));
    assert_eq!(post(None, None), near(thing, 15.0));
    assert_eq!(post(Some((PlaceChoice::Here, 80.0)), Some(100.0)), near(me, 40.0));
    assert_eq!(post(Some((PlaceChoice::Start, 80.0)), None), Some(Post { goal: PostGoal::Start, radius: 40.0 }));
}

#[test]
fn a_trespasser_is_warned_every_ten_seconds() {
    let [player] = keys();
    let patience = Patience::default();
    let mut eviction = Eviction { until_warning: -0.5, ..Eviction::default() };
    let warned = Warned { person: player, is_trespassing: true };
    let deeds = warn(Some(Kind::Trespass), Some(&mut eviction), warned, player, true, &patience);
    assert_eq!(deeds, [Deed::Gesture, Deed::Say(Remark::Trespass, player), Deed::GoOn(-1)]);
    assert_eq!((eviction.until_warning, eviction.warnings), (9.5, 1));
    assert_eq!(warn(Some(Kind::Trespass), Some(&mut eviction), warned, player, true, &patience), []);
    let gone = Warned { is_trespassing: false, ..warned };
    assert_eq!(warn(Some(Kind::Trespass), Some(&mut eviction), gone, player, true, &patience), [Deed::GoOn(1)]);
}

#[test]
fn who_is_robbed_fights_after_twenty_seconds() {
    let [thief] = keys();
    let victim = Victim {
        uses_furniture: false,
        target: Some((thief, true)),
        is_there: false,
        distance_squared_to_player: 250_001.0,
        faces_player: false,
        is_moving: false,
        knows_theft: true,
        follows_after: false,
        seconds: 5.0,
    };
    let (mut take, patience) = (TakeBack::default(), Patience::default());
    let mut did = Vec::new();
    for _ in 0..5 {
        did.push(take.go_on(&victim, (thief, Vec3::ZERO), &patience).0);
    }
    let run = vec![Deed::Travel { runs: true }];
    assert_eq!(did, [run.clone(), run.clone(), run.clone(), run, vec![Deed::Fight(thief)]]);
}

#[test]
fn followers_stand_in_a_line_behind_the_door() {
    let [one, two, three] = keys();
    let companion = |person, radius, comes| Companion { person, radius, comes };
    let companions = [companion(one, 10.0, true), companion(two, 50.0, false), companion(three, 20.0, true)];
    let door = Vec3::Z;
    // 15 + 20 + 100 = 135, and then 10 + 40 + 100 more, where the way has ended.
    let line = line_up(door, 15.0, &companions, 100.0, |distance| (distance < 200.0).then_some(Vec3::X * distance));
    assert_eq!(line, [(one, Vec3::X * 135.0), (three, Vec3::X * 135.0)]);
    let nowhere = line_up(door, 15.0, &companions, 100.0, |_| None);
    assert_eq!(nowhere, [(one, door), (three, door)]);
    // (20 + 100) + (40 + 100) without half of the first one, and with half of the leader.
    assert_eq!(line_length(15.0, &[(10.0, true), (50.0, false), (20.0, true)], 100.0), 265.0);
    assert_eq!(line_length(15.0, &[], 100.0), 0.0);
}

#[test]
fn nobody_who_waits_brings_others() {
    let [leader, one, two, three] = keys();
    let followers = |person| match person {
        _ if person == leader => vec![one, two],
        _ if person == one => vec![three, leader],
        _ => vec![one],
    };
    assert_eq!(company(leader, followers, |_| false), [one, two, three]);
    assert_eq!(company(leader, followers, |person| person == one), [one, two]);
    assert_eq!(company(leader, followers, |person| person == leader), []);
}

/// Somebody who flees and never gets anywhere.
#[derive(Default)]
struct Lost(Vec<Deed>);

impl Runaway for Lost {
    fn act(&mut self, deed: Deed) {
        self.0.push(deed);
    }
    fn has_arrived(&mut self) -> bool {
        true
    }
    fn sets_out(&mut self, _: ReferenceKey) -> bool {
        false
    }
}

#[test]
fn who_flees_is_safe_after_half_a_minute() {
    let (panic, safety) = (Panic::default(), Safety::default());
    let mut escape = Escape { safe_seconds: 0.0, ..Escape::default() };
    let fright = Fright {
        spell: NextSpell::None,
        has_target: true,
        danger: None,
        is_resting: false,
        place: Some(true),
        radius: 0.0,
        seconds: 10.0,
    };
    let (mut lost, mut timer) = (Lost::default(), 0.0);
    for _ in 0..3 {
        escape.flee_near(&fright, &mut timer, &panic, &safety, &mut lost);
    }
    assert_eq!((escape.safe_seconds, lost.0.len()), (30.0, 0));
    escape.flee_near(&fright, &mut timer, &panic, &safety, &mut lost);
    assert_eq!(lost.0, [Deed::GoOn(1)]);
    // In a room, 300 units are too close.
    let close = Fright { danger: Some(299.0 * 299.0), ..fright };
    escape.flee_near(&close, &mut timer, &panic, &safety, &mut lost);
    assert_eq!(lost.0[1..], [Deed::FindDoor, Deed::RunAway { distance: 1000.0, radius: f32::MAX }, Deed::GoOn(1)]);
    assert_eq!(escape.safe_seconds, 10.0);
}
