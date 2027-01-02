//! What debris falls on and bounces off.

use std::sync::Arc;

use f4_core::maths::{Plane, Transform};
use glam::{Mat3, Vec3};

use crate::{body::Pose, shape::Bounds, tree::Tree};

/// Says which obstacle it is. It stays the same for the same thing from step to step, so that debris notices if what it
/// lies on is gone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObstacleId {
    /// The thing, by a number of the caller's choice.
    pub thing: u64,
    /// Which of its solid parts it is.
    pub part: u32,
}

/// Something solid in the world.
#[derive(Clone, Debug)]
pub struct Obstacle {
    /// Which one it is.
    pub id: ObstacleId,
    /// Its form.
    pub form: Form,
    /// Where it is.
    pub pose: Pose,
    /// Where it was before the step. What is in its way is pushed.
    pub last_pose: Pose,
    /// The box around it, where it is now.
    pub bounds: Bounds,
}

/// The form of an [`Obstacle`].
#[derive(Clone, Debug)]
pub enum Form {
    /// A ball around the origin.
    Ball {
        /// How far it reaches.
        radius: f32,
    },
    /// Everything that is near a line along the x axis, whose middle is the origin.
    Capsule {
        /// How far the ends of the line are from its middle.
        half_length: f32,
        /// How far from the line it reaches.
        radius: f32,
    },
    /// What is behind all of these planes. Their normals point outward.
    Solid(Arc<[Plane]>),
    /// Triangles, which stop things from both sides.
    Surface {
        /// The triangles.
        surface: Arc<Surface>,
        /// Their size compared with the model.
        scale: f32,
    },
}

/// Triangles that are found by their places.
#[derive(Clone, Debug)]
pub struct Surface {
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    tree: Tree<u32>,
}

/// An obstacle during a part of a step.
#[derive(Clone, Copy, Debug)]
pub(super) struct Placed<'a> {
    pub form: &'a Form,
    /// Where it is at the end of that part.
    pub place: Transform,
    /// From the world into its space, at the beginning and at the end of that part.
    pub back: [Transform; 2],
}

impl Surface {
    /// Triangles by the places of their corners in a list of points. Those that have a corner that is not there, or no
    /// area, are left out.
    pub fn new(points: Vec<Vec3>, triangles: impl IntoIterator<Item = [u32; 3]>) -> Self {
        let has_area = |triangle: &[u32; 3]| {
            let corners = triangle.map(|corner| points.get(corner as usize).copied().unwrap_or(Vec3::NAN));
            (corners[1] - corners[0]).cross(corners[2] - corners[0]).length_squared() > 0.0
        };
        let triangles: Vec<_> = triangles.into_iter().filter(has_area).collect();
        let of = |triangle: &[u32; 3]| Bounds::around(triangle.map(|corner| points[corner as usize]));
        let tree = Tree::of(triangles.iter().map(of).zip(0..).collect());
        Self { tree, points, triangles }
    }

    /// The corners of its triangles.
    pub fn triangles(&self) -> impl ExactSizeIterator<Item = [Vec3; 3]> {
        (0..self.triangles.len() as u32).map(|triangle| self.corners(triangle))
    }

    pub(super) fn corners(&self, triangle: u32) -> [Vec3; 3] {
        self.triangles[triangle as usize].map(|corner| self.points[corner as usize])
    }

    /// Adds the triangles whose boxes touch another one to `found`.
    pub(super) fn near(&self, bounds: &Bounds, found: &mut Vec<u32>) {
        let first = found.len();
        let distance = |own: &Bounds| if own.touches(bounds) { 0.0 } else { f32::INFINITY };
        self.tree.visit(0.0, distance, |triangle| {
            found.push(triangle);
            0.0
        });
        found[first..].sort_unstable();
    }
}

impl Obstacle {
    pub(super) fn has_moved(&self) -> bool {
        self.pose != self.last_pose
    }

    fn scale(&self) -> f32 {
        if let Form::Surface { scale, .. } = self.form { scale } else { 1.0 }
    }

    fn place(&self, pose: Pose) -> Transform {
        Transform { rotation: Mat3::from_quat(pose.rotation), translation: pose.position, scale: self.scale() }
    }

    /// Where it is between two parts of the step, which are from 0 to 1.
    pub(super) fn between(&self, from: f32, to: f32) -> Placed<'_> {
        let at = |part: f32| {
            if !self.has_moved() || part >= 1.0 {
                return self.place(self.pose);
            }
            let Pose { position, rotation } = self.last_pose;
            self.place(Pose {
                position: position.lerp(self.pose.position, part),
                rotation: rotation.slerp(self.pose.rotation, part),
            })
        };
        let place = at(to);
        let back = place.inverse();
        Placed { form: &self.form, place, back: [if self.has_moved() { at(from).inverse() } else { back }, back] }
    }

    /// The box around all places that it has during the step.
    pub(super) fn swept_bounds(&self) -> Bounds {
        if !self.has_moved() {
            return self.bounds;
        }
        let way = self.last_pose.position - self.pose.position;
        let before = Bounds { min: self.bounds.min + way, max: self.bounds.max + way };
        // How far a corner can be from where it would be without having turned.
        let angle = self.last_pose.rotation.angle_between(self.pose.rotation).min(2.0);
        let farthest =
            self.bounds.corners().map(|corner| corner.distance(self.pose.position)).into_iter().fold(0.0, f32::max);
        self.bounds.with(before).grown(angle * farthest)
    }
}
