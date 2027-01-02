//! Paths from the wish to the end, frame by frame.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use f4_ai::combat::{
    events::PathState,
    path::{
        Ask, AskKind, CombatPath, Destination, DestinationKind, Kind, Landing, Near, Pace, PathSettings, RequestState,
        Rules, Target, Walk,
    },
    state::Place,
};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use glam::Vec3;

use crate::{
    ours::{Ours, actor, cell, space, thing},
    script::{Asked, FIGHTER, PEOPLE, Script, TARGET, THING},
    stage::{replaced, set_time},
    theirs::{self, Stage, call, call_with, function, slot},
};

const PACES: [Pace; 8] =
    [Pace::None, Pace::Walk, Pace::FastWalk, Pace::Jog, Pace::SlowRun, Pace::Run, Pace::FastRun, Pace::Sprint];

fn settings(game: &Game, seed: u32) -> PathSettings {
    PathSettings {
        course: game.settings(seed),
        look: game.settings(seed),
        paces: game.settings(seed),
        share: game.settings(seed),
    }
}

fn pick<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize]
}

fn place(random: &mut Random) -> Place {
    let position = Vec3::new(random.between(-500.0, 500.0), random.between(-500.0, 500.0), random.between(-40.0, 40.0));
    Place { position, space: Some(space(0)) }
}

fn radius(random: &mut Random) -> Option<f32> {
    (random.below(2) == 0).then(|| if random.below(8) == 0 { 0.0 } else { random.between(5.0, 90.0) })
}

/// What a path of a kind asks for and where it leads, with made-up numbers.
fn wish(random: &mut Random, kind: Kind) -> (Ask, Destination) {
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

fn rules(random: &mut Random) -> Rules {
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

/// What the tests have seen, so that one knows that they see enough.
#[derive(Debug, Default)]
struct Seen {
    frames: usize,
    told: [usize; 10],
    sends: usize,
    begins: usize,
    meetings: usize,
    /// Kinds of which the game cannot make any.
    missing: Vec<Kind>,
}

/// Lets somebody in the game and here take the same path in the same fight, for a while.
fn walk(game: &mut Game, kind: Kind, seed: u32, frames: usize, seen: &mut Seen) {
    let mut random = Random::new(seed);
    let settings = settings(game, if random.below(4) == 0 { seed | 1 } else { 0 });
    let mut script = Script::new(u64::from(seed));
    // The game crashes if somebody goes to their target without a fight.
    script.things[FIGHTER].is_fighting |= kind.destination == DestinationKind::Actor;
    let mut stage = Stage::new(game, &script);
    let mut seconds = 100.0;
    let clock = set_time(game, seconds);
    let mut ours = Ours::new(script.clone(), settings);
    ours.clock = clock;
    ours.is_in_air = flies(kind);

    let (ask, destination) = wish(&mut random, kind);
    let (rules, pace) = (rules(&mut random), pick(&mut random, &PACES));
    // With a partner, the game does not get over a search that it has to begin again: it calls itself until it crashes.
    let patience = (!kind.walk.is_shared && random.below(2) == 0).then(|| random.between(0.0, 3.0));
    let mut path = CombatPath::new(actor(FIGHTER), ask.clone(), destination.clone(), kind.walk, rules);
    if let Some(patience) = patience {
        path.set_patience(patience);
    }
    let key = ours.add(path);
    // SAFETY: the path is of this kind, and everything that it asks for is replaced.
    unsafe {
        let Some(theirs) = theirs::create(kind) else {
            if seen.missing.last() != Some(&kind) {
                seen.missing.push(kind);
            }
            return;
        };
        theirs::begin(theirs, FIGHTER, rules.bits());
        theirs::fill(theirs, &ask, &destination, kind);
        if kind.walk.is_shared {
            theirs::set(theirs + if kind.walk.is_covered { 0xbc } else { 0x84 }, (rules.bits() >> 32) as u32);
        }
        if let Some(patience) = patience {
            theirs::set(theirs + 0x24, patience);
        }
        theirs::ask(theirs, pace, rules);
        ours.act(key, |path, scene, settings| path.ask(pace, scene, settings));
        compare(&mut ours, key, theirs, kind, (seed, "ask", 0), seen, &stage);

        let call_plain =
            |address: usize| std::mem::transmute::<usize, unsafe extern "win64" fn(usize)>(address)(theirs);
        let mut guides = Vec::new();
        for frame in 0..frames {
            let step = if frame == 0 { random.below(2) } else { random.below(60) };
            let (state, progress, is_new, is_ready, can_begin) = ours.act(key, |path, _, _| {
                let stage = path.sharing().map(|sharing| sharing.stage());
                let is_ready = matches!(stage, None | Some(PathState::None | PathState::Following));
                let has_way = path.sharing().is_some_and(|sharing| sharing.way().is_some()) && path.found().is_some();
                (
                    path.state(),
                    stage,
                    matches!(stage, None | Some(PathState::None)),
                    is_ready,
                    stage == Some(PathState::Built) && has_way,
                )
            });
            let what = match step {
                // With a partner, the game calls itself until it crashes if there is no way to begin with.
                // And an order that is made anew does not belong to a way that was found before.
                0 | 2 if !is_ready && (step == 2 || !can_begin) => "nothing, as the game would crash",
                0 => {
                    call(theirs, slot::START);
                    ours.act(key, |path, scene, settings| path.start(scene, settings));
                    "start"
                }
                // Who is through would get what the last search found, in the game for an order that nobody has any more.
                1 if !matches!(state, PathState::Completed | PathState::Failed) && is_new => {
                    call(theirs, slot::QUEUE);
                    ours.act(key, |path, scene, _| path.queue(scene));
                    "queue"
                }
                2 => {
                    call_plain(function::RESTART);
                    ours.act(key, |path, scene, settings| path.restart(scene, settings));
                    "restart"
                }
                3 => {
                    call_plain(function::STOP);
                    ours.act(key, |path, scene, settings| path.stop(scene, settings));
                    "stop"
                }
                4 => {
                    call_plain(function::PAUSE);
                    ours.act(key, |path, scene, settings| path.pause(scene, settings));
                    "pause"
                }
                5 => {
                    call_plain(function::SUSPEND);
                    ours.act(key, |path, scene, _| path.suspend(scene));
                    "suspend"
                }
                // Nobody takes up again what has failed.
                6 | 7
                    if progress.is_none_or(|progress| progress != PathState::Failed && state == PathState::Paused) =>
                {
                    call_plain(function::RESUME);
                    ours.act(key, |path, scene, _| path.resume(scene));
                    "resume"
                }
                8 => {
                    call_plain(function::FAIL);
                    ours.act(key, |path, scene, settings| path.fail(scene, settings));
                    "fail"
                }
                9 => {
                    let pace = pick(&mut random, &PACES);
                    let set_pace: unsafe extern "win64" fn(usize, u32) =
                        std::mem::transmute(theirs::get::<usize>(theirs::get::<usize>(theirs) + slot::SET_PACE));
                    set_pace(theirs, pace as u32);
                    ours.act(key, |path, scene, settings| path.set_pace(pace, scene, settings));
                    "pace"
                }
                10 => {
                    let speed = random.between(-10.0, 700.0);
                    call_with(theirs, slot::SET_SPEED, [speed, 0.0]);
                    ours.act(key, |path, scene, settings| path.set_speed(speed, scene, settings));
                    "speed"
                }
                11 => {
                    call_plain(function::RESET_SPEED);
                    ours.act(key, |path, scene, settings| path.reset_speed(scene, settings));
                    "reset speed"
                }
                12 => {
                    let factors = [0, 1].map(|_| (random.below(2) == 0).then(|| random.between(0.0, 3.0)));
                    call_with(theirs, slot::SET_QUICKNESS, factors.map(|factor| factor.unwrap_or(-1.0)));
                    ours.act(key, |path, scene, _| path.set_quickness(factors[0], factors[1], scene));
                    "quickness"
                }
                13 => {
                    let number = 1000 + guides.len() as u32;
                    let (one, other) = (theirs::make_guide(number), ours.make_guide(number));
                    let add: unsafe extern "win64" fn(usize, usize) = std::mem::transmute(function::ADD_GUIDE);
                    add(theirs, one);
                    ours.act(key, |path, scene, _| path.add_guide(other, scene));
                    guides.push((one, other));
                    "add a guide"
                }
                14 if !guides.is_empty() => {
                    let (one, other) = guides.swap_remove(random.below(guides.len() as u32) as usize);
                    let remove: unsafe extern "win64" fn(usize, usize) = std::mem::transmute(function::REMOVE_GUIDE);
                    remove(theirs, one);
                    ours.act(key, |path, scene, _| path.remove_guide(other, scene));
                    "remove a guide"
                }
                15 if is_new => {
                    let search: unsafe extern "win64" fn(usize) -> bool =
                        std::mem::transmute(theirs::get::<usize>(theirs::get::<usize>(theirs) + slot::SEARCH_NOW));
                    let found = search(theirs);
                    assert_eq!(ours.act(key, |path, scene, _| path.search_now(scene)), found);
                    "search now"
                }
                _ => "nothing",
            };
            compare(&mut ours, key, theirs, kind, (seed, what, frame), seen, &stage);

            // Whoever searches says which goal it is.
            if matches!(kind.ask, AskKind::MultiGoal | AskKind::WeightedMultiGoal)
                && script.answer(Asked::Chosen, 0, 5) == 0
            {
                let goal = script.answer(Asked::Chosen, 1, 3);
                theirs::set(theirs::request(theirs) + 0x198, goal);
                ours.act(key, |path, _, _| path.order_mut().unwrap().chosen = Some(goal as usize));
            }
            // The partner does something with the request.
            if random.below(6) == 0 {
                let state = pick(
                    &mut random,
                    &[
                        Some(RequestState::Active),
                        Some(RequestState::Active),
                        Some(RequestState::Done),
                        Some(RequestState::Failed),
                        None,
                    ],
                );
                theirs::answer_request(state);
                ours.answer_request(state);
            }
            script.next_frame();
            if random.below(300) == 0 {
                script.things[pick(&mut random, &[1, 2, TARGET, THING])].is_there = false;
            }
            stage.follow(game, &script);
            ours.script = script.clone();
            seconds += random.between(0.01, 0.4);
            ours.clock = set_time(game, seconds);

            call(theirs, slot::UPDATE);
            ours.act(key, |path, scene, settings| path.update(scene, settings));
            compare(&mut ours, key, theirs, kind, (seed, "update", frame), seen, &stage);
        }
        // Nobody needs it any more.
        let delete: unsafe extern "win64" fn(usize, u32) =
            std::mem::transmute(theirs::get::<usize>(theirs::get::<usize>(theirs) + slot::DELETE));
        delete(theirs, 1);
        f4_ai::combat::path::remove_path(&mut ours, key, &settings);
        let log = theirs::with(|world| std::mem::take(&mut world.log));
        assert_eq!(ours.log, log, "the end of {kind:?} with seed {seed}");
        assert_eq!(ours.last_request(), theirs::last_request(), "the end of {kind:?} with seed {seed}");
        assert!(stage.takes_requests(FIGHTER) == ours.takes_requests[FIGHTER]);
    }
}

unsafe fn compare(
    ours: &mut Ours,
    key: f4_ai::combat::controller::PathKey,
    theirs: usize,
    kind: Kind,
    when: (u32, &str, usize),
    seen: &mut Seen,
    stage: &Stage,
) {
    use crate::script::Did;
    let mut log = theirs::with(|world| std::mem::take(&mut world.log));
    let mut our_log = std::mem::take(&mut ours.log);
    if flies(kind) {
        // The game gives who flies a copy of the order, as it was when the way was searched. Ours is up to date.
        [&mut log, &mut our_log].map(|log| log.iter_mut().for_each(forget_route));
    }
    assert_eq!(our_log, log, "ours and theirs, {kind:?} after {when:?}");
    let (look, their_look) = (ours.look(key), unsafe { theirs::look(theirs, kind) });
    let [one, other] = [&look, &their_look].map(|look| format!("{look:#?}"));
    for (one, other) in one.lines().zip(other.lines()) {
        assert_eq!(one, other, "ours and theirs, {kind:?} after {when:?}: {look:#?} and {their_look:#?}");
    }
    assert_eq!(look, their_look);
    for who in 0..PEOPLE {
        assert_eq!(ours.takes_requests[who], stage.takes_requests(who), "{kind:?} after {when:?}");
    }
    seen.frames += 1;
    for did in log {
        match did {
            Did::Told(_, _, to) => seen.told[to as usize] += 1,
            Did::Send(_) => seen.sends += 1,
            Did::Begin => seen.begins += 1,
            _ => {}
        }
    }
    seen.meetings += usize::from(look.sharing.is_some_and(|sharing| sharing.parts[0].is_some()));
}

fn flies(kind: Kind) -> bool {
    use AskKind::{Flight, FlyingAttack, Hover, Landing, Orbit};
    matches!(kind.ask, Flight | FlyingAttack | Hover | Landing | Orbit)
}

fn forget_route(did: &mut crate::script::Did) {
    if let crate::script::Did::Follow(_, route, _) = did {
        *route = Box::default();
    }
}

/// Runs walks for some kinds. `F4_ALL_PATHS=1` makes a hundred times as many.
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
                if std::env::var_os("F4_GO_ON").is_none() {
                    resume_unwind(reason);
                }
                break;
            }
        }
    }
    println!("{seen:?}");
    seen
}

fn only(walk: Walk) -> impl Iterator<Item = Kind> {
    Kind::all().filter(move |kind| kind.walk == walk)
}

#[test]
#[ignore = "needs the game's executable"]
fn paths_of_one_fighter_are_the_same() {
    walk_all(only(Walk { is_covered: false, is_shared: false }), 12, 200);
}

/// The same for the classes of paths from cover to cover, without the cover.
#[test]
#[ignore = "needs the game's executable"]
fn paths_of_one_fighter_who_takes_cover_are_the_same() {
    walk_all(only(Walk { is_covered: true, is_shared: false }), 4, 200);
}

#[test]
#[ignore = "needs the game's executable"]
fn paths_with_a_partner_are_the_same() {
    walk_all(only(Walk { is_covered: false, is_shared: true }), 12, 200);
}

#[test]
#[ignore = "needs the game's executable"]
fn paths_with_a_partner_who_take_cover_are_the_same() {
    walk_all(only(Walk { is_covered: true, is_shared: true }), 6, 200);
}
