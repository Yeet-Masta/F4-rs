//! The player who is steered, frame by frame.

use std::{cell::RefCell, ffi::c_void};

use f4_core::random::Random;
use f4_navigation::walk::{
    Body, Step,
    player::{Control, Drive, Manner, Player, PlayerSteering, Wish},
};
use f4_oracle::{
    assert_same,
    game::{Game, game},
};
use glam::Vec3;
use proptest::prelude::*;

use super::{
    original::{Aligned, Choices, assert_vectors, call},
    saves,
    stage::{Address, Event, Parts, Stage, act, memory, object, put},
    steering::{self, Moved, assert_same_events, plan_of_game, walks},
};

/// What the player's hands and body say in a frame.
#[derive(Clone, Copy, Debug, Default)]
struct Person {
    wish: Option<Wish>,
    manner: Manner,
    /// How much of the speed they have when they carry too much.
    load: f32,
}

impl Person {
    fn restrict(&self, speed: f32, turn: f32, seconds: f32) -> (f32, f32) {
        (speed * self.load, turn + seconds * 0.5)
    }

    fn finish(&self, now: f32, speed: f32) -> f32 {
        if self.load < 0.5 && speed > now + 300.0 { now + 300.0 } else { speed }
    }
}

impl Player for Person {
    fn wish(&mut self) -> Option<Wish> {
        self.wish
    }

    fn manner(&self) -> Manner {
        self.manner
    }

    fn restrict(&mut self, _: &Drive, wanted: &mut Drive, seconds: f32) {
        let (speed, turn) = Person::restrict(self, wanted.step.motion.speed, wanted.step.turn.z, seconds);
        wanted.step.motion.speed = speed;
        wanted.step.turn.z = turn;
    }

    fn finish(&mut self, now: &Drive, step: &mut Step) {
        step.motion.speed = Person::finish(self, now.step.motion.speed, step.motion.speed);
    }
}

thread_local! {
    static PERSON: RefCell<Person> = RefCell::default();
}

/// `PlayerControlsMovementData`.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default)]
struct Driven {
    moved: Moved,
    facing: Aligned,
}

/// The stand-ins for the hands and the body.
mod answers {
    use super::*;

    fn person() -> Person {
        PERSON.with_borrow(|person| *person)
    }

    pub unsafe extern "win64" fn number(_: Address) -> u32 {
        0x14
    }

    pub unsafe extern "win64" fn wish(_: Address, _: u32, place: *mut Driven) {
        let wish = person().wish.unwrap_or_default();
        let moved = Moved { direction: wish.direction.into(), turn: wish.turn.into(), speed: wish.pace };
        // SAFETY: the game passes a place for it.
        unsafe { place.write(Driven { moved, facing: wish.facing.into() }) };
    }

    pub unsafe extern "win64" fn restrict(_: Address, _: *const Driven, wanted: *mut Driven, seconds: f32) {
        // SAFETY: the game passes its own data.
        let moved = unsafe { &mut (*wanted).moved };
        let Aligned([_, _, turn]) = &mut moved.turn;
        (moved.speed, *turn) = person().restrict(moved.speed, *turn, seconds);
    }

    pub unsafe extern "win64" fn finish(_: Address, now: *const Driven, step: *mut Moved) {
        // SAFETY: as above.
        unsafe { (*step).speed = person().finish((*now).moved.speed, (*step).speed) };
    }

    pub unsafe extern "win64" fn smoothing(_: Address, faster: *mut f32, slower: *mut f32) -> bool {
        let smoothing = person().manner.smoothing;
        let [first, second] = smoothing.unwrap_or_default();
        // SAFETY: the game passes places for two numbers.
        unsafe {
            faster.write(first);
            slower.write(second);
        }
        smoothing.is_some()
    }

    pub unsafe extern "win64" fn turn_acceleration(_: Address) -> f32 {
        person().manner.turn_acceleration
    }

    macro_rules! flags {
        ($($name:ident)*) => {$(
            pub unsafe extern "win64" fn $name(_: Address) -> bool {
                person().manner.$name
            }
        )*};
    }

    flags! { is_third_person has_transitions is_ready_to_fight smooths_turns walks_before_running }
}

fn manner(choices: &mut Choices) -> Manner {
    Manner {
        is_third_person: !choices.one_in(3),
        has_transitions: !choices.one_in(4),
        is_ready_to_fight: choices.one_in(2),
        smooths_turns: choices.one_in(2),
        turn_acceleration: choices.between(0.0, 8.0),
        smoothing: choices.one_in(2).then(|| [0.0; 2].map(|_: f32| choices.between(0.0, 2000.0))),
        walks_before_running: choices.one_in(3),
    }
}

fn wish(choices: &mut Choices, body: &Body) -> Wish {
    let pace = match choices.0.below(4) {
        0 => 0.0,
        1 => choices.between(0.0, 1.5),
        _ => choices.between(1.5, 2.0),
    };
    let heading = body.angles.z + if choices.one_in(2) { choices.between(-0.2, 0.2) } else { choices.angle() };
    Wish {
        direction: Vec3::new(0.0, 0.0, choices.angle()),
        pace,
        turn: Vec3::new(choices.between(-1.0, 1.0), 0.0, choices.between(-1.0, 1.0)),
        facing: Vec3::new(choices.between(-1.0, 1.0), 0.0, heading),
    }
}

/// How often something happened over all walks.
#[derive(Debug, Default)]
struct Seen {
    played: u32,
    stopped: u32,
    failed: u32,
    blends: u32,
    turned: u32,
}

/// The parts of the game's controller that only the player has.
fn hands_and_body() -> (Address, Address) {
    let hands = object(&[(1, answers::wish as *const c_void)]);
    let body = object(&[
        (1, answers::restrict as *const c_void),
        (2, answers::has_transitions as *const c_void),
        (3, answers::is_ready_to_fight as *const c_void),
        (4, answers::smooths_turns as *const c_void),
        (5, answers::smoothing as *const c_void),
        (6, answers::is_third_person as *const c_void),
        (7, answers::finish as *const c_void),
        (8, answers::walks_before_running as *const c_void),
        (9, answers::turn_acceleration as *const c_void),
    ]);
    (hands, body)
}

/// The functions for writing and reading saves.
const SAVES: [usize; 2] = [0x1_4028_45c0, 0x1_4028_4600];

fn save_and_load(
    game: &Game,
    agent: Address,
    driver: &mut PlayerSteering,
    choices: &mut Choices,
) -> Result<(), TestCaseError> {
    let flags = |version| match version {
        0 | 1 => 2,
        2..33 => 1,
        _ => 0,
    };
    let shape = saves::Shape { highest: &[2], flags: Some(flags), zeros: 0..0 };
    let saves = saves::Original::new(game, SAVES, agent);
    saves::compare(&mut driver.clone(), &saves, choices, &shape)?;
    prop_assert!(saves.load(saves::save(driver), 33));
    Ok(())
}

/// Lets something else move the player for a while.
fn resume(
    game: &Game,
    agent: Address,
    driver: &mut PlayerSteering,
    stage: &mut Stage,
    choices: &mut Choices,
) -> Result<(), TestCaseError> {
    let number = choices.0.below(3);
    let resume = saves::Original::new(game, [0, 0x1_4028_39c0], agent);
    let (is_read, done, _) = act(stage, || resume.load(vec![saves::Value::Whole(number)], 33));
    prop_assert!(is_read);
    stage.events.clear();
    let control = [Control::Whole, Control::Looking, Control::Pitch][number as usize];
    driver.resume(control, stage);
    assert_same_events(&stage.events, &done)?;
    prop_assert_eq!(saves::save(driver), saves::Original::new(game, SAVES, agent).save());
    Ok(())
}

fn walk(seed: u32, settings_seed: u32, seen: &mut Seen) -> Result<(), TestCaseError> {
    const FRAMES: u32 = 200;
    /// Where the controller has the parts that only the player has.
    const HANDS: usize = 0x1_458e_1b10;
    const BODY: usize = 0x1_458e_1b18;
    let mut game = game();
    let (settings, choice) = (game.settings(settings_seed), game.settings(settings_seed));
    let mut parts = Parts::new(&mut game);
    parts.add_to_state(1, answers::number as *const c_void);
    let (hands, body_part) = hands_and_body();
    parts.set_part(BODY, Some(body_part));

    let agent = memory(0x90);
    call!(game, 0x1_4028_3720, (Address) -> Address, agent);
    put(agent, 0x10, parts.state);
    call!(game, 0x1_4028_38a0, (Address, Address), agent, parts.registry);
    // SAFETY: the parts of the agent that handle steps, and what is added to animations.
    let [handler, tweener] = [0x18, 0x30].map(|offset| unsafe { agent.byte_add(offset) });

    let mut choices = Choices(Random::new(seed));
    let mut stage = Stage::new(steering::body(&mut choices), seed);
    let mut person = Person { wish: None, manner: manner(&mut choices), load: 1.0 };
    let control = [Control::Whole, Control::Whole, Control::Whole, Control::Looking, Control::Pitch];
    let smoothing = if choices.one_in(3) { choices.between(0.0, 2.0) } else { 1.0 };
    let mut driver = PlayerSteering::new(control[choices.0.below(5) as usize], smoothing);
    put(agent, 0x68, driver.control as u32);
    put(agent, 0x74, driver.smoothing);
    let (mut loading, mut playing) = (0u32, 0u32);
    for frame in 0..FRAMES {
        if choices.one_in(50) {
            person.manner = manner(&mut choices);
            person.load = if choices.one_in(2) { 1.0 } else { choices.between(0.0, 1.0) };
        }
        if choices.one_in(8) {
            person.wish = (!choices.one_in(6)).then(|| wish(&mut choices, &stage.body));
        }
        let seconds = choices.seconds();
        stage.seed = seed.wrapping_add(frame * 104_729);
        stage.is_waiting = loading > 0;
        stage.is_playing = loading == 0 && playing > 0;
        PERSON.set(person);
        parts.set_part(HANDS, person.wish.map(|_| hands));

        let plan = f4_navigation::walk::Plan { seconds, ..Default::default() };
        parts.set(&stage);
        let mut theirs = Moved::default();
        let data = [plan_of_game(&plan).cast_const(), (&raw mut theirs).cast()];
        let ((), done, blends) =
            act(&stage, || call!(game, 0x1_4028_3b00, (Address, *const [*const c_void; 2]), handler, &data));
        stage.events.clear();
        let body_before = stage.body;
        let (ours, blend) = driver.next(&body_before, &mut person, &mut stage, seconds, (&settings, &choice));
        prop_assert!(Parts::is_complete());
        assert_same_events(&stage.events, &done)?;
        assert_same!(ours.motion.speed, theirs.speed);
        assert_vectors!(ours.motion.direction, theirs.direction);
        assert_vectors!(ours.turn, theirs.turn);
        let blend = blend.map_or(vec![], |blend| vec![(0, blend.from), (1, blend.to)]);
        prop_assert_eq!(&blend, &blends);

        let played = stage.events.iter().any(|event| matches!(event, Event::Played(..)));
        let stopped = stage.events.iter().any(|event| matches!(event, Event::Stopped(_)));
        if played {
            loading = choices.0.below(4);
            playing = if choices.one_in(4) { 0 } else { choices.0.below(40) };
        } else if loading > 0 {
            loading -= 1;
            seen.failed += u32::from(loading == 0 && playing == 0);
        } else {
            playing = if stopped { 0 } else { playing.saturating_sub(1) };
        }
        seen.played += u32::from(played);
        seen.stopped += u32::from(stopped);
        seen.blends += u32::from(!blend.is_empty());

        if choices.one_in(100) {
            save_and_load(&game, agent, &mut driver, &mut choices)?;
        }
        if choices.one_in(60) {
            resume(&game, agent, &mut driver, &mut stage, &mut choices)?;
        }

        // What is added to an animation.
        (stage.is_waiting, stage.is_playing) = (loading > 0, loading == 0 && playing > 0);
        put(data[0].cast_mut(), 0x30, seconds);
        let mut nudge = [0.0f32; 6];
        let ((), done, _) = act(&stage, || {
            call!(game, 0x1_4028_4dc0, (Address, Address, *mut [f32; 6]), tweener, data[0].cast_mut(), &mut nudge);
        });
        stage.events.clear();
        let ours_nudge = driver.turn_further(&mut stage, seconds, &settings);
        assert_same_events(&stage.events, &done)?;
        let [x, y, z, pitch, roll, heading] = nudge;
        assert_vectors!(ours_nudge.translation, Vec3::new(x, y, z));
        assert_vectors!(ours_nudge.rotation, Vec3::new(pitch, roll, heading));
        seen.turned += u32::from(heading != 0.0);

        let body = &mut stage.body;
        body.angles += ours.turn * seconds + ours_nudge.rotation;
        body.motion = ours.motion;
        body.turn = ours.turn;
        if choices.one_in(60) {
            *body = steering::body(&mut choices);
        }
    }
    Ok(())
}

#[test]
#[ignore = "needs the game's executable"]
fn players_are_steered_in_the_same_way() {
    let mut seen = Seen::default();
    for seed in walks() {
        let settings = if seed % 4 == 3 { seed } else { 0 };
        walk(seed, settings, &mut seen).unwrap_or_else(|error| panic!("walk {seed}: {error}"));
    }
    println!("{seen:?}");
    let Seen { played, stopped, failed, blends, turned } = seen;
    assert!([played, stopped, failed, blends, turned].iter().all(|count| *count > 200), "{seen:?}");
}
