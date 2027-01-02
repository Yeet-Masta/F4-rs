//! How many questions a second our world answers, and the game's.

use std::time::Instant;

use f4_core::{maths::Transform, random::Random};
use f4_formats::{archive::Archive, nif::Nif};
use f4_oracle::{data, game::game};
use f4_physics::{METER, Pose, Ray, Shape, Sought, Sweep, World};
use f4_scene::collision;
use glam::{Quat, Vec3};

use super::{
    any_rotation, any_vector, collision_data, ground,
    original::{self, Collision, Nearest},
    shapes::{in_units, layers},
};

/// Run it with `--release --nocapture`. Numbers of a build for debug say nothing.
#[test]
#[ignore = "needs the game's executable and files"]
fn questions_in_a_second() {
    const MESHES: usize = 400;
    const QUESTIONS: usize = 50_000;
    /// Half the size of the space in which the meshes are, in meters. It is about that of a loaded cell.
    const SPACE: f32 = 30.0;

    let game = game();
    game.havok();
    let mut random = Random::new(1);
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    let paths = archive.entries().iter().filter(|entry| {
        let path = data::path_of(entry).to_ascii_lowercase();
        path.starts_with(r"meshes\architecture") && path.ends_with(".nif")
    });
    let meshes = paths.step_by(7).filter_map(|entry| Nif::read(&archive.read(entry).unwrap()).ok());
    let collisions: Vec<_> =
        meshes.flat_map(|mesh| collision_data(&mesh).map(<[u8]>::to_vec).collect::<Vec<_>>()).take(MESHES).collect();
    assert_eq!(collisions.len(), MESHES, "there are fewer meshes");
    let collisions = collisions.into_iter().map(|data| {
        let translation = any_vector(&mut random) * SPACE;
        (data, Transform { rotation: any_rotation(&mut random), translation, scale: 1.0 })
    });
    let collisions: Vec<_> = collisions.collect();

    let start = Instant::now();
    let systems: Vec<_> = collisions.iter().map(|(data, _)| collision::system(data).unwrap()).collect();
    let read = start.elapsed();
    let start = Instant::now();
    let mut ours = World::new(layers());
    for (system, (_, place)) in systems.iter().zip(&collisions) {
        ours.add(system, &in_units(place));
    }
    println!("{MESHES} meshes: read in {read:?}, added in {:?}", start.elapsed());
    let mut theirs = original::World::new(&game);
    for (data, place) in &collisions {
        theirs.add(Collision::load(&game, data), place);
    }

    let ways: Vec<_> = (0..QUESTIONS).map(|_| [(); 2].map(|()| any_vector(&mut random) * SPACE)).collect();
    let measure = |name: &str, ask: &mut dyn FnMut(Vec3, Vec3) -> bool| {
        let start = Instant::now();
        let hits = ways.iter().filter(|[from, to]| ask(*from, *to)).count();
        println!("{name}: {:.0} a second, {hits} of {QUESTIONS} hit", QUESTIONS as f64 / start.elapsed().as_secs_f64());
        hits
    };
    let mut nearest = Nearest::new();
    let their_hits = measure("rays, the game", &mut |from, to| theirs.first(&mut nearest, from, to).is_some());
    let our_hits = measure("rays, ours", &mut |from, to| {
        ours.ray(&Ray { from: from * METER, to: to * METER, sought: Sought::default() }).is_some()
    });
    assert!(our_hits.abs_diff(their_hits) * 1000 < QUESTIONS, "{our_hits} and {their_hits} hit");

    let radius = 0.3;
    let ball = original::ball(&game, radius);
    measure("moving balls with all hits, the game", &mut |from, to| {
        !theirs.sweep(ball, &Transform { translation: from, ..Transform::IDENTITY }, to).is_empty()
    });
    let shape = Shape::Sphere { center: Vec3::ZERO, radius: radius * METER };
    let sweep = |from: Vec3, to: Vec3| Sweep {
        shape: &shape,
        from: Pose { position: from * METER, rotation: Quat::IDENTITY },
        to: to * METER,
        sought: Sought::default(),
    };
    let mut hits = Vec::new();
    measure("moving balls with all hits, ours", &mut |from, to| {
        hits.clear();
        ours.sweep_all(&sweep(from, to), &mut hits);
        !hits.is_empty()
    });
    measure("moving balls with the first hit, ours", &mut |from, to| ours.sweep(&sweep(from, to)).is_some());
}

/// The ground of 25 cells, as the game has it loaded around the player.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn questions_about_ground_in_a_second() {
    const QUESTIONS: usize = if cfg!(debug_assertions) { 5_000 } else { 50_000 };
    /// Half of the 25 cells, in meters.
    const SPACE: f32 = 140.0;
    let usual = ground::grounds()
        .iter()
        .filter(|ground| ground.cell.hidden_quarters == 0 && ground.land.collision.is_empty())
        .skip(5000)
        .step_by(700);
    let places = (-2..=2).flat_map(|x| (-2..=2).map(move |y| [x, y]));
    let grounds = usual.cloned().zip(places).map(|(mut ground, place)| {
        ground.cell.position = place;
        ground
    });
    let grounds: Vec<_> = grounds.collect();
    assert_eq!(grounds.len(), 25);
    let mut game = game();
    game.havok();
    original::set_layers(&game, &layers());
    let start = Instant::now();
    let mut ours = World::new(layers());
    for ground in &grounds {
        let system = collision::ground(&ground.cell, &ground.land, ground::HEIGHT, ground::surface).unwrap();
        ours.add(&system, &Transform::IDENTITY);
    }
    println!("the ground of 25 cells: made and added in {:?}", start.elapsed());
    let collisions: Vec<_> = grounds.iter().map(|ground| ground::original(&mut game, ground)).collect();
    let mut theirs = original::World::new(&game);
    collisions.into_iter().for_each(|collision| theirs.add(collision, &Transform::IDENTITY));

    let mut random = Random::new(1);
    let mut from_above = || (any_vector(&mut random) * SPACE).with_z(random.between(200.0, 600.0));
    let ways: Vec<_> = (0..QUESTIONS).map(|_| (from_above(), from_above().with_z(-100.0))).collect();
    let measure = |name: &str, ask: &mut dyn FnMut(Vec3, Vec3) -> bool| {
        let start = Instant::now();
        let hits = ways.iter().filter(|(from, to)| ask(*from, *to)).count();
        println!("{name}: {:.0} a second, {hits} of {QUESTIONS} hit", QUESTIONS as f64 / start.elapsed().as_secs_f64());
        hits
    };
    let mut nearest = Nearest::new();
    let their_hits = measure("rays, the game", &mut |from, to| theirs.first(&mut nearest, from, to).is_some());
    let our_hits = measure("rays, ours", &mut |from, to| {
        ours.ray(&Ray { from: from * METER, to: to * METER, sought: Sought::default() }).is_some()
    });
    assert!(our_hits.abs_diff(their_hits) * 1000 < QUESTIONS, "{our_hits} and {their_hits} hit");
    let shape = Shape::Sphere { center: Vec3::ZERO, radius: 0.3 * METER };
    let ball = original::ball(&game, 0.3);
    measure("moving balls with all hits, the game", &mut |from, to| {
        !theirs.sweep(ball, &Transform { translation: from, ..Transform::IDENTITY }, to).is_empty()
    });
    let sweep = |from: Vec3, to: Vec3| Sweep {
        shape: &shape,
        from: Pose { position: from * METER, rotation: Quat::IDENTITY },
        to: to * METER,
        sought: Sought::default(),
    };
    measure("moving balls with all hits, ours", &mut |from, to| {
        let mut hits = Vec::new();
        ours.sweep_all(&sweep(from, to), &mut hits);
        !hits.is_empty()
    });
}
