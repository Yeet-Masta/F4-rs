//! Searches for a place: to flee, to keep away, to get out of danger, to draw back, and to get behind somebody.

use f4_ai::combat::ways::{
    Danger, DrawBack, EscapeSettings, Flee, GetBehind, KeepAway, KeepHeading, LeaveDanger, Request, Usual,
};
use f4_core::{maths::Sphere, random::Random};
use f4_navigation::Walker;
use glam::Vec3;

use crate::looking::{HEALTH, any_dangers, compare_kind, compare_one, vector};

/// Somebody to keep away from, and how far.
fn any_enemy(request: &Request, random: &mut Random) -> KeepAway {
    let start = request.path.start.position;
    let offset = Vec3::from_array(std::array::from_fn(|_| random.signed_unit())) * Vec3::new(400.0, 400.0, 50.0);
    KeepAway { from: start + offset, distance: [200.0, 600.0, 1500.0][random.below(3) as usize] }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn who_keeps_away_goes_the_same_way() {
    compare_kind(|case, counts, request, walker, random| {
        let mut away = any_enemy(request, random);
        let mut words = vector(8, away.from).to_vec();
        words.push((0x14, away.distance.to_bits()));
        compare_one(case, counts, request, walker, &mut away, &Usual, 0x1_4121_f840, &words);
    });
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn who_flees_goes_the_same_way() {
    compare_kind(|case, counts, request, walker, random| {
        let (away, dangers) = (any_enemy(request, random), any_dangers(request, random));
        let Walker { moves, radius, .. } = *walker;
        let mut words = vector(8, away.from).to_vec();
        words.push((0x14, away.distance.to_bits()));
        // Without a path to follow, the game counts with a speed of 1.
        let mut flee = Flee { away, danger: &dangers, meshes: &case.ground.meshes, moves, radius, speed: 1.0 };
        compare_one(case, counts, request, walker, &mut flee, &Usual, 0x1_4114_8350, &words);
    });
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn who_leaves_danger_goes_the_same_way() {
    compare_kind(|case, counts, request, walker, random| {
        let settings: EscapeSettings = case.ground.game.settings(0);
        let dangers = any_dangers(request, random);
        let Walker { radius, .. } = *walker;
        let here = Sphere { center: request.path.start.position, radius };
        let score_now = dangers.score(here, settings.seconds).max(0.1);
        let words = [(8, score_now.to_bits()), (0xc, HEALTH.to_bits())];
        let mut leave = LeaveDanger { danger: &dangers, score_now, radius, settings: &settings };
        compare_one(case, counts, request, walker, &mut leave, &Usual, 0x1_410e_bcc0, &words);
    });
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn who_draws_back_goes_the_same_way() {
    compare_kind(|case, counts, request, walker, random| {
        let settings: EscapeSettings = case.ground.game.settings(0);
        let heading = random.unit() * std::f32::consts::TAU;
        let KeepAway { distance, .. } = any_enemy(request, random);
        let away = KeepAway { from: request.path.goal.position, distance };
        let mut back = DrawBack { start: request.path.start.position, away, settings: &settings };
        let words = [(0x20, distance.to_bits()), (0x28 + 0x18, heading.to_bits())];
        let manner = KeepHeading { heading, settings: &settings };
        compare_one(case, counts, request, walker, &mut back, &manner, 0x1_4086_d350, &words);
    });
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn who_gets_behind_somebody_goes_the_same_way() {
    compare_kind(|case, counts, request, walker, random| {
        let KeepAway { distance, .. } = any_enemy(request, random);
        let away = KeepAway { from: request.path.goal.position, distance };
        let mut behind = GetBehind { start: request.path.start.position, away };
        let words = [(0x20, distance.to_bits())];
        compare_one(case, counts, request, walker, &mut behind, &Usual, 0x1_4112_c380, &words);
    });
}
