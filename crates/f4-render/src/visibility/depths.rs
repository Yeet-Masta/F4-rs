use super::mask::{Mask, Rectangle, SIZE};

/// How much a depth can be off because numbers have 24 bits. Depths of most things are close to 1.
const ERROR: f32 = 4.0 / (1 << 24) as f32;

/// How far one can see at each pixel, as depths from 0 to 1.
#[derive(Clone, Debug)]
pub(super) struct Depths(Box<[[f32; SIZE]; SIZE]>);

impl Depths {
    /// Puts together how far one sees in different places, each time through some pixels. The farthest counts.
    pub(super) fn new(mut places: Vec<(f32, Mask)>) -> Self {
        let mut depths = Box::new([[0.0; SIZE]; SIZE]);
        places.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        let mut left = Mask::of(&Rectangle::WHOLE);
        for (depth, picture) in places {
            for ((row, left), pixels) in depths.iter_mut().zip(&mut left.0).zip(picture.0) {
                let mut new = pixels & *left;
                *left &= !pixels;
                while new != 0 {
                    row[new.trailing_zeros() as usize] = depth;
                    new &= new - 1;
                }
            }
        }
        Self(depths)
    }

    /// How far one sees at a pixel.
    pub(super) fn at(&self, column: usize, row: usize) -> f32 {
        self.0[row][column]
    }

    /// Whether one sees as far as `depth` at any pixel of a rectangle.
    pub(super) fn reach(&self, rectangle: &Rectangle, depth: f32) -> bool {
        let depth = depth.min(1.0) - ERROR;
        self.0[rectangle.rows.clone()].iter().any(|row| row[rectangle.columns.clone()].iter().any(|&far| depth <= far))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_farthest_place_counts() {
        let wide = Rectangle { columns: 0..64, rows: 10..12 };
        let narrow = Rectangle { columns: 62..64, rows: 11..12 };
        let depths = Depths::new(vec![(0.5, Mask::of(&wide)), (0.9, Mask::of(&narrow)), (0.7, Mask::of(&narrow))]);
        assert!(depths.reach(&narrow, 0.9) && !depths.reach(&narrow, 0.91));
        assert!(depths.reach(&wide, 0.9));
        let beside = Rectangle { columns: 0..62, rows: 0..64 };
        assert!(depths.reach(&beside, 0.5) && !depths.reach(&beside, 0.6));
        assert!(!depths.reach(&Rectangle { columns: 0..64, rows: 12..64 }, 0.1));
    }
}
