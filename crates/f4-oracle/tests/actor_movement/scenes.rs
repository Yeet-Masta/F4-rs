//! Slopes, people who meet, things that they push, and ground that moves.

use f4_core::{maths::Transform, random::Random};
use f4_oracle::game::Game;
use f4_physics::{
    Change, Layers, METER, Motion, Physics, Pose, World,
    character::{Extent, Kind, Leaning},
    engine::walker::room::Hindrances,
};
use glam::{Quat, Vec3};

use crate::{
    both::{Both, Kind as Body, Sample, number, samples},
    measure::{above, part},
    pairs::{People, State, Traits, Wish, animals, extents, with_controllers},
    worlds,
};

const KINDS: [Kind; 2] = [Kind::Shape, Kind::Body];

/// Half of the size of a body, in meters.
fn half_size(sample: &Sample) -> Vec3 {
    let mut world = World::new(Layers { collides: [u64::MAX; 64], triggers: 0 });
    let system = world.add(&sample.ours, &Transform::default());
    world.bounds(world.bodies(system)[0]).unwrap().half_size() / METER
}

/// Solid things that one can walk on for a while.
fn floors(game: &Game) -> Vec<Sample> {
    let mut all = large(samples(game, 7, Body::Solid));
    all.extend(large(samples(game, 41, Body::FixedSolid)));
    println!("{} floors", all.len());
    assert!(all.len() > 5);
    all
}

/// What is large and flat enough to walk on.
fn large(mut all: Vec<Sample>) -> Vec<Sample> {
    all.retain(|sample| {
        let size = half_size(sample);
        size.x.min(size.y) > 1.2 && size.z < 1.0
    });
    all
}

/// A world with one of them that nothing moves.
fn world<'a>(game: &'a Game, floor: &'a Sample, rotation: Quat) -> Both<'a> {
    let mut both = worlds::both(game);
    both.add(floor, Pose { position: Vec3::ZERO, rotation });
    let body = both.body(0);
    both.ours.change(body, Change::Motion(Motion::Fixed));
    both.theirs.hold_still(number(body));
    both
}

/// The place above the middle of the first body, in meters.
fn top(both: &Both) -> Vec3 {
    let bounds = both.ours.body(both.body(0)).unwrap().bounds;
    bounds.center().with_z(bounds.max.z) / METER
}

/// How far people were apart in a scene.
#[derive(Debug, Default)]
struct Apart {
    /// Steps in which both did the same, and others.
    alike: [usize; 2],
    /// In meters.
    places: Vec<f32>,
    /// How far they leaned or looked elsewhere, in radians.
    leans: Vec<f32>,
}

impl Apart {
    fn add(&mut self, [ours, theirs]: &[State; 2]) {
        self.alike[usize::from(!ours.is_like(theirs))] += 1;
        self.places.push(ours.feet.distance(theirs.feet));
        let leans = ours.lean.iter().zip(theirs.lean);
        let turn = ours.facing.distance(theirs.facing);
        self.leans.push(leans.map(|(ours, theirs)| (ours - theirs).abs()).fold(turn, f32::max));
    }

    /// Fails if more than one of so many steps is another, or if 90 of 100 are not within so many meters and radians.
    fn check(mut self, name: &str, steps: usize, [places, leans]: [f32; 2]) {
        let parts = |all: &mut [f32]| [0.5, 0.9, 0.98].map(|at| part(all, at));
        let [all_places, all_leans] = [parts(&mut self.places), parts(&mut self.leans)];
        let [same, others] = self.alike;
        println!("{name}: {same} and {others}, places {all_places:?}, leans {all_leans:?}");
        assert!(others * steps <= same && same > 100, "{name}");
        assert!(all_places[1] < places && all_leans[1] < leans, "{name}");
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn slopes_are_climbed_in_the_same_way() {
    const STEPS: usize = 60;
    with_controllers(|game| {
        let floors = floors(game);
        for (kind, is_animal) in [(KINDS[0], false), (KINDS[1], false), (KINDS[0], true), (KINDS[1], true)] {
            let extents = if is_animal { animals() } else { extents() };
            let (mut apart, mut climbs) = (Apart::default(), [0; 2]);
            for (at, degrees) in (0..80).step_by(8).enumerate() {
                for (index, floor) in floors.iter().enumerate().skip(at % 2).step_by(2) {
                    let extent = extents[(at + index) % extents.len()];
                    let mut both = world(game, floor, Quat::from_rotation_x((degrees as f32).to_radians()));
                    let mut people = People::new(&mut both);
                    let leaning = Leaning { pitches: true, rolls: true };
                    let start = top(&both);
                    people.add(&mut both, &Traits { leaning, ..Traits::new(kind, extent) }, start);
                    for step in 0..STEPS {
                        // Uphill, and then along the slope.
                        let heading = if step < STEPS / 2 { 0.0 } else { 1.5 };
                        let way = Quat::from_rotation_z(-heading) * Vec3::Y;
                        people.step(&mut both, &[Wish { way, heading, jump: None }]);
                        if people.pairs[0].room < -0.02 {
                            break;
                        }
                        let states = people.pairs[0].states(&both);
                        climbs[usize::from(states[1].velocity.z > 0.1)] += 1;
                        apart.add(&states);
                    }
                }
            }
            assert!(climbs.iter().all(|&steps| steps > 50), "{climbs:?}");
            // Real bodies bounce a little wherever they come down, and that adds up.
            let (steps, most) = match (kind, is_animal) {
                (Kind::Shape, false) => (1000, [0.001, 0.001]),
                (Kind::Shape, true) => (40, [0.01, 0.002]),
                (Kind::Body, false) => (50, [0.06, 0.04]),
                (Kind::Body, true) => (40, [0.04, 0.005]),
            };
            apart.check(&format!("{kind:?}, animals {is_animal}"), steps, most);
        }
    });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn people_push_each_other_in_the_same_way() {
    const STEPS: usize = 80;
    with_controllers(|game| {
        let floors = floors(game);
        let mut random = Random::new(5);
        let pairs = [[KINDS[0]; 2], [KINDS[1]; 2], KINDS, [KINDS[1], KINDS[0]]];
        // Once each step begins from the same state, and once they go on from where they came to.
        for (kinds, follows) in pairs.into_iter().flat_map(|kinds| [(kinds, true), (kinds, false)]) {
            let (mut apart, mut met, mut turned) = (Apart::default(), 0, 0);
            // Steps after which both were pushed alike, and others.
            let mut pushed = [0; 2];
            for walk in 0..40 {
                let mut both = world(game, &floors[walk % floors.len()], Quat::IDENTITY);
                let start = top(&both) + Vec3::Z * 0.02;
                let mut people = People::new(&mut both);
                // An animal turns others that stand still.
                let extents: Vec<_> = extents().into_iter().take(3).chain(animals().into_iter().take(2)).collect();
                for (at, kind) in kinds.into_iter().enumerate() {
                    let traits = Traits {
                        priority: random.below(2),
                        is_immovable: random.below(5) == 0,
                        ..Traits::new(kind, extents[(walk + at) % extents.len()])
                    };
                    let aside = Vec3::new(random.signed_unit() * 0.2, at as f32 * 2.0 - 1.0, 0.0);
                    people.add(&mut both, &traits, start + aside);
                }
                for step in 0..STEPS {
                    let speed = if step % 50 < 35 { 1.5 } else { -1.5 };
                    let other = if walk % 3 == 0 { 0.0 } else { -speed };
                    let wishes = [speed, other].map(|speed| Wish { way: Vec3::Y * speed, ..Wish::default() });
                    let events = people.step(&mut both, &wishes);
                    met += usize::from(events.iter().any(|event| matches!(event, f4_physics::Event::Met { .. })));
                    for pair in &mut people.pairs {
                        let states = pair.states(&both);
                        // Nobody wants to look anywhere but to the north.
                        turned += usize::from(states[1].facing.x.abs() > 0.01);
                        apart.add(&states);
                        let [ours, theirs] = pair.pushes(&both);
                        if theirs != Vec3::ZERO {
                            pushed[usize::from(ours.distance(theirs) > theirs.length() * 0.02)] += 1;
                        }
                    }
                    if follows {
                        people.follow(&mut both);
                    }
                }
            }
            println!("{kinds:?} met in {met} steps, and {turned} times somebody was turned");
            println!("    pushed alike and otherwise: {pushed:?}");
            assert!(met > 50 && turned > 20, "{kinds:?}");
            assert!(!follows || pushed[1] * 12 < pushed[0], "{kinds:?}");
            let (steps, place) = if follows { (150, 0.0015) } else { (75, 0.02) };
            apart.check(&format!("{kinds:?}, follows {follows}"), steps, [place, 0.001]);
        }
    });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn people_push_things_in_the_same_way() {
    const STEPS: usize = 50;
    const THINGS: usize = 3;
    with_controllers(|game| {
        let floors = floors(game);
        let mut things = samples(game, 29, Body::Solid);
        things.retain(|sample| half_size(sample).max_element() < 0.4);
        let mut random = Random::new(6);
        for kind in KINDS {
            let (mut apart, mut pushed, mut speeds) = (Apart::default(), 0, Vec::new());
            for walk in 0..24 {
                let mut both = world(game, &floors[walk % floors.len()], Quat::IDENTITY);
                let start = top(&both) + Vec3::Z * 0.02;
                for thing in 0..THINGS {
                    let sample = &things[random.below(things.len() as u32) as usize];
                    let height = 0.5 + random.unit() * 1.3;
                    let position = start + Vec3::new(random.signed_unit() * 0.3, 0.9 + thing as f32 * 0.5, height);
                    both.add(sample, Pose { position: position * METER, rotation: Quat::IDENTITY });
                }
                let mut people = People::new(&mut both);
                people.add(&mut both, &Traits::new(kind, Extent::PERSON), start - Vec3::Y * 0.5);
                for _ in 0..STEPS {
                    let velocity =
                        |both: &Both, thing| worlds::states(both, both.body(thing)).map(|state| state.velocity);
                    people.step(&mut both, &[Wish { way: Vec3::Y * 3.0, ..Wish::default() }]);
                    apart.add(&people.pairs[0].states(&both));
                    for thing in 1..=THINGS {
                        let [ours, theirs] = velocity(&both, thing);
                        if theirs.y > 0.5 {
                            pushed += 1;
                            speeds.push(ours.distance(theirs));
                        }
                    }
                    people.follow(&mut both);
                }
            }
            let speeds = [0.5, 0.9, 0.98].map(|at| part(&mut speeds, at));
            println!("{kind:?}: {pushed} times something was pushed, speeds {speeds:?}");
            assert!(pushed > 400 && speeds[1] < 0.001 && speeds[2] < 0.05, "{kind:?}");
            apart.check(&format!("{kind:?} among things"), 500, [1e-4, 0.001]);
        }
    });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn moving_ground_takes_people_along() {
    const STEPS: usize = 90;
    with_controllers(|game| {
        // What never moves in the game would turn around another point if it did.
        let floors: Vec<_> = [3, 5, 7].into_iter().flat_map(|every| large(samples(game, every, Body::Solid))).collect();
        println!("{} floors", floors.len());
        let mut random = Random::new(8);
        for kind in KINDS {
            let mut apart = Apart::default();
            for walk in 0..16 {
                let mut both = worlds::both(game);
                both.add(&floors[walk % floors.len()], Pose::default());
                let body = both.body(0);
                both.ours.change(body, Change::Mass(0.0));
                both.theirs.set_mass(number(body), 0.0);
                let way = Vec3::new(random.signed_unit(), random.signed_unit(), random.signed_unit() * 0.3);
                both.set_speed(0, way, Vec3::Z * random.signed_unit() * 0.5);
                let start = top(&both) + Vec3::Z * 0.02;
                let mut people = People::new(&mut both);
                people.add(&mut both, &Traits::new(kind, Extent::PERSON), start);
                for step in 0..STEPS {
                    let speed = if step / 15 % 2 == 0 { 0.0 } else { 1.0 };
                    // Who jumps goes on with the ground.
                    let wish = Wish { way: Vec3::Y * speed, heading: 0.0, jump: (step == 40).then_some(40.0) };
                    people.step(&mut both, &[wish]);
                    apart.add(&people.pairs[0].states(&both));
                }
            }
            let (steps, place) = if kind == Kind::Shape { (500, 2e-4) } else { (50, 0.05) };
            apart.check(&format!("{kind:?} on moving ground"), steps, [place, 0.001]);
        }
    });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn room_for_people_is_found_in_the_same_way() {
    const PLACES: usize = 24;
    with_controllers(|game| {
        let meshes = samples(game, 87, Body::Mesh);
        let mut random = Random::new(9);
        for kind in KINDS {
            // For each answer of the game, whether ours is the same.
            let (mut room, mut stuck) = ([[0; 2]; 2], [[0; 2]; 2]);
            for sample in &meshes {
                let mut both = worlds::both(game);
                both.add(sample, Pose::default());
                let mut people = People::new(&mut both);
                people.add(&mut both, &Traits::new(kind, Extent::PERSON), above(sample, Quat::IDENTITY, &mut random));
                for _ in 0..PLACES {
                    people.step(&mut both, &[Wish::default()]);
                    let pair = &people.pairs[0];
                    // Of a real body, the game asks its list of all shapes, which these tests do not have.
                    if kind == Kind::Shape {
                        let theirs = pair.theirs.is_stuck();
                        stuck[usize::from(theirs)][usize::from(both.ours.is_stuck(pair.ours) != theirs)] += 1;
                    }
                    people.follow(&mut both);

                    let up = Vec3::Z * (random.unit() - 1.2);
                    let feet = above(sample, Quat::IDENTITY, &mut random) + up;
                    let [dangers, actors, ground, buildings] = std::array::from_fn(|_| random.below(4) > 0);
                    let pair = &people.pairs[0];
                    let theirs = pair.theirs.has_room(feet, [dangers, actors, ground, buildings]);
                    let hindrances = Hindrances { dangers, actors, ground, buildings };
                    let ours = both.ours.has_room(pair.ours, feet * METER, hindrances);
                    room[usize::from(theirs)][usize::from(ours != theirs)] += 1;
                }
            }
            println!("{kind:?}: room {room:?}, stuck {stuck:?}");
            for [same, others] in room {
                assert!(same > 300 && others * 200 < same, "{kind:?}");
            }
            for [same, others] in stuck.into_iter().filter(|_| kind == Kind::Shape) {
                assert!(same > 300 && others * 200 < same, "{kind:?}");
            }
        }
    });
}
