//! What of a cell a camera can see, by what the editor found out about its walls.
//!
//! The query starts with all of the picture in the part of the empty space where the camera is. Through each opening of
//! that part it draws into the picture of the next one, and so on. What a part contains can be seen if the box around it
//! touches pixels that were drawn there.
//!
//! The nearest tiles are visited first, and again for as long as anything new is seen in them.

pub mod debug;
mod depths;
mod eye;
mod mask;

use std::ops::Range;

use f4_formats::visibility::{
    Bounds, Object, Opening, Place, Portal, Side, StepBounds, Target, Tile, TreeNode, VisibilityMap,
};
use glam::Vec3;

use self::{
    depths::Depths,
    eye::Eye,
    mask::{Mask, Rectangle, SIZE},
};
use crate::View;

/// How the game asks what can be seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisibilitySettings {
    /// `fAccurateOcclusionThreshold`: the least distance of boxes for which a tile with less detail will do.
    pub detail_distance: f32,
    /// How far the camera may be from where it is said to be.
    pub leeway: f32,
    /// Whether to look from everywhere on the near side of the view, and not only from the camera. The game does that in
    /// dialogues and when it shows the player.
    pub from_near_side: bool,
}

impl Default for VisibilitySettings {
    fn default() -> Self {
        Self { detail_distance: 768.0, leeway: 0.0, from_near_side: false }
    }
}

/// What a camera sees of a cell.
#[derive(Clone, Debug)]
pub struct Visible {
    /// For each of [`VisibilityMap::objects`], whether any of it may be seen.
    pub objects: Vec<bool>,
    eye: Eye,
    leeway: f32,
    /// How far one can see.
    depths: Depths,
}

impl Visible {
    /// Looks what `view` sees of a cell. A door is open if `is_open` says so for its number in
    /// [`VisibilityMap::doors`].
    ///
    /// It is nothing if the camera is not in the cell's empty space, for example in a wall. Then nothing is known, and
    /// everything has to be drawn.
    pub fn new(
        map: &VisibilityMap,
        view: &View,
        settings: &VisibilitySettings,
        is_open: impl Fn(usize) -> bool,
    ) -> Option<Self> {
        let root = map.tree.nodes.first().map(|_| 0)?;
        let mut objects = vec![false; map.objects.len()];
        let mut places = Vec::new();
        for part in parts() {
            let mut query = Query::new(map, view, settings, &is_open, &part);
            query.find_tiles(root, map.bounds);
            query.visit(root, map.bounds);
            for (known, is_seen) in objects.iter_mut().zip(query.find_objects()) {
                *known |= is_seen;
            }
            query.find_depths(&mut places);
        }
        let eye = Eye::new(view, &Rectangle::WHOLE);
        let is_anywhere = !places.is_empty();
        is_anywhere.then(|| Self { objects, eye, leeway: settings.leeway, depths: Depths::new(places) })
    }

    /// Whether any of a box may be seen, for things that the editor knew nothing about, such as people.
    pub fn sees(&self, bounds: &Bounds) -> bool {
        let bounds = self.eye.relative(bounds, self.leeway);
        if !self.eye.sees(&bounds, self.leeway) {
            return false;
        }
        let (rectangle, depth) = self.eye.nearest(&bounds);
        depth == 0.0 || rectangle.is_some_and(|rectangle| self.depths.reach(&rectangle, depth))
    }
}

/// The game asks for each quarter of the picture on its own, to do that on four threads. What is seen can differ a little
/// from asking once: as openings are drawn larger than they are, the order of tiles has an influence, and that depends
/// on which of them are in the view.
const HALVES: [Range<usize>; 2] = [0..SIZE / 2, SIZE / 2..SIZE];

/// What a query knows about a node of the tree of tiles.
#[derive(Clone, Default)]
struct NodeState {
    /// Whether the query uses the tile of this node.
    is_open: bool,
    /// Whether it uses tiles further down instead.
    is_split: bool,
    /// Whether the tile, or one further down, has cells with new pixels.
    is_reached: bool,
    parent: Option<usize>,
    /// What is known about the cells of the tile. It is empty before one is reached.
    cells: Vec<CellState>,
}

#[derive(Clone)]
struct CellState {
    /// The pixels through which the cell is seen.
    picture: Mask,
    /// Whether some of them are new since one looked from there.
    is_new: bool,
}

/// What a query knows about an object.
#[derive(Clone, PartialEq, Eq)]
enum ObjectState {
    Unknown,
    /// It is not in the view or too far away.
    Hidden,
    /// It is seen if one sees through any of these pixels where it is.
    InView(Rectangle),
    Seen,
}

/// The quarters of the picture.
fn parts() -> impl Iterator<Item = Rectangle> {
    HALVES.into_iter().flat_map(|columns| HALVES.map(|rows| Rectangle { columns: columns.clone(), rows }))
}

struct Query<'a, F> {
    map: &'a VisibilityMap,
    settings: &'a VisibilitySettings,
    is_open: F,
    eye: Eye,
    /// Where one looks from, relative to the camera.
    origin: Bounds,
    /// The pixels that count.
    part: Mask,
    /// The pixels through which one sees out of the map.
    outside: Mask,
    nodes: Vec<NodeState>,
}

impl<'a, F: Fn(usize) -> bool> Query<'a, F> {
    fn new(
        map: &'a VisibilityMap,
        view: &View,
        settings: &'a VisibilitySettings,
        is_open: F,
        part: &Rectangle,
    ) -> Self {
        let eye = Eye::new(view, part);
        let mut nodes = vec![NodeState::default(); map.tree.nodes.len()];
        for (number, node) in map.tree.nodes.iter().enumerate() {
            if let TreeNode::Split { children, .. } = *node {
                nodes[children].parent = Some(number);
                nodes[children + 1].parent = Some(number);
            }
        }
        let origin = if settings.from_near_side { eye.near_side } else { Bounds::default() };
        Self { map, settings, is_open, eye, origin, part: Mask::of(part), outside: Mask::EMPTY, nodes }
    }

    /// Chooses which tiles to use in a box, and finds the cells where the camera is.
    fn find_tiles(&mut self, number: usize, bounds: Bounds) {
        let tile = self.map.tiles[number].as_ref();
        let node = self.map.tree.nodes[number];
        let is_leaf = matches!(node, TreeNode::Leaf(_));
        let mut is_here = self.is_origin_in(&bounds);
        if let Some(tile) = tile.filter(|_| is_leaf && is_here) {
            is_here = self.start_in(number, tile);
        }
        // Just at the limit, the game could choose either, so both count then.
        let (mut may_split, mut may_stop) = (true, false);
        if let Some(tile) = tile.filter(|_| !is_here) {
            if !self.eye.sees_tile(&self.eye.relative(&bounds, tile.margin + self.settings.leeway)) {
                return;
            }
            let distance = self.eye.position.distance(self.eye.position.clamp(bounds.low, bounds.high));
            let limit = tile.detail * self.settings.detail_distance.max(self.map.least_detail_distance);
            may_split = distance <= limit + self.eye.margin;
            may_stop = distance > limit - self.eye.margin;
        }
        if let TreeNode::Split { axis, at, children } = node {
            self.nodes[number].is_open = may_stop;
            self.nodes[number].is_split = may_split;
            if may_split {
                for (child, half) in (children..).zip(bounds.split(axis, at)) {
                    self.find_tiles(child, half);
                }
            }
        } else {
            self.nodes[number].is_open = true;
        }
    }

    fn is_origin_in(&self, bounds: &Bounds) -> bool {
        let bounds = self.eye.relative(bounds, 0.0);
        self.origin.low.cmple(bounds.high).all() && self.origin.high.cmpge(bounds.low).all()
    }

    /// Looks which cells of a tile the camera is in, and says whether there are any.
    fn start_in(&mut self, number: usize, tile: &Tile) -> bool {
        let mut waiting = Vec::from_iter(tile.tree.nodes.first().map(|_| (0, tile.bounds)));
        let mut is_found = false;
        while let Some((node, bounds)) = waiting.pop() {
            if !self.is_origin_in(&bounds) {
                continue;
            }
            match tile.tree.nodes[node] {
                TreeNode::Split { axis, at, children } => {
                    waiting.extend((children..).zip(bounds.split(axis, at)));
                }
                TreeNode::Leaf(leaf) => self.cells_at(tile, tile.places[leaf], &mut |query, cell| {
                    let part = query.part;
                    query.reach(Target { tile: number, cell }, &part);
                    is_found = true;
                }),
            }
        }
        is_found
    }

    /// The cells at the camera, if it is at this place.
    fn cells_at(&mut self, tile: &Tile, place: Place, found: &mut impl FnMut(&mut Self, usize)) {
        let mut waiting = vec![place];
        // A broken file could send us in circles.
        for _ in 0..=tile.cuts.len() {
            match waiting.pop() {
                Some(Place::Cell(cell)) => found(self, cell),
                Some(Place::Cut(cut)) => {
                    let cut = tile.cuts[cut];
                    let distance = cut.normal.dot(self.eye.position) + cut.offset;
                    // Just beside the plane, the game could be on either side.
                    if distance > -self.eye.margin {
                        waiting.push(cut.front);
                    }
                    if distance < self.eye.margin {
                        waiting.push(cut.behind);
                    }
                }
                Some(Place::Solid) => {}
                None => break,
            }
        }
    }

    /// Adds pixels through which a cell is seen.
    fn reach(&mut self, target: Target, picture: &Mask) {
        let cells = &mut self.nodes[target.tile].cells;
        if cells.is_empty() {
            let count = self.map.tiles[target.tile].as_ref().map_or(0, |tile| tile.cells.len());
            cells.resize(count, CellState { picture: Mask::EMPTY, is_new: false });
        }
        cells[target.cell].picture.add(picture);
        cells[target.cell].is_new = true;
        let mut next = Some(target.tile);
        while let Some(number) = next.filter(|&number| !self.nodes[number].is_reached) {
            self.nodes[number].is_reached = true;
            next = self.nodes[number].parent;
        }
    }

    /// Goes through all tiles in a box that were reached, always the nearest first, until nothing new is seen.
    fn visit(&mut self, number: usize, bounds: Bounds) {
        while std::mem::take(&mut self.nodes[number].is_reached) {
            if self.nodes[number].is_open {
                self.visit_tile(number);
            }
            if let (true, TreeNode::Split { axis, at, children }) =
                (self.nodes[number].is_split, self.map.tree.nodes[number])
            {
                let halves = bounds.split(axis, at);
                let nearer = usize::from(halves[0].high[axis] <= self.eye.position[axis]);
                for half in [nearer, 1 - nearer] {
                    self.visit(children + half, halves[half]);
                }
            }
        }
    }

    /// Looks from all cells of a tile with new pixels to others.
    fn visit_tile(&mut self, number: usize) {
        let Some(tile) = &self.map.tiles[number] else { return };
        let grid = Grid::new(&self.eye, tile, self.settings.leeway);
        let cells = self.nearest_first(tile);
        let mut is_any_new = true;
        while std::mem::take(&mut is_any_new) {
            for &cell in &cells {
                if std::mem::take(&mut self.nodes[number].cells[cell].is_new) {
                    is_any_new = true;
                    self.look_from(&grid, tile, Target { tile: number, cell });
                }
            }
        }
        self.nodes[number].is_reached = false;
    }

    /// Looks from a cell through all of its openings.
    fn look_from(&mut self, grid: &Grid, tile: &Tile, here: Target) {
        let picture = self.nodes[here.tile].cells[here.cell].picture;
        for portal in &tile.portals[tile.cells[here.cell].portals.clone()] {
            if portal.target.is_some_and(|target| !self.nodes[target.tile].is_open) {
                continue;
            }
            let known = match portal.target {
                Some(target) => self.nodes[target.tile].cells.get(target.cell).map(|cell| &cell.picture),
                None => Some(&self.outside),
            };
            let wanted = known.map_or(picture, |known| picture.without(known));
            if let Some(seen) = self.look_through(grid, portal, &wanted) {
                match portal.target {
                    Some(target) => self.reach(target, &seen),
                    None => self.outside.add(&seen),
                }
            }
        }
    }

    /// The cells of a tile by their distance from the camera.
    fn nearest_first(&self, tile: &Tile) -> Vec<usize> {
        let step = (tile.bounds.high - tile.bounds.low) / f32::from(StepBounds::STEPS);
        let camera = (self.eye.position - tile.bounds.low) / step;
        let mut cells: Vec<_> = tile
            .cells
            .iter()
            .enumerate()
            .map(|(number, cell)| {
                let [low, high] =
                    [cell.bounds.low, cell.bounds.high].map(|steps| Vec3::from_array(steps.map(f32::from)));
                (((camera.clamp(low, high) - camera) * step).length_squared(), number)
            })
            .collect();
        cells.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        cells.into_iter().map(|(_, cell)| cell).collect()
    }

    /// The pixels of a picture through which an opening is seen.
    fn look_through(&self, grid: &Grid, portal: &Portal, picture: &Mask) -> Option<Mask> {
        let (bounds, front) = match portal.opening {
            Opening::Rectangle(steps) => (grid.bounds(&steps), grid.front(&steps, portal.side)?),
            Opening::Gate(gate) => {
                let gate = &self.map.gates[gate];
                if !gate.doors.iter().all(|&door| (self.is_open)(door)) {
                    return None;
                }
                let bounds = self.eye.relative(&gate.bounds, grid.margin);
                (bounds, front_of_gate(&bounds, self.eye.margin))
            }
        };
        let Front::Side(side) = front else { return (*picture != Mask::EMPTY).then_some(*picture) };
        self.eye.look_through(&bounds, side, picture)
    }

    /// For each object, whether it is seen in any cell.
    fn find_objects(&self) -> impl Iterator<Item = bool> {
        let mut objects = vec![ObjectState::Unknown; self.map.objects.len()];
        for (tile, node) in self.map.tiles.iter().zip(&self.nodes) {
            let cells = tile.iter().flat_map(|tile| &tile.cells).zip(&node.cells);
            for (cell, CellState { picture, .. }) in cells.filter(|(_, state)| state.picture != Mask::EMPTY) {
                for number in self.map.objects_of(cell) {
                    let state = &mut objects[number];
                    if *state == ObjectState::Unknown {
                        *state = self.rectangle_of(&self.map.objects[number]);
                    }
                    if let ObjectState::InView(rectangle) = state
                        && picture.touches(rectangle)
                    {
                        *state = ObjectState::Seen;
                    }
                }
            }
        }
        objects.into_iter().map(|state| state == ObjectState::Seen)
    }

    /// Adds how far one sees in each cell, and through which pixels.
    fn find_depths(&self, places: &mut Vec<(f32, Mask)>) {
        for (tile, node) in self.map.tiles.iter().zip(&self.nodes) {
            let Some(tile) = tile.as_ref().filter(|_| !node.cells.is_empty()) else { continue };
            let grid = Grid::new(&self.eye, tile, self.settings.leeway);
            let cells = tile.cells.iter().zip(&node.cells).filter(|(_, state)| state.picture != Mask::EMPTY);
            places.extend(cells.map(|(cell, state)| (self.eye.farthest(&grid.bounds(&cell.bounds)), state.picture)));
        }
        if self.outside != Mask::EMPTY {
            places.push((1.0, self.outside));
        }
    }

    /// Where an object would be seen if nothing were before it.
    fn rectangle_of(&self, object: &Object) -> ObjectState {
        let bounds = self.eye.relative(&object.bounds, self.settings.leeway);
        if !self.is_shown(object) || !self.eye.sees(&bounds, self.settings.leeway) {
            return ObjectState::Hidden;
        }
        self.eye.rectangle(&bounds).map_or(ObjectState::Hidden, ObjectState::InView)
    }

    /// Whether an object is shown from this distance.
    fn is_shown(&self, object: &Object) -> bool {
        object.distances.is_none_or(|distances| {
            let Bounds { low, high } = distances.bounds;
            let distance = self.eye.position.distance(self.eye.position.clamp(low, high));
            let [nearest, farthest] = [distance - self.eye.margin, distance + self.eye.margin].map(|d| d.max(0.0));
            farthest * farthest >= distances.near_squared && nearest * nearest < distances.far_squared
        })
    }
}

/// From which side one sees an opening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Front {
    /// The opening leads to this side from there.
    Side(Side),
    /// One is in it, or so close that it does not matter.
    Inside,
}

/// The coordinates of a tile, relative to the camera.
struct Grid {
    low: Vec3,
    /// How long a step is.
    step: Vec3,
    /// How much larger openings are to each side.
    margin: f32,
    /// The same with what coordinates can be off.
    full_margin: f32,
    /// Where the camera is, in steps.
    camera: Vec3,
    margin_in_steps: Vec3,
    /// How many steps the place of the camera can be off in the game, which also leaves out what comes after the point.
    error: Vec3,
}

impl Grid {
    fn new(eye: &Eye, tile: &Tile, leeway: f32) -> Self {
        let low = tile.bounds.low - eye.position;
        let step = (tile.bounds.high - tile.bounds.low) / f32::from(StepBounds::STEPS);
        let margin = tile.margin + leeway;
        let (camera, margin_in_steps, error) = (-low / step, margin / step, eye.margin / step + 1.0);
        Self { low, step, margin, full_margin: margin + eye.margin, camera, margin_in_steps, error }
    }

    fn bounds(&self, steps: &StepBounds) -> Bounds {
        let place = |steps: [u16; 3]| self.low + Vec3::from_array(steps.map(f32::from)) * self.step;
        Bounds { low: place(steps.low) - self.full_margin, high: place(steps.high) + self.full_margin }
    }

    /// From which side one sees an opening that leads to `side`, or nothing if it is its back.
    fn front(&self, steps: &StepBounds, side: Side) -> Option<Front> {
        // How many steps the camera is before each side of the box, which is larger by the margin.
        let before = |Side { axis, is_up }: Side| {
            let camera = self.camera[axis];
            let distance =
                if is_up { f32::from(steps.low[axis]) - camera } else { camera - f32::from(steps.high[axis]) };
            distance - self.margin_in_steps[axis]
        };
        let (own, error) = (before(side), self.error[side.axis]);
        if -own - 2.0 * self.margin_in_steps[side.axis] > error {
            return None;
        }
        if own > error {
            return Some(Front::Side(side));
        }
        if own >= -error {
            return Some(Front::Inside);
        }
        let others = [side.axis + 1, side.axis + 2].map(|axis| axis % 3);
        let sides = others.iter().flat_map(|&axis| [true, false].map(|is_up| Side { axis, is_up }));
        Some(largest(sides.map(|side| (before(side), side)), self.error.max_element()))
    }
}

/// From which side one sees an opening with a door.
fn front_of_gate(bounds: &Bounds, error: f32) -> Front {
    let sides = (0..3).flat_map(|axis| {
        [(bounds.low[axis], Side { axis, is_up: true }), (-bounds.high[axis], Side { axis, is_up: false })]
    });
    largest(sides, error)
}

/// The side with the largest distance from the camera, if it is beyond any by more than `error`. If two are as far, the
/// game could take either, and sees a little else from there.
fn largest(sides: impl Iterator<Item = (f32, Side)>, error: f32) -> Front {
    let (mut best, mut front) = (error, Front::Inside);
    for (distance, side) in sides {
        if distance - best > error {
            (best, front) = (distance, Front::Side(side));
        } else if best - distance <= error {
            (best, front) = (best.max(distance), Front::Inside);
        }
    }
    front
}

#[cfg(test)]
mod tests;
