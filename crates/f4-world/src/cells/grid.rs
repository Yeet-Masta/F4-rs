//! The squares of land around the player.

use f4_forms::{Link, cell::Cell, world::World};
use glam::Vec2;

/// A cell: a room, or a square of land in a world. Squares that no record describes are cells too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// A room.
    Room(Link<Cell>),
    /// A square of land.
    Square(Link<World>, [i16; 2]),
}

impl Place {
    /// Where it is in this world, if it is one of its squares.
    pub fn square_in(self, world: Link<World>) -> Option<[i16; 2]> {
        match self {
            Self::Square(of, at) if of == world => Some(at),
            Self::Square(..) | Self::Room(_) => None,
        }
    }
}

/// The square of land that a place is in. Places too far away for the game to have squares there are in the last one.
pub fn square_at(position: Vec2) -> [i16; 2] {
    // Casts stay in the range of the type, and nobody gets to its end: that is 134 million game units away.
    position.to_array().map(|place| (place / Cell::SIZE).floor() as i16)
}

/// The cells around the player whose real land and objects are there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadedCells {
    /// The cell in the south-west.
    pub first: [i32; 2],
    /// How many cells the sides are long.
    pub size: i32,
}

impl LoadedCells {
    /// The cells around one, where `size` is `uGridsToLoad`, an odd number.
    pub fn around(cell: [i32; 2], size: i32) -> Self {
        Self { first: cell.map(|place| place - size / 2), size }
    }

    /// The south-western and the north-eastern corner, in game units.
    pub fn bounds(self) -> [Vec2; 2] {
        [0, self.size].map(|size| Vec2::from(self.first.map(|place| (place + size) as f32)) * Cell::SIZE)
    }

    /// Whether a cell is one of them.
    pub fn contains(self, cell: [i32; 2]) -> bool {
        self.first.iter().zip(cell).all(|(&first, place)| (first..first + self.size).contains(&place))
    }

    /// Whether they reach into a square of cells or lie right beside it. `first` is its cell in the south-west, and
    /// `size` how many cells its sides are long.
    pub fn touch(self, first: [i32; 2], size: i32) -> bool {
        self.first.iter().zip(first).all(|(&loaded, place)| loaded + self.size >= place && loaded <= place + size)
    }

    /// All of them: from south to north, and then the next ones to the east.
    pub fn iter(self) -> impl Iterator<Item = [i32; 2]> {
        let [west, south] = self.first;
        (0..self.size * self.size).map(move |cell| [west + cell / self.size, south + cell % self.size])
    }
}

/// Which cell is in which place around the middle.
#[derive(Clone, Debug)]
pub(super) struct Grid {
    center: [i32; 2],
    size: usize,
    /// From south to north, and then the next ones to the east.
    cells: Vec<Option<Place>>,
}

impl Grid {
    pub(super) fn new(size: usize) -> Self {
        /// Far from everything, so that the first move is one to somewhere else.
        const NOWHERE: [i32; 2] = [-10_000; 2];
        Self { center: NOWHERE, size, cells: vec![None; size * size] }
    }

    /// The cells that there are, from south to north, and then the next ones to the east.
    pub(super) fn cells(&self) -> impl Iterator<Item = Place> {
        self.cells.iter().copied().flatten()
    }

    /// The cell of each place.
    pub(super) fn places(&self) -> &[Option<Place>] {
        &self.cells
    }

    /// Takes a cell out.
    pub(super) fn forget(&mut self, place: Place) {
        self.cells.iter_mut().filter(|cell| **cell == Some(place)).for_each(|cell| *cell = None);
    }

    /// Takes all cells out, and gives them in their order.
    pub(super) fn clear(&mut self) -> Vec<Place> {
        self.cells.iter_mut().filter_map(Option::take).collect()
    }

    /// Puts a cell into its place, if it has one and nothing is there.
    pub(super) fn fill(&mut self, at: [i32; 2], place: Place) {
        let around = LoadedCells::around(self.center, self.size as i32);
        if let Some(slot) = around.iter().position(|cell| cell == at) {
            self.cells[slot].get_or_insert(place);
        }
    }

    /// Puts a cell into its place, whatever was there.
    pub(super) fn set(&mut self, slot: usize, place: Place) {
        self.cells[slot] = Some(place);
    }

    /// Moves the middle to another cell, and gives the cells that are not around it any more.
    ///
    /// Their order is that in which one would leave them, going to the east or west first, a cell at a time.
    pub(super) fn move_to(&mut self, center: [i32; 2]) -> Vec<Place> {
        let [east, north] = [0, 1].map(|axis| center[axis] - self.center[axis]);
        self.center = center;
        if [east, north].iter().any(|way| way.unsigned_abs() as usize >= self.size) {
            return self.clear();
        }
        let mut left = Vec::new();
        for (way, step, across) in [(east, self.size, 1), (north, 1, self.size)] {
            for _ in 0..way.unsigned_abs() {
                left.extend((0..self.size).filter_map(|line| self.shift_line(line * across, step, way > 0)));
            }
        }
        left
    }

    /// Moves each cell of a line by one place, and gives the one that falls out at the end.
    fn shift_line(&mut self, first: usize, step: usize, is_forward: bool) -> Option<Place> {
        let slot = |place: usize| first + step * if is_forward { place } else { self.size - 1 - place };
        let slots: Vec<usize> = (0..self.size).map(slot).collect();
        let left = self.cells[slots[0]];
        for pair in slots.windows(2) {
            self.cells[pair[0]] = self.cells[pair[1]];
        }
        self.cells[slots[self.size - 1]] = None;
        left
    }
}
