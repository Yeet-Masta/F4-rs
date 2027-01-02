//! Shapes in another size, and several that become one: rays have to meet them at the same places.

use std::sync::Arc;

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::{Block, Nif};
use f4_oracle::game::{Game, game};
use f4_physics::{Body, Bounds, Hit, Layers, METER, Ray, Shape, Sought, System, World, shape::Part};
use f4_scene::collision;
use glam::{Mat3, Quat, Vec3};

use super::{
    havok,
    original::{can_be_joined, joined, meshes, scaled},
    questions::{self, Collision},
};

/// What rays have met.
#[derive(Debug, Default)]
struct Met {
    both: usize,
    nothing: usize,
    /// How often only one of both met something, or something else.
    differs: usize,
    /// How often both met something at the same place, but not of the same surface.
    other_surface: usize,
    farthest: f32,
}

/// Each system of bodies in some meshes.
fn systems(every: usize, mut each: impl FnMut(&str, &[u8])) {
    for (path, _, mesh) in meshes(every, |_| true) {
        let Nif { blocks, .. } = mesh;
        for block in blocks {
            if let Block::BhkPhysicsSystem(system) = block {
                each(&path, &system.data);
            }
        }
    }
}

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
}

fn world() -> World {
    World::new(Layers { collides: [u64::MAX; 64], triggers: 0 })
}

/// Sends rays through two worlds with the same things, in meters, and notes what they meet first.
fn compare(path: &str, ours: &World, theirs: &questions::World, random: &mut Random, met: &mut Met) {
    /// How far apart surfaces can be, in meters. In meshes, the game rounds the corners of solids.
    const SAME: f32 = 0.003;

    let mut bodies = Vec::new();
    let everything = Bounds { min: Vec3::MIN, max: Vec3::MAX };
    ours.bodies_in(everything, Sought::default(), &mut bodies);
    for _ in 0..30 {
        let Some(bounds) = ours.bounds(bodies[random.below(bodies.len() as u32) as usize]) else { continue };
        let target = bounds.center() + any_vector(random) * bounds.half_size();
        let direction = any_vector(random).normalize_or(Vec3::X);
        let way = direction * (bounds.half_size().length() * 2.0 + 10.0);
        let [from, to] = [target - way, target + way];
        let own = ours.ray(&Ray { from, to, sought: Sought::default() });
        let their = theirs.ray(from / METER, to / METER);
        let their = their.iter().min_by(|one, other| one.distance.total_cmp(&other.distance));
        let length = from.distance(to) / METER;
        match (own, their) {
            (None, None) => met.nothing += 1,
            (Some(Hit { distance, surface, .. }), Some(their)) => {
                // Along a ray that only just touches something, the smallest difference is far.
                let off = (distance / METER - their.distance * length) * direction.dot(their.normal);
                // Havok does not say the surface of a body that is one solid piece.
                let is_same = their.surface == 0 || their.surface == surface;
                if off.abs() > SAME {
                    println!("{path}: {off} m apart");
                    met.differs += 1;
                } else {
                    if !is_same {}
                    met.other_surface += usize::from(!is_same);
                    met.both += 1;
                    met.farthest = met.farthest.max(off.abs());
                }
            }
            (Some(_), None) | (None, Some(_)) => {
                println!("{path}: only one of both met something");
                met.differs += 1;
            }
        }
    }
}

fn load(game: &Game, data: &[u8]) -> *const std::ffi::c_void {
    havok::Collision::load(game, data).data()
}

/// Every how many meshes are looked at: all with `F4_ALL`, and otherwise as many as a test has time for.
fn every(usual: usize) -> usize {
    if std::env::var_os("F4_ALL").is_some() { 1 } else { usual }
}

/// The bodies as the game has them in a size, with two errors that ours do not have.
fn with_errors(mut system: System, size: f32) -> System {
    for body in &mut system.bodies {
        match Arc::make_mut(&mut body.shape) {
            // Balls get larger, but their middles stay where they were.
            Shape::Sphere { center, .. } => *center /= size,
            // Parts that had another size already get it once more for the way to them.
            Shape::Compound(parts) => parts.iter_mut().for_each(|Part { place, .. }| place.translation *= place.scale),
            _ => {}
        }
    }
    system
}

#[test]
#[ignore = "needs the game's executable and files"]
fn shapes_in_another_size_are_met_at_the_same_places() {
    /// The game has a class for solids in another size. If a file has one already, its radius comes off twice and it
    /// gets too small by that, and ours does not.
    const SIZED: &[u8] = b"hknpScaledConvexShape";

    let game = game();
    let mut random = Random::new(3);
    let (mut met, mut sized) = (Met::default(), 0);
    systems(every(47), |path, data| {
        if data.windows(SIZED.len()).any(|name| name == SIZED) {
            sized += 1;
            return;
        }
        let system = collision::system(data).unwrap();
        let size = [0.25, 0.8, 1.7, 3.0][random.below(4) as usize];
        let expected = with_errors(system.for_size(size), size);
        let (mut ours, mut theirs) = (world(), questions::World::new(&game));
        let rotation = Mat3::from_quat(Quat::from_scaled_axis(any_vector(&mut random) * 3.0));
        let place = Transform { rotation, translation: any_vector(&mut random) * 500.0, scale: size };
        ours.add(&expected, &place);
        let in_meters = Transform { translation: place.translation / METER, scale: 1.0, ..place };
        theirs.add(Collision(scaled(&game, load(&game, data), size)), &in_meters);
        compare(path, &ours, &theirs, &mut random, &mut met);
    });
    println!("{met:?}, {sized} files left out");
    assert!(met.both > 5000 && met.differs * 500 < met.both && met.other_surface * 1000 < met.both, "{met:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn several_bodies_become_one_of_the_same_shape() {
    let game = game();
    let mut random = Random::new(5);
    let (mut met, mut several) = (Met::default(), 0);
    systems(every(67), |path, data| {
        let system = collision::system(data).unwrap();
        // Solids within a mesh are only made for a moment, and the game goes on using them after that. It crashes then.
        let has_solids = |body: &Body| matches!(&*body.shape, Shape::Mesh(mesh) if !mesh.solids.is_empty());
        let data = load(&game, data);
        // The game looks whether a shape fits into what it makes before it joins any.
        if system.bodies.iter().any(has_solids) || !can_be_joined(&game, data) {
            return;
        }
        let (ours, theirs) = (collision::joined(&system.bodies), joined(&game, data));
        assert_eq!(ours.is_some(), theirs.is_some(), "{path}");
        let Some((body, data)) = ours.zip(theirs) else { return };
        several += usize::from(system.bodies.len() > 1);
        let (mut ours, mut theirs) = (world(), questions::World::new(&game));
        ours.add(&System { bodies: vec![body], joints: Vec::new() }, &Transform::IDENTITY);
        theirs.add(Collision(data), &Transform::IDENTITY);
        compare(path, &ours, &theirs, &mut random, &mut met);
    });
    println!("{met:?}, {several} times of several bodies");
    assert!(
        met.both > 2000 && several > 10 && met.differs * 500 < met.both && met.other_surface * 500 < met.both,
        "{met:?}"
    );
}
