//! The edges of meshes behind which one can hide.
//!
//! A straight edge can have several pieces that stand one after the other in the list of the mesh. Edges that meet at a
//! corner are joined: one can walk from one to the next without leaving cover. All that are joined stand in one group of
//! the list, and the last can be joined to the first.

use f4_core::maths;
use f4_forms::{
    Link,
    navigation::Navigation,
    navmesh::{Cover, NavMesh},
};
use f4_navigation::Meshes;
use glam::Vec3;

use super::{CoverSettings, Side};
use crate::detection::cones::turn;

/// The height of a ledge: there is nothing to hide behind but the ledge itself.
pub(super) const LEDGE_HEIGHT: u8 = 16;

/// A piece of an edge as files have it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Piece(Cover);

impl Piece {
    /// The first piece of a group of edges that are joined.
    const BEGINS_GROUP: u32 = 1 << 31;
    /// The greatest height.
    const MOST: u8 = 0xf8;

    /// How high it is, in steps of 8 game units.
    pub(super) fn height(self) -> u8 {
        self.0.data as u8 & Self::MOST
    }

    /// Whether there is another piece of the same edge on this side.
    pub(super) fn goes_on(self, side: Side) -> bool {
        self.0.data & 1 << side.index() != 0
    }

    /// Whether another edge is joined to it here.
    fn is_joined(self, side: Side) -> bool {
        self.joint_height(side) != 0
    }

    /// How high the cover is between it and the edge that is joined here.
    fn joint_height(self, side: Side) -> u8 {
        match side {
            Side::Left => (self.0.data >> 3 & 0xe0) as u8,
            Side::Right => (self.0.data >> 6 & 0xe0) as u8,
        }
    }

    fn begins_group(self) -> bool {
        self.0.data & Self::BEGINS_GROUP != 0
    }

    /// How far beyond its end one has to be to look past it. Nothing if one cannot.
    pub(super) fn sight(self, side: Side) -> Option<f32> {
        let distance = match side {
            Side::Left => self.0.data >> 11 & 0x38,
            Side::Right => self.0.data >> 14 & 0x38,
        };
        (distance != 0).then_some(distance as f32)
    }

    /// Whether what one hides behind goes on around a corner here.
    pub(super) fn is_extended(self, side: Side) -> bool {
        self.0.data & 1 << (20 + side.index()) != 0
    }

    /// Where its end is, as a part of the whole edge from left to right.
    pub(super) fn part(self, side: Side) -> f32 {
        match side {
            _ if self.goes_on(side) => self.part_of_edge(side),
            Side::Left => 0.0,
            Side::Right => 1.0,
        }
    }

    /// The same number for an end that is not that of the whole edge.
    fn part_of_edge(self, side: Side) -> f32 {
        f32::from(self.0.vertices[side.index()]) * (1.0 / 65535.0)
    }
}

/// All pieces of a mesh.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pieces<'a>(pub(super) &'a NavMesh);

impl<'a> Pieces<'a> {
    pub(super) fn of(meshes: &'a Meshes, mesh: Link<Navigation>) -> Option<Self> {
        meshes.get(meshes.key(mesh)?).map(Self)
    }

    pub(super) fn get(self, number: u16) -> Option<Piece> {
        self.0.covers.get(usize::from(number)).copied().map(Piece)
    }

    /// The pieces from one to another, as far as they are there.
    pub(super) fn between(self, first: u16, last: u16) -> impl Iterator<Item = Piece> {
        (first..=last).map_while(move |number| self.get(number))
    }

    /// The first piece of the edge that belongs to an edge of a triangle.
    fn at(self, triangle: u16, edge: usize) -> Option<u16> {
        self.0.cover_places.get(&(triangle << 2 | edge as u16)).copied()
    }

    /// The triangle from which one comes to a piece, and the edge of that: the first one that is not deleted, if there are
    /// several.
    fn triangle_at(self, number: u16) -> Option<(u16, usize)> {
        /// The flag of a triangle that is no longer there.
        const IS_DELETED: u32 = 1 << 5;
        let is_there = |triangle: u16| {
            self.0.triangles.get(usize::from(triangle)).is_some_and(|triangle| triangle.flags & IS_DELETED == 0)
        };
        let places = || self.0.cover_places.iter().filter(|(_, piece)| **piece == number).map(|(&place, _)| place);
        let place = places().find(|place| is_there(place >> 2)).or_else(|| places().next_back())?;
        // The original loses a bit here, and takes the second edge for the first one. So it does not find this edge again, and
        // cover there that can move counts as gone.
        Some((place >> 2, usize::from(place & 2)))
    }

    /// The last piece of the same edge on a side.
    pub(super) fn last(self, number: u16, side: Side) -> u16 {
        self.follow(number, side, |piece| piece.goes_on(side))
    }

    /// The same, but not beyond a gap in the cover.
    pub(super) fn last_joined(self, number: u16, side: Side) -> u16 {
        self.follow(number, side, |piece| piece.goes_on(side) && piece.is_joined(side))
    }

    fn follow(self, mut number: u16, side: Side, goes_on: impl Fn(Piece) -> bool) -> u16 {
        while self.get(number).is_some_and(&goes_on)
            && let Some(next) = step(number, side).filter(|&next| self.get(next).is_some())
        {
            number = next;
        }
        number
    }

    /// The piece that is joined to one on a side, be it of the same edge or of the next one.
    pub(super) fn next_joined(self, number: u16, side: Side) -> Option<u16> {
        let piece = self.get(number).filter(|piece| piece.is_joined(side))?;
        let begins_group = |number: u16| self.get(number).is_none_or(Piece::begins_group);
        match side {
            Side::Left if !piece.begins_group() => number.checked_sub(1),
            // Around from the first to the last of the group.
            Side::Left => (number..).find(|&last| begins_group(last + 1)),
            Side::Right if !begins_group(number + 1) => Some(number + 1),
            Side::Right => (0..number).rev().find(|&first| begins_group(first)),
        }
    }

    /// How high the cover is between two pieces that are joined, the second one being on a side of the first.
    pub(super) fn height_between(self, number: u16, next: u16, side: Side) -> Option<u8> {
        let (piece, next) = (self.get(number)?, self.get(next)?);
        let is_same_corner = piece.0.vertices[side.index()] == next.0.vertices[side.other().index()];
        Some(if is_same_corner { piece.height().min(next.height()) } else { piece.joint_height(side) })
    }

    /// The positions of the left end of a piece and the right end of another one of the same edge.
    pub(super) fn ends(self, first: u16, last: u16) -> Option<[Vec3; 2]> {
        let corner = |piece: Piece, side: Side| {
            self.0.vertices.get(usize::from(piece.0.vertices[side.index()])).copied().map(Vec3::from)
        };
        let (left, right) = (self.get(first)?, self.get(last)?);
        let whole = || {
            let start = corner(self.get(self.last(first, Side::Left))?, Side::Left)?;
            let end = corner(self.get(self.last(first, Side::Right))?, Side::Right)?;
            Some((start, end - start))
        };
        let end = |piece: Piece, side: Side| {
            if piece.goes_on(side) {
                let (start, vector) = whole()?;
                Some(start + vector * piece.part_of_edge(side))
            } else {
                corner(piece, side)
            }
        };
        Some([end(left, Side::Left)?, end(right, Side::Right)?])
    }

    /// The corners of a whole edge.
    pub(super) fn corners(self, first: u16, last: u16) -> Option<[Vec3; 2]> {
        let corner = |number: u16, side: Side| {
            let corner = self.get(number)?.0.vertices[side.index()];
            self.0.vertices.get(usize::from(corner)).copied().map(Vec3::from)
        };
        Some([corner(first, Side::Left)?, corner(last, Side::Right)?])
    }
}

fn step(number: u16, side: Side) -> Option<u16> {
    match side {
        Side::Left => number.checked_sub(1),
        Side::Right => number.checked_add(1),
    }
}

/// An edge of a triangle behind which one may be able to hide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshEdge {
    /// The mesh.
    pub mesh: Link<Navigation>,
    /// The triangle from which one comes to it, and the edge of that, if they are known.
    pub triangle: Option<(u16, usize)>,
    /// Its left and its right end.
    pub ends: [Vec3; 2],
    /// Its first piece in the list of the mesh.
    pub piece: u16,
}

impl MeshEdge {
    /// The cover at the edges of a triangle.
    pub(super) fn on_triangle(mesh: Link<Navigation>, pieces: Pieces<'_>, triangle: u16) -> Vec<Self> {
        /// The flags of a triangle that say at which of its edges there is cover.
        const HAS_COVER: [u32; 3] = [1 << 16, 1 << 17, 1 << 18];
        let Some(here) = pieces.0.triangles.get(usize::from(triangle)) else { return Vec::new() };
        let corner =
            |corner: usize| pieces.0.vertices.get(usize::from(here.vertices[corner % 3])).copied().map(Vec3::from);
        (0..3)
            .filter(|&edge| here.flags & HAS_COVER[edge] != 0)
            .filter_map(|edge| {
                // Seen from the triangle, its corners go around to the left.
                let ends = [corner(edge + 1)?, corner(edge)?];
                Some(Self { mesh, triangle: Some((triangle, edge)), ends, piece: pieces.at(triangle, edge)? })
            })
            .collect()
    }

    /// The edge with a piece, between two ends.
    pub(super) fn with_piece(mesh: Link<Navigation>, pieces: Pieces<'_>, piece: u16, ends: [Vec3; 2]) -> Self {
        Self { mesh, triangle: pieces.triangle_at(piece), ends, piece }
    }

    /// The number of the edge among those of all meshes. Saves have it.
    ///
    /// As everywhere in the original, two meshes whose forms have the same last four digits are the same.
    pub fn key(&self) -> u32 {
        self.mesh.id.0 << 16 | u32::from(self.piece)
    }

    pub(super) fn middle(&self) -> Vec3 {
        (self.ends[0] + self.ends[1]) * 0.5
    }

    /// Whether somebody behind it is protected from a threat, as far as the direction goes.
    pub(super) fn faces(&self, threat: Vec3, settings: &CoverSettings) -> bool {
        let forward = (self.ends[1] - self.ends[0]).cross(-Vec3::Z);
        let heading = |vector| maths::heading(vector).unwrap_or(f32::MAX);
        turn(heading(threat - self.middle()), heading(forward)).abs() <= settings.edge_angle.to_radians()
    }
}

/// A whole edge behind which one can hide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// The mesh.
    pub mesh: Link<Navigation>,
    /// The triangle from which one comes to it, and the edge of that, if they are known.
    pub triangle: Option<(u16, usize)>,
    /// Its left and its right end.
    pub ends: [Vec3; 2],
    /// The direction from the left end to the right one, one unit long.
    pub along: Vec3,
    /// The direction away from the edge to who hides there.
    pub back: Vec3,
    /// How long it is.
    pub length: f32,
    /// Its first and its last piece in the list of the mesh.
    pub pieces: [u16; 2],
}

impl Edge {
    /// The edge with some pieces, between two ends.
    pub fn new(mesh: Link<Navigation>, triangle: Option<(u16, usize)>, pieces: [u16; 2], ends: [Vec3; 2]) -> Self {
        let vector = ends[1] - ends[0];
        let along = maths::direction(vector);
        let length = if along == Vec3::ZERO { 0.0 } else { vector.length() };
        Self { mesh, triangle, ends, along, back: along.cross(Vec3::Z), length, pieces }
    }

    /// See [`MeshEdge::key`].
    pub fn key(&self) -> u32 {
        self.mesh.id.0 << 16 | u32::from(self.pieces[0])
    }

    /// A place on it, so far from its left end.
    pub fn at(&self, offset: f32) -> Vec3 {
        self.ends[0] + self.along * offset
    }

    /// How far from its left end a place is. This can be beyond both ends.
    pub fn offset_of(&self, place: Vec3) -> f32 {
        (place - self.ends[0]).dot(self.along)
    }

    /// The compass heading of somebody who faces it, in radians.
    pub fn heading(&self) -> f32 {
        maths::heading(-self.back).unwrap_or_default()
    }

    /// How far to the left of straight ahead somebody who faces it sees a place, in radians. It is negative to the right.
    pub fn angle_to(&self, from: Vec3, place: Vec3) -> f32 {
        turn(maths::raw_heading(place - from).unwrap_or(f32::MAX), self.heading())
    }

    /// On which side of a place on the edge a position is. In the middle counts as left.
    pub(super) fn side_of(&self, offset: f32, position: Vec3) -> Side {
        if self.along.dot(position - self.at(offset)) > 0.0 { Side::Right } else { Side::Left }
    }

    /// The least and the greatest height of the pieces between two places. Beyond an end there is nothing.
    ///
    /// Nothing if the mesh is not loaded any more.
    pub fn heights(&self, meshes: &Meshes, [from, to]: [f32; 2]) -> Option<[u8; 2]> {
        let pieces = Pieces::of(meshes, self.mesh)?;
        pieces.get(self.pieces[1])?;
        let mut least = if from < 0.0 || to > self.length { 0 } else { Piece::MOST };
        let mut greatest = 0;
        let scale = 1.0 / self.length;
        let (from, to) = (scale * from, scale * to);
        let is_alone = self.pieces[0] == self.pieces[1];
        for piece in pieces.between(self.pieces[0], self.pieces[1]) {
            if is_alone || !(piece.part(Side::Right) < from || piece.part(Side::Left) > to) {
                least = least.min(piece.height());
                greatest = greatest.max(piece.height());
            }
        }
        Some([least, greatest])
    }

    /// The same, where all that is beyond an end counts as the last piece there.
    pub(super) fn heights_within(&self, meshes: &Meshes, [from, to]: [f32; 2]) -> [u8; 2] {
        let scale = 1.0 / self.length;
        let (from, to) = ((scale * from).max(0.0), (scale * to).min(1.0));
        let Some(pieces) = Pieces::of(meshes, self.mesh) else { return [0; 2] };
        let first = pieces.follow(self.pieces[0], Side::Right, |piece| {
            piece.goes_on(Side::Right) && piece.part_of_edge(Side::Right) < from
        });
        let last = pieces
            .follow(first, Side::Right, |piece| piece.goes_on(Side::Right) && piece.part_of_edge(Side::Right) < to);
        pieces
            .between(first, last)
            .fold([u8::MAX, 0], |[least, greatest], piece| [least.min(piece.height()), greatest.max(piece.height())])
    }

    /// How high it is at one place. 0 beyond its ends, or if the mesh is not loaded any more.
    pub fn height_at(&self, meshes: &Meshes, offset: f32) -> u8 {
        let Some(pieces) = Pieces::of(meshes, self.mesh).filter(|pieces| pieces.get(self.pieces[1]).is_some()) else {
            return 0;
        };
        if !(0.0..=self.length).contains(&offset) {
            return 0;
        }
        if self.pieces[0] == self.pieces[1] {
            return pieces.get(self.pieces[0]).map_or(0, Piece::height);
        }
        let part = offset / self.length;
        pieces
            .between(self.pieces[0], self.pieces[1])
            .filter(|piece| piece.part(Side::Right) >= part && piece.part(Side::Left) <= part)
            .map(Piece::height)
            .find(|&height| height != 0)
            .unwrap_or(0)
    }

    /// Whether the edge itself is in the way of something at a position, which is higher than the ground there.
    pub fn hides(&self, meshes: &Meshes, position: Vec3) -> bool {
        let offset = self.offset_of(position);
        let height = self.height_at(meshes, offset);
        height != 0 && self.ends[0].z + self.along.z * offset + f32::from(height) >= position.z
    }

    /// The piece at a place.
    pub(super) fn piece_at(&self, pieces: Pieces<'_>, offset: f32) -> Option<u16> {
        let part = offset / self.length;
        (0.0..=1.0).contains(&part).then(|| {
            pieces.follow(self.pieces[0], Side::Right, |piece| {
                piece.goes_on(Side::Right) && piece.part_of_edge(Side::Right) < part
            })
        })
    }

    /// Whether the mesh still has it where it was.
    pub(super) fn is_there(&self, meshes: &Meshes, settings: &CoverSettings) -> bool {
        let Some(pieces) = Pieces::of(meshes, self.mesh) else { return false };
        let is_same_piece =
            self.triangle.is_some_and(|(triangle, edge)| pieces.at(triangle, edge) == Some(self.pieces[0]));
        is_same_piece && pieces.ends(self.pieces[0], self.pieces[1]).is_some_and(|ends| self.is_same(ends, settings))
    }

    fn is_same(&self, ends: [Vec3; 2], settings: &CoverSettings) -> bool {
        (0..2).all(|end| (ends[end] - self.ends[end]).abs().cmplt(Vec3::splat(settings.same_edge)).all())
    }

    /// Finds it again after the mesh has changed, perhaps with other pieces.
    pub(super) fn found_again(&self, meshes: &Meshes, settings: &CoverSettings) -> Option<Self> {
        let pieces = Pieces::of(meshes, self.mesh)?;
        let mut first = 0;
        for last in 0..self.count(pieces) {
            if pieces.get(last)?.goes_on(Side::Right) {
                continue;
            }
            if let Some(ends) = pieces.ends(first, last).filter(|&ends| self.is_same(ends, settings))
                && let Some(triangle) = pieces.triangle_at(first)
            {
                return Some(Self::new(self.mesh, Some(triangle), [first, last], ends));
            }
            first = last + 1;
        }
        None
    }

    fn count(&self, pieces: Pieces<'_>) -> u16 {
        u16::try_from(pieces.0.covers.len()).unwrap_or(u16::MAX)
    }
}

/// The least and the greatest height on the way from a place behind one edge to one behind another that is joined to it.
///
/// Nothing if there is no such way.
pub fn heights_on_way(
    meshes: &Meshes,
    (start, from): (&Edge, f32),
    (end, to): (&Edge, f32),
    side: Side,
) -> Option<[u8; 2]> {
    if start.key() == end.key() {
        let ends = if side == Side::Right { [from, to] } else { [to, from] };
        return Some(start.heights_within(meshes, ends));
    }
    let pieces = Pieces::of(meshes, start.mesh).filter(|_| start.mesh == end.mesh)?;
    let (mut number, last) = (start.piece_at(pieces, from)?, end.piece_at(pieces, to)?);
    let [mut least, mut greatest] = [pieces.get(number)?.height(); 2];
    for _ in 0..pieces.0.covers.len() {
        if number == last {
            return Some([least, greatest]);
        }
        let next = pieces.next_joined(number, side)?;
        let height = pieces.height_between(number, next, side)?;
        (least, greatest) = (least.min(height), greatest.max(height));
        number = next;
    }
    None
}
