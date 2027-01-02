//! What is added to animations, and how the first one of a path is chosen.

use std::ffi::c_void;

use f4_core::random::Random;
use f4_forms::movement::Speeds;
use f4_navigation::walk::{
    Ahead, Body, Motion, Plan,
    choice::{Candidate, ChoiceSettings, Path, Start, path_start},
    correction::{Approach, Correction, CorrectionSettings, Course, Glide, Goal, Nudge, Rest},
    saved::Saved,
    transitions::{Purpose, Request, Wanted},
};
use f4_oracle::{assert_same, game::game};
use glam::Vec3;
use proptest::prelude::*;

use super::{
    original::{Choices, assert_vectors, call, many},
    saves,
    stage::{Address, Corrected, Event, Idle, Parts, Stage, act, candidate, memory, object, put},
    steering::{assert_same_correction, assert_same_events, path, plan_of_game},
};

/// `MovementCorrectionData`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CourseOfGame {
    vectors: [Vec3; 8],
    windows: [[f32; 2]; 2],
    duration: f32,
}

const _: () = assert!(size_of::<CourseOfGame>() == 0x74);

impl From<&Course> for CourseOfGame {
    fn from(course: &Course) -> Self {
        Self {
            vectors: [
                course.position,
                course.angles,
                course.translation,
                course.rotation,
                course.start_velocity,
                course.end_velocity,
                course.start_turn,
                course.end_turn,
            ],
            windows: [course.window, course.turn_window].map(|window| [window.start, window.end]),
            duration: course.duration,
        }
    }
}

fn body(choices: &mut Choices) -> Body {
    let position = choices.vector(200.0);
    let turn = choices.vector(2.0);
    Body { position, angles: choices.angles(), motion: choices.motion(), turn, ..Body::default() }
}

fn correction(choices: &mut Choices, body: &Body) -> Correction {
    let request = Request {
        purpose: Purpose::Transition,
        velocity: body.motion.velocity(),
        turn: body.turn,
        wanted: Wanted { turned_by: choices.angles(), velocity: choices.vector(300.0), ..Wanted::default() },
        speeds: Speeds::default(),
        is_quick_turn: false,
        is_corrected: true,
    };
    let mut movement = candidate(choices, &request, 0).movement;
    if choices.one_in(6) {
        // Nothing can be corrected.
        movement.window.end = movement.window.start;
    }
    if choices.one_in(6) {
        movement.turn_window.end = movement.turn_window.start;
    }
    if choices.one_in(2) {
        let rotation = choices.angles();
        return Correction::By { translation: choices.vector(50.0), rotation, movement };
    }
    let near_end = choices.one_in(2);
    let goal = Goal {
        position: body.position + choices.vector(200.0),
        angles: choices.angles(),
        velocity: if near_end { movement.end_velocity } else { choices.vector(300.0) },
        turn: choices.vector(2.0),
    };
    Correction::ToGoal { goal, keeps_facing: choices.one_in(2), movement }
}

/// What the game's stand-ins answer about the rest of an animation, and about what somebody has to look at.
mod answers {
    use std::cell::Cell;

    use super::*;

    thread_local! {
        pub static REST: Cell<Rest> = Cell::default();
        pub static FACING: Cell<Vec3> = Cell::default();
        pub static SECONDS: Cell<f32> = Cell::default();
    }

    pub unsafe extern "win64" fn rest(_: Address, seconds: f32, translation: *mut Vec3, rotation: *mut Vec3) {
        SECONDS.set(seconds);
        let rest = REST.get();
        // SAFETY: the game passes places for two vectors.
        unsafe {
            translation.write(rest.translation);
            rotation.write(rest.rotation);
        }
    }

    pub unsafe extern "win64" fn nothing(object: Address) -> Address {
        object
    }

    pub unsafe extern "win64" fn no(_: Address) -> bool {
        false
    }

    pub unsafe extern "win64" fn facing(_: Address, _: Address, angles: *mut Vec3) {
        // SAFETY: as above.
        unsafe { angles.write(FACING.get()) };
    }
}

proptest! {
    #![proptest_config(many(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn animations_are_corrected_in_the_same_way(seed: u32, settings_seed in prop_oneof![3 => Just(0u32), 1 => any::<u32>()]) {
        /// Rotations come from another formula for sines in the game.
        const TOLERANCE: f32 = 2e-3;
        let mut game = game();
        let settings: CorrectionSettings = game.settings(settings_seed);
        let mut parts = Parts::new(&mut game);
        parts.set_part(0x1_4659_46a8, Some(object(&[(2, answers::rest as *const c_void)])));
        let facing = [(1, answers::nothing as *const c_void), (2, answers::no as *const c_void)];
        parts.set_part(0x1_4659_4890, Some(object(&facing)));
        // SAFETY: the stand-in has the same signature, and nothing else here needs the original.
        unsafe { game.replace(0x1_4253_46d0, answers::facing as *const c_void) };

        let mut choices = Choices(Random::new(seed));
        let mut stage = Stage::new(body(&mut choices), seed);
        let correction = correction(&mut choices, &stage.body);

        // What has to be added.
        let corrected = Corrected::from(&correction);
        let mut theirs = CourseOfGame::default();
        let (is_known, ..) = act(&stage, || call!(
            game, 0x1_4253_7140, (&Corrected, Address, *mut CourseOfGame) -> bool,
            &corrected, parts.state, &mut theirs
        ));
        prop_assert!(is_known);
        let course = correction.course(&stage.body, &settings);
        let ours = CourseOfGame::from(&course);
        prop_assert_eq!((ours.windows, ours.duration), (theirs.windows, theirs.duration));
        for (place, (ours, theirs)) in ours.vectors.into_iter().zip(theirs.vectors).enumerate() {
            prop_assert!(ours.abs_diff_eq(theirs, TOLERANCE), "vector {place}: {ours} here, {theirs} in the game");
        }

        // From here on, both have the same course.
        let glider = memory(0xa0);
        put(glider, 0x10, parts.state);
        call!(game, 0x1_424f_8150, (Address), glider);
        // SAFETY: the parts of an agent, which has all of them.
        let part = |agent: Address, offset: usize| unsafe { agent.byte_add(offset) };
        call!(game, 0x1_424f_89c0, (Address, &CourseOfGame), part(glider, 0x20), &ours);
        let mut glide = Glide::new(&course);
        let keeps_facing = choices.one_in(3);
        let approacher = memory(0xa0);
        put(approacher, 0x10, parts.state);
        put(approacher, 0x98, parts.registry);
        act(&stage, || call!(game, 0x1_4255_02d0, (Address, &CourseOfGame), part(approacher, 0x20), &ours));
        put(approacher, 0x94, keeps_facing);
        let mut approach = Approach::new(&course, keeps_facing, &stage.body);

        for _ in 0..40 {
            for (glides, agent, functions) in [
                (true, glider, [0x1_424f_8a40, 0x1_424f_8a80]),
                (false, approacher, [0x1_4255_0330, 0x1_4255_0350]),
            ] {
                let query = part(agent, 0x28);
                // SAFETY: both take the part that answers questions.
                let (is_active, left) = unsafe {(
                    game.function::<unsafe extern "win64" fn(Address) -> bool>(functions[0])(query),
                    game.function::<unsafe extern "win64" fn(Address) -> f32>(functions[1])(query),
                )};
                let ours = if glides {
                    (glide.is_active(), glide.seconds_left())
                } else {
                    (approach.is_active(), approach.seconds_left())
                };
                prop_assert_eq!(ours.0, is_active);
                assert_same!(ours.1 + 0.0, left + 0.0);
            }

            let seconds = choices.seconds();
            let data = plan_of_game(&Plan::default());
            put(data, 0x30, seconds);
            let mut theirs = [Vec3::ZERO; 2];
            call!(game, 0x1_424f_83e0, (Address, Address, *mut [Vec3; 2]), part(glider, 0x18), data, &mut theirs);
            let ours = glide.next(seconds);
            assert_vectors!(ours.translation, theirs[0]);
            assert_vectors!(ours.rotation, theirs[1]);

            let rest = Rest { translation: choices.vector(50.0), rotation: choices.angles() };
            answers::REST.set(rest);
            answers::FACING.set(choices.angles());
            act(&stage, || call!(
                game, 0x1_4254_f960, (Address, Address, *mut [Vec3; 2]),
                part(approacher, 0x18), data, &mut theirs
            ));
            assert_same!(approach.until_end(), answers::SECONDS.get());
            if keeps_facing {
                approach.face(answers::FACING.get());
            }
            let ours = approach.next(&stage.body, rest, seconds, &settings);
            assert_vectors!(ours.translation, theirs[0]);
            assert_vectors!(ours.rotation, theirs[1]);

            let Nudge { translation, rotation } = ours;
            stage.body.position += translation + choices.vector(2.0);
            stage.body.angles += rotation;
        }

        let shape = saves::Shape { highest: &[], flags: None, zeros: 0..0 };
        let original = saves::Original::new(&game, [0x1_424f_86c0, 0x1_424f_8840], glider);
        saves::compare(&mut glide, &original, &mut choices, &shape)?;
        let original = saves::Original::new(&game, [0x1_4254_ffb0, 0x1_4255_0140], approacher);
        saves::compare(&mut approach, &original, &mut choices, &shape)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn corrections_are_saved_in_the_same_way(seed: u32) {
        let game = game();
        let mut choices = Choices(Random::new(seed));
        let body = body(&mut choices);
        let mut correction = (!choices.one_in(8)).then(|| correction(&mut choices, &body));
        let object = memory(size_of::<Corrected>());
        put(object, 0, correction.as_ref().map(Corrected::from).unwrap_or_default());
        let original = saves::Original::new(&game, [0x1_4253_7170, 0x1_4253_7250], object);
        let ours = saves::save(&mut correction);
        prop_assert_eq!(&ours, &original.save());
        // What a save has comes back.
        let mut read = None::<Correction>;
        read.visit(&mut saves::Tape::of(ours.clone(), 33));
        prop_assert_eq!(saves::save(&mut read), ours);

        // The game makes the same out of an animation and what should come of it.
        let mut theirs = Corrected::default();
        let idle = |movement| {
            let (average_turn, release, steps) = Default::default();
            Idle::from(&Candidate { animation: 0, movement, average_turn, release, steps })
        };
        match correction {
            Some(Correction::ToGoal { goal: Goal { position, angles, velocity, turn }, keeps_facing, movement }) => {
                let address = if keeps_facing { 0x1_4253_7000 } else { 0x1_4253_6e30 };
                type Make = unsafe extern "win64" fn(*mut Corrected, &Idle, &Vec3, &Vec3, &Vec3, &Vec3);
                // SAFETY: both functions take the same.
                unsafe { game.function::<Make>(address)(&mut theirs, &idle(movement), &position, &angles, &velocity, &turn) };
            }
            Some(Correction::By { translation, rotation, movement }) => {
                call!(
                    game, 0x1_4253_6f60, (*mut Corrected, &Idle, &Vec3, &Vec3),
                    &mut theirs, &idle(movement), &translation, &rotation
                );
            }
            None => {}
        }
        if let Some(correction) = &correction {
            assert_same_correction(correction, &theirs)?;
        }

        // Who has to get to a place can be sent to another one.
        let place = choices.vector(100.0);
        let is_sent = call!(game, 0x1_4253_7330, (Address, &Vec3) -> bool, object, &place);
        prop_assert_eq!(correction.as_mut().is_some_and(|correction| correction.set_goal(place)), is_sent);
        prop_assert_eq!(saves::save(&mut correction), original.save());
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn paths_begin_with_the_same_animation(seed: u32, settings_seed in prop_oneof![3 => Just(0u32), 1 => any::<u32>()]) {
        let mut game = game();
        let settings: ChoiceSettings = game.settings(settings_seed);
        let correction: CorrectionSettings = game.settings(settings_seed);
        let parts = Parts::new(&mut game);
        let mut choices = Choices(Random::new(seed));
        let mut stage = Stage::new(body(&mut choices), seed);
        let heading = stage.body.angles.z + choices.between(-2.0, 2.0);
        let path = path(&mut choices, &stage.body, heading);
        stage.path = Some(path);
        if choices.one_in(2) {
            stage.body.motion = Motion::default();
        }
        let mut start = Start {
            speed: if choices.one_in(3) { choices.between(0.0, 3.0) } else { choices.speed() },
            goal: Ahead { distance: path.length, speed: choices.speed(), is_soft: false },
            deceleration: choices.between(0.0, 800.0),
            needs_any: choices.one_in(3),
            is_corrected: !choices.one_in(3),
        };
        if choices.one_in(3) {
            // The goal is about where the first animation ends, and somebody can hardly stop there.
            (start.goal.speed, start.deceleration) = (choices.between(0.0, 1.0), choices.between(4.0, 8.0));
            let mut before = stage.clone();
            path_start(&mut before, &stage.body, &path as &dyn Path, &start, &settings, &correction);
            if let Some(first) = before.offered.first() {
                start.goal.distance = first.movement.translation.length() + choices.between(-0.25, 0.25);
            }
        }
        let mut idle = Idle::default();
        let mut corrected = Corrected::default();
        let registered = parts.part(0x1_4659_4690);
        let following = parts.part(0x1_4659_48e0);
        let (is_found, done, _) = act(&stage, || call!(
            game, 0x1_424f_3bd0,
            (Address, Address, Address, f32, f32, f32, f32, bool, *mut Idle, *mut Corrected, bool) -> bool,
            parts.state, registered, following, start.speed, start.deceleration, start.goal.distance,
            start.goal.speed, start.is_corrected, &mut idle, &mut corrected, start.needs_any
        ));
        let body = stage.body;
        let ours = path_start(&mut stage, &body, &path as &dyn Path, &start, &settings, &correction);
        assert_same_events(&stage.events, &done)?;
        prop_assert_eq!(ours.is_some(), is_found);
        if let Some((candidate, correction)) = ours {
            prop_assert_eq!(candidate.animation, idle.number);
            prop_assert_eq!(correction.is_some(), start.is_corrected);
            if let Some(correction) = correction {
                assert_same_correction(&correction, &corrected)?;
            }
        }
        prop_assert!(stage.events.iter().any(|event| matches!(event, Event::Asked(_))));
    }
}
