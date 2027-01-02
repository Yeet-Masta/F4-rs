//! Whole walks, step by step.

use std::f32::consts::{FRAC_PI_2, TAU};

use f4_core::random::Random;
use f4_navigation::walk::{
    Ahead, Body, Medium, Motion, Plan, Step,
    angles::{direction, wrapped},
    choice::{Path, TurnInPlace},
    steering::{Errand, Freedom, Settings, State, Steering, Surroundings, Usual},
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
    stage::{Address, Arc, Asked, Corrected, Done, Event, Parts, Stage, act, get, memory, put},
};

/// `MovementHandlerOutputDataSmallDelta`.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default)]
pub struct Moved {
    pub direction: Aligned,
    pub turn: Aligned,
    pub speed: f32,
}

impl From<Step> for Moved {
    fn from(step: Step) -> Self {
        Self { direction: step.motion.direction.into(), turn: step.turn.into(), speed: step.motion.speed }
    }
}

/// `MovementHandlerUpdateDataSmallDelta`, for a plan.
pub fn plan_of_game(plan: &Plan) -> Address {
    let data = memory(0xe0);
    put(data, 0x80, Aligned::from(plan.motion.direction));
    put(data, 0x90, plan.motion.speed);
    put(data, 0xa0, plan.facing);
    put(data, 0xac, plan.goal.is_some());
    let goal = plan.goal.unwrap_or_default();
    put(data, 0xb0, [goal.distance, goal.speed]);
    put(data, 0xb8, [goal.is_soft, plan.action.is_some()]);
    let action = plan.action.unwrap_or_default();
    put(data, 0xbc, [action.distance, action.speed]);
    put(data, 0xc4, [plan.seconds, plan.limits.acceleration, plan.limits.deceleration]);
    put(data, 0xd0, plan.limits.turn);
    put(data, 0xdc, plan.limits.turn_acceleration);
    data
}

/// Fails a test if the game and we did not ask the animations for the same, or told them something else.
///
/// Rotations come from another formula for sines in the game, so corrections can differ in the last digits.
pub fn assert_same_events(ours: &[Event], theirs: &[Done]) -> Result<(), TestCaseError> {
    prop_assert_eq!(ours.len(), theirs.len(), "{:?} here, {:?} in the game", ours, theirs);
    for (ours, theirs) in ours.iter().zip(theirs) {
        match (ours, theirs) {
            (Event::Asked(ours), Done::Asked(theirs)) => {
                let ours = Asked::from(ours);
                let flags = |asked: &Asked| (asked.kind, asked.is_quick, asked.is_corrected);
                prop_assert_eq!(flags(&ours), flags(theirs));
                prop_assert_eq!(ours.speeds, theirs.speeds);
                for (ours, theirs) in ours.vectors().into_iter().zip(theirs.vectors()) {
                    assert_vectors!(ours, theirs);
                }
            }
            (Event::Played(ours, correction), Done::Played(theirs, corrected)) => {
                prop_assert_eq!(ours, theirs);
                assert_same_correction(correction, corrected)?;
            }
            (Event::Forgotten, Done::Forgotten) => {}
            (Event::Stopped(ours), Done::Stopped(theirs)) => prop_assert_eq!(ours, theirs),
            _ => prop_assert!(false, "{:?} here, {:?} in the game", ours, theirs),
        }
    }
    Ok(())
}

pub fn assert_same_correction(
    ours: &f4_navigation::walk::correction::Correction,
    theirs: &Corrected,
) -> Result<(), TestCaseError> {
    const TOLERANCE: f32 = 1e-3;
    let ours = Corrected::from(ours);
    prop_assert_eq!(ours.kind, theirs.kind);
    prop_assert_eq!((ours.windows, ours.duration), (theirs.windows, theirs.duration));
    for &place in ours.used() {
        let [ours, theirs] = [ours, *theirs].map(|corrected| Vec3::from(corrected.vectors[place]));
        prop_assert!(ours.abs_diff_eq(theirs, TOLERANCE), "vector {place}: {ours} here, {theirs} in the game");
    }
    Ok(())
}

/// `MovementHandlerAgentStandard`.
struct Original<'a> {
    game: &'a Game,
    agent: Address,
}

impl<'a> Original<'a> {
    fn new(game: &'a Game, parts: &Parts) -> Self {
        let agent = memory(0x90);
        call!(game, 0x1_4255_12a0, (Address) -> Address, agent);
        put(agent, 0x10, parts.state);
        call!(game, 0x1_4255_1530, (Address, Address), agent, parts.registry);
        Self { game, agent }
    }

    fn next(&self, plan: &Plan, step: &mut Moved) {
        let data = [plan_of_game(plan).cast_const(), (&raw mut *step).cast()];
        // SAFETY: the part of the agent that handles steps.
        let handler = unsafe { self.agent.byte_add(0x18) };
        call!(self.game, 0x1_4255_1650, (Address, *const [*const std::ffi::c_void; 2]), handler, &data);
    }

    fn state(&self) -> (u32, [u32; 4], bool) {
        (get(self.agent, 0x70), get(self.agent, 0x30), get(self.agent, 0x74))
    }

    fn save_and_load(&self, steering: &mut Steering, choices: &mut Choices) -> Result<(), TestCaseError> {
        let shape =
            saves::Shape { highest: &[2, 3, 2, 6, 8], flags: Some(|version| usize::from(version >= 9)), zeros: 4..10 };
        let saves = saves::Original::new(self.game, [0x1_4255_2710, 0x1_4255_27e0], self.agent);
        saves::compare(&mut steering.clone(), &saves, choices, &shape)?;
        // Back to where they were.
        prop_assert!(saves.load(saves::save(steering), 33));
        Ok(())
    }

    /// Lets something else move somebody for a while.
    fn resume(&self, steering: &mut Steering, stage: &mut Stage, choices: &mut Choices) -> Result<(), TestCaseError> {
        let moves_freely = choices.one_in(2);
        stage.is_waiting = choices.one_in(2);
        let resume = saves::Original::new(self.game, [0, 0x1_4255_1560], self.agent);
        let (is_read, done, _) = act(stage, || resume.load(vec![saves::Value::Flag(moves_freely)], 33));
        prop_assert!(is_read);
        let asked = stage.events.len();
        let body = stage.body;
        steering.resume(moves_freely, stage, &body);
        assert_same_events(&stage.events.split_off(asked), &done)?;
        prop_assert_eq!(numbers(steering), self.state());
        assert_vectors!(steering.swing, get::<Aligned>(self.agent, 0x60));
        Ok(())
    }
}

fn numbers(steering: &Steering) -> (u32, [u32; 4], bool) {
    use f4_navigation::walk::transitions::Toward;
    let state = match steering.state {
        State::Steers => 0,
        State::Animated => 2,
        State::Waits => 3,
        State::Adjusts => 4,
        State::Stops => 5,
        State::Ended => 6,
        State::Turns => 8,
    };
    let transition = steering.transition;
    let toward = match transition.to.toward {
        Toward::Side(side) => side as u32,
        Toward::TurnRight => 4,
        Toward::TurnAround => 5,
        Toward::TurnLeft => 6,
    };
    let transition = [transition.from.gait as u32, transition.from.side as u32, transition.to.gait as u32, toward];
    (state, transition, steering.turned_in_place)
}

fn straight_up_or_down(choices: &mut Choices) -> f32 {
    if choices.one_in(2) { FRAC_PI_2 } else { -FRAC_PI_2 }
}

pub fn body(choices: &mut Choices) -> Body {
    let mut speeds = choices.speeds();
    if choices.one_in(4) {
        // They cannot go sideways.
        speeds[..2].fill([0.0; 4]);
    }
    let medium = if choices.one_in(4) { Medium::Open } else { Medium::Ground };
    let heading = choices.angle();
    let mut motion = if choices.one_in(3) { Motion::default() } else { choices.motion() };
    if medium == Medium::Open && choices.one_in(3) {
        motion.direction.x = straight_up_or_down(choices);
    }
    Body {
        position: choices.vector(200.0),
        angles: if medium == Medium::Open { choices.angles() } else { Vec3::new(0.0, 0.0, heading) },
        motion,
        turn: Vec3::new(0.0, 0.0, choices.between(-3.0, 3.0)),
        speeds,
        is_sprinting: choices.one_in(8),
        animation_speed: choices.speed(),
        medium,
        must_face: choices.one_in(3),
        can_turn: !choices.one_in(6),
        stops_within: choices.one_in(3).then(|| choices.between(0.0, 60.0)),
    }
}

fn ahead(choices: &mut Choices) -> Ahead {
    let distance = if choices.one_in(3) { choices.between(-5.0, 60.0) } else { choices.between(0.0, 600.0) };
    Ahead { distance, speed: choices.speed(), is_soft: choices.one_in(2) }
}

/// Brings what comes next to about the place where somebody has to begin to slow down, or to stop.
fn bring_close(choices: &mut Choices, plan: &mut Plan, body: &Body) {
    let Plan { motion, limits, seconds, .. } = *plan;
    let Some(next) = plan.action.as_mut().or(plan.goal.as_mut()) else { return };
    let margin = choices.between(-0.2, 0.2);
    next.distance = margin
        + match body.stops_within {
            Some(way) => way + motion.speed * seconds * 0.5,
            None => motion.speed * seconds + motion.speed * motion.speed / (2.0 * limits.deceleration).max(1.0),
        };
    next.speed = if choices.one_in(2) { 0.0 } else { choices.between(0.0, 5.0) };
}

/// What somebody is to do from now on.
fn plan(choices: &mut Choices, body: &Body) -> Plan {
    let heading = match choices.0.below(4) {
        // Nearly where they look, and opposite to it.
        0 => body.angles.z + choices.between(-0.3, 0.3),
        1 => body.angles.z + std::f32::consts::PI + choices.between(-0.02, 0.02),
        _ => choices.angle(),
    };
    let pitch = if body.medium == Medium::Open && !choices.one_in(3) { choices.between(-1.57, 1.57) } else { 0.0 };
    let pitch = if pitch != 0.0 && choices.one_in(4) { straight_up_or_down(choices) } else { pitch };
    let motion = Motion { direction: Vec3::new(pitch, 0.0, heading), speed: choices.speed() };
    let facing = if choices.one_in(3) { choices.angle() } else { heading };
    Plan {
        motion,
        facing: Vec3::new(0.0, 0.0, facing),
        goal: choices.one_in(2).then(|| ahead(choices)),
        action: choices.one_in(5).then(|| ahead(choices)),
        limits: choices.limits(),
        seconds: 0.0,
    }
}

pub fn path(choices: &mut Choices, body: &Body, heading: f32) -> Arc {
    let turn_in_place = match choices.0.below(6) {
        0 | 1 => Some(TurnInPlace::BeforePath),
        2 => Some(TurnInPlace::OnPath),
        3 => Some(TurnInPlace::AfterPath),
        4 => Some(TurnInPlace::WithoutPath),
        _ => None,
    };
    Arc {
        start: body.position + choices.vector(15.0),
        heading: heading + choices.between(-0.1, 0.1),
        bend: if choices.one_in(3) { 0.0 } else { choices.between(-0.01, 0.01) },
        length: choices.between(0.0, 800.0),
        turn_in_place,
        is_vague: choices.one_in(10),
    }
}

fn errand(choices: &mut Choices) -> Errand {
    let usual = Usual { pace: choices.between(0.0, 2.2), acceleration: choices.between(0.0, 4.0) };
    Errand { usual: (!choices.one_in(4)).then_some(usual), end_pace: choices.between(0.0, 2.2) }
}

/// Moves somebody as a step says.
fn go(body: &mut Body, plan: &mut Plan, step: &Step) {
    let Step { motion, turn } = *step;
    body.angles += turn * plan.seconds;
    if body.angles.z.abs() > 3.0 * TAU {
        // The more turns an angle has, the less exact are the original's sines: after 14 turns, a way is off by 0.001.
        body.angles.z = wrapped(body.angles.z);
    }
    (body.motion, body.turn) = (motion, turn);
    let way = motion.speed * plan.seconds;
    body.position += direction(body.angles + motion.direction) * way;
    for next in [&mut plan.goal, &mut plan.action].into_iter().flatten() {
        next.distance -= way;
    }
}

/// How often something happened over all walks, so that the test knows that it was there.
#[derive(Debug, Default)]
struct Seen {
    /// By the numbers of the states in the game.
    states: [u32; 9],
    /// Animations that were played without a path, and with one.
    played: [u32; 2],
    blends: u32,
}

/// Compares many steps of a walk.
fn walk(seed: u32, settings_seed: u32, seen: &mut Seen) -> Result<(), TestCaseError> {
    const FRAMES: u32 = 200;
    let mut game = game();
    let settings = Settings {
        steering: game.settings(settings_seed),
        choice: game.settings(settings_seed),
        correction: game.settings(settings_seed),
    };
    let parts = Parts::new(&mut game);
    let original = Original::new(&game, &parts);
    let mut choices = Choices(Random::new(seed));
    let mut stage = Stage::new(body(&mut choices), seed);
    let mut steering = Steering::default();
    let mut plan = plan(&mut choices, &stage.body);
    let knows_last = choices.one_in(2);
    // For how many frames an animation loads, and plays.
    let (mut loading, mut playing) = (0u32, 0u32);
    for frame in 0..FRAMES {
        if choices.one_in(25) {
            plan = self::plan(&mut choices, &stage.body);
            let heading = plan.motion.direction.z;
            stage.path = choices.one_in(2).then(|| path(&mut choices, &stage.body, heading));
            stage.errand = choices.one_in(2).then(|| errand(&mut choices));
        }
        if choices.one_in(60) {
            let position = stage.body.position;
            stage.body = Body { position, ..body(&mut choices) };
        }
        plan.seconds = if choices.one_in(40) { 0.0 } else { choices.seconds() };
        if choices.one_in(8) {
            bring_close(&mut choices, &mut plan, &stage.body);
        }
        stage.seed = seed.wrapping_add(frame * 104_729);
        stage.is_waiting = loading > 0;
        let moves_freely = loading > 0 || playing == 0;
        stage.freedom = Freedom { moves_freely, turns_freely: choices.one_in(if moves_freely { 50 } else { 2 }) };
        // In state 2, somebody cannot turn freely and go on by themselves in frames without time.
        if plan.seconds == 0.0 {
            stage.freedom.turns_freely = false;
        }

        let so_far = Step { motion: choices.motion(), turn: choices.vector(1.0) };
        let (mut ours, mut theirs) = (so_far, Moved::from(so_far));
        parts.set(&stage);
        let ((), done, blends) = act(&stage, || original.next(&plan, &mut theirs));
        stage.events.clear();
        let (path, freedom, errand, last) = (stage.path, stage.freedom, stage.errand, stage.last);
        let body_before = stage.body;
        let surroundings = Surroundings {
            animations: &mut stage,
            freedom,
            path: path.as_ref().map(|path| path as &dyn Path),
            errand,
            last,
        };
        let blend = steering.next(&plan, &body_before, surroundings, &settings, &mut ours);

        prop_assert!(Parts::is_complete());
        prop_assert_eq!(numbers(&steering), original.state(), "frame {}", frame);
        assert_same!(ours.motion.speed, theirs.speed);
        assert_vectors!(ours.motion.direction, theirs.direction);
        assert_vectors!(ours.turn, theirs.turn);
        assert_vectors!(steering.swing, get::<Aligned>(original.agent, 0x60));
        assert_same_events(&stage.events, &done)?;
        let blend = blend.map_or(vec![], |blend| vec![(0, blend.from), (1, blend.to)]);
        prop_assert_eq!(&blend, &blends);

        if choices.one_in(100) {
            original.save_and_load(&mut steering, &mut choices)?;
        }
        if choices.one_in(40) {
            original.resume(&mut steering, &mut stage, &mut choices)?;
        }
        seen.states[numbers(&steering).0 as usize] += 1;
        seen.blends += u32::from(!blend.is_empty());
        if stage.events.iter().any(|event| matches!(event, Event::Played(..))) {
            seen.played[usize::from(stage.path.is_some())] += 1;
            loading = choices.0.below(4);
            playing = if choices.one_in(4) { 0 } else { choices.0.below(20) };
        } else if loading > 0 {
            loading -= 1;
        } else {
            playing = playing.saturating_sub(1);
        }

        stage.last = knows_last.then_some(ours);
        go(&mut stage.body, &mut plan, &ours);
        if choices.one_in(10) {
            stage.body.animation_speed = choices.speed();
        }
    }
    Ok(())
}

/// How many walks are compared: more with `F4_ALL_WALKS`.
pub fn walks() -> std::ops::Range<u32> {
    0..if std::env::var_os("F4_ALL_WALKS").is_some() { 20_000 } else { 600 }
}

#[test]
#[ignore = "needs the game's executable"]
fn walks_are_the_same() {
    let mut seen = Seen::default();
    for seed in walks() {
        // Every fourth one has other settings.
        let settings = if seed % 4 == 3 { seed } else { 0 };
        walk(seed, settings, &mut seen).unwrap_or_else(|error| panic!("walk {seed}: {error}"));
    }
    println!("{seen:?}");
    let [steers, _, animated, waits, adjusts, stops, ended, _, turns] = seen.states;
    assert!(steers > 10_000 && animated > 1_000 && waits > 500 && adjusts > 1_000 && turns > 1_000, "{seen:?}");
    // It stops in few frames, as it then stands, and an animation ends in none but those that change the speed too.
    assert!(stops > 20 && ended == 0 && seen.blends > 100, "{seen:?}");
    assert!(seen.played.iter().all(|played| *played > 200), "{seen:?}");
}
