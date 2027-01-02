//! Rays that anybody casts in the world of a cell: `bhkWorld::PickObject` of the game and ours.

use f4_core::random::Random;
use f4_oracle::{game::game, shading::Memory};
use f4_physics::{Filter, METER, Physics, Pose, Ray, Sought};
use glam::Vec3;

use crate::{
    bodies::Worlds,
    both::{Kind, any_turn, any_vector, samples},
    original::{NONE, Number, bits},
    stage::prepare,
};

#[test]
#[ignore = "needs the game's executable and its archives"]
fn rays_hit_the_same_body_as_in_the_game() {
    /// Where a `bhkPickData` has the body that was hit.
    const WORLD: usize = 0xc0;
    /// How far apart two hits at the same place may be, in meters.
    const CLOSE: f32 = 0.002;
    let (mut game, mut random) = (game(), Random::new(12));
    prepare(&mut game);
    let samples = [Kind::Solid, Kind::Mesh, Kind::Compound].map(|kind| samples(&game, 97, kind));
    let samples: Vec<_> = samples.into_iter().flatten().collect();
    let (mut hits, mut others, mut elsewhere) = (0, 0, 0);
    for _ in 0..40 {
        let mut worlds = Worlds::new(&game, true, Vec3::ZERO);
        for _ in 0..12 {
            let sample = &samples[random.below(samples.len() as u32) as usize];
            worlds.add(sample, Pose { position: any_vector(&mut random) * 400.0, rotation: any_turn(&mut random) });
        }
        let Worlds { stage, ours, bodies } = &mut worlds;
        // What was added is found after the next step.
        stage.physics.prepare();
        for _ in 0..200 {
            let [from, to] = [(); 2].map(|()| any_vector(&mut random) * 700.0);
            let filter = Filter { layer: 4, group: 0, ..Filter::default() };
            let mut question = Memory::new();
            // SAFETY: the signatures of the constructor of `bhkPickData`, of `PickObject`, of `GetHitFraction` and of
            // `GetBody`, which returns the address of a body in the list of the world.
            let theirs = unsafe {
                type Create = unsafe extern "win64" fn(*mut Memory, u32, *const [f32; 3], *const [f32; 3]);
                let create: Create = game.function(0x1_4010_5f20);
                create(&raw mut *question, bits(filter), &from.to_array(), &to.to_array());
                let pick: unsafe extern "win64" fn(usize, *mut Memory) -> bool = game.function(0x1_41d7_0640);
                pick(stage.address, &raw mut *question).then(|| {
                    assert_eq!(question.get::<usize>(WORLD), stage.physics.memory.address());
                    let part: unsafe extern "win64" fn(*const Memory) -> f32 = game.function(0x1_41d7_2ff0);
                    let body: unsafe extern "win64" fn(*const Memory) -> *const Number = game.function(0x1_41d7_2c70);
                    // A body knows its own number.
                    let number = body(&raw const *question).byte_add(0x60).read();
                    assert_ne!(number, NONE);
                    (number, part(&raw const *question))
                })
            };
            let ours = ours.engine.ray(&Ray { from, to, sought: Sought { filter, layers: None } });
            let ours = ours.map(|hit| {
                let (_, number) = bodies.iter().find(|(key, _)| *key == hit.body).unwrap();
                (*number, hit.point.distance(from) / to.distance(from))
            });
            match (ours, theirs) {
                (Some((own, part)), Some((number, other))) if own == number => {
                    let apart = (part - other).abs() * to.distance(from) / METER;
                    hits += 1;
                    // Through a gap between two triangles, a ray meets something farther behind in one of both.
                    elsewhere += u32::from(apart > CLOSE);
                }
                (None, None) => {}
                _ => others += 1,
            }
        }
    }
    println!("{hits} hits at the same body, {elsewhere} of them elsewhere, and {others} others");
    assert!(hits > 1000 && (others + elsewhere) * 200 < hits, "{hits}, {elsewhere} and {others}");
}
