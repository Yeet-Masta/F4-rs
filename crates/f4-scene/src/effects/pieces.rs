//! Pieces that fall off something, and casings of bullets, when they begin to fly.
//!
//! How many there can be and how they fade is in [`debris`](crate::temporary::debris).

use f4_core::maths::Transform;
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

/// What the model of a piece consists of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model<'a> {
    /// Whether its root is there so that it can fade, and has the real root below it.
    pub fades: bool,
    /// Whether its root has a collision.
    pub has_collision: bool,
    /// Whether each child of its root has a collision. Children can be missing.
    pub children: &'a [Option<bool>],
}

/// The part of a model whose collision lets it fall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Its root.
    Root,
    /// The child of its root with this place.
    Child(usize),
}

impl Model<'_> {
    /// Which part falls, and takes the rest along. Nothing if the part is missing.
    pub fn falling_part(&self) -> Option<Part> {
        let has_child = |place: usize| self.children.get(place).is_some_and(Option::is_some);
        if self.fades {
            return has_child(0).then_some(Part::Child(0));
        }
        if self.has_collision || !has_child(0) {
            return Some(Part::Root);
        }
        let second_falls = self.children[0] == Some(false) && has_child(1);
        Some(Part::Child(usize::from(second_falls)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_part_with_a_collision_falls() {
        let model = |children| Model { fades: false, has_collision: false, children };
        assert_eq!(model(&[]).falling_part(), Some(Part::Root));
        assert_eq!(model(&[Some(true), Some(true)]).falling_part(), Some(Part::Child(0)));
        assert_eq!(model(&[Some(false), Some(false)]).falling_part(), Some(Part::Child(1)));
        assert_eq!(model(&[Some(false)]).falling_part(), Some(Part::Child(0)));
        assert_eq!(Model { fades: true, ..model(&[None]) }.falling_part(), None);
    }
}
