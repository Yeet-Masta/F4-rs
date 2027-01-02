//! Shapes that have been prepared for questions.

use std::{
    collections::HashMap,
    sync::{Arc, Weak},
};

use f4_core::maths::Transform;
use glam::Vec3;

use crate::{
    METER,
    distance::Hull,
    question::{Answer, Question, Solid},
    shape::{Bounds, Mesh, Part, Shape},
    tree::Tree,
};

/// A shape with what makes questions about it fast.
#[derive(Debug)]
pub struct Form {
    shape: Arc<Shape>,
    /// The box around it, in its own space.
    bounds: Bounds,
    /// The triangles of a mesh and then its solids, the squares of ground, or the parts of a compound, by their places.
    tree: Tree<u32>,
    /// The forms of the solids of a mesh, or of the parts of a compound.
    parts: Vec<Arc<Form>>,
}

/// All forms that are in use, so that none is made twice.
#[derive(Debug, Default)]
pub struct Forms {
    /// By the address of their shapes, which stay there as long as the form exists.
    known: HashMap<usize, Weak<Form>>,
}

/// Which piece of a shape something is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Piece {
    /// Where the space of its points is in the world.
    pub place: Transform,
    /// The place of its material in the list of the body.
    pub material: u16,
    /// Its part of a compound.
    pub part: Option<u32>,
    /// Its place among the triangles of a mesh or of ground.
    pub triangle: Option<u32>,
    /// Its place among the solids of a mesh.
    pub solid: Option<u32>,
}

/// What a question looks for, and where the answers go.
pub struct Search<'a> {
    /// Whether pieces of a material count.
    pub counts: &'a dyn Fn(u16) -> bool,
    /// How far away something can be, in the same measure as [`Answer::distance`].
    pub limit: f32,
    /// Takes an answer in the space of a piece, and returns the limit from there on.
    pub take: &'a mut dyn FnMut(&Piece, Answer) -> f32,
}

impl Forms {
    /// The form of a shape, which is only made if it is not in use already.
    pub fn of(&mut self, shape: &Arc<Shape>) -> Arc<Form> {
        let address = Arc::as_ptr(shape).addr();
        if let Some(known) = self.known.get(&address).and_then(Weak::upgrade) {
            return known;
        }
        let form = Arc::new(Form::new(shape, self));
        self.known.insert(address, Arc::downgrade(&form));
        form
    }

    /// Forgets forms that nothing uses any more.
    pub fn clean(&mut self) {
        self.known.retain(|_, form| form.strong_count() > 0);
    }
}

impl Form {
    fn new(shape: &Arc<Shape>, forms: &mut Forms) -> Self {
        /// How far the boxes of triangles are from them, as questions also find what is just beyond the edges.
        const MARGIN: f32 = 2e-4 * METER;

        let solids = solids(shape);
        let parts: Vec<_> = solids.iter().map(|part| forms.of(&part.shape)).collect();
        let mut boxes = Vec::new();
        match &**shape {
            Shape::Mesh(mesh) => {
                let bounds = |index| Bounds::around(corners(mesh, index)).grown(mesh.radius + MARGIN);
                boxes.extend((0..mesh.triangles.len()).map(bounds));
            }
            Shape::Heights(ground) => {
                boxes.extend((0..ground.squares()).map(|square| Bounds::around(ground.square(square)).grown(MARGIN)));
            }
            Shape::Sphere { .. } | Shape::Capsule { .. } | Shape::Convex { .. } | Shape::Compound(_) => {}
        }
        boxes.extend(solids.iter().zip(&parts).map(|(part, form)| form.bounds_at(&part.place)));
        let bounds = Solid::of(shape).map_or_else(
            || boxes.iter().copied().fold(Bounds::EMPTY, Bounds::with),
            |solid| solid.bounds_at(&Transform::IDENTITY),
        );
        Self { shape: Arc::clone(shape), bounds, tree: Tree::of(boxes.into_iter().zip(0..).collect()), parts }
    }

    /// The box around it at a place.
    pub fn bounds_at(&self, place: &Transform) -> Bounds {
        match Solid::of(&self.shape) {
            Some(solid) => solid.bounds_at(place),
            None if self.bounds.is_empty() => Bounds::EMPTY,
            None => Bounds::around(self.bounds.corners().map(|corner| place.point(corner))),
        }
    }

    /// The corners of one of its triangles, in the order of the file. `part` is the part of a compound that has it.
    pub fn corners(&self, part: Option<u32>, triangle: u32) -> Option<[Vec3; 3]> {
        match (&*self.shape, part) {
            (Shape::Mesh(mesh), None) => {
                (triangle < mesh.triangles.len() as u32).then(|| corners(mesh, triangle as usize))
            }
            (Shape::Heights(ground), None) => {
                let (square, place) = (triangle / 2, triangle % 2);
                (square < ground.squares()).then(|| ground.triangles(square)[place as usize])
            }
            (Shape::Compound(parts), Some(part)) => {
                let (part, form) = (parts.get(part as usize)?, self.parts.get(part as usize)?);
                form.corners(None, triangle).map(|corners| corners.map(|corner| part.place.point(corner)))
            }
            _ => None,
        }
    }

    /// Asks all pieces that can matter, the nearest boxes first.
    ///
    /// The question is in the space of the shape, and `piece` says where that is.
    pub fn ask<Q: Question>(&self, question: &Q, piece: Piece, search: &mut Search) {
        if let Some(solid) = Solid::of(&self.shape) {
            search.ask(&piece, |limit| question.ask_solid(solid, limit));
            return;
        }
        self.tree.visit(search.limit, question.to_boxes(), |index| {
            self.ask_piece(index, question, piece, search);
            search.limit
        });
    }

    /// Asks one of the pieces in the tree.
    fn ask_piece<Q: Question>(&self, index: u32, question: &Q, piece: Piece, search: &mut Search) {
        let (index, piece) = match &*self.shape {
            Shape::Mesh(mesh) => {
                if let Some(triangle) = mesh.triangles.get(index as usize) {
                    let piece = Piece { material: triangle.material, triangle: Some(index), ..piece };
                    let corners = corners(mesh, index as usize);
                    search.ask(&piece, |limit| question.ask_triangle(corners, mesh.radius, limit));
                    return;
                }
                let index = index - mesh.triangles.len() as u32;
                (index, Piece { solid: Some(index), ..piece })
            }
            Shape::Heights(ground) => {
                let material = ground.material(index);
                for (triangle, corners) in (index * 2..).zip(ground.triangles(index)) {
                    let piece = Piece { material, triangle: Some(triangle), ..piece };
                    search.ask(&piece, |limit| question.ask_triangle(corners, 0.0, limit));
                }
                return;
            }
            Shape::Compound(_) => (index, Piece { part: piece.part.or(Some(index)), ..piece }),
            // These have nothing in their trees.
            Shape::Sphere { .. } | Shape::Capsule { .. } | Shape::Convex { .. } => return,
        };
        let (Some(part), Some(form)) = (solids(&self.shape).get(index as usize), self.parts.get(index as usize)) else {
            return;
        };
        let inside = Piece { place: piece.place * part.place, material: part.material, ..piece };
        if part.place == Transform::IDENTITY {
            form.ask(question, inside, search);
        } else {
            form.ask(&question.seen_from(&part.place), inside, search);
        }
    }

    /// Calls `each` for every solid piece of a shape, with its place in the world.
    pub fn each_solid(shape: &Shape, place: &Transform, each: &mut dyn FnMut(Hull, &Transform)) {
        if let Some(solid) = Solid::of(shape) {
            each(solid.hull, place);
        }
        if let Shape::Mesh(mesh) = shape {
            for index in 0..mesh.triangles.len() {
                each(Hull { points: &corners(mesh, index), radius: mesh.radius }, place);
            }
        }
        if let Shape::Heights(ground) = shape {
            for corners in (0..ground.squares()).flat_map(|square| ground.triangles(square)) {
                each(Hull { points: &corners, radius: 0.0 }, place);
            }
        }
        for part in solids(shape) {
            Self::each_solid(&part.shape, &(*place * part.place), each);
        }
    }
}

impl Search<'_> {
    /// Asks a piece if it counts, and passes its answer on.
    fn ask(&mut self, piece: &Piece, ask: impl FnOnce(f32) -> Option<Answer>) {
        if !(self.counts)(piece.material) {
            return;
        }
        if let Some(answer) = ask(self.limit).filter(|answer| answer.distance <= self.limit) {
            self.limit = (self.take)(piece, answer);
        }
    }
}

/// The shapes that another one is made of, besides triangles.
fn solids(shape: &Shape) -> &[Part] {
    match shape {
        Shape::Mesh(mesh) => &mesh.solids,
        Shape::Compound(parts) => parts,
        Shape::Sphere { .. } | Shape::Capsule { .. } | Shape::Convex { .. } | Shape::Heights(_) => &[],
    }
}

/// The corners of a triangle. Those that the mesh does not have are at its origin.
fn corners(mesh: &Mesh, triangle: usize) -> [Vec3; 3] {
    mesh.triangles[triangle].corners.map(|corner| mesh.points.get(corner as usize).copied().unwrap_or_default())
}
