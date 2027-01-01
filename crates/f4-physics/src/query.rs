//! Questions about what is where.

use glam::Vec3;

use crate::{
    BodyKey,
    body::{Filter, Pose},
    shape::{Bounds, Shape},
};

/// Which layers see each other, as the plugins say. There can be 64.
///
/// It is the same for a whole game, so an engine gets it when its world is made, and no question has to bring it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layers {
    /// One bit for each layer that a layer collides with.
    pub collides: [u64; 64],
    /// The layers that only notice what touches them, and stop nothing.
    pub triggers: u64,
}

/// What a question is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sought {
    /// Finds what a body with this filter would collide with.
    pub filter: Filter,
    /// Finds these layers instead of those that the filter's layer collides with, one bit for each.
    pub layers: Option<u64>,
}

/// A straight line that is followed until something is in the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    /// Where it starts.
    pub from: Vec3,
    /// Where it ends at the latest.
    pub to: Vec3,
    /// What can be in the way.
    pub sought: Sought,
}

/// A shape that is moved along a straight line until something is in the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweep<'a> {
    /// The shape.
    pub shape: &'a Shape,
    /// Where it starts.
    pub from: Pose,
    /// Where it ends at the latest. It does not turn.
    pub to: Vec3,
    /// What can be in the way.
    pub sought: Sought,
}

/// A shape whose neighbors are asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near<'a> {
    /// The shape.
    pub shape: &'a Shape,
    /// Where it is.
    pub pose: Pose,
    /// How far away they can be.
    pub distance: f32,
    /// What counts.
    pub sought: Sought,
}

/// What a question found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The body.
    pub body: BodyKey,
    /// Where its surface is met, in the world.
    pub point: Vec3,
    /// The direction away from its surface there.
    pub normal: Vec3,
    /// How far it is from where the question starts: along the line, or from surface to surface.
    pub distance: f32,
    /// The number of the surface's [material](crate::shape::Material::surface).
    pub surface: u32,
    /// The triangle, if the body has some: its place in the file's list.
    pub triangle: Option<u32>,
}

impl Bounds {
    /// Whether two boxes touch.
    pub fn touches(&self, other: &Self) -> bool {
        self.min.cmple(other.max).all() && other.min.cmple(self.max).all()
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use crate::Bounds;

    #[test]
    fn boxes_touch_if_they_do_on_every_axis() {
        let unit = Bounds { min: Vec3::ZERO, max: Vec3::ONE };
        let moved = |way: Vec3| Bounds { min: unit.min + way, max: unit.max + way };
        assert!(unit.touches(&unit) && unit.touches(&moved(Vec3::ONE)));
        for way in [Vec3::X, Vec3::Y, Vec3::Z] {
            assert!(!unit.touches(&moved(way * 1.5)) && !unit.touches(&moved(way * -1.5)));
        }
    }
}
