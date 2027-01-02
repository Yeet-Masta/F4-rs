//! Which cell of the solver a motion belongs to.
//!
//! Motions that are close to each other share a cell. Contacts between two cells are solved in rounds, in none of which a
//! cell is used twice, so the results do not depend on how many threads work on them. They do depend on the cells and
//! on the order of the rounds, which are therefore as in the original.

use glam::Vec3;

use crate::shape::Bounds;

/// The cells of the solver. Each is around a point, and has the motions that are nearest to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Cells {
    cells: Vec<Cell>,
    /// How many motions there were in all cells when that was last counted, and how many have woken since.
    population: usize,
}

/// A cell of the solver.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell {
    /// Its middle, in meters.
    pub center: Vec3,
    /// How many motions were in it when that was last counted.
    pub population: usize,
}

/// Two cells whose contacts are solved together. Both are the same for contacts inside of one.
pub type Link = (u8, u8);

impl Cells {
    /// How many there are.
    pub const COUNT: usize = 16;

    /// The cells of an empty world.
    pub fn new() -> Self {
        let center = |index: usize| {
            let [column, row] = [index % 4, index / 4].map(|part| part as f32);
            Vec3::new(column * 10.0, row * 10.0, row * 5.0)
        };
        Self {
            cells: (0..Self::COUNT).map(|index| Cell { center: center(index), population: 0 }).collect(),
            population: 0,
        }
    }

    /// Only one cell, which has everything.
    pub fn one() -> Self {
        Self { cells: vec![Cell::default()], population: 0 }
    }

    /// The cells.
    pub fn all(&self) -> &[Cell] {
        &self.cells
    }

    /// The cell whose middle is nearest to a point.
    pub fn nearest(&self, point: Vec3) -> u8 {
        // Of several that are equally near, the original takes the last among each fourth one, and then prefers those
        // groups: the 3rd and 4th over the 1st and 2nd, and the 2nd and 4th over the 1st and 3rd.
        let distance = |index: usize| (self.cells[index].center - point).length_squared();
        let closer = |one: usize, other: usize| if distance(one) < distance(other) { one } else { other };
        if self.cells.len() < 4 {
            return 0;
        }
        let [first, second, third, fourth] =
            std::array::from_fn(|lane| (lane..self.cells.len()).step_by(4).reduce(closer).unwrap_or(lane));
        closer(closer(first, third), closer(second, fourth)) as u8
    }

    /// Makes room for motions that woke together within `bounds`. If they are many, cells with few motions come to them.
    pub fn woke(&mut self, count: usize, bounds: &Bounds) {
        /// For how many motions a cell comes.
        const ENOUGH: usize = 8;

        if count == 0 || self.cells.len() == 1 {
            return;
        }
        self.population += count;
        let coming = (self.cells.len() * count / self.population).min(count / ENOUGH);
        for step in 1..=coming {
            let fewest = self.cells.iter_mut().min_by_key(|cell| cell.population);
            if let Some(cell) = fewest.filter(|cell| cell.population < self.population) {
                let part = step as f32 * (coming as f32 + 1.0).recip();
                *cell = Cell { center: bounds.min.lerp(bounds.max, part), population: count / coming };
            }
        }
    }

    /// Takes new middles and populations, and then joins cells if there are too many for so few motions, or divides the
    /// largest if there are too few.
    ///
    /// `motions` are the places of all that are awake, with their cells.
    pub fn recount(&mut self, motions: impl IntoIterator<Item = (u8, Vec3)>) {
        for cell in &mut self.cells {
            *cell = Cell::default();
        }
        for (cell, center) in motions {
            if let Some(cell) = self.cells.get_mut(usize::from(cell)) {
                cell.center += center;
                cell.population += 1;
            }
        }
        for cell in self.cells.iter_mut().filter(|cell| cell.population > 0) {
            cell.center /= cell.population as f32;
        }
        self.population = self.cells.iter().map(|cell| cell.population).sum();
        self.balance();
    }

    fn balance(&mut self) {
        /// How many motions a cell should have at least.
        const ENOUGH: usize = 8;
        /// A cell with more than these can be divided.
        const MANY: usize = 14;
        /// Where the second half of a divided cell goes, from its middle.
        const ASIDE: f32 = 256.0 * f32::EPSILON;
        /// So far away that nothing is ever nearest to it.
        const NOWHERE: Vec3 = Vec3::splat(8_388_608.0);

        let count = self.cells.len();
        let used = || (0..count).filter(|&index| self.cells[index].population > 0);
        let population = |index: &usize| self.cells[*index].population;
        let wanted = (used().map(|index| population(&index)).sum::<usize>() / ENOUGH).clamp(1, count);
        // Of several that are equally large, the last counts, and of equally small ones the first.
        let (largest, smallest) = (used().max_by_key(population), used().min_by_key(population));
        let empty = (0..count).find(|&index| self.cells[index].population == 0);
        let used = used().count();
        if let (Some(largest), Some(smallest)) = (largest, smallest) {
            if used > wanted {
                self.cells[largest].population += std::mem::take(&mut self.cells[smallest].population);
            } else if let Some(empty) = empty
                && used < wanted
                && self.cells[largest].population > MANY
            {
                let half = Cell { population: self.cells[largest].population / 2, ..self.cells[largest] };
                self.cells[largest] = half;
                self.cells[empty] = Cell { center: half.center + ASIDE, ..half };
            }
        }
        for cell in self.cells.iter_mut().filter(|cell| cell.population == 0) {
            cell.center = NOWHERE;
        }
    }
}

impl Default for Cells {
    fn default() -> Self {
        Self::new()
    }
}

/// The order in which contacts within and between `count` cells are solved.
///
/// The links of a round have no cell in common, so they can be worked on side by side. Only where that does not work out
/// does a link come into the last round that has room, which then has a cell twice. Links of such a round have to be
/// worked on one after the other.
pub fn rounds(count: u8) -> Vec<Vec<Link>> {
    let most = usize::from(count / 2).max(1);
    let mut rounds: Vec<Vec<Link>> = vec![Vec::new(); usize::from(count) + 1];
    let links = (0..count).flat_map(|apart| (0..count - apart).map(move |first| (first, first + apart)));
    for link in links {
        let is_used = |&(first, second): &Link| [first, second].iter().any(|cell| *cell == link.0 || *cell == link.1);
        let has_room = |round: &Vec<Link>| round.len() < most;
        let free = rounds.iter().position(|round| has_room(round) && !round.iter().any(is_used));
        if let Some(place) = free.or_else(|| rounds.iter().rposition(has_room)) {
            rounds[place].push(link);
        }
    }
    rounds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_cell_is_found() {
        let cells = Cells::new();
        assert_eq!(cells.nearest(Vec3::new(21.0, 9.0, 4.0)), 6);
        assert_eq!(Cells::one().nearest(Vec3::ONE), 0);
    }

    #[test]
    fn cells_come_to_what_wakes() {
        let mut cells = Cells::new();
        let bounds = Bounds { min: Vec3::splat(100.0), max: Vec3::splat(130.0) };
        cells.woke(7, &bounds);
        assert_eq!(cells.nearest(bounds.min), 15);
        cells.woke(17, &bounds);
        let middles = [0, 1].map(|index| (cells.all()[index].center.x.round(), cells.all()[index].population));
        assert_eq!(middles, [(110.0, 8), (120.0, 8)]);
    }

    #[test]
    fn each_link_is_in_one_round() {
        let mut links: Vec<_> = rounds(16).into_iter().flatten().collect();
        links.sort_unstable();
        let expected: Vec<_> = (0..16).flat_map(|first| (first..16).map(move |second| (first, second))).collect();
        assert_eq!(links, expected);
        assert_eq!(rounds(4)[0], [(0, 0), (1, 1)]);
    }

    #[test]
    fn cells_are_joined_and_divided() {
        let mut cells = Cells::new();
        // Two cells for 15 motions are one too many.
        let few = (0..15).map(|index| (if index < 5 { 3 } else { 7 }, Vec3::X * index as f32));
        cells.recount(few);
        assert_eq!((cells.all()[3].population, cells.all()[7].population), (0, 15));
        assert_eq!((cells.all()[7].center, cells.nearest(Vec3::ZERO)), (Vec3::X * 9.5, 7));
        // One cell for 20 is one too few.
        cells.recount((0..20).map(|_| (2, Vec3::Y)));
        assert_eq!((cells.all()[2].population, cells.all()[0].population), (10, 10));
    }
}
