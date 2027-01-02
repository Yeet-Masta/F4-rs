//! Meshes that bend with the land below them, and that can take somebody along, such as what flies up with a lift.

use f4_core::maths::Transform;
use f4_formats::nif::{Block, Link, Nif};
use glam::{Mat3, Vec3};

use crate::temporary::ground::Bend;

/// What an effect asks about the land.
pub trait Land {
    /// How high the land is at a place.
    fn height(&self, place: Vec3) -> f32;
    /// Where the land faces there.
    fn normal(&self, place: Vec3) -> Vec3;
}

/// The bones of a mesh that bend with the land.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bones {
    /// Those that stay over the same place, so that it is enough to look at the land once.
    pub still: Vec<Link>,
    /// Those that animations carry over the land, for which one has to look at every step.
    pub carried: Vec<Link>,
}

impl Bones {
    /// The bones of a mesh. All bones of a shape with several are still, and the parent of a single one is carried.
    pub fn new(mesh: &Nif) -> Self {
        let mut bones = Self::default();
        let Some(&root) = mesh.roots.first() else { return bones };
        let mut left = vec![root];
        // A file with a circle of nodes must not stop the program.
        for _ in 0..mesh.blocks.len() {
            let Some(link) = left.pop() else { break };
            let Some(block) = mesh.get(link) else { continue };
            if let Some(node) = block.node() {
                left.extend(node.children.iter().rev());
            } else {
                bones.add(mesh, block);
            }
        }
        bones
    }

    fn add(&mut self, mesh: &Nif, shape: &Block) {
        match bones_of(mesh, shape) {
            [] => {}
            [bone] => self.carried.extend(parent(mesh, *bone)),
            several => self.still.extend(several),
        }
    }
}

/// The bones that move a shape.
fn bones_of<'a>(mesh: &'a Nif, shape: &Block) -> &'a [Link] {
    let skin = shape.shape().and_then(|shape| mesh.get(shape.geometry.skin));
    match skin {
        Some(Block::BSSkinInstance(skin)) => &skin.bones,
        _ => &[],
    }
}

fn parent(mesh: &Nif, child: Link) -> Option<Link> {
    let has_child = |block: &Block| block.node().is_some_and(|node| node.children.contains(&child));
    mesh.blocks.iter().position(has_child).map(|place| Link(Some(place)))
}

/// Such a mesh in the world.
#[derive(Clone, Debug, PartialEq)]
pub struct Ground {
    /// Where its root is: on the land.
    pub place: Transform,
    /// How long it has been there, in seconds.
    pub age: f32,
    /// How each of the still bones is bent.
    still: Vec<Bend>,
    is_begun: bool,
}

impl Ground {
    /// Begins at the place of somebody, turned as they are. `still` gives the places of the still bones in the world
    /// once the mesh is there.
    ///
    /// Without a sequence that moves it, a mesh is gone at once.
    pub fn new<Bones: IntoIterator<Item = Vec3>>(
        (place, rotation): (Vec3, Mat3),
        has_sequence: bool,
        land: &impl Land,
        still: impl FnOnce(&Transform) -> Bones,
    ) -> Self {
        let place = Transform { rotation, translation: place.with_z(land.height(place)), scale: 1.0 };
        let still = still(&place).into_iter().map(|bone| bend(&place, bone, land)).collect();
        Self { place, age: 0.0, still, is_begun: has_sequence }
    }

    /// Lets time go on, and says whether it is still there.
    #[must_use]
    pub fn update(&mut self, seconds: f32) -> bool {
        self.age += seconds;
        self.is_begun
    }

    /// The player was put somewhere else. It is gone with the next [`update`](Self::update), and a save does not have
    /// it any more.
    pub fn end(&mut self) {
        self.is_begun = false;
    }

    /// How its bones are bent now: first the still ones, then those that are carried over these places.
    pub fn bends(&self, carried: impl IntoIterator<Item = Vec3>, land: &impl Land) -> Vec<Bend> {
        let carried = carried.into_iter().map(|bone| bend(&self.place, bone, land));
        self.still.iter().copied().chain(carried).collect()
    }
}

/// How a bone at a place is bent.
fn bend(mesh: &Transform, bone: Vec3, land: &impl Land) -> Bend {
    Bend::new(mesh, land.height(bone), land.normal(bone))
}

/// Puts a bone where it has to be in its parent, once animations have moved it.
pub fn apply(bend: &Bend, bone: &mut Transform) {
    bone.translation.z += bend.lift;
    bone.rotation = bend.rotation;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Land that rises to the east.
    struct Slope;

    impl Land for Slope {
        fn height(&self, place: Vec3) -> f32 {
            place.x * 0.75
        }

        fn normal(&self, _: Vec3) -> Vec3 {
            Vec3::new(-0.6, 0.0, 0.8)
        }
    }

    #[test]
    fn bones_follow_the_slope() {
        let start = Vec3::new(100.0, 0.0, 999.0);
        let mut ground =
            Ground::new((start, Mat3::IDENTITY), true, &Slope, |place| [place.translation + Vec3::X * 4.0]);
        assert_eq!(ground.place.translation, Vec3::new(100.0, 0.0, 75.0));
        let lifts = |ground: &Ground, x: f32| {
            ground.bends([Vec3::X * x], &Slope).iter().map(|bend| bend.lift).collect::<Vec<_>>()
        };
        assert_eq!(lifts(&ground, 92.0), [3.0, -6.0]);
        assert_eq!(lifts(&ground, 108.0), [3.0, 6.0]);
        assert!(ground.update(1000.0));
        ground.end();
        assert!(!ground.update(0.0));
        assert!(!Ground::new((start, Mat3::IDENTITY), false, &Slope, |_| []).update(0.0));
    }
}
