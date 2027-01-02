//! What the game's own cloth does in tests, before ours is compared with it.

use f4_core::{maths::Transform, random::Random};
use f4_oracle::game::game;
use glam::Vec3;

use super::{CLOTHING, STEP, any_place};

#[test]
#[ignore = "needs the game's executable and files"]
fn every_cloth_hangs_on_its_bones_and_comes_to_rest() {
    /// Three seconds.
    const STEPS: usize = 180;
    /// How far a particle goes at most from where the file has it.
    const FURTHEST: f32 = 10.0;
    /// How far it still goes in each step at most. Some hair and coats never hang quite still.
    const RESTLESS: f32 = 5.0;
    /// This one stretches, as its bones have next to nothing that holds it.
    const STRETCHES: &str = r"Meshes\Clothes\Lorenzo\FOutfit.nif";

    let game = game();
    let mut count = 0;
    for clothing in &*CLOTHING {
        let place = Transform { translation: Vec3::new(100.0, 200.0, 300.0), ..Transform::IDENTITY };
        for mut cloth in clothing.wear(&game, &place).cloths {
            let start = cloth.particles();
            for _ in 0..STEPS {
                cloth.begin_frame([0.0; 2], STEP, STEP, 1);
                cloth.step(STEP);
            }
            let end = cloth.particles();
            let way = furthest(&start.positions, &end.positions);
            assert!(way > 0.01, "{} does not move at all", clothing.path);
            let last_way = furthest(&end.positions, &end.previous);
            assert!(last_way < RESTLESS, "{} still moves by {last_way}", clothing.path);
            assert!(way < FURTHEST || clothing.path == STRETCHES, "{} is {way} away", clothing.path);
            count += 1;
        }
    }
    let files: usize = CLOTHING.iter().map(|clothing| clothing.meshes).sum();
    println!("{count} different cloths in {files} meshes");
    assert!(count >= 150, "only {count}");
}

/// How far two places for the same particle are apart at most.
fn furthest(one: &[Vec3], other: &[Vec3]) -> f32 {
    let ways = one.iter().zip(other).map(|(one, other)| one.distance(*other));
    // Not a number is further than everything.
    ways.fold(0.0, |most, way| if way <= most { most } else { way })
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_state_gives_the_same_step() {
    let game = game();
    let mut random = Random::new(1);
    for clothing in CLOTHING.iter().step_by(10) {
        let place = any_place(&mut random);
        let [one, other] = [(); 2].map(|()| clothing.wear(&game, &place).cloths);
        for (mut one, mut other) in one.into_iter().zip(other) {
            for _ in 0..20 {
                for cloth in [&mut one, &mut other] {
                    cloth.begin_frame([0.0; 2], STEP, STEP, 1);
                    cloth.step(STEP);
                }
                assert_eq!(one.particles(), other.particles(), "{}", clothing.path);
            }
        }
    }
}
