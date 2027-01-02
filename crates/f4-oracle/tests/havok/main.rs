//! The game's own physics engine, Havok, run by tests: what M6 compares its port with.

mod bodies;
mod falling;
mod filters;
mod ground;
mod original;
mod rays;
mod shapes;
mod speed;
mod states;
mod things;

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::{Block, Nif};
use f4_oracle::{data, havok::Motion};
use glam::{Mat3, Quat, Vec3};

/// The time that the tests let pass at once.
const STEP: f32 = 1.0 / 60.0;

/// A place that is not turned.
fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform { translation: Vec3::new(x, y, z), ..Transform::IDENTITY }
}

/// Something at a place that does not move yet.
fn still(place: Transform) -> Motion {
    Motion { place, velocity: Vec3::ZERO, spin: Vec3::ZERO }
}

/// A vector whose parts are all between -1 and 1.
fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
}

fn any_rotation(random: &mut Random) -> Mat3 {
    Mat3::from_quat(Quat::from_scaled_axis(any_vector(random) * 3.0))
}

/// A mesh of the owner's game, by its path.
fn mesh(path: &str) -> Nif {
    let archives = data::archives();
    let found = archives.iter().find_map(|(_, archive)| archive.find(path).map(|entry| archive.read(entry).unwrap()));
    Nif::read(&found.unwrap_or_else(|| panic!("no {path} in the archives"))).unwrap()
}

/// The collision data of a mesh.
fn collision_data(mesh: &Nif) -> impl Iterator<Item = &[u8]> {
    mesh.blocks.iter().filter_map(|block| match block {
        Block::BhkPhysicsSystem(system) => Some(&*system.data),
        _ => None,
    })
}
