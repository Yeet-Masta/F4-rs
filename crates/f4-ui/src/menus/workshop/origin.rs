//! Which add-on has brought something, so that the menu can mark what is new.

use f4_forms::load_order::ADD_ONS;

/// Who has brought a recipe, a thing or a label.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Origin {
    /// The game itself. Nothing is marked.
    #[default]
    Game,
    /// One of the [`ADD_ONS`], by its place there.
    AddOn(u8),
    /// Something from the Creation Club.
    Creation,
    /// Any other plugin.
    Plugin,
    /// What is below a label comes from several of them.
    Several,
}

impl Origin {
    /// The number by which the movie knows creations.
    pub(super) const CREATION: u32 = ADD_ONS.len() as u32 + 1;

    /// Where a form comes from. `place` is that of its plugin in the load order, and `plugin` the name of the file.
    /// Forms of the first plugin belong to the game.
    pub fn of(place: usize, plugin: &str, is_creation: bool) -> Self {
        let add_on = || ADD_ONS.iter().position(|add_on| add_on.eq_ignore_ascii_case(plugin));
        match (place, is_creation) {
            (0, _) => Self::Game,
            (_, true) => Self::Creation,
            (_, false) => add_on().map_or(Self::Plugin, |place| Self::AddOn(place as u8)),
        }
    }

    /// Where a place of the tree comes from: itself, or else what is below it, if that is all from the same.
    ///
    /// For a recipe, `own` is that of the recipe, or of what it builds if the recipe is the game's. For a label, it is
    /// that of the keyword.
    pub fn of_place(own: Self, below: impl IntoIterator<Item = Self>) -> Self {
        if own != Self::Game {
            return own;
        }
        let mut news = below.into_iter().filter(|origin| *origin != Self::Game);
        let Some(first) = news.next() else { return Self::Game };
        if news.all(|origin| origin == first) { first } else { Self::Several }
    }

    /// The number that the movie gets.
    pub(super) fn number(self) -> u32 {
        match self {
            Self::Game => 0,
            Self::AddOn(place) => u32::from(place) + 1,
            Self::Creation => Self::CREATION,
            Self::Plugin => u32::MAX,
            Self::Several => u32::MAX - 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Origin::{self, AddOn, Creation, Game, Plugin, Several};

    #[test]
    fn plugins_are_known_by_their_files() {
        let of = |place, plugin| Origin::of(place, plugin, false);
        assert_eq!(of(0, "Fallout4.esm"), Game);
        assert_eq!(of(3, "dlccoast.ESM"), AddOn(2));
        assert_eq!(of(9, "MyWalls.esp"), Plugin);
        assert_eq!(Origin::of(8, "ccBGSFO4001-PipBoy(Black).esl", true), Creation);
        assert_eq!([Game, AddOn(0), AddOn(6), Creation].map(Origin::number), [0, 1, 7, 8]);
    }

    #[test]
    fn a_label_is_as_new_as_what_it_has() {
        assert_eq!(Origin::of_place(AddOn(1), [Plugin]), AddOn(1));
        assert_eq!(Origin::of_place(Game, [Game, AddOn(1), AddOn(1)]), AddOn(1));
        assert_eq!(Origin::of_place(Game, [AddOn(1), Game, Plugin]), Several);
        assert_eq!(Origin::of_place(Game, [Game]), Game);
    }
}
