//! What flies, what does at once what is planned, and what is remembered of a plan.

use std::{f32::consts::PI, ffi::c_void};

use f4_core::{
    maths::{AngleOrder, rotation::from_angles},
    random::Random,
};
use f4_navigation::walk::{
    Body, Plan, Step,
    angles::{self, wrapped},
    flight::{Flight, FlightSettings, Planned, follow, turn},
};
use f4_oracle::{
    assert_same,
    game::{Game, game},
};
use glam::{Quat, Vec3};
use proptest::prelude::*;

use super::{
    original::{Aligned, Choices, assert_vectors, call, many},
    saves,
    stage::{Address, Parts, Stage, act, memory, put},
    steering::{Moved, body, plan_of_game},
};

/// Lets one of the game's agents make a step, after those before it have made `step`.
fn step_of_game(game: &Game, function: usize, agent: Address, plan: &Plan, step: Step) -> Moved {
    type Update = unsafe extern "win64" fn(Address, *const [*const c_void; 2]);
    let mut moved = Moved::from(step);
    let data = [plan_of_game(plan).cast_const(), (&raw mut moved).cast()];
    // SAFETY: all these functions take the part of an agent that handles steps, and the same data.
    unsafe { game.function::<Update>(function)(agent.byte_add(0x18), &data) };
    moved
}

fn agent(parts: &Parts) -> Address {
    let agent = memory(0x90);
    put(agent, 0x10, parts.state);
    agent
}

fn plan(choices: &mut Choices) -> Plan {
    Plan {
        motion: choices.motion(),
        facing: choices.angles(),
        seconds: if choices.one_in(20) { 0.0 } else { choices.seconds() },
        ..Plan::default()
    }
}

mod answers {
    use std::cell::Cell;

    use super::*;

    thread_local! {
        pub static FLIGHT: Cell<Flight> = Cell::default();
    }

    pub unsafe extern "win64" fn gain(_: Address) -> f32 {
        FLIGHT.get().gain
    }

    pub unsafe extern "win64" fn hovers(_: Address) -> bool {
        FLIGHT.get().hovers
    }
}

proptest! {
    #![proptest_config(many(20_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn what_flies_turns_in_the_same_way(seed: u32, settings_seed in prop_oneof![3 => Just(0u32), 1 => any::<u32>()]) {
        /// Rotations come from another formula for sines in the game, and steep ones have no exact heading.
        const TOLERANCE: f32 = 3e-4;
        let mut game = game();
        let settings: FlightSettings = game.settings(settings_seed);
        let mut parts = Parts::new(&mut game);
        parts.add_to_state(20, answers::gain as *const c_void);
        parts.add_to_state(32, answers::hovers as *const c_void);
        let mut choices = Choices(Random::new(seed));
        let (body, mut plan) = (body(&mut choices), plan(&mut choices));
        // Angles of a rotation are not clear if it looks straight up or down.
        plan.facing.x *= 0.9;
        let [now, wanted] = [body.angles, plan.facing].map(|angles| Quat::from_mat3(&from_angles(AngleOrder::Zxy, angles)));
        // Rounding decides to which side somebody turns around.
        let half_turn = (plan.facing - body.angles).to_array().map(|turn| (wrapped(turn).abs() - PI).abs() < 1e-3);
        prop_assume!(now.dot(wanted).abs() > 1e-5 && half_turn == [false; 3]);
        let flight = Flight { gain: choices.between(0.0, 1.0), hovers: choices.one_in(3) };
        answers::FLIGHT.set(flight);
        let so_far = Step { motion: choices.motion(), turn: choices.vector(1.0) };
        let stage = Stage::new(body, seed);
        let (theirs, ..) = act(&stage, || step_of_game(&game, 0x1_4254_7090, agent(&parts), &plan, so_far));
        prop_assert!(Parts::is_complete());
        let (ours, theirs) = (turn(&plan, &body, flight, &settings), Vec3::from(theirs.turn));
        let [ours, theirs] = [ours, theirs].map(|turn| turn * plan.seconds);
        prop_assert!(ours.abs_diff_eq(theirs, TOLERANCE * (1.0 + ours.length())), "{ours} here, {theirs} in the game");
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn plans_are_followed_in_the_same_way(seed: u32) {
        const TOLERANCE: f32 = 1e-3;
        let mut game = game();
        let parts = Parts::new(&mut game);
        let mut choices = Choices(Random::new(seed));
        let (body, mut plan) = (body(&mut choices), plan(&mut choices));
        plan.seconds = choices.seconds();
        let stage = Stage::new(body, seed);
        let step = |function: usize| {
            act(&stage, || step_of_game(&game, function, agent(&parts), &plan, Step::default())).0
        };
        let [speed, angle, direction] = [0x1_4254_7b50, 0x1_4254_8050, 0x1_4254_85b0].map(step);
        let ours = follow(&plan, &body);
        assert_same!(ours.motion.speed, speed.speed);
        assert_vectors!(ours.turn, angle.turn);
        // The same direction can have different angles.
        let [ours, theirs] = [ours.motion.direction, direction.direction.into()]
            .map(angles::direction);
        prop_assert!(ours.abs_diff_eq(theirs, TOLERANCE), "{ours} here, {theirs} in the game");
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn plans_are_remembered_in_the_same_way(seed: u32) {
        let mut game = game();
        let parts = Parts::new(&mut game);
        let mut choices = Choices(Random::new(seed));
        let (before, plan) = (body(&mut choices), plan(&mut choices));
        let agent = agent(&parts);
        act(&Stage::new(before, seed), || step_of_game(&game, 0x1_4255_0ba0, agent, &plan, Step::default()));
        let mut planned = Planned::new(&plan, &before);

        // Somebody asks later, when the body has moved.
        let now: Body = body(&mut choices);
        // SAFETY: the part of the agent that answers questions.
        let query = unsafe { agent.byte_add(0x20) };
        let (mut direction, mut angle) = (Aligned::default(), Aligned::default());
        let (speed, ..) = act(&Stage::new(now, seed), || {
            call!(game, 0x1_4255_0c80, (Address, *mut Aligned), query, &mut direction);
            call!(game, 0x1_4255_0cd0, (Address, *mut Aligned), query, &mut angle);
            call!(game, 0x1_4255_0c70, (Address) -> f32, query)
        });
        assert_same!(planned.speed(), speed);
        assert_vectors!(planned.direction(&now), direction);
        assert_vectors!(planned.turn(&now), angle);

        let saves = saves::Original::new(&game, [0x1_4255_0d40, 0x1_4255_0dd0], agent);
        let shape = saves::Shape { highest: &[], flags: None, zeros: 0..0 };
        saves::compare(&mut planned, &saves, &mut choices, &shape)?;
    }
}
