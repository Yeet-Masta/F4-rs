//! What the menu needs from the rest of the game.

use std::sync::Arc;

use f4_core::{formulas::stealing::Loot, settings::settings};
use f4_forms::FormId;
use f4_world::Message;

use super::{Exchange, Mode, Side, View, Wish};
use crate::{items::list::Entry, objects::color::GameColors};

/// What the menu is opened for.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    /// What the player wants to do: see [`Mode::for_container`].
    pub mode: Mode,
    /// What the container is called, if it is there. That is empty for somebody whose form has no name.
    pub name: Option<Arc<str>>,
    /// Whether the container opens its lid now. Time goes on until that is done.
    pub waits_for_lid: bool,
}

/// What somebody carries, as the movie shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Purse {
    /// How heavy all of it is. Nobody asks for that of a container.
    pub weight: f32,
    /// How much they can carry.
    pub most: f32,
    /// How many caps they have.
    pub caps: u32,
}

/// Whether somebody can wear or hold something now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipCheck {
    /// They can.
    Possible,
    /// It works, but they are not to change what they wear at the moment.
    Fixed,
    /// They wear it already, it is broken, or something else keeps them from it.
    Impossible,
}

/// Something that happens when the menu closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// If the lid of the container is open, the player closes it.
    CloseLid,
    /// The owner of the container notices that so many caps are missing, and raises the alarm.
    RaiseAlarm(u32),
    /// What the weapon in the player's hands is loaded with is counted anew.
    CountLoaded,
}

settings! {
    /// What decides when everything is taken at once.
    pub struct TakingAll {
        /// From how many entries on the player is asked before.
        least_entries_to_ask: u32 = Ini("uConfirmContainerTakeAllMinimumItems:Interface", 11),
        /// What weighs something stays if it is not worth more caps than this for each pound. The greatest number turns
        /// that off.
        least_ratio: f32 = Ini("fPackratRatio:Interface", f32::MAX),
    }
}

/// What the menu needs from the rest of the game.
pub trait Host {
    /// Looks at what there is now.
    fn look<R>(&self, action: impl FnOnce(&View<'_>) -> R) -> R;

    /// Looks at what there is now, and changes it. The things that are seen are those from before, all the time.
    ///
    /// The menu does [`Deed::Inspect`](super::Deed::Inspect) and [`Deed::Close`](super::Deed::Close) itself.
    fn trade<R>(&mut self, action: impl FnOnce(&View<'_>, &mut dyn Exchange) -> R) -> R;

    /// What the menu is opened for.
    fn opening(&self) -> Opening;

    /// The settings for taking everything.
    fn taking_all(&self) -> TakingAll;

    /// Sends a message to a menu.
    fn send(&mut self, message: Message);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Shows a tutorial about something that begins or ends, such as `PickpocketingEntered`.
    fn teach(&mut self, event: &'static str);

    /// Switches the HUD to its mode `ContainerMode`, or back.
    fn set_shown(&mut self, is_shown: bool);

    /// The colors that are set now.
    fn colors(&self) -> GameColors;

    /// Draws the list of the container in the color of the HUD, or in the one that warns.
    fn set_warning(&mut self, warns: bool);

    /// Shows things in the container that whoever it is dropped into the world. They are only there as long as the menu is
    /// open.
    fn show_dropped(&mut self);

    /// Shows the core of the power armor that somebody wears among their things, in the same way. There is none if
    /// something they wear has the label that keeps it, if they are leaving the armor, or if the armor is not in its
    /// usual state.
    fn show_core(&mut self);

    /// Takes those things away again.
    fn hide_temporary(&mut self);

    /// Whether the lid of the container is still opening.
    fn is_lid_opening(&self) -> bool;

    /// Does something because the menu closes.
    fn end(&mut self, ending: Ending);

    /// The kinds of things of which somebody has more or less since this was last asked, or nothing if all is the same. An
    /// empty list says that everything can be different.
    fn take_changes(&mut self, side: Side) -> Option<Vec<FormId>>;

    /// What somebody carries.
    fn purse(&self, side: Side) -> Purse;

    /// What something weighs without its parts.
    fn plain_weight(&self, object: FormId) -> f32;

    /// How likely it is that nobody notices when the player takes or gives this, in percent
    /// ([`Pickpocketing::chance`](f4_core::formulas::stealing::Pickpocketing::chance)).
    fn pickpocket_chance(&self, wish: Wish<'_>, loot: Loot) -> i32;

    /// Whether somebody can use a weapon at all, or their race can wear some armor. Nobody asks about other things.
    fn can_use(&self, side: Side, object: FormId) -> bool;

    /// Whether somebody can wear or hold something now.
    fn check_equip(&self, side: Side, entry: &Entry) -> EquipCheck;

    /// Lets somebody put something on, or take it off, and draws them anew. What they wear changes at once, and
    /// whoever is not the player is not to change it back by themselves.
    fn toggle(&mut self, side: Side, entry: &Entry);

    /// Shows the model of something, as if it was not turned or moved yet.
    fn show_model(&mut self, side: Side, entry: &Entry);

    /// Opens the menu that shows a single thing.
    fn inspect(&mut self, side: Side, entry: &Entry);

    /// Does the same for a special thing that the player just got, and notes that they saw it. Says whether the player
    /// has one that they did not see yet.
    fn inspect_new(&mut self, object: FormId) -> bool;

    /// Asks the player whether they want to take everything (`sConfirmContainerTakeAll`). The answer comes as a message of
    /// the kind [`MessageKind::Custom`](f4_world::MessageKind::Custom), with
    /// [`Payload::Bool`](f4_world::Payload::Bool).
    fn ask_to_take_all(&mut self);
}
