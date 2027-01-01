//! Small meshes for tests: level floors of squares with sides of 100, each cut in two triangles.

use std::sync::Arc;

use f4_forms::{
    Link,
    form::FormId,
    navmesh::{EdgeKind, EdgeLink, Grid, NavMesh, Triangle},
};
use glam::Vec3;

use crate::{
    meshes::{Location, MeshKey, Meshes, NO_TRIANGLE},
    walker::Surface,
};

const SIDE: f32 = 100.0;

/// A floor whose corner with the least coordinates is at 0, if it is not moved.
pub(crate) struct Floor {
    width: u16,
    height: u16,
    mesh: NavMesh,
}

impl Floor {
    /// The triangles of square (x, y) are number `2 * (y * width + x)`, which lies below its diagonal, and the next one.
    pub(crate) fn new(width: u16, height: u16) -> Self {
        let corner = |x: u16, y: u16| y * (width + 1) + x;
        let squares = || (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        let triangle = |x: i32, y: i32, upper: u16| {
            let is_inside = (0..i32::from(width)).contains(&x) && (0..i32::from(height)).contains(&y);
            if is_inside { 2 * (y as u16 * width + x as u16) + upper } else { NO_TRIANGLE }
        };
        let triangles = squares().flat_map(|(x, y)| {
            let [a, b, c, d] = [corner(x, y), corner(x + 1, y), corner(x + 1, y + 1), corner(x, y + 1)];
            let (x, y) = (i32::from(x), i32::from(y));
            let lower = ([a, b, c], [triangle(x, y - 1, 1), triangle(x + 1, y, 1), triangle(x, y, 1)]);
            let upper = ([a, c, d], [triangle(x, y, 0), triangle(x, y + 1, 0), triangle(x - 1, y, 0)]);
            [lower, upper].map(|(vertices, neighbors)| Triangle {
                vertices,
                neighbors,
                height: 200.0,
                ..Triangle::default()
            })
        });
        let triangles: Vec<_> = triangles.collect();
        let max = [f32::from(width) * SIDE, f32::from(height) * SIDE, 0.0];
        let all = (0..).take(triangles.len()).collect();
        let grid = Grid { size: 1, square: [max[0], max[1]], min: [0.0; 3], max, triangles: vec![all] };
        let corners =
            (0..=height).flat_map(|y| (0..=width).map(move |x| [f32::from(x) * SIDE, f32::from(y) * SIDE, 0.0]));
        Self { width, height, mesh: NavMesh { vertices: corners.collect(), triangles, grid, ..NavMesh::default() } }
    }

    fn squares(&self) -> impl Iterator<Item = (usize, u16, u16)> + use<> {
        let width = self.width;
        let squares = (0..self.height).flat_map(move |y| (0..width).map(move |x| (x, y)));
        squares.enumerate().map(|(number, (x, y))| (number, x, y))
    }

    pub(crate) fn with_surfaces(mut self, surface: impl Fn(u16, u16) -> Surface) -> Self {
        for (number, x, y) in self.squares() {
            for triangle in &mut self.mesh.triangles[2 * number..][..2] {
                triangle.traversal = surface(x, y).bits();
            }
        }
        self
    }

    /// Leaves out some squares. Nobody gets on them, but their triangles stay in the list, as the editor does it.
    pub(crate) fn with_squares(mut self, is_there: impl Fn(u16, u16) -> bool) -> Self {
        for (number, ..) in self.squares().filter(|&(_, x, y)| !is_there(x, y)) {
            for triangle in &mut self.mesh.triangles {
                for neighbor in &mut triangle.neighbors {
                    if usize::from(*neighbor) / 2 == number {
                        *neighbor = NO_TRIANGLE;
                    }
                }
            }
            for triangle in &mut self.mesh.triangles[2 * number..][..2] {
                triangle.neighbors = [NO_TRIANGLE; 3];
                triangle.flags |= 1 << 5;
            }
        }
        self
    }

    /// Lets the right end of the first row lead to the left end of another floor.
    pub(crate) fn with_exit_to(mut self, form: u32) -> Self {
        let last = &mut self.mesh.triangles[2 * (usize::from(self.width) - 1)];
        last.neighbors[1] = 0;
        last.flags |= 1 << 1;
        let mesh = Some(Link::new(FormId(form)));
        self.mesh.links.push(EdgeLink { kind: EdgeKind::Portal, mesh, triangle: 1, edge: Some(2) });
        self
    }

    /// Moves the floor along x.
    pub(crate) fn at(mut self, x: f32) -> Self {
        self.mesh.vertices.iter_mut().for_each(|vertex| vertex[0] += x);
        self.mesh.grid.min[0] += x;
        self.mesh.grid.max[0] += x;
        self
    }

    pub(crate) fn add(self, meshes: &mut Meshes, form: u32) -> MeshKey {
        meshes.insert(Link::new(FormId(form)), Arc::new(self.mesh)).unwrap()
    }

    pub(crate) fn into_mesh(self) -> NavMesh {
        self.mesh
    }
}

/// The place on a floor at these coordinates.
pub(crate) fn at(meshes: &Meshes, mesh: MeshKey, x: f32, y: f32) -> Location {
    let position = Vec3::new(x, y, 0.0);
    let reach = crate::Reach { down: 10.0, up: 10.0, moves: None, water: None };
    let (at, _) = meshes.triangle_below(mesh, position, &reach).unwrap();
    Location { at, position }
}
