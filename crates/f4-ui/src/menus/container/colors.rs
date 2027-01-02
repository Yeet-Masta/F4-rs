//! What menus with two lists show in colors of the game.

use crate::{
    movie::{Movie, Object},
    objects::{
        Clip,
        color::{Backdrop, Colored, GameColors, Tint},
    },
};

/// A part of a menu that has a color of the game or a dark area behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// The path to it from the menu.
    pub path: &'static str,
    /// How it looks.
    pub look: Look,
    /// Parts of it that are drawn by themselves, with paths from it.
    pub parts: &'static [Self],
}

/// How a [`Part`] looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    /// In the color of the HUD.
    Hud,
    /// In a color only as far as what it belongs to has one.
    Plain,
    /// With the dark area of the HUD behind it. Brackets are like this.
    Shaded,
}

const fn part(path: &'static str, look: Look) -> Part {
    Part { path, look, parts: &[] }
}

const LIST_OF_CONTAINER: &str = "ContainerList_mc";
const BRACKETS: [&str; 2] =
    ["PlayerInventory_mc.PlayerBracketBackground_mc", "ContainerInventory_mc.ContainerBracketBackground_mc"];

/// What all menus with two lists have. The bar with buttons has its own colors.
pub const SHARED: [Part; 7] = [
    part("PlayerInventory_mc", Look::Hud),
    part("ContainerInventory_mc", Look::Hud),
    part("ItemCard_mc", Look::Hud),
    part(BRACKETS[0], Look::Shaded),
    part(BRACKETS[1], Look::Shaded),
    part(LIST_OF_CONTAINER, Look::Hud),
    Part {
        path: "QuantityMenu_mc",
        look: Look::Hud,
        parts: &[
            part("Label_tf", Look::Plain),
            part("Value_tf", Look::Plain),
            part("QuantityBracketHolder_mc", Look::Shaded),
        ],
    },
];

/// What only the menu for containers has: how likely it is that somebody notices a hand in their pocket.
pub const OWN: [Part; 1] = [part("PickpocketInfo_mc", Look::Hud)];

/// The parts of an open menu with their colors.
#[derive(Debug, Default)]
pub(in crate::menus) struct Colors {
    paths: Vec<&'static str>,
    colored: Vec<Colored>,
}

impl Colors {
    /// Gives these parts of a menu their colors. Movies of mods can lack some.
    pub(in crate::menus) fn paint<'p>(
        parts: impl IntoIterator<Item = &'p Part>,
        menu: &Object,
        movie: &mut dyn Movie,
        colors: &GameColors,
    ) -> Self {
        let menu = Clip::new(movie, menu.clone());
        let painted = parts.into_iter().filter_map(|part| Some((part.path, part.paint(&menu, movie, colors)?)));
        let (paths, colored) = painted.unzip();
        Self { paths, colored }
    }

    /// The parts, for whoever draws them.
    pub(in crate::menus) fn colored(&self) -> &[Colored] {
        &self.colored
    }

    fn named(&mut self, path: &str) -> Option<&mut Colored> {
        let place = self.paths.iter().position(|other| *other == path)?;
        self.colored.get_mut(place)
    }

    /// Lets the list of the container warn that one steals.
    pub(in crate::menus) fn warn(&mut self, movie: &mut dyn Movie, colors: &GameColors) {
        if let Some(list) = self.named(LIST_OF_CONTAINER) {
            list.paint(movie, Tint::Warning, 1.0, colors);
        }
    }

    /// Switches the dark areas of brackets on or off, and those of `others`. They would stay while the menu is hidden, as
    /// the movie does not draw them itself.
    pub(in crate::menus) fn set_shaded(&mut self, is_shaded: bool, others: &[&str]) {
        for path in BRACKETS.iter().chain(others) {
            if let Some(part) = self.named(path) {
                part.set_shaded(is_shaded);
            }
        }
    }
}

impl Part {
    fn paint(&self, of: &Clip, movie: &mut dyn Movie, colors: &GameColors) -> Option<Colored> {
        let clip = of.part(movie, self.path)?;
        let parts = self.parts.iter().filter_map(|part| part.paint(&clip, movie, colors)).collect();
        let mut colored = Colored::new(movie, clip, colors);
        colored.parts = parts;
        match self.look {
            Look::Hud => colored.paint(movie, Tint::Hud, 1.0, colors),
            Look::Shaded => colored.shade(Backdrop::Hud, 1.0, colors),
            Look::Plain => {}
        }
        Some(colored)
    }
}
