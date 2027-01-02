//! Sparks, smoke and the like: meshes that are shown once, and that end by themselves.

use f4_core::{
    maths::{Transform, rotation},
    random::Random,
};
use f4_formats::nif::{Block, Link, Nif};
use glam::{Mat3, Vec3};

use crate::{decals::facing, temporary::Follower};

/// A mesh that is shown once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    /// Where it began.
    pub place: Transform,
    /// What it goes along with, if that is still there.
    pub follower: Option<Follower>,
    age: f32,
    lifetime: f32,
    has_begun: bool,
}

/// How long a mesh is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Time {
    /// So many seconds.
    Fixed(f32),
    /// Until all that moves in it has come to its end, or else so many seconds.
    OfMesh(f32),
}

/// Where a burst is that flies into a direction. How it is turned about that is left to chance.
pub fn flying(direction: Vec3, translation: Vec3, scale: f32, random: &mut Random) -> Transform {
    Transform { rotation: facing(direction) * Mat3::from_rotation_z(-random.angle()), translation, scale: scale.abs() }
}

impl Burst {
    /// One that begins as soon as its mesh is loaded. Nothing can begin in a cell that is not fully loaded.
    ///
    /// `thing` is where something is that it goes along with.
    pub fn new(place: Transform, thing: Option<&Transform>) -> Self {
        let follower = thing.map(|thing| Follower::new(&place, thing));
        Self { place, follower, age: 0.0, lifetime: 0.0, has_begun: false }
    }

    /// Its mesh is loaded, so its time begins.
    pub fn begin(&mut self, mesh: &Nif, time: Time) {
        self.lifetime = match time {
            Time::Fixed(seconds) => seconds,
            Time::OfMesh(otherwise) => crate::temporary::lifetime(mesh, otherwise),
        };
        self.has_begun = true;
    }

    /// Starts one of its sequences, which ends at this time of its own. The burst lasts at least as long.
    pub fn play(&mut self, end: f32) {
        self.lifetime = self.lifetime.max(end);
    }

    /// Lets time go on, and says whether it is still there. Before it began, it waits.
    #[must_use]
    pub fn update(&mut self, seconds: f32) -> bool {
        if self.has_begun {
            self.age += seconds;
        }
        !self.has_begun || self.age <= self.lifetime
    }

    /// Where it is now. Without the thing that it went along with, it stays where it was.
    pub fn go_along(&mut self, thing: Option<&Transform>) -> Transform {
        match (self.follower, thing) {
            (Some(follower), Some(thing)) => self.place = follower.place(thing),
            _ => self.follower = None,
        }
        self.place
    }
}

/// The nodes of a mesh that say where its particles fall.
///
/// However the mesh is turned, things have to fall down: see [`downwards`].
pub fn gravities(mesh: &Nif) -> Vec<Link> {
    let mut nodes = Vec::new();
    for block in &mesh.blocks {
        if let Block::NiPSysGravityModifier(gravity) = block
            && mesh.get(gravity.object).is_some()
            && !nodes.contains(&gravity.object)
        {
            nodes.push(gravity.object);
        }
    }
    nodes
}

/// How such a node has to be turned in its parent, which is turned like this in the world.
pub fn downwards(parent: Mat3) -> Mat3 {
    parent.transpose() * rotation::from_axis(Vec3::Y, std::f32::consts::PI)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mesh() -> Nif {
        Nif { blocks: Vec::new(), roots: Vec::new() }
    }

    #[test]
    fn a_burst_waits_for_its_mesh() {
        let mut burst = Burst::new(Transform::IDENTITY, None);
        assert!(burst.update(100.0));
        burst.begin(&mesh(), Time::OfMesh(2.0));
        assert!(burst.update(2.0) && !burst.clone().update(0.5));
        burst.play(3.0);
        assert!(burst.update(1.0) && !burst.update(0.5));
    }

    #[test]
    fn a_burst_stays_where_it_lost_what_it_followed() {
        let at = |x| Transform { translation: Vec3::X * x, ..Transform::IDENTITY };
        let mut burst = Burst::new(at(3.0), Some(&at(1.0)));
        assert_eq!(burst.go_along(Some(&at(10.0))).translation, Vec3::X * 12.0);
        assert_eq!(burst.go_along(None).translation, Vec3::X * 12.0);
        assert_eq!(burst.go_along(Some(&at(50.0))).translation, Vec3::X * 12.0);
    }

    #[test]
    fn things_fall_down_however_a_mesh_is_turned() {
        let parent = Mat3::from_rotation_x(1.0) * Mat3::from_rotation_z(0.5);
        assert!((parent * downwards(parent) * Vec3::Z).distance(-Vec3::Z) < 1e-6);
    }
}
