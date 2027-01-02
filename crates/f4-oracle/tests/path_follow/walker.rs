//! Walks along paths, step by step.

use f4_core::random::Random;
use f4_forms::{Link, form::FormId, navmesh::Place};
use f4_navigation::{
    Action, Destination, Facing, Outcome, Path, PathPoint, Stop,
    follow::{
        Course, Look, Manner, Settings, Surroundings, Task,
        walker::{Follower, Stage, Steps, Stopped, Walked, may_start_anywhere},
    },
    walk::{
        Ahead, Medium, Motion, Step,
        choice::{Path as _, TurnInPlace},
        smoothing::Limits,
        steering::Usual,
        transitions::{Purpose, Request},
    },
};
use f4_oracle::{
    assert_same,
    game::{Game, game},
};
use glam::Vec3;
use proptest::prelude::*;

use crate::{
    cases,
    cells::paths,
    is_full_run,
    original::{Aligned, Choices, assert_vectors, call},
    saves::{self, Tape},
    solution::{Address, MANY_USERS, any_points, forget_memory, get, memory, put},
    stage::{Corrected, candidate},
    world::{Did, Parts, World, act, end_animation, is_close, mesh, vector},
};

/// The places of a `MovementAgentPathFollowerStandard`.
mod place {
    pub const PLANNER: usize = 0x18;
    pub const PATH_MANAGER: usize = 0x20;
    pub const QUERY: usize = 0x28;
    pub const SET: usize = 0x30;
    pub const ANIMATION_RESULT: usize = 0x38;
    pub const HANDLER: usize = 0x40;
    pub const TURN: usize = 0x70;
    pub const DRIFT: usize = 0x150;
    pub const POINT: usize = 0x180;
    pub const MARK: usize = 0x190;
    pub const REGISTRY: usize = 0x198;
    pub const STAGE: usize = 0x1a8;
    pub const TASK: usize = 0x1b0;
    pub const COURSE: usize = 0x1b8;
    pub const HELD: usize = 0x1f4;
}

/// The game's follower.
pub struct Original<'a> {
    pub game: &'a Game,
    pub parts: &'a Parts,
    pub agent: Address,
    pub nodes: Address,
}

impl<'a> Original<'a> {
    pub fn new(game: &'a Game, parts: &'a Parts) -> Self {
        let agent = memory(0x200);
        call!(game, 0x1_4250_40b0, (Address) -> Address, agent);
        put(agent, 8, MANY_USERS);
        put(agent, 0x10, parts.state);
        put(agent, place::REGISTRY, parts.registry);
        let original = Self { game, parts, agent, nodes: std::ptr::null_mut() };
        parts.add_path(original.part(place::QUERY));
        original
    }

    pub fn part(&self, offset: usize) -> Address {
        // SAFETY: a part of the agent.
        unsafe { self.agent.byte_add(offset) }
    }

    fn set_path(&mut self, task: &Task, course: &Course, world: &World) -> World {
        let solution = self.parts.course(self.game, course);
        self.nodes = get(solution, 0x90);
        let request = self.parts.task(task);
        let (_, world) = act(world, self.game, || {
            call!(
                self.game,
                0x1_4250_51d0,
                (Address, &Address, &Address),
                self.part(place::PATH_MANAGER),
                &request,
                &solution
            )
        });
        world
    }

    fn next(&self, world: &World) -> (Address, World) {
        let wish = memory(0x90);
        let (_, world) = act(world, self.game, || {
            call!(
                self.game,
                0x1_4250_4a60,
                (Address, &[f32; 4], Address),
                self.part(place::PLANNER),
                &[world.seconds, 0.0, 0.0, 0.0],
                wish
            )
        });
        (wish, world)
    }

    /// Clears what it has, but does not use.
    fn clear_unused(&self) {
        saves::clear_target(self.part(place::TURN));
    }

    fn stage(&self) -> u32 {
        get(self.agent, place::STAGE)
    }
}

/// A task for a path, and the path as a search could have made it.
pub fn any_task(choices: &mut Choices, points: Vec<PathPoint>) -> (Task, Course) {
    let (first, last) = (points[0].position, points[points.len() - 1].position);
    let space = Place::Cell(Some(Link::new(FormId(1))));
    let far = if choices.one_in(3) { choices.vector(200.0) } else { Vec3::ZERO };
    let goal = Destination {
        radius: [35.0, 5.0, 120.0, 400.0][choices.0.below(4) as usize],
        height_difference: [180.0, 180.0, 30.0][choices.0.below(3) as usize],
        facing: match choices.0.below(3) {
            0 => Some(Facing::Heading(choices.angle())),
            1 => Some(Facing::Toward(last + choices.vector(300.0))),
            _ => None,
        },
        ..Destination::new(last + far, space)
    };
    let pace = |choices: &mut Choices| if choices.one_in(2) { 2.0 } else { choices.between(0.0, 3.0) };
    let task = Task {
        start: first,
        goal,
        is_open: choices.one_in(12),
        is_soft: choices.one_in(3),
        facing_tolerance: choices.between(0.0, 0.5),
        end_pace: if choices.one_in(2) { 0.0 } else { pace(choices) },
        usual: Usual { pace: pace(choices), acceleration: choices.between(0.0, 3.0) },
        deceleration: choices.between(0.0, 3.0),
        radius: choices.between(5.0, 60.0),
        float_height: choices.one_in(3).then(|| choices.between(0.0, 60.0)),
        cuts_corners: choices.one_in(2),
        manner: Manner {
            needs_start: choices.one_in(6),
            corrects_start: choices.one_in(2),
            skips_end: choices.one_in(6),
        },
    };
    let stop = Stop { position: last, place: space, mesh: None, triangle: None, is_exact: true, door: None };
    let stops = vec![stop; 3];
    let path = Path {
        loaded: (!choices.one_in(12)).then(|| 0..=if choices.one_in(3) { 1 } else { 2 }),
        outcome: if choices.one_in(5) { Outcome::Incomplete } else { Outcome::Complete },
        stops,
        points,
    };
    let radius = choices.one_in(5).then(|| choices.between(0.0, 100.0));
    (task, Course { path, radius, is_elsewhere: choices.one_in(12) })
}

/// The goal's cell and a path with the stops of a real one.
pub fn on_real_stops(path: &Path, points: Vec<PathPoint>) -> (Place, Path) {
    let stops = path.stops.iter().map(|stop| Stop { door: None, ..*stop }).collect();
    (path.stops[path.stops.len() - 1].place, Path { stops, points, ..path.clone() })
}

/// Gives some points something to do.
pub fn add_actions(choices: &mut Choices, points: &mut [PathPoint]) {
    for point in points {
        point.is_in_water = choices.one_in(6);
        point.footing = mesh(choices.0.below(3));
        if choices.one_in(5) {
            let door = Link::new(FormId(choices.0.below(4)));
            point.action = Some(if choices.one_in(2) { Action::Jump } else { Action::Door(door) });
        }
    }
}

/// Fails if the game and we did different things with animations.
pub fn assert_same_deeds(ours: &[Did], theirs: &[Did]) -> Result<(), TestCaseError> {
    prop_assert_eq!(ours.len(), theirs.len(), "{:?} here, {:?} in the game", ours, theirs);
    for deeds in ours.iter().zip(theirs) {
        match deeds {
            (Did::AskedStart(ours), Did::AskedStart(theirs))
            | (Did::AskedAlong(ours, _), Did::AskedAlong(theirs, _)) => {
                prop_assert_eq!(ours.is_corrected, theirs.is_corrected);
                for (ours, theirs) in [
                    (ours.velocity, theirs.velocity),
                    (ours.turn, theirs.turn),
                    (ours.wanted.turned_by, theirs.wanted.turned_by),
                    (ours.wanted.velocity, theirs.wanted.velocity),
                ] {
                    prop_assert!(is_close(ours, theirs, 2e-3), "{} here, {} in the game", ours, theirs);
                }
            }
            (Did::Began(ours, our_change), Did::Began(theirs, their_change)) => {
                prop_assert_eq!(ours, theirs);
                prop_assert_eq!(our_change.is_some(), their_change.is_some());
                let (Some(ours), Some(theirs)) = (our_change, their_change) else { continue };
                prop_assert_eq!((ours.kind, ours.windows), (theirs.kind, theirs.windows));
                for &vector in Corrected::used(ours) {
                    let [ours, theirs] = [ours, theirs].map(|all| Vec3::from(all.vectors[vector]));
                    prop_assert!(is_close(ours, theirs, 2e-3), "{}: {} here, {} in the game", vector, ours, theirs);
                }
            }
            (Did::Forgot, Did::Forgot) => {}
            (Did::Restored(ours, our_purpose), Did::Restored(theirs, their_purpose)) => {
                prop_assert_eq!((ours, our_purpose), (theirs, their_purpose));
            }
            (Did::Stopped(ours), Did::Stopped(theirs)) => {
                assert_same!(*ours, *theirs);
            }
            (Did::AskedSteps(ours), Did::AskedSteps(theirs)) => {
                assert_same!(ours[0], theirs[0]);
                assert_same!(ours[1], theirs[1]);
            }
            (ours, theirs) => prop_assert!(false, "{:?} here, {:?} in the game", ours, theirs),
        }
        if let (Did::AskedAlong(_, ours), Did::AskedAlong(_, theirs)) = deeds {
            for (ours, theirs) in ours.iter().zip(theirs) {
                assert_same!(*ours, *theirs);
            }
        }
    }
    Ok(())
}

pub fn assert_same_wish(steps: &Steps, theirs: Address) -> Result<(), TestCaseError> {
    let wish = &steps.wish;
    prop_assert_eq!(wish.going.is_some(), get::<f32>(theirs, 0) > 0.0);
    if let Some(going) = wish.going {
        assert_vectors!(going.direction, vector(theirs, 0x10));
        assert_same!(going.pace, get(theirs, 0x20));
    }
    prop_assert_eq!(wish.look.is_some(), get::<f32>(theirs, 0x30) > 0.0);
    let angles = Vec3::from(get::<[f32; 3]>(theirs, 0x34));
    match wish.look {
        Some(Look::Ahead) => prop_assert_eq!(angles, Vec3::MAX),
        Some(Look::At(ours)) => prop_assert!(is_close(ours, angles, 1e-5), "{} here, {} in the game", ours, angles),
        None => {}
    }
    prop_assert_eq!(wish.goal.is_some(), get::<bool>(theirs, 0x70));
    if let Some(Ahead { distance, speed, is_soft }) = wish.goal {
        assert_same!(distance, get(theirs, 0x60));
        assert_same!(speed, get(theirs, 0x64));
        prop_assert_eq!(is_soft, get::<bool>(theirs, 0x71));
    }
    prop_assert_eq!(wish.action.is_some(), get::<bool>(theirs, 0x72));
    if let Some(Ahead { distance, speed, .. }) = wish.action {
        assert_same!(distance, get(theirs, 0x68));
        assert_same!(speed, get(theirs, 0x6c));
    }
    Ok(())
}

/// Our side of a walk.
pub struct Ours {
    pub follower: Follower<u32>,
    pub settings: Settings,
}

impl Ours {
    /// Does something in a world, and gives back the world with what it did.
    pub fn act<R>(
        &mut self,
        world: &World,
        action: impl FnOnce(&mut Follower<u32>, &World, &mut Surroundings<'_, crate::world::Band>) -> R,
    ) -> (R, World) {
        let (mut after, mut scenery, mut band) = (world.clone(), world.scenery.clone(), world.band.clone());
        let mut surroundings =
            Surroundings { around: &mut scenery, animations: band.as_mut(), settings: &self.settings };
        let result = action(&mut self.follower, world, &mut surroundings);
        (after.scenery, after.band) = (scenery, band);
        (result, after)
    }
}

/// How often somebody was at each stage.
pub static SEEN: [std::sync::atomic::AtomicU32; 18] = [const { std::sync::atomic::AtomicU32::new(0) }; 18];

fn walk(seed: u32, settings_seed: u32, real_path: Option<&Path>) -> Result<(), TestCaseError> {
    forget_memory();
    let mut game = game();
    let settings = Settings {
        follow: game.settings(settings_seed),
        track: game.settings(0),
        facing: game.settings(settings_seed),
        walk: f4_navigation::walk::steering::Settings {
            steering: Default::default(),
            choice: game.settings(0),
            correction: game.settings(0),
        },
    };
    let parts = Parts::new(&mut game);
    let mut choices = Choices(Random::new(seed));
    let mut points = real_path.map_or_else(|| any_points(&mut choices, 8), |path| path.points.clone());
    add_actions(&mut choices, &mut points);
    let near = points[0].position + choices.vector(40.0);
    let (mut task, mut course) = any_task(&mut choices, points);
    if let Some(path) = real_path {
        (task.goal.place, course.path) = on_real_stops(path, course.path.points);
    }
    if choices.one_in(30) {
        course.path.points.clear();
    }
    let mut world = World::new(&mut choices, seed, near);
    let mut original = Original::new(&game, &parts);
    let mut ours = Ours { follower: Follower::default(), settings };
    let is_held = choices.one_in(6);
    put(original.agent, place::HELD, u32::from(is_held));
    ours.act(&world, |follower, _, _| follower.enter(is_held, None::<&mut crate::world::Band>));

    let after = original.set_path(&task, &course, &world);
    let (_, our_after) = ours.act(&world, |it, world, around| it.set_path(task, course.clone(), &world.now(), around));
    compare(&ours.follower, &original, [&our_after, &after])?;

    for step in 0..250 {
        let cut_corner = ours.follower.stage() == Stage::CutsCorner;
        let (steps, our_after) = ours.act(&world, |follower, world, around| follower.next(&world.now(), around));
        let stage = ours.follower.stage();
        if cut_corner && ours.follower.spot().mark as usize + 2 > course.path.points.len() {
            // The original looks for the point with the number -1 here, and crashes.
            break;
        }
        let (theirs, after) = original.next(&world);
        SEEN[stage as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let result = (|| {
            compare(&ours.follower, &original, [&our_after, &after])?;
            assert_same_wish(&steps, theirs)?;
            prop_assert!(is_close(steps.drift, Vec3::from(get::<[f32; 3]>(original.agent, place::DRIFT)), 0.0));
            let events = parts.events(&after.sent, &course.path.points, original.nodes);
            prop_assert_eq!(&steps.events, &events);
            Ok(())
        })();
        if let Err(error) = result {
            return Err(TestCaseError::fail(format!(
                "step {step}, {stage:?}: {error}\n{world:?}\n{:?}",
                ours.follower
            )));
        }
        if matches!(stage, Stage::Rests | Stage::Interrupted | Stage::Arrived) && choices.one_in(4) {
            break;
        }

        compare_answers(&mut choices, &ours, &original, &world)?;
        if choices.one_in(40) {
            (ours.follower, original) = reload(&mut choices, &ours, &original, &mut world)?;
        }
        if choices.one_in(80) {
            interrupt(&mut choices, &mut ours, &original, &world)?;
        }

        // The deeds are notes of one frame, but the animations depend on how many there were.
        let band = world.band.as_mut();
        if let Some(band) = band {
            band.seed = band.seed.wrapping_add(1);
        }
        if matches!(stage, Stage::PlaysStart | Stage::PlaysEnd) && choices.one_in(5) {
            // SAFETY: this is the follower's part for that.
            act(&world, &game, || unsafe { end_animation(original.part(place::ANIMATION_RESULT)) });
            ours.follower.animation_ended();
        }
        go_on(&mut choices, &mut world, &steps);
    }
    Ok(())
}

/// Saves both, and reads what they have written.
fn reload<'a>(
    choices: &mut Choices,
    ours: &Ours,
    original: &Original<'a>,
    world: &mut World,
) -> Result<(Follower<u32>, Original<'a>), TestCaseError> {
    let (game, parts) = (original.game, original.parts);
    original.clear_unused();
    let theirs = saves::save(game, 0x1_4250_7150, original.agent);
    let mut tape = Tape::default();
    ours.follower.clone().visit(&mut tape);
    saves::compare_followers(&tape, &theirs)?;

    if let Some(band) = &mut world.band {
        let asked = Request {
            purpose: Purpose::Transition,
            velocity: Vec3::Y * 100.0,
            turn: Vec3::ZERO,
            wanted: Default::default(),
            speeds: Default::default(),
            is_quick_turn: false,
            is_corrected: true,
        };
        band.restored = (!choices.one_in(3)).then(|| candidate(choices, &asked, 7));
    }
    let loaded = Original { nodes: original.nodes, ..Original::new(game, parts) };
    saves::load(game, 0x1_4250_7460, loaded.agent, &theirs);
    let ((), their_world) = act(world, game, || call!(game, 0x1_4250_7940, (Address), loaded.agent));
    let mut follower = Follower::default();
    let mut rewound = tape.rewound();
    follower.visit(&mut rewound);
    prop_assert!(rewound.is_over());
    let mut band = world.band.clone();
    follower.restore(band.as_mut());
    if let (Some(ours), Some(theirs)) = (&band, &their_world.band) {
        assert_same_deeds(&ours.did, &theirs.did)?;
    }
    // Both have the same again, also in what no save has.
    loaded.clear_unused();
    let theirs = saves::save(game, 0x1_4250_7150, loaded.agent);
    let mut tape = Tape::default();
    follower.clone().visit(&mut tape);
    saves::compare_followers(&tape, &theirs)?;
    Ok((follower, loaded))
}

/// Tells both to stop, to go on, or to forget the path.
fn interrupt(
    choices: &mut Choices,
    ours: &mut Ours,
    original: &Original<'_>,
    world: &World,
) -> Result<(), TestCaseError> {
    let game = original.game;
    let (our_world, their_world) = match choices.0.below(6) {
        0 => {
            let ((), after) =
                act(world, game, || call!(game, 0x1_4250_5860, (Address), original.part(place::PATH_MANAGER)));
            (ours.act(world, |it, _, around| it.clear_path(around.animations.as_deref_mut())).1, after)
        }
        1 => {
            let ((), after) = act(world, game, || call!(game, 0x1_4250_45f0, (Address), original.agent));
            (ours.act(world, |it, world, around| it.resume(&world.now(), around)).1, after)
        }
        2 if ours.follower.is_busy() => {
            let mark = choices.between(0.0, 3.0);
            let ((), after) =
                act(world, game, || call!(game, 0x1_4250_7b30, (Address, f32), original.part(place::QUERY), mark));
            (ours.act(world, |it, _, _| it.go_on_from(mark)).1, after)
        }
        which => {
            let now_or_never = which % 2 == 0;
            let (stopped, after) = act(world, game, || {
                call!(
                    game, 0x1_4250_6f30, (Address, u32) -> u32, original.part(place::SET), u32::from(!now_or_never)
                )
            });
            let (our_stop, our_after) =
                ours.act(world, |it, world, around| it.stop_walking(&world.now(), around, now_or_never));
            let numbers = [(Stopped::Not, 0), (Stopped::AtGoal, 1), (Stopped::OnTheWay, 2)];
            prop_assert!(numbers.contains(&(our_stop, stopped)), "{:?} here, {} in the game", our_stop, stopped);
            (our_after, after)
        }
    };
    compare(&ours.follower, original, [&our_world, &their_world])
}

/// Fails if others get different answers about the follower.
fn compare_answers(
    choices: &mut Choices,
    ours: &Ours,
    original: &Original<'_>,
    world: &World,
) -> Result<(), TestCaseError> {
    /// For what the game has no answer.
    macro_rules! answer {
        ($address:literal, ($($type:ty),*), $($argument:expr),*) => {
            act(world, original.game, || call!(
                original.game, $address, (Address $(, $type)*) -> bool, original.part(place::QUERY) $(, $argument)*
            )).0
        };
    }
    macro_rules! same_number {
        ($ours:expr, $there:expr, $theirs:expr) => {
            let (ours, there): (Option<f32>, bool) = ($ours, $there);
            prop_assert_eq!(ours.is_some(), there);
            if let Some(ours) = ours {
                assert_same!(ours, $theirs);
            }
        };
    }
    let (it, now) = (&ours.follower, world.now());
    prop_assert_eq!(it.has_arrived(), answer!(0x1_4250_5a30, (),));
    prop_assert_eq!(it.was_interrupted(), answer!(0x1_4250_5ab0, (),));
    prop_assert_eq!(it.is_busy(), answer!(0x1_4250_5b10, (),));
    prop_assert_eq!(it.is_walking(), answer!(0x1_4250_5b70, (),));
    prop_assert_eq!(it.looks_at_goal(), answer!(0x1_4250_5e40, (),));

    let (mut place, mut way, mut number, mut mark) = (Aligned::default(), Aligned::default(), 0.0_f32, 0.0_f32);
    let is_there = answer!(0x1_4250_5cd0, (*mut Aligned, *mut f32), &mut place, &mut number);
    same_number!(it.current_goal().map(|(_, radius)| radius), is_there, number);
    if let Some((goal, _)) = it.current_goal() {
        assert_vectors!(goal, place);
    }
    let is_there = answer!(0x1_4250_6780, (*mut f32), &mut number);
    same_number!(it.goal_distance(), is_there, number);
    let is_there = answer!(0x1_4250_6830, (*mut f32), &mut number);
    same_number!(it.stop_distance(), is_there, number);
    let is_there = answer!(0x1_4250_68d0, (*mut Aligned, *mut f32), &mut place, &mut number);
    if let Some((stop, distance)) = it.stop_place() {
        prop_assert!(is_there);
        assert_vectors!(stop, place);
        assert_same!(distance, number);
    } else {
        prop_assert!(!is_there);
    }
    let to = choices.between(0.0, 5.0);
    if it.course().is_some_and(|course| to < course.path.points.len() as f32 - 1.0) {
        let is_there = answer!(0x1_4250_69b0, (f32, *mut f32), to, &mut number);
        same_number!(it.distance_to(to), is_there, number);
    }

    // Where they will be.
    let seconds = choices.between(0.0, 3.0);
    let is_there = answer!(0x1_4250_5f20, (f32, *mut Aligned), seconds, &mut place);
    let after = it.after_seconds(seconds, &now);
    prop_assert_eq!(after.is_some(), is_there);
    if let Some((position, direction)) = after {
        assert_vectors!(position, place);
        let is_there = answer!(0x1_4250_5ff0, (f32, *mut Aligned, *mut Aligned), seconds, &mut place, &mut way);
        prop_assert_eq!(direction.is_some(), is_there);
        if let Some(direction) = direction {
            assert_vectors!(direction, way);
        }
    }

    // The path as those see it who steer.
    let settings = &ours.settings.follow;
    let path = it.path(&now, settings);
    let is_there = answer!(0x1_4250_6c60, (*mut Aligned), &mut way);
    prop_assert_eq!(path.direction().is_some(), is_there);
    if let Some(direction) = path.direction() {
        assert_vectors!(direction, way);
    }
    let distance = choices.between(0.0, 400.0);
    let is_there =
        answer!(0x1_4250_6540, (f32, *mut Aligned, *mut Aligned, *mut f32), distance, &mut place, &mut way, &mut mark);
    prop_assert_eq!(path.after(distance).is_some(), is_there);
    if let Some(after) = path.after(distance) {
        assert_vectors!(after.position, place);
        assert_vectors!(after.direction, way);
    }
    let position = now.body.position + choices.vector(150.0);
    let is_there = answer!(
        0x1_4250_6640,
        (&Aligned, *mut f32, *mut Aligned, *mut Aligned),
        &position.into(),
        &mut mark,
        &mut place,
        &mut way
    );
    prop_assert_eq!(path.closest(position).is_some(), is_there);
    if let Some((closest, distance)) = path.closest(position) {
        assert_vectors!(closest.position, place);
        assert_vectors!(closest.direction, way);
        prop_assert!(answer!(0x1_4250_69b0, (f32, *mut f32), mark, &mut number));
        assert_same!(distance, number);
    }
    compare_way_after(distance, path, original, world)?;
    let turns = act(world, original.game, || {
        call!(
            original.game, 0x1_4250_6e80, (Address) -> u32, original.part(place::QUERY)
        )
    })
    .0;
    let wanted = [
        None,
        Some(TurnInPlace::BeforePath),
        Some(TurnInPlace::OnPath),
        Some(TurnInPlace::AfterPath),
        Some(TurnInPlace::WithoutPath),
    ];
    prop_assert_eq!(path.turn_in_place(), wanted[turns as usize]);

    // The points.
    let point = |address: Address| {
        (!address.is_null()).then(|| (address as usize - original.nodes as usize) / crate::solution::NODE)
    };
    let points = it.course().map_or(&[][..], |course| &course.path.points);
    let number_of = |point: &PathPoint| points.iter().position(|other| std::ptr::eq(point, other)).unwrap();
    let around = it.points_around().unwrap_or_default().map(|point| point.map(number_of));
    for (ours, address) in around.into_iter().zip([0x1_4250_6de0, 0x1_4250_6d40]) {
        // SAFETY: both functions take the follower's part that answers.
        let theirs = unsafe {
            original.game.function::<unsafe extern "win64" fn(Address) -> Address>(address)(original.part(place::QUERY))
        };
        prop_assert_eq!(ours, point(theirs));
    }
    let left = call!(original.game, 0x1_4250_6d10, (Address) -> i32, original.part(place::QUERY));
    prop_assert_eq!(it.points_left().map_or(-1, |left| left as i32), left);
    VISITED.take();
    let visitor = crate::solution::object(&[(1, visit as *const std::ffi::c_void)]);
    answer!(0x1_4250_6b10, (Address), visitor);
    let ahead: Vec<_> = it.ahead().map(|(number, _, distance)| (number, distance)).collect();
    let visited: Vec<_> = VISITED.take().into_iter().map(|(at, distance)| (point(at).unwrap(), distance)).collect();
    prop_assert_eq!(ahead, visited);

    // Whether they are still on it, and how fast they can go there.
    let mut answers = [u32::MAX; 4];
    act(world, original.game, || {
        call!(
            original.game,
            0x1_4250_56d0,
            (Address, Address, *mut [u32; 4]),
            original.part(place::PATH_MANAGER),
            memory(0x10),
            &mut answers
        )
    });
    prop_assert_eq!(it.needs_path(&now, &ours.settings), answers[0] != 0);
    let speed = |choices: &mut Choices| choices.between(0.0, 500.0);
    let (wanted, deceleration, goal) = (speed(choices), speed(choices) - 20.0, speed(choices));
    let turn = [choices.between(-3.0, 3.0), choices.between(0.0, 20.0), choices.between(-0.1, 6.0)];
    let is_there = answer!(
        0x1_4250_60d0,
        (f32, f32, f32, f32, f32, f32, *mut f32),
        wanted,
        turn[0],
        turn[1],
        deceleration,
        turn[2],
        goal,
        &mut number
    );
    same_number!(it.fastest_through_curves(wanted, turn, deceleration, goal, &now), is_there, number);

    // Whether another path may begin in any direction, which takes its start angle away.
    if let Some(task) = it.task() {
        let request = original.parts.task(task);
        const ANGLE: usize = 0x3b;
        put(request, ANGLE, 1u8);
        act(world, original.game, || {
            call!(original.game, 0x1_4250_5820, (Address, &Address), original.part(place::PATH_MANAGER), &request)
        });
        prop_assert_eq!(may_start_anywhere(task, now.body, Some(world.place)), get::<u8>(request, ANGLE) == 0);
    }
    let mut action = std::ptr::null_mut();
    let (mut at, mut location) = (0.0_f32, [0u32; 10]);
    let is_there =
        answer!(0x1_4250_6a20, (&mut Address, *mut f32, *mut [u32; 10]), &mut action, &mut at, &mut location);
    prop_assert_eq!(it.next_action().map(|(number, _)| number as f32), is_there.then_some(at));

    // The part of a walker that makes them slow enough.
    let input = memory(0xe0);
    let limits = Limits { acceleration: 0.0, deceleration, turn: Vec3::Z * turn[2], turn_acceleration: turn[1] };
    let mut step = Step { motion: Motion { direction: Vec3::ZERO, speed: wanted }, turn: Vec3::ZERO };
    put(input, 0x90, wanted);
    put(input, 0xac, true);
    put(input, 0xb0, goal);
    put(input, 0xcc, deceleration);
    put(input, 0xd8, turn[2]);
    put(input, 0xdc, turn[1]);
    act(world, original.game, || {
        call!(original.game, 0x1_4250_7a40, (Address, &Address), original.part(place::HANDLER), &input)
    });
    it.slow_for_curves(&mut step, &limits, &now, goal);
    assert_same!(step.motion.speed, get(input, 0x90));
    Ok(())
}

/// Fails if somebody would go elsewhere once they are at a place after a distance.
///
/// The game does this in the middle of choosing an animation, so this does the same as it does there.
fn compare_way_after(
    distance: f32,
    path: Walked<'_, u32>,
    original: &Original<'_>,
    world: &World,
) -> Result<(), TestCaseError> {
    let (game, query) = (original.game, original.part(place::QUERY));
    let [mut place, mut way] = [Aligned::default(); 2];
    let (mut mark, mut number) = (0.0_f32, 0.0_f32);
    let (is_there, _) = act(world, game, || {
        let is_close = call!(
            game, 0x1_4250_6640, (Address, &Aligned, *mut f32, *mut Aligned, *mut Aligned) -> bool,
            query, &world.body.position.into(), &mut mark, &mut place, &mut way
        );
        is_close
            && call!(
                game, 0x1_4249_df60, (Address, f32, f32, bool, *mut f32, *mut Aligned, f32) -> bool,
                get::<Address>(original.agent, place::COURSE), mark, distance, true, &mut number, &mut place, 1.0
            )
    });
    let ours = path.direction_after(distance);
    prop_assert_eq!(ours.is_some(), is_there);
    if let Some(ours) = ours {
        let data = memory(0x60);
        let parts = [place::TASK, place::COURSE].map(|offset| original.part(offset));
        let mut way = Aligned::default();
        act(world, game, || {
            call!(
                game, 0x1_4256_7850, (Address, Address, Address, Address, Address, &Aligned, f32, f32, f32) -> Address,
                data, parts[0], parts[1], original.parts.state, original.parts.registry, &place, number, 0.0, 0.0
            );
            call!(game, 0x1_4256_8cd0, (Address, *mut Aligned) -> bool, data, &mut way);
        });
        assert_vectors!(ours, way);
    }
    Ok(())
}

thread_local! {
    static VISITED: std::cell::RefCell<Vec<(Address, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Gets each point that is ahead.
unsafe extern "win64" fn visit(_: Address, point: Address, _: f32, distance: f32) -> bool {
    VISITED.with_borrow_mut(|visited| visited.push((point, distance)));
    true
}

/// Moves somebody about as they wish.
fn go_on(choices: &mut Choices, world: &mut World, steps: &Steps) {
    let (body, seconds) = (&mut world.body, world.seconds);
    if let Some(going) = steps.wish.going {
        let speed = (going.pace * 150.0).min(600.0);
        let way = f4_navigation::walk::angles::direction(going.direction) * speed * seconds;
        body.position += way + steps.drift;
        body.motion.speed = if choices.one_in(20) { choices.speed() } else { speed };
        body.motion.direction = Vec3::new(0.0, 0.0, if choices.one_in(20) { choices.angle() } else { 0.0 });
        body.angles.z = match choices.0.below(12) {
            0 => choices.angle(),
            1..=3 => match steps.wish.look {
                Some(Look::At(angles)) => angles.z,
                _ => going.direction.z,
            },
            _ => body.angles.z + choices.between(-0.1, 0.1),
        };
    }
    if choices.one_in(3) {
        body.position += choices.vector(6.0);
    }
    if choices.one_in(60) {
        body.position += choices.vector(300.0);
    }
    if body.medium == Medium::Ground && choices.one_in(2) {
        body.angles = body.angles.with_x(0.0).with_y(0.0);
    }
    world.change(choices);
}

/// Fails if both followers are not in the same state, or did different things.
fn compare(
    ours: &Follower<u32>,
    original: &Original<'_>,
    [our_world, their_world]: [&World; 2],
) -> Result<(), TestCaseError> {
    prop_assert_eq!(ours.stage() as u32, original.stage(), "{:?}", ours.stage());
    let agent = original.agent;
    assert_same!(ours.spot().mark, get(agent, place::MARK));
    if ours.course().is_some_and(|course| !course.path.points.is_empty()) {
        assert_vectors!(ours.spot().position, get::<Aligned>(agent, place::POINT));
    }
    if let (Some(ours), Some(theirs)) = (&our_world.band, &their_world.band) {
        assert_same_deeds(&ours.did, &theirs.did)?;
    }
    original.clear_unused();
    let mut tape = Tape::default();
    ours.clone().visit(&mut tape);
    let theirs = saves::save(original.game, 0x1_4250_7150, agent);
    saves::compare_followers(&tape, &theirs)?;
    let (ours, theirs) = (&our_world.scenery.asked, &their_world.scenery.asked);
    prop_assert_eq!(ours, theirs);
    Ok(())
}

proptest! {
    #![proptest_config(cases(1_500, 40_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn walks_along_paths_are_the_same(seed: u32, settings_seed in prop_oneof![3 => Just(0u32), 1 => any::<u32>()]) {
        walk(seed, settings_seed, None)?;
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn walks_have_all_stages() {
    for seed in 0..1_500 {
        walk(seed, 0, None).unwrap();
    }
    let seen = SEEN.each_ref().map(|count| count.load(std::sync::atomic::Ordering::Relaxed));
    println!("{seen:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn walks_in_cells_are_the_same() {
    let paths = if is_full_run() { paths(700, 30) } else { paths(20, 10) };
    for (seed, path) in (0..).zip(&paths) {
        walk(seed, 0, Some(path)).unwrap();
    }
    println!("{} paths with {} points", paths.len(), paths.iter().map(|path| path.points.len()).sum::<usize>());
    assert!(paths.len() > 50, "{}", paths.len());
}
