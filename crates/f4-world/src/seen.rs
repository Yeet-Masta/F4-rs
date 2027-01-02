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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeenSquare {
    /// The points that they saw, or nothing if they saw none since all of it counted.
    pub points: Option<SeenGrid>,
    /// Whether they once saw so much that all of it counts.
    pub is_all_seen: bool,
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
                    let seen = self.squares.entry(place).or_default();
                    let points = seen.points.get_or_insert_default();
                    if see(points, corner(square), point, sight.radius) >= sight.enough {
                        *seen = SeenSquare { points: None, is_all_seen: true };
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
            neighbors(reached(point, corner_of(middle), sight.radius)).collect()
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
                let seen = self.squares.get(&square);
                seen.is_some_and(|seen| seen.is_all_seen || seen.points.as_ref().is_some_and(has))
            }
        }
    }

    /// What was seen of a square of land.
    pub fn square(&self, square: Place) -> Option<&SeenSquare> {
        self.squares.get(&square)
    }

    /// What a save has about a cell. Whether all of a square counts is in the [flags](Self::IS_ALL_SEEN) of the cell.
    pub fn saved(&self, cell: Place) -> Option<Seen> {
        match cell {
            Place::Room(_) => self.rooms.get(&cell).cloned().map(Seen::Indoors),
            Place::Square(..) => self.squares.get(&cell)?.points.map(Seen::Outdoors),
        }
    }

    /// The bit in the flags of a cell in a save that says that all of it counts as seen.
    pub const IS_ALL_SEEN: u16 = 1;

    /// Takes over what a save has about a cell, and the flags of the cell there.
    pub fn load(&mut self, cell: Place, seen: Option<Seen>, flags: u16) {
        match cell {
            Place::Room(_) => {
                if let Some(Seen::Indoors(sections)) = seen {
                    self.rooms.insert(cell, sections);
                }
            }
            Place::Square(..) => {
                let points = match seen {
                    Some(Seen::Outdoors(points)) => Some(points),
                    Some(Seen::Indoors(_)) | None => None,
                };
                self.squares.insert(cell, SeenSquare { points, is_all_seen: flags & Self::IS_ALL_SEEN != 0 });
            }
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

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link};
    use f4_save::cell::Seen;
    use glam::Vec2;

    use super::{SeenCells, Sight};
    use crate::cells::Place;

    const ROOM: fn() -> Place = || Place::Room(Link::new(FormId(1)));

    fn square(x: i16, y: i16) -> Place {
        Place::Square(Link::new(FormId(2)), [x, y])
    }

    #[test]
    fn one_sees_a_circle_around_oneself() {
        let mut seen = SeenCells::default();
        seen.look(square(0, 0), Vec2::splat(2100.0), false, &Sight { radius: 300.0, enough: 248 });
        // One stands at the ninth point in both directions, and sees the four around it. Each number has two rows.
        let mut points = [0; 8];
        points[3] = 1 << 24;
        points[4] = 0b111 << 7 | 1 << 24;
        assert_eq!(seen.saved(square(0, 0)), Some(Seen::Outdoors(points)));
        assert_eq!(seen.saved(square(1, 0)), None);
        let brightness = [2100.0, 1900.0, 2700.0].map(|x| seen.brightness(square(0, 0), Vec2::new(x, 2100.0)));
        assert_eq!(brightness, [3, 3, 0]);
    }

    #[test]
    fn a_square_stays_bright_once_enough_of_it_was_seen() {
        let sight = Sight { radius: 300.0, enough: 3 };
        let mut seen = SeenCells::default();
        seen.look(square(0, 0), Vec2::splat(2100.0), false, &sight);
        assert!(seen.square(square(0, 0)).is_some_and(|seen| seen.is_all_seen));
        // The original has 0 here: it forgets the points, and looks for nothing else.
        assert_eq!(seen.brightness(square(0, 0), Vec2::splat(2100.0)), 4);
        assert_eq!(seen.brightness(square(0, 0), Vec2::splat(9.0)), 4);
        assert_eq!(seen.brightness(square(-1, 0), Vec2::new(-9.0, 9.0)), 2);

        let mut again = SeenCells::default();
        again.load(square(0, 0), seen.saved(square(0, 0)), SeenCells::IS_ALL_SEEN);
        assert_eq!(again.square(square(0, 0)), seen.square(square(0, 0)));
    }

    #[test]
    fn one_sees_beyond_all_ends_of_a_section() {
        let sight = Sight { radius: 600.0, enough: 248 };
        // The sections of a room begin at 2048.
        for (place, section) in [(2100.0, [-1, -1]), (6100.0, [1, 1])] {
            let mut seen = SeenCells::default();
            seen.look(ROOM(), Vec2::splat(place), false, &sight);
            let Some(Seen::Indoors(sections)) = seen.saved(ROOM()) else { panic!("sections") };
            let places: Vec<_> = sections.iter().map(|section| section.place).collect();
            // The original only has the first one for the second place.
            assert_eq!(places, [[0, 0], [section[0], 0], [0, section[1]], section]);
            assert!(sections.iter().all(|section| section.seen != [0; 8]), "{sections:?}");
        }
    }

    #[test]
    fn nothing_changes_as_long_as_one_stands_still() {
        let mut seen = SeenCells::default();
        seen.look(square(0, 0), Vec2::new(2100.0, 2100.0), false, &Sight::default());
        let before = seen.clone();
        // Another place around the same point, even if another setting would show more.
        seen.look(square(0, 0), Vec2::new(2300.0, 2050.0), false, &Sight { radius: 4000.0, enough: 1 });
        assert_eq!(seen, before);
    }
}
