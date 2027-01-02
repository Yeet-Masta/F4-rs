//! One step after the other in both worlds.

use f4_core::random::Random;
use f4_oracle::game::game;
use f4_physics::{METER, Pose};
use glam::Vec3;

use crate::{
    both::{Kind, any_turn, any_vector, samples},
    worlds,
};

#[test]
#[ignore = "needs the game's executable and its archives"]
fn tmp_look() {
    let game = game();
    let movers = samples(&game, 29, Kind::Solid);
    let mut random = Random::new(11);
    let mut all: Vec<Vec<[f32; 4]>> = vec![Vec::new(); 20];
    for world in 0..60 {
        let mut both = worlds::both(&game);
        for _ in 0..8 {
            let sample = &movers[random.below(movers.len() as u32) as usize];
            both.add(sample, Pose { position: any_vector(&mut random) * 0.7 * METER, rotation: any_turn(&mut random) });
        }
        for index in 0..8 {
            both.set_speed(index, any_vector(&mut random) * 2.0, any_vector(&mut random) * 3.0);
        }
        for step in 0..20 {
            worlds::step(&mut both);
            for index in 0..8 {
                let [ours, theirs] = worlds::states(&both, both.body(index));
                let d = [
                    ours.velocity.distance(theirs.velocity),
                    ours.spin.distance(theirs.spin),
                    ours.last_velocity.distance(theirs.last_velocity),
                    ours.center.distance(theirs.center),
                ];
                if world == 0 && step == 0 {
                    println!("{d:?}\n  {ours:?}\n  {theirs:?}");
                }
                all[step].push(d);
            }
        }
    }
    for (step, all) in all.iter().enumerate() {
        let at = |part: f32| {
            [0, 1, 2, 3].map(|kind| {
                let mut v: Vec<f32> = all.iter().map(|d| d[kind]).collect();
                v.sort_by(f32::total_cmp);
                v[(v.len() as f32 * part) as usize]
            })
        };
        println!("{step}: {:?} {:?} {:?} {:?}", at(0.5), at(0.75), at(0.9), at(0.99));
    }
    let _ = Vec3::ZERO;
}
