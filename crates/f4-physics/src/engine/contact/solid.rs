//! Solid shapes with the corners of their sides, as contacts need them. Lengths are in meters.

use std::{collections::BTreeMap, f32::consts::PI, iter};

use glam::{DVec3, Mat3, Vec3};

use crate::{
    METER, Polyhedron,
    engine::body::Place,
    shape::{Corners, Shape},
};

/// A solid shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    /// Its corners.
    pub points: Vec<Vec3>,
    /// How far it reaches beyond them.
    pub radius: f32,
    /// Its sides, if they are known.
    pub sides: Vec<Side>,
    /// What kind of shape it is.
    pub kind: Kind,
}

/// What matters to contacts besides the corners and sides of a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// It touches others in one point only.
    Ball,
    /// Everything that is near a line. Its sides only stand for something round.
    Capsule,
    /// A triangle, or two that are about on one plane.
    Plate,
    /// Any other.
    Edged,
}

/// A flat side of a [`Solid`].
#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    /// Points outward.
    pub normal: Vec3,
    /// How far it is from the origin, along the normal.
    pub distance: f32,
    /// The places of its corners, counterclockwise if one looks at it from outside.
    pub corners: Vec<u16>,
    /// Half of the smallest angle to what is beside it, in steps of half a turn divided by 510. If something is turned
    /// by less, it still lies on this side.
    pub spread: u8,
}

/// Which side of a solid touches something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// One of the [`Solid::sides`].
    Side(u16),
    /// Corners that are about on one side, where sides are not known. Some can be the same.
    Corners([u16; 4]),
}

/// A plane with its corners.
#[derive(Clone, Debug, PartialEq)]
pub struct Polygon {
    /// Points outward.
    pub normal: Vec3,
    /// How far it is from the origin, along the normal.
    pub distance: f32,
    corners: [Vec3; MOST_CORNERS],
    count: usize,
}

/// The original leaves out corners of sides that have more.
pub const MOST_CORNERS: usize = 16;

/// How many steps of an angle there are in a radian.
pub const ANGLE_STEPS: f32 = 510.0 / PI;

impl Solid {
    /// A shape that is one solid piece, in another size. There is none for others.
    pub fn new(shape: &Shape, scale: f32) -> Option<Self> {
        // Divided, as most numbers then are what they were in meters, and not one digit more or less.
        let size = |length: f32| length / METER * scale;
        let place = |point: Vec3| point / METER * scale;
        match shape {
            Shape::Sphere { center, radius } => {
                Some(Self { points: vec![place(*center)], radius: size(*radius), sides: Vec::new(), kind: Kind::Ball })
            }
            Shape::Capsule { ends, radius } => Some(Self::capsule(ends.map(place), size(*radius))),
            Shape::Convex { points, sides, corners, radius } => {
                let points: Vec<_> = points.iter().map(|&point| place(point)).collect();
                let planes: Vec<_> = sides.iter().map(|side| (side.normal, size(side.distance))).collect();
                let sides = known_sides(&points, &planes, corners).unwrap_or_else(|| with_corners(&points, &planes));
                Some(Self { points, radius: size(*radius), sides, kind: Kind::Edged })
            }
            Shape::Mesh(_) | Shape::Heights(_) | Shape::Compound(_) => None,
        }
    }

    /// Everything that is near a line: a very thin block around it, with almost all of the radius.
    fn capsule(ends: [Vec3; 2], radius: f32) -> Self {
        /// The original does not work the angles of these sides out.
        const SPREAD: u8 = 4;
        /// The corners of each side, by the numbers of the corners. A bit that is set stands for the low end of an axis.
        const SIDES: [(Vec3, [u16; 4]); 6] = [
            (Vec3::NEG_Y, [7, 6, 2, 3]),
            (Vec3::Z, [3, 2, 0, 1]),
            (Vec3::NEG_Z, [7, 5, 4, 6]),
            (Vec3::Y, [1, 0, 4, 5]),
            (Vec3::NEG_X, [1, 5, 7, 3]),
            (Vec3::X, [2, 6, 4, 0]),
        ];

        let way = ends[1] - ends[0];
        let length = way.length();
        let along = way.try_normalize().unwrap_or(Vec3::X);
        let axes = Mat3::from_cols(along, across(along).0, across(along).1);
        let middle = (ends[0] + ends[1]) * 0.5;
        let thickness = radius * CAPSULE_THICKNESS;
        let half_size = Vec3::new(length * 0.5 + thickness, thickness, thickness);
        let corner = |index: u16| {
            let sign = |axis: u16| if index >> axis & 1 == 0 { 1.0 } else { -1.0 };
            middle + axes * (half_size * Vec3::new(sign(0), sign(1), sign(2)))
        };
        let side = |(normal, corners): (Vec3, [u16; 4])| {
            let distance = half_size.dot(normal.abs()) + (axes * normal).dot(middle);
            Side { normal: axes * normal, distance, corners: corners.into_iter().collect(), spread: SPREAD }
        };
        Self {
            points: (0..8).map(corner).collect(),
            radius: rim_of_capsule(radius),
            sides: SIDES.map(side).to_vec(),
            kind: Kind::Capsule,
        }
    }

    /// A triangle, or two that share the line from the first to the third corner and are about on one plane.
    pub fn plate(corners: &[Vec3], radius: f32) -> Self {
        /// A plate has nothing beside its sides but the other one.
        const SPREAD: u8 = 127;

        let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize_or_zero();
        let count = corners.len() as u16;
        let front = Side { normal, distance: normal.dot(corners[0]), corners: (0..count).collect(), spread: SPREAD };
        let back =
            Side { normal: -normal, distance: -front.distance, corners: (0..count).rev().collect(), spread: SPREAD };
        Self { points: corners.to_vec(), radius, sides: vec![front, back], kind: Kind::Plate }
    }

    /// The same solid somewhere else.
    #[must_use]
    pub fn at(&self, place: &Place) -> Self {
        let sides = self.sides.iter().map(|side| {
            let normal = place.rotation * side.normal;
            Side { normal, distance: side.distance + normal.dot(place.position), ..side.clone() }
        });
        Self { points: self.points.iter().map(|&point| place.point(point)).collect(), sides: sides.collect(), ..*self }
    }

    /// The side that touches something in a direction, and how far it can turn without another one touching it.
    ///
    /// `point` is the nearest point of the solid, without the radius, and `known` is the side that touched it last.
    pub fn touching(&self, direction: Vec3, point: Vec3, known: Option<Face>) -> (Face, u8) {
        if self.sides.is_empty() {
            let face = match known {
                Some(Face::Corners(corners)) if self.still_touches(corners, direction, point) => corners,
                _ => self.corners_towards(direction, point),
            };
            return (Face::Corners(face), 0);
        }
        let is_within = |side: &Side| side.normal.dot(direction) >= (f32::from(side.spread) / ANGLE_STEPS).cos();
        let index = match known {
            Some(Face::Side(index)) if self.sides.get(usize::from(index)).is_some_and(is_within) => index,
            _ => self.side_towards(direction, point, known),
        };
        (Face::Side(index), self.sides[usize::from(index)].spread)
    }

    /// The corner that is farthest in a direction.
    pub fn farthest(&self, direction: Vec3) -> Vec3 {
        let farther = |one: Vec3, other: Vec3| if other.dot(direction) > one.dot(direction) { other } else { one };
        self.points.iter().copied().reduce(farther).unwrap_or_default()
    }

    /// The side beyond which a point is the farthest, or under which it is the least deep.
    pub fn side_beyond(&self, point: Vec3) -> u16 {
        let beyond = |side: &Side| side.normal.dot(point) - side.distance;
        let sides = (0..).zip(&self.sides).map(|(index, side)| (index, beyond(side)));
        sides.reduce(|best, side| if side.1 > best.1 { side } else { best }).map_or(0, |(index, _)| index)
    }

    /// Whether it takes part in contacts with triangles inside of a surface as its own sides, without the edges of these.
    pub fn slides(&self) -> bool {
        matches!(self.kind, Kind::Edged | Kind::Capsule | Kind::Plate)
            && !self.sides.is_empty()
            && self.sides.iter().all(|side| side.corners.len() <= MOST_CORNERS)
    }

    fn side_towards(&self, direction: Vec3, point: Vec3, known: Option<Face>) -> u16 {
        let along = |side: &Side| side.normal.dot(direction);
        // The first of several.
        let best = (0..self.sides.len())
            .rev()
            .max_by(|&one, &other| along(&self.sides[one]).total_cmp(&along(&self.sides[other])));
        let best = best.unwrap_or_default() as u16;
        let side = &self.sides[usize::from(best)];
        let is_within = along(side) >= (f32::from(side.spread) / ANGLE_STEPS).cos();
        if self.kind != Kind::Edged || is_within && known != Some(Face::Side(best)) {
            return best;
        }
        // An edge or a corner touches it. Of the sides there, one may be better than what looks that way most.
        let beside = match self.corners_at(direction, point)[..] {
            [corner] => self.side_at_corner(corner, direction),
            [one, other] => self.side_at_edge(one, other, direction),
            _ => None,
        };
        beside.unwrap_or(best)
    }

    /// The corners that are farthest in a direction: those of a side or an edge, or a single one. If the point is at an
    /// end of the edge, only that one counts.
    pub fn corners_at(&self, direction: Vec3, point: Vec3) -> Vec<u16> {
        /// What counts as equally far, compared with the size.
        const SAME: f32 = 1e-5;

        let along = |point: Vec3| (point - self.points[0]).dot(direction);
        let farthest = self.points.iter().map(|&point| along(point)).fold(f32::NEG_INFINITY, f32::max);
        let size = size(&self.points);
        let is_at = |&index: &usize| along(self.points[index]) >= farthest - size * SAME;
        let corners: Vec<_> = (0..self.points.len()).filter(is_at).take(3).map(|index| index as u16).collect();
        let place = |corner: u16| self.points[usize::from(corner)];
        match corners[..] {
            [one, other] => {
                let is_near = |corner: &u16| place(*corner).distance(point) <= size * SAME;
                [one, other].into_iter().find(is_near).map_or(corners, |corner| vec![corner])
            }
            _ => corners,
        }
    }

    /// Of the sides at a corner, the one beside the edge that goes the least away from a direction.
    fn side_at_corner(&self, corner: u16, direction: Vec3) -> Option<u16> {
        let place = |corner: u16| self.points[usize::from(corner)];
        let edges = self.sides.iter().zip(0..).flat_map(|(side, index)| {
            let next = side.corners.iter().cycle().skip(1);
            side.corners.iter().zip(next).filter_map(move |(&one, &other)| match corner {
                _ if one == corner => Some((index, side, other)),
                _ if other == corner => Some((index, side, one)),
                _ => None,
            })
        });
        let mut best = None;
        for (index, side, other) in edges {
            let drop = (place(corner) - place(other)).normalize_or_zero().dot(direction);
            let along = side.normal.dot(direction);
            let is_better =
                best.is_none_or(|(_, lowest, farthest)| drop < lowest || drop == lowest && along > farthest);
            if drop < 1.0 && is_better {
                best = Some((index, drop, along));
            }
        }
        best.map(|(index, ..)| index)
    }

    /// Of the two sides at an edge, the one that looks more into a direction.
    fn side_at_edge(&self, one: u16, other: u16, direction: Vec3) -> Option<u16> {
        let has_edge = |side: &Side| side.corners.contains(&one) && side.corners.contains(&other);
        let mut beside = (0..).zip(&self.sides).filter(|(_, side)| has_edge(side)).take(2);
        let (first, side) = beside.next()?;
        let is_second = |second: &(u16, &Side)| second.1.normal.dot(direction) > side.normal.dot(direction);
        Some(beside.next().filter(is_second).map_or(first, |(second, _)| second))
    }

    /// Whether corners that touched something in a direction still do.
    fn still_touches(&self, corners: [u16; 4], direction: Vec3, point: Vec3) -> bool {
        /// The cosine of how far it may have turned.
        const TURNED: f32 = 0.99;
        /// How far beyond the edges a point may be, compared with their lengths.
        const MARGIN: f32 = 1e-3;

        let polygon = self.polygon(Face::Corners(corners));
        if polygon.normal.dot(direction) <= TURNED {
            return false;
        }
        let corners = polygon.corners();
        let is_in_half = |at: usize| {
            let sides = [corners[(at + 1) % 4] - corners[at], corners[(at + 3) % 4] - corners[at]];
            let space = Mat3::from_cols(sides[0], sides[1], sides[0].cross(sides[1]));
            if space.determinant().abs() < 1e-18 {
                return false;
            }
            let Vec3 { x, y, .. } = space.inverse() * (point - corners[at]);
            x >= -MARGIN && y >= -MARGIN && x + y <= 1.0 + MARGIN
        };
        is_in_half(0) || is_in_half(2)
    }

    /// Up to four corners that are about on one side, which looks into a direction.
    fn corners_towards(&self, direction: Vec3, point: Vec3) -> [u16; 4] {
        /// How far the plane is moved out, so that what is almost on it counts too.
        const LIFT: f32 = 0.01;
        /// How flat the whole has to be for a fourth corner.
        const FLAT: f32 = 0.9;

        let place = |corner: u16| self.points[usize::from(corner)];
        let count = self.points.len() as u16;
        let found = self.corners_at(direction, point);
        let inward = -direction;
        let first = found.first().copied().unwrap_or_default();
        // The corner that is the least below the first one.
        let second = found.get(1).copied().unwrap_or_else(|| {
            let drop = |corner: u16| (place(corner) - place(first) + inward * LIFT).normalize_or_zero().dot(inward);
            (0..count)
                .filter(|&corner| corner != first || count == 1)
                .fold(first, |best, corner| if best == first || drop(corner) < drop(best) { corner } else { best })
        });
        // The one that is farthest from the line between them, as long as it is not far below.
        let third = found.get(2).copied().unwrap_or_else(|| {
            let edge = (place(second) - place(first)).normalize_or_zero();
            let down = inward - edge * inward.dot(edge);
            let aside = down.cross(edge);
            let slope = |corner: u16| {
                let way = place(corner) - place(first);
                let (down, aside) = (way.dot(down) + LIFT, way.dot(aside));
                aside * aside / (down * down)
            };
            (0..count).fold(first, |best, corner| if slope(corner) > slope(best) { corner } else { best })
        });
        let (second, third) = {
            let normal = (place(third) - place(second)).cross(place(second) - place(first));
            if inward.dot(normal) >= 0.0 { (third, second) } else { (second, third) }
        };
        let corners = [first, second, third];
        let normal = (place(second) - place(first)).cross(place(third) - place(second)).normalize_or_zero();
        // A fourth corner comes between two of them, if it is beyond the edge there and about on the plane.
        let mut best = (f32::NEG_INFINITY, 0, first);
        for corner in 0..count {
            for at in 0..3 {
                let edge = (place(corners[(at + 1) % 3]) - place(corners[at])).normalize_or_zero();
                let way = place(corner) - place(corners[at]) + inward * LIFT;
                let flatness = -edge.cross(way).normalize_or_zero().dot(normal);
                if flatness > best.0 {
                    best = (flatness, at + 1, corner);
                }
            }
        }
        let mut all = [first, second, third, third];
        if best.0 > FLAT {
            all.copy_within(best.1..3, best.1 + 1);
            all[best.1] = best.2;
        }
        // The same corners always come in the same order, so that one knows them again.
        let lowest = (0..4).min_by_key(|&at| all[at]).unwrap_or_default();
        all.rotate_left(lowest);
        // So far they are clockwise.
        all.reverse();
        all
    }

    /// The plane and corners of a side.
    pub fn polygon(&self, face: Face) -> Polygon {
        let place = |corner: &u16| self.points.get(usize::from(*corner)).copied().unwrap_or_default();
        match face {
            Face::Side(index) => {
                let Some(side) = self.sides.get(usize::from(index)) else { return Polygon::new(Vec3::ZERO, 0.0, []) };
                Polygon::new(side.normal, side.distance, side.corners.iter().map(place))
            }
            Face::Corners(corners) => {
                let corners = corners.map(|corner| place(&corner));
                let normal = (corners[2] - corners[0]).cross(corners[3] - corners[1]).normalize_or_zero();
                Polygon::new(normal, normal.dot(corners[0]), corners)
            }
        }
    }
}

impl Polygon {
    fn new(normal: Vec3, distance: f32, from: impl IntoIterator<Item = Vec3>) -> Self {
        let mut polygon = Self { normal, distance, corners: [Vec3::ZERO; MOST_CORNERS], count: 0 };
        for (place, corner) in polygon.corners.iter_mut().zip(from) {
            *place = corner;
            polygon.count += 1;
        }
        polygon
    }

    /// Its corners, counterclockwise if one looks at it from outside.
    pub fn corners(&self) -> &[Vec3] {
        &self.corners[..self.count]
    }
}

/// How thick the block inside of a capsule is, compared with its radius.
const CAPSULE_THICKNESS: f32 = 0.01;

/// How far a capsule reaches beyond the block inside of it. For another capsule, this is all of its radius.
pub fn rim_of_capsule(radius: f32) -> f32 {
    radius - radius * CAPSULE_THICKNESS
}

/// Two directions that are at right angles to another one and to each other.
pub fn across(direction: Vec3) -> (Vec3, Vec3) {
    let side = if direction.x.abs() > direction.z.abs() {
        Vec3::new(-direction.y, direction.x, 0.0)
    } else {
        Vec3::new(0.0, -direction.z, direction.y)
    };
    let side = side.normalize_or(Vec3::Y);
    (side, direction.cross(side))
}

/// The sides with the corners that somebody knows, if there are some for each side that can be right.
fn known_sides(points: &[Vec3], planes: &[(Vec3, f32)], known: &[Corners]) -> Option<Vec<Side>> {
    let fits = |Corners { corners, .. }: &Corners| {
        corners.len() > 2 && corners.iter().all(|&corner| usize::from(corner) < points.len())
    };
    let side = |(&(normal, distance), Corners { corners, spread }): (&(Vec3, f32), &Corners)| {
        let corners = corners.iter().copied().take(MOST_CORNERS).collect();
        Side { normal, distance, corners, spread: *spread }
    };
    (known.len() == planes.len() && known.iter().all(fits)).then(|| planes.iter().zip(known).map(side).collect())
}

/// Finds the corners of each side and how far it is turned away from what is beside it.
fn with_corners(points: &[Vec3], planes: &[(Vec3, f32)]) -> Vec<Side> {
    let corners = corners_by_hull(points, planes);
    let side = |(at, &(normal, distance)): (usize, &(Vec3, f32))| {
        let by_hull = corners.as_ref().map(|corners| corners[at].clone()).filter(|corners| corners.len() > 2);
        let corners = by_hull.unwrap_or_else(|| corners_near(points, normal, distance));
        Side { normal, distance, corners: fewer(points, corners), spread: 0 }
    };
    let mut sides: Vec<_> = planes.iter().enumerate().map(side).collect();
    let spreads: Vec<_> = (0..sides.len()).map(|index| spread(points, &sides, index)).collect();
    for (side, spread) in sides.iter_mut().zip(spreads) {
        side.spread = spread;
    }
    sides
}

/// The corners of each side by the triangles around the points: each belongs to the side that looks the same way, and the
/// corners of a side are around all that belong to it.
fn corners_by_hull(points: &[Vec3], planes: &[(Vec3, f32)]) -> Option<Vec<Vec<usize>>> {
    let index = |corner: DVec3| points.iter().position(|point| point.as_dvec3() == corner);
    // From each corner of a side to the next one.
    let mut next = vec![BTreeMap::new(); planes.len()];
    for triangle in Polyhedron::around(points)?.triangles() {
        let normal = (triangle[1] - triangle[0]).cross(triangle[2] - triangle[0]).normalize().as_vec3();
        let along = |side: &usize| planes[*side].0.dot(normal);
        let side = (0..planes.len()).max_by(|one, other| along(one).total_cmp(&along(other)))?;
        let [a, b, c] = triangle.map(index);
        for (from, to) in [(a?, b?), (b?, c?), (c?, a?)] {
            // An edge that two triangles of a side share is none of the side.
            if next[side].get(&to) == Some(&from) {
                next[side].remove(&to);
            } else {
                next[side].insert(from, to);
            }
        }
    }
    let around = |next: &BTreeMap<usize, usize>| {
        let first = next.keys().next().copied();
        let corners: Vec<_> =
            iter::successors(first, |corner| next.get(corner).copied().filter(|corner| Some(*corner) != first))
                .take(next.len() + 1)
                .collect();
        // If not all are on the way around, it is no simple side.
        if corners.len() == next.len() { corners } else { Vec::new() }
    };
    Some(next.iter().map(around).collect())
}

/// The corners of a side by how near they are to it, counterclockwise if one looks at it from outside.
fn corners_near(points: &[Vec3], normal: Vec3, distance: f32) -> Vec<usize> {
    /// How far a corner may be from its side, compared with the size of the whole.
    const PRECISION: f32 = 3e-5;
    /// The same compared with the corner that is the third nearest, as a side has at least three.
    const MORE: f32 = 1.5;

    let away = |index: usize| (normal.dot(points[index]) - distance).abs();
    let mut nearest: Vec<_> = (0..points.len()).map(away).collect();
    nearest.sort_by(f32::total_cmp);
    let limit = nearest.get(2).map_or(0.0, |third| third * MORE).max(size(points) * PRECISION);
    let mut corners: Vec<_> = (0..points.len()).filter(|&index| away(index) <= limit).collect();
    let middle = corners.iter().map(|&corner| points[corner]).sum::<Vec3>() / corners.len().max(1) as f32;
    let (u, v) = across(normal);
    let angle = |corner: &usize| {
        let way = points[*corner] - middle;
        way.dot(v).atan2(way.dot(u))
    };
    corners.sort_by(|one, other| angle(one).total_cmp(&angle(other)));
    corners
}

/// How far points reach from the first one along the axes.
fn size(points: &[Vec3]) -> f32 {
    points.iter().map(|point| (*point - points[0]).abs().max_element()).fold(0.0, f32::max)
}

/// Leaves out corners of a side that has too many: those that are the nearest to the line between their neighbors. The
/// lowest comes first.
fn fewer(points: &[Vec3], mut corners: Vec<usize>) -> Vec<u16> {
    while corners.len() > MOST_CORNERS {
        let count = corners.len();
        let height = |&at: &usize| {
            let [before, own, after] = [at + count - 1, at, at + 1].map(|at| points[corners[at % count]]);
            (own - before).cross(after - own).length()
        };
        let flattest = (0..count).min_by(|one, other| height(one).total_cmp(&height(other)));
        corners.remove(flattest.unwrap_or_default());
    }
    let first = (0..corners.len()).min_by_key(|&at| corners[at]).unwrap_or_default();
    corners.rotate_left(first);
    corners.into_iter().map(|corner| corner as u16).collect()
}

/// Half of the smallest angle between a side and the edges that go away from it, in the steps of [`Side::spread`].
fn spread(points: &[Vec3], sides: &[Side], index: usize) -> u8 {
    let side = &sides[index];
    let polygon: Vec<_> = side.corners.iter().map(|&corner| points[usize::from(corner)]).collect();
    let mut smallest = 1.0_f32;
    for other in sides {
        for (at, one) in other.corners.iter().enumerate() {
            let next = &other.corners[(at + 1) % other.corners.len()];
            let end = match (side.corners.contains(one), side.corners.contains(next)) {
                (true, false) => next,
                (false, true) => one,
                _ => continue,
            };
            let end = points[usize::from(*end)];
            let way = nearest(&polygon, side.normal, end) - end;
            smallest = smallest.min(way.normalize_or_zero().dot(side.normal));
        }
    }
    // What is not a number or negative becomes 0.
    (smallest.asin() * 0.5 * ANGLE_STEPS + 0.5) as u8
}

/// The point of a flat side that is nearest to a point.
fn nearest(polygon: &[Vec3], normal: Vec3, point: Vec3) -> Vec3 {
    let edges = || polygon.iter().zip(polygon.iter().cycle().skip(1));
    let is_inside = |(&from, &to): (&Vec3, &Vec3)| (to - from).cross(point - from).dot(normal) >= 0.0;
    if edges().all(is_inside) {
        return point - normal * normal.dot(point - polygon[0]);
    }
    let on_edge = edges().map(|(&from, &to)| {
        let edge = to - from;
        from + edge * ((point - from).dot(edge) / edge.length_squared()).clamp(0.0, 1.0)
    });
    on_edge.min_by(|one, other| one.distance_squared(point).total_cmp(&other.distance_squared(point))).unwrap_or(point)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block whose first side has some corners that somebody knows, and the others the right ones with an angle of 9.
    fn block(first: &[u16]) -> Solid {
        let Shape::Convex { points, sides, radius, .. } = Shape::block(Vec3::ONE * METER) else { panic!("no block") };
        let found = Solid::new(&Shape::block(Vec3::ONE * METER), 1.0).expect("it is solid");
        let mut corners: Vec<_> =
            found.sides.into_iter().map(|side| Corners { corners: side.corners, spread: 9 }).collect();
        corners[0].corners = first.to_vec();
        Solid::new(&Shape::Convex { points, sides, corners, radius }, 1.0).expect("it is solid")
    }

    #[test]
    fn most_lengths_keep_their_last_digit() {
        let lengths = (1..=1000).map(|step| step as f32 * 0.001_37);
        let comes_back = |&length: &f32| {
            let block = Solid::new(&Shape::block(Vec3::splat(length * METER)), 1.0).expect("it is solid");
            block.points[0] == Vec3::splat(-length) || block.points[7] == Vec3::splat(length)
        };
        // Times 1 / METER, it would be 8 of 10.
        assert!(lengths.filter(comes_back).count() > 900);
    }

    #[test]
    fn known_corners_count_if_they_can_be_right() {
        // The side to the east has the corners with an odd number.
        let found = Solid::new(&Shape::block(Vec3::ONE * METER), 1.0).expect("it is solid");
        assert_eq!(found.sides[0].corners, [1, 3, 7, 5]);
        // Another first corner is as right, and stays as somebody knows it.
        let known = block(&[3, 7, 5, 1]);
        assert_eq!((&known.sides[0].corners[..], known.sides[0].spread), (&[3, 7, 5, 1][..], 9));
        // There is no corner with the number 8, and a side has more than two.
        assert_eq!([block(&[1, 3, 7, 8]), block(&[1, 3])], [found.clone(), found]);
    }
}
