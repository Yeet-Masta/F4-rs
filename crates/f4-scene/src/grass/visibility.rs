//! From how far away grass is seen.

use std::ops::Range;

use f4_core::settings::settings;
use f4_forms::cell::Cell;

settings! {
    /// From how far away grass is seen, and where it is kept.
    pub struct Visibility {
        /// Whether it is drawn.
        is_drawn: bool = Ini("bDrawShaderGrass:Grass", true),
        /// Where it begins to fade, in game units. Players choose this.
        fade_start: f32 = Preferences("fGrassStartFadeDistance:Grass", 3500.0),
        /// The least that players can choose, which stands for no grass.
        least_fade_start: f32 = Preferences("fGrassMinStartFadeDistance:Grass", 1000.0),
        /// How much farther away it is gone.
        fade_range: f32 = Ini("fGrassFadeRange:Grass", 1000.0),
        /// How many cells around the player's keep their grass in each direction.
        cells: i32 = Ini("iGrassCellRadius:Grass", 2),
        /// How many cells are loaded in each direction, with the player's in the middle.
        loaded_cells: u32 = Preferences("uGridsToLoad:General", 5),
    }
}

impl Visibility {
    /// Whether there is any grass. If not, none has to grow.
    pub fn shows_grass(&self) -> bool {
        self.is_drawn && self.fade_start >= self.least_fade_start + 0.5
    }

    /// Where grass begins to fade, and where it is gone. Nothing has to be drawn behind a plane at that distance from the
    /// camera, which it looks at directly.
    pub fn fade(&self) -> Range<f32> {
        let loaded = self.loaded_cells.wrapping_mul(Cell::SIZE as u32) as f32;
        let gone = self.fade_start + self.fade_range;
        let gone = if gone > loaded { loaded } else { gone };
        let start = if self.fade_start > gone { gone } else { self.fade_start };
        start..gone
    }

    /// Whether a cell loses its grass when the player goes from one cell into another.
    ///
    /// Grass grows when a cell is loaded, in whichever of the loaded cells that is. With more loaded cells than usual, one
    /// that stays loaded does not get its grass back when the player returns.
    pub fn is_left_behind(&self, cell: [i32; 2], from: [i32; 2], to: [i32; 2]) -> bool {
        let is_near = |player: [i32; 2]| {
            let distance = cell.into_iter().zip(player).map(|(cell, player)| cell.abs_diff(player)).max();
            distance.is_some_and(|distance| i64::from(distance) <= i64::from(self.cells))
        };
        is_near(from) && !is_near(to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grass_fades_before_land_ends() {
        let usual = Visibility::default();
        assert!(usual.shows_grass());
        assert_eq!(usual.fade(), 3500.0..4500.0);
        assert_eq!(Visibility { loaded_cells: 1, ..usual }.fade(), 3500.0..4096.0);
        assert_eq!(Visibility { loaded_cells: 1, fade_start: 7000.0, ..usual }.fade(), 4096.0..4096.0);
        assert!(!Visibility { fade_start: 1000.0, ..usual }.shows_grass());
    }

    #[test]
    fn cells_behind_the_player_lose_their_grass() {
        let usual = Visibility::default();
        let loses = |cell| usual.is_left_behind(cell, [0, 0], [1, 0]);
        assert!(loses([-2, 0]) && loses([-2, 2]));
        assert!(!loses([-1, 0]) && !loses([3, 0]));
        // It had none to lose.
        assert!(!loses([-3, 0]) && !loses([-2, 3]));
    }
}
