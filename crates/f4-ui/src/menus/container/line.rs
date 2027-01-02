//! What a list of the menu shows of an entry.

use super::{Mode, Side};
use crate::{
    items::{Thing, card::Card, shown::Shown},
    movie::{Movie, Object as MovieObject, Value},
};

/// What somebody carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Load {
    /// How heavy that is now.
    pub now: f32,
    /// How much they can carry.
    pub most: f32,
}

impl Load {
    /// Nobody asks how much is in a container, and the player can always take more.
    pub const UNLIMITED: Self = Self { now: 0.0, most: f32::MAX };

    /// How many of `count` things there is room for.
    ///
    /// As in the original, this is a very great number for somebody who carries too much already, by more than one of
    /// these. Only the movie keeps the player from giving them even more.
    pub fn room_for(&self, thing: &Thing<'_>, count: u32) -> u32 {
        let weight = thing.weight;
        let fits = weight <= 0.0 || count as f32 * weight + self.now <= self.most;
        if fits { count } else { ((self.most - self.now) / weight) as i64 as u32 }
    }
}

/// What a list shows of an entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// What all lists show.
    pub shown: Shown,
    /// The card.
    pub card: Card,
    /// In which list it is.
    pub side: Side,
    /// Whether one of it can be moved, as it is not too heavy.
    pub can_be_moved: bool,
    /// Whether taking it is stealing, where that matters.
    pub is_stolen: Option<bool>,
    /// Whether the movie asks how many to take, where that is not as usual.
    pub asks_count: Option<bool>,
}

impl Line {
    /// The line of an entry, of which `first` stands for all stacks.
    ///
    /// `load` is that of whoever would get it, and not of whoever has it. `is_stolen` says whether anything in the entry
    /// belongs to somebody who minds, and `is_to_plant` whether it is a grenade that perks let the player put into a
    /// pocket.
    pub fn new(
        (shown, card): (Shown, Card),
        first: &Thing<'_>,
        (mode, side): (Mode, Side),
        load: Load,
        is_stolen: bool,
        is_to_plant: bool,
    ) -> Self {
        let is_inside = side == Side::Container;
        Self {
            shown,
            card,
            side,
            can_be_moved: load.room_for(first, 1) == 1,
            is_stolen: (is_inside && mode != Mode::Companion).then_some(is_stolen),
            asks_count: if is_inside {
                Some(first.weight > 0.0)
            } else {
                (mode == Mode::PowerArmor || is_to_plant).then_some(false)
            },
        }
    }

    /// Gives it to the entry of the movie's list.
    pub fn show(&self, movie: &mut dyn Movie, entry: &MovieObject) {
        self.shown.show(movie, entry);
        self.card.show(movie, entry);
        let members = [
            ("enabled", Some(self.can_be_moved)),
            ("inContainer", Some(self.side == Side::Container)),
            ("isStealing", self.is_stolen),
            ("suppressQuantityMenu", self.asks_count.map(|asks| !asks)),
        ];
        for (name, value) in members {
            if let Some(value) = value {
                movie.set_member(entry, name, Value::Bool(value));
            }
        }
    }
}
