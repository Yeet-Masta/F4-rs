//! Walks along paths, step by step.

use std::sync::atomic::{AtomicU32, Ordering};

use f4_core::{
    maths::{AngleOrder, rotation::from_angles},
    random::Random,
};
use f4_forms::{Link, form::FormId, navmesh::Place};
use f4_navigation::{
    Action, Destination, Facing, Outcome, Path, PathPoint, Stop,
    follow::{
        Course, Look, Manner, Settings, Surroundings, Task,
        facing::FaceTarget,
        track::{Nearness, Track},
        walker::{Follower, Stage, Steps, Stopped},
    },
    walk::{
        Ahead, Medium,
        angles::{direction, heading},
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
    answers, cases,
    cells::paths,
    is_full_run,
    original::{Aligned, Choices, assert_vectors, call},
    saves::{self, Tape},
    solution::{Address, MANY_USERS, any_points, forget_memory, get, memory, put},
    stage::{Corrected, candidate},
    world::{Did, Parts, World, act, end_animation, is_close, mesh, vector},
};

/// The places of a `MovementAgentPathFollowerStandard`.
pub mod place {
    pub const PLANNER: usize = 0x18;
    pub const PATH_MANAGER: usize = 0x20;
    pub const QUERY: usize = 0x28;
    pub const SET: usize = 0x30;
    pub const ANIMATION_RESULT: usize = 0x38;
    pub const HANDLER: usize = 0x40;
    pub const TURN: usize = 0x70;
    pub const NUDGE: usize = 0x48;
    pub const POINT: usize = 0x180;
    pub const MARK: usize = 0x190;
    pub const REGISTRY: usize = 0x198;
    pub const STAGE: usize = 0x1a8;
    pub const TASK: usize = 0x1b0;
    pub const COURSE: usize = 0x1b8;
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

    /// Takes part in moving somebody from now on.
    fn enter(&self, world: &World, is_held: bool) -> World {
        let tape = Tape::of_whole(u32::from(is_held));
        act(world, self.game, || saves::load(self.game, 0x1_4250_4810, self.agent, &tape)).1
    }

    /// How far it wants somebody to be moved beside their walk.
    fn drift(&self) -> Vec3 {
        let mut both = [[0.0; 3]; 2];
        let unused = std::ptr::null_mut();
        call!(
            self.game,
            0x1_4250_59e0,
            (Address, Address, &mut [[f32; 3]; 2]),
            self.part(place::NUDGE),
            unused,
            &mut both
        );
        both[0].into()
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
            );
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
            );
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
    let last_way = points[points.len() - 1].tangent;
    let space = Place::Cell(Some(Link::new(FormId(1))));
    let far = if choices.one_in(3) { choices.vector(200.0) } else { Vec3::ZERO };
    let goal = Destination {
        radius: [35.0, 5.0, 120.0, 400.0][choices.0.below(4) as usize],
        height_difference: [180.0, 180.0, 30.0][choices.0.below(3) as usize],
        facing: match choices.0.below(3) {
            // Many nearly look where the path leads, which is as good as doing so up to 15 degrees.
            0 if choices.one_in(3) => Some(Facing::Heading(heading(last_way) + choices.between(-0.5, 0.5))),
            0 if choices.one_in(2) => Some(Facing::Heading(heading(last_way) + choices.between(0.23, 0.29))),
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

/// Whether the last bits decide which animation leads onto the path.
///
/// The place of the path that is closest to the end of each counts. Where a path goes back over itself, one place has two
/// marks, and the game has another formula for the sines with which it finds the ends.
fn is_undecided(ours: &Follower<u32>, world: &World) -> bool {
    let Some(course) = ours.course() else { return false };
    let (track, body) = (Track::new(&course.path.points), &world.body);
    let rotation = from_angles(AngleOrder::Zxy, body.angles);
    let nearness = if body.medium == Medium::Ground { Nearness::Level } else { Nearness::Straight };
    let deeds = world.band.iter().flat_map(|band| &band.did);
    let mut ways = deeds.flat_map(|did| if let Did::AskedStart(_, ways) = did { &ways[..] } else { &[] });
    ways.any(|way| {
        /// How far a place moves, and how far its mark may move then.
        const SHIFT: f32 = 1e-4;
        const STEADY: f32 = 0.01;
        let end = rotation * *way + body.position;
        let marks = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::NEG_X, Vec3::NEG_Y]
            .map(|shift| track.closest(end + shift * SHIFT, 0.0, nearness).mark);
        marks.iter().any(|mark| (mark - marks[0]).abs() > STEADY)
    })
}

/// Fails if the game and we did different things with animations.
pub fn assert_same_deeds(ours: &[Did], theirs: &[Did]) -> Result<(), TestCaseError> {
    prop_assert_eq!(ours.len(), theirs.len(), "{:?} here, {:?} in the game", ours, theirs);
    for deeds in ours.iter().zip(theirs) {
        match deeds {
            (Did::AskedStart(ours, _), Did::AskedStart(theirs, _))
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
static SEEN: [AtomicU32; 18] = [const { AtomicU32::new(0) }; 18];
/// How many walks there were, and how many of them ended because [`is_undecided`].
static WALKS: AtomicU32 = AtomicU32::new(0);
static UNDECIDED: AtomicU32 = AtomicU32::new(0);

fn walk(seed: u32, settings_seed: u32, real_path: Option<&Path>) -> Result<(), TestCaseError> {
    WALKS.fetch_add(1, Ordering::Relaxed);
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
    if choices.one_in(5) {
        // They aim at something all the time.
        world.target = Some(FaceTarget::heading(choices.angle(), 0.1));
        world.body.must_face = true;
    }
    let mut original = Original::new(&game, &parts);
    let mut ours = Ours { follower: Follower::default(), settings };
    let is_held = choices.one_in(6);
    original.enter(&world, is_held);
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
        SEEN[stage as usize].fetch_add(1, Ordering::Relaxed);
        let result = (|| {
            compare(&ours.follower, &original, [&our_after, &after])?;
            assert_same_wish(&steps, theirs)?;
            prop_assert!(is_close(steps.drift, original.drift(), 0.0));
            let events = parts.events(&after.sent, &course.path.points, original.nodes);
            prop_assert_eq!(&steps.events, &events);
            Ok(())
        })();
        if let Err(error) = result {
            if is_undecided(&ours.follower, &our_after) {
                UNDECIDED.fetch_add(1, Ordering::Relaxed);
                break;
            }
            return Err(TestCaseError::fail(format!(
                "step {step}, {stage:?}: {error}\n{world:?}\n{:?}",
                ours.follower
            )));
        }
        if matches!(stage, Stage::Rests | Stage::Interrupted | Stage::Arrived) && choices.one_in(4) {
            break;
        }

        answers::compare(&mut choices, &ours.follower, &ours.settings, &original, &world)?;
        if choices.one_in(40) {
            (ours.follower, original) = reload(&mut choices, &ours, &original, &mut world)?;
        }
        let plays = matches!(ours.follower.stage(), Stage::PlaysStart | Stage::PlaysEnd);
        if choices.one_in(if plays { 12 } else { 80 }) {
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
    let (our_world, their_world) = match choices.0.below(7) {
        6 => {
            let is_held = choices.one_in(2);
            let after = original.enter(world, is_held);
            (ours.act(world, |it, _, around| it.enter(is_held, around.animations.as_deref_mut())).1, after)
        }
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

/// Moves somebody about as they wish.
fn go_on(choices: &mut Choices, world: &mut World, steps: &Steps) {
    let (body, seconds) = (&mut world.body, world.seconds);
    if let Some(going) = steps.wish.going {
        let speed = (going.pace * 150.0).min(600.0);
        let way = direction(going.direction) * speed * seconds;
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
    let seen = SEEN.each_ref().map(|count| count.load(Ordering::Relaxed));
    let [walks, undecided] = [&WALKS, &UNDECIDED].map(|count| count.load(Ordering::Relaxed));
    println!("{seen:?}, {undecided} of {walks} undecided");
    assert!(undecided * 200 <= walks, "{undecided} of {walks}");
    // Nobody is still at the first stage when a frame ends.
    let never = [Stage::Begins as usize, 5];
    assert!(seen.iter().enumerate().all(|(stage, count)| (*count == 0) == never.contains(&stage)), "{seen:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn walks_in_cells_are_the_same() {
    let paths = if is_full_run() { paths(300, 20) } else { paths(20, 10) };
    for (seed, path) in (0..).zip(&paths) {
        if let Err(error) = walk(seed, 0, Some(path)) {
            panic!("path {seed}: {error}");
        }
    }
    println!("{} paths with {} points", paths.len(), paths.iter().map(|path| path.points.len()).sum::<usize>());
    assert!(paths.len() > 50, "{}", paths.len());
}
