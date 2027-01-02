//! Places on paths.

use f4_core::random::Random;
use f4_navigation::follow::track::{Nearness, Spot, Track, TrackSettings, Way};
use f4_oracle::{assert_same, game::game};
use glam::Vec3;
use proptest::prelude::*;

use crate::{
    cases,
    original::{Aligned, Choices, assert_vectors, call},
    solution::{Address, any_points, forget_memory, solution},
};

/// A number on a path, which is often that of a point or an end.
pub fn any_mark(choices: &mut Choices, end: f32) -> f32 {
    let mark = choices.between(0.0, end);
    match choices.0.below(6) {
        0 => mark.floor(),
        1 => 0.0,
        2 => end,
        _ => mark,
    }
}

proptest! {
    #![proptest_config(cases(6_000, 100_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn places_on_paths_are_the_same(seed: u32) {
        forget_memory();
        let game = game();
        // With other steps, the original can look for sharp turns without an end.
        let settings: TrackSettings = game.settings(0);
        let mut choices = Choices(Random::new(seed));
        let points = any_points(&mut choices, 9);
        let path = solution(&points);
        let track = Track::new(&points);
        for _ in 0..4 {
            let mark = any_mark(&mut choices, track.end());
            let mut place = Aligned::default();

            let is_there = call!(game, 0x1_4249_dde0, (Address, f32, *mut Aligned) -> bool, path, mark, &mut place);
            prop_assert_eq!(track.position(mark).is_some(), is_there);
            if let Some(position) = track.position(mark) {
                assert_vectors!(position, place);
            }
            let is_there = call!(game, 0x1_4249_e0b0, (Address, f32, *mut Aligned) -> bool, path, mark, &mut place);
            prop_assert_eq!(track.tangent(mark).is_some(), is_there);
            if let Some(tangent) = track.tangent(mark) {
                assert_vectors!(tangent, place);
            }

            let distance = if choices.one_in(5) { choices.between(0.0, 12.0) } else { choices.between(0.0, 700.0) };
            for (way, is_ahead) in [(Way::Ahead, true), (Way::Back, false)] {
                let mut found = -1.0;
                let is_there = call!(
                    game, 0x1_4249_df60, (Address, f32, f32, bool, *mut f32, *mut Aligned, f32) -> bool,
                    path, mark, distance, is_ahead, &mut found, &mut place, 1.0
                );
                let ours = track.at_distance(mark, distance, way, 1.0);
                prop_assert_eq!(ours.is_some(), is_there, "{:?} from {} for {}", way, mark, distance);
                if let Some(Spot { mark, position }) = ours {
                    assert_same!(mark, found);
                    assert_vectors!(position, place);
                }
            }

            // Who gets exactly to a point is a case of its own.
            let to_point = track.length_between(mark, mark.floor() + 1.0);
            let distance = if choices.one_in(5) { to_point } else { distance };
            let mut found = 0.0;
            call!(
                game, 0x1_4249_e9d0, (Address, f32, f32, *mut f32, *mut Aligned),
                path, mark, distance, &mut found, &mut place
            );
            let ours = track.after_walking(mark, distance).unwrap();
            assert_same!(ours.mark, found);
            assert_vectors!(ours.position, place);

            let position = points[choices.0.below(points.len() as u32) as usize].position + choices.vector(200.0);
            for (nearness, address) in [(Nearness::Straight, 0x1_4249_e350), (Nearness::Level, 0x1_4249_e380)] {
                let position = Aligned::from(position);
                // SAFETY: both functions take the same.
                unsafe {
                    game.function::<unsafe extern "win64" fn(Address, &Aligned, f32, *mut f32, *mut Aligned)>(address)(
                        path, &position, mark, &mut found, &mut place,
                    );
                }
                let ours = track.closest(Vec3::from(position), mark, nearness);
                prop_assert_eq!((ours.mark, ours.position), (found, place.into()), "{:?} from {} at {:?} of {:?}", nearness, mark, position, points);
            }

            let to = any_mark(&mut choices, track.end());
            let length = call!(game, 0x1_4249_d410, (Address, f32, f32) -> f32, path, mark, to);
            assert_same!(track.length_between(mark, to), length);

            let radius = call!(game, 0x1_4249_f6e0, (Address, f32, f32) -> f32, path, mark, distance);
            assert_same!(track.sharpest_turn(mark, distance, &settings).unwrap_or(f32::MAX), radius);
        }
    }
}
