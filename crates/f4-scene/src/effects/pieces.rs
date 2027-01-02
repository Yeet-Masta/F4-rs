//! Pieces that fall off something, and casings of bullets, when they begin to fly.
//!
//! How many there can be and how they fade is in [`debris`](crate::temporary::debris).

use f4_core::maths::Transform;
use f4_formats::nif::{Block, Link, Nif};
use glam::Vec3;

/// A piece at the moment when it comes off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loose {
    /// Where it is, how it is turned, and how large it is.
    pub place: Transform,
    /// Its speed in the world, in game units in a second.
    pub velocity: Vec3,
    /// How fast it turns about the axes of the world, in radians in a second.
    pub turning: Vec3,
}

/// The node of a mesh whose collision lets it fall, or the root if that is all there is.
///
/// The root of most meshes only says how they fade, so its first child counts. Without a collision on either, it is the
/// second child.
pub fn falling_part(mesh: &Nif) -> Option<Link> {
    let &root = mesh.roots.first()?;
    let children = mesh.get(root).and_then(Block::node).map(|node| node.children.as_slice()).unwrap_or_default();
    let child = |place: usize| children.get(place).copied().filter(|&child| mesh.get(child).is_some());
    let has_collision = |link| {
        let collision = mesh.get(link).and_then(Block::placed).map(|placed| placed.collision);
        collision.is_some_and(|collision| mesh.get(collision).is_some())
    };
    if has_collision(root) {
        return Some(root);
    }
    let Some(first) = child(0) else { return Some(root) };
    if has_collision(first) { Some(first) } else { child(1).or(Some(first)) }
}
