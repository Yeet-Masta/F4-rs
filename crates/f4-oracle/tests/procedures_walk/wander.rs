//! People who wander.

use std::ffi::c_void;

use f4_ai::packages::{
    places::{Area, Fixed, Space},
    tree::walk::{
        order::{OnWay, WayKey},
        wander::{Asked, Inputs, Scene, Search, Wander, WanderSettings, Wanderer},
    },
};
use f4_core::{formulas::activities::Wandering, random::Random};
use glam::Vec3;

use crate::{
    events, key, made_up_world,
    memory::{Address, get, object, put},
    package::{self, People, Theirs},
    people::{self, Person},
    places, thing,
    ways::{self, Us, Ways},
};

/// What replaces functions of the game here.
pub const STAND_INS: &[(usize, *const c_void)] = &[(0x1_400f_ae30, water_height as _)];

/// Stands for `TES::GetWaterHeight`.
unsafe extern "win64" fn water_height(_: Address, position: Address) -> f32 {
    places::water_at(places::vector(position))
}

/// Somebody of ours, and what is true of them.
struct Ours<'a> {
    us: &'a mut Us,
    person: &'a Person,
}

/// Lets a struct with a field `us` walk as that does.
#[macro_export]
macro_rules! walks_as_us {
    ($type:ty) => {
        impl f4_ai::packages::tree::walk::order::Walker for $type {
            fn way(&self) -> Option<f4_ai::packages::tree::walk::order::WayKey> {
                self.us.way()
            }
            fn on_way(&self) -> f4_ai::packages::tree::walk::order::OnWay {
                self.us.on_way()
            }
            fn may_search(&mut self) -> bool {
                self.us.may_search()
            }
            fn go(
                &mut self,
                order: &f4_ai::packages::tree::walk::order::Order,
            ) -> Option<f4_ai::packages::tree::walk::order::WayKey> {
                self.us.go(order)
            }
            fn stop(&mut self) {
                self.us.stop();
            }
            fn get_up(&mut self) {
                self.us.get_up();
            }
            fn mount(&mut self, rides: bool) -> bool {
                self.us.mount(rides)
            }
            fn set_movement(&mut self, movement: f4_ai::life::Movement, as_package_says: bool) {
                self.us.set_movement(movement, as_package_says);
            }
        }
    };
}
walks_as_us!(Ours<'_>);

impl Wanderer for Ours<'_> {
    fn search(&mut self, search: &Search) -> WayKey {
        let Search { center, most_distance, least_distance, on_road } = *search;
        let on_road = match on_road {
            None => 0.0,
            Some(true) => 1.0,
            Some(false) => 2.0,
        };
        let numbers = [center.x, center.y, center.z, most_distance, least_distance, on_road, self.person.position.x];
        self.us.search(numbers).unwrap()
    }

    fn found(&self, search: WayKey) -> Option<Vec3> {
        assert!(ways::number(Some(search)) <= self.us.ways.count);
        self.us.ways.found
    }

    fn is_on_furniture(&self) -> bool {
        self.person.is_sitting
    }

    fn avoids_roads(&self) -> bool {
        self.person.avoids_roads
    }

    fn energy(&self) -> i32 {
        self.person.energy.into()
    }

    fn is_bound_to_water(&self) -> bool {
        self.person.swims_only && self.person.water.is_some_and(|height| height > self.person.position.z)
    }

    fn water_height(&self, position: Vec3) -> f32 {
        places::water_at(position)
    }

    fn space(&self) -> Option<Space> {
        places::space(self.person.space)
    }
}

/// An area in a space.
pub fn any_area(random: &mut Random, space: i32, distance: f32) -> Area {
    Area::Fixed(Fixed {
        position: any_position(random, distance),
        space: places::space(space),
        radius: random.between(20.0, distance * 1.5),
        heading: (random.below(2) == 0).then(|| random.signed_angle()),
        prefers_soft_path: random.below(2) == 0,
    })
}

pub fn any_position(random: &mut Random, distance: f32) -> Vec3 {
    Vec3::from_array([1.0, 1.0, 0.1].map(|share| random.between(-distance, distance) * share))
}

/// Nobody walks who has no way.
pub fn any_on_way(random: &mut Random, ways: &Ways) -> OnWay {
    OnWay {
        waits: random.below(5) == 0,
        walks: random.below(3) != 0 && ways.current != 0,
        is_done: random.below(3) == 0,
        has_failed: random.below(8) == 0,
    }
}

/// How far somebody is, from the memory of the game.
pub fn read(state: Address, ours: &Wander) -> Wander {
    let request: Address = get(state, 0x20);
    let number = ways::key(ways::number_of_game(request));
    let asked = number.map(|number| match ours.asked {
        // Which kind it is was compared when it was asked for.
        Some(Asked::Search(_)) => Asked::Search(number),
        _ => Asked::Way(number),
    });
    Wander {
        area: ours.area,
        pause: f4_ai::packages::range::Moment::after(0.0, get(state, 0x10)),
        least_distance: get(state, 0x14),
        prefers_roads: get(state, 0x28),
        asked,
        frames_waited: get(state, 0x18),
    }
}

fn any_inputs(random: &mut Random) -> Inputs {
    Inputs {
        prefers_roads: random.below(2) == 0,
        rides: random.below(3) == 0,
        least_distance: (random.below(2) == 0).then(|| random.between(0.0, 500.0)),
    }
}

fn any_person(space: i32, random: &mut Random) -> Person {
    Person {
        position: any_position(random, 600.0),
        space,
        swims_only: random.below(3) == 0,
        avoids_roads: random.below(3) == 0,
        energy: random.below(101) as u8,
        ..Person::default()
    }
}

#[test]
#[ignore = "needs private/kit"]
fn people_wander_in_the_same_way() {
    const NEW: usize = 0x1_4071_5090;
    const BEGIN: usize = 0x1_4071_4e90;
    const GO_ON: usize = 0x1_4071_4d30;
    const END_PAUSE: usize = 0x1_4071_50c0;
    let game = made_up_world();
    crate::warp::prepare(&game);
    let (settings, pauses) = (WanderSettings::default(), Wandering::default());
    let mut seen = [0; 4];
    for seed in crate::seeds(1200) {
        crate::memory::forget();
        ways::forget();
        let mut random = Random::new(seed);
        let random = &mut random;
        let space = [-3, 5][random.below(2) as usize];
        let mut person = any_person(space, random);
        let inputs = any_inputs(random);
        let mut now = random.between(0.0, 100.0);
        package::set_clock(&game, now);
        let state = object(0x30);
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(NEW)(state) };
        // Some have already looked for a long time.
        let frames_waited = random.below(2) as i32 * (WanderSettings::default().frames_to_wait - 3);
        put(state, 0x18, frames_waited);
        let (mut us, mut ours) = (Us::default(), Wander { frames_waited, ..Wander::default() });
        let (mut found, mut was_found_by) = (None, None);
        for frame in 0..40 {
            let context = format!("seed {seed}, frame {frame}");
            person.position += any_position(random, 200.0);
            person.water = (random.below(2) == 0).then(|| person.position.z + random.between(-50.0, 90.0));
            person.is_sitting = random.below(12) == 0;
            people::build(std::slice::from_ref(&person));
            package::set_people(std::slice::from_ref(&person));
            let theirs = Theirs::new(thing(1), state, BEGIN);
            // An area that is there stays the same, so its object does as well.
            let given_space = if random.below(9) == 0 { 0 } else { space };
            let given = (random.below(4) != 0).then(|| any_area(random, given_space, 500.0));
            if let Some(area) = &ours.area {
                put(state, 8, package::build_area(area));
            }
            theirs.set_area(0, given.as_ref());
            theirs.set_flag(1, Some(inputs.prefers_roads));
            theirs.set_flag(2, inputs.rides.then_some(true));
            theirs.set_number(3, inputs.least_distance);

            if random.below(15) == 0 {
                us.send_away(false);
            }
            let on_way = any_on_way(random, &us.ways);
            // What a search has found stays found.
            if was_found_by != ours.asked {
                (found, was_found_by) = (None, ours.asked);
            }
            found = found.or_else(|| (random.below(3) == 0).then(|| any_position(random, 500.0)));
            let set = |ways: &mut Ways| (ways.on_way, ways.found) = (on_way, found);
            set(&mut us.ways);
            ways::theirs(set);
            if let (Some(Asked::Search(search)), Some(found)) = (ours.asked, found) {
                let request = ways::request(ways::number(Some(search)));
                put(request, 0x183, true);
                put(request, ways::GOAL, found.to_array());
            }
            now += random.between(0.0, 12.0);
            package::set_clock(&game, now);
            let is_near_player = random.below(5) != 0;

            events::begin(seed + frame);
            let world = People(vec![person.clone()]);
            let scene = Scene {
                person: key(1),
                inputs,
                world: &world,
                is_near_player,
                now,
                settings: &settings,
                pauses: &pauses,
            };
            let mut our_random = Random::new(seed + frame);
            ours.go_on(&scene, || given, &mut Ours { us: &mut us, person: &person }, &mut our_random);
            let our_events = events::take();
            for event in &our_events {
                seen[match &*event.what {
                    "go" => 0,
                    "search" => 1,
                    "movement" => 2,
                    _ => 3,
                }] += 1;
            }

            events::begin(seed + frame);
            ways::RANDOM.set(Random::new(seed + frame));
            theirs.go_on(&game, GO_ON, 0.1, is_near_player);
            events::compare(&our_events, &events::take(), &context);
            let read = read(state, &ours);
            assert!(
                (ours.pause.seconds_left(0.0) - read.pause.seconds_left(0.0)).abs() < 1e-3,
                "{context}: {ours:?} {read:?}"
            );
            assert_eq!(Wander { pause: read.pause, ..ours.clone() }, read, "{context}");
            assert_eq!(get::<Address>(state, 8) != 0, ours.area.is_some(), "{context}");
            if random.below(10) == 0 {
                let seconds = random.between(0.0, 5.0);
                ours.end_pause_in(seconds, now);
                // SAFETY: the signature is that of the original.
                unsafe { game.function::<unsafe extern "win64" fn(Address, f32)>(END_PAUSE)(state, seconds) };
                assert!(events::is_close(ours.pause.seconds_left(0.0), get(state, 0x10)), "{context}");
            }
        }
    }
    assert!(seen.iter().all(|&count| count > 1000), "{seen:?}");
}
