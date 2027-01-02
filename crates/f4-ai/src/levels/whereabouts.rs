//! Where somebody is, and how closely the game looks at them there.

use f4_core::settings::settings;
use f4_save::actor::Attention;
use glam::Vec2;

/// How much of a cell is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CellNow {
    /// Nothing.
    #[default]
    Missing,
    /// Its contents are, but they are not in the scene.
    Loaded,
    /// All of it.
    Attached,
}

/// Where somebody is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Whereabouts {
    /// Whether a plugin has placed them as a dead body.
    pub is_placed_dead: bool,
    /// Whether they have a model, or it is being read.
    pub has_model: bool,
    /// Whether a save is being loaded. Models do not matter then.
    pub is_loading_save: bool,
    /// How much of their cell is there.
    pub cell: CellNow,
    /// Whether their cell is the sky of a world, where those are who fly.
    pub is_in_sky: bool,
    /// Whether they are too far [from the grid](SkyRange::is_outside) in the sky.
    pub is_far_in_sky: bool,
    /// Whether their cell keeps its people from [`Attention::Low`].
    pub keeps_attention: bool,
}

impl Whereabouts {
    /// How closely the game should look at somebody there. While the player sleeps or waits, nobody's attention
    /// changes.
    pub fn attention(&self) -> Attention {
        if self.is_placed_dead {
            return Attention::Low;
        }
        if self.is_loading_save || self.has_model {
            if !self.is_loading_save && self.is_in_sky && self.is_far_in_sky {
                return Attention::MiddleLow;
            }
            match self.cell {
                CellNow::Attached => return Attention::High,
                CellNow::Loaded => return Attention::MiddleHigh,
                CellNow::Missing => {}
            }
        }
        if self.keeps_attention && !self.is_in_sky || self.cell != CellNow::Missing {
            Attention::MiddleLow
        } else {
            Attention::Low
        }
    }
}

settings! {
    /// How far those who fly are looked at closely.
    pub struct SkyRange {
        /// In widths of a cell.
        cells: f32 = Game("fSkyCellRefProcessDistanceMult", 10.0),
    }
}

impl SkyRange {
    /// Whether somebody in the sky, or whom they ride, is too far from the lower left corner of the cell in the middle
    /// of the grid. Height does not count.
    pub fn is_outside(&self, position: Vec2, middle: [i32; 2]) -> bool {
        const CELL: f32 = 4096.0;
        let range = self.cells * CELL;
        (Vec2::from(middle.map(|square| square as f32)) * CELL).distance_squared(position) > range * range
    }
}
