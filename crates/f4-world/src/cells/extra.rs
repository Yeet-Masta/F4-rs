//! Walks through what is around the player.

use super::{Cells, Nearby, Place};
use crate::ReferenceKey;

impl Nearby {
    /// The cells that one can see and touch: the room, or else squares from south to north, and then the next ones to
    /// the east.
    pub fn attached(&self) -> Vec<Place> {
        if let Some(room) = self.room() {
            return vec![Place::Room(room)];
        }
        let (Some(world), Some(loaded)) = (self.world(), self.loaded()) else { return Vec::new() };
        // Nobody gets so far that a square has a number that is too large.
        let squares = loaded.iter().map(|square| Place::Square(world, square.map(|place| place as i16)));
        squares.filter(|&square| self.is_attached(square)).collect()
    }
}

impl Cells {
    /// Everything that is in the cells that one can see and touch, cell after cell. What came into a cell last is first.
    pub fn in_attached(&self) -> impl Iterator<Item = ReferenceKey> {
        self.nearby().attached().into_iter().flat_map(|place| self.contents(place).iter().rev().copied())
    }

    /// The things in a cell that can be destroyed, if they are drawn. What came into the cell first is first.
    pub fn breakable(
        &self,
        place: Place,
        can_break: impl Fn(ReferenceKey) -> bool,
        is_drawn: impl Fn(ReferenceKey) -> bool,
    ) -> Vec<ReferenceKey> {
        self.contents(place).iter().copied().filter(|&key| can_break(key) && is_drawn(key)).collect()
    }
}
