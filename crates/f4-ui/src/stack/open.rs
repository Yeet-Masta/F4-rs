//! What is true while certain menus are open.

use f4_core::name::Name;

use super::{Loaded, Stack, names};
use crate::menu::{Behavior, Depth, Display, Features, Surface};

/// Places in the stack that matter for what one sees of the others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Covering {
    /// The highest menu that hides those below.
    pub hiding: Option<usize>,
    /// The highest menu that can show what the buttons do.
    pub buttons: Option<usize>,
}

/// Looks for these places in the open menus, the lowest first.
pub(super) fn covering(open: &[Behavior]) -> Covering {
    let has_buttons = |menu: &Behavior| menu.features.contains(Features::HAS_BUTTONS) && menu.depth < Depth::ButtonBar;
    Covering {
        hiding: open.iter().rposition(|menu| menu.features.contains(Features::HIDES_OTHERS)),
        buttons: open.iter().rposition(has_buttons),
    }
}

impl<E> Stack<E> {
    /// The names of all menus that are open, the lowest first.
    pub fn open(&self) -> &[Name] {
        &self.open
    }

    /// Whether a menu is open.
    pub fn is_open(&self, name: Name) -> bool {
        self.menus.get(&name).is_some_and(|loaded| loaded.is_open)
    }

    /// Whether a menu is open and does not hide itself. Another may still [hide](Self::display) it.
    pub fn shows_itself(&self, name: Name) -> bool {
        self.menus.get(&name).is_some_and(|loaded| loaded.is_open && !loaded.behavior.is_hidden)
    }

    /// What one sees of a menu now.
    pub fn display(&self, name: Name) -> Display {
        self.menus.get(&name).map(Loaded::display_now).unwrap_or_default()
    }

    /// Whether a menu is in memory, open or not.
    pub fn is_loaded(&self, name: Name) -> bool {
        self.menus.contains_key(&name)
    }

    /// How a menu that is in memory behaves now.
    pub fn behavior(&self, name: Name) -> Option<&Behavior> {
        self.menus.get(&name).map(|loaded| &loaded.behavior)
    }

    /// Whether time stands still.
    pub fn is_paused(&self) -> bool {
        self.any(Features::PAUSES)
    }

    /// Whether the player sees items, so that changes of them are of interest.
    pub fn shows_items(&self) -> bool {
        self.item_lists > 0 || self.any(Features::SHOWS_ITEMS)
    }

    /// Whether the player cannot open the menu that stops the game.
    pub fn blocks_pause_menu(&self) -> bool {
        self.any(Features::BLOCKS_PAUSE_MENU)
    }

    /// Whether the world behind the menus is not drawn again.
    pub fn freezes_world(&self) -> bool {
        self.any(Features::FREEZES_WORLD)
    }

    /// Whether the picture of the world is kept while the game is paused.
    pub fn keeps_picture(&self) -> bool {
        self.any(Features::KEEPS_PICTURE)
    }

    /// Whether the game can be saved: all open menus have to allow it.
    pub fn allows_saving(&self) -> bool {
        self.loaded().all(|menu| menu.has(Features::ALLOWS_SAVING))
    }

    /// Whether the world behind the menus is blurred. Pictures for saves are made without that.
    pub fn blurs_world(&self) -> bool {
        self.any(Features::BLURS_WORLD)
    }

    /// Whether keys for walking count as directions.
    pub fn takes_walking_as_direction(&self) -> bool {
        self.any(Features::WALKING_IS_DIRECTION)
    }

    /// Whether [`Self::close_all`] was called and the messages were not handed out yet.
    pub fn is_closing_all(&self) -> bool {
        self.is_closing_all
    }

    /// The menus that are drawn on a surface, the lowest first.
    ///
    /// `picture_is_ready` says whether the picture of a paused world is [kept](Features::KEEPS_PICTURE) already. Until
    /// then, menus that do not belong into it are left out.
    pub fn drawn_on(&self, surface: Surface, picture_is_ready: bool) -> impl Iterator<Item = Name> {
        let makes_picture =
            surface == Surface::Screen && self.keeps_picture() && self.is_open(*names::PAUSE) && !picture_is_ready;
        self.open.iter().copied().filter(move |name| {
            self.menus.get(name).is_some_and(|menu| {
                self.is_visible
                    && menu.has_begun
                    && menu.display_now().is_shown
                    && menu.behavior.surface == surface
                    && !(makes_picture && menu.has(Features::LEFT_OUT_OF_PICTURE))
            })
        })
    }

    /// The highest open menu, if only those up to `highest` count.
    pub(super) fn top(&self, highest: Depth) -> Option<Name> {
        let counts = |name: &&Name| self.menus.get(name).is_some_and(|menu| menu.behavior.depth <= highest);
        self.open.iter().rev().find(counts).copied()
    }

    /// A menu and the open ones below it, the highest first. One that is not open stands alone.
    pub(super) fn downwards(&self, name: Name) -> Vec<Name> {
        match self.open.iter().position(|open| *open == name) {
            Some(place) => self.open.iter().take(place + 1).rev().copied().collect(),
            None => vec![name],
        }
    }

    pub(super) fn has(&self, name: Name, features: Features) -> bool {
        self.menus.get(&name).is_some_and(|menu| menu.has(features))
    }

    /// Puts a menu above all open ones that are not above it. Returns how it behaves.
    pub(super) fn add(&mut self, name: Name) -> Option<Behavior> {
        let menu = self.menus.get_mut(&name)?;
        menu.is_open = true;
        let behavior = menu.behavior;
        self.open.insert(self.place_for(behavior.depth), name);
        Some(behavior)
    }

    /// Looks for the place above all open menus that are not above this depth.
    ///
    /// Until menus are [sorted](Self::sort) again that changed their depth, the result depends on where one looks first.
    /// So this looks in the same places as the original.
    fn place_for(&self, depth: Depth) -> usize {
        let is_above = |place: usize| self.open.get(place).is_some_and(|name| self.depth(*name) > Some(depth));
        let (mut low, mut high) = (0, self.open.len().saturating_sub(1));
        while low < high {
            let middle = low.midpoint(high);
            if !is_above(middle) {
                low = middle + 1;
            } else if middle > low {
                high = middle - 1;
            } else {
                break;
            }
        }
        if is_above(low) { low } else { self.open.len().min(low + 1) }
    }

    /// Takes a menu away from the open ones, if it is one. Returns how it behaves.
    pub(super) fn remove(&mut self, name: Name) -> Option<Behavior> {
        let place = self.open.iter().position(|open| *open == name)?;
        self.open.remove(place);
        let menu = self.menus.get_mut(&name)?;
        menu.is_open = false;
        Some(menu.behavior)
    }

    /// Puts menus into the right order that changed their depth.
    ///
    /// The original goes over the list too few times: a menu that has to go down far only gets a part of the way in each
    /// frame.
    pub(super) fn sort(&mut self) {
        let last = self.open.len().saturating_sub(1);
        for start in 0..last {
            for place in start..last {
                if self.depth(self.open[place]) > self.depth(self.open[place + 1]) {
                    self.open.swap(place, place + 1);
                }
            }
        }
    }

    fn depth(&self, name: Name) -> Option<Depth> {
        self.menus.get(&name).map(|menu| menu.behavior.depth)
    }

    fn loaded(&self) -> impl Iterator<Item = &Loaded<E>> {
        self.open.iter().filter_map(|name| self.menus.get(name))
    }

    fn any(&self, feature: Features) -> bool {
        self.loaded().any(|menu| menu.has(feature))
    }
}
