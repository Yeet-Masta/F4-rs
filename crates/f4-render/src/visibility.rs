//! What of a cell a camera can see, by what the editor found out about its walls.
//!
//! The query starts with all of the picture in the part of the empty space where the camera is. Through each opening of
//! that part it draws into the picture of the next one, and so on. What a part contains can be seen if the box around it
//! touches pixels that were drawn there.
//!
//! Tiles are visited once, the nearest first. So nothing is seen through an opening that leads back into a nearer tile,
//! and there is none that would have to be.

mod eye;
mod mask;

use std::ops::Range;

use f4_formats::visibility::{
    Bounds, Cell, Object, Opening, Place, Portal, Side, StepBounds, Target, Tile, TreeNode, VisibilityMap,
};
use glam::Vec3;

use self::{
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
}

impl Visible {
    /// Looks what `view` sees of a cell. A door is open if `is_open` says so for its number in
    /// [`VisibilityMap::doors`].
    ///
    /// It is nothing if the camera is not in the cell's empty space, for example in a wall. The game then draws
    /// everything.
    pub fn new(
        map: &VisibilityMap,
        view: &View,
        settings: &VisibilitySettings,
        is_open: impl Fn(usize) -> bool,
    ) -> Option<Self> {
        let root = map.tree.nodes.first().map(|_| 0)?;
        let mut objects = vec![false; map.objects.len()];
        let mut is_anywhere = false;
        for (columns, rows) in HALVES.into_iter().flat_map(|columns| HALVES.map(|rows| (columns.clone(), rows))) {
            let mut query = Query::new(map, view, settings, &is_open, &Rectangle { columns, rows });
            query.find_tiles(root, map.bounds);
            if query.nodes[root].is_reached {
                is_anywhere = true;
                query.visit(root, map.bounds);
                for (is_seen, state) in objects.iter_mut().zip(query.objects) {
                    *is_seen |= state == ObjectState::Seen;
                }
            }
        }
        is_anywhere.then_some(Self { objects })
    }
}

/// The game asks for each quarter of the picture on its own, to do that on four threads. What is seen can differ a little
/// from asking once: as openings are drawn larger than they are, the order of tiles has an influence, and that depends
/// on which of them are in the view.
const HALVES: [Range<usize>; 2] = [0..SIZE / 2, SIZE / 2..SIZE];

/// What a query knows about a node of the tree of tiles.
#[derive(Clone, Default)]
struct NodeState {
    /// Whether the query uses the tile of this node, and has not been there yet.
    is_open: bool,
    /// Whether it uses tiles further down instead.
    is_split: bool,
    /// Whether any part of the tile, or of a tile further down, can be seen.
    is_reached: bool,
    parent: Option<usize>,
    /// The pixels through which each cell of the tile is seen. It is empty before one is reached.
    pictures: Vec<Option<Box<Mask>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ObjectState {
    Unknown,
    Seen,
    /// It is not in the view or too far away, wherever one looks for it.
    Hidden,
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
    nodes: Vec<NodeState>,
    objects: Vec<ObjectState>,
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
        Self {
            map,
            settings,
            is_open,
            eye,
            origin,
            part: Mask::of(part),
            nodes,
            objects: vec![ObjectState::Unknown; map.objects.len()],
        }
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
        let mut is_far = false;
        if let Some(tile) = tile.filter(|_| !is_here) {
            if !self.eye.may_see(&self.eye.relative(&bounds, tile.margin + self.settings.leeway)) {
                return;
            }
            let distance = self.eye.position.distance(self.eye.position.clamp(bounds.low, bounds.high));
            is_far = distance > tile.detail * self.settings.detail_distance.max(self.map.least_detail_distance);
        }
        match node {
            TreeNode::Split { axis, at, children } if !is_far => {
                self.nodes[number].is_split = true;
                for (child, half) in (children..).zip(bounds.split(axis, at)) {
                    self.find_tiles(child, half);
                }
            }
            _ => self.nodes[number].is_open = true,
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
        let pictures = &mut self.nodes[target.tile].pictures;
        if pictures.is_empty() {
            pictures.resize(self.map.tiles[target.tile].as_ref().map_or(0, |tile| tile.cells.len()), None);
        }
        pictures[target.cell].get_or_insert_with(|| Box::new(Mask::EMPTY)).add(picture);
        let mut next = Some(target.tile);
        while let Some(number) = next.filter(|&number| !self.nodes[number].is_reached) {
            self.nodes[number].is_reached = true;
            next = self.nodes[number].parent;
        }
    }

    /// Goes through all tiles in a box that can be seen, the nearest first.
    fn visit(&mut self, number: usize, bounds: Bounds) {
        if !self.nodes[number].is_reached {
            self.close(number);
            return;
        }
        match self.map.tree.nodes[number] {
            TreeNode::Split { axis, at, children } if self.nodes[number].is_split => {
                let halves = bounds.split(axis, at);
                let is_low_first = halves[0].high[axis] > self.eye.position[axis];
                // What is reached first counts if the nearer half is not reached at all.
                let [low, high] = [children, children + 1].map(|child| self.nodes[child].is_reached);
                let order = if !high || (low && is_low_first) { [0, 1] } else { [1, 0] };
                for half in order {
                    self.visit(children + half, halves[half]);
                }
            }
            _ => self.visit_tile(number),
        }
    }

    /// Lets nothing be seen in tiles any more that were not reached.
    fn close(&mut self, number: usize) {
        self.nodes[number].is_open = false;
        if let (true, TreeNode::Split { children, .. }) = (self.nodes[number].is_split, self.map.tree.nodes[number]) {
            self.close(children);
            self.close(children + 1);
        }
    }

    fn visit_tile(&mut self, number: usize) {
        let Some(tile) = &self.map.tiles[number] else { return };
        let grid = Grid::new(&self.eye, tile, self.settings.leeway);
        let order = self.nearest_first(tile);
        let mut is_waiting = vec![false; order.len()];
        for (cell, picture) in self.nodes[number].pictures.iter().enumerate() {
            is_waiting[order[cell]] = picture.is_some();
        }
        let mut cells = vec![0; order.len()];
        for (cell, &place) in order.iter().enumerate() {
            cells[place] = cell;
        }
        let mut place = 0;
        while place < cells.len() {
            if !std::mem::take(&mut is_waiting[place]) {
                place += 1;
                continue;
            }
            let cell = cells[place];
            let Some(picture) = self.nodes[number].pictures[cell].as_deref().copied() else { continue };
            for portal in &tile.portals[tile.cells[cell].portals.clone()] {
                let Some(target) = portal.target.filter(|target| self.nodes[target.tile].is_open) else { continue };
                let known = self.nodes[target.tile].pictures.get(target.cell).and_then(Option::as_deref);
                let wanted = known.map_or(picture, |known| picture.without(known));
                let Some(seen) = self.look_through(&grid, portal, &wanted) else { continue };
                self.reach(target, &seen);
                if target.tile == number {
                    is_waiting[order[target.cell]] = true;
                    place = place.min(order[target.cell]);
                }
            }
        }
        let pictures = std::mem::take(&mut self.nodes[number].pictures);
        for (cell, picture) in tile.cells.iter().zip(pictures) {
            if let Some(picture) = picture {
                self.find_objects(cell, &picture);
            }
        }
        self.nodes[number].is_open = false;
    }

    /// For each cell of a tile, its place in their order by the distance from the camera.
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
        let mut places = vec![0; cells.len()];
        for (place, &(_, cell)) in cells.iter().enumerate() {
            places[cell] = place;
        }
        places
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

    /// Finds the objects of a cell that are seen through these pixels.
    fn find_objects(&mut self, cell: &Cell, picture: &Mask) {
        for number in self.map.objects_of(cell) {
            if self.objects[number] != ObjectState::Unknown {
                continue;
            }
            let object = &self.map.objects[number];
            let bounds = self.eye.relative(&object.bounds, self.settings.leeway);
            // With leeway, the game does without the box around the view.
            let is_beside = self.settings.leeway == 0.0 && !self.eye.reaches(&bounds);
            if is_beside || !self.is_shown(object) || !self.eye.may_see(&bounds) {
                self.objects[number] = ObjectState::Hidden;
            } else if self.eye.rectangle(&bounds).is_some_and(|rectangle| picture.touches(&rectangle)) {
                self.objects[number] = ObjectState::Seen;
            }
        }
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
    /// The same with what the camera's coordinates lack.
    full_margin: f32,
    /// Where the camera is, in steps.
    camera: [i64; 3],
    margin_in_steps: [i64; 3],
}

impl Grid {
    fn new(eye: &Eye, tile: &Tile, leeway: f32) -> Self {
        let low = tile.bounds.low - eye.position;
        let step = (tile.bounds.high - tile.bounds.low) / f32::from(StepBounds::STEPS);
        let margin = tile.margin + leeway;
        // The game leaves out what comes after the point.
        Self {
            low,
            step,
            margin,
            full_margin: margin + eye.margin,
            camera: (-low / step).to_array().map(|steps| steps as i64),
            margin_in_steps: (margin / step + 1.0).to_array().map(|steps| steps as i64),
        }
    }

    fn bounds(&self, steps: &StepBounds) -> Bounds {
        let place = |steps: [u16; 3]| self.low + Vec3::from_array(steps.map(f32::from)) * self.step;
        let margin = Vec3::splat(self.full_margin);
        Bounds { low: place(steps.low) - margin, high: place(steps.high) + margin }
    }

    /// From which side one sees an opening that leads to `side`, or nothing if it is its back.
    fn front(&self, steps: &StepBounds, side: Side) -> Option<Front> {
        /// How many steps the game's place of the camera can be off.
        const ERROR: i64 = 1;

        // How many steps the camera is beyond each side, without the margin.
        let before = |side: Side| {
            let Side { axis, is_up } = side;
            let camera = self.camera[axis];
            let distance =
                if is_up { i64::from(steps.low[axis]) - camera } else { camera - i64::from(steps.high[axis]) };
            distance - self.margin_in_steps[axis]
        };
        let own = before(side);
        if -own - 2 * self.margin_in_steps[side.axis] > ERROR {
            return None;
        }
        if own > ERROR {
            return Some(Front::Side(side));
        }
        if own >= -ERROR {
            return Some(Front::Inside);
        }
        let others = [side.axis + 1, side.axis + 2].map(|axis| axis % 3);
        let sides = others.iter().flat_map(|&axis| [true, false].map(|is_up| Side { axis, is_up }));
        Some(largest(sides.map(|side| (before(side), side)), ERROR))
    }
}

/// From which side one sees an opening with a door.
fn front_of_gate(bounds: &Bounds, error: f32) -> Front {
    let sides = (0..3).flat_map(|axis| {
        [(bounds.low[axis], Side { axis, is_up: true }), (-bounds.high[axis], Side { axis, is_up: false })]
    });
    largest(sides, error)
}

/// The side with the largest distance from the camera, if it is beyond any by more than `error`.
fn largest<T: PartialOrd + Copy>(sides: impl Iterator<Item = (T, Side)>, error: T) -> Front {
    let mut best = error;
    let mut front = Front::Inside;
    for (distance, side) in sides {
        if distance > best {
            best = distance;
            front = Front::Side(side);
        }
    }
    front
}
