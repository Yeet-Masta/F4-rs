//! What bodies are made of.

use std::sync::Arc;

use f4_core::maths::Transform;
use glam::{Vec2, Vec3};

/// The form of a body, without its place.
///
/// Large shapes are shared: an engine can keep what it computes for one, and find it again by the [`Arc`].
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A ball around the origin.
    Sphere {
        /// How far it reaches.
        radius: f32,
    },
    /// Everything that is near a line.
    Capsule {
        /// The ends of the line.
        ends: [Vec3; 2],
        /// How far from the line it reaches.
        radius: f32,
    },
    /// The smallest shape without hollows around some points.
    Convex {
        /// The points.
        points: Vec<Vec3>,
        /// How far it reaches beyond them.
        radius: f32,
    },
    /// Triangles. Only things that do not fall have them.
    Mesh(Mesh),
    /// Ground.
    Heights(Heights),
    /// Several shapes that move as one.
    Compound(Vec<Part>),
}

/// The triangles of a [`Shape::Mesh`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    /// The corners.
    pub points: Vec<Vec3>,
    /// The triangles, in the order of the file.
    pub triangles: Vec<Triangle>,
}

/// A triangle of a [`Mesh`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Triangle {
    /// The places of its corners in [`Mesh::points`].
    pub corners: [u32; 3],
    /// The place of its material in the body's list.
    pub material: u16,
}

/// Ground that has one height at each place, on a grid of squares.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heights {
    /// How many points there are from west to east.
    pub width: u32,
    /// How far two neighbors are apart.
    pub spacing: Vec2,
    /// The heights, from west to east and then from south to north.
    pub heights: Vec<f32>,
}

/// One of the shapes of a [`Shape::Compound`].
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The shape.
    pub shape: Arc<Shape>,
    /// Where it is in the whole.
    pub place: Transform,
    /// The place of its material in the body's list. Triangles have their own.
    pub material: u16,
}

/// What the surface of a body is like.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Material {
    /// The number that files have for the material, a hash of its name.
    ///
    /// It decides about sounds, dust and bullet holes, which is not a matter of physics.
    pub surface: u32,
    /// How much it holds on to what slides over it.
    pub friction: f32,
    /// How much of its speed something keeps that hits it, from 0 to 1.
    pub bounce: f32,
}

/// A box along the axes of the world.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    /// Its lowest corner.
    pub min: Vec3,
    /// Its highest corner.
    pub max: Vec3,
}
