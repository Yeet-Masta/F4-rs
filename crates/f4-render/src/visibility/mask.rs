use std::ops::Range;

/// How many pixels the picture has on each side in which the query draws. It always has the whole view, whatever the
/// shape of the window.
pub(super) const SIZE: usize = 64;

/// Which pixels of the picture something covers. Each row is a number, whose lowest bit is the pixel at the left. The
/// first row is at the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Mask(pub(super) [u64; SIZE]);

impl Mask {
    pub(super) const EMPTY: Self = Self([0; SIZE]);

    /// All pixels of a rectangle.
    pub(super) fn of(rectangle: &Rectangle) -> Self {
        let mut mask = Self::EMPTY;
        mask.0[rectangle.rows.clone()].fill(bits(&rectangle.columns));
        mask
    }

    /// Adds the pixels of another one.
    pub(super) fn add(&mut self, other: &Self) {
        for (row, &added) in self.0.iter_mut().zip(&other.0) {
            *row |= added;
        }
    }

    /// The pixels that another one does not have.
    pub(super) fn without(&self, other: &Self) -> Self {
        Self(std::array::from_fn(|row| self.0[row] & !other.0[row]))
    }

    /// The pixels that are in the rectangle too.
    pub(super) fn within(&self, rectangle: &Rectangle) -> impl Iterator<Item = (usize, u64)> {
        let columns = bits(&rectangle.columns);
        rectangle.rows.clone().map(move |row| (row, self.0[row] & columns))
    }

    /// Whether it has a pixel in the rectangle.
    pub(super) fn touches(&self, rectangle: &Rectangle) -> bool {
        self.within(rectangle).any(|(_, pixels)| pixels != 0)
    }
}

/// Some columns and rows of the picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Rectangle {
    pub(super) columns: Range<usize>,
    pub(super) rows: Range<usize>,
}

impl Rectangle {
    pub(super) const WHOLE: Self = Self { columns: 0..SIZE, rows: 0..SIZE };

    /// The blocks of 8 x 4 pixels that it touches.
    pub(super) fn blocks(&self) -> Self {
        let blocks = |range: &Range<usize>, size: usize| range.start / size * size..range.end.next_multiple_of(size);
        Self { columns: blocks(&self.columns, 8), rows: blocks(&self.rows, 4) }
    }
}

/// A number with these bits set.
pub(super) fn bits(range: &Range<usize>) -> u64 {
    match range.len() {
        0 => 0,
        length => !0 >> (SIZE - length) << range.start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_reach_up_to_the_last_column() {
        assert_eq!([bits(&(0..64)), bits(&(63..64)), bits(&(2..4)), bits(&(5..5))], [!0, 1 << 63, 0b1100, 0]);
        let blocks = Rectangle { columns: 3..4, rows: 7..61 }.blocks();
        assert_eq!(blocks, Rectangle { columns: 0..8, rows: 4..64 });
    }

    #[test]
    fn pixels_are_added_and_taken_away() {
        let mut mask = Mask::EMPTY;
        let mut corner = Mask::EMPTY;
        corner.0[63] = 1 << 63;
        mask.add(&corner);
        assert_eq!((mask.without(&corner), mask.without(&Mask::EMPTY)), (Mask::EMPTY, corner));
        assert!(mask.touches(&Rectangle { columns: 63..64, rows: 63..64 }));
        assert!(!mask.touches(&Rectangle { columns: 0..63, rows: 0..64 }));
        assert!(!mask.touches(&Rectangle { columns: 0..64, rows: 0..63 }));
        assert!(!Mask::of(&Rectangle::WHOLE).touches(&Rectangle { columns: 3..3, rows: 0..64 }));
    }
}
