//! Looking at things.

use f4_core::random::Random;
use f4_navigation::{
    follow::facing::{FacingSettings, LookAt},
    walk::angles::all_wrapped,
};
use f4_oracle::game::game;
use glam::Vec3;
use proptest::prelude::*;

use crate::{
    cases,
    original::{Choices, call},
    solution::{Address, forget_memory},
    world::{Parts, World, act, any_target, is_close, target_of_game},
};

proptest! {
    #![proptest_config(cases(20_000, 1_000_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn things_are_looked_at_in_the_same_way(seed: u32, settings_seed in prop_oneof![Just(0u32), any::<u32>()]) {
        /// The game's own arc tangent is a rough one. Near the zenith, the last bit of a sine makes even more.
        const TOLERANCE: f32 = 1e-4;
        const STEEP_TOLERANCE: f32 = 1e-3;
        forget_memory();
        let mut game = game();
        let settings: FacingSettings = game.settings(settings_seed);
        let parts = Parts::new(&mut game);
        let mut choices = Choices(Random::new(seed));
        let near = choices.vector(500.0);
        let mut world = World::new(&mut choices, seed, near);
        world.change(&mut choices);
        world.body.angles = choices.angles();
        world.viewer.angles = if choices.one_in(3) { world.body.angles } else { choices.angles() };
        world.viewer.leans = choices.one_in(2);
        let mut target = any_target(&mut choices, near);
        if choices.one_in(6) {
            // What is right before the eyes has no direction.
            let eyes = if choices.one_in(2) { world.viewer.position } else { near + Vec3::Z * world.viewer.height };
            target.at = LookAt::Point(eyes + choices.vector(0.5));
        }
        let theirs = target_of_game(Some(&target));

        let mut angles = [0.0_f32; 3];
        act(&world, &game, || call!(
            game, 0x1_4253_46d0, (&[u32; 7], Address, &mut [f32; 3]), &theirs, parts.state, &mut angles
        ));
        let (body, viewer) = (&world.body, &world.viewer);
        let ours = target.angles(body, viewer, &settings);
        let off = all_wrapped(ours - Vec3::from(angles));
        let is_same = off.z.abs() <= TOLERANCE && is_close(off, Vec3::ZERO, STEEP_TOLERANCE);
        prop_assert!(is_same, "{ours} here, {angles:?} in the game");

        // The edge of what is tolerated is where the two arc tangents can differ.
        let to_edge = |edge: f32| (f4_navigation::walk::angles::wrapped(ours.z - body.angles.z) - edge).abs();
        prop_assume!(to_edge(target.right) > TOLERANCE && to_edge(-target.left) > TOLERANCE);
        let is_met = act(&world, &game, || call!(
            game, 0x1_4253_4a00, (&[u32; 7], Address) -> bool, &theirs, parts.state
        )).0;
        prop_assert_eq!(target.is_met(body, viewer, &settings), is_met);
    }
}
