//! What the small list shows and does, from one change to the next.

use std::sync::Arc;

use f4_core::name::Name;
use f4_forms::FormId;
use f4_platform::input::{controls::Context, event::Press};
use f4_world::ReferenceKey;

use super::{
    Contents, Kind, line_of_text,
    opening::{Candidate, Situation},
    order::MOST_LINES,
};
use crate::{
    hud::values::Fact,
    items::{
        list::{Entry, List},
        shown::Shown,
    },
    menus::{
        container::{self, Acquired, Mode, Move, Reason, Side},
        prompt::choices::Choice,
    },
    names::{GameMenu, Named},
};

/// The menus in front of which there is no list.
const HIDING_MENUS: [GameMenu; 8] = [
    GameMenu::Container,
    GameMenu::Examine,
    GameMenu::Crafting,
    GameMenu::PowerArmorMod,
    GameMenu::Cooking,
    GameMenu::Favorites,
    GameMenu::Pipboy,
    GameMenu::SleepWait,
];

/// What the rest of the game has to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deed {
    /// The keys do what this says, too.
    AddKeys(Context),
    /// The keys do no longer what this says.
    RemoveKeys(Context),
    /// The list is there or has gone: the HUD gets the mode [`ActivateType`](super::super::modes::Mode::ActivateType) or
    /// loses it, and the game counts one more or one less menu with things.
    SetListShown(bool),
    /// Closes the lid of a container, or gives the player back the keys that power armor has taken.
    Close(ReferenceKey),
    /// Keeps the Pip-Boy from opening until buttons are read the next time, as the same one could open it.
    BlockPipboy,
    /// Plays the sound that says that nothing can be used: the default object `NoActivationSound`.
    PlayRefusal,
    /// Uses what the player looks at, as if there were no list.
    UseTarget,
    /// Lets the player use a container before they take the first thing, so that scripts hear of it.
    Use(ReferenceKey),
    /// Takes the keys from the player until they are in power armor: they are not in the input layer
    /// `PowerArmorQuickContainerMenu` any more.
    LockControls,
    /// Opens the workshop of a settlement.
    OpenWorkshop(ReferenceKey),
    /// Opens the menu of a container.
    OpenMenu(ReferenceKey, Mode),
    /// Puts the best fusion core of the player into a frame of power armor.
    GiveCore {
        /// The frame.
        frame: ReferenceKey,
        /// The core.
        core: FormId,
        /// Its place among the stacks of its form.
        stack: u16,
    },
    /// What the menu of the container does as well.
    Exchange(container::Deed),
    /// Tells everybody near that the player stole something from a container.
    Alarm {
        /// The container.
        container: ReferenceKey,
        /// What it is worth, in caps.
        value: u32,
    },
}

/// What one looks at, as the list sees it.
#[derive(Clone, Debug)]
pub struct Picked {
    /// The container. If one looks at a pile of ashes, it is who was burned.
    pub container: ReferenceKey,
    /// Where the things are. A bench of a settlement shares those of its workshop, if that can be used.
    pub inventory: ReferenceKey,
    /// The name of the container.
    pub name: Arc<str>,
    /// For what there would be a list.
    pub kind: Kind,
    /// What decides whether there is one.
    pub candidate: Candidate,
    /// Whether the container is locked.
    pub is_locked: bool,
    /// Whether the place with the things is locked.
    pub is_inventory_locked: bool,
    /// Whether it is somebody.
    pub is_actor: bool,
    /// Whether the player fights, and it is furniture.
    pub is_useless_in_fight: bool,
    /// Whether the player has what one needs to make things there.
    pub has_ingredients: bool,
}

/// What the player and the game do now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Now {
    /// What decides whether there is a list. The keeper knows itself whether a menu is open or the mode fits, and it counts
    /// the choices.
    pub situation: Situation,
    /// Whether the keys for using things and for menus are allowed.
    pub may_press: bool,
    /// Whether using things is allowed: [`Features::ACTIVATION`](f4_platform::input::layers::Features::ACTIVATION).
    pub may_use: bool,
    /// Whether the player holds something in front of them, by hand or from afar. The button lets go of it then.
    pub holds_something: bool,
    /// Whether a menu is open that stops the player.
    pub is_in_menu: bool,
    /// Whether the player sits, where the third button lets them wait.
    pub is_sitting: bool,
    /// Whether the player is in power armor.
    pub wears_power_armor: bool,
}

/// The things of somebody, and what only the game knows of them.
pub trait Inventory {
    /// Puts what somebody dead has dropped into their things, until the list goes, and says whether there is any.
    fn add_dropped(&mut self, container: ReferenceKey) -> bool;

    /// Takes out again what [`Self::add_dropped`] has put into a container.
    fn remove_dropped(&mut self, container: ReferenceKey);

    /// Makes the list of things anew: see [`Shelf::fill`](super::order::Shelf::fill).
    fn list(&mut self, inventory: ReferenceKey, list: &mut List);

    /// What a line shows of an entry: see [`Viewer::show`](crate::items::shown::Viewer::show).
    fn show(&self, inventory: ReferenceKey, entry: &Entry) -> Option<Shown>;

    /// Whether there is anything that somebody could take, which also counts what the list does not show.
    fn has_any(&self, container: ReferenceKey) -> bool;

    /// How many things there are in an entry.
    fn count(&self, inventory: ReferenceKey, entry: &Entry) -> u32;

    /// The reference in the world for which an entry stands, if somebody dropped it.
    fn lying(&self, container: ReferenceKey, entry: &Entry) -> Option<FormId>;

    /// What the owner of a container loses if the player takes so many.
    fn steal_value(&self, container: ReferenceKey, entry: &Entry, count: u32) -> u32;

    /// The fusion core of the player with the most left, and its stack. It is the first of those, and one that was never
    /// used is full.
    fn best_core(&self) -> Option<(FormId, u16)>;

    /// Whether there is a fusion core in a frame of power armor.
    fn has_core(&self, frame: ReferenceKey) -> bool;
}

/// Which lines of the list one sees, and which is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Window {
    first: usize,
    /// The first one if there is none at all.
    chosen: usize,
    /// How many there are in all.
    count: usize,
}

impl Window {
    /// How many of the lines of the movie are always for things. If there is more below, the last one only says so.
    const LINES: usize = MOST_LINES - 1;

    /// There are so many entries now.
    fn resize(&mut self, count: usize) {
        self.count = count;
        self.first = self.first.min(count.saturating_sub(MOST_LINES));
        self.chosen = self.chosen.min(count.saturating_sub(1));
    }

    fn has_more(&self) -> bool {
        self.first + Self::LINES + 1 < self.count
    }

    /// How many things one sees.
    fn visible(&self) -> usize {
        let lines = if self.has_more() { Self::LINES } else { MOST_LINES };
        lines.min(self.count)
    }

    fn up(&mut self) {
        self.chosen = self.chosen.saturating_sub(1);
        self.first = self.first.min(self.chosen);
    }

    fn down(&mut self) {
        if self.chosen + 1 < self.count {
            self.chosen += 1;
            self.first = self.first.max((self.chosen + 1).saturating_sub(self.visible()));
        }
    }
}

/// An action that a button has while there is a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Take,
    Up,
    Down,
    Menu,
    Perk,
}

impl Button {
    fn of(action: Name) -> Option<Self> {
        const NAMES: [(&str, Button); 5] = [
            ("QCTakeItem", Button::Take),
            ("QuickContainerUp", Button::Up),
            ("QuickContainerDown", Button::Down),
            ("QCOpenTransferMenu", Button::Menu),
            ("QuickContainerPerk", Button::Perk),
        ];
        NAMES.into_iter().find_map(|(name, button)| (Name::new(name) == action).then_some(button))
    }
}

/// What came of a button.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pressed {
    /// Whether the button was for the list. Others still hear of it, and that somebody has used it.
    pub is_taken: bool,
    /// What has to be done.
    pub deeds: Vec<Deed>,
    /// Whether the player wants what the second of the [choices](Choice) does.
    pub is_perk_used: bool,
}

/// Keeps the small list.
///
/// It has to look [again](Self::look) whenever something changes that [`Picked`] or [`Now`] has, when things in the
/// container or of the player change, and when the HUD opens.
#[derive(Clone, Debug, Default)]
pub struct Keeper {
    /// What the list shows, or nothing.
    pub contents: Fact<Contents>,
    list: List,
    /// Whose things are in the list.
    listed: Option<ReferenceKey>,
    /// Whether the things are others now.
    is_stale: bool,
    window: Window,
    /// How many menus are open that hide the list.
    hiding_menus: i32,
    fits_mode: bool,
    /// Whether the size has to fit anew.
    fits_anew: bool,
    is_actor: bool,
    candidate: Candidate,
    /// Whether the player has used the container since this last looked.
    was_used: bool,
    /// Whether the button to take something went down while there was a list.
    is_take_pressed: bool,
    /// How long the button for the next or the last line had been held when it last did something, in seconds.
    repeated: Option<f32>,
}

impl Keeper {
    /// A menu opens or closes.
    pub fn note_menu(&mut self, menu: Name, is_open: bool) {
        if HIDING_MENUS.iter().any(|other| other.name() == menu) {
            self.hiding_menus += if is_open { 1 } else { -1 };
            self.fits_anew |= !is_open;
        }
    }

    /// Says whether the [mode](super::super::modes) of the HUD goes with prompts.
    pub fn set_fitting(&mut self, fits_mode: bool) {
        self.fits_mode = fits_mode;
    }

    /// Whether neither this list nor a [prompt](super::super::rollover::Prompt) can be there now.
    pub fn is_suppressed(&self) -> bool {
        self.hiding_menus > 0 || !self.fits_mode
    }

    /// Things went from one to another.
    pub fn note_moved(&mut self, from: Option<ReferenceKey>, to: Option<ReferenceKey>, player: ReferenceKey) {
        let is_about = |who: Option<ReferenceKey>| who.is_some() && (who == self.listed || who == Some(player));
        if self.contents.get().is_some() && self.listed.is_some() && (is_about(from) || is_about(to)) {
            self.is_stale = true;
        }
    }

    /// Whether the menu of a container can open. While the list shows what is in it, only its own button does that.
    pub fn allows_menu(&self, container: ReferenceKey) -> bool {
        self.contents.get().is_none_or(|contents| contents.container != container)
    }

    /// Takes the list away, as when the game loads.
    pub fn clear(&mut self, things: &mut dyn Inventory) -> Vec<Deed> {
        let mut deeds = Vec::new();
        self.forget(things, &mut deeds);
        self.contents.clear();
        deeds
    }

    /// What is in the list is gone, and so is what the keys do for it. What it shows stays until somebody changes that.
    fn forget(&mut self, things: &mut dyn Inventory, deeds: &mut Vec<Deed>) {
        if let Some(contents) = self.contents.get() {
            if contents.has_dropped {
                things.remove_dropped(contents.container);
            }
            deeds.extend([Deed::SetListShown(false), Deed::RemoveKeys(Context::QuickContainer)]);
            if !contents.perk_button.is_empty() {
                deeds.push(Deed::RemoveKeys(Context::QuickContainerPerk));
            }
        }
        self.window = Window::default();
        self.was_used = false;
        self.list = List::default();
        self.listed = None;
        self.is_stale = false;
    }

    /// Finds out anew what to show. `choices` is what the player can do with what they look at, besides using it.
    pub fn look<S>(
        &mut self,
        picked: Option<&Picked>,
        now: &Now,
        choices: &[Choice<S>],
        things: &mut dyn Inventory,
    ) -> Vec<Deed> {
        let situation = Situation {
            fits_mode: self.fits_mode,
            is_menu_open: self.hiding_menus > 0,
            choices: choices.len(),
            ..now.situation
        };
        let picked = picked.filter(|picked| situation.allows(&picked.candidate));
        let before = self.contents.get().cloned();
        let is_new = match (&before, picked) {
            (None, None) => false,
            (Some(before), Some(picked)) => {
                before.container != picked.container || before.inventory != picked.inventory
            }
            _ => true,
        };
        // The first of two takes the place of the first button, and is not shown here.
        let choice = match choices {
            [_, second] if picked.is_some() && !now.is_sitting => Some(second),
            _ => None,
        };

        let mut deeds = Vec::new();
        if is_new {
            self.forget(things, &mut deeds);
            deeds.extend(before.as_ref().map(|before| Deed::Close(before.container)));
            if picked.is_some() {
                deeds.extend([Deed::SetListShown(true), Deed::AddKeys(Context::QuickContainer)]);
            }
        }
        let had_choice = !is_new && before.as_ref().is_some_and(|before| !before.perk_button.is_empty());
        match (had_choice, choice.is_some()) {
            (false, true) => deeds.push(Deed::AddKeys(Context::QuickContainerPerk)),
            (true, false) => deeds.push(Deed::RemoveKeys(Context::QuickContainerPerk)),
            _ => {}
        }

        let Some(picked) = picked else {
            self.contents.forget();
            return deeds;
        };
        let lines_before = before.as_ref().map(|before| before.lines.len());
        let before = before.filter(|_| !is_new);
        let has_dropped =
            before.as_ref().map_or_else(|| things.add_dropped(picked.container), |before| before.has_dropped);
        let lines = self.lines(picked, things);
        let is_taller = lines_before.is_some_and(|before| before < lines.len());
        let fits_anew = std::mem::take(&mut self.fits_anew) || is_taller;
        let was_used = std::mem::take(&mut self.was_used);
        (self.is_actor, self.candidate) = (picked.is_actor, picked.candidate);
        self.contents.update(Contents {
            container: picked.container,
            inventory: picked.inventory,
            name: picked.name.clone(),
            button: picked.kind.button(),
            perk_button: choice.map_or_else(|| "".into(), |choice| choice.text.clone()),
            chosen: (!lines.is_empty() && now.may_press).then(|| self.window.chosen - self.window.first),
            kind: picked.kind,
            is_perk_enabled: now.may_press && choice.is_some_and(|choice| choice.is_enabled),
            is_enabled: now.may_press && is_useful(picked, now, !lines.is_empty()),
            is_menu_enabled: now.may_press,
            is_new,
            fits_anew,
            is_locked: picked.is_locked,
            has_dropped,
            is_used: was_used || before.is_some_and(|before| before.is_used),
            lines,
        });
        deeds
    }

    /// The lines that one sees.
    fn lines(&mut self, picked: &Picked, things: &mut dyn Inventory) -> Vec<Shown> {
        const LOCKED: &str = "$LockedContainer";
        const MORE: &str = "...";

        if self.listed != Some(picked.inventory) {
            self.listed = Some(picked.inventory);
            self.list = List::default();
            self.is_stale = true;
        }
        if self.is_stale && !picked.kind.has_no_list() {
            things.list(picked.inventory, &mut self.list);
            self.is_stale = false;
        }
        if picked.is_inventory_locked {
            return vec![line_of_text(LOCKED)];
        }
        // What is stale counts as empty. That is so only for benches, which show no list.
        let entries = if self.is_stale { &[] } else { self.list.entries() };
        self.window.resize(entries.len());
        let Window { first, .. } = self.window;
        let visible = entries.iter().skip(first).take(self.window.visible());
        let mut lines: Vec<_> = visible.filter_map(|entry| things.show(picked.inventory, entry)).collect();
        if self.window.has_more() {
            lines.push(line_of_text(MORE));
        }
        lines
    }

    /// Takes a button while there is a list.
    ///
    /// `later_repeat` is the time between repeats in seconds: `fKeyboardRepeatRate`. Look again after this.
    pub fn press(
        &mut self,
        action: Name,
        press: &Press,
        now: &Now,
        later_repeat: f32,
        things: &mut dyn Inventory,
    ) -> Pressed {
        let mut pressed = Pressed::default();
        let Some(button) = Button::of(action).filter(|button| self.wants(*button, now)) else { return pressed };
        let is_let_go = press.is_released() && press.held >= 0.0;
        pressed.is_taken = true;
        match button {
            Button::Take if now.holds_something => self.is_take_pressed = false,
            Button::Take if press.is_new() => self.is_take_pressed = true,
            Button::Take if self.is_take_pressed && is_let_go => {
                self.is_take_pressed = false;
                if now.may_use {
                    self.activate(things, &mut pressed.deeds);
                }
            }
            Button::Take => pressed.is_taken = false,
            Button::Up => self.scroll(press, later_repeat, Window::up),
            Button::Down => self.scroll(press, later_repeat, Window::down),
            Button::Menu if is_let_go => self.open_menu(things, &mut pressed.deeds),
            Button::Perk if is_let_go => pressed.is_perk_used = true,
            Button::Menu | Button::Perk => {}
        }
        pressed
    }

    fn wants(&self, button: Button, now: &Now) -> bool {
        let Some(contents) = self.contents.get() else { return false };
        let is_for_list = matches!(button, Button::Up | Button::Down);
        !now.situation.is_in_pipboy && now.may_press && !now.is_in_menu && (!is_for_list || !contents.lines.is_empty())
    }

    /// Goes on by a line when a button is let go, or again and again while it is held.
    fn scroll(&mut self, press: &Press, later_repeat: f32, step: impl FnOnce(&mut Window)) {
        const FIRST_REPEAT: f32 = 0.3;

        if press.is_new() {
            self.repeated = None;
            return;
        }
        if press.is_held_for(self.repeated.map_or(FIRST_REPEAT, |last| last + later_repeat)) {
            step(&mut self.window);
            self.repeated = Some(press.held);
        } else if press.is_released() && press.held >= 0.0 && self.repeated.take().is_none() {
            step(&mut self.window);
        }
    }

    /// Does what the first button says.
    fn activate(&mut self, things: &mut dyn Inventory, deeds: &mut Vec<Deed>) {
        let Some(contents) = self.contents.get().cloned() else { return };
        let container = contents.container;
        match contents.kind {
            Kind::Loot | Kind::Theft if things.has_any(container) => self.take_chosen(&contents, things, deeds),
            Kind::Loot | Kind::Theft => deeds.push(Deed::PlayRefusal),
            Kind::Workshop => {
                self.make_way(things, deeds);
                deeds.push(Deed::OpenWorkshop(container));
            }
            Kind::Companion | Kind::Furniture | Kind::Workbench => {
                self.make_way(things, deeds);
                if contents.is_enabled && self.candidate.is_armor_bench {
                    deeds.push(Deed::LockControls);
                }
                deeds.push(Deed::UseTarget);
            }
            Kind::PowerArmor | Kind::ArmorTheft if self.candidate.is_blocked => {}
            Kind::PowerArmor | Kind::ArmorTheft => match things.best_core() {
                Some((core, stack)) if !things.has_core(container) => {
                    deeds.extend([Deed::GiveCore { frame: container, core, stack }, Deed::LockControls]);
                }
                _ => {
                    self.make_way(things, deeds);
                    deeds.push(Deed::UseTarget);
                }
            },
        }
    }

    /// Opens the menu of the container.
    fn open_menu(&mut self, things: &mut dyn Inventory, deeds: &mut Vec<Deed>) {
        let Some((inventory, kind)) = self.contents.get().map(|contents| (contents.inventory, contents.kind)) else {
            return;
        };
        self.make_way(things, deeds);
        deeds.push(kind.menu().map_or(Deed::UseTarget, |mode| Deed::OpenMenu(inventory, mode)));
    }

    /// Takes the list away, as something else comes in its place.
    fn make_way(&mut self, things: &mut dyn Inventory, deeds: &mut Vec<Deed>) {
        deeds.push(Deed::BlockPipboy);
        self.forget(things, deeds);
        self.contents.clear();
    }

    fn take_chosen(&mut self, contents: &Contents, things: &mut dyn Inventory, deeds: &mut Vec<Deed>) {
        let Contents { container, inventory, .. } = *contents;
        let Some(entry) = self.list.entries().get(self.window.chosen) else { return };
        if !contents.is_used && !self.was_used {
            deeds.push(Deed::Use(container));
            self.was_used = true;
        }
        let object = entry.object;
        let count = things.count(inventory, entry);
        let moved = |reason, is_kept| {
            let stacks = entry.stacks.clone();
            let from = Side::Container;
            Deed::Exchange(container::Deed::Move(Move { from, object, stacks, count, reason, is_kept }))
        };
        let is_theft = contents.kind.is_theft();
        let lying = things.lying(container, entry).filter(|_| contents.has_dropped);
        if let Some(reference) = lying {
            if count > 0 {
                deeds.push(Deed::Exchange(container::Deed::PickUp { reference, count }));
                deeds.push(moved(Reason::None, false));
            }
        } else {
            let how = match (is_theft, self.is_actor) {
                (true, _) => Acquired::Stolen,
                (false, true) => Acquired::FromBody,
                (false, false) => Acquired::FromContainer,
            };
            let notes = [container::Deed::Acquire(object, how), container::Deed::OpenedContainer];
            deeds.extend(notes.map(Deed::Exchange));
            if is_theft {
                deeds.push(Deed::Exchange(container::Deed::Stole(count)));
            }
            deeds.push(moved(Reason::Storage, true));
            deeds.push(Deed::Exchange(container::Deed::PlaySound { object, is_taken: true }));
            if is_theft {
                // Even what is worth nothing is stolen.
                let value = things.steal_value(container, entry, count).max(1);
                deeds.push(Deed::Alarm { container, value });
            }
        }
        if self.list.entries().len() <= 1 {
            deeds.push(Deed::Close(container));
        }
        self.is_stale = true;
    }
}

/// Whether the first button does anything.
fn is_useful(picked: &Picked, now: &Now, has_lines: bool) -> bool {
    match picked.kind {
        Kind::Loot | Kind::Theft => has_lines,
        Kind::Companion => true,
        Kind::Workbench => picked.has_ingredients && !now.wears_power_armor && !picked.is_useless_in_fight,
        Kind::PowerArmor | Kind::Furniture | Kind::Workshop | Kind::ArmorTheft => !picked.candidate.is_blocked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_line_says_that_there_is_more() {
        let mut window = Window::default();
        window.resize(7);
        let mut seen = vec![(window.first, window.visible(), window.has_more())];
        for _ in 0..6 {
            window.down();
            seen.push((window.first, window.visible(), window.has_more()));
        }
        let four_and_more = [(0, 4, true); 4];
        assert_eq!(seen[..4], four_and_more);
        assert_eq!(seen[4..], [(1, 4, true), (2, 5, false), (2, 5, false)]);

        window.down();
        assert_eq!(window.chosen, 6, "there is nothing below the last one");
        for _ in 0..5 {
            window.up();
        }
        assert_eq!((window.first, window.chosen), (1, 1));
    }

    #[test]
    fn a_shorter_list_has_no_empty_lines() {
        let mut window = Window { first: 4, chosen: 8, count: 9 };
        window.resize(6);
        assert_eq!(window, Window { first: 1, chosen: 5, count: 6 });
        window.resize(0);
        assert_eq!(window, Window::default());
    }
}
