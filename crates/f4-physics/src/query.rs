//! Questions about what is where.

use glam::Vec3;

use crate::{
    BodyKey,
    body::{Filter, Pose},
    shape::Shape,
};

/// What a question is about.
///
/// Bodies without a [group](Filter::group) are always found, unless they are [off](Filter::is_off).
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
    /// The part, if the body has the shape [`Compound`](Shape::Compound): its place in the list.
    pub part: Option<u32>,
    /// The triangle, if it is one: its place in the list of the [`Mesh`](crate::shape::Mesh). In
    /// [`Heights`](Shape::Heights), each square has two: the north-western one first.
    pub triangle: Option<u32>,
    /// The solid shape among triangles, if it is one: its place in the list of the [`Mesh`](crate::shape::Mesh).
    pub solid: Option<u32>,
}
