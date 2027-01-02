//! What somebody can step onto, although it is as steep as a wall where they touch it.

use f4_core::maths::Transform;
use glam::Vec3;

use super::{Firmness, Touch};
use crate::{
    METER,
    cast::Line,
    character::Stance,
    engine::Engine,
    form::{Piece, Search},
    question::{Answer, Question},
    shape::{Mesh, Shape},
};

/// Ramps that are over stairs, for feet only.
const STAIR_HELPER: u8 = 31;

/// Somebody who comes to a step. Lengths are in meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stride {
    /// How they stand or move.
    pub stance: Stance,
    /// Where their feet are.
    pub feet: Vec3,
    /// How far they reach to the sides.
    pub radius: f32,
    /// The highest step that they go up.
    pub height: f32,
    /// How much higher it may be for now, as they hang on an edge. Animals do not get this.
    pub bonus: f32,
    /// How far beyond what they touch it has to be free.
    pub depth: f32,
    /// Where an animal has its front and its back, or nothing for who walks on two legs. Both are on the ground.
    pub ends: Option<[Vec3; 2]>,
}

impl Stride {
    /// How far beyond a step it has to be free, for the highest step that somebody goes up and the cosine of the steepest
    /// slope.
    ///
    /// The original wants the distance at which the steepest slope is that high, but takes the sine of a cosine.
    pub fn depth_for(height: f32, steepest: f32) -> f32 {
        height / steepest.sin() * steepest
    }

    /// Whether they can step onto something that they touch. `is_stairs` says whether the number of a
    /// [surface](crate::shape::Material::surface) is that of stairs, which everybody can go up.
    pub fn can_climb(&self, engine: &Engine, touch: &Touch, is_stairs: impl Fn(u32) -> bool) -> bool {
        /// This part of the highest step may be above the height at which they look whether it is free.
        const ABOVE: f32 = 1.0 / 3.0;

        if !matches!(self.stance, Stance::Ground | Stance::Air) || engine.firmness(touch.body) == Firmness::Loose {
            return false;
        }
        if is_stairs(touch.surface) {
            return true;
        }
        let eye = self.eye(touch.point);
        let inward = (eye - touch.point).with_z(0.0).normalize_or_zero();
        let is_behind = self.ends.is_none() && touch.normal.dot(inward) < 0.0;
        if is_behind || touch.point.z - eye.z > self.height * ABOVE {
            return false;
        }
        let edge = touch.point.with_z(eye.z);
        let across = inward * self.depth;
        if touched_mesh(engine, touch).is_some_and(|mesh| meets(engine, touch, mesh, edge + across, edge - across)) {
            // It goes on above the step.
            return false;
        }
        if engine.layer(touch.body) == Some(STAIR_HELPER) {
            return true;
        }
        let behind = eye - inward * (self.radius + self.depth);
        first_surface(engine, touch, eye, behind).is_none_or(is_stairs)
    }

    /// From where they look whether it is free above a step: as high as they can step.
    fn eye(&self, step: Vec3) -> Vec3 {
        let Some([front, back]) = self.ends.map(|ends| ends.map(|end| end + Vec3::Z * self.height)) else {
            return self.feet + Vec3::Z * (self.height + self.bonus);
        };
        if step.distance_squared(front) >= step.distance_squared(back) { back } else { front }
    }
}

/// The mesh of which somebody touches a triangle, or nothing if it is something solid.
fn touched_mesh<'a>(engine: &'a Engine, touch: &Touch) -> Option<&'a Mesh> {
    let (shape, _) = engine.world.shape(touch.body)?;
    let inner = match (&**shape, touch.piece.part) {
        (Shape::Compound(parts), Some(part)) => &*parts.get(part as usize)?.shape,
        (shape, _) => shape,
    };
    let Shape::Mesh(mesh) = inner else { return None };
    ((touch.piece.piece as usize) < mesh.triangles.len()).then_some(mesh)
}

/// Whether a line between two points meets the triangle that somebody touches, or the one that is one piece with it.
fn meets(engine: &Engine, touch: &Touch, mesh: &Mesh, from: Vec3, to: Vec3) -> bool {
    let first = touch.piece.piece;
    let is_joined = mesh.seams.as_ref().is_some_and(|seams| seams.joined.get(first as usize) == Some(&true));
    hits(engine, touch, from, to).iter().any(|(piece, _)| {
        let is_it = |triangle: u32| triangle == first || is_joined && triangle == first + 1;
        piece.part == touch.piece.part && piece.triangle.is_some_and(is_it)
    })
}

/// The number of the surface that a line meets first on the body that somebody touches.
fn first_surface(engine: &Engine, touch: &Touch, from: Vec3, to: Vec3) -> Option<u32> {
    let hits = hits(engine, touch, from, to);
    let (piece, _) = hits.iter().min_by(|(_, one), (_, other)| one.distance.total_cmp(&other.distance))?;
    let materials = engine.world.materials(touch.body);
    let material = materials.get(usize::from(piece.material)).or(materials.first());
    Some(material.map_or(0, |material| material.surface))
}

/// All that a line between two points meets on the body that somebody touches.
fn hits(engine: &Engine, touch: &Touch, from: Vec3, to: Vec3) -> Vec<(Piece, Answer)> {
    let mut hits = Vec::new();
    let (Some((form, scale)), Some((body, _))) = (engine.world.form(touch.body), engine.present(touch.body)) else {
        return hits;
    };
    let place = Transform { rotation: body.place.rotation, translation: body.place.position * METER, scale };
    let line = Line { from: from * METER, way: (to - from) * METER };
    let mut take = |piece: &Piece, answer: Answer| {
        hits.push((*piece, answer));
        1.0
    };
    let mut search = Search { counts: &|_| true, limit: 1.0, take: &mut take };
    form.ask(&line.seen_from(&place), Piece { place, ..Piece::default() }, &mut search);
    hits
}
