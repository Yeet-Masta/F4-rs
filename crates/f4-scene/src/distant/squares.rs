//! All squares of a world.

use std::array;

use f4_formats::terrain::DistantTerrain;

use super::Square;

/// The squares of a world: one for all of it, four inside of each one, and so on.
///
/// Each is followed by all that are inside of it. What the editor found out about visible squares counts them like
/// this.
#[derive(Clone, Debug)]
pub(super) struct Squares {
    squares: Vec<Node>,
    largest: Vec<usize>,
    largest_size: u16,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    square: Square,
    parent: Option<usize>,
    /// The first of the four inside, and how many squares it is to the next one.
    children: Option<(usize, usize)>,
}

impl Square {
    /// The four inside, in the order of the original.
    fn quarters(self) -> [Self; 4] {
        let size = self.size / 2;
        let [middle, center] = [self.west, self.south].map(|first| first.wrapping_add_unsigned(size));
        [(self.west, self.south), (self.west, center), (middle, self.south), (middle, center)]
            .map(|(west, south)| Self { west, south, size })
    }

    /// Whether another one is inside of it, or the same.
    pub(super) fn is_around(self, other: Self) -> bool {
        let last = |first: i16, size: u16| i32::from(first) + i32::from(size);
        self.west <= other.west
            && self.south <= other.south
            && last(self.west, self.size) >= last(other.west, other.size)
            && last(self.south, self.size) >= last(other.south, other.size)
    }
}

impl Squares {
    /// The one for the whole world.
    pub(super) const WORLD: usize = 0;

    pub(super) fn new(terrain: &DistantTerrain) -> Option<Self> {
        /// The sizes that the original can tell apart.
        const SIZES: std::ops::RangeInclusive<u32> = 4..=512;
        const LARGEST_WITH_FILES: u32 = 32;

        let &DistantTerrain { west, south, size, smallest, largest } = terrain;
        let are_sizes = [size, smallest, largest].iter().all(|size| size.is_power_of_two() && SIZES.contains(size));
        if !are_sizes || !(smallest..=size).contains(&largest) || largest > LARGEST_WITH_FILES {
            return None;
        }
        let [size, smallest, largest_size] = [size, smallest, largest].map(u16::try_from).map(Result::ok);
        let mut squares = Self { squares: Vec::new(), largest: Vec::new(), largest_size: largest_size? };
        squares.add(Square { west, south, size: size? }, None, smallest?);
        Some(squares)
    }

    fn add(&mut self, square: Square, parent: Option<usize>, smallest: u16) {
        let number = self.squares.len();
        self.squares.push(Node { square, parent, children: None });
        if square.size == self.largest_size {
            self.largest.push(number);
        }
        if square.size > smallest {
            let [first, second, ..] = square.quarters().map(|quarter| {
                let child = self.squares.len();
                self.add(quarter, Some(number), smallest);
                child
            });
            self.squares[number].children = Some((first, second - first));
        }
    }

    pub(super) fn len(&self) -> usize {
        self.squares.len()
    }

    pub(super) fn get(&self, number: usize) -> Square {
        self.squares[number].square
    }

    /// Those with the largest blocks. Larger squares have none.
    pub(super) fn largest(&self) -> &[usize] {
        &self.largest
    }

    pub(super) fn has_blocks(&self, number: usize) -> bool {
        self.get(number).size <= self.largest_size
    }

    pub(super) fn is_smallest(&self, number: usize) -> bool {
        self.squares[number].children.is_none()
    }

    /// The four inside.
    pub(super) fn children(&self, number: usize) -> impl Iterator<Item = usize> + use<> {
        let children = self.squares[number].children;
        children.into_iter().flat_map(|(first, step)| array::from_fn::<_, 4, _>(|child| first + child * step))
    }

    /// All that are inside.
    pub(super) fn inside(&self, number: usize) -> std::ops::Range<usize> {
        let count = self.squares[number].children.map_or(0, |(_, step)| 4 * step);
        number + 1..number + 1 + count
    }

    /// The next larger one around it that has blocks.
    pub(super) fn parent(&self, number: usize) -> Option<usize> {
        self.squares[number].parent.filter(|&parent| self.has_blocks(parent))
    }

    /// Those around it that have blocks, the smallest first.
    pub(super) fn parents(&self, number: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(self.parent(number), |&parent| self.parent(parent))
    }
}
