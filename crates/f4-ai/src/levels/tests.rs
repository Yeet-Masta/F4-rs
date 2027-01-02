//! Numbers worked out by hand, and what needs no game.

use f4_save::actor::Attention;
use f4_world::ActorKey;
use glam::{Vec2, Vec3};
use slotmap::SlotMap;

use super::{
    Body, CellNow, Change, Deed, Errand, FrameTimes, Levels, LookAway, Mover, Now, Parts, People, Person, Rest,
    Resting, SkyRange, Whereabouts,
};
use crate::{
    life::{Fading, Flight, LifeState},
    packages::choose::Posture,
};

const NOON: Now = Now { hour: 12.0, day: 0, time_scale: 20.0, hours_passed: 50 };
const CLOSE: Whereabouts = Whereabouts {
    is_placed_dead: false,
    has_model: true,
    is_loading_save: false,
    cell: CellNow::Attached,
    is_in_sky: false,
    is_far_in_sky: false,
    keeps_attention: false,
};
const AWAY: Whereabouts = Whereabouts { has_model: false, cell: CellNow::Missing, ..CLOSE };

/// Some who all are in the same place, and what they did.
struct Crowd {
    place: Whereabouts,
    fading: Fading,
    thoughts: Vec<ActorKey>,
    deeds: Vec<Deed>,
}

impl People for Crowd {
    fn person(&self, _: ActorKey) -> Option<Person> {
        Some(Person {
            state: LifeState::Alive,
            place: self.place,
            has_ai: true,
            is_held_back: false,
            is_disabled: false,
            is_deleted: false,
            is_being_read: false,
            is_place_changing: false,
            is_from_plugin: true,
            is_persistent: false,
            keeps_company: false,
            rest: Rest::default(),
        })
    }

    fn mover(&self, _: ActorKey) -> Mover {
        Mover {
            state: LifeState::Alive,
            place: self.place,
            errand: Errand::default(),
            body: Body::default(),
            is_in_power_armor: false,
            wakes_placed_dead: false,
            is_being_read: false,
            is_world_ending: false,
            is_fighting: false,
            is_alert: false,
            is_arrested: false,
            talks_to_player: false,
            goes_on_for_player: false,
            has_voice_timer: false,
            has_health: true,
            position: Vec3::ONE,
            is_place_bad: false,
            is_temporary: false,
            is_walking: false,
            flight: Flight::None,
            crashes: false,
            follows_player: false,
            follows_player_now: false,
            keeps_up_with_player: false,
            is_for_quest: false,
            updates_quest_targets: false,
            is_in_elevator: false,
            owns_cell: false,
            is_player_inside: false,
            is_guard: false,
            posture: Posture::Free,
            has_furniture: false,
            matters_in_location: false,
            respawns: false,
            needs_values: false,
            is_leader_away: false,
            is_trespasser_gone: false,
            is_angry: false,
            fading: self.fading,
            is_persistent: false,
            is_cell_being_read: false,
            has_cell: true,
            is_summoned: false,
            fetches: false,
            escorts_player: false,
            targets_player: false,
        }
    }

    fn think(&mut self, actor: ActorKey, _: f32) -> bool {
        self.thoughts.push(actor);
        true
    }

    fn act(&mut self, _: ActorKey, deed: Deed) {
        self.deeds.push(deed);
    }

    fn look_away(&mut self, _: ActorKey) -> LookAway {
        LookAway::default()
    }

    fn followers(&self, _: ActorKey) -> Vec<ActorKey> {
        Vec::new()
    }
}

fn crowd<const COUNT: usize>(place: Whereabouts) -> (Levels, Crowd, [ActorKey; COUNT]) {
    let mut made = SlotMap::<ActorKey, ()>::with_key();
    let keys = std::array::from_fn(|_| made.insert(()));
    let mut levels = Levels::default();
    for key in keys {
        levels.begin(key);
    }
    (levels, Crowd { place, fading: Fading::None, thoughts: Vec::new(), deeds: Vec::new() }, keys)
}

#[test]
fn attention_follows_from_the_cell() {
    let in_sky = Whereabouts { is_in_sky: true, is_far_in_sky: true, ..CLOSE };
    let expected = [
        (CLOSE, Attention::High),
        (Whereabouts { cell: CellNow::Loaded, ..CLOSE }, Attention::MiddleHigh),
        (Whereabouts { has_model: false, ..CLOSE }, Attention::MiddleLow),
        (in_sky, Attention::MiddleLow),
        (Whereabouts { is_loading_save: true, ..in_sky }, Attention::High),
        (AWAY, Attention::Low),
        (Whereabouts { keeps_attention: true, ..AWAY }, Attention::MiddleLow),
        (Whereabouts { keeps_attention: true, is_in_sky: true, ..AWAY }, Attention::Low),
        (Whereabouts { is_placed_dead: true, ..CLOSE }, Attention::Low),
    ];
    for (place, attention) in expected {
        assert_eq!(place.attention(), attention, "{place:?}");
    }
}

#[test]
fn the_sky_ends_after_ten_cells() {
    let range = SkyRange::default();
    assert!(!range.is_outside(Vec2::new(4096.0 + 40_960.0, 0.0), [1, 0]));
    assert!(range.is_outside(Vec2::new(4096.0 + 40_970.0, 0.0), [1, 0]));
}

#[test]
fn a_slow_frame_leaves_less_time() {
    let times = FrameTimes::default();
    // 25 frames in a second are half of 20 and 30 together, and so is the time of 0.5 and 2.
    let milliseconds = [1.0 / 60.0, 1.0 / 25.0, 1.0 / 10.0, 0.0].map(|seconds| times.milliseconds(seconds));
    assert_eq!(milliseconds, [2.0, 1.25, 0.5, 0.5]);
}

#[test]
fn what_is_kept_follows_from_attention() {
    let sizes = [Attention::High, Attention::MiddleHigh, Attention::MiddleLow, Attention::Low]
        .map(|attention| Parts::of(attention).bits().count_ones());
    assert_eq!(sizes, [4, 3, 1, 0]);
}

/// With too little time, the next frame goes on where the last one stopped.
#[test]
fn everybody_gets_a_turn() {
    let (mut levels, mut people, keys) = crowd::<5>(AWAY);
    for frame in 0..5 {
        let mut looks = 0;
        levels.take_turns(&Now { hour: 12.0 + frame as f32, ..NOON }, &mut people, || {
            looks += 1;
            // After two of them, the time is over.
            looks >= 2
        });
    }
    let order = [0, 1, 2, 3, 4, 0, 1, 2, 3, 4].map(|place| keys[place]);
    assert_eq!(people.thoughts, order);
}

#[test]
fn nobody_thinks_twice_in_a_moment() {
    let (mut levels, mut people, [actor]) = crowd(AWAY);
    // A pause is 0.3 hours divided by 20, which is 0.015.
    for (hour, thoughts) in [(12.0, 1), (12.014, 1), (12.016, 2), (11.0, 3)] {
        levels.take_turns(&Now { hour, ..NOON }, &mut people, || false);
        assert_eq!(people.thoughts.len(), thoughts, "at {hour}");
    }
    levels.rest(Resting::LOW, 60.0, true, &Now { hour: 11.0, ..NOON }, &mut people);
    assert_eq!(people.thoughts, [actor; 4]);
}

#[test]
fn who_waits_does_not_think() {
    let (mut levels, mut people, [first, second]) = crowd(AWAY);
    levels.ask_for_change(second);
    levels.take_turns(&NOON, &mut people, || false);
    assert_eq!(people.thoughts, [first]);
    people.place = CLOSE;
    levels.change_waiting(&NOON, &mut people);
    assert_eq!(levels.lists().members(Attention::High), [second]);
    assert_eq!(levels.lists().members(Attention::Low), [first]);
    assert!(levels.lists().waiting().is_empty());
    assert!(people.deeds.contains(&Deed::Make(Parts::all())));
}

#[test]
fn nobody_stays_without_a_cell() {
    let (mut levels, mut people, [actor]) = crowd(CLOSE);
    assert_eq!(levels.change(actor, Attention::High, false, &NOON, &mut people), Change::Settled);
    people.place = AWAY;
    people.deeds.clear();
    assert_eq!(levels.change(actor, Attention::Low, false, &NOON, &mut people), Change::Gone);
    assert_eq!(people.deeds.last(), Some(&Deed::Unload));
    assert!(people.deeds.contains(&Deed::Forget(Parts::all())));
}

#[test]
fn who_vanishes_is_not_changed() {
    let (mut levels, mut people, [actor]) = crowd(CLOSE);
    levels.set_attention(actor, Some(Attention::High), &NOON, &mut people);
    people.fading = Fading::OutAndDisable;
    people.deeds.clear();
    assert_eq!(levels.change(actor, Attention::Low, true, &NOON, &mut people), Change::Vanishing);
    assert_eq!(people.deeds, [Deed::RemoveModel, Deed::Disable { at_once: true }]);
    assert_eq!(levels.attention(actor), Some(Attention::High));
}

#[test]
fn midnight_counts_once() {
    let (mut levels, _, [actor]) = crowd(AWAY);
    // The 23rd of October 2287, which the game counts as 287.
    levels.note_thought(actor, &Now { hour: 23.0, day: (287 << 4 | 10) << 9 | 23, ..NOON });
    let mind = levels.mind(actor).expect("somebody who thinks");
    assert_eq!(mind.last_date(), [23, 10, 287]);
    // Two hours of the calendar are six minutes of play.
    assert_eq!(mind.seconds_since_thought(&Now { hour: 1.0, ..NOON }), 360.0);
}
