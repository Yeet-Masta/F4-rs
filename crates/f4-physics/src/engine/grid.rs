//! The grid on which boxes of bodies are compared.

use glam::Vec3;

use crate::shape::Bounds;

/// A space that is divided into small cells, 32,767 along each axis.
///
/// What is outside counts as at its border.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    center: Vec3,
    /// How long the sides of the space are.
    size: f32,
}

/// A box of cells of a [`Grid`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Box16 {
    /// Its lowest cell.
    pub min: [u16; 3],
    /// Its highest cell.
    pub max: [u16; 3],
}

impl Grid {
    const LAST: u16 = 32_767;
    const CELLS: f32 = Self::LAST as f32;

    /// A grid around a point. All lengths are in meters.
    pub fn new(center: Vec3, size: f32) -> Self {
        Self { center, size }
    }

    /// Its middle.
    pub fn center(&self) -> Vec3 {
        self.center
    }

    /// How many cells a meter has.
    fn scale(&self) -> f32 {
        Self::CELLS / self.size
    }

    /// The cells around a box.
    pub fn cells(&self, bounds: &Bounds) -> Box16 {
        let low = self.center - self.size * 0.5;
        let cell = |place: Vec3| {
            // Like the original, NaN is at the lowest border.
            place.to_array().map(|part| if part > 0.0 { part.min(Self::CELLS) as u16 } else { 0 })
        };
        let margin = self.size / Self::CELLS;
        Box16 { min: cell((bounds.min - low) * self.scale()), max: cell((bounds.max + (margin - low)) * self.scale()) }
    }

    /// The lowest corners of the lowest and the highest cell of a box.
    pub fn bounds(&self, cells: &Box16) -> Bounds {
        let low = self.center - self.size * 0.5;
        let corner = |cell: [u16; 3]| Vec3::from_array(cell.map(f32::from)) * self.scale().recip() + low;
        Bounds { min: corner(cells.min), max: corner(cells.max) }
    }

    /// Moves the grid by whole cells until a point is in its middle, and returns by how many.
    pub fn recenter(&mut self, center: Vec3) -> [i32; 3] {
        let cells = ((self.center - center) * self.scale()).to_array().map(|part| part as i32);
        self.center -= Vec3::from_array(cells.map(|part| part as f32)) / self.scale();
        cells
    }
}

impl Box16 {
    /// Has nothing in it.
    pub const EMPTY: Self = Self { min: [u16::MAX; 3], max: [0; 3] };

    /// Whether two boxes have a cell in common.
    pub fn touches(&self, other: &Self) -> bool {
        (0..3).all(|axis| self.min[axis] <= other.max[axis] && other.min[axis] <= self.max[axis])
    }

    /// Whether it is at the border of the grid, where one cannot know how far outside it is.
    pub fn is_at_border(&self) -> bool {
        self.min.contains(&0) || self.max.contains(&Grid::LAST)
    }

    /// Whether all of it is outside of the grid.
    pub fn is_outside(&self) -> bool {
        (0..3).any(|axis| self.min[axis] == self.max[axis] && matches!(self.min[axis], 0 | Grid::LAST))
    }

    /// The same box after the grid was moved.
    #[must_use]
    pub fn shifted(self, cells: [i32; 3]) -> Self {
        let shift = |corner: [u16; 3]| {
            std::array::from_fn(|axis| {
                i32::from(corner[axis]).saturating_add(cells[axis]).clamp(0, Grid::LAST.into()) as u16
            })
        };
        Self { min: shift(self.min), max: shift(self.max) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_are_cells_of_the_grid() {
        let grid = Grid::new(Vec3::new(10.0, 0.0, 0.0), 32_767.0);
        let bounds = Bounds { min: Vec3::new(10.0, -1.0, f32::NEG_INFINITY), max: Vec3::new(10.2, 1.2, f32::INFINITY) };
        // The middle is at 16383.5, and the highest cell one further.
        let cells = Box16 { min: [16_383, 16_382, 0], max: [16_384, 16_385, 32_767] };
        assert_eq!(grid.cells(&bounds), cells);
        let corners = grid.bounds(&Box16 { min: [16_384; 3], max: [16_385, 0, 0] });
        assert_eq!(corners.min, Vec3::new(10.5, 0.5, 0.5));
        assert!(cells.is_at_border() && !Box16 { min: [1; 3], max: [1; 3] }.is_at_border());
    }

    #[test]
    fn nothing_touches_an_empty_box() {
        let all = Box16 { min: [0; 3], max: [32_767; 3] };
        assert!(all.touches(&all) && !all.touches(&Box16::EMPTY) && !Box16::EMPTY.touches(&Box16::EMPTY));
    }

    #[test]
    fn a_grid_moves_by_whole_cells() {
        let mut grid = Grid::new(Vec3::ZERO, 32_767.0);
        assert_eq!(grid.recenter(Vec3::new(5.5, -2.0, 0.5)), [-5, 2, 0]);
        assert_eq!(grid.center(), Vec3::new(5.0, -2.0, 0.0));
        let moved = Box16 { min: [3; 3], max: [9; 3] }.shifted([-5, 2, 0]);
        assert_eq!(moved, Box16 { min: [0, 5, 3], max: [4, 11, 9] });
        // Nothing is left of it after a way without an end.
        let cells = grid.recenter(Vec3::X * f32::NEG_INFINITY);
        assert!(moved.shifted(cells).is_outside(), "{cells:?}");
    }
}
