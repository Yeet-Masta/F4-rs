//! Pictures of how a camera sees a cell, for finding out why something is drawn or missing.

use std::mem::replace;

use f4_core::debug::{Color, Drawing};
use f4_formats::visibility::{
    Bounds, Object, Opening, Place, Portal, Side, StepBounds, Target, Tile, Tree, TreeNode, VisibilityMap,
};
use glam::Vec3;

use super::{
    Grid, Query, VisibilitySettings, Visible,
    eye::Eye,
    mask::{Mask, Rectangle, SIZE},
    parts,
};
use crate::View;

/// What the rays of a camera reach, one through the middle of each of 64 x 64 parts of the picture.
///
/// This is another way to find out what [`Visible`] does, which takes longer and can miss something between the rays. If
/// both differ much, one of them is wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct Rays {
    /// For each of [`VisibilityMap::objects`], whether a ray hits the box around it.
    pub objects: Vec<bool>,
    /// The rays, from left to right and then from the bottom to the top.
    pub rays: Vec<Ray>,
    /// Where they begin.
    pub start: Vec3,
}

/// One of some [`Rays`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    /// Where the last part of the empty space ends that it goes through.
    pub end: Vec3,
    /// The ways from there to two neighboring corners of what it stands for, which gets wider with the distance.
    pub corners: [Vec3; 2],
}

/// A ray that looks for its way.
struct Tracer<'a> {
    map: &'a VisibilityMap,
    view: &'a View,
    /// The number of its first cell for each tile, if all are counted together.
    first_cells: Vec<usize>,
    /// The way to where the ray ends at the latest. All distances along it are parts of that.
    way: Vec3,
    /// How much wider it is at its end than at its start, to each side.
    width: Vec3,
}

/// Gray and half clear, for the parts of a cell.
const GRAY: Color = Color { red: 0.5, green: 0.5, blue: 0.5, opacity: 0.5 };

const YELLOW: Color = Color { red: 1.0, green: 1.0, blue: 0.0, opacity: 1.0 };

impl Rays {
    /// Follows rays from a camera through all openings. A door is open if `is_open` says so for its number in
    /// [`VisibilityMap::doors`].
    ///
    /// It is nothing if the camera is not in the cell's empty space. Only tiles with all details are looked at.
    pub fn new(map: &VisibilityMap, view: &View, is_open: impl Fn(usize) -> bool) -> Option<Self> {
        let start = cell_at(map, view.position)?;
        let inverse = view.combined().inverse();
        // Relative to the camera, as is all that a view computes with.
        let at = |x: f32, y: f32| inverse.project_point3(Vec3::new(x, y, 1.0));
        let middle = at(0.0, 0.0);
        let corners = [at(1.0, 1.0), at(-1.0, 1.0)].map(|corner| (corner - middle) / SIZE as f32);
        let mut count = 0;
        let first_cells = map.tiles.iter().map(|tile| {
            let first = count;
            count += tile.as_ref().map_or(0, |tile| tile.cells.len());
            first
        });
        let first_cells = first_cells.collect();
        let width = corners[0].abs().max(corners[1].abs());
        let mut tracer = Tracer { map, view, first_cells, way: Vec3::ZERO, width };
        let mut objects = vec![false; map.objects.len()];
        let part = |pixel: usize| (pixel as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
        let mut rays = Vec::with_capacity(SIZE * SIZE);
        for (row, column) in (0..SIZE).flat_map(|row| (0..SIZE).map(move |column| (row, column))) {
            tracer.way = at(part(column), part(row));
            let reach = tracer.trace(start, vec![false; count], &mut objects, &is_open);
            rays.push(Ray { end: view.position + tracer.way * reach, corners: corners.map(|corner| corner * reach) });
        }
        Some(Self { objects, rays, start: view.position })
    }

    /// Draws each ray in white, and a green cross with two sides for how wide it is at its end.
    pub fn draw(&self, drawing: &mut Drawing) {
        const WHITE: Color = Color { red: 1.0, green: 1.0, blue: 1.0, opacity: 1.0 };
        const GREEN: Color = Color { red: 0.5, green: 1.0, blue: 0.5, opacity: 1.0 };
        for &Ray { end, corners: [right, left] } in &self.rays {
            drawing.line(self.start, end, WHITE);
            drawing.line(end + right, end + left, GREEN);
            drawing.line(end - right, end - left, GREEN);
            drawing.line(end + right, end - left, GREEN);
            drawing.line(end - right, end + left, GREEN);
        }
    }
}

impl Tracer<'_> {
    /// Follows the ray, adds what it hits to `objects`, and returns how far it gets.
    fn trace(
        &self,
        start: Target,
        mut is_visited: Vec<bool>,
        objects: &mut [bool],
        is_open: &impl Fn(usize) -> bool,
    ) -> f32 {
        let mut reach = 0.0;
        let mut waiting = vec![(0.0, start)];
        while let Some((distance, here)) = waiting.pop() {
            let Some(tile) = &self.map.tiles[here.tile] else { continue };
            let number = self.first_cells[here.tile] + here.cell;
            if replace(&mut is_visited[number], true) {
                continue;
            }
            let cell = &tile.cells[here.cell];
            for object in self.map.objects_of(cell) {
                objects[object] = objects[object] || self.hits(&self.map.objects[object]);
            }
            let (_, leaves) = self.cross(&in_world(tile, &cell.bounds), 0.0);
            reach = f32::max(reach, leaves);
            for portal in &tile.portals[cell.portals.clone()] {
                let Some(distance) = self.enter(tile, portal, distance, is_open) else { continue };
                match portal.target {
                    None => reach = 1.0,
                    Some(next) if is_visited[self.first_cells[next.tile] + next.cell] => {}
                    Some(next) => waiting.push((distance, next)),
                }
            }
        }
        reach
    }

    /// Where the ray goes through an opening to another tile or cell with all details, if that is ahead of `distance`.
    fn enter(&self, tile: &Tile, portal: &Portal, distance: f32, is_open: &impl Fn(usize) -> bool) -> Option<f32> {
        if portal.target.is_some_and(|target| matches!(self.map.tree.nodes[target.tile], TreeNode::Split { .. })) {
            return None;
        }
        match portal.opening {
            // The distance to a door does not matter.
            Opening::Gate(gate) => self.map.gates[gate].doors.iter().all(|&door| is_open(door)).then_some(distance),
            Opening::Rectangle(steps) => {
                // An opening is only seen from the side that it is on, as a camera is always in front of it.
                let Side { axis, is_up } = portal.side;
                let size = tile.bounds.high[axis] - tile.bounds.low[axis];
                let camera =
                    ((self.view.position[axis] - tile.bounds.low[axis]) * (f32::from(StepBounds::STEPS) / size)) as i32;
                let plane = i32::from(steps.low[axis]);
                if plane != camera && (plane < camera) == is_up {
                    return None;
                }
                let (enters, leaves) = self.cross(&opening(tile, &steps, axis, tile.margin), distance);
                (leaves >= enters).then_some(enters)
            }
        }
    }

    /// Where the ray enters and leaves a box, which is made larger by how wide the ray is at its far corner. If it leaves
    /// before it enters, it does not hit the box.
    fn cross(&self, bounds: &Bounds, start: f32) -> (f32, f32) {
        let [low, high] = [bounds.low, bounds.high].map(|corner| corner - self.view.position);
        let farthest = Vec3::select(self.way.cmplt(Vec3::ZERO), low, high);
        let margin = self.width * (farthest.dot(self.way) / self.way.length_squared()).max(0.0);
        let [one, other] = [(low - margin) / self.way, (high + margin) / self.way];
        (one.min(other).max_element().max(start), one.max(other).min_element())
    }

    /// Whether the ray hits the box around an object that is shown from where the camera is.
    fn hits(&self, object: &Object) -> bool {
        let (enters, leaves) = self.cross(&object.bounds, 0.0);
        let is_shown = object.distances.is_none_or(|shown| {
            let camera = self.view.position;
            let distance = camera.distance_squared(camera.clamp(shown.bounds.low, shown.bounds.high));
            (shown.near_squared..shown.far_squared).contains(&distance)
        });
        leaves >= enters && is_shown && self.is_in_view(&object.bounds)
    }

    fn is_in_view(&self, bounds: &Bounds) -> bool {
        let half_size = (bounds.high - bounds.low) * 0.5;
        crate::camera::sees_box(&self.view.planes(), bounds.low + half_size, half_size)
    }
}

impl Visible {
    /// Draws how far the camera sees, as [`draw_depths`] does.
    pub fn draw(&self, drawing: &mut Drawing) {
        draw_surface(self.eye.places(), |column, row| self.depths.at(column, row), drawing);
    }

    /// Draws the boxes around all objects that the camera sees.
    pub fn draw_objects(&self, map: &VisibilityMap, drawing: &mut Drawing) {
        const BLUE: Color = Color { red: 0.1, green: 0.0, blue: 1.0, opacity: 1.0 };
        for (object, _) in map.objects.iter().zip(&self.objects).filter(|&(_, &is_seen)| is_seen) {
            drawing.edges_of_box(object.bounds.low, object.bounds.high, BLUE);
        }
    }
}

/// Draws how far a camera sees: a green surface around what is not hidden, and where it meets the edges of the view.
///
/// `depth_at` gives how far it sees at the left lower corner of each of 64 x 64 parts of the picture, by its column and its
/// row from below.
pub fn draw_depths(view: &View, depth_at: impl Fn(usize, usize) -> f32, drawing: &mut Drawing) {
    draw_surface(Eye::new(view, &Rectangle::WHOLE).places(), depth_at, drawing);
}

fn draw_surface(
    place_at: impl Fn(usize, usize, f32) -> Vec3,
    depth_at: impl Fn(usize, usize) -> f32,
    drawing: &mut Drawing,
) {
    /// The most parts of the picture that become one piece of the surface.
    const LONGEST: usize = 16;
    const LAST: usize = SIZE - 1;
    const EDGE: Color = Color { red: 0.0, green: 0.5, blue: 0.0, opacity: 0.5 };
    const BRIGHT_EDGE: Color = Color { green: 1.0, ..EDGE };

    let light = Vec3::ONE.normalize();
    for row in 0..LAST {
        let mut column = 0;
        while column < LAST {
            let depth = depth_at(column, row);
            let is_same = |column: &usize| [row, row + 1].iter().all(|&row| depth_at(*column, row) == depth);
            let length = (column..LAST.min(column + LONGEST)).take_while(is_same).count();
            let end = column + length.max(2) - 1;
            let corners = [(column, row), (end, row), (end, row + 1), (column, row + 1)];
            let [a, b, c, d] = corners.map(|(column, row)| place_at(column, row, 0.0));
            let far @ [e, f, g, h] = corners.map(|(column, row)| place_at(column, row, depth_at(column, row)));
            let brightness = light.dot((g - e).normalize_or_zero()) * 0.5 + 0.5;
            drawing.quad(far, Color { green: brightness, ..EDGE });
            if column == 0 {
                drawing.quad([a, d, h, e], EDGE);
            }
            if end == LAST {
                drawing.quad([b, c, g, f], EDGE);
            }
            if row == 0 {
                drawing.quad([a, b, f, e], BRIGHT_EDGE);
            }
            if row + 1 == LAST {
                drawing.quad([d, c, g, h], BRIGHT_EDGE);
            }
            column = end;
        }
    }
}

/// Draws the openings through which a camera sees something. Those to other tiles and out of the map are green, others within a tile are blue,
/// and those with doors have more red. The arguments are those of [`Visible::new`].
pub fn draw_openings(
    map: &VisibilityMap,
    view: &View,
    settings: &VisibilitySettings,
    is_open: impl Fn(usize) -> bool,
    drawing: &mut Drawing,
) {
    if map.tree.nodes.is_empty() {
        return;
    }
    let mut is_seen: Vec<_> =
        map.tiles.iter().map(|tile| vec![false; tile.as_ref().map_or(0, |tile| tile.portals.len())]).collect();
    for part in parts() {
        let mut query = Query::new(map, view, settings, &is_open, &part);
        query.find_tiles(0, map.bounds);
        query.visit(0, map.bounds);
        query.find_openings(&mut is_seen);
    }
    for (number, (tile, is_seen)) in map.tiles.iter().zip(&is_seen).enumerate() {
        let Some(tile) = tile else { continue };
        for (portal, _) in tile.portals.iter().zip(is_seen).filter(|&(_, &is_seen)| is_seen) {
            let leaves_tile = portal.target.is_none_or(|target| target.tile != number);
            let (green, blue) = if leaves_tile { (0.8, 0.6) } else { (0.6, 0.8) };
            let (bounds, red) = match portal.opening {
                Opening::Rectangle(steps) => (in_world(tile, &steps), 0.6),
                Opening::Gate(gate) => (map.gates[gate].bounds, 1.0),
            };
            let margin = tile.margin + settings.leeway;
            let color = Color { red, green, blue, opacity: 0.5 };
            drawing.solid_box(bounds.low - margin, bounds.high + margin, color);
        }
    }
}

impl<F: Fn(usize) -> bool> Query<'_, F> {
    /// Adds which openings of each tile show something after a visit.
    fn find_openings(&self, is_seen: &mut [Vec<bool>]) {
        for ((tile, node), is_seen) in self.map.tiles.iter().zip(&self.nodes).zip(is_seen) {
            let Some(tile) = tile else { continue };
            let grid = Grid::new(&self.eye, tile, self.settings.leeway);
            for (cell, state) in tile.cells.iter().zip(&node.cells).filter(|(_, state)| state.picture != Mask::EMPTY) {
                for portal in cell.portals.clone() {
                    let Portal { target, .. } = tile.portals[portal];
                    is_seen[portal] |= target.is_none_or(|target| self.nodes[target.tile].is_open)
                        && self.look_through(&grid, &tile.portals[portal], &state.picture).is_some();
                }
            }
        }
    }
}

/// Draws a part of the empty space: a gray box for each leaf of its tile where it is, and the edges of the tile in yellow.
pub fn draw_cell(map: &VisibilityMap, cell: Target, drawing: &mut Drawing) {
    let Some(tile) = map.tiles.get(cell.tile).and_then(Option::as_ref) else { return };
    let mut waiting = Vec::from_iter(tile.tree.nodes.first().map(|_| (0, tile.bounds)));
    while let Some((node, bounds)) = waiting.pop() {
        match tile.tree.nodes[node] {
            TreeNode::Split { axis, at, children } => waiting.extend((children..).zip(bounds.split(axis, at))),
            TreeNode::Leaf(leaf) if cells_in(tile, tile.places[leaf]).contains(&cell.cell) => {
                drawing.solid_box(bounds.low, bounds.high, GRAY);
            }
            TreeNode::Leaf(_) => {}
        }
    }
    drawing.edges_of_box(tile.bounds.low, tile.bounds.high, YELLOW);
}

/// Draws the edges of what a camera sees, in yellow.
pub fn draw_view(view: &View, drawing: &mut Drawing) {
    let inverse = view.combined().inverse();
    let corners = |depth: f32| {
        [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .map(|(x, y)| view.position + inverse.project_point3(Vec3::new(x, y, depth)))
    };
    drawing.view(corners(0.0), Some(corners(1.0)), YELLOW);
}

/// The part of the empty space at a place, in the tile with all details there.
pub fn cell_at(map: &VisibilityMap, place: Vec3) -> Option<Target> {
    let tile = leaf_at(&map.tree, map.bounds, place)?.node;
    let leaf = map.tiles[tile].as_ref()?;
    let mut here = leaf.places[leaf_at(&leaf.tree, leaf.bounds, place)?.number];
    // A broken file could send us in circles.
    for _ in 0..=leaf.cuts.len() {
        match here {
            Place::Cell(cell) => return Some(Target { tile, cell }),
            Place::Solid => return None,
            Place::Cut(cut) => {
                let cut = leaf.cuts[cut];
                here = if cut.normal.dot(place) + cut.offset >= 0.0 { cut.front } else { cut.behind };
            }
        }
    }
    None
}

/// A leaf of a tree: which of its nodes it is, and which of its leaves.
struct Leaf {
    node: usize,
    number: usize,
}

fn leaf_at(tree: &Tree, mut bounds: Bounds, place: Vec3) -> Option<Leaf> {
    if tree.nodes.is_empty() || !bounds.contains(place) {
        return None;
    }
    let mut node = 0;
    loop {
        match tree.nodes[node] {
            TreeNode::Leaf(number) => return Some(Leaf { node, number }),
            TreeNode::Split { axis, at, children } => {
                let halves = bounds.split(axis, at);
                let half = usize::from(place[axis] >= halves[1].low[axis]);
                (node, bounds) = (children + half, halves[half]);
            }
        }
    }
}

/// All parts of the empty space that are at a place of a tile, if planes cut it.
fn cells_in(tile: &Tile, place: Place) -> Vec<usize> {
    let (mut waiting, mut cells) = (vec![place], Vec::new());
    // Each plane is asked once, as a broken file could send us in circles.
    let mut is_asked = vec![false; tile.cuts.len()];
    while let Some(place) = waiting.pop() {
        match place {
            Place::Cell(cell) => cells.push(cell),
            Place::Cut(cut) if !replace(&mut is_asked[cut], true) => {
                waiting.extend([tile.cuts[cut].front, tile.cuts[cut].behind]);
            }
            Place::Solid | Place::Cut(_) => {}
        }
    }
    cells
}

/// A box of a tile in the world.
fn in_world(tile: &Tile, steps: &StepBounds) -> Bounds {
    let size = tile.bounds.high - tile.bounds.low;
    let place = |steps: [u16; 3]| {
        tile.bounds.low + size * Vec3::from_array(steps.map(f32::from)) / f32::from(StepBounds::STEPS)
    };
    Bounds { low: place(steps.low), high: place(steps.high) }
}

/// An opening of a tile across an axis, in the world and larger by a margin along the others.
fn opening(tile: &Tile, steps: &StepBounds, axis: usize, margin: f32) -> Bounds {
    let Bounds { low, high } = in_world(tile, steps);
    let margin = Vec3::splat(margin) - Vec3::AXES[axis] * margin;
    Bounds { low: low - margin, high: high + margin }
}
