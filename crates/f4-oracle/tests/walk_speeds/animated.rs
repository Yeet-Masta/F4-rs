//! Somebody whom animations move, and what these animations are like.

use std::{
    cell::{Cell, RefCell},
    f32::consts::PI,
    ffi::{CStr, c_char, c_void},
};

use f4_core::{
    maths::{AngleOrder, rotation::from_angles},
    random::Random,
};
use f4_navigation::walk::{
    Step,
    angles::all_wrapped,
    animated::{Animated, Handover, go_on},
    choice::Release,
    clips::{Clip, ClipSettings, Event, Footstep, Whole, candidate},
    correction::Nudge,
    steering::Freedom,
};
use f4_oracle::{
    assert_same,
    game::{Game, game},
};
use glam::{Quat, Vec3};
use proptest::prelude::*;

use super::{
    original::{Aligned, Choices, assert_vectors, call, many},
    saves::{self, Shape},
    stage::{Address, Idle, Parts, Stage, act, get, memory, object, put},
    steering::{Moved, body, plan_of_game},
};

/// The part of a controller that says who moves somebody.
const FREEDOM: usize = 0x1_4659_46b8;

/// The stand-ins for a reference and its animations.
mod answers {
    use super::*;

    thread_local! {
        /// What the animation did in the frame, and whether the one before still blends into it.
        pub static MOVED: Cell<(Option<Nudge>, bool)> = Cell::default();
        pub static REFERENCE: Cell<Address> = const { Cell::new(std::ptr::null_mut()) };
        /// What the game said about who may change who moves somebody.
        pub static ALLOWED: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
        pub static CLIP: RefCell<MadeUp> = RefCell::default();
    }

    pub unsafe extern "win64" fn number(_: Address) -> u32 {
        0
    }

    pub unsafe extern "win64" fn allow(_: Address, allowed: bool) {
        ALLOWED.with_borrow_mut(|all| all.push(allowed));
    }

    pub unsafe extern "win64" fn reference(_: Address, place: *mut Address) -> bool {
        // SAFETY: the game passes a smart pointer, which is empty.
        unsafe { place.write(REFERENCE.get()) };
        !REFERENCE.get().is_null()
    }

    pub unsafe extern "win64" fn no_form(_: u32) -> Address {
        std::ptr::null_mut()
    }

    pub unsafe extern "win64" fn scale(_: Address) -> f32 {
        1.0
    }

    pub unsafe extern "win64" fn is_blending(_: Address) -> bool {
        MOVED.get().1
    }

    pub unsafe extern "win64" fn moved(
        _: Address,
        _: f32,
        _: f32,
        translation: *mut Vec3,
        rotation: *mut Vec3,
        is_blending: *mut bool,
    ) -> bool {
        let (moved, blending) = MOVED.get();
        // SAFETY: the game passes places for all three.
        unsafe {
            is_blending.write(blending);
            if let Some(moved) = moved {
                translation.write(moved.translation);
                rotation.write(moved.rotation);
            }
        }
        moved.is_some()
    }

    #[expect(clippy::too_many_arguments, reason = "the function of the game has as many")]
    pub unsafe extern "win64" fn whole(
        _: f32,
        _: Address,
        translation: *mut Vec3,
        rotation: *mut Vec3,
        duration: *mut f32,
        start_velocity: *mut Vec3,
        end_velocity: *mut Vec3,
        start_turn: *mut Vec3,
        end_turn: *mut Vec3,
    ) -> bool {
        let Some(whole) = CLIP.with_borrow(Clip::whole) else { return false };
        let [start, end] = whole.velocities;
        let [first_turn, last_turn] = whole.turns;
        // SAFETY: the game passes places for all of them.
        unsafe {
            translation.write(whole.translation);
            rotation.write(whole.rotation);
            duration.write(whole.duration);
            start_velocity.write(start);
            end_velocity.write(end);
            start_turn.write(first_turn);
            end_turn.write(last_turn);
        }
        true
    }

    pub unsafe extern "win64" fn until(_: Address, seconds: f32, way: *mut Vec3, rotation: *mut [f32; 4]) -> bool {
        let Some(angles) = CLIP.with_borrow(|clip| clip.angles_at(seconds)) else { return false };
        let [x, y, z, w] = rotation_of(angles).to_array();
        // SAFETY: the game passes places for a vector and a rotation.
        unsafe {
            way.write(Vec3::ZERO);
            rotation.write([w, x, y, z]);
        }
        true
    }

    pub unsafe extern "win64" fn event(_: Address, name: *const *const c_char, seconds: *mut f32, _: bool) -> bool {
        /// Where the characters of a name are in the game's pool.
        const CHARACTERS: usize = 0x18;
        // SAFETY: the game's own name, which it keeps.
        let name = unsafe { CStr::from_ptr((*name).byte_add(CHARACTERS)) };
        let found = CLIP.with_borrow_mut(|clip| {
            clip.asked.push(name.to_string_lossy().into_owned());
            clip.events.iter().find(|(event, _)| name.to_bytes() == event.name().as_bytes()).map(|found| found.1)
        });
        if let Some(found) = found {
            // SAFETY: a place for a number.
            unsafe { seconds.write(found) };
        }
        found.is_some()
    }

    macro_rules! releases {
        ($($name:ident: $field:ident;)*) => {$(
            pub unsafe extern "win64" fn $name(_: Address, seconds: f32, place: *mut Vec3) {
                // SAFETY: the game passes a place for a vector.
                unsafe { place.write(CLIP.with_borrow(|clip| clip.release_at(seconds)).$field) };
            }
        )*};
    }

    releases! {
        release_translation: translation;
        release_velocity: velocity;
        release_turn: turn;
    }
}

fn rotation_of(angles: Vec3) -> Quat {
    Quat::from_mat3(&from_angles(AngleOrder::Zxy, angles))
}

/// An agent of the game with which an animation moves somebody, and where it keeps its parts.
struct Agent {
    address: Address,
    /// The functions for beginning, for a step, for ending, for saving and for loading.
    functions: [usize; 5],
}

impl Agent {
    fn new(functions: [usize; 5], registry_offset: usize, parts: &Parts) -> Self {
        let address = memory(0x90);
        put(address, 0x10, parts.state);
        put(address, registry_offset, parts.registry);
        Self { address, functions }
    }

    /// Begins or ends. Gives what the game said about who may change who moves somebody.
    fn call(&self, game: &Game, stage: &Stage, which: usize) -> Vec<bool> {
        answers::ALLOWED.take();
        // SAFETY: both functions only take the agent.
        act(stage, || unsafe {
            game.function::<unsafe extern "win64" fn(Address)>(self.functions[which])(self.address)
        });
        answers::ALLOWED.take()
    }

    fn next(&self, game: &Game, stage: &Stage, seconds: f32, step: Step) -> (Moved, Vec<bool>) {
        type Update = unsafe extern "win64" fn(Address, *const [*const c_void; 2]);
        let plan = f4_navigation::walk::Plan { seconds, ..Default::default() };
        let mut moved = Moved::from(step);
        let data = [plan_of_game(&plan).cast_const(), (&raw mut moved).cast()];
        answers::ALLOWED.take();
        // SAFETY: it takes the part of the agent that handles steps.
        act(stage, || unsafe { game.function::<Update>(self.functions[1])(self.address.byte_add(0x18), &data) });
        (moved, answers::ALLOWED.take())
    }

    fn handover(&self) -> u32 {
        get(self.address, 0x20)
    }
}

fn number(handover: Handover) -> u32 {
    match handover {
        Handover::None => 0,
        Handover::Blending => 1,
        Handover::Done => 2,
    }
}

proptest! {
    #![proptest_config(many(2_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn animations_move_in_the_same_way(seed: u32) {
        const FRAMES: u32 = 20;
        /// Rotations come from another formula for sines in the game.
        const TOLERANCE: f32 = 1e-3;
        let mut game = game();
        let mut parts = Parts::new(&mut game);
        parts.add_to_state(1, answers::number as *const c_void);
        put(get(parts.part(FREEDOM), 0), 8 * 8, answers::allow as *const c_void);
        let replaced = [
            (0x1_4000_ab60, answers::reference as *const c_void),
            (0x1_4015_2c90, answers::no_form as *const c_void),
            (0x1_403f_8540, answers::scale as *const c_void),
            (0x1_4080_0740, answers::moved as *const c_void),
            (0x1_4080_2a30, answers::is_blending as *const c_void),
        ];
        for (address, function) in replaced {
            // SAFETY: the stand-ins have the signatures of the originals, and nothing else here needs these.
            unsafe { game.replace(address, function) };
        }
        let reference = object(&[]);
        // So many references that the game never frees it.
        put(reference, 0x28, 1u32 << 9);
        answers::REFERENCE.set(reference);

        let adds = [0x1_4028_0c00, 0x1_4028_0e20, 0x1_4028_0cb0, 0x1_4028_1230, 0x1_4028_12c0];
        let goes_on = [0x1_4028_2b80, 0x1_4028_2d90, 0x1_4028_2c30, 0x1_4028_2eb0, 0x1_4028_2ed0];
        let adds = Agent::new(adds, 0x58, &parts);
        let goes_on = Agent::new(goes_on, 0x28, &parts);
        let mut choices = Choices(Random::new(seed));
        let mut stage = Stage::new(body(&mut choices), seed);
        let (mut animated, mut handover) = (Animated::default(), Handover::None);
        for _ in 0..FRAMES {
            if choices.one_in(8) {
                (animated.handover, handover) = (Handover::begin(), Handover::begin());
                prop_assert_eq!(adds.call(&game, &stage, 0), [false]);
                prop_assert_eq!(goes_on.call(&game, &stage, 0), [false]);
            }
            if choices.one_in(12) {
                let ended = [adds.call(&game, &stage, 2), goes_on.call(&game, &stage, 2)];
                let ours = [animated.handover.end(), handover.end()].map(|ends| vec![true; usize::from(ends)]);
                prop_assert_eq!(ours, ended);
            }
            stage.body = body(&mut choices);
            stage.body.angles = choices.angles();
            stage.freedom = Freedom { moves_freely: false, turns_freely: choices.one_in(2) };
            let nudge = Nudge { translation: choices.vector(20.0), rotation: choices.vector(0.3) };
            let (moved, is_blending) = ((!choices.one_in(5)).then_some(nudge), !choices.one_in(3));
            answers::MOVED.set((moved, is_blending));
            let so_far = Step { motion: choices.motion(), turn: choices.vector(3.0) };
            let seconds = choices.seconds();

            let (theirs, allowed) = adds.next(&game, &stage, seconds, so_far);
            prop_assert_eq!(vec![true; usize::from(animated.handover.update(is_blending))], allowed);
            let ours = animated.next(so_far, moved, &stage.body, seconds);
            assert_same!(ours.motion.speed, theirs.speed);
            assert_vectors!(ours.motion.direction, theirs.direction);
            assert_vectors!(ours.turn, theirs.turn);
            prop_assert_eq!(number(animated.handover), adds.handover());
            let last = Vec3::from_array(get(adds.address, 0x3c));
            prop_assert!(animated.moved.translation.abs_diff_eq(last, TOLERANCE), "{:?} here, {last}", animated.moved);
            put(adds.address, 0x3c, animated.moved.translation);
            assert_vectors!(animated.moved.rotation, get::<Vec3>(adds.address, 0x48));

            let (theirs, allowed) = goes_on.next(&game, &stage, seconds, so_far);
            prop_assert_eq!(vec![true; usize::from(handover.update(is_blending))], allowed);
            let ours = go_on(&stage.body, stage.freedom.turns_freely, so_far);
            assert_same!(ours.motion.speed, theirs.speed);
            assert_vectors!(ours.motion.direction, theirs.direction);
            assert_vectors!(ours.turn, theirs.turn);
            prop_assert_eq!(number(handover), goes_on.handover());
        }
        prop_assert!(Parts::is_complete());

        let shape = Shape { highest: &[2], flags: None, zeros: 0..0 };
        act(&stage, || {
            let original = |agent: &Agent| {
                saves::Original::new(&game, [agent.functions[3], agent.functions[4]], agent.address)
            };
            saves::compare(&mut animated, &original(&adds), &mut choices, &shape)?;
            saves::compare(&mut handover, &original(&goes_on), &mut choices, &shape)
        }).0?;
    }
}

/// An animation that turns evenly.
#[derive(Clone, Debug, Default)]
struct MadeUp {
    whole: Whole,
    is_still: bool,
    /// How much it turns in a second.
    turn: Vec3,
    release: Release,
    events: Vec<(Event, f32)>,
    /// The names of the events that the game looked for.
    asked: Vec<String>,
}

const EVENTS: [Event; 9] = [
    Event::CorrectionStart,
    Event::CorrectionEnd,
    Event::TurnCorrectionStart,
    Event::TurnCorrectionEnd,
    Event::Release,
    Event::Footstep(Footstep::Left),
    Event::Footstep(Footstep::Right),
    Event::Footstep(Footstep::SecondLeft),
    Event::Footstep(Footstep::SecondRight),
];

impl MadeUp {
    fn new(choices: &mut Choices) -> Self {
        let duration = if choices.one_in(6) { choices.between(-0.1, 0.1) } else { choices.between(0.05, 3.0) };
        let whole = Whole {
            translation: choices.vector(200.0),
            rotation: choices.angles(),
            velocities: [0; 2].map(|_| choices.vector(300.0)),
            turns: [0; 2].map(|_| choices.vector(4.0)),
            duration,
        };
        let release =
            Release { translation: choices.vector(1.0), velocity: choices.vector(1.0), turn: choices.vector(1.0) };
        let events = EVENTS.into_iter().filter(|_| choices.one_in(2)).collect::<Vec<_>>();
        let events = events.into_iter().map(|event| (event, choices.between(0.0, duration.abs() + 0.1))).collect();
        let turn = Vec3::new(0.0, 0.0, choices.between(-3.0, 3.0));
        Self { whole, is_still: choices.one_in(20), turn, release, events, asked: Vec::new() }
    }
}

impl Clip for MadeUp {
    fn whole(&self) -> Option<Whole> {
        (!self.is_still).then_some(self.whole)
    }

    fn angles_at(&self, seconds: f32) -> Option<Vec3> {
        Some(self.turn * seconds)
    }

    fn release_at(&self, seconds: f32) -> Release {
        let Release { translation, velocity, turn } = self.release;
        Release { translation: translation * seconds, velocity: velocity * seconds, turn: turn * seconds }
    }

    fn event(&self, event: Event) -> Option<f32> {
        self.events.iter().find(|(other, _)| *other == event).map(|(_, seconds)| *seconds)
    }
}

proptest! {
    #![proptest_config(many(20_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn animations_are_understood_in_the_same_way(
        seed: u32,
        settings_seed in prop_oneof![3 => Just(0u32), 1 => any::<u32>()],
    ) {
        /// The game has the turn as a rotation first.
        const TOLERANCE: f32 = 1e-4;
        let mut game = game();
        let settings: ClipSettings = game.settings(settings_seed);
        let replaced = [
            (0x1_403f_8540, answers::scale as *const c_void),
            (0x1_4080_1a40, answers::whole as *const c_void),
            (0x1_407f_fe10, answers::until as *const c_void),
            (0x1_4080_0120, answers::event as *const c_void),
            (0x1_4080_0dc0, answers::release_translation as *const c_void),
            (0x1_4080_0fc0, answers::release_velocity as *const c_void),
            (0x1_4080_11d0, answers::release_turn as *const c_void),
        ];
        for (address, function) in replaced {
            // SAFETY: the stand-ins have the signatures of the originals, and nothing else here needs these.
            unsafe { game.replace(address, function) };
        }
        let mut choices = Choices(Random::new(seed));
        let clip = MadeUp::new(&mut choices);
        // Rounding decides to which side half a turn is.
        let middle = clip.turn * clip.whole.duration * 0.5;
        let halves = [middle, clip.whole.rotation - middle].map(|turn| all_wrapped(turn).abs().max_element());
        prop_assume!(halves.iter().all(|half| *half < PI - 1e-3));
        answers::CLIP.replace(clip.clone());
        let is_corrected = choices.one_in(2);
        let mut idle = Idle::default();
        let nothing = memory(0x10);
        let is_found = call!(
            game, 0x1_4028_5af0, (Address, Address, *mut Idle, bool) -> bool, nothing, nothing, &mut idle, is_corrected
        );
        let ours = candidate(0, &clip, is_corrected, &settings);
        prop_assert_eq!(ours.is_some(), is_found);
        let Some(ours) = ours else { return Ok(()) };
        let asked = answers::CLIP.with_borrow(|clip| clip.asked.clone());
        prop_assert_eq!(asked, EVENTS.map(Event::name));

        let theirs = idle;
        let duration = ours.movement.duration;
        let steps = ours.steps.map(|step| step.unwrap_or(f32::MIN));
        prop_assert_eq!(steps, theirs.steps);
        let ours = Idle::from(&ours);
        prop_assert_eq!((ours.duration, ours.windows), (theirs.duration, theirs.windows));
        prop_assert_eq!(ours.has_release, theirs.has_release);
        const AVERAGE_TURN: usize = 6;
        for (place, (ours, theirs)) in ours.vectors.into_iter().zip(theirs.vectors).enumerate() {
            let [ours, theirs]: [Vec3; 2] = [ours, theirs].map(|Aligned(parts)| parts.into());
            if place == AVERAGE_TURN {
                let [ours, theirs] = [ours, theirs].map(|turn| turn * duration);
                prop_assert!(ours.abs_diff_eq(theirs, TOLERANCE), "{ours} here, {theirs} in the game");
            } else {
                assert_vectors!(ours, theirs);
            }
        }
    }
}
