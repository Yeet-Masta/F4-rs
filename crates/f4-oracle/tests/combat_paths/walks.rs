//! Paths from the wish to the end, frame by frame.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use f4_ai::combat::{
    events::PathState,
    path::{Ask, AskKind, Destination, DestinationKind, Heading, Kind, Landing, Near, Rules, Target, Walk},
    state::Place,
};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use glam::Vec3;

use crate::{
    both::{Both, PACES, Seen, settings},
    ours::{cell, space, thing},
    script::{FIGHTER, Script, TARGET, THING},
    stage::replaced,
    theirs::{self, Stage, function},
};

pub fn pick<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize]
}

pub fn place(random: &mut Random) -> Place {
    let position = Vec3::new(random.between(-500.0, 500.0), random.between(-500.0, 500.0), random.between(-40.0, 40.0));
    Place { position, space: Some(space(0)) }
}

fn radius(random: &mut Random) -> Option<f32> {
    (random.below(2) == 0).then(|| if random.below(8) == 0 { 0.0 } else { random.between(5.0, 90.0) })
}

/// What a path of a kind asks for and where it leads, with made-up numbers.
pub fn wish(random: &mut Random, kind: Kind) -> (Ask, Destination) {
    let some_thing = |random: &mut Random| Some(thing(pick(random, &[TARGET, THING])));
    let ask = match kind.ask {
        AskKind::Covered => Ask::Covered,
        AskKind::Flight => Ask::Fly,
        AskKind::FlyingAttack => Ask::AttackFromAir(some_thing(random)),
        AskKind::Hover => Ask::Hover(
            (0..random.below(3)).map(|_| f4_navigation::Destination::new(place(random).position, cell(0))).collect(),
        ),
        AskKind::Landing => Ask::Land(Landing {
            at: some_thing(random),
            heading: random.between(0.1, 6.0),
            manner: random.below(3),
            search_radius: if random.below(2) == 0 { 0.0 } else { 100.0 },
        }),
        AskKind::MultiGoal => Ask::ToAny,
        AskKind::Orbit => Ask::Orbit(random.between(50.0, 500.0)),
        AskKind::RotatePath => Ask::Turn,
        AskKind::Standard => Ask::Walk,
        AskKind::StraightPath => Ask::GoStraight,
        AskKind::WeightedMultiGoal => Ask::ToCheapest(vec![random.between(1.0, 50.0), random.between(1.0, 50.0), 3.0]),
        AskKind::Search(search) => Ask::LookFor(search),
    };
    let near = Near { place: place(random), radius: radius(random) };
    let target = |thing: usize| Target { near, ..Target::new(crate::ours::thing(thing), near.place, near.radius) };
    let height = random.between(50.0, 150.0);
    let destination = match kind.destination {
        DestinationKind::None => Destination::Nowhere,
        DestinationKind::Location => Destination::Place(near),
        DestinationKind::Locations => {
            Destination::Places((0..3).map(|_| Near { place: place(random), radius: radius(random) }).collect())
        }
        DestinationKind::Ref => Destination::Thing(target(pick(random, &[1, TARGET, THING]))),
        DestinationKind::Refs => Destination::Things {
            target: Target { near, ..Target::unknown() },
            all: [TARGET, THING, 2].map(|it| (Some(thing(it)), radius(random))).into(),
        },
        DestinationKind::Actor => Destination::Person { target: target(pick(random, &[1, 2, TARGET])), height },
        DestinationKind::FollowActor => {
            let heading = random.between(0.0, 6.0);
            Destination::Leader { target: target(pick(random, &[1, 2, TARGET])), height, heading }
        }
    };
    (ask, destination)
}

pub fn rules(random: &mut Random) -> Rules {
    let mut rules = Rules::partners_within(700);
    for (rule, odds) in [
        (Rules::GOES_ON, 3),
        (Rules::IS_SILENT, 8),
        (Rules::NO_COVER, 4),
        (Rules::SHARED, 2),
        (Rules::ALONE, 4),
        (Rules::NEVER_STRAIGHT, 3),
        (Rules::KEEPS_TO_TRIANGLES, 3),
        (Rules::LOOKS_AT_GOAL, 3),
        (Rules::PARTNER_SHOOTS, 3),
        (Rules::PARTNER_IS_HIDDEN, 3),
        (Rules::NEEDS_PARTNER, 3),
        (Rules::CAN_LOSE_PARTNER, 2),
    ] {
        rules.set(rule, random.below(odds) == 0);
    }
    rules
}

/// Lets somebody in the game and here take the same path in the same fight, for a while.
fn walk(game: &mut Game, kind: Kind, seed: u32, frames: usize, seen: &mut Seen) {
    let Some(mut both) = Both::new(game, kind, seed, seen) else { return };
    for frame in 0..frames {
        let what = both.act(frame, seen);
        both.compare(what, seen);
        both.pass_time();
        if !both.update(seen) {
            break;
        }
    }
    both.end();
}

/// Runs walks for some kinds. `F4_ALL_PATHS=1` makes eight times as many.
fn walk_all(kinds: impl Iterator<Item = Kind>, walks: u32, frames: usize) -> Seen {
    let walks = if std::env::var_os("F4_ALL_PATHS").is_some() { walks * 8 } else { walks };
    let mut game = game();
    let game: *mut Game = &raw mut *game;
    let mut seen = Seen::default();
    for (number, kind) in kinds.enumerate() {
        for walk_number in 0..walks {
            let seed = (number as u32 + 1) * 100_000 + walk_number;
            // SAFETY: nobody else has the game meanwhile, and all stand-ins have the signatures of the original.
            let result = unsafe {
                replaced(&mut *game, &theirs::replacements(), || {
                    catch_unwind(AssertUnwindSafe(|| walk(&mut *game, kind, seed, frames, &mut seen)))
                })
            };
            if let Err(reason) = result {
                eprintln!("{kind:?}, seed {seed}");
                resume_unwind(reason);
            }
        }
    }
    println!("{seen:?}");
    // Who has no patience never waits for another try.
    let states = seen.told.iter().filter(|count| **count > 10).count();
    assert!(states >= 8 && seen.saves > 200, "{seen:?}");
    seen
}

fn only(walk: Walk) -> impl Iterator<Item = Kind> {
    Kind::all().filter(move |kind| kind.walk == walk)
}

#[test]
#[ignore = "needs the game's executable"]
fn paths_of_one_fighter_are_the_same() {
    let seen = walk_all(only(Walk { is_covered: false, is_shared: false }), 48, 200);
    assert!(seen.told.iter().all(|count| *count > 10), "{seen:?}");
}

/// The same for the classes of paths from cover to cover, without the cover.
#[test]
#[ignore = "needs the game's executable"]
fn paths_of_one_fighter_who_takes_cover_are_the_same() {
    let seen = walk_all(only(Walk { is_covered: true, is_shared: false }), 24, 200);
    assert!(seen.told.iter().all(|count| *count > 10), "{seen:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn paths_with_a_partner_are_the_same() {
    let seen = walk_all(only(Walk { is_covered: false, is_shared: true }), 48, 200);
    assert!(seen.sends > 20 && seen.begins > 5 && seen.meetings > 30, "{seen:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn paths_with_a_partner_who_take_cover_are_the_same() {
    let seen = walk_all(only(Walk { is_covered: true, is_shared: true }), 48, 200);
    assert!(seen.sends > 20 && seen.begins > 5 && seen.meetings > 30, "{seen:?}");
}

/// Somebody is moved by an animation, until that is over.
#[test]
#[ignore = "needs the game's executable"]
fn paths_of_animations_are_the_same() {
    let mut game = game();
    let game: *mut Game = &raw mut *game;
    let mut seen = Seen::default();
    for seed in 0..200 {
        // SAFETY: as in `walk_all`.
        unsafe {
            replaced(&mut *game, &theirs::replacements(), || {
                let mut both = Both::animated(&mut *game, seed);
                for frame in 0..60 {
                    if frame % 8 == seed as usize % 8 {
                        let what = both.save(&mut seen);
                        both.compare(what, &mut seen);
                    }
                    both.pass_time();
                    both.update(&mut seen);
                }
                both.end();
            });
        }
    }
    println!("{seen:?}");
    assert!(seen.told[PathState::Completed as usize] > 50 && seen.saves > 500, "{seen:?}");
}

/// How fast somebody is at each pace, in each direction.
#[test]
#[ignore = "needs the game's executable"]
fn speeds_by_heading_are_the_same() {
    let mut game = game();
    let game: *mut Game = &raw mut *game;
    for seed in 0..500 {
        // SAFETY: as in `walk_all`. Both functions only look.
        unsafe {
            replaced(&mut *game, &theirs::replacements(), || {
                let game = &mut *game;
                let settings = settings(game, if seed % 2 == 0 { 0 } else { seed });
                let mut script = Script::new(u64::from(seed));
                if seed % 3 == 0 {
                    // Nobody goes sideways.
                    (script.speeds[0], script.speeds[1]) = ([0.0; 4], [0.0; 4]);
                }
                let _stage = Stage::new(game, &script);
                let who = theirs::with(|world| world.actors[FIGHTER]);
                let speed: unsafe extern "win64" fn(usize, u32, u32) -> f32 = std::mem::transmute(function::SPEED);
                let number: unsafe extern "win64" fn(u32) -> f32 = std::mem::transmute(function::PACE_NUMBER);
                for pace in PACES {
                    assert_eq!(settings.paces.number(pace).to_bits(), number(pace as u32).to_bits());
                    for heading in [Heading::Forward, Heading::Back, Heading::Left, Heading::Right] {
                        let ours = settings.paces.speed(pace, heading, Some(&script.speeds));
                        let theirs = speed(who, pace as u32, heading as u32);
                        assert_eq!(ours.to_bits(), theirs.to_bits(), "{seed} {pace:?} {heading:?}: {ours} {theirs}");
                    }
                }
            });
        }
    }
}
