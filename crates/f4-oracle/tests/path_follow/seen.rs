//! Somebody without the correction of an animation.

use std::{cell::Cell, ffi::c_void};

use f4_core::random::Random;
use f4_navigation::{
    follow::seen::{self, Correcting},
    walk::{Body, angles::all_wrapped},
};
use f4_oracle::game::game;
use glam::Vec3;
use proptest::prelude::*;

use crate::{
    cases,
    original::{Aligned, Choices, assert_vectors, call},
    solution::{Address, forget_memory, memory, object, put},
    world::{Parts, World, act, is_close},
};

thread_local! {
    /// The closest place of the path, and the parts that know the correction and the path.
    static CLOSEST: Cell<Option<Vec3>> = const { Cell::new(None) };
    static PARTS: Cell<[Address; 2]> = const { Cell::new([std::ptr::null_mut(); 2]) };
}

unsafe extern "win64" fn closest(_: Address, _: Address, _: *mut f32, place: *mut [f32; 3], _: Address) -> bool {
    if let Some(found) = CLOSEST.get() {
        // SAFETY: the game passes a place for a point.
        unsafe { place.write(found.to_array()) };
    }
    CLOSEST.get().is_some()
}

unsafe extern "win64" fn part(_: Address, name: usize) -> Address {
    const CORRECTION: usize = 0x1_4659_4740;
    const PATH: usize = 0x1_4659_48e0;
    let [correction, path] = PARTS.get();
    match name {
        CORRECTION => correction,
        PATH => path,
        _ => std::process::abort(),
    }
}

proptest! {
    #![proptest_config(cases(3_000, 200_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn corrections_are_left_out_in_the_same_way(seed: u32) {
        forget_memory();
        let mut game = game();
        let parts = Parts::new(&mut game);
        let mut choices = Choices(Random::new(seed));
        let near = choices.vector(500.0);
        let mut world = World::new(&mut choices, seed, near);
        let angles = |choices: &mut Choices| Vec3::new(choices.between(-1.0, 1.0), choices.between(-0.5, 0.5), choices.angle());
        world.body.angles = angles(&mut choices);
        world.body.motion.direction = angles(&mut choices);
        let correcting = Correcting {
            angles: angles(&mut choices),
            translation: choices.vector(50.0),
            velocity: choices.vector(200.0),
            turn: choices.between(-3.0, 3.0),
        };

        // These are the game's own functions for what it has at 8 of a `MovementTweenerArbiter`.
        let functions = [(1, 0x1_424f_6970_usize), (2, 0x1_424f_69c0), (3, 0x1_424f_6a50)];
        let arbiter = object(&functions.map(|(number, address)| (number, address as *const c_void)));
        put(arbiter, 8, [correcting.translation, correcting.angles, correcting.velocity].map(|vector| vector.to_array()));
        put(arbiter, 0x2c, correcting.turn);
        PARTS.set([arbiter, object(&[(16, closest as *const c_void)])]);
        let found = choices.one_in(2).then(|| near + choices.vector(50.0));
        CLOSEST.set(found);
        let owner = memory(0x20);
        put(owner, 0, parts.state);
        put(owner, 0x10, object(&[(3, part as *const c_void)]));
        // SAFETY: a part of the object.
        let state = unsafe { owner.byte_add(8) };
        /// What `IMovementState` answers about somebody.
        macro_rules! body {
            ($($number:literal),*; $speed:literal) => {
                act(&world, &game, || {
                    let vectors = [$({
                        let mut place = Aligned::default();
                        call!(game, $number, (Address, &mut Aligned), state, &mut place);
                        Vec3::from(place)
                    }),*];
                    (vectors, call!(game, $speed, (Address) -> f32, state))
                }).0
            };
        }
        let compare = |ours: Body, ([position, angles, turn, direction], speed): ([Vec3; 4], f32)| {
            /// Rotations come from another formula for sines in the game.
            const TOLERANCE: f32 = 2e-3;
            prop_assert!(is_close(ours.position, position, 0.2), "{:?} here, {:?} in the game", ours.position, position);
            for (ours, theirs) in [(ours.angles, angles), (ours.motion.direction, direction)] {
                let difference = all_wrapped(ours - theirs);
                prop_assert!(is_close(difference, Vec3::ZERO, TOLERANCE), "{:?} here, {:?} in the game", ours, theirs);
            }
            assert_vectors!(ours.turn, turn);
            prop_assert!((ours.motion.speed - speed).abs() < 0.2, "{} here, {} in the game", ours.motion.speed, speed);
            Ok(())
        };
        let theirs = body!(0x1_4254_d950, 0x1_4254_dc00, 0x1_4254_dfd0, 0x1_4254_e0c0; 0x1_4254_ddb0);
        compare(seen::uncorrected(&world.body, &correcting), theirs)?;
        let theirs = body!(0x1_4254_e980, 0x1_4254_ea40, 0x1_4254_ee50, 0x1_4254_ef50; 0x1_4254_ec30);
        compare(seen::on_path(&world.body, &correcting, found), theirs)?;
    }
}
