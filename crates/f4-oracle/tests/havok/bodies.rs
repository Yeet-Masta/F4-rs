//! Bodies and joints in the collision of the owner's meshes, against those that the game makes of it.

use std::sync::atomic::{AtomicUsize, Ordering};

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::{Block, Nif};
use f4_oracle::{data, game::game};
use f4_physics::{
    Body, METER, Motion, System,
    body::{Joint, Limit},
};
use f4_scene::collision;
use glam::{Mat3, Quat};

use super::{
    any_rotation, any_vector,
    original::{Collision, World},
    shapes::each_collision,
};

/// Mods and add-ons can have more.
#[test]
#[ignore = "needs the game's files"]
fn the_collision_of_every_mesh_can_be_read() {
    const IN_THE_BASE_GAME: usize = 179_892;
    let count = AtomicUsize::new(0);
    data::check_archived(".nif", |_, contents| {
        // Some are of newer versions, which the game does not read either.
        let Ok(mesh) = Nif::read(&contents) else { return Ok(()) };
        for block in &mesh.blocks {
            if let Block::BhkPhysicsSystem(found) | Block::BhkRagdollSystem(found) = block {
                collision::system(&found.data).map_err(|error| error.to_string())?;
                count.fetch_add(1, Ordering::Relaxed);
            }
        }
        Ok(())
    });
    let count = count.into_inner();
    assert!(count >= IN_THE_BASE_GAME, "only {count} were read");
}

/// Where a body of a system is in the world, in meters.
fn place_of(body: &Body, system: &Transform) -> Transform {
    let rotation = Mat3::from_quat(body.pose.rotation);
    *system * Transform { rotation, translation: body.pose.position / METER, scale: 1.0 }
}

/// How far two numbers are apart, compared with the larger one.
fn off(one: f32, other: f32) -> f32 {
    (one - other).abs() / one.abs().max(other.abs()).max(1e-6)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn bodies_are_where_and_as_heavy_as_in_the_game() {
    /// The game keeps inertia and mass with 8 bits after the first one.
    const ROUNDING: f32 = 1.0 / 128.0;

    let game = game();
    assert!((game.havok().scale() * METER - 1.0).abs() < 1e-6, "the game has other meters");
    let mut random = Random::new(1);
    let [mut fixed, mut moved, mut dynamic] = [0; 3];
    each_collision(31, 0, |path, contents| {
        let place =
            Transform { rotation: any_rotation(&mut random), translation: any_vector(&mut random) * 50.0, scale: 1.0 };
        let system = collision::system(contents).unwrap();
        let mut world = World::new(&game);
        world.add(Collision::load(&game, contents), &place);
        for (index, body) in system.bodies.iter().enumerate() {
            let (ours, theirs) = (place_of(body, &place), world.place(index));
            assert!(ours.translation.abs_diff_eq(theirs.translation, 1e-3), "{path}: {ours:?} and {theirs:?}");
            assert!(ours.rotation.abs_diff_eq(theirs.rotation, 2e-3), "{path}: {ours:?} and {theirs:?}");
            let motion = world.motion(index);
            assert_eq!(body.motion == Motion::Fixed, motion.is_none(), "{path}, body {index}");
            let Some(motion) = motion else {
                fixed += 1;
                continue;
            };
            if body.motion == Motion::Keyframed {
                assert_eq!(motion.inverse_mass, 0.0, "{path}, body {index}");
                moved += 1;
                continue;
            }
            dynamic += 1;
            let mass = body.mass;
            let inertia = mass.inertia.unwrap() / METER / METER;
            assert!(off(mass.kilograms.recip(), motion.inverse_mass) < ROUNDING, "{path}: {mass:?}, {motion:?}");
            let center = ours.point(mass.center / METER);
            assert!(center.abs_diff_eq(motion.center, 2e-3), "{path}: {center} and {motion:?}");
            let axes = Mat3::from_quat(Quat::from_mat3(&ours.rotation) * mass.axes);
            assert!(axes.abs_diff_eq(Mat3::from_quat(motion.axes), 5e-3), "{path}: {axes} and {motion:?}");
            for axis in 0..3 {
                let is_same = off(inertia[axis].recip(), motion.inverse_inertia[axis]) < ROUNDING;
                assert!(is_same, "{path}: {inertia} and {motion:?}");
            }
        }
    });
    println!("{fixed} fixed, {moved} moved by the game, {dynamic} dynamic");
    assert!(fixed > 2000 && moved > 10 && dynamic > 50, "there are too few bodies");
}

/// Where a joint is in the world, by its first and its second body.
fn ends(system: &System, joint: &Joint) -> [Transform; 2] {
    let (first, second) = joint.bodies;
    let bodies = [Some(first), second].map(|body| body.map(|body| system.bodies[body].pose).unwrap_or_default());
    std::array::from_fn(|end| {
        let transform = |pose: f4_physics::Pose| Transform {
            rotation: Mat3::from_quat(pose.rotation),
            translation: pose.position,
            scale: 1.0,
        };
        transform(bodies[end]) * transform(joint.frames[end])
    })
}

/// How far the places of a joint are apart in meters, along the axes that it holds.
fn gap(system: &System, joint: &Joint) -> f32 {
    let [first, second] = ends(system, joint);
    let way = first.rotation.transpose() * (second.translation - first.translation) / METER;
    let is_held = |axis: &usize| joint.slide[*axis] == Limit::Locked;
    (0..3).filter(is_held).map(|axis| way[axis].abs()).fold(0.0, f32::max)
}

/// What a joint holds together should be together in the file, and its angles within their limits. That is so for most, but
/// not where somebody has put the bodies into a pose, as for skeletons that lie somewhere.
#[test]
#[ignore = "needs the game's files"]
fn joints_hold_what_they_are_made_for() {
    let [mut joints, mut together, mut swapped_together, mut angles, mut within] = [0; 5];
    each_collision(4, 0, |_, contents| {
        let system = collision::system(contents).unwrap();
        let held = system.joints.iter().filter(|joint| joint.length.is_none() && joint.bodies.1.is_some());
        for joint in held {
            joints += 1;
            together += u32::from(gap(&system, joint) < 0.05);
            let [first, second] = joint.frames;
            swapped_together += u32::from(gap(&system, &Joint { frames: [second, first], ..*joint }) < 0.05);
            let [first, second] = ends(&system, joint);
            for lean in joint.lean.iter().flatten() {
                let [one, other] = [first.rotation.col(lean.axes[0].into()), second.rotation.col(lean.axes[1].into())];
                let angle = one.dot(other).clamp(-1.0, 1.0).acos();
                angles += 1;
                within += u32::from((lean.angles.0 - 0.02..=lean.angles.1 + 0.02).contains(&angle));
            }
        }
    });
    println!("{together} of {joints} joints are together, {swapped_together} if the frames are swapped");
    println!("{within} of {angles} angles are within their limits");
    assert!(joints > 50 && together * 10 > joints * 7 && swapped_together * 2 < together, "the frames are wrong");
    assert!(angles > 20 && within * 10 > angles * 9, "the angles are wrong");
}
