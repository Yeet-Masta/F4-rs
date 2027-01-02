//! Where people are who appear in the middle of a package.

use std::ffi::c_void;

use f4_ai::packages::{
    places::Nearness,
    tree::walk::{
        escort::{self as ours_escort, EscortSettings},
        patrol::{self as ours_patrol, PatrolSettings},
        start::{Newcomer, appear},
        wander::{self as ours_wander, Wander, WanderSettings},
    },
};
use f4_core::{formulas::activities::Wandering, random::Random};
use f4_world::ReferenceKey;

use crate::{
    escort,
    events::{self, asked, did},
    handle, handle_of, key, made_up_world,
    memory::{Address, get, object, put},
    package::{self, People, Theirs},
    patrol,
    people::{self, Person},
    thing,
    wander::any_area,
    ways,
};

/// What replaces functions of the game here.
pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_40db_61a0, yes as _),
    (0x1_40db_50f0, ride_at_once as _),
    (0x1_4047_c640, take_seat as _),
    (0x1_4000_aef0, is_anything as _),
    (0x1_4071_6f90, set_reference as _),
];

/// Where a visitor notes the area, and the reference with whether somebody can be put to a safer place.
const AREA: usize = 8;
const TARGET: usize = 0x10;
const REFERENCE: usize = 0x18;
const MAY_BE_MOVED: usize = 0x20;

unsafe extern "win64" fn yes(_: Address) -> bool {
    true
}

unsafe extern "win64" fn ride_at_once(_: Address) {
    did("ride at once", []);
}

fn any_seat(furniture: u32) -> Option<u32> {
    asked("take seat", [furniture as f32]).below(5).checked_sub(1)
}

/// Stands for `TESObjectREFR::SetFirstFreeMarkerUsed`.
unsafe extern "win64" fn take_seat(furniture: Address, _: Address, _: bool) -> u32 {
    any_seat(handle_of(furniture)).unwrap_or(u32::MAX)
}

unsafe extern "win64" fn is_anything(handle: *const u32) -> bool {
    // SAFETY: the game passes a handle.
    unsafe { *handle != 0 }
}

pub unsafe extern "win64" fn sit_at_once(_: Address, furniture: Address, seat: u32) {
    did("sit at once", [handle_of(furniture) as f32, seat as f32]);
}

/// Stands for `BGSVisitProceduresInitActorLocation::SetInitialRef`, which only takes handles of its own.
unsafe extern "win64" fn set_reference(visitor: Address, handle: *const u32) {
    // SAFETY: the game passes a handle.
    put(visitor, REFERENCE, unsafe { *handle });
}

impl Newcomer for patrol::Ours<'_> {
    fn ride_at_once(&mut self) {
        did("ride at once", []);
    }

    /// The flags of a cell are its number here, see `people::build`.
    fn is_in_sky(&self) -> bool {
        self.people[self.people.len() - 1].space >> 13 & 1 == 1
    }

    fn take_seat(&mut self, furniture: ReferenceKey) -> Option<u32> {
        any_seat(handle(Some(furniture)))
    }

    fn sit_at_once(&mut self, furniture: ReferenceKey, seat: u32) {
        did("sit at once", [handle(Some(furniture)) as f32, seat as f32]);
    }
}

fn visitor() -> Address {
    let visitor = object(0x28);
    put(visitor, MAY_BE_MOVED, true);
    visitor
}

#[test]
#[ignore = "needs private/kit"]
fn people_on_patrol_appear_in_the_same_way() {
    const START: usize = 0x1_406e_c220;
    const APPEAR: usize = 0x1_406e_c2e0;
    /// Where a procedure sees whether somebody can be on furniture at once.
    const CAN_SIT: usize = 0x34;
    let game = made_up_world();
    let mut seen = std::collections::BTreeMap::<String, u32>::new();
    patrol::IS_RUNNING.set(true);
    for seed in crate::seeds(3000) {
        crate::memory::forget();
        ways::forget();
        let mut random = Random::new(seed);
        let random = &mut random;
        let mut pair = patrol::Pair::new(&game, seed, random);
        let first = (random.below(20) != 0).then(|| key(1));
        let theirs = pair.theirs(&game, first, random);
        put(theirs.shared, CAN_SIT, true);
        let (inputs, around) = (pair.inputs, People(pair.people.clone()));
        let scene = ours_patrol::Scene {
            person: key(pair.number()),
            inputs: &inputs,
            world: &around,
            seconds: 0.0,
            seconds_since: 0.0,
            player_sleeps: 0,
            is_near_player: true,
            nearness: &Nearness::default(),
            settings: &PatrolSettings::default(),
        };
        let appears = random.below(2) == 0;
        events::begin(seed);
        let (ours, mut patroller) = pair.ours();
        let start = if appears {
            ours.appear(&scene, || first, &mut patroller);
            None
        } else {
            ours.start(&scene, || first, &mut patroller)
        };
        let our_events = events::take();
        for event in &our_events {
            *seen.entry(event.what.clone()).or_default() += 1;
        }

        events::begin(seed);
        let visitor = visitor();
        theirs.call(&game, if appears { APPEAR } else { START }, visitor);
        events::compare(&our_events, &events::take(), &format!("seed {seed}"));
        let (point, may_be_moved) = start.map_or((0, true), |(point, may)| (handle(Some(point)), may));
        assert_eq!(point, get::<u32>(visitor, REFERENCE), "seed {seed}");
        assert_eq!(may_be_moved, get::<bool>(visitor, MAY_BE_MOVED), "seed {seed}");
        pair.compare(&format!("seed {seed}"));
    }
    patrol::IS_RUNNING.set(false);
    let rare = ["ride at once", "take off", "take seat", "sit at once"];
    assert!(rare.iter().all(|&what| seen.get(what).is_some_and(|&count| count > 30)), "{seen:?}");
}

#[test]
#[ignore = "needs private/kit"]
fn escorts_and_wanderers_appear_in_the_same_area() {
    const START_ESCORT: usize = 0x1_406c_d520;
    const START_WANDERING: usize = 0x1_4071_4e10;
    const NEW_WANDERING: usize = 0x1_4071_5090;
    const BEGIN_WANDERING: usize = 0x1_4071_4e90;
    let game = made_up_world();
    for seed in crate::seeds(1000) {
        crate::memory::forget();
        ways::forget();
        let mut random = Random::new(seed);
        let random = &mut random;
        let mut pair = escort::Pair::new(&game, seed, random);
        people::IS_NEAR.set(true);
        let (theirs, guide) = pair.theirs(&game, 0.1, random);
        let (inputs, world) = (pair.inputs.clone(), People(pair.people.clone()));
        let (goal, targets) = (pair.goal, pair.targets.clone());
        let scene = ours_escort::Scene {
            person: key(1),
            inputs: &inputs,
            world: &world,
            seconds: 0.1,
            is_near_player: true,
            now: pair.now,
            nearness: &Nearness::default(),
            settings: &EscortSettings::default(),
        };
        events::begin(seed);
        let (ours, mut escorter) = pair.ours(guide);
        let start = ours.start(&scene, || goal, || targets, &mut escorter);
        let our_events = events::take();
        events::begin(seed);
        let visitor = visitor();
        theirs.call(&game, START_ESCORT, visitor);
        events::compare(&our_events, &events::take(), &format!("seed {seed}"));
        escort::compare(&pair.ours, pair.state, &format!("seed {seed}"));
        assert_eq!(start, package::area_of(get(visitor, AREA)), "seed {seed}");

        // The state of who wanders.
        let state = object(0x30);
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(NEW_WANDERING)(state) };
        let theirs = Theirs::new(thing(1), state, BEGIN_WANDERING);
        let space = [-3, -3, 0][random.below(3) as usize];
        let area = (random.below(4) != 0).then(|| any_area(random, space, 500.0));
        theirs.set_area(0, area.as_ref());
        let scene = ours_wander::Scene {
            person: key(1),
            inputs: ours_wander::Inputs::default(),
            world: &world,
            is_near_player: true,
            now: 0.0,
            settings: &WanderSettings::default(),
            pauses: &Wandering::default(),
        };
        let visitor = self::visitor();
        theirs.call(&game, START_WANDERING, visitor);
        let start = Wander::default().start(&scene, || area);
        assert_eq!(start, package::area_of(get(visitor, AREA)), "seed {seed}");
    }
}

/// Somebody who only can ride.
struct Rider;

impl Newcomer for Rider {
    fn ride_at_once(&mut self) {
        did("ride at once", []);
    }

    fn is_in_sky(&self) -> bool {
        false
    }

    fn take_seat(&mut self, _: ReferenceKey) -> Option<u32> {
        None
    }

    fn sit_at_once(&mut self, _: ReferenceKey, _: u32) {}
}

/// Who follows appears beside the leader, and both they and who escorts can be on a horse.
#[test]
#[ignore = "needs private/kit"]
fn followers_appear_in_the_same_way() {
    const BEGIN: usize = 0x1_406d_a600;
    /// Where the three procedures say with whom somebody appears: that is what their first input means.
    const STARTS: [usize; 3] = [0x1_406d_a5b0, 0x1_406d_ac10, 0x1_406f_24b0];
    /// For both, the place of the input that says whether they ride.
    const APPEAR: [(usize, usize); 2] = [(0x1_406d_a7c0, 4), (0x1_406c_d5a0, 6)];
    let game = made_up_world();
    let people = [Person::default()];
    people::build(&people);
    package::set_people(&people);
    let theirs = Theirs::new(thing(1), object(0x80), BEGIN);
    for targets in [None, Some(&[Some(key(1))][..])] {
        theirs.set_target(0, targets);
        for start in STARTS {
            let visitor = visitor();
            theirs.call(&game, start, visitor);
            assert_eq!(get::<Address>(visitor, TARGET) != 0, targets.is_some());
        }
    }
    for (function, place) in APPEAR {
        for rides in [None, Some(false), Some(true)] {
            theirs.set_flag(place, rides);
            events::begin(1);
            appear(rides.unwrap_or(false), &mut Rider);
            let our_events = events::take();
            theirs.call(&game, function, 0);
            events::compare(&our_events, &events::take(), &format!("{rides:?}"));
        }
    }
}
