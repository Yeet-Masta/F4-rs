//! Slopes, people who meet, and moving ground.

use f4_core::{maths::Transform, random::Random};
use f4_oracle::game::Game;
use f4_physics::{
    Change, Layers, METER, Motion, Physics, Pose, World,
    character::{Extent, Kind, Leaning},
};
use glam::{Quat, Vec3};

use crate::{
    both::{Both, Kind as Body, Sample, number, samples},
    measure::part,
    pairs::{People, Traits, Wish, extents, with_controllers},
    worlds,
};

/// Half of the size of a body, in meters.
fn half_size(sample: &Sample) -> Vec3 {
    let mut world = World::new(Layers { collides: [u64::MAX; 64], triggers: 0 });
    let system = world.add(&sample.ours, &Transform::default());
    world.bounds(world.bodies(system)[0]).unwrap().half_size() / METER
}

/// Solid things that one can walk on for a while.
fn floors(game: &Game) -> Vec<Sample> {
    let mut all = samples(game, 7, Body::Solid);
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

#[test]
#[ignore = "needs the game's executable and its archives"]
fn slopes_are_climbed_in_the_same_way() {
    const STEPS: usize = 60;
    with_controllers(|game| {
        let floors = floors(game);
        println!("{} floors", floors.len());
        for kind in [Kind::Shape, Kind::Body] {
            for degrees in (0..80).step_by(8) {
                let (mut places, mut rises, mut leans) = (Vec::new(), [0.0; 2], Vec::new());
                let mut alike = [0; 2];
                for floor in floors.iter().take(12) {
                    let mut both = world(game, floor, Quat::from_rotation_x((degrees as f32).to_radians()));
                    let mut people = People::new(&mut both);
                    let leaning = Leaning { pitches: true, rolls: true };
                    let start = top(&both);
                    people.add(&mut both, &Traits { leaning, ..Traits::new(kind, Extent::PERSON) }, start);
                    for _ in 0..STEPS {
                        people.step(&mut both, &[Wish { way: Vec3::Y * 1.0, ..Wish::default() }]);
                        let [ours, theirs] = people.pairs[0].states(&both);
                        if std::env::var_os("F4_SLOPE").is_some() && kind == Kind::Body && degrees == 8 {
                            println!("DBS {ours:?}\n   {theirs:?}");
                            for f in both.ours.contacts().found() {
                                println!(
                                    "    O {:?} {:?} ahead {}",
                                    f.contact.normal,
                                    f.contact.points(),
                                    f.contact.is_ahead
                                );
                            }
                            for f in unsafe {
                                crate::original::list::<crate::original_walker::Footfall>(
                                    people.pairs[0].theirs.get(0x470),
                                    0x68,
                                )
                            } {
                                println!("    T {:?} {:?}", f.normal, f.point);
                            }
                        }

                        alike[usize::from(!ours.is_like(&theirs))] += 1;
                        places.push(ours.feet.distance(theirs.feet));
                        leans.push((ours.lean[0] - theirs.lean[0]).abs().max((ours.lean[1] - theirs.lean[1]).abs()));
                    }
                    let states = people.pairs[0].states(&both);
                    for (rise, state) in rises.iter_mut().zip(states) {
                        *rise += state.velocity.z;
                    }
                }
                let [places, leans] = [places, leans].map(|mut all| [0.5, 0.9, 0.98].map(|at| part(&mut all, at)));
                println!("{kind:?} {degrees}: {alike:?} {places:?} rises {rises:?} leans {leans:?}");
            }
        }
    });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn people_push_each_other_in_the_same_way() {
    const STEPS: usize = 100;
    with_controllers(|game| {
        let floors = floors(game);
        let mut random = Random::new(5);
        for kinds in [[Kind::Shape; 2], [Kind::Body; 2], [Kind::Shape, Kind::Body], [Kind::Body, Kind::Shape]] {
            let (mut places, mut alike) = (Vec::new(), [0; 2]);
            for (walk, floor) in floors.iter().enumerate().take(20) {
                let mut both = world(game, floor, Quat::IDENTITY);
                let start = top(&both) + Vec3::Z * 0.02;
                let mut people = People::new(&mut both);
                let mut traits_of = Vec::new();
                let extents = extents();
                for (at, kind) in kinds.into_iter().enumerate() {
                    let extent = extents[(walk + at) % extents.len()];
                    let traits = Traits {
                        priority: random.below(2),
                        is_immovable: random.below(5) == 0,
                        ..Traits::new(kind, extent)
                    };
                    traits_of.push((kind, traits.priority, traits.is_immovable));
                    people.add(
                        &mut both,
                        &traits,
                        start + Vec3::new(random.signed_unit() * 0.2, at as f32 * 1.6 - 0.8, 0.0),
                    );
                }
                let (mut shown, mut trace) = (0, Vec::new());
                for step in 0..STEPS {
                    let speed = if step % 50 < 35 { 1.5 } else { -1.5 };
                    let stands = if walk % 3 == 0 { 0.0 } else { -1.0 };
                    let wishes = [speed, speed * stands].map(|speed| Wish { way: Vec3::Y * speed, ..Wish::default() });
                    people.step(&mut both, &wishes);
                    for (who, pair) in people.pairs.iter_mut().enumerate() {
                        let [ours, theirs] = pair.states(&both);
                        trace.push(format!(
                            "{walk} {step} {who} {:?}\n {ours:?} {:?}\n {theirs:?} {:?} {}",
                            traits_of[who],
                            both.ours.actor(pair.ours).unwrap().course().push,
                            pair.theirs.get::<glam::Vec4>(0x180),
                            pair.theirs.get::<f32>(0x308)
                        ));
                        if shown == 0 && ours.feet.distance(theirs.feet) > 0.0005 {
                            shown = 1;
                            for line in &trace[trace.len().saturating_sub(5)..] {
                                println!("DBG {line}");
                            }
                        }
                        alike[usize::from(!ours.is_like(&theirs))] += 1;
                        places.push(ours.feet.distance(theirs.feet));
                    }
                }
            }
            let places = [0.5, 0.9, 0.98].map(|at| part(&mut places, at));
            println!("{kinds:?}: {alike:?} {places:?}");
        }
    });
}
