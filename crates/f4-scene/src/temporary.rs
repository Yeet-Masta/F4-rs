//! Effects that are only there for a time: how long that is, what they hang on, and how they fade.
//!
//! - [`Follower`] and [`run_time`] are for meshes that are shown once, such as the sparks of a bullet
//! - [`debris`]: pieces that fall off and lie around
//! - [`blood`]: blood on a weapon
//! - [`glow`]: what a magic effect lays over somebody
//! - [`ground`]: meshes that bend with the land below them

pub mod blood;
pub mod debris;
pub mod glow;
pub mod ground;

use f4_core::maths::Transform;
use f4_formats::nif::{Link, Nif};

/// How long an effect with this mesh is there, in seconds: until all that moves in it has come to its end, or else for
/// as long as its impact says.
pub fn lifetime(mesh: &Nif, otherwise: f32) -> f32 {
    /// Nothing is shorter than this.
    const LEAST: f32 = 0.1;
    run_time(mesh).map_or(otherwise, |time| time.max(LEAST))
}

/// The longest time that a controller of a node or shape runs, in seconds. There is none if nothing moves.
///
/// Controllers of shaders do not count, nor do the sequences of a mesh, which have to be started.
pub fn run_time(mesh: &Nif) -> Option<f32> {
    let mut longest = None;
    let mut left = mesh.roots.clone();
    // A file with a circle of nodes must not stop the program.
    for _ in 0..mesh.blocks.len() {
        let Some(link) = left.pop() else { break };
        let Some(block) = mesh.get(link) else { continue };
        left.extend(block.node().iter().flat_map(|node| &node.children));
        let Some(placed) = block.placed() else { continue };
        let times = controllers(mesh, placed.object.controller).filter(|time| *time >= 0.0);
        longest = times.fold(longest, |longest: Option<f32>, time| Some(longest.map_or(time, |other| other.max(time))));
    }
    longest
}

/// How long each controller of an object runs.
fn controllers(mesh: &Nif, first: Link) -> impl Iterator<Item = f32> {
    let get = |link: Link| mesh.get(link)?.controller();
    let all = std::iter::successors(get(first), move |controller| get(controller.next));
    all.take(mesh.blocks.len()).map(|controller| controller.end - controller.start)
}

/// An effect that goes along with something, such as the smoke of a wound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follower {
    /// Its place, as the other thing sees it.
    offset: Transform,
}

impl Follower {
    /// An effect that is at a place in the world now.
    pub fn new(effect: &Transform, thing: &Transform) -> Self {
        Self { offset: thing.inverse() * *effect }
    }

    /// Where it is once the thing is here.
    pub fn place(&self, thing: &Transform) -> Transform {
        let place = *thing * self.offset;
        Transform { scale: place.scale.abs(), ..place }
    }
}

#[cfg(test)]
mod tests {
    use glam::{Mat3, Vec3};

    use super::*;

    #[test]
    fn effects_go_along() {
        let at = |x: f32, angle: f32| Transform {
            rotation: Mat3::from_rotation_z(angle),
            translation: Vec3::new(x, 0.0, 0.0),
            scale: 2.0,
        };
        let follower = Follower::new(&Transform { scale: 1.0, ..at(13.0, 0.0) }, &at(10.0, 0.0));
        // Three units in front of it, which is to the left after a quarter turn.
        let place = follower.place(&at(100.0, std::f32::consts::FRAC_PI_2));
        assert!(place.translation.distance(Vec3::new(100.0, 3.0, 0.0)) < 1e-4);
        assert!((place.scale - 1.0).abs() < 1e-6);
    }
}
