//! Finding the triangle that somebody stands on.

use f4_forms::navmesh::{Grid, NavMesh};
use glam::{Vec3, Vec3Swizzles};

use crate::{
    meshes::{Location, MeshKey, Meshes, TriangleAt, center, corners, is_deleted, surface},
    plane,
    walker::{Moves, Surface},
};

/// Which triangles count as those that somebody stands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// How far the triangle can be below the position. What a triangle has of room above it counts if that is more.
    pub down: f32,
    /// How far the triangle can be above the position.
    pub up: f32,
    /// If given, only triangles on which such an actor can be.
    pub moves: Option<Moves>,
    /// If given, the height of the water. Actors in it can be far above triangles under water.
    pub water: Option<f32>,
}

impl Reach {
    /// What counts as standing there if nothing else is known.
    pub const USUAL: Self = Self { down: 180.0, up: 64.0, moves: None, water: None };

    fn includes(&self, position: Vec3, ground: Vec3, room: f32, surface: Surface) -> bool {
        /// How far the ground under water can be above somebody who swims.
        const UP_IN_WATER: f32 = 64.0;
        let height = position.z - ground.z;
        let floats = self.moves.is_some_and(|moves| moves.contains(Moves::FLOAT));
        if let Some(water) = self.water
            && !floats
            && surface.contains(Surface::WATER)
        {
            return if height >= 0.0 { position.z <= water } else { -height <= UP_IN_WATER };
        }
        let down = if floats { f32::MAX } else { self.down.max(room) };
        self.moves.is_none_or(|moves| moves.can_be_on(surface))
            && if height >= 0.0 { height <= down } else { -height <= self.up }
    }
}

/// What [`Meshes::closest_triangle`] found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closest {
    /// The triangle.
    pub at: TriangleAt,
    /// Whether the position is over or under the triangle, and not only close to it.
    pub is_on: bool,
}

/// The triangles in the square of the grid at a position, if it is not beside the grid.
fn in_square(grid: &Grid, position: Vec3) -> Option<&[u16]> {
    let place = |axis: usize| {
        let value = position[axis];
        let is_inside = value >= grid.min[axis] && value <= grid.max[axis];
        is_inside.then(|| ((value - grid.min[axis]) / grid.square[axis]).floor() as u32)
    };
    let [column, row] = [place(0)?, place(1)?].map(|place| place.min(grid.size - 1));
    grid.triangles.get((row * grid.size + column) as usize).map(Vec::as_slice)
}

/// All triangles in the squares that touch a box around a position.
///
/// They are almost in the order of the mesh: where one comes twice, the last of the list takes the place of the second.
/// The original does this to be fast, and [which way out](crate::line) somebody finds can depend on it.
pub(crate) fn around(grid: &Grid, position: Vec3, distance: f32) -> Vec<u16> {
    let last = grid.size - 1;
    let place = |axis: usize, value: f32| {
        // Negative numbers become 0.
        (((value - grid.min[axis]) / grid.square[axis]).floor() as u32).min(last)
    };
    let [columns, rows] =
        [0, 1].map(|axis| place(axis, position[axis] - distance)..=place(axis, position[axis] + distance));
    let squares = rows.flat_map(|row| columns.clone().map(move |column| (row * grid.size + column) as usize));
    let mut triangles: Vec<_> = squares.flat_map(|square| grid.triangles[square].iter().copied()).collect();
    triangles.sort_unstable();
    let second: Vec<_> = (1..triangles.len()).filter(|&place| triangles[place] == triangles[place - 1]).collect();
    for place in second.into_iter().rev() {
        triangles.swap_remove(place);
    }
    triangles
}

/// How far a position is from the room over a triangle: 0 within it, and negative below the ground.
pub(crate) fn distance_from_room(mesh: &NavMesh, triangle: u16, position: Vec3, reach: &Reach) -> Option<f32> {
    let height = plane::height_over(corners(mesh, triangle), position)?;
    let triangle = &mesh.triangles[usize::from(triangle)];
    let ground = position.with_z(position.z - height);
    let distance = if height > triangle.height { height - triangle.height } else { height.min(0.0) };
    reach.includes(position, ground, triangle.height, surface(triangle)).then_some(distance)
}

/// Somebody this close to a triangle does not look for a closer one.
const CLOSE_ENOUGH: f32 = 1.0;

impl Meshes {
    /// The triangle that somebody at this position stands on, and how far its room is from there.
    ///
    /// Of several that lie on top of each other, this is the closest, or the first that is closer than 1.
    ///
    /// # Panics
    ///
    /// If the mesh is no longer loaded.
    pub fn triangle_below(&self, key: MeshKey, position: Vec3, reach: &Reach) -> Option<(TriangleAt, f32)> {
        let mesh = self.mesh(key);
        on_triangle(mesh, in_square(&mesh.grid, position)?, position, reach)
            .map(|(triangle, distance)| (TriangleAt { mesh: key, triangle }, distance))
    }

    /// The triangle at a position close to another triangle: this one, or else another one of the same mesh.
    pub(crate) fn triangle_at_or_around(&self, hint: TriangleAt, position: Vec3) -> Option<TriangleAt> {
        let distance = distance_from_room(self.mesh(hint.mesh), hint.triangle, position, &Reach::USUAL);
        if distance.is_some_and(|distance| distance <= 0.0) {
            return Some(hint);
        }
        self.triangle_exactly_below(hint.mesh, position)
    }

    /// The triangle below a position that is neither under the ground nor over the room above it.
    pub(crate) fn triangle_exactly_below(&self, key: MeshKey, position: Vec3) -> Option<TriangleAt> {
        let below = self.triangle_below(key, position, &Reach::USUAL);
        below.filter(|&(_, distance)| distance == 0.0).map(|(at, _)| at)
    }

    /// The triangle that somebody stands on, or else one of those nearby.
    ///
    /// It looks in the same square of the grid only. Outside of the grid, or if that square is empty, it is the triangle
    /// whose middle is closest, even if that is deleted.
    ///
    /// # Panics
    ///
    /// If the mesh is no longer loaded.
    pub fn closest_triangle(&self, key: MeshKey, position: Vec3, reach: &Reach) -> Option<Closest> {
        self.closest_with_distance(key, position, reach).map(|(closest, _)| closest)
    }

    /// The closest triangle, and how far its room is if the position is over or under it.
    fn closest_with_distance(&self, key: MeshKey, position: Vec3, reach: &Reach) -> Option<(Closest, Option<f32>)> {
        let mesh = self.mesh(key);
        let beside = |triangle| (Closest { at: TriangleAt { mesh: key, triangle }, is_on: false }, None);
        let square = in_square(&mesh.grid, position).filter(|triangles| !triangles.is_empty());
        let Some(square) = square else {
            let all = (0..=u16::MAX).take(mesh.triangles.len());
            return closest_middle(mesh, all, position, reach).map(beside);
        };
        if let Some((triangle, distance)) = on_triangle(mesh, square, position, reach) {
            return Some((Closest { at: TriangleAt { mesh: key, triangle }, is_on: true }, Some(distance)));
        }
        let present = square.iter().copied().filter(|&triangle| !is_deleted(&mesh.triangles[usize::from(triangle)]));
        closest_middle(mesh, present, position, reach).map(beside)
    }

    /// The triangle that somebody stands on, on any of these meshes.
    ///
    /// It is the one whose room is closest, or that of the first mesh where it is closer than 1.
    pub(crate) fn triangle_below_any(&self, keys: &[MeshKey], position: Vec3, reach: &Reach) -> Option<TriangleAt> {
        let mut best: Option<(TriangleAt, f32)> = None;
        for (at, distance) in keys.iter().filter_map(|&key| self.triangle_below(key, position, reach)) {
            if best.is_none_or(|(_, least)| distance < least) {
                best = Some((at, distance));
            }
            if distance < CLOSE_ENOUGH {
                break;
            }
        }
        best.map(|(at, _)| at)
    }

    /// The place on one of these meshes that is closest to a position, more or less: the middles of triangles count,
    /// and a height counts more than a distance on the level.
    ///
    /// # Panics
    ///
    /// If a mesh is no longer loaded.
    pub fn closest_place(&self, keys: &[MeshKey], position: Vec3, reach: &Reach) -> Option<Location> {
        /// How much more a height above the triangle counts, and one below it.
        const ABOVE: f32 = 5.0;
        const BELOW: f32 = 10.0;
        /// How far the place is inside the triangle, as part of the way from its edge to its middle.
        const INSIDE: f32 = 0.1;
        let (mut best, mut least) = (None, f32::MAX);
        for &key in keys {
            let Some((Closest { at, .. }, distance)) = self.closest_with_distance(key, position, reach) else {
                continue;
            };
            if distance.is_some_and(|distance| distance < CLOSE_ENOUGH) {
                let height = plane::height_at(self.corners(at), position).unwrap_or(position.z);
                return Some(Location { at, position: position.with_z(height) });
            }
            let offset = position - self.center(at);
            let weight = if offset.z >= 0.0 { ABOVE } else { BELOW };
            let distance = offset.xy().length_squared() + offset.z * weight * offset.z;
            if distance < least {
                (best, least) = (Some(at), distance);
            }
        }
        let at = best?;
        let (middle, corners) = (self.center(at), self.corners(at));
        let edges = (0..3).map(|edge| [corners[edge], corners[(edge + 1) % 3]]);
        let border = edges
            .filter(|[start, end]| start != end)
            .find_map(|edge| plane::crossing_on_first(edge, [middle, position]));
        let position = match border {
            Some(border) => middle * INSIDE + border * (1.0 - INSIDE),
            None if plane::height_over(corners, position).is_some() => {
                position.with_z(plane::height_at(corners, position).unwrap_or(position.z))
            }
            None => middle,
        };
        Some(Location { at, position })
    }
}

fn on_triangle(mesh: &NavMesh, triangles: &[u16], position: Vec3, reach: &Reach) -> Option<(u16, f32)> {
    let mut best: Option<(u16, f32)> = None;
    for &triangle in triangles {
        if is_deleted(&mesh.triangles[usize::from(triangle)]) {
            continue;
        }
        let Some(distance) = distance_from_room(mesh, triangle, position, reach) else { continue };
        let distance = distance.abs();
        if best.is_none_or(|(_, least)| distance < least) {
            best = Some((triangle, distance));
        }
        if distance < CLOSE_ENOUGH {
            break;
        }
    }
    best
}

fn closest_middle(mesh: &NavMesh, triangles: impl Iterator<Item = u16>, position: Vec3, reach: &Reach) -> Option<u16> {
    let (mut best, mut least) = (None, f32::MAX);
    for place in triangles {
        let middle = center(mesh, place);
        let distance = (middle - position).length_squared();
        let triangle = &mesh.triangles[usize::from(place)];
        if distance < least && reach.includes(position, middle, triangle.height, surface(triangle)) {
            (best, least) = (Some(place), distance);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use f4_forms::{Link, form::FormId, navmesh::Triangle};

    use super::*;
    use crate::test_floor::Floor;

    #[test]
    fn triangles_around_come_once() {
        let triangles = vec![vec![0, 1, 2], vec![1, 3], vec![2, 4], vec![5, 6]];
        let grid = Grid { size: 2, square: [10.0; 2], min: [0.0; 3], max: [20.0; 3], triangles };
        // All four squares, two of them, and one far away from the mesh.
        assert_eq!(around(&grid, Vec3::new(10.0, 10.0, 0.0), 1.0), [0, 1, 5, 2, 6, 3, 4]);
        assert_eq!(around(&grid, Vec3::new(10.0, 1.0, 0.0), 1.0), [0, 1, 3, 2]);
        assert_eq!(around(&grid, Vec3::new(90.0, 90.0, 0.0), 1.0), [5, 6]);
        assert_eq!(around(&grid, Vec3::new(-90.0, -90.0, 0.0), 1.0), [0, 1, 2]);
    }

    #[test]
    fn squares_include_the_border_of_the_grid() {
        let triangles = vec![vec![0], vec![1], vec![2], vec![3]];
        let grid = Grid { size: 2, square: [10.0; 2], min: [0.0; 3], max: [20.0; 3], triangles };
        let at = |x, y| in_square(&grid, Vec3::new(x, y, 500.0)).map(|square| square[0]);
        assert_eq!([at(0.0, 0.0), at(10.0, 0.0), at(0.0, 10.0)], [Some(0), Some(1), Some(2)]);
        assert_eq!([at(20.0, 20.0), at(20.1, 20.0), at(0.0, -0.1)], [Some(3), None, None]);
    }

    #[test]
    fn the_first_that_is_close_enough_counts() {
        // Two triangles on top of each other, the second one lower.
        let stacked = |lower: f32, height: f32| {
            let corners = |z| [[0.0, 0.0, z], [10.0, 0.0, z], [0.0, 10.0, z]];
            let triangle =
                |first| Triangle { vertices: [first, first + 1, first + 2], height: 100.0, ..Triangle::default() };
            let grid = Grid { size: 1, square: [10.0; 2], min: [0.0; 3], max: [10.0; 3], triangles: vec![vec![0, 1]] };
            let vertices = [corners(0.0), corners(lower)].concat();
            let mesh = NavMesh { vertices, triangles: vec![triangle(0), triangle(3)], grid, ..NavMesh::default() };
            let mut meshes = Meshes::default();
            let key = meshes.insert(Link::new(FormId(0x800)), Arc::new(mesh)).unwrap();
            let reach = Reach { down: 50.0, up: 50.0, moves: None, water: None };
            meshes.triangle_below(key, Vec3::new(2.0, 2.0, height), &reach).map(|(at, _)| at.triangle())
        };
        assert_eq!(stacked(-0.5, -0.75), Some(0));
        assert_eq!(stacked(-2.0, -2.5), Some(1));
        assert_eq!(stacked(-2.0, -60.0), None);
    }

    #[test]
    fn the_first_mesh_that_is_close_enough_counts() {
        // The position is a little over the room of the first mesh, and in that of the second one, which is higher.
        let mut meshes = Meshes::default();
        let first = Floor::new(1, 1).add(&mut meshes, 0x800);
        let mut higher = Floor::new(1, 1).into_mesh();
        higher.vertices.iter_mut().for_each(|vertex| vertex[2] += 100.0);
        let second = meshes.insert(Link::new(FormId(0x801)), Arc::new(higher)).unwrap();
        let reach = Reach { down: 300.0, ..Reach::USUAL };
        let on = |height| {
            let position = Vec3::new(50.0, 20.0, height);
            meshes.triangle_below_any(&[first, second], position, &reach).map(|at| at.mesh)
        };
        assert_eq!([150.0, 200.5, 202.0].map(on), [Some(first), Some(first), Some(second)]);
    }

    #[test]
    fn somebody_over_the_room_of_a_triangle_is_not_on_it() {
        let mut meshes = Meshes::default();
        let mut low = Floor::new(1, 1).into_mesh();
        low.triangles.iter_mut().for_each(|triangle| triangle.height = 100.0);
        let mesh = meshes.insert(Link::new(FormId(0x800)), Arc::new(low)).unwrap();
        let hint = meshes.triangle_at(mesh, 0).unwrap();
        let at = |height| meshes.triangle_at_or_around(hint, Vec3::new(50.0, 20.0, height));
        assert_eq!([-65.0, -60.0, 90.0, 150.0].map(at), [None, Some(hint), Some(hint), None]);
    }
}
