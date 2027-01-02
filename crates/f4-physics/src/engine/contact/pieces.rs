//! The solid pieces that bodies are made of, as far as something is near them.

use std::{
    collections::HashMap,
    sync::{Arc, Weak},
};

use f4_core::maths::Transform;
use glam::Vec3;

use super::solid::{Corners, Solid};
use crate::{
    METER,
    engine::body::Place,
    shape::{Mesh, Part, Shape},
};

/// Which solid piece of a body something is. Contacts of a body are in this order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PieceKey {
    /// Its part, if the body is a compound.
    pub part: Option<u32>,
    /// Its place in the part: of a mesh, the triangles come first, and then the solids. Of two triangles that count as
    /// one piece, it is the first.
    pub piece: u32,
}

impl PieceKey {
    /// A number for it, which triggers count.
    pub fn number(self) -> u32 {
        // No shape of the game has more than 65,535 parts or more triangles in a part than that.
        self.part.map_or(0, |part| (part + 1) << 16) ^ self.piece
    }
}

/// What is known about the triangles of a mesh besides their corners.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seams {
    /// Whether each triangle is one piece with the next one.
    joined: Vec<bool>,
}

/// Solid pieces that were worked out, so that bodies with the same shape share them.
#[derive(Clone, Debug, Default)]
pub struct Pieces {
    /// By the addresses of the shapes, which stay there as long as a body has them, and by size.
    solids: HashMap<(usize, u32), (Weak<Shape>, Arc<Solid>)>,
    seams: HashMap<usize, (Weak<Shape>, Arc<Seams>)>,
    /// What somebody knew about the sides of shapes.
    corners: HashMap<usize, (Weak<Shape>, Vec<Corners>)>,
}

/// A solid piece with its surface.
#[derive(Clone, Debug)]
pub struct Found {
    /// The piece, as it is in the body.
    pub solid: Arc<Solid>,
    /// The place of its material in the list of the body.
    pub material: u16,
}

impl Pieces {
    /// Forgets what belongs to shapes that no body has any more.
    pub fn clean(&mut self) {
        self.solids.retain(|_, (shape, _)| shape.strong_count() > 0);
        self.seams.retain(|_, (shape, _)| shape.strong_count() > 0);
        self.corners.retain(|_, (shape, _)| shape.strong_count() > 0);
    }

    /// Takes the corners of the sides of a shape as somebody knows them.
    pub fn know_corners(&mut self, shape: &Arc<Shape>, corners: Vec<Corners>) {
        self.corners.insert(Arc::as_ptr(shape).addr(), (Arc::downgrade(shape), corners));
    }

    /// The piece of which something in a shape is a part.
    pub fn key(&mut self, shape: &Arc<Shape>, part: Option<u32>, piece: u32) -> PieceKey {
        let inner = part.map_or(Some(shape), |part| Some(&parts(shape).get(part as usize)?.shape));
        let is_second = |inner: &Arc<Shape>| {
            let Shape::Mesh(mesh) = &**inner else { return false };
            (piece as usize) < mesh.triangles.len() && piece > 0 && self.seams(inner, mesh).joined[piece as usize - 1]
        };
        PieceKey { part, piece: if inner.is_some_and(is_second) { piece - 1 } else { piece } }
    }

    /// A solid piece of a body that has some size.
    pub fn solid(&mut self, shape: &Arc<Shape>, scale: f32, key: PieceKey) -> Option<Found> {
        let Some(part) = key.part else { return self.inner_solid(shape, scale, key.piece) };
        let Part { shape, place, material } = parts(shape).get(part as usize)?;
        let found = self.inner_solid(shape, scale * place.scale, key.piece)?;
        // A mesh has materials of its own.
        let material = if matches!(**shape, Shape::Mesh(_)) { found.material } else { *material };
        let solid = if *place == Transform::IDENTITY {
            found.solid
        } else {
            let position = place.translation * (scale / METER);
            Arc::new(found.solid.at(&Place { rotation: place.rotation, position }))
        };
        Some(Found { solid, material })
    }

    fn inner_solid(&mut self, shape: &Arc<Shape>, scale: f32, piece: u32) -> Option<Found> {
        let Shape::Mesh(mesh) = &**shape else {
            return Some(Found { solid: self.whole(shape, scale)?, material: 0 });
        };
        let piece = piece as usize;
        let Some(triangle) = mesh.triangles.get(piece) else {
            let part = mesh.solids.get(piece - mesh.triangles.len())?;
            let solid = self.whole(&part.shape, scale * part.place.scale)?;
            return Some(Found { solid, material: part.material });
        };
        let size = scale / METER;
        let corner = |corner: u32| mesh.points.get(corner as usize).copied().unwrap_or_default() * size;
        let mut corners = triangle.corners.map(corner).to_vec();
        if self.seams(shape, mesh).joined[piece] {
            corners.push(corner(mesh.triangles[piece + 1].corners[2]));
        }
        let solid = Arc::new(Solid::plate(&corners, mesh.radius * size));
        Some(Found { solid, material: triangle.material })
    }

    /// A shape that is one solid piece.
    fn whole(&mut self, shape: &Arc<Shape>, scale: f32) -> Option<Arc<Solid>> {
        let key = (Arc::as_ptr(shape).addr(), scale.to_bits());
        if let Some((_, known)) = self.solids.get(&key).filter(|(shape, _)| shape.strong_count() > 0) {
            return Some(Arc::clone(known));
        }
        let solid = Solid::new(shape, scale)?;
        let known = self.corners.get(&key.0).filter(|(shape, _)| shape.strong_count() > 0);
        let solid = Arc::new(known.map_or(solid.clone(), |(_, corners)| solid.with_corners(corners)));
        self.solids.insert(key, (Arc::downgrade(shape), Arc::clone(&solid)));
        Some(solid)
    }

    fn seams(&mut self, shape: &Arc<Shape>, mesh: &Mesh) -> Arc<Seams> {
        let key = Arc::as_ptr(shape).addr();
        if let Some((_, known)) = self.seams.get(&key).filter(|(shape, _)| shape.strong_count() > 0) {
            return Arc::clone(known);
        }
        let seams = Arc::new(Seams::of(mesh));
        self.seams.insert(key, (Arc::downgrade(shape), Arc::clone(&seams)));
        seams
    }
}

/// The parts of a compound.
fn parts(shape: &Shape) -> &[Part] {
    match shape {
        Shape::Compound(parts) => parts,
        Shape::Sphere { .. } | Shape::Capsule { .. } | Shape::Convex { .. } | Shape::Mesh(_) | Shape::Heights(_) => &[],
    }
}

impl Seams {
    /// Finds triangles that the file has as one piece: they follow each other, share the line from the first corner to the
    /// third, and are about on one plane without a hollow between them.
    fn of(mesh: &Mesh) -> Self {
        let mut joined = vec![false; mesh.triangles.len()];
        for index in 1..joined.len() {
            let [one, other] = [mesh.triangles[index - 1], mesh.triangles[index]];
            let [a, b, c] = one.corners;
            let [also_a, also_c, d] = other.corners;
            let corner = |corner: u32| mesh.points.get(corner as usize).copied().unwrap_or_default();
            joined[index - 1] = !(index > 1 && joined[index - 2])
                && (a, c) == (also_a, also_c)
                && one.material == other.material
                && is_flat([a, b, c, d].map(corner));
        }
        Self { joined }
    }
}

/// Whether four corners are about on one plane, and have no hollow between them.
fn is_flat([a, b, c, d]: [Vec3; 4]) -> bool {
    /// How far the last corner may be from the plane of the others, in units of the game.
    const TOLERANCE: f32 = 0.01 * METER;

    let normal = (b - a).cross(c - a).normalize_or_zero();
    let is_near = normal.dot(d - a).abs() <= TOLERANCE;
    let corners = [a, b, c, d];
    let turns_left = |at: usize| {
        let [before, own, after] = [at + 3, at, at + 1].map(|at| corners[at % 4]);
        (own - before).cross(after - own).dot(normal) >= 0.0
    };
    is_near && (0..4).all(turns_left)
}
