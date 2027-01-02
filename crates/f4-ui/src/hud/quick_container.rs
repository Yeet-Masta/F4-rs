//! The small list of what is in the container that one looks at.
//!
//! - [`opening`] says when there is a list, and for which [`Kind`] of thing.
//! - [`order`] sorts it, and puts only some of its entries in front of the player.
//! - [`Keeper`] does all that from one change to the next, and takes the buttons.
//!
//! The [`QuickContainer`] is the part of the movie. Mods replace it, so the names of what it has and does are those of the
//! game.

mod keeper;
pub mod opening;
pub mod order;

use std::sync::Arc;

use f4_core::settings::settings;
use f4_world::ReferenceKey;

pub use self::{
    keeper::{Deed, Inventory, Keeper, Now, Picked, Pressed},
    opening::Kind,
};
use super::{
    Make, Place, Scene, Widget,
    modes::Part,
    panel::Panel,
    rollover::{self, ACTIVATE, PromptButton, READY_WEAPON, Remapped},
    values::{Knows, Watch},
};
use crate::{
    items::shown::{Pages, Shown, Wearing},
    movie::{Movie, Object, Value},
    objects::{
        self, Clip,
        color::{Colored, GameColors, Tint},
    },
};

settings! {
    /// The small list of a container.
    pub struct Settings {
        /// Whether its size always fits what is in it. Otherwise it only grows while one looks at the same container.
        fits_always: bool = Ini("bAutoSizeQuickContainer:Interface", false),
        /// From so many things on, the list is sorted only by name, which is faster.
        sorts_below: u32 = Ini("uQCInventorySortThreshold:Interface", 15),
    }
}

/// What the list shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Contents {
    /// What one looks at.
    pub container: ReferenceKey,
    /// Where the things are. For workbenches, that is the workshop of the settlement.
    pub inventory: ReferenceKey,
    /// The name of what one looks at.
    pub name: Arc<str>,
    /// What the first button does, as a key for translations.
    pub button: &'static str,
    /// What the third button does, which a perk adds. Empty if there is none.
    pub perk_button: Arc<str>,
    /// Which line is chosen, if any is.
    pub chosen: Option<usize>,
    /// For what there is a list.
    pub kind: Kind,
    /// The lines.
    pub lines: Vec<Shown>,
    /// Whether the third button works now.
    pub is_perk_enabled: bool,
    /// Whether the first button works now.
    pub is_enabled: bool,
    /// Whether the second button works now, which opens the menu.
    pub is_menu_enabled: bool,
    /// Whether this is another container than before.
    pub is_new: bool,
    /// Whether the size has to fit anew.
    pub fits_anew: bool,
    /// Whether it is locked.
    pub is_locked: bool,
    /// Whether it shows things that somebody dropped, which are not really in it.
    pub has_dropped: bool,
    /// Whether the player has used the container already, as scripts see it.
    pub is_used: bool,
}

/// A line that is no thing.
pub(crate) fn line_of_text(text: &str) -> Shown {
    Shown {
        name: text.to_owned(),
        count: 0,
        wearing: Wearing::No,
        pages: Pages::empty(),
        is_favorite: false,
        is_legendary: false,
        is_tagged: false,
        is_better: false,
    }
}

/// What the list needs of the game.
pub trait Host: rollover::Host + Knows<Contents> {
    /// The settings.
    fn quick_container(&self) -> &Settings;
}

/// The part for the small list, with its place.
pub fn parts<E: Host>() -> [(Place, Make<E>); 1] {
    [(Place::QuickContainer, |scene, clip| Box::new(QuickContainer::new(scene, clip)))]
}

/// The part of the HUD with the small list of a container.
#[derive(Debug)]
pub struct QuickContainer {
    panel: Panel,
    parts: Parts,
    /// The list of the movie.
    list: Option<Object>,
    /// The lines that the movie has, which are used again and again.
    lines: Vec<Object>,
    /// What the buttons do: the first, the one that opens the menu, and that of a perk.
    buttons: [PromptButton; 3],
    contents: Watch<Contents>,
    remapped: Watch<Remapped>,
}

/// Where the parts of it that have colors are among those of its panel.
#[derive(Clone, Copy, Debug, Default)]
struct Parts {
    header: Option<usize>,
    brackets: Option<usize>,
    items: Option<usize>,
    hints: Option<usize>,
}

impl QuickContainer {
    /// Takes over the part of the movie. It shows nothing yet.
    pub fn new<E: rollover::Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        const LINE: &str = "QuickContainerItemData";

        let mut panel = scene.panel(clip, Part::ActivatePrompt);
        let colors = scene.colors;
        let movie = &mut *scene.reach.movie;
        let mut add = |path| {
            panel.add_part(movie, path, &colors)?;
            panel.colored.parts.len().checked_sub(1)
        };
        let parts = Parts {
            header: add("ListHeaderAndBracket_mc"),
            brackets: add("ListHeaderAndBracket_mc.BracketPairHolder_mc"),
            items: add("ListItems_mc"),
            hints: add("ButtonHintBar_mc"),
        };
        let list = movie.member(panel.clip().object(), "ItemDataA").object().cloned();
        let buttons = ["AButton", "XButton", "YButton"].map(|name| PromptButton::of(movie, panel.clip(), name));
        let lines = (0..order::MOST_LINES).filter_map(|_| movie.create_object(Some(LINE)).object().cloned()).collect();
        let container =
            Self { panel, parts, list, lines, buttons, contents: Watch::default(), remapped: Watch::default() };
        container.set_icons(scene);
        container
    }

    fn set_icons<E: rollover::Host>(&self, scene: &mut Scene<'_, '_, E>) {
        for (button, action) in self.buttons.iter().zip([ACTIVATE, READY_WEAPON, "Jump"]) {
            button.set_action(scene, action);
        }
    }

    fn part(&mut self, place: Option<usize>) -> Option<&mut Colored> {
        self.panel.colored.parts.get_mut(place?)
    }

    fn paint(&mut self, place: Option<usize>, warns: bool, movie: &mut dyn Movie, colors: &GameColors) {
        let tint = if warns { Tint::Warning } else { Tint::Hud };
        if let Some(part) = self.part(place) {
            part.paint(movie, tint, 1.0, colors);
        }
    }

    fn show<E: Host>(&mut self, contents: &Contents, scene: &mut Scene<'_, '_, E>) {
        self.panel.show();
        let colors = scene.colors;
        let movie = &mut *scene.reach.movie;
        self.paint(self.parts.items, contents.kind.is_theft(), movie, &colors);

        let [first, menu, perk] = &self.buttons;
        first.show(movie, contents.button, contents.is_enabled);
        menu.set_shown(movie, true);
        menu.set_working(movie, contents.is_menu_enabled);
        perk.set_shown(movie, !contents.perk_button.is_empty());
        perk.set_text(movie, &contents.perk_button);
        perk.set_working(movie, contents.is_perk_enabled);

        let part = self.panel.clip().object().clone();
        let has_list = !contents.kind.has_no_list();
        movie.set_member(&part, "containerName", Arc::clone(&contents.name).into());
        movie.set_member(&part, "bracketsVisible", has_list.into());
        if let Some(brackets) = self.part(self.parts.brackets) {
            brackets.set_shaded(has_list && !contents.lines.is_empty());
        }
        if let Some(list) = &self.list {
            objects::clear(movie, list);
            for (shown, line) in contents.lines.iter().zip(&self.lines) {
                shown.show(movie, line);
                objects::push(movie, list, line.clone().into());
            }
        }

        let fits_always = scene.reach.engine.quick_container().fits_always;
        let chosen = contents.chosen.and_then(|line| i32::try_from(line).ok()).unwrap_or(-1);
        scene.with_movie(|movie, game| {
            if fits_always || contents.is_new || contents.fits_anew {
                movie.invoke(&part, "UpdateComponentPositions", &[], game);
            }
            movie.invoke(&part, "UpdateList", &[Value::Integer(chosen)], game);
        });
    }
}

impl<E: Host> Widget<E> for QuickContainer {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn recolor(&mut self, movie: &mut dyn Movie, colors: &GameColors) {
        self.panel.colored.recolor(movie, colors);
        // Only its parts have a color, and the things have that for warnings if taking them is a crime.
        let Parts { header, items, hints, .. } = self.parts;
        for place in [header, items, hints] {
            if self.part(place).is_some_and(|part| part.tint().is_none()) {
                self.paint(place, false, movie, colors);
            }
        }
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        match scene.news(&mut self.contents) {
            Some(Some(contents)) => self.show(&contents, scene),
            Some(None) => self.panel.hide(),
            None => {}
        }
        if scene.news(&mut self.remapped).is_some() {
            self.set_icons(scene);
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}
