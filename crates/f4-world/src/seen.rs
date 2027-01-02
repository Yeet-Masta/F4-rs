//! What the player saw of the world, for the local map.
//!
//! Each square of land has a grid of 16 by 16 points, and everything near the player counts as seen. Rooms have as many
//! such grids, or sections, as they need. What was not seen is dark on the map, and doors there are not shown.

use std::{collections::HashMap, iter};

use f4_core::settings::settings;
use f4_save::cell::{Seen, SeenGrid, SeenSection};
use glam::Vec2;

use crate::{cells::Place, places::square_at};

settings! {
    /// How much the player sees at once.
    pub struct Sight {
        /// Everything that is nearer than this counts as seen, in game units.
        radius: f32 = Game("fSeenDataUpdateRadius", 1024.0),
        /// How many of the 256 points of a square have to be seen for all of it to count.
        enough: i32 = Ini("iNumBitsForFullySeen:General", 248),
    }
}

/// A section, or a point of one, counted to the east and to the north.
type Position = [i32; 2];

/// How wide a section is, which is as wide as a square of land.
const SECTION: f32 = 4096.0;
/// How many points a section has in each direction.
const POINTS: i32 = 16;
/// The distance between two points.
const STEP: f32 = SECTION / POINTS as f32;
/// How far the sections of rooms are moved to the east and to the north.
const OFFSET: f32 = SECTION / 2.0;

/// What the player saw of a square of land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeenSquare {
    /// These points.
    Partly(SeenGrid),
    /// So much that all of it counts.
    All,
}

/// What the player saw of all cells.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeenCells {
    squares: HashMap<Place, SeenSquare>,
    rooms: HashMap<Place, Vec<SeenSection>>,
    /// The point where the player was last.
    last: Option<Vec2>,
}

impl SeenCells {
    /// Notes what somebody sees at this place of a cell. `is_turned` says whether the map of a room is, because north
    /// is somewhere else there.
    pub fn look(&mut self, cell: Place, position: Vec2, is_turned: bool, sight: &Sight) {
        let point = nearest_point(position);
        if self.last.replace(point) == Some(point) {
            return;
        }
        match cell {
            Place::Room(_) => self.look_in_room(cell, point, is_turned, sight),
            Place::Square(world, _) => {
                let middle = square_at(point);
                for to in neighbors(reached(point, corner(middle), sight.radius)) {
                    let square = plus(middle, to);
                    let place = Place::Square(world, square.map(|number| number as i16));
                    let seen = self.squares.entry(place).or_insert(SeenSquare::Partly(SeenGrid::default()));
                    if let SeenSquare::Partly(grid) = seen {
                        if see(grid, corner(square), point, sight.radius) >= sight.enough {
                            *seen = SeenSquare::All;
                        }
                    }
                }
            }
        }
    }

    fn look_in_room(&mut self, room: Place, point: Vec2, is_turned: bool, sight: &Sight) {
        let middle = section_at(point);
        let corner_of = |section| corner(section) + OFFSET;
        let around: Vec<_> = if is_turned {
            (-1..=1).flat_map(|x| (-1..=1).map(move |y| [x, y])).collect()
        } else {
            // The original looks for the eastern and the northern end in the wrong place, and never reaches them.
            neighbors(reached(point, corner_of(middle), sight.radius).map(|side| side.min(0))).collect()
        };
        for to in around {
            let section = plus(middle, to);
            let place = section.map(|number| number as i8);
            let sections = self.rooms.entry(room).or_default();
            let index = sections.iter().position(|section| section.place == place).unwrap_or_else(|| {
                sections.push(SeenSection { place, seen: SeenGrid::default() });
                sections.len() - 1
            });
            see(&mut sections[index].seen, corner_of(section), point, sight.radius);
        }
    }

    /// How many of the four points around a place were seen. With none, the map is dark there, and with four it is as
    /// bright as it can be.
    pub fn brightness(&self, cell: Place, position: Vec2) -> u32 {
        let (section, in_section) = match cell {
            Place::Room(_) => {
                let section = section_at(position);
                (section, position.trunc() - corner(section) - OFFSET)
            }
            Place::Square(..) => {
                let square = square_at(position);
                (square, position.floor() - corner(square))
            }
        };
        let point = (in_section / STEP).to_array().map(|number| number as i32);
        let around = [[0, 0], [0, 1], [1, 0], [1, 1]].map(|to| {
            let point = plus(point, to);
            // The last point of a section has its neighbors in the next one.
            self.is_seen(cell, plus(section, point.map(|number| number / POINTS)), point.map(|number| number % POINTS))
        });
        around.into_iter().map(u32::from).sum()
    }

    fn is_seen(&self, cell: Place, section: Position, [column, row]: Position) -> bool {
        let [word, bit] = bit_of(row * POINTS + column);
        let has = |grid: &SeenGrid| grid[word as usize] >> bit & 1 != 0;
        match cell {
            Place::Room(_) => {
                let place = section.map(|number| number as i8);
                let section = self.rooms.get(&cell).into_iter().flatten().find(|section| section.place == place);
                section.is_some_and(|section| has(&section.seen))
            }
            Place::Square(world, _) => {
                let square = Place::Square(world, section.map(|number| number as i16));
                match self.squares.get(&square) {
                    Some(SeenSquare::All) => true,
                    Some(SeenSquare::Partly(grid)) => has(grid),
                    None => false,
                }
            }
        }
    }

    /// What was seen of a square of land.
    pub fn square(&self, square: Place) -> Option<&SeenSquare> {
        self.squares.get(&square)
    }

    /// What a save has about a cell. If all of a square counts as seen, a save has no points of it but the
    /// [flag](Self::IS_ALL_SEEN).
    pub fn saved(&self, cell: Place) -> Option<Seen> {
        match cell {
            Place::Room(_) => self.rooms.get(&cell).cloned().map(Seen::Indoors),
            Place::Square(..) => match self.squares.get(&cell)? {
                SeenSquare::Partly(grid) => Some(Seen::Outdoors(*grid)),
                SeenSquare::All => None,
            },
        }
    }

    /// The bit in the flags of a cell in a save that says that all of it counts as seen.
    pub const IS_ALL_SEEN: u16 = 1;

    /// Takes over what a save has about a cell, and the flags of the cell there.
    pub fn load(&mut self, cell: Place, seen: Option<Seen>, flags: u16) {
        match (cell, seen) {
            (Place::Room(_), Some(Seen::Indoors(sections))) => _ = self.rooms.insert(cell, sections),
            (Place::Square(..), _) if flags & Self::IS_ALL_SEEN != 0 => {
                self.squares.insert(cell, SeenSquare::All);
            }
            (Place::Square(..), Some(Seen::Outdoors(grid))) => {
                self.squares.insert(cell, SeenSquare::Partly(grid));
            }
            // Something of another kind of cell, which the original would read as if it were of this one.
            (Place::Room(_) | Place::Square(..), _) => {}
        }
    }
}

/// The point to the south-west of a place.
fn nearest_point(position: Vec2) -> Vec2 {
    let corner = (position.floor() / SECTION).floor() * SECTION;
    ((position - corner).trunc() / STEP).trunc() * STEP + corner
}

/// The section of a room that a place is in.
fn section_at(place: Vec2) -> Position {
    square_at(place.trunc() - OFFSET)
}

/// The south-west corner of a square of land.
fn corner(square: Position) -> Vec2 {
    Vec2::from(square.map(|number| number as f32)) * SECTION
}

fn plus([x, y]: Position, [east, north]: Position) -> Position {
    [x + east, y + north]
}

/// To which sides one sees beyond a section: -1, 0 or 1 to the east and to the north.
fn reached(point: Vec2, corner: Vec2, radius: f32) -> Position {
    let side = |point: f32, corner: f32| {
        if point - radius <= corner { -1 } else { i32::from(point + radius >= corner + SECTION) }
    };
    [side(point.x, corner.x), side(point.y, corner.y)]
}

/// The section itself and those that one sees from there.
fn neighbors([x, y]: Position) -> impl Iterator<Item = Position> {
    let beside = [(x != 0, [x, 0]), (y != 0, [0, y]), (x != 0 && y != 0, [x, y])];
    iter::once([0, 0]).chain(beside.into_iter().filter_map(|(is_reached, to)| is_reached.then_some(to)))
}

/// Marks the points of a grid that are near enough, and gives how many are marked now.
fn see(grid: &mut SeenGrid, corner: Vec2, from: Vec2, radius: f32) -> i32 {
    for index in 0..POINTS * POINTS {
        let point = Vec2::from([index % POINTS, index / POINTS].map(|place| place as f32)) * STEP;
        if (point + corner - from).length() < radius {
            let [word, bit] = bit_of(index);
            grid[word as usize] |= 1 << bit;
        }
    }
    grid.iter().map(|word| word.count_ones()).sum::<u32>().cast_signed()
}

/// The number in a grid that a point is in, and its bit there.
fn bit_of(index: i32) -> [i32; 2] {
    [index / 32, index % 32]
}
