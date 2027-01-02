//! Flights along paths, step by step.

use f4_core::random::Random;
use f4_navigation::{
    Destination, Facing, Path, Stop,
    follow::{
        Event, Look,
        arc::Arc,
        facing::FacingSettings,
        flyer::{FlySettings, FlyStage, Flyer},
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
    original::{Choices, assert_vectors, call},
    saves::{self, Tape},
    solution::{Address, MANY_USERS, any_points, forget_memory, get, memory, put},
    walker::any_task,
    world::{Cells, Parts, World, act, any_target, is_close, place_of, target_of_game, vector},
};

/// The places of a `MovementAgentPathFollowerFlight`.
mod place {
    pub const PLANNER: usize = 0x28;
    pub const PATH_MANAGER: usize = 0x30;
    pub const HANDLER: usize = 0x38;
    pub const QUERY: usize = 0x40;
    pub const STAGE: usize = 0x50;
    pub const REGISTRY: usize = 0xb0;
    pub const TARGET: usize = 0xc0;
}

struct Original<'a> {
    game: &'a Game,
    agent: Address,
}

impl<'a> Original<'a> {
    fn new(game: &'a Game, parts: &Parts) -> Self {
        let agent = memory(0xe0);
        call!(game, 0x1_4253_fb90, (Address) -> Address, agent);
        put(agent, 8, MANY_USERS);
        put(agent, 0x10, parts.state);
        put(agent, place::REGISTRY, parts.registry);
        Self { game, agent }
    }

    /// Saves both, and reads what they have written.
    fn reload(&self, ours: &Flyer, parts: &Parts) -> Result<(Flyer, Self), TestCaseError> {
        saves::clear_target(self.part(place::TARGET));
        let theirs = saves::save(self.game, 0x1_4254_0e80, self.agent);
        let mut tape = Tape::default();
        ours.clone().visit(&mut tape);
        prop_assert_eq!(&tape.values, &theirs.values);
        let loaded = Self::new(self.game, parts);
        saves::load(self.game, 0x1_4254_0f30, loaded.agent, &theirs);
        let (mut flyer, mut rewound) = (Flyer::default(), tape.rewound());
        flyer.visit(&mut rewound);
        prop_assert!(rewound.is_over());
        Ok((flyer, loaded))
    }

    fn part(&self, offset: usize) -> Address {
        // SAFETY: a part of the agent.
        unsafe { self.agent.byte_add(offset) }
    }

    /// Calls a function that gives a place, and perhaps a direction.
    fn after(&self, seconds: f32, world: &World) -> Option<(Vec3, Option<Vec3>)> {
        let mut place = [[0.0_f32; 3]; 2];
        let (is_there, _) = act(world, self.game, || {
            call!(
                self.game, 0x1_4254_0a00, (Address, f32, *mut [f32; 3]) -> bool, self.part(place::QUERY), seconds, &mut place[0]
            )
        });
        let (has_way, _) = act(world, self.game, || {
            let [position, way] = &mut place;
            call!(
                self.game, 0x1_4254_0b00, (Address, f32, *mut [f32; 3], *mut [f32; 3]) -> bool,
                self.part(place::QUERY), seconds, position, way
            )
        });
        is_there.then(|| (place[0].into(), has_way.then(|| place[1].into())))
    }
}

fn fly(seed: u32, settings_seed: u32, real_path: Option<&Path>) -> Result<(), TestCaseError> {
    forget_memory();
    let mut game = game();
    let settings: FlySettings = game.settings(settings_seed);
    let facing: FacingSettings = game.settings(settings_seed);
    let parts = Parts::new(&mut game);
    let _cells = Cells::new(&game);
    let mut choices = Choices(Random::new(seed));
    let points = real_path.map_or_else(|| any_points(&mut choices, 20), |path| path.points.clone());
    let near = points[0].position + choices.vector(40.0);
    let (mut task, mut course) = any_task(&mut choices, points);
    let stop = course.path.stops[0];
    course.path.stops = course.path.points.iter().step_by(2).map(|at| Stop { position: at.position, ..stop }).collect();
    let points = &course.path.points;
    let goal = match choices.0.below(6) {
        0 => points[choices.0.below(points.len() as u32) as usize].position,
        1 => task.start,
        2 => points[0].position + choices.vector(300.0),
        _ => points[points.len() - 1].position,
    };
    task.goal = Destination { position: goal, ..task.goal };
    if choices.one_in(3) {
        task.goal.facing = Some(Facing::Heading(choices.angle()));
    }
    let mut world = World::new(&mut choices, seed, near);
    (world.flies, world.gait) = (true, 4);
    world.body.angles = choices.angles();

    let mut original = Original::new(&game, &parts);
    let mut ours = Flyer::default();

    let mut target = choices.one_in(4).then(|| any_target(&mut choices, goal));
    let request = (parts.task(&task), parts.course(&game, &course));
    call!(
        game,
        0x1_4254_0250,
        (Address, &Address, &Address),
        original.part(place::PATH_MANAGER),
        &request.0,
        &request.1
    );
    ours.set_path(task, course.clone());

    for step in 0..250 {
        if choices.one_in(60) {
            target = (!choices.one_in(2)).then(|| any_target(&mut choices, goal));
        }
        put(original.agent, place::TARGET, target_of_game(target.as_ref()));
        ours.look_at(target);
        let wish = memory(0x90);

        if choices.one_in(40) {
            // Nobody sees it for a while.
            let seconds = [world.seconds * 10.0, 0.0, 0.0, 0.0];
            let ((), after) = act(&world, &game, || {
                call!(game, 0x1_4254_0230, (Address, &[f32; 4]), original.part(place::PLANNER), &seconds)
            });
            let event = ours.jump_ahead(&world.body, seconds[0]);
            prop_assert_eq!(event.is_some(), after.warps.len() == 1);
            if let (Some(Event::Warps(warp)), [(position, cell, angles)]) = (event, after.warps.as_slice()) {
                assert_vectors!(warp.position, position.to_array());
                assert_vectors!(warp.angles, angles.to_array());
                prop_assert_eq!(warp.place, place_of(*cell));
                (world.body.position, world.body.angles) = (warp.position, warp.angles);
            }
        }

        let ((), _) = act(&world, &game, || {
            call!(
                game,
                0x1_4254_01c0,
                (Address, &[f32; 4], Address),
                original.part(place::PLANNER),
                &[world.seconds, 0.0, 0.0, 0.0],
                wish
            )
        });
        let before = ours.clone();
        let our_wish = ours.next(&world.now(), world.max_angles, &settings, &facing);
        let fails = |error: TestCaseError| TestCaseError::fail(format!("step {step}: {error}\n{before:?}\n{world:?}"));
        prop_assert_eq!(ours.stage() as u32, get::<u32>(original.agent, place::STAGE), "step {} {:?}", step, before);
        prop_assert_eq!(our_wish.going.is_some(), get::<f32>(wish, 0) > 0.0);
        if let Some(going) = our_wish.going {
            (|| {
                // Something that hovers goes where its body points, and the game has other sines for that.
                let is_from_body = world.body.motion.speed == 0.0 || points.len() < 2 || ours.course().is_none();
                let tolerance = if is_from_body { 1e-5 } else { 0.0 };
                let theirs = vector(wish, 0x10);
                let off = f4_navigation::walk::angles::all_wrapped(going.direction - theirs);
                let off = if is_from_body { off } else { going.direction - theirs };
                prop_assert!(is_close(off, Vec3::ZERO, tolerance), "{} {}", going.direction, theirs);
                assert_same!(going.pace, get(wish, 0x20));
                Ok(())
            })()
            .map_err(fails)?;
        }
        if let Some(Look::At(angles)) = our_wish.look {
            let theirs = Vec3::from(get::<[f32; 3]>(wish, 0x34));
            prop_assert!(is_close(angles, theirs, 1e-5), "step {}: {} here, {} in the game", step, angles, theirs);
        }

        // How fast it is.
        let input = memory(0xd0);
        put(input, 0xc4, world.seconds);
        let output = memory(0x40);
        act(&world, &game, || {
            call!(game, 0x1_4254_0550, (Address, &[Address; 2]), original.part(place::HANDLER), &[input, output])
        });
        let speed = ours.speed(&world.now(), &settings);
        assert_same!(speed, get(output, 0x20));

        // What others ask.
        let seconds = choices.between(0.0, 2.0);
        let (our_place, their_place) = (ours.after_seconds(seconds, &world.now()), original.after(seconds, &world));
        prop_assert_eq!(our_place.is_some(), their_place.is_some());
        if let (Some(ours), Some(theirs)) = (our_place, their_place) {
            assert_vectors!(ours.0, theirs.0.to_array());
            prop_assert_eq!(ours.1.is_some(), theirs.1.is_some());
            if let (Some(ours), Some(theirs)) = (ours.1, theirs.1) {
                assert_vectors!(ours, theirs.to_array());
            }
        }
        let query = original.part(place::QUERY);
        let number = call!(game, 0x1_4254_0c70, (Address) -> u32, query);
        prop_assert_eq!(ours.last_point() as u32, number);
        let mut distance = 0.0;
        let is_busy = call!(game, 0x1_4254_0c30, (Address, *mut f32) -> bool, query, &mut distance);
        prop_assert_eq!(ours.goal_distance(), is_busy.then_some(distance));
        prop_assert_eq!(ours.has_arrived(), call!(game, 0x1_4254_07f0, (Address) -> bool, query));
        prop_assert_eq!(ours.is_busy(), call!(game, 0x1_4254_0860, (Address) -> bool, query));
        prop_assert_eq!(ours.is_flying(), call!(game, 0x1_4254_08b0, (Address) -> bool, query));
        if ours.stage() == FlyStage::Arrived && choices.one_in(3) {
            break;
        }

        if choices.one_in(40) {
            (ours, original) = original.reload(&ours, &parts)?;
        }

        let body = &mut world.body;
        if let Some(going) = our_wish.going {
            // Some settings make it slower than 0. The original looks for what is before the arc then, and crashes.
            body.motion.speed = if choices.one_in(3) { speed.max(0.0) } else { choices.speed() };
            let way = f4_navigation::walk::angles::direction(going.direction);
            body.position += way * body.motion.speed * world.seconds;
        }
        if let Some(Look::At(angles)) = our_wish.look
            && choices.one_in(3)
        {
            body.angles = angles;
        }
        if choices.one_in(100) {
            body.position = goal;
        }
        world.change(&mut choices);
        if choices.one_in(200) {
            call!(game, 0x1_4254_0450, (Address), original.part(place::PATH_MANAGER));
            ours.clear_path();
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(cases(400, 20_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn flights_are_the_same(seed: u32, settings_seed in prop_oneof![3 => Just(0u32), 1 => any::<u32>()]) {
        fly(seed, settings_seed, None)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn arcs_are_the_same(seed: u32) {
        forget_memory();
        let game = game();
        let mut choices = Choices(Random::new(seed));
        let count = choices.0.below(Arc::MOST_POINTS as u32) as usize + 1;
        let points: Vec<Vec3> = (0..count).map(|_| choices.vector(300.0)).collect();
        let samples = [1, 2, 7, 100][choices.0.below(4) as usize];
        // `BSBezierCurve`, and a `BSTArray` with the points.
        let (theirs, source) = (memory(0x30), memory(0x20));
        call!(game, 0x1_41cf_7a60, (Address) -> Address, theirs);
        let copied = memory(points.len() * 12);
        for (number, point) in points.iter().enumerate() {
            put(copied, number * 12, point.to_array());
        }
        put(source, 8, copied);
        put(source, 0x10, count as u32);
        put(source, 0x18, count as u32);
        call!(game, 0x1_41cf_7ae0, (Address, Address, u32), theirs, source, samples);
        let ours = Arc::new(points, samples as usize);
        assert_same!(ours.length(), call!(game, 0x1_41cf_7ea0, (Address) -> f32, theirs));
        // With one sample, the original looks for the one before it, and crashes.
        for _ in 0..if samples == 1 { 0 } else { 8 } {
            let distance = if choices.one_in(8) { 0.0 } else { choices.between(0.0, ours.length() * 1.1) };
            let mut place = [0.0_f32; 3];
            call!(game, 0x1_41cf_7c40, (Address, f32, *mut [f32; 3]), theirs, distance, &mut place);
            assert_vectors!(ours.position(distance).unwrap(), place);
            call!(game, 0x1_41cf_7e00, (Address, f32, *mut [f32; 3]), theirs, distance, &mut place);
            assert_vectors!(ours.way(distance).unwrap(), place);
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn flights_in_cells_are_the_same() {
    let paths = if is_full_run() { paths(200, 20) } else { paths(20, 5) };
    for (seed, path) in (0..).zip(&paths) {
        fly(seed, 0, Some(path)).unwrap();
    }
    assert!(paths.len() > 20, "{}", paths.len());
}
