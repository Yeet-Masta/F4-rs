//! What can be seen from where in a cell (`.uvd`), which the editor works out from the cell's walls.
//!
//! The space of the cell is cut into boxes, and a [`Tile`] says what is in such a box: parts of the empty space
//! between walls ([`Cell`]), which objects can be seen from there, and through which openings ([`Portal`]) one sees the
//! next part. Larger boxes have a tile of their own with less detail, for what is far away.
//!
//! These files come from the library Umbra 3, which calls them tomes.

mod bits;
mod read;

use std::ops::Range;

use glam::Vec3;

/// What can be seen from where in one cell, or in a few exterior cells beside each other.
#[derive(Clone, Debug, PartialEq)]
pub struct VisibilityMap {
    /// How it was made, as the editor's library writes it.
    pub made_with: Box<str>,
    /// The box that it says something about.
    pub bounds: Bounds,
    /// How its space is cut into boxes.
    pub tree: Tree,
    /// What is in the box of each node of [`tree`](Self::tree). Every leaf has a tile, other nodes may have one that says
    /// the same with less detail.
    pub tiles: Vec<Option<Tile>>,
    /// The least distance from which on tiles with less detail may be used, see [`Tile::detail`].
    pub least_detail_distance: f32,
    /// The objects that can be hidden.
    pub objects: Vec<Object>,
    /// Objects that parts of the space contain, for [`Cell::objects`].
    pub object_runs: Vec<Range<u32>>,
    /// The doors that close openings, by the lower 24 bits of their form IDs. Which file they are from is not said.
    pub doors: Vec<u32>,
    /// Openings of [`tiles`](Self::tiles) with doors in them.
    pub gates: Vec<Gate>,
    /// Groups of [`Cell`]s, which are about as large as rooms.
    pub rooms: Vec<Room>,
    /// The ways from one of the [`rooms`](Self::rooms) to others.
    pub passages: Vec<Passage>,
    /// Rooms that parts of the space belong to, for [`Cell::rooms`].
    pub room_runs: Vec<Range<u32>>,
}

/// A box with sides along the axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    /// The corner with the lowest coordinates.
    pub low: Vec3,
    /// The corner with the highest coordinates.
    pub high: Vec3,
}

/// How a box is cut into smaller ones, each time into two by a plane across an axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    /// The first one is the whole box. Children come after their parents. There may be none at all.
    pub nodes: Vec<TreeNode>,
}

/// A box in a [`Tree`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TreeNode {
    /// It is cut into two.
    Split {
        /// Across which axis.
        axis: usize,
        /// Where. Without it, in the middle.
        at: Option<f32>,
        /// The node of the lower half. That of the upper half is the next one.
        children: usize,
    },
    /// It is not cut any further. Leaves are numbered in the order of the nodes.
    Leaf(usize),
}

/// What is in a box.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// The box.
    pub bounds: Bounds,
    /// How its space is cut into smaller boxes, to find out where a place is. Only leaves have it.
    pub tree: Tree,
    /// What is in the leaves of [`tree`](Self::tree).
    pub places: Vec<Place>,
    /// Boxes that walls cross are cut by these planes, for [`Place::Cut`].
    pub cuts: Vec<Cut>,
    /// How much larger openings can be than they are stored, to each side.
    pub margin: f32,
    /// If it has less detail: it will do from this many times the distance on for which one wants all of it.
    pub detail: f32,
    /// The parts of its empty space.
    pub cells: Vec<Cell>,
    /// The openings of all its [`cells`](Self::cells), one cell after the other.
    pub portals: Vec<Portal>,
    /// The part that each of its cells is in, in the tiles with less detail around this one: one for each of them, the
    /// largest first, then those of the next cell. Only tiles at the sides of the map have it, to join it with others.
    pub coarse_cells: Vec<u32>,
    /// What is at its sides that are also sides of the map, to join it with others.
    pub borders: Vec<Border>,
}

/// What is at a place in a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Nothing from where one could see something, such as the inside of a wall.
    Solid,
    /// One of [`Tile::cells`].
    Cell(usize),
    /// What is there depends on the side of a plane, one of [`Tile::cuts`].
    Cut(usize),
}

/// A plane that separates places.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    /// Where its front is.
    pub normal: Vec3,
    /// What to add to the product of a place and [`normal`](Self::normal) for its distance in front of the plane.
    pub offset: f32,
    /// What is behind it.
    pub behind: Place,
    /// What is in front of it, and on it.
    pub front: Place,
}

/// A part of the empty space of a tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    /// Its openings in [`Tile::portals`].
    pub portals: Range<usize>,
    /// The objects that can be seen in it: which of [`VisibilityMap::object_runs`].
    pub objects: Range<usize>,
    /// The rooms that it belongs to.
    pub rooms: RoomList,
    /// The box around it, in steps.
    pub bounds: StepBounds,
}

/// Rooms that a [`Cell`] belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomList {
    /// One of [`VisibilityMap::rooms`].
    One(usize),
    /// Several: which of [`VisibilityMap::room_runs`].
    Several(Range<usize>),
}

/// A box in a larger one. Each side of that is [`STEPS`](Self::STEPS) long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepBounds {
    /// The corner with the lowest coordinates.
    pub low: [u16; 3],
    /// The corner with the highest coordinates.
    pub high: [u16; 3],
}

/// An opening from a part of the space to the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Portal {
    /// Where it leads to, or nothing if it leads out of the map.
    pub target: Option<Target>,
    /// To which side it leads.
    pub side: Side,
    /// Where it is.
    pub opening: Opening,
}

/// A part of the space of some tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    /// One of [`VisibilityMap::tiles`].
    pub tile: usize,
    /// One of its [`cells`](Tile::cells).
    pub cell: usize,
}

/// A direction along an axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
    /// Which axis.
    pub axis: usize,
    /// Whether to higher coordinates.
    pub is_up: bool,
}

/// Where a [`Portal`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    /// A rectangle across the axis of its side.
    Rectangle(StepBounds),
    /// One of [`VisibilityMap::gates`].
    Gate(usize),
}

/// An opening that doors can close.
#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    /// Which of [`VisibilityMap::doors`]. All have to be open to see through it.
    pub doors: Vec<usize>,
    /// The box around it.
    pub bounds: Bounds,
}

/// An object that can be hidden.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    /// The box around it.
    pub bounds: Bounds,
    /// Which one it is.
    pub id: ObjectId,
    /// From how far away it is shown. Files in which no object has such limits leave them out.
    pub distances: Option<ShownDistances>,
}

/// From how far away an [`Object`] is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownDistances {
    /// The box from which the distance is counted. Nearly always it is that of the object.
    pub bounds: Bounds,
    /// The square of the least distance.
    pub near_squared: f32,
    /// The square of the distance from which on it is not shown any more.
    pub far_squared: f32,
}

/// Which object of the loaded cells is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObjectId {
    /// An object that was placed in the first file of the load order, by its form ID.
    Placed(u32),
    /// An object that was placed in another file, by the lower 24 bits of its form ID. The editor did not know which
    /// number that file would have, so the game shows the objects of all files that have such an ID.
    PlacedElsewhere(u32),
    /// A mesh that the editor made of many objects.
    Combined {
        /// The column of its exterior cell, modulo 32, and its row.
        cell: [u8; 2],
        /// Its number among those of the cell that fade with the distance.
        number: u16,
    },
}

impl ObjectId {
    /// Reads it as the editor writes it.
    pub fn new(bits: u32) -> Self {
        match bits >> 24 {
            0 => Self::Placed(bits),
            0xfd => Self::Combined {
                cell: [bits >> 19, bits >> 14].map(|part| (part & 0x1f) as u8),
                number: (bits & 0x3fff) as u16,
            },
            _ => Self::PlacedElsewhere(bits & 0xff_ffff),
        }
    }
}

/// What is at one side of a [`Tile`], for the tile beside it in another map.
#[derive(Clone, Debug, PartialEq)]
pub struct Border {
    /// Which side.
    pub side: Side,
    /// How it is cut into smaller rectangles.
    pub tree: Tree,
    /// Which of [`Tile::cells`] is at each leaf of [`tree`](Self::tree), or nothing at a wall.
    pub cells: Vec<Option<usize>>,
}

/// A group of [`Cell`]s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    /// The ways to others in [`VisibilityMap::passages`].
    pub passages: Range<usize>,
    /// The box around it, in steps of [`VisibilityMap::bounds`].
    pub bounds: StepBounds,
}

/// A way from one [`Room`] to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    /// Where it leads to.
    pub room: usize,
    /// To which side it leads.
    pub side: Side,
    /// Where it is.
    pub opening: PassageOpening,
}

/// Where a [`Passage`] is.
#[derive(Clone, Debug, PartialEq)]
pub enum PassageOpening {
    /// A rectangle across the axis of its side, in steps of [`VisibilityMap::bounds`].
    Rectangle(StepBounds),
    /// An opening with doors.
    Gate(Box<PassageGate>),
}

/// An opening between rooms that doors can close.
#[derive(Clone, Debug, PartialEq)]
pub struct PassageGate {
    /// Which of [`VisibilityMap::doors`]. All have to be open to get through it.
    pub doors: Vec<usize>,
    /// Its middle.
    pub center: Vec3,
    /// The direction across it.
    pub normal: Vec3,
    /// What to add to the product of a place and [`normal`](Self::normal) for its distance from the plane of the opening.
    pub offset: f32,
    /// Two lengths that are less than the width and the height of the opening. Neither the game nor the library's own
    /// functions read them.
    pub unknown_lengths: [f32; 2],
    /// The corners of the opening.
    pub corners: Vec<Vec3>,
}

impl Bounds {
    /// Whether a place is in it. Its sides belong to it.
    pub fn contains(&self, place: Vec3) -> bool {
        place.cmpge(self.low).all() && place.cmple(self.high).all()
    }

    /// The lower and the upper half of it, cut by a plane across `axis`, in the middle if it is not said where.
    pub fn split(&self, axis: usize, at: Option<f32>) -> [Self; 2] {
        let at = at.unwrap_or((self.low[axis] + self.high[axis]) * 0.5);
        let mut halves = [*self; 2];
        halves[0].high[axis] = at;
        halves[1].low[axis] = at;
        halves
    }
}

impl StepBounds {
    /// How many steps a side of the larger box has.
    pub const STEPS: u16 = u16::MAX;
}

impl VisibilityMap {
    /// The objects that can be seen in a cell.
    pub fn objects_of(&self, cell: &Cell) -> impl Iterator<Item = usize> {
        self.object_runs[cell.objects.clone()].iter().flat_map(|run| run.start as usize..run.end as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects_are_numbered_in_three_ways() {
        assert_eq!(ObjectId::new(0x0024_9459), ObjectId::Placed(0x0024_9459));
        assert_eq!(ObjectId::new(0xfe00_0801), ObjectId::PlacedElsewhere(0x0801));
        // The seventh mesh of the cell with the column -1 and the row 3.
        let id = ObjectId::new(0xfd00_0000 | 31 << 19 | 3 << 14 | 7);
        assert_eq!(id, ObjectId::Combined { cell: [31, 3], number: 7 });
        assert_eq!(ObjectId::new(0xfdff_ffff), ObjectId::Combined { cell: [31, 31], number: 0x3fff });
    }

    #[test]
    fn halves_meet_where_they_are_cut() {
        let bounds = Bounds { low: Vec3::new(-2.0, 0.0, 10.0), high: Vec3::new(6.0, 1.0, 20.0) };
        let [low, high] = bounds.split(0, None);
        assert_eq!((low.high, high.low), (Vec3::new(2.0, 1.0, 20.0), Vec3::new(2.0, 0.0, 10.0)));
        let [low, high] = bounds.split(2, Some(11.0));
        assert!(low.contains(Vec3::new(0.0, 0.0, 11.0)) && high.contains(Vec3::new(0.0, 0.0, 11.0)));
        assert!(!low.contains(Vec3::new(0.0, 0.0, 11.5)) && !high.contains(Vec3::new(0.0, 0.0, 10.5)));
    }
}
