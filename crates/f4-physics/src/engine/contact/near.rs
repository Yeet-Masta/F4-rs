//! Which pieces of two bodies are near each other.

use std::sync::Arc;

use glam::Vec3;

use super::{
    is_solid,
    pieces::{Found, PieceKey, Pieces},
    solid::Solid,
};
use crate::{
    METER,
    engine::{
        Engine,
        body::{Body, Place},
        reach::{TOLERANCE, way_by_turning},
    },
    form::Form,
    shape::Bounds,
};

/// The shape of a body, with its size.
type Sized<'a> = (&'a Form, f32);

/// A body whose pieces look for those of another one.
struct Seeker<'a> {
    form: &'a Form,
    scale: f32,
    body: &'a Body,
}

/// Two bodies, where the pieces of the first one look for those of the second one.
pub struct Seekers<'a> {
    first: Seeker<'a>,
    second: Seeker<'a>,
    /// What turns places of the first one into those of the second one.
    to_second: Place,
    search: Around,
}

/// The box in which a piece of the first body looks for others. It is in the space of the second one.
enum Around {
    /// That of a solid body is the one by which the pair was found.
    Body(Bounds),
    /// Each piece of a body with several has its own, and looks this much farther on each side.
    Pieces(Bounds),
}

impl<'a> Seekers<'a> {
    /// Two bodies as they are in this step.
    pub fn new(engine: &'a Engine, forms: [Sized<'a>; 2], bodies: [&'a Body; 2]) -> Self {
        let [first, second] = [0, 1].map(|at| Seeker { form: forms[at].0, scale: forms[at].1, body: bodies[at] });
        let motions = bodies.map(|body| body.motion.and_then(|motion| engine.motions.get(motion)));
        let to_second = first.body.place.seen_from(&second.body.place);
        let to_local = second.body.place.rotation.transpose();
        // How far the second one moves where the first one is.
        let way = motions[1].zip(motions[0]).map(|(motion, first)| {
            let velocity = to_local * motion.velocity_at(first.center) * engine.seconds;
            (velocity, motion.is_keyframed())
        });
        let search = if is_solid(first.form.shape()) {
            let place = Place { rotation: to_local, position: to_local * -second.body.place.position };
            let around = at_place(&engine.grid.bounds(&first.body.bounds), &place);
            // The original leaves out what moves without being pushed.
            let way = way.filter(|(_, is_keyframed)| !is_keyframed).map_or(Vec3::ZERO, |(way, _)| way);
            Around::Body(along(around, &Bounds::around([Vec3::ZERO, -way])))
        } else {
            let ways = motions[0].map(|motion| {
                let velocities = [motion.velocity, motion.expected_velocity];
                let ways = velocities.map(|velocity| to_local * velocity * engine.seconds);
                let by_turning = way_by_turning(first.body, motion, engine.seconds, TOLERANCE * 0.25);
                first.ways(ways, way.map(|(way, _)| way)).grown(by_turning)
            });
            Around::Pieces(ways.unwrap_or(Bounds { min: Vec3::ZERO, max: Vec3::ZERO }))
        };
        Self { first, second, to_second, search }
    }

    /// The pieces of the first body that are somewhere near the second one, in their order.
    pub fn firsts(&self, pieces: &mut Pieces) -> Vec<PieceKey> {
        match &self.search {
            Around::Body(_) => vec![PieceKey::default()],
            Around::Pieces(ways) => {
                let back = self.second.body.place.seen_from(&self.first.body.place);
                let bounds = scaled(*self.second.form.bounds(), self.second.scale / METER);
                let margin = ways.min.abs().max(ways.max.abs()).length();
                self.first.search(&at_place(&bounds, &back).grown(margin), pieces).0
            }
        }
    }

    /// A piece of the first body.
    pub fn piece_of_first(&self, key: PieceKey, pieces: &mut Pieces) -> Option<Found> {
        pieces.solid(self.first.form.shape(), self.first.scale, key)
    }

    /// The box in which a piece of the first body looks for others.
    pub fn around(&self, solid: &Solid) -> Bounds {
        match &self.search {
            Around::Body(around) => *around,
            Around::Pieces(ways) => {
                let points = solid.points.iter().map(|&point| self.to_second.point(point));
                along(Bounds::around(points).grown(solid.radius), ways)
            }
        }
    }

    /// The pieces of the second body in a box, in their order. The other box is around it, and has no more pieces.
    pub fn search(&self, around: &Bounds, pieces: &mut Pieces) -> (Vec<PieceKey>, Bounds) {
        self.second.search(around, pieces)
    }

    /// A piece of the second body.
    pub fn piece_of_second(&self, key: PieceKey, pieces: &mut Pieces) -> Option<Found> {
        pieces.solid(self.second.form.shape(), self.second.scale, key)
    }
}

impl Seeker<'_> {
    /// The ways that its points can take, while something else moves on a way of its own.
    fn ways(&self, [now, expected]: [Vec3; 2], way: Option<Vec3>) -> Bounds {
        match way {
            Some(way) => Bounds::around([Vec3::ZERO, now - way, expected - way]),
            None if self.body.quality.care().welds_neighbors => {
                // Edges are smoothed with what is around the way, and not only along it.
                let (half, size) = (now * 0.5, Vec3::splat(now.length() * 0.5));
                Bounds::around([half - size, half + size, expected])
            }
            None => Bounds::around([Vec3::ZERO, now, expected]),
        }
    }

    fn search(&self, around: &Bounds, pieces: &mut Pieces) -> (Vec<PieceKey>, Bounds) {
        let mut found = Vec::new();
        let shape = Arc::clone(self.form.shape());
        let mut visit = |part, piece| found.push(pieces.key(&shape, part, piece));
        let free = self.form.pieces_in(&scaled(*around, METER / self.scale), None, &mut visit);
        found.sort_unstable();
        found.dedup();
        (found, scaled(free, self.scale / METER))
    }
}

/// How far a box can grow until it leaves another one that is around it. It is below 0 if it already does.
pub fn room_around(bounds: &Bounds, outer: &Bounds) -> f32 {
    (bounds.min - outer.min).min(outer.max - bounds.max).min_element()
}

/// The box around another one that is at a place.
fn at_place(bounds: &Bounds, place: &Place) -> Bounds {
    if bounds.is_empty() {
        return Bounds::EMPTY;
    }
    Bounds::around(bounds.corners().map(|corner| place.point(corner)))
}

/// What a box comes into if each of its points has some ways before it.
fn along(bounds: Bounds, ways: &Bounds) -> Bounds {
    Bounds { min: bounds.min + ways.min, max: bounds.max + ways.max }
}

fn scaled(bounds: Bounds, scale: f32) -> Bounds {
    Bounds { min: bounds.min * scale, max: bounds.max * scale }
}
